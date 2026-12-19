//! Moves the pieces on the screen with the mouse.

mod hand;
mod mouse;
mod path;

pub use hand::{Gesture, Hand, Method, Speed};
pub use mouse::{Mouse, MouseError, SystemMouse};
pub use path::Point;
