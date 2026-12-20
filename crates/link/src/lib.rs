//! Plays a game between two computers.
//!
//! [`open`] starts a thread and gives a [`Link`]: commands go in, events come
//! out. The two programs connect directly or through an encrypted relay.
//!
//! The host puts all acts in one order. Each program plays them in its own
//! `Match`, and looks at each move, each offer, and each clock. Thus the two
//! programs always have the same record, and no program trusts the other one.

mod invite;
mod net;
mod people;
mod session;
mod table;
mod wire;

pub use invite::{Invite, Purpose};
pub use net::{Config, Link, Network, Start, open};
pub use people::{Address, Friend, Friends, Identity, Key, NAME_LIMIT, Person};
pub use session::{AWAY_LIMIT, AWAY_TIMES, Board, Closed, Command, Event, SavedLink};
pub use table::Score;
pub use wire::{CHAT_LIMIT, FirstColor, Party, Settings};

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("this text is not an invite")]
    Invite,
    #[error("the invite is damaged; copy all of it again")]
    Damaged,
    #[error("a different version of Imperator made this invite")]
    InviteForm,
    #[error("this text is not the key of a person")]
    Key,
    #[error("this is your own invite; send it to the other person")]
    Own,
    #[error("the address of the relay is not valid; write it as https://relay.example.org")]
    Relay,
    #[error("a link with a relay only needs a relay")]
    NoRelay,
    #[error("the settings are not valid: {0}")]
    Settings(&'static str),
    #[error("the saved link cannot continue: {0}")]
    Saved(String),
    #[error("the system cannot start a thread: {0}")]
    Thread(std::io::Error),
}
