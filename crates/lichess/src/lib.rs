//! Plays on Lichess as a bot account.
//!
//! Imperator plays on Lichess only as an account that has the title BOT. The
//! facts about the interface of Lichess are in `docs/lichess.md`.

mod account;
mod challenge;
mod error;
mod follow;
mod games;
mod http;
#[cfg(test)]
mod testing;
mod token;

pub use account::{Account, Check, OnlineBot, PROFILE, TOKEN_PAGE, check, online_bots, upgrade};
pub use challenge::{Challenge, Filter, Offer, Refusal, Rival};
pub use error::LichessError;
pub use follow::{Board, Over};
pub use games::{GAMES_LIMIT, Games, Import, games_of};
pub use http::Site;
pub use token::{MemoryStore, SystemStore, Token, TokenStore};
