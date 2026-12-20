//! The messages for a report about a problem. They stay on this computer.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const LINES: usize = 200;
const LARGEST: u64 = 1 << 18;

static LAST: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static FILE: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Writes all messages to this file too, and also a crash.
pub fn start(path: &Path) {
    // A long file of older starts helps nobody.
    if fs::metadata(path).is_ok_and(|file| file.len() > LARGEST) {
        let _ = fs::rename(path, path.with_extension("old.log"));
    }
    let _ = FILE.set(path.to_path_buf());
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |problem| {
        say(format!("crash: {problem}"));
        usual(problem);
    }));
}

pub fn say(text: impl Into<String>) {
    let text = text.into();
    eprintln!("{text}");
    if let Some(path) = FILE.get()
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(file, "{text}");
    }
    // A crash of a different thread must not stop the report.
    let mut last = LAST.lock().unwrap_or_else(|error| error.into_inner());
    if last.len() == LINES {
        last.pop_front();
    }
    last.push_back(text);
}

/// The end of the file, with the crash of the start before.
pub fn last() -> String {
    let file = FILE.get().and_then(|path| fs::read_to_string(path).ok());
    let text = file.unwrap_or_else(|| {
        let last = LAST.lock().unwrap_or_else(|error| error.into_inner());
        last.iter().map(|line| format!("{line}\n")).collect()
    });
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(LINES)..].join("\n")
}

/// Takes the name of the person out of each path.
pub fn scrub(text: &str) -> String {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
    match home {
        Ok(home) if home.len() > 1 => text.replace(&home, "~"),
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_no_name_of_a_person() {
        let Ok(home) = std::env::var("HOME") else {
            return;
        };
        assert_eq!(scrub(&format!("{home}/x has a fault")), "~/x has a fault");
    }

    #[test]
    fn the_report_has_the_last_messages() {
        for number in 0..LINES + 5 {
            say(format!("message {number}"));
        }
        let last = last();
        assert!(last.ends_with(&format!("message {}", LINES + 4)));
        assert!(!last.contains("message 1\n"));
    }
}
