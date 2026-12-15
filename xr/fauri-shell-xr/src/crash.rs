//! Keeps the reason of a crash: on the headset a panic ends the game's thread, the system
//! reports "not responding" and logcat (where the message went) is overwritten within minutes.
//! The message is also appended to `panic.txt` in the app's external files directory:
//!
//! `adb shell cat /sdcard/Android/data/<package>/files/panic.txt`
//!
//! and the next start repeats the file's last lines in the log.

use std::io::Write as _;
use std::path::PathBuf;

/// Lines of the file repeated in the log at start-up.
const REPEATED_LINES: usize = 12;

fn file() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        bevy::android::ANDROID_APP.get()?.external_data_path().map(|dir| dir.join("panic.txt"))
    }
    #[cfg(not(target_os = "android"))]
    None
}

/// Call first thing: every later panic is written to the file, then handled as before.
pub fn install() {
    let Some(path) = file() else { return };
    if let Ok(earlier) = std::fs::read_to_string(&path) {
        let lines: Vec<&str> = earlier.lines().collect();
        for line in &lines[lines.len().saturating_sub(REPEATED_LINES)..] {
            // Before Bevy's logger exists: standard error goes to logcat too.
            eprintln!("earlier panic: {line}");
        }
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let thread = std::thread::current();
        if let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(out, "[unix {seconds}] thread {:?}: {info}", thread.name().unwrap_or("?"));
        }
        previous(info);
    }));
}
