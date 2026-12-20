//! What can go wrong. No text here has a token in it.

use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum LichessError {
    #[error("this text is not a token of Lichess")]
    TokenForm,
    #[error("the key store of the system does not operate: {0}")]
    Store(String),
    #[error("Lichess does not accept the token; make a new one")]
    Refused,
    #[error("the token does not have the permission to play as a bot")]
    Permission,
    #[error("Lichess asks for a pause; try again in {} seconds", .0.as_secs().max(1))]
    TooMany(Duration),
    #[error("Lichess does not find this")]
    NotFound,
    #[error("Lichess says: {0}")]
    Said(String),
    #[error("the connection with Lichess does not operate: {0}")]
    Network(&'static str),
    #[error("Imperator does not understand the answer of Lichess")]
    Answer,
    #[error("this text is not a user name of Lichess")]
    Name,
    #[error("the settings are not valid: {0}")]
    Settings(&'static str),
    #[error("the typed name is not the name of the account")]
    NotConfirmed,
    #[error("this account has games, so it cannot become a bot; make a new account")]
    HasGames,
    #[error("the system cannot start a thread: {0}")]
    Thread(std::io::Error),
}
