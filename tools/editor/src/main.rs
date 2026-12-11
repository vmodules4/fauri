//! The engine's editor on a project without its game's code:
//!
//!   cargo run --manifest-path engine/Cargo.toml -p eng-editor-app -- --project <folder with project.ron>
//!
//! A project whose `project.ron` names its own editor package is opened with that one instead
//! (the hub, `eng-hub`, chooses). See `eng_editor` for the window and the command line.

fn main() -> std::process::ExitCode {
    match eng_editor::run(|_| {}) {
        bevy_exit if bevy_exit.is_success() => std::process::ExitCode::SUCCESS,
        _ => std::process::ExitCode::FAILURE,
    }
}
