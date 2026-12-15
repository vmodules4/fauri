//! A module that turns request bytes into response bytes, and the sandbox that runs it.
//!
//! A [`Module`] has one operation, [`Module::call`]`(op, request) -> (response, fuel)`. Behind
//! it is either a function compiled into the application ([`Module::builtin`]) or a
//! WebAssembly [`Program`] ([`Module::wasm`]) that imports nothing: all it can do is exchange
//! bytes with the host. The caller cannot tell the two apart, so a downloaded program can
//! replace built-in behaviour without a new build of the application.
//!
//! A WebAssembly program exports its linear memory as `memory` and two functions named after
//! [`Config::export_prefix`] (`<prefix>_alloc(len) -> ptr` and
//! `<prefix>_call(op, len) -> (ptr << 32) | len`). Each call gets a fuel budget
//! ([`Config::call_fuel`]): a program that loops forever stops with [`Error::OutOfFuel`]
//! instead of freezing the application, and since fuel is counted per instruction, every
//! machine on the same [`Runtime`] stops at the same call. Its memory is capped at
//! [`Config::memory_limit`].
//!
//! [`Runtime::Jit`] (wasmtime) compiles to machine code; [`Runtime::Interpreter`] (wasmi) works
//! where generating machine code is not allowed. On iOS only the interpreter is built.

mod backend;
mod interpreter;
mod module;
#[cfg(not(target_os = "ios"))]
mod sandbox;

pub use backend::{Program, Runtime};
pub use module::{Builtin, Module};

/// Limits and export names a WebAssembly program runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Fuel (roughly: WebAssembly instructions) one call may burn.
    pub call_fuel: u64,
    /// Most bytes of linear memory the program may grow to.
    pub memory_limit: usize,
    /// `"x"` means the program exports `x_alloc` and `x_call`.
    pub export_prefix: &'static str,
}

#[derive(Debug, Clone)]
pub enum Error {
    /// Not a program this build can run (bad WebAssembly, imports, missing exports, or refused
    /// by the application for its own reasons, such as another protocol version).
    Module(String),
    /// The module answered with bytes that are not the protocol.
    Malformed,
    /// The module crashed while running (a WebAssembly trap).
    Trap(String),
    /// A call ran past [`Config::call_fuel`]: an endless loop, or far too much work.
    OutOfFuel,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Module(reason) => write!(f, "module refused: {reason}"),
            Error::Malformed => f.write_str("module answered out of protocol"),
            Error::Trap(reason) => write!(f, "module crashed: {reason}"),
            Error::OutOfFuel => f.write_str("module ran past its fuel limit for one call"),
        }
    }
}

impl std::error::Error for Error {}

impl From<fauri_codec::Malformed> for Error {
    fn from(_: fauri_codec::Malformed) -> Self {
        Error::Malformed
    }
}
