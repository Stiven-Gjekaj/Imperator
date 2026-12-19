//! The strength of a player.

use std::fmt;
use std::str::FromStr;

/// A Lichess blitz rating that Imperator can play at.
///
/// Each rating inside Imperator uses this scale. Only the user interface
/// converts a rating to a different scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Elo(u16);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the Elo must be a number from {} to {}", Elo::MIN, Elo::MAX)]
pub struct EloError;

impl Elo {
    pub const MIN: Elo = Elo(400);
    pub const MAX: Elo = Elo(3000);

    /// The nearest rating that Imperator can play at.
    pub fn nearest(value: i64) -> Elo {
        Elo(value.clamp(i64::from(Elo::MIN.0), i64::from(Elo::MAX.0)) as u16)
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

impl FromStr for Elo {
    type Err = EloError;

    fn from_str(text: &str) -> Result<Elo, EloError> {
        let value: i64 = text.trim().parse().map_err(|_| EloError)?;
        let elo = Elo::nearest(value);
        if i64::from(elo.0) == value {
            Ok(elo)
        } else {
            Err(EloError)
        }
    }
}

impl fmt::Display for Elo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_a_rating_in_the_range() {
        assert_eq!("1500".parse(), Ok(Elo::nearest(1500)));
        assert_eq!("399".parse::<Elo>(), Err(EloError));
        assert_eq!("3001".parse::<Elo>(), Err(EloError));
        assert_eq!("strong".parse::<Elo>(), Err(EloError));
    }

    #[test]
    fn nearest_stays_in_the_range() {
        assert_eq!(Elo::nearest(-5), Elo::MIN);
        assert_eq!(Elo::nearest(99_999), Elo::MAX);
    }
}
