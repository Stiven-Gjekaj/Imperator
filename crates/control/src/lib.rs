//! Moves the pieces on the screen with the mouse.

mod hand;
mod keys;
mod mouse;
mod path;
pub mod permission;

pub use hand::{Gesture, Hand, Method, Speed};
pub use keys::{Keys, Press};
pub use mouse::{Mouse, MouseError, SystemMouse};
pub use path::Point;
