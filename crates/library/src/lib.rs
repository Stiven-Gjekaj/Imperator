//! Keeps the games, the reviews, the puzzles, and the settings.
//!
//! All data is in one SQLite file. A [`Library`] is the connection to it. It
//! can move to a different thread, and the window thread must not use it.
//!
//! The crate does not read a clock. Each time is in seconds after 1970 in UTC,
//! and the caller gives it.

pub mod openings;
