//! What the application asks of the system: to open a page or a folder.

use std::path::Path;
use std::process::{Command, Stdio};

/// Opens a page in the browser of the person. The address comes from this
/// program and never from a file or a message.
pub fn open_page(address: &'static str) {
    open(address);
}

/// Opens a game on Lichess. The address comes from the puzzle database, so it
/// can have only the characters of such an address.
pub fn open_lichess_game(address: &str) {
    if is_lichess_game(address) {
        open(address);
    }
}

fn is_lichess_game(address: &str) -> bool {
    let game = address.strip_prefix("https://lichess.org/");
    game.is_some_and(|game| {
        let plain = |one: char| one.is_ascii_alphanumeric() || one == '/' || one == '#';
        !game.is_empty() && game.chars().all(plain)
    })
}

pub fn open_folder(path: &Path) {
    open(path);
}

fn open(target: impl AsRef<std::ffi::OsStr>) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let child = Command::new(program)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match child {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => crate::log::say(format!("{program} does not start: {error}")),
    }
}

/// The day and the time at this place, for example `2026-12-20` and
/// `18:05:30`. The argument is in seconds after 1970.
pub fn local(seconds: i64) -> (String, String) {
    let Some(moment) = chrono::DateTime::from_timestamp(seconds, 0) else {
        return Default::default();
    };
    let moment = moment.with_timezone(&chrono::Local);
    (
        moment.format("%Y-%m-%d").to_string(),
        moment.format("%H:%M:%S").to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_game_on_lichess_opens() {
        assert!(is_lichess_game("https://lichess.org/787zsVup/black#48"));
        for address in [
            "https://lichess.org/",
            "https://lichess.org.example.com/a",
            "https://lichess.org/a?b=c",
            "https://lichess.org/a b",
            "file:///a",
        ] {
            assert!(!is_lichess_game(address), "{address}");
        }
    }
}
