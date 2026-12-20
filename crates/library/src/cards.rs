//! Training cards that come back after some time.

use rusqlite::{OptionalExtension, Row, params};

use crate::{Library, LibraryError, games};

const DAY: i64 = 86_400;

/// The seconds before a card comes back: 1 day, 3 days, 1 week, and 1 month.
pub const STEPS: [i64; 4] = [DAY, 3 * DAY, 7 * DAY, 30 * DAY];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewCard {
    /// Each name is there one time, for example `12/34` for the move 34 of the
    /// game 12.
    pub name: String,
    /// The card goes away with this game.
    pub game: Option<i64>,
    /// The version of the fields of `json`.
    pub version: u32,
    /// The puzzle. The library does not read it.
    pub json: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: i64,
    pub name: String,
    pub game: Option<i64>,
    pub version: u32,
    pub json: String,
    /// The number of correct answers after the last error, from 0 to 4.
    pub step: usize,
    /// `None` is a card that the person knows.
    pub due: Option<i64>,
    pub correct: u32,
    pub errors: u32,
}

const COLUMNS: &str = "c.id, c.name, c.game, c.version, c.json, c.step, c.due, c.correct, c.errors";
/// A card of a deleted game is also away.
const VISIBLE: &str = "cards c LEFT JOIN games g ON g.id = c.game WHERE g.deleted IS NULL";

fn read(row: &Row<'_>) -> rusqlite::Result<Card> {
    Ok(Card {
        id: row.get(0)?,
        name: row.get(1)?,
        game: row.get(2)?,
        version: row.get(3)?,
        json: row.get(4)?,
        step: row.get(5)?,
        due: row.get(6)?,
        correct: row.get(7)?,
        errors: row.get(8)?,
    })
}

impl Library {
    /// Adds a card that comes after the first step. If the name is there, the
    /// puzzle changes and the progress stays. Thus a second review of a game
    /// is safe.
    pub fn add_card(&mut self, new: &NewCard, now: i64) -> Result<Card, LibraryError> {
        serde_json::from_str::<serde_json::Value>(&new.json)?;
        if let Some(game) = new.game {
            games::exists(&self.db, game)?;
        }
        let id = self.db.query_row(
            "INSERT INTO cards (name, game, version, json, step, due)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT (name) DO UPDATE
             SET game = excluded.game, version = excluded.version, json = excluded.json
             RETURNING id",
            params![new.name, new.game, new.version, new.json, now + STEPS[0]],
            |row| row.get(0),
        )?;
        self.card(id)
    }

    pub fn card(&self, id: i64) -> Result<Card, LibraryError> {
        let sql = format!("SELECT {COLUMNS} FROM cards c WHERE c.id = ?1");
        self.db
            .query_row(&sql, [id], read)
            .optional()?
            .ok_or(LibraryError::NoCard(id))
    }

