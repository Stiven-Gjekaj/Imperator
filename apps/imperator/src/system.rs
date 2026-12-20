//! What the application asks of the system: to open a page or a folder.

use std::path::Path;
use std::process::{Command, Stdio};

/// Opens a page in the browser of the person. The address comes from this
/// program and never from a file or a message.
pub fn open_page(address: &'static str) {
    open(address);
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
