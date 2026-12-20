//! Adds games of PGN files.

use imperator_core::pgn::Record;
use rusqlite::params;
use shakmaty::Color;

use crate::games::{
    Points, Source, add_positions, add_tag, from_color, update_words, write_result,
};
use crate::{Library, LibraryError, date, openings};

/// How to read the games of a file.
#[derive(Clone, Debug, Default)]
pub struct Import {
    /// The names of the person in the files. They tell the side of the person.
    /// The case of the letters does not matter.
    pub names: Vec<String>,
    /// Tags for each new game, for example the name of the file.
    pub tags: Vec<String>,
    /// The source, if the games do not come from a file.
    pub source: Option<Source>,
}

impl Import {
    fn side(&self, record: &Record) -> Option<Color> {
        let own = |tag| {
            let name = record.tag(tag).unwrap_or_default().trim().to_lowercase();
            self.names
                .iter()
                .any(|own| !name.is_empty() && own.trim().to_lowercase() == name)
        };
        match (own("White"), own("Black")) {
            (true, false) => Some(Color::White),
            (false, true) => Some(Color::Black),
            _ => None,
        }
    }
}

impl Library {
    /// Adds the games in one transaction, and gives their numbers. After an
    /// error, no game of them is in the library.
    ///
    /// The games can come from `imperator_core::pgn::Records` one by one, so a
    /// large file does not need much memory.
    pub fn import(
        &mut self,
        records: impl IntoIterator<Item = Record>,
        how: &Import,
    ) -> Result<Vec<i64>, LibraryError> {
        let db = self.begin()?;
        let mut ids = Vec::new();
        for record in records {
            let game = &record.game;
            let moves: Vec<String> = game
                .moves()
                .iter()
                .map(|m| m.to_uci(game.mode()).to_string())
                .collect();
            let side = how.side(&record);
            let opening = openings::of(game);
            let name = |tag| record.tag(tag).unwrap_or("?");
            let found = [("UTCDate", "UTCTime"), ("Date", "Time")]
                .into_iter()
                .find_map(|(day, time)| date::read(record.tag(day)?, record.tag(time)));
            db.prepare_cached(
                "INSERT INTO games (source, white, black, side, date, result, points, eco,
                                    opening, length, running, fen, moves, pgn)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12, ?13)",
            )?
            .execute(params![
                how.source.unwrap_or(Source::Import).name(),
                name("White"),
                name("Black"),
                side.map(from_color),
                found,
                write_result(record.outcome),
                Points::of(record.outcome, side).map(Points::number),
                opening.map(|opening| opening.eco),
                opening.map(|opening| opening.name),
                moves.len(),
                game.at(0).fen(),
                moves.join(" "),
                record.to_string(),
            ])?;
            let id = db.last_insert_rowid();
            add_positions(&db, id, game, 0)?;
            for tag in &how.tags {
                add_tag(&db, id, tag)?;
            }
            update_words(&db, id)?;
            ids.push(id);
        }
        db.commit()?;
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use imperator_core::pgn::Records;

    use super::*;
    use crate::testing::library;

    const PGN: &str = "[Event \"Club\"]\n[White \"Ana\"]\n[Black \"Édouard\"]\n\
         [Date \"2024.05.06\"]\n[Result \"0-1\"]\n[Custom \"x\"]\n\n\
         1. e4 { best [%clk 0:05:00] } 1... c5 $1 (1... e5 2. Nf3) 2. Nf3 0-1\n\n\
         [White \"?\"]\n[Black \"Ana\"]\n[SetUp \"1\"]\n\
         [FEN \"8/5P1k/8/8/8/8/5K2/8 w - - 0 1\"]\n\n1. f8=N+ *\n";

    fn records() -> Vec<Record> {
        Records::new(PGN.as_bytes()).map(Result::unwrap).collect()
    }

    #[test]
    fn reads_the_data_of_each_game() {
        let mut library = library();
        let how = Import {
            names: vec!["édouard ".into()],
            tags: vec!["club".into()],
            source: None,
        };
        let ids = library.import(records(), &how).unwrap();
        let first = library.summary(ids[0]).unwrap();
        assert_eq!((&*first.white, &*first.black), ("Ana", "Édouard"));
        assert_eq!(first.side, Some(Color::Black));
        assert_eq!(first.opponent, "Ana");
        assert_eq!(first.points, Some(Points::Win));
        assert_eq!(first.opening.as_deref(), Some("Sicilian Defense"));
        assert_eq!(first.date, date::read("2024.05.06", None));
        assert_eq!(first.tags, ["club"]);
        assert_eq!((first.moves, first.running), (3, false));
        assert_eq!(first.source, Source::Import);
        let second = library.summary(ids[1]).unwrap();
        assert_eq!(
            (second.side, second.points, second.date),
            (None, None, None)
        );
        assert_eq!(second.result, None);
    }

    #[test]
    fn gives_the_same_record_again() {
        let mut library = library();
        let ids = library.import(records(), &Import::default()).unwrap();
        for (id, record) in ids.into_iter().zip(records()) {
            let again = library.record(id).unwrap();
            assert_eq!(again.to_string(), record.to_string());
            assert_eq!(again.clocks, record.clocks);
            assert_eq!(again.variations.len(), record.variations.len());
        }
    }

    #[test]
    fn keeps_a_castling_of_chess960() {
        use imperator_core::Game;

        let fen = "1k2r3/8/8/8/8/8/8/R4KR1 w GAe - 0 1";
        let mut game = Game::from_fen(fen).unwrap();
        game.play_uci("f1g1").unwrap();
        game.play_uci("e8e2").unwrap();
        let last = game.fen();
        let record = Record {
            game: game.clone(),
            ..Record::default()
        };
        let mut library = library();
        let id = library.import([record], &Import::default()).unwrap()[0];
        assert_eq!(library.record(id).unwrap().game.fen(), last);
        // The search plays the moves again from the UCI text.
        let query = crate::Query {
            filter: crate::Filter {
                position: Some(game.position().clone()),
                ..Default::default()
            },
            ..Default::default()
        };
        let page = library.search(&query).unwrap();
        assert_eq!((page.total, page.games[0].ply), (1, Some(2)));
    }

    #[test]
    fn a_fault_in_the_middle_adds_no_game() {
        let mut library = library();
        // The trigger stands for a full disk.
        library
            .db
            .execute_batch(
                "CREATE TEMP TRIGGER stop BEFORE INSERT ON main.games
                 WHEN (SELECT count(*) FROM games) = 1
                 BEGIN SELECT raise(FAIL, 'stop'); END",
            )
            .unwrap();
        assert!(library.import(records(), &Import::default()).is_err());
        library.db.execute_batch("DROP TRIGGER stop").unwrap();
        let sql = "SELECT (SELECT count(*) FROM games) + (SELECT count(*) FROM positions)";
        let rows: i64 = library.db.query_row(sql, [], |row| row.get(0)).unwrap();
        assert_eq!(rows, 0);
    }
}
