//! The games: save, open, mark, and delete.

use std::fmt;

use imperator_core::Game;
use imperator_core::game::key;
use imperator_match::{Reason, Saved};
use rusqlite::{Connection, OptionalExtension, Row, params};
use shakmaty::{Color, KnownOutcome};

use crate::{Library, LibraryError, openings};

/// Where a game comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// A game against Imperator.
    Imperator,
    /// Two people at one computer.
    Local,
    /// Imperator against Imperator.
    Watch,
    Friend,
    Lichess,
    /// A PGN file.
    Import,
}

impl Source {
    pub const ALL: [Source; 6] = [
        Source::Imperator,
        Source::Local,
        Source::Watch,
        Source::Friend,
        Source::Lichess,
        Source::Import,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Source::Imperator => "imperator",
            Source::Local => "local",
            Source::Watch => "watch",
            Source::Friend => "friend",
            Source::Lichess => "lichess",
            Source::Import => "import",
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The result for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Points {
    Win,
    Draw,
    Loss,
}

impl Points {
    pub(crate) fn of(result: Option<KnownOutcome>, side: Option<Color>) -> Option<Points> {
        let side = side?;
        Some(match result?.winner() {
            None => Points::Draw,
            Some(winner) if winner == side => Points::Win,
            Some(_) => Points::Loss,
        })
    }

    pub(crate) fn number(self) -> i64 {
        match self {
            Points::Win => 2,
            Points::Draw => 1,
            Points::Loss => 0,
        }
    }

    pub(crate) fn from_number(number: i64) -> Option<Points> {
        [Points::Loss, Points::Draw, Points::Win]
            .into_iter()
            .find(|points| points.number() == number)
    }
}

/// What the library must know about a game before the first move.
#[derive(Clone, Debug)]
pub struct NewGame {
    pub source: Source,
    pub white: String,
    pub black: String,
    /// The side of the person. `None` is a game with no person, or with two.
    pub side: Option<Color>,
    /// The level of Imperator, on the Lichess blitz scale.
    pub level: Option<u16>,
    /// The start of the game.
    pub date: i64,
    /// JSON that the application needs to continue the game, for example the
    /// opponent and its seed. The library does not read it.
    pub setup: Option<String>,
    /// The address of the game, if a site has it.
    pub site: Option<String>,
}

/// One line of the list of games.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub id: i64,
    pub source: Source,
    pub white: String,
    pub black: String,
    pub side: Option<Color>,
    /// The name of the other side. It is empty if `side` is `None`.
    pub opponent: String,
    pub level: Option<u16>,
    pub date: Option<i64>,
    /// `None` is a game with no result.
    pub result: Option<KnownOutcome>,
    pub reason: Option<Reason>,
    /// The result for the person.
    pub points: Option<Points>,
    pub eco: Option<String>,
    pub opening: Option<String>,
    /// The number of moves of the two sides together.
    pub moves: usize,
    /// True if the game can continue.
    pub running: bool,
    pub favorite: bool,
    pub hints: bool,
    pub tags: Vec<String>,
    /// For a search for a position: the number of moves before it.
    pub ply: Option<usize>,
}

/// A game that did not end, for example after a crash.
#[derive(Clone, Debug)]
pub struct Running {
    pub game: Summary,
    pub saved: Saved,
    /// [`NewGame::setup`].
    pub setup: Option<String>,
}

/// The columns that [`summary`] reads, from the table `games` with the name
/// `g`.
pub(crate) const COLUMNS: &str = "g.id, g.source, g.white, g.black, g.side, g.level, \
     g.date, g.result, g.reason, g.points, g.eco, g.opening, g.length, g.running, g.favorite, \
     g.hints, (SELECT group_concat(tag, char(31)) FROM \
     (SELECT tag FROM tags WHERE game = g.id ORDER BY tag)) AS tags";

pub(crate) fn summary(row: &Row<'_>) -> rusqlite::Result<Summary> {
    let source: String = row.get("source")?;
    let side = row.get::<_, Option<i64>>("side")?.map(to_color);
    let (white, black): (String, String) = (row.get("white")?, row.get("black")?);
    let reason: Option<String> = row.get("reason")?;
    let tags: Option<String> = row.get("tags")?;
    Ok(Summary {
        id: row.get("id")?,
        source: Source::ALL
            .into_iter()
            .find(|other| other.name() == source)
            .unwrap_or(Source::Import),
        opponent: match side {
            Some(Color::White) => black.clone(),
            Some(Color::Black) => white.clone(),
            None => String::new(),
        },
        white,
        black,
        side,
        level: row.get("level")?,
        date: row.get("date")?,
        result: read_result(&row.get::<_, String>("result")?),
        reason: reason.and_then(|text| serde_json::from_value(text.into()).ok()),
        points: row
            .get::<_, Option<i64>>("points")?
            .and_then(Points::from_number),
        eco: row.get("eco")?,
        opening: row.get("opening")?,
        moves: row.get("length")?,
        running: row.get("running")?,
        favorite: row.get("favorite")?,
        hints: row.get("hints")?,
        tags: tags
            .map(|tags| tags.split('\u{1f}').map(String::from).collect())
            .unwrap_or_default(),
        ply: None,
    })
}

pub(crate) fn to_color(side: i64) -> Color {
    Color::from_white(side == 0)
}

pub(crate) fn from_color(side: Color) -> i64 {
    i64::from(side.is_black())
}

pub(crate) fn write_result(result: Option<KnownOutcome>) -> &'static str {
    match result {
        Some(KnownOutcome::Decisive {
            winner: Color::White,
        }) => "1-0",
        Some(KnownOutcome::Decisive {
            winner: Color::Black,
        }) => "0-1",
        Some(KnownOutcome::Draw) => "1/2-1/2",
        None => "*",
    }
}

