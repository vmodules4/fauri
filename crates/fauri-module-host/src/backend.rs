//! Which runtime executes a WebAssembly program, and programs compiled once for it.

use crate::Error;

/// Which WebAssembly runtime runs a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    /// wasmtime: compiled to machine code, about as fast as native code.
    #[cfg(not(target_os = "ios"))]
    Jit,
    /// wasmi: interpreted, ~15x slower; works where generating machine code is not allowed.
    Interpreter,
}

impl Runtime {
    /// The JIT where the platform allows it; the interpreter on iOS.
    pub const fn platform_default() -> Self {
        #[cfg(not(target_os = "ios"))]
        return Runtime::Jit;
        #[cfg(target_os = "ios")]
        return Runtime::Interpreter;
    }
}

/// A WebAssembly program prepared once for a runtime; each [`Module`](crate::Module) instantiates
/// it afresh.
#[derive(Clone)]
pub struct Program(pub(crate) Compiled);

#[derive(Clone)]
pub(crate) enum Compiled {
    #[cfg(not(target_os = "ios"))]
    Jit(crate::sandbox::Compiled),
    Interpreter(crate::interpreter::Compiled),
}

impl Program {
    /// Validates and compiles `bytes`; a program that imports anything is refused.
    pub fn compile(bytes: &[u8], runtime: Runtime) -> Result<Self, Error> {
        Ok(Program(match runtime {
            #[cfg(not(target_os = "ios"))]
            Runtime::Jit => Compiled::Jit(crate::sandbox::Compiled::new(bytes)?),
            Runtime::Interpreter => Compiled::Interpreter(crate::interpreter::Compiled::new(bytes)?),
        }))
    }

    pub fn runtime(&self) -> Runtime {
        match self.0 {
            #[cfg(not(target_os = "ios"))]
            Compiled::Jit(_) => Runtime::Jit,
            Compiled::Interpreter(_) => Runtime::Interpreter,
        }
    }
}
