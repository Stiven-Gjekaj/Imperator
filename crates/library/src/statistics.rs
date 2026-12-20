//! The results of the person.

use std::collections::BTreeMap;

use rusqlite::params_from_iter;
use shakmaty::Color;

use crate::games::{Points, to_color};
use crate::search::Filter;
use crate::{Library, LibraryError, openings};

/// The results of some games.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
}

impl Score {
    pub fn games(&self) -> u32 {
        self.wins + self.draws + self.losses
    }

    /// The part of the points, from 0 to 1. `None` is a score with no game.
    pub fn rate(&self) -> Option<f64> {
        let points = f64::from(self.wins) + f64::from(self.draws) / 2.0;
        (self.games() > 0).then(|| points / f64::from(self.games()))
    }

    fn add(&mut self, points: Points, count: u32) {
        match points {
            Points::Win => self.wins += count,
            Points::Draw => self.draws += count,
            Points::Loss => self.losses += count,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Statistics {
    pub total: Score,
    /// For each level of Imperator, with the lowest first. A game with no
    /// level is only in the other parts.
    pub levels: Vec<(u16, Score)>,
    /// For each opening without its variation, with the most games first.
    /// `None` is a game with no name.
    pub openings: Vec<(Option<String>, Score)>,
    pub white: Score,
    pub black: Score,
}

impl Library {
    /// Counts the games of the filter that have a result and a side of the
    /// person.
    pub fn statistics(&self, filter: &Filter) -> Result<Statistics, LibraryError> {
        let condition = filter.condition(&self.db)?;
        let mut query = self.db.prepare(&format!(
            "SELECT g.level, g.opening, g.side, g.points, count(*) FROM games g
             WHERE {} AND g.points IS NOT NULL AND g.side IS NOT NULL
             GROUP BY g.level, g.opening, g.side, g.points",
            condition.sql
        ))?;
        let mut rows = query.query(params_from_iter(&condition.values))?;
        let mut result = Statistics::default();
        let mut levels: BTreeMap<u16, Score> = BTreeMap::new();
        let mut names: BTreeMap<Option<String>, Score> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let Some(points) = Points::from_number(row.get(3)?) else {
                continue;
            };
            let count = row.get(4)?;
            result.total.add(points, count);
            if let Some(level) = row.get(0)? {
                levels.entry(level).or_default().add(points, count);
            }
            let name: Option<String> = row.get(1)?;
            let family = name.map(|name| openings::family(&name).to_string());
            names.entry(family).or_default().add(points, count);
            match to_color(row.get(2)?) {
                Color::White => result.white.add(points, count),
                Color::Black => result.black.add(points, count),
            }
        }
        result.levels = levels.into_iter().collect();
        result.openings = names.into_iter().collect();
        // The sort is stable, so equal numbers stay in the order of the names.
        let games = |(_, score): &(Option<String>, Score)| std::cmp::Reverse(score.games());
        result.openings.sort_by_key(games);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{finished, library};

    #[test]
    fn counts_by_level_opening_and_color() {
        let mut library = library();
        finished(&mut library, Color::White, Some(1200), "white", "e2e4 c7c5");
        finished(
            &mut library,
            Color::White,
            Some(1200),
            "draw",
            "e2e4 c7c5 g1f3",
        );
        finished(
            &mut library,
            Color::Black,
            Some(900),
            "white",
            "d2d4 d7d5 c2c4",
        );
        finished(&mut library, Color::Black, None, "black", "");
        let hidden = finished(&mut library, Color::Black, Some(900), "black", "");
        library.delete(&[hidden], 0).unwrap();

        let score = |wins, draws, losses| Score {
            wins,
            draws,
            losses,
        };
        let result = library.statistics(&Filter::default()).unwrap();
        assert_eq!(result.total, score(2, 1, 1));
        assert_eq!(
            result.levels,
            [(900, score(0, 0, 1)), (1200, score(1, 1, 0))]
        );
        assert_eq!(
            result.openings,
            [
                (Some("Sicilian Defense".into()), score(1, 1, 0)),
                (None, score(1, 0, 0)),
                (Some("Queen's Gambit".into()), score(0, 0, 1)),
            ]
        );
        assert_eq!(result.white, score(1, 1, 0));
        assert_eq!(result.black, score(1, 0, 1));
        assert_eq!(result.total.rate(), Some(0.625));
        assert_eq!(Score::default().rate(), None);

        let filter = Filter {
            side: Some(Color::White),
            ..Filter::default()
        };
        let result = library.statistics(&filter).unwrap();
        assert_eq!(result.total, score(1, 1, 0));
    }

    #[test]
    fn a_game_that_runs_does_not_count() {
        let mut library = library();
        crate::testing::running(&mut library, "e2e4");
        let result = library.statistics(&Filter::default()).unwrap();
        assert_eq!(result, Statistics::default());
    }
}
