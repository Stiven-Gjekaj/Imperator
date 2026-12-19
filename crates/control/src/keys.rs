//! The keys that pause and stop the program in each window.

/// What the user asks for with the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Escape.
    Pause,
    /// Escape together with Shift.
    Quit,
}

#[cfg(any(target_os = "macos", windows))]
mod system {
    use device_query::{DeviceQuery, DeviceState, Keycode};

    use super::Press;

    /// The keyboard of this computer.
    pub struct Keys(DeviceState);

    impl Keys {
        /// Returns `None` if the program is not permitted to read the keys.
        pub fn open() -> Option<Keys> {
            #[cfg(target_os = "macos")]
            return DeviceState::checked_new().map(Keys);
            #[cfg(not(target_os = "macos"))]
            return Some(Keys(DeviceState::new()));
        }

        /// The keys that the user holds now.
        pub fn press(&self) -> Option<Press> {
            let keys = self.0.get_keys();
            let shift = [Keycode::LShift, Keycode::RShift];
            if !keys.contains(&Keycode::Escape) {
                None
            } else if shift.iter().any(|key| keys.contains(key)) {
                Some(Press::Quit)
            } else {
                Some(Press::Pause)
            }
        }

        /// The left button of the mouse is down.
        pub fn button(&self) -> bool {
            let buttons = self.0.get_mouse().button_pressed;
            buttons.get(1).copied().unwrap_or(false)
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::Press;

    /// This system has no keyboard that the program can read.
    pub enum Keys {}

    impl Keys {
        pub fn open() -> Option<Keys> {
            None
        }

        pub fn press(&self) -> Option<Press> {
            match *self {}
        }

        pub fn button(&self) -> bool {
            match *self {}
        }
    }
}

pub use system::Keys;
