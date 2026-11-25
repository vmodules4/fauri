//! `pack`: make keys, build, verify, serve and fetch content packs.

mod args;
mod commands;

use std::process::ExitCode;

const USAGE: &str = "\
usage:
  pack keygen <secret-key-file> <public-key-file>
  pack build  <source-dir> <out-dir> --name <text> --version <u32> --key <secret-key-file> [--requires <client level>]
  pack verify <pack-dir> --pub <public-key-file>
  pack serve  <pack-dir> [--addr 0.0.0.0:47332]
  pack fetch  <host:port | http(s)://url> <cache-dir> --pub <public-key-file>
  pack prune  <cache-dir> --pub <public-key-file> [--keep 2]";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = words.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = match command.as_str() {
        "keygen" => commands::keygen(rest),
        "build" => commands::build(rest),
        "verify" => commands::verify(rest),
        "serve" => commands::serve(rest),
        "fetch" => commands::fetch(rest),
        "prune" => commands::prune(rest),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command `{other}`\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("pack: {why}");
            ExitCode::FAILURE
        }
    }
}
