//! A program in wasmtime: compiled to machine code once, run with no imports, a memory
//! cap and a fuel budget per call. All it can do is turn request bytes into response bytes.

use wasmtime::{Config, Engine, Instance, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

use crate::Error;

pub(crate) struct Sandbox {
    store: Store<StoreLimits>,
    fuel: u64,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    call: TypedFunc<(u32, u32), u64>,
}

fn refused(error: impl std::fmt::Display) -> Error {
    Error::Module(error.to_string())
}

/// What the module did wrong while running (a trap, or the fuel ran out).
fn failed(error: wasmtime::Error) -> Error {
    match error.downcast_ref::<wasmtime::Trap>() {
        Some(wasmtime::Trap::OutOfFuel) => Error::OutOfFuel,
        _ => Error::Trap(format!("{error:#}")),
    }
}

/// A program compiled to machine code. Compiling takes a moment (~0.2 s for a few hundred KB);
/// instantiating a compiled program does not.
#[derive(Clone)]
pub(crate) struct Compiled {
    engine: Engine,
    module: Module,
}

impl Compiled {
    pub(crate) fn new(bytes: &[u8]) -> Result<Self, Error> {
        let mut config = Config::new();
        // Fuel is counted per executed instruction: the same on every machine, so two peers
        // running the same program stop at the same call, never one of them alone.
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(refused)?;
        let module = Module::new(&engine, bytes).map_err(refused)?;
        if module.imports().next().is_some() {
            return Err(Error::Module("the module asks for imports".into()));
        }
        Ok(Self { engine, module })
    }
}

impl Sandbox {
    pub(crate) fn new(program: &Compiled, config: &crate::Config) -> Result<Self, Error> {
        let Compiled { engine, module } = program;
        let mut store = Store::new(engine, StoreLimitsBuilder::new().memory_size(config.memory_limit).build());
        store.limiter(|limits| limits);
        store.set_fuel(config.call_fuel).map_err(refused)?;
        let instance = Instance::new(&mut store, module, &[]).map_err(refused)?;
        let memory = instance.get_memory(&mut store, "memory").ok_or_else(|| refused("no exported memory"))?;
        let alloc = instance.get_typed_func(&mut store, &format!("{}_alloc", config.export_prefix)).map_err(refused)?;
        let call = instance.get_typed_func(&mut store, &format!("{}_call", config.export_prefix)).map_err(refused)?;
        Ok(Self { store, fuel: config.call_fuel, memory, alloc, call })
    }

    /// One request; also returns the fuel it burnt.
    pub(crate) fn call(&mut self, operation: u32, request: &[u8]) -> Result<(Vec<u8>, u64), Error> {
        self.store.set_fuel(self.fuel).map_err(refused)?;
        let len = request.len() as u32;
        let at = self.alloc.call(&mut self.store, len).map_err(failed)?;
        self.memory.write(&mut self.store, at as usize, request).map_err(|_| Error::Malformed)?;
        let packed = self.call.call(&mut self.store, (operation, len)).map_err(failed)?;
        let burnt = self.fuel - self.store.get_fuel().unwrap_or(0);
        let (at, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
        // The module may point anywhere: read through a bounds check.
        let response = self.memory.data(&self.store).get(at..at.saturating_add(len)).map(<[u8]>::to_vec);
        Ok((response.ok_or(Error::Malformed)?, burnt))
    }
}