pub(crate) fn read_result(text: &str) -> Option<KnownOutcome> {
    let win = |winner| Some(KnownOutcome::Decisive { winner });
    match text {
        "1-0" => win(Color::White),
        "0-1" => win(Color::Black),
        "1/2-1/2" => Some(KnownOutcome::Draw),
        _ => None,
    }
}

/// Plays the moves that the library keeps.
pub(crate) fn replay(id: i64, fen: &str, moves: &str) -> Result<Game, LibraryError> {
    let play = || {
        let mut game = Game::from_fen(fen)?;
        for m in moves.split_whitespace() {
            game.play_uci(m)?;
        }
        Ok(game)
    };
    play().map_err(|problem: imperator_core::GameError| LibraryError::BadGame {
        id,
        problem: problem.to_string(),
    })
}

/// Adds the positions of a game from some number of moves.
pub(crate) fn add_positions(
    db: &Connection,
    id: i64,
    game: &Game,
    from: usize,
) -> Result<(), LibraryError> {
    let mut insert =
        db.prepare_cached("INSERT OR IGNORE INTO positions (key, game, ply) VALUES (?1, ?2, ?3)")?;
    for (ply, position) in game.positions().iter().enumerate().skip(from) {
        insert.execute(params![key(position) as i64, id, ply])?;
    }
    Ok(())
}

/// Removes the positions of a game from some number of moves.
fn remove_positions(
    db: &Connection,
    id: i64,
    game: &Game,
    from: usize,
) -> Result<(), LibraryError> {
    let mut delete =
        db.prepare_cached("DELETE FROM positions WHERE key = ?1 AND game = ?2 AND ply = ?3")?;
    for (ply, position) in game.positions().iter().enumerate().skip(from) {
        delete.execute(params![key(position) as i64, id, ply])?;
    }
    Ok(())
}

/// The text for a search: lower case, also for letters such as `É`.
pub(crate) fn fold(text: &str) -> String {
    text.to_lowercase()
}

