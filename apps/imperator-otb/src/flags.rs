//! What the user asks for with the keys and the mouse.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use imperator_control::{Keys, Press};

/// Each thread has a copy of the same flags.
#[derive(Clone, Debug, Default)]
pub struct Flags {
    /// The program must not move the mouse.
    pub pause: Arc<AtomicBool>,
    /// The program must stop.
    pub quit: Arc<AtomicBool>,
    /// The left button of the mouse is down.
    pub button: Arc<AtomicBool>,
    /// After a new game or a large change of the board, the program continues
    /// and plays the side at the bottom.
    pub live: Arc<AtomicBool>,
    /// The last picture does not show the position of the game.
    pub(crate) doubt: Arc<AtomicBool>,
}

/// The time between two looks at the keys.
const TICK: Duration = Duration::from_millis(15);

impl Flags {
    pub fn paused(&self) -> bool {
        self.pause.load(Ordering::Relaxed)
    }

    pub fn stopped(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    pub fn live(&self) -> bool {
        self.live.load(Ordering::Relaxed)
    }

    pub(crate) fn doubts(&self) -> bool {
        self.doubt.load(Ordering::Relaxed)
    }

    /// Reads the keys in a different thread. Returns false if the system does
    /// not permit it.
    pub fn listen(&self) -> bool {
        let (answer, ready) = crossbeam_channel::bounded(1);
        let flags = self.clone();
        std::thread::spawn(move || {
            let keys = Keys::open();
            let _ = answer.send(keys.is_some());
            let Some(keys) = keys else { return };
            let mut before = None;
            while !flags.stopped() {
                let press = keys.press();
                flags.change(before, press);
                before = press;
                flags.button.store(keys.button(), Ordering::Relaxed);
                std::thread::sleep(TICK);
            }
        });
        ready.recv().unwrap_or(false)
    }

    /// Escape pauses the program, and the next Escape starts it again.
    fn change(&self, before: Option<Press>, press: Option<Press>) {
        match press {
            Some(Press::Quit) => {
                // The pause stops a movement of the mouse.
                self.pause.store(true, Ordering::Relaxed);
                self.quit.store(true, Ordering::Relaxed);
            }
            Some(Press::Pause) if before.is_none() => {
                self.pause.fetch_xor(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_long_press_changes_the_pause_one_time() {
        let flags = Flags::default();
        let pause = Some(Press::Pause);
        for (before, press, paused) in [
            (None, pause, true),
            (pause, pause, true),
            (pause, None, true),
            (None, pause, false),
        ] {
            flags.change(before, press);
            assert_eq!(flags.paused(), paused);
        }
        flags.change(None, Some(Press::Quit));
        assert!(flags.paused() && flags.stopped());
    }
}
