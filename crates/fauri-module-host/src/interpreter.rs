//! A program in wasmi: interpreted, no machine code generated at run time. What a
//! platform that forbids JIT (iOS) uses. Same limits as the sandbox: no imports, a memory cap
//! and a fuel budget per call.

use wasmi::{Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

use crate::Error;

pub(crate) struct Interpreter {
    store: Store<StoreLimits>,
    fuel: u64,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    call: TypedFunc<(u32, u32), u64>,
}

fn refused(error: impl std::fmt::Display) -> Error {
    Error::Module(error.to_string())
}

fn failed(error: wasmi::Error) -> Error {
    match error.as_trap_code() {
        Some(wasmi::TrapCode::OutOfFuel) => Error::OutOfFuel,
        _ => Error::Trap(error.to_string()),
    }
}

/// A validated program, ready to be instantiated (~3 ms to prepare).
#[derive(Clone)]
pub(crate) struct Compiled {
    engine: Engine,
    module: Module,
}

impl Compiled {
    pub(crate) fn new(bytes: &[u8]) -> Result<Self, Error> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(refused)?;
        if module.imports().next().is_some() {
            return Err(Error::Module("the module asks for imports".into()));
        }
        Ok(Self { engine, module })
    }
}

impl Interpreter {
    pub(crate) fn new(program: &Compiled, config: &crate::Config) -> Result<Self, Error> {
        let Compiled { engine, module } = program;
        let mut store = Store::new(engine, StoreLimitsBuilder::new().memory_size(config.memory_limit).build());
        store.limiter(|limits| limits);
        store.set_fuel(config.call_fuel).map_err(refused)?;
        let instance: Instance = Linker::new(engine).instantiate_and_start(&mut store, module).map_err(refused)?;
        let memory = instance.get_memory(&store, "memory").ok_or_else(|| refused("no exported memory"))?;
        let alloc = instance.get_typed_func(&store, &format!("{}_alloc", config.export_prefix)).map_err(refused)?;
        let call = instance.get_typed_func(&store, &format!("{}_call", config.export_prefix)).map_err(refused)?;
        Ok(Self { store, fuel: config.call_fuel, memory, alloc, call })
    }

    pub(crate) fn call(&mut self, operation: u32, request: &[u8]) -> Result<(Vec<u8>, u64), Error> {
        self.store.set_fuel(self.fuel).map_err(refused)?;
        let len = request.len() as u32;
        let at = self.alloc.call(&mut self.store, len).map_err(failed)?;
        self.memory.write(&mut self.store, at as usize, request).map_err(|_| Error::Malformed)?;
        let packed = self.call.call(&mut self.store, (operation, len)).map_err(failed)?;
        let burnt = self.fuel - self.store.get_fuel().unwrap_or(0);
        let (at, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
        let response = self.memory.data(&self.store).get(at..at.saturating_add(len)).map(<[u8]>::to_vec);
        Ok((response.ok_or(Error::Malformed)?, burnt))
    }
}
