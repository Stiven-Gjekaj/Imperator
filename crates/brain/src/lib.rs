//! Chooses a move for an Elo level from Maia-3 and Stockfish.

pub mod policy;
mod style;

pub use policy::Tier;
pub use style::{Calibration, CalibrationError, Level, Style};
