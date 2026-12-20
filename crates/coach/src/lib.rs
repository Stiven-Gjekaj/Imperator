//! Turns the analysis of a game into lessons and training.

pub mod accuracy;
pub mod explain;
pub mod phase;
pub mod rating;
pub mod review;
#[cfg(test)]
mod testing;
pub mod time;

pub use review::{Review, Reviewer, Setup, Side, Sides};
