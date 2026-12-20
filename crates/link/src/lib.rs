//! Plays a game between two computers.

mod invite;
mod people;
mod session;
mod table;
mod wire;

pub use invite::{Invite, Purpose};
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
}
