//! The mouse of this computer.

use std::time::Duration;

use crate::path::Point;

#[derive(Debug, thiserror::Error)]
pub enum MouseError {
    #[error(
        "this program is not permitted to move the mouse. On macOS, permit it in \
         System Settings, Privacy & Security, Accessibility"
    )]
    NotPermitted,
    #[error("cannot move the mouse: {0}")]
    System(String),
    #[error("this program cannot move the mouse on this system")]
    NotSupported,
    /// The user stopped the movement.
    #[error("the user stopped the mouse")]
    Stopped,
}

/// Something that moves and clicks.
pub trait Mouse {
    fn place(&mut self) -> Result<Point, MouseError>;
    fn move_to(&mut self, to: Point) -> Result<(), MouseError>;
    fn press(&mut self) -> Result<(), MouseError>;
    fn release(&mut self) -> Result<(), MouseError>;
    fn wait(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

#[cfg(any(target_os = "macos", windows))]
mod system {
    use enigo::Mouse as _;
    use enigo::{Button, Coordinate, Direction, Enigo, InputError, NewConError, Settings};

    use super::{Mouse, MouseError, Point};

    pub struct SystemMouse(Enigo);

    impl From<InputError> for MouseError {
        fn from(error: InputError) -> MouseError {
            MouseError::System(error.to_string())
        }
    }

    impl SystemMouse {
        pub fn open() -> Result<SystemMouse, MouseError> {
            match Enigo::new(&Settings::default()) {
                Ok(enigo) => Ok(SystemMouse(enigo)),
                Err(NewConError::NoPermission) => Err(MouseError::NotPermitted),
                Err(error) => Err(MouseError::System(error.to_string())),
            }
        }
    }

    impl Mouse for SystemMouse {
        fn place(&mut self) -> Result<Point, MouseError> {
            let (x, y) = self.0.location()?;
            Ok((x as f32, y as f32))
        }

        fn move_to(&mut self, to: Point) -> Result<(), MouseError> {
            let (x, y) = (to.0.round() as i32, to.1.round() as i32);
            Ok(self.0.move_mouse(x, y, Coordinate::Abs)?)
        }

        fn press(&mut self) -> Result<(), MouseError> {
            Ok(self.0.button(Button::Left, Direction::Press)?)
        }

        fn release(&mut self) -> Result<(), MouseError> {
            Ok(self.0.button(Button::Left, Direction::Release)?)
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::{Mouse, MouseError, Point};

    /// This system has no mouse that the program can move.
    pub enum SystemMouse {}

    impl SystemMouse {
        pub fn open() -> Result<SystemMouse, MouseError> {
            Err(MouseError::NotSupported)
        }
    }

    impl Mouse for SystemMouse {
        fn place(&mut self) -> Result<Point, MouseError> {
            match *self {}
        }

        fn move_to(&mut self, _: Point) -> Result<(), MouseError> {
            match *self {}
        }

        fn press(&mut self) -> Result<(), MouseError> {
            match *self {}
        }

        fn release(&mut self) -> Result<(), MouseError> {
            match *self {}
        }
    }
}

pub use system::SystemMouse;
