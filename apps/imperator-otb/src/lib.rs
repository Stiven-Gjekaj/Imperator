//! Plays on a board on the screen with the mouse.
//!
//! One thread takes pictures, one thread reads them, and the main thread
//! chooses the moves and moves the mouse.

mod eyes;
mod flags;
mod players;
mod table;

pub use eyes::{Event, Eyes, Place, Start, What, open};
pub use flags::Flags;
pub use players::{Clock, Players};
pub use table::{Mind, Note, Table};
