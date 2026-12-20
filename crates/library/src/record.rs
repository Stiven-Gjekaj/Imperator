//! Reads a game as a record for a PGN file.

use std::time::Duration;

use imperator_core::pgn::{Note, Record, Records};
use imperator_match::{Reason, Saved};
use rusqlite::OptionalExtension;
use shakmaty::Color;

use crate::games::{self, COLUMNS, Source, Summary, summary};
use crate::{Library, LibraryError, date};

impl Library {
    /// The game with its tags, its clocks, and the notes of the person. An
    /// imported game also has all that its file said.
    pub fn record(&self, id: i64) -> Result<Record, LibraryError> {
        let sql = format!(
            "SELECT {COLUMNS}, g.fen, g.moves, g.saved, g.pgn, g.site FROM games g WHERE g.id = ?1"
        );
        let row = self.db.query_row(&sql, [id], |row| {
            let texts: (String, String) = (row.get("fen")?, row.get("moves")?);
            let saved: Option<String> = row.get("saved")?;
            let pgn: Option<String> = row.get("pgn")?;
            Ok((summary(row)?, texts, saved, (pgn, row.get("site")?)))
        });
        let row: Option<(_, _, _, (_, Option<String>))> = row.optional()?;
        let (game, (fen, moves), saved, (pgn, site)) = row.ok_or(LibraryError::NoGame(id))?;
        let mut record = match pgn {
            Some(pgn) => {
                let bad = |problem: String| LibraryError::BadGame { id, problem };
                Records::new(pgn.as_bytes())
                    .next()
                    .ok_or_else(|| bad("its text is empty".into()))?
                    .map_err(|error| bad(error.to_string()))?
            }
            None => {
                let saved = saved.map(|text| serde_json::from_str(&text)).transpose()?;
                let mut record = Record {
                    game: games::replay(id, &fen, &moves)?,
                    ..Record::default()
                };
                describe(&mut record, &game, saved.as_ref());
                if let Some(site) = site {
                    record.set_tag("Site", site);
                }
                record
            }
        };
        for (ply, text) in self.notes(id)? {
            add_note(&mut record, ply, &text);
        }
        Ok(record)
    }
}

fn describe(record: &mut Record, game: &Summary, saved: Option<&Saved>) {
    let event = match game.source {
        Source::Imperator | Source::Watch => "Game against Imperator",
        Source::Local => "Game at one computer",
        Source::Friend => "Game against a friend",
        Source::Lichess => "Lichess game",
        Source::Import => "?",
    };
    let moment = game.date.map(date::write);
    let day = moment.as_ref().map_or("????.??.??", |(day, _)| day);
    record.set_tag("Event", event);
    record.set_tag("Site", "?");
    record.set_tag("Date", day);
    record.set_tag("Round", "?");
    record.set_tag("White", &*game.white);
    record.set_tag("Black", &*game.black);
    record.set_outcome(game.result);
    if let Some((day, time)) = &moment {
        record.set_tag("UTCDate", &**day);
        record.set_tag("UTCTime", &**time);
    }
    // The level is an Elo, but the person has none.
    if let (Some(level), Some(side)) = (game.level, game.side) {
        let tag = match side {
            Color::White => "BlackElo",
            Color::Black => "WhiteElo",
        };
        record.set_tag(tag, level.to_string());
    }
    if let Some(eco) = &game.eco {
        record.set_tag("ECO", &**eco);
    }
    if let Some(opening) = &game.opening {
        record.set_tag("Opening", &**opening);
    }
    if let Some(saved) = saved {
        // PGN has one tag for the two sides. Different clocks have no form.
        match saved.controls {
            [Some(white), Some(black)] if white == black => {
                record.set_tag("TimeControl", white.to_string());
            }
            [None, None] => record.set_tag("TimeControl", "-"),
            _ => record.set_tag("TimeControl", "?"),
        }
        let moves = record.game.moves().len();
        record.clocks = saved.clocks.clone();
        record.clocks.resize(moves, None::<Duration>);
    }
    let termination = match game.reason {
        Some(Reason::Time) => "time forfeit",
        Some(Reason::Abandoned) => "abandoned",
        Some(_) => "normal",
        None if game.running => "unterminated",
        None => return,
    };
    record.set_tag("Termination", termination);
}

/// Adds a note of the person after the comment of the file.
fn add_note(record: &mut Record, ply: usize, text: &str) {
    let note = match ply.checked_sub(1) {
        None => &mut record.start,
        Some(index) if index < record.game.moves().len() => {
            if record.notes.len() <= index {
                record.notes.resize(index + 1, Note::default());
            }
            &mut record.notes[index]
        }
        Some(_) => return,
    };
    if !note.comment.is_empty() {
        note.comment.push(' ');
    }
    note.comment.push_str(text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::NewGame;
    use crate::testing::{library, saved};
    use imperator_match::TimeControl;

    #[test]
    fn a_game_that_we_played_has_the_usual_tags() {
        let mut library = library();
        let control = TimeControl {
            start: Duration::from_secs(300),
            increment: Duration::from_secs(3),
        };
        let mut state = saved("e2e4 c7c5");
        state.controls = [Some(control); 2];
        state.clocks = vec![Some(Duration::from_secs(299)), None];
        state.ending = Some(("black".into(), Reason::Time));
        let new = NewGame {
            source: Source::Imperator,
            white: "Ana".into(),
            black: "Imperator".into(),
            side: Some(Color::White),
            level: Some(1500),
            date: date::read("2026.12.20", Some("10:20:30")).unwrap(),
            setup: None,
            site: Some("https://lichess.org/casualAA".into()),
        };
        let id = library.start(&new, &state).unwrap();
        library.set_note(id, 0, "before").unwrap();
        library.set_note(id, 2, "my plan").unwrap();

        let record = library.record(id).unwrap();
        for (name, value) in [
            ("Site", "https://lichess.org/casualAA"),
            ("Date", "2026.12.20"),
            ("White", "Ana"),
            ("Black", "Imperator"),
            ("Result", "0-1"),
            ("UTCTime", "10:20:30"),
            ("BlackElo", "1500"),
            ("ECO", "B20"),
            ("Opening", "Sicilian Defense"),
            ("TimeControl", "300+3"),
            ("Termination", "time forfeit"),
        ] {
            assert_eq!(record.tag(name), Some(value), "{name}");
        }
        assert_eq!(record.tag("WhiteElo"), None);
        assert_eq!(record.clocks, state.clocks);
        assert_eq!(record.start.comment, "before");
        assert_eq!(record.notes[1].comment, "my plan");
        // The text is a correct PGN file.
        let text = record.to_string();
        let again = Records::new(text.as_bytes()).next().unwrap().unwrap();
        assert_eq!(again.to_string(), text);
        assert!(matches!(
            library.record(id + 1),
            Err(LibraryError::NoGame(_))
        ));
    }

    #[test]
    fn a_note_comes_after_the_comment_of_a_file() {
        let mut library = library();
        let file = Records::new(&b"1. e4 { good } *"[..]).map(Result::unwrap);
        let id = library.import(file, &Default::default()).unwrap()[0];
        library.set_note(id, 1, "why?").unwrap();
        // This move is not there.
        library.set_note(id, 9, "nothing").unwrap();
        let record = library.record(id).unwrap();
        assert_eq!(record.notes[0].comment, "good why?");
        assert_eq!(record.notes.len(), 1);
    }
}
