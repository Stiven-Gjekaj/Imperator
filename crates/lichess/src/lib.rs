//! Plays on Lichess as a bot account.
//!
//! Imperator plays on Lichess only as an account that has the title BOT. The
//! facts about the interface of Lichess are in `docs/lichess.md`.

mod error;
mod token;

pub use error::LichessError;
pub use token::{MemoryStore, SystemStore, Token, TokenStore};