    /// The cards for now, with the oldest first.
    pub fn due_cards(&self, now: i64, limit: usize) -> Result<Vec<Card>, LibraryError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM {VISIBLE} AND c.due <= ?1 ORDER BY c.due, c.id LIMIT ?2"
        );
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut query = self.db.prepare(&sql)?;
        let rows = query.query_map([now, limit], read)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The number of cards for now, and the time of the next card after now.
    pub fn card_plan(&self, now: i64) -> Result<(usize, Option<i64>), LibraryError> {
        let sql = format!(
            "SELECT count(*) FILTER (WHERE c.due <= ?1), min(c.due) FILTER (WHERE c.due > ?1)
             FROM {VISIBLE}"
        );
        let row = |row: &Row<'_>| Ok((row.get(0)?, row.get(1)?));
        Ok(self.db.query_row(&sql, [now], row)?)
    }

    /// Writes an answer. A correct answer goes to the next step, and after the
    /// last step the person knows the card. An error starts again.
    pub fn answer_card(&mut self, id: i64, good: bool, now: i64) -> Result<Card, LibraryError> {
        let db = self.begin()?;
        let step: Option<usize> = db
            .query_row("SELECT step FROM cards WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?;
        let step = step.ok_or(LibraryError::NoCard(id))?;
        let step = if good { (step + 1).min(STEPS.len()) } else { 0 };
        let due = STEPS.get(step).map(|time| now + time);
        db.execute(
            "UPDATE cards SET step = ?2, due = ?3, correct = correct + ?4, errors = errors + ?5
             WHERE id = ?1",
            params![id, step, due, good, !good],
        )?;
        db.commit()?;
        self.card(id)
    }

    /// Removes a card and gives it back for [`Library::put_card`].
    pub fn remove_card(&mut self, id: i64) -> Result<Card, LibraryError> {
        let card = self.card(id)?;
        self.db.execute("DELETE FROM cards WHERE id = ?1", [id])?;
        Ok(card)
    }

    /// Puts a card back with its number and its progress. This is the undo of
    /// [`Library::remove_card`] and of [`Library::answer_card`].
    pub fn put_card(&mut self, card: &Card) -> Result<(), LibraryError> {
        self.db.execute(
            "INSERT OR REPLACE INTO cards
                 (id, name, game, version, json, step, due, correct, errors)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                card.id,
                card.name,
                card.game,
                card.version,
                card.json,
                card.step,
                card.due,
                card.correct,
                card.errors
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{library, running};

    fn new(name: &str) -> NewCard {
        NewCard {
            name: name.into(),
            game: None,
            version: 1,
            json: "{}".into(),
        }
    }

    #[test]
    fn a_card_comes_after_one_day_three_days_one_week_and_one_month() {
        let mut library = library();
        let mut now = 1000;
        let id = library.add_card(&new("a"), now).unwrap().id;
        for days in [1, 3, 7, 30] {
            let due = now + days * DAY;
            assert_eq!(library.due_cards(due - 1, 10).unwrap(), []);
            assert_eq!(library.card_plan(due - 1).unwrap(), (0, Some(due)));
            assert_eq!(library.due_cards(due, 10).unwrap().len(), 1);
            assert_eq!(library.card_plan(due).unwrap(), (1, None));
            now = due + 500;
            library.answer_card(id, true, now).unwrap();
        }
        let card = library.card(id).unwrap();
        assert_eq!((card.step, card.due, card.correct), (4, None, 4));
        assert_eq!(library.card_plan(i64::MAX).unwrap(), (0, None));
    }

    #[test]
    fn an_error_starts_again() {
        let mut library = library();
        let id = library.add_card(&new("a"), 0).unwrap().id;
        library.answer_card(id, true, 0).unwrap();
        let before = library.answer_card(id, true, 0).unwrap();
        assert_eq!(before.due, Some(7 * DAY));
        let after = library.answer_card(id, false, 50).unwrap();
        assert_eq!((after.step, after.due), (0, Some(50 + DAY)));
        assert_eq!((after.correct, after.errors), (2, 1));
        library.put_card(&before).unwrap();
        assert_eq!(library.card(id).unwrap(), before);
    }

    #[test]
    fn the_same_name_keeps_the_progress() {
        let mut library = library();
        let id = library.add_card(&new("a"), 0).unwrap().id;
        library.answer_card(id, true, 0).unwrap();
        let again = NewCard {
            json: "[2]".into(),
            ..new("a")
        };
        let card = library.add_card(&again, 999).unwrap();
        assert_eq!((card.id, card.step, &*card.json), (id, 1, "[2]"));
        assert_eq!(card.due, Some(3 * DAY));
    }

    #[test]
    fn the_oldest_card_comes_first() {
        let mut library = library();
        for (name, now) in [("b", 5), ("a", 9), ("c", 1)] {
            library.add_card(&new(name), now).unwrap();
        }
        let cards = library.due_cards(2 * DAY, 2).unwrap();
        let names: Vec<_> = cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["c", "b"]);
    }

    #[test]
    fn a_card_goes_away_with_its_game_and_a_remove_has_an_undo() {
        let mut library = library();
        let game = running(&mut library, "");
        let card = NewCard {
            game: Some(game),
            ..new("a")
        };
        let card = library.add_card(&card, 0).unwrap();
        library.delete(&[game], 0).unwrap();
        assert_eq!(library.due_cards(DAY, 9).unwrap(), []);
        library.undelete(&[game]).unwrap();
        assert_eq!(library.due_cards(DAY, 9).unwrap()[0], card);
        assert_eq!(library.remove_card(card.id).unwrap(), card);
        assert!(matches!(
            library.answer_card(card.id, true, 0),
            Err(LibraryError::NoCard(_))
        ));
        library.put_card(&card).unwrap();
        assert_eq!(library.card(card.id).unwrap(), card);
        library.delete(&[game], 0).unwrap();
        library.purge(1).unwrap();
        assert!(library.card(card.id).is_err());
    }
}
