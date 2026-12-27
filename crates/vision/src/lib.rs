//! Reads a chess board from the screen.

mod capture;
mod gray;
mod grid;
mod patch;
pub mod permission;
mod scan;
mod templates;
mod tracker;

pub use capture::{Area, CaptureError, Display, Screen};
pub use grid::Grid;
pub use scan::{Hint, jump, other_turn, scan};
pub use templates::{TemplateError, Templates};
pub use tracker::{Seen, Tracker};

use image::RgbaImage;
use shakmaty::{Board, Color, Square};

/// Reads a board one time. The error is a square that shows something that
/// is not a piece of the theme.
pub fn read(
    image: &RgbaImage,
    grid: &Grid,
    bottom: Color,
    templates: &Templates,
) -> Result<Board, Square> {
    templates.read(&patch::patches(image, grid, bottom))
}
