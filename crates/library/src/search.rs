//! Finds games by their data or by a position.

use std::ops::RangeInclusive;

use imperator_core::game::key;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};
use shakmaty::{Chess, Color};

use crate::games::{self, COLUMNS, Points, Source, Summary, fold, from_color};
use crate::openings::place;
use crate::{Library, LibraryError};

/// Which games to show. A field with no value permits each game.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    /// Each word must be in the names, the opening, the tags, or the notes.
    pub text: String,
    pub source: Option<Source>,
    pub side: Option<Color>,
    pub level: Option<RangeInclusive<u16>>,
    pub points: Option<Points>,
    /// The start of the name of the opening, or of its code.
    pub opening: Option<String>,
    /// The first second.
    pub from: Option<i64>,
    /// The second after the last one.
    pub until: Option<i64>,
    pub tag: Option<String>,
    pub favorite: Option<bool>,
    pub hints: Option<bool>,
    pub running: Option<bool>,
    /// True shows only the deleted games. False shows only the others.
    pub deleted: bool,
    /// Games with this position. The counters of the moves do not matter.
    pub position: Option<Chess>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Date,
    White,
    Black,
    Level,
    Result,
    Opening,
    Moves,
}

#[derive(Clone, Debug)]
pub struct Query {
    pub filter: Filter,
    pub sort: Sort,
    /// False shows the newest date or the largest value first.
    pub ascending: bool,
    pub offset: usize,
    pub limit: usize,
}

impl Default for Query {
    fn default() -> Query {
        Query {
            filter: Filter::default(),
            sort: Sort::Date,
            ascending: false,
            offset: 0,
            limit: 100,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub games: Vec<Summary>,
    /// The number of games on all pages.
    pub total: usize,
}

/// The condition of a filter in SQL, with its values.
pub(crate) struct Condition {
    pub sql: String,
    pub values: Vec<Value>,
    /// The games with the position, in the order of their numbers, and the
    /// moves before it.
    plies: Vec<(i64, usize)>,
}

impl Filter {
    pub(crate) fn condition(&self, db: &Connection) -> Result<Condition, LibraryError> {
        let mut parts = vec![String::from(if self.deleted {
            "g.deleted IS NOT NULL"
        } else {
            "g.deleted IS NULL"
        })];
        let mut values: Vec<Value> = Vec::new();
        // Each text of a person is a value, and never a part of the SQL.
        let mut add = |part: &str, value: Value| {
            values.push(value);
            parts.push(part.replace('?', &format!("?{}", values.len())));
        };
        for word in fold(&self.text).split_whitespace() {
            add("instr(g.words, ?) > 0", word.to_string().into());
        }
        if let Some(source) = self.source {
            add("g.source = ?", source.name().to_string().into());
        }
        if let Some(side) = self.side {
            add("g.side = ?", from_color(side).into());
        }
        if let Some(level) = &self.level {
            add("g.level >= ?", i64::from(*level.start()).into());
            add("g.level <= ?", i64::from(*level.end()).into());
        }
        if let Some(points) = self.points {
            add("g.points = ?", points.number().into());
        }
        if let Some(opening) = &self.opening {
            let part = "(instr(lower(g.opening), ?) = 1 OR instr(lower(g.eco), ?) = 1)";
            add(part, opening.to_ascii_lowercase().into());
        }
        if let Some(from) = self.from {
            add("g.date >= ?", from.into());
        }
        if let Some(until) = self.until {
            add("g.date < ?", until.into());
        }
        if let Some(tag) = &self.tag {
            let part = "EXISTS (SELECT 1 FROM tags t WHERE t.game = g.id AND t.tag = ?)";
            add(part, tag.clone().into());
        }
        for (column, value) in [
            ("g.favorite = ?", self.favorite),
            ("g.hints = ?", self.hints),
            ("g.running = ?", self.running),
        ] {
            if let Some(value) = value {
                add(column, i64::from(value).into());
            }
        }
        let mut plies = Vec::new();
        if let Some(position) = &self.position {
            plies = with_position(db, position)?;
            let ids: Vec<i64> = plies.iter().map(|(id, _)| *id).collect();
            let part = "g.id IN (SELECT value FROM json_each(?))";
            add(part, serde_json::to_string(&ids)?.into());
        }
        Ok(Condition {
            sql: parts.join(" AND "),
            values,
            plies,
        })
    }
}

/// The games with a position, and the moves before its first occurrence.
///
/// Two different positions can have the same key. Thus the function plays each
/// game up to the position and compares the two.
fn with_position(db: &Connection, position: &Chess) -> Result<Vec<(i64, usize)>, LibraryError> {
    let wanted = place(position);
    let mut query = db.prepare_cached(
        "SELECT p.game, p.ply, g.fen, g.moves FROM positions p JOIN games g ON g.id = p.game
         WHERE p.key = ?1 ORDER BY p.game, p.ply",
    )?;
    let mut rows = query.query([key(position) as i64])?;
    let mut found: Vec<(i64, usize)> = Vec::new();
    while let Some(row) = rows.next()? {
        let (id, ply): (i64, usize) = (row.get(0)?, row.get(1)?);
        if found.last().is_some_and(|(last, _)| *last == id) {
            continue;
        }
        let fen = row.get_ref(2)?.as_str().unwrap_or_default();
        let moves = row.get_ref(3)?.as_str().unwrap_or_default();
        let end = moves
            .match_indices(' ')
            .nth(ply.wrapping_sub(1))
            .map_or(moves.len(), |(index, _)| index);
        let moves = if ply == 0 { "" } else { &moves[..end] };
        if place(games::replay(id, fen, moves)?.position()) == wanted {
            found.push((id, ply));
        }
    }
    Ok(found)
}

impl Library {
    /// One page of the games that a filter permits.
    pub fn search(&self, query: &Query) -> Result<Page, LibraryError> {
        let condition = query.filter.condition(&self.db)?;
        let total = self.db.query_row(
            &format!("SELECT count(*) FROM games g WHERE {}", condition.sql),
            params_from_iter(&condition.values),
            |row| row.get(0),
        )?;
        let column = match query.sort {
            Sort::Date => "g.date",
            Sort::White => "g.white COLLATE NOCASE",
            Sort::Black => "g.black COLLATE NOCASE",
            Sort::Level => "g.level",
            Sort::Result => "g.points",
            Sort::Opening => "g.opening",
            Sort::Moves => "g.length",
        };
        let order = if query.ascending { "ASC" } else { "DESC" };
        // The number of the game gives a fixed order for equal values. Without
        // it, two pages can show the same game.
        let sql = format!(
            "SELECT {COLUMNS} FROM games g WHERE {}
             ORDER BY {column} {order} NULLS LAST, g.id {order} LIMIT {} OFFSET {}",
            condition.sql,
            i64::try_from(query.limit).unwrap_or(i64::MAX),
            i64::try_from(query.offset).unwrap_or(i64::MAX),
        );
        let mut select = self.db.prepare(&sql)?;
        let rows = select.query_map(params_from_iter(&condition.values), games::summary)?;
        let mut found = rows.collect::<Result<Vec<_>, _>>()?;
        for game in &mut found {
            let plies = &condition.plies;
            let index = plies.binary_search_by_key(&game.id, |(id, _)| *id);
            game.ply = index.ok().map(|index| plies[index].1);
        }
        Ok(Page {
            games: found,
            total,
        })
    }
}

#[cfg(test)]
mod tests;
