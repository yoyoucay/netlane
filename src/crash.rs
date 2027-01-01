//! Keeps a note about a crash for the report, because the window has no console to print it to.

use std::{fs, panic, path::PathBuf, thread};

use chrono::Local;

use crate::sys;

fn path() -> Option<PathBuf> {
    sys::config_dir().map(|dir| dir.join("netlane").join("crash.txt"))
}

/// `tell` runs when the crash ends the program, and not when only one task of it has failed.
pub fn watch(tell: fn()) {
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |crash| {
        print(crash);
        let place = crash
            .location()
            .map_or_else(|| "an unknown place".into(), ToString::to_string);
        keep(crash.payload_as_str().unwrap_or("no reason"), &place);
        if thread::current().name() == Some("main") {
            tell();
        }
    }));
}

/// Best effort: there is nobody left to tell about a second problem.
fn keep(reason: &str, place: &str) {
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(path, note(reason, place));
}

fn note(reason: &str, place: &str) -> String {
    const LONGEST: usize = 300;
    let reason: String = reason.chars().take(LONGEST).collect();
    format!(
        "{}, version {}: {} ({place})",
        Local::now().format("%Y-%m-%d %H:%M"),
        env!("CARGO_PKG_VERSION"),
        reason.replace(['\n', '\r'], " "),
    )
}

pub fn last() -> Option<String> {
    let bytes = fs::read(path()?).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_one_short_line() {
        let note = note(&"two\nlines ".repeat(200), "src/a.rs:1:2");
        assert!(note.ends_with("(src/a.rs:1:2)"));
        assert!(!note.contains('\n') && note.len() < 400);
    }
}