/// Makes the text for a search again after a change.
pub(crate) fn update_words(db: &Connection, id: i64) -> Result<(), LibraryError> {
    let mut select = db.prepare_cached(
        "SELECT concat_ws(char(10), white, black, eco, opening,
                (SELECT group_concat(tag, char(10)) FROM tags WHERE game = ?1),
                (SELECT group_concat(text, char(10)) FROM notes WHERE game = ?1))
         FROM games WHERE id = ?1",
    )?;
    let words: String = select.query_row([id], |row| row.get(0))?;
    db.prepare_cached("UPDATE games SET words = ?2 WHERE id = ?1")?
        .execute(params![id, fold(&words)])?;
    Ok(())
}

impl Library {
    /// Adds a game at its start and gives its number. Call
    /// [`Library::save`] after each move.
    pub fn start(&mut self, new: &NewGame, saved: &Saved) -> Result<i64, LibraryError> {
        if let Some(setup) = &new.setup {
            serde_json::from_str::<serde_json::Value>(setup)?;
        }
        let db = self.begin()?;
        db.execute(
            "INSERT INTO games (source, white, black, side, level, date, setup, site,
                                result, length, running, fen, moves)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '*', 0, 1, '', '')",
            params![
                new.source.name(),
                new.white,
                new.black,
                new.side.map(from_color),
                new.level,
                new.date,
                new.setup,
                new.site,
            ],
        )?;
        let id = db.last_insert_rowid();
        save(&db, id, saved)?;
        db.commit()?;
        Ok(id)
    }

    /// Writes the game as it is now. The data is on the disk when this
    /// returns. A game with an ending does not run any more, and a takeback
    /// opens it again.
    pub fn save(&mut self, id: i64, saved: &Saved) -> Result<(), LibraryError> {
        let db = self.begin()?;
        save(&db, id, saved)?;
        db.commit()?;
        Ok(())
    }

    /// The games that did not end, with the newest first.
    pub fn running(&self) -> Result<Vec<Running>, LibraryError> {
        let mut query = self.db.prepare(&format!(
            "SELECT {COLUMNS}, g.saved, g.setup FROM games g
             WHERE g.running AND g.deleted IS NULL ORDER BY g.date DESC, g.id DESC"
        ))?;
        let rows = query.query_map([], |row| {
            let saved: Option<String> = row.get("saved")?;
            Ok((summary(row)?, saved, row.get("setup")?))
        })?;
        let mut games = Vec::new();
        for row in rows {
            let (game, saved, setup) = row?;
            match serde_json::from_str(&saved.unwrap_or_default()) {
                Ok(saved) => games.push(Running { game, saved, setup }),
                // One bad game must not stop the start of the application.
                Err(error) => tracing::warn!(game = game.id, %error, "cannot continue a game"),
            }
        }
        Ok(games)
    }

    pub fn summary(&self, id: i64) -> Result<Summary, LibraryError> {
        let sql = format!("SELECT {COLUMNS} FROM games g WHERE g.id = ?1");
        self.db
            .query_row(&sql, [id], summary)
            .optional()?
            .ok_or(LibraryError::NoGame(id))
    }

    /// The game for `imperator_match::Match::open`. An imported game has none.
    pub fn saved(&self, id: i64) -> Result<Option<Saved>, LibraryError> {
        let text: Option<String> = self.field(id, "saved")?;
        Ok(text.map(|text| serde_json::from_str(&text)).transpose()?)
    }

    /// [`NewGame::setup`], for example to play again with the same opponent.
    pub fn setup(&self, id: i64) -> Result<Option<String>, LibraryError> {
        self.field(id, "setup")
    }

    /// `column` is a name from the code, never a text from a person.
    fn field<T: rusqlite::types::FromSql>(
        &self,
        id: i64,
        column: &'static str,
    ) -> Result<T, LibraryError> {
        let sql = format!("SELECT {column} FROM games WHERE id = ?1");
        self.db
            .query_row(&sql, [id], |row| row.get(0))
            .optional()?
            .ok_or(LibraryError::NoGame(id))
    }

    pub fn set_favorite(&mut self, id: i64, favorite: bool) -> Result<(), LibraryError> {
        let sql = "UPDATE games SET favorite = ?2 WHERE id = ?1";
        found(id, self.db.execute(sql, params![id, favorite])?)
    }

    /// Marks a game in which the person used a hint.
    pub fn set_hints(&mut self, id: i64, hints: bool) -> Result<(), LibraryError> {
        let sql = "UPDATE games SET hints = ?2 WHERE id = ?1";
        found(id, self.db.execute(sql, params![id, hints])?)
    }

    /// Replaces the tags of a game. It removes spaces at the ends and empty
    /// tags.
    pub fn set_tags(&mut self, id: i64, tags: &[impl AsRef<str>]) -> Result<(), LibraryError> {
        let db = self.begin()?;
        exists(&db, id)?;
        db.execute("DELETE FROM tags WHERE game = ?1", [id])?;
        for tag in tags {
            add_tag(&db, id, tag.as_ref())?;
        }
        update_words(&db, id)?;
        db.commit()?;
        Ok(())
    }

    /// Each tag with its number of games.
    pub fn tags(&self) -> Result<Vec<(String, usize)>, LibraryError> {
        let mut query = self.db.prepare(
            "SELECT tag, count(*) FROM tags JOIN games g ON g.id = game
             WHERE g.deleted IS NULL GROUP BY tag ORDER BY tag",
        )?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Writes the note of the person for a position. `ply` is the number of
    /// moves before it, so the note for the first move has the number 1. An
    /// empty text removes the note. The result is the old note, for an undo.
    pub fn set_note(
        &mut self,
        id: i64,
        ply: usize,
        text: &str,
    ) -> Result<Option<String>, LibraryError> {
        let db = self.begin()?;
        exists(&db, id)?;
        let sql = "SELECT text FROM notes WHERE game = ?1 AND ply = ?2";
        let old = db
            .query_row(sql, params![id, ply], |row| row.get(0))
            .optional()?;
        if text.trim().is_empty() {
            let sql = "DELETE FROM notes WHERE game = ?1 AND ply = ?2";
            db.execute(sql, params![id, ply])?;
        } else {
            let sql = "INSERT OR REPLACE INTO notes (game, ply, text) VALUES (?1, ?2, ?3)";
            db.execute(sql, params![id, ply, text])?;
        }
        update_words(&db, id)?;
        db.commit()?;
        Ok(old)
    }

    /// The notes of the person, in the order of the moves.
    pub fn notes(&self, id: i64) -> Result<Vec<(usize, String)>, LibraryError> {
        let sql = "SELECT ply, text FROM notes WHERE game = ?1 ORDER BY ply";
        let mut query = self.db.prepare(sql)?;
        let rows = query.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Hides some games with their reviews and cards. [`Library::undelete`] is
    /// the undo, until [`Library::purge`]. The result is the number of games.
    pub fn delete(&mut self, ids: &[i64], now: i64) -> Result<usize, LibraryError> {
        self.set_deleted(ids, Some(now))
    }

    pub fn undelete(&mut self, ids: &[i64]) -> Result<usize, LibraryError> {
        self.set_deleted(ids, None)
    }

    fn set_deleted(&mut self, ids: &[i64], time: Option<i64>) -> Result<usize, LibraryError> {
        let db = self.begin()?;
        let mut count = 0;
        {
            let sql = "UPDATE games SET deleted = ?2
                       WHERE id = ?1 AND (deleted IS NULL) = (?2 IS NOT NULL)";
            let mut update = db.prepare(sql)?;
            for id in ids {
                count += update.execute(params![id, time])?;
            }
        }
        db.commit()?;
        Ok(count)
    }

    /// Removes the games that somebody deleted before a time. This has no
    /// undo.
    pub fn purge(&mut self, before: i64) -> Result<usize, LibraryError> {
        let db = self.begin()?;
        let games: Vec<(i64, String, String)> = {
            let mut query = db.prepare("SELECT id, fen, moves FROM games WHERE deleted < ?1")?;
            let rows =
                query.query_map([before], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        for (id, fen, moves) in &games {
            remove_positions(&db, *id, &replay(*id, fen, moves)?, 0)?;
            db.execute("DELETE FROM games WHERE id = ?1", [id])?;
        }
        db.commit()?;
        Ok(games.len())
    }
}

pub(crate) fn exists(db: &Connection, id: i64) -> Result<(), LibraryError> {
    let mut query = db.prepare_cached("SELECT 1 FROM games WHERE id = ?1")?;
    match query.exists([id])? {
        true => Ok(()),
        false => Err(LibraryError::NoGame(id)),
    }
}

fn found(id: i64, changed: usize) -> Result<(), LibraryError> {
    match changed {
        0 => Err(LibraryError::NoGame(id)),
        _ => Ok(()),
    }
}

pub(crate) fn add_tag(db: &Connection, id: i64, tag: &str) -> Result<(), LibraryError> {
    // The query of a summary puts a control character between two tags.
    let tag = tag.replace(char::is_control, " ");
    let tag = tag.trim();
    if !tag.is_empty() {
        db.prepare_cached("INSERT OR IGNORE INTO tags (game, tag) VALUES (?1, ?2)")?
            .execute(params![id, tag])?;
    }
    Ok(())
}

fn save(db: &Connection, id: i64, saved: &Saved) -> Result<(), LibraryError> {
    let sql = "SELECT fen, moves, side FROM games WHERE id = ?1";
    let old: Option<(String, String, Option<i64>)> = db
        .query_row(sql, [id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .optional()?;
    let (old_fen, old_moves, side) = old.ok_or(LibraryError::NoGame(id))?;
    let moves = saved.moves.join(" ");
    let game = replay(id, &saved.fen, &moves)?;
    // Only the positions after the last common move change.
    let same = if old_fen.is_empty() {
        0
    } else if old_fen != saved.fen {
        remove_positions(db, id, &replay(id, &old_fen, &old_moves)?, 0)?;
        0
    } else {
        let pairs = old_moves.split_whitespace().zip(&saved.moves);
        let same = 1 + pairs.take_while(|(old, new)| old == new).count();
        if old_moves.split_whitespace().count() >= same {
            remove_positions(db, id, &replay(id, &old_fen, &old_moves)?, same)?;
            let sql = "DELETE FROM notes WHERE game = ?1 AND ply >= ?2";
            db.execute(sql, params![id, same])?;
        }
        same
    };
    add_positions(db, id, &game, same)?;

    let result = saved.ending.as_ref().map(|(winner, _)| match &**winner {
        "white" => KnownOutcome::Decisive {
            winner: Color::White,
        },
        "black" => KnownOutcome::Decisive {
            winner: Color::Black,
        },
        _ => KnownOutcome::Draw,
    });
    let reason = match &saved.ending {
        Some((_, reason)) => serde_json::to_value(reason)?.as_str().map(String::from),
        None => None,
    };
    let opening = openings::of(&game);
    db.execute(
        "UPDATE games SET fen = ?2, moves = ?3, length = ?4, running = ?5, result = ?6,
                reason = ?7, points = ?8, eco = ?9, opening = ?10, saved = ?11
         WHERE id = ?1",
        params![
            id,
            saved.fen,
            moves,
            saved.moves.len(),
            saved.ending.is_none(),
            write_result(result),
            reason,
            Points::of(result, side.map(to_color)).map(Points::number),
            opening.map(|opening| opening.eco),
            opening.map(|opening| opening.name),
            serde_json::to_string(saved)?,
        ],
    )?;
    update_words(db, id)
}

#[cfg(test)]
mod tests;
