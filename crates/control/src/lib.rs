//! Moves the pieces on the screen with the mouse.

mod mouse;
mod path;

pub use mouse::{Mouse, MouseError, SystemMouse};
pub use path::{Point, near, path, step};
