//! Reads a text aloud with the voice of the system.

use std::io::Write;
use std::process::{Child, Command, Stdio};

/// The program of the system. It gets the text through its input, so the text
/// is never a part of a command.
fn command() -> Command {
    if cfg!(target_os = "macos") {
        let mut say = Command::new("/usr/bin/say");
        say.args(["-f", "-"]);
        say
    } else if cfg!(windows) {
        let mut shell = Command::new("powershell");
        shell.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Add-Type -AssemblyName System.Speech; \
             (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak([Console]::In.ReadToEnd())",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const NO_WINDOW: u32 = 0x0800_0000;
            shell.creation_flags(NO_WINDOW);
        }
        shell
    } else {
        let mut say = Command::new("spd-say");
        say.args(["--pipe-mode", "--wait"]);
        say
    }
}

/// One text at a time: a new text stops the one before it.
#[derive(Default)]
pub struct Voice {
    speaks: Option<Child>,
}

impl Voice {
    pub fn say(&mut self, text: &str) -> std::io::Result<()> {
        self.stop();
        let mut child = command()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut input) = child.stdin.take() {
            input.write_all(text.as_bytes())?;
        }
        self.speaks = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.speaks.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.stop();
    }
}
