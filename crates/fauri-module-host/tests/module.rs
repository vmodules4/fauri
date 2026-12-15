//! A module behaves the same whether it is a built-in function or a WebAssembly program, and
//! the program runs with the export names and limits of its [`Config`].

use fauri_module_host::{Config, Error, Module, Program, Runtime};

const CONFIG: Config = Config { call_fuel: 1_000_000, memory_limit: 1 << 20, export_prefix: "demo" };

/// Answers every call with `op` as one byte followed by the request.
fn echo(op: u32, request: &[u8]) -> Vec<u8> {
    let mut response = vec![op as u8];
    response.extend_from_slice(request);
    response
}

/// The same echo as a program: the request is written at 1025, the op byte put before it.
const ECHO_WAT: &str = r#"(module
    (memory (export "memory") 1)
    (func (export "demo_alloc") (param i32) (result i32) i32.const 1025)
    (func (export "demo_call") (param $op i32) (param $len i32) (result i64)
        i32.const 1024
        local.get $op
        i32.store8
        i64.const 4398046511104
        local.get $len
        i32.const 1
        i32.add
        i64.extend_i32_u
        i64.or))"#;

fn runtimes() -> Vec<Runtime> {
    vec![Runtime::platform_default(), Runtime::Interpreter]
}

#[test]
fn a_builtin_function_round_trips_and_burns_no_fuel() {
    let mut calls = 0;
    let mut module = Module::builtin(move |op, request| {
        calls += 1;
        let mut response = echo(op, request);
        response.push(calls);
        response
    });
    assert_eq!(module.kind(), "built-in");
    assert_eq!(module.call(7, b"abc").unwrap(), (vec![7, b'a', b'b', b'c', 1], 0));
    assert_eq!(module.call(2, &[]).unwrap(), (vec![2, 2], 0));
}

#[test]
fn a_program_answers_like_the_builtin_and_counts_fuel() {
    let bytes = wat::parse_str(ECHO_WAT).unwrap();
    for runtime in runtimes() {
        let mut module = Module::wasm(&Program::compile(&bytes, runtime).unwrap(), &CONFIG).unwrap();
        let (response, fuel) = module.call(9, b"hello").unwrap();
        assert_eq!(response, echo(9, b"hello"), "{runtime:?}");
        assert!(fuel > 0 && fuel < CONFIG.call_fuel, "{runtime:?}: {fuel}");
    }
}

#[test]
fn exports_are_looked_up_by_the_configured_prefix() {
    let bytes = wat::parse_str(ECHO_WAT).unwrap();
    for runtime in runtimes() {
        let program = Program::compile(&bytes, runtime).unwrap();
        let other = Config { export_prefix: "other", ..CONFIG };
        assert!(matches!(Module::wasm(&program, &other), Err(Error::Module(_))), "{runtime:?}");
    }
}

#[test]
fn an_endless_loop_stops_at_the_configured_fuel() {
    let looping = r#"(module
        (memory (export "memory") 1)
        (func (export "demo_alloc") (param i32) (result i32) i32.const 0)
        (func (export "demo_call") (param i32 i32) (result i64) (loop br 0) unreachable))"#;
    let bytes = wat::parse_str(looping).unwrap();
    for runtime in runtimes() {
        let mut module = Module::wasm(&Program::compile(&bytes, runtime).unwrap(), &CONFIG).unwrap();
        assert!(matches!(module.call(0, &[]), Err(Error::OutOfFuel)), "{runtime:?}");
    }
}
