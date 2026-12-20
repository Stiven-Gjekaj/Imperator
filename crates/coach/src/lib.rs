//! Turns the analysis of a game into lessons and training.
//!
//! [`Reviewer`] makes a [`Review`] move by move. The other modules make the
//! training from the reviews. No text comes from a language model.

pub mod accuracy;
pub mod endgame;
pub mod explain;
pub mod guess;
pub mod lichess;
pub mod opening;
pub mod phase;
pub mod plan;
pub mod puzzle;
pub mod rating;
pub mod review;
pub mod speech;
#[cfg(test)]
mod testing;
pub mod time;
pub mod trends;

pub use imperator_analysis::{AnalysisError, Cancel, Quality};
pub use puzzle::Puzzle;
pub use review::{MoveReview, Review, Reviewer, Setup, Side, Sides};

#[derive(Debug, thiserror::Error)]
pub enum CoachError {
    #[error(transparent)]
    Game(#[from] imperator_core::GameError),
    #[error("the puzzle is not valid: {0}")]
    Puzzle(String),
    #[error("cannot read the puzzles: {0}")]
    Read(#[from] std::io::Error),
    #[error("line {0} of the puzzles is not valid: {1}")]
    Database(usize, String),
}
