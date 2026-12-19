//! Shows Imperator as an engine that speaks UCI.

mod clock;
mod command;
mod settings;

pub use clock::{Clock, Wait};
pub use command::{Command, Go};
pub use settings::{SettingError, Settings};
