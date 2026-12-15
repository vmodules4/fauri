//! The module itself: a built-in function or an instance of a program.

use crate::{Config, Error, Program, backend::Compiled};

/// A function compiled into the application that serves a module's calls: `(op, request) ->
/// response`. It burns no fuel and cannot fail at this level (it answers in its own protocol).
pub type Builtin = Box<dyn FnMut(u32, &[u8]) -> Vec<u8> + Send + Sync>;

/// One running module. After an error its state may be half-updated; whether to call it again
/// is the caller's decision.
pub struct Module(Backend);

enum Backend {
    Builtin(Builtin),
    #[cfg(not(target_os = "ios"))]
    Sandbox(crate::sandbox::Sandbox),
    Interpreter(crate::interpreter::Interpreter),
}

impl Module {
    /// A module served by a function of the application.
    pub fn builtin(call: impl FnMut(u32, &[u8]) -> Vec<u8> + Send + Sync + 'static) -> Self {
        Module(Backend::Builtin(Box::new(call)))
    }

    /// A fresh instance of `program`, with `config`'s limits and export names. Runs the
    /// program's start function, if any, on the fuel of one call.
    pub fn wasm(program: &Program, config: &Config) -> Result<Self, Error> {
        Ok(Module(match &program.0 {
            #[cfg(not(target_os = "ios"))]
            Compiled::Jit(compiled) => Backend::Sandbox(crate::sandbox::Sandbox::new(compiled, config)?),
            Compiled::Interpreter(compiled) => Backend::Interpreter(crate::interpreter::Interpreter::new(compiled, config)?),
        }))
    }

    /// `"built-in"`, `"wasm"` or `"wasm (interpreter)"`.
    pub fn kind(&self) -> &'static str {
        match self.0 {
            Backend::Builtin(_) => "built-in",
            #[cfg(not(target_os = "ios"))]
            Backend::Sandbox(_) => "wasm",
            Backend::Interpreter(_) => "wasm (interpreter)",
        }
    }

    /// Performs `op` on `request`: the response and the fuel the call burnt (0 for a built-in
    /// module, which has none).
    pub fn call(&mut self, op: u32, request: &[u8]) -> Result<(Vec<u8>, u64), Error> {
        match &mut self.0 {
            Backend::Builtin(call) => Ok((call(op, request), 0)),
            #[cfg(not(target_os = "ios"))]
            Backend::Sandbox(sandbox) => sandbox.call(op, request),
            Backend::Interpreter(interpreter) => interpreter.call(op, request),
        }
    }
}
