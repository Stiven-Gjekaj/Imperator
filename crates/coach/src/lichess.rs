//! Reads the puzzle database of Lichess.
//!
//! The file is `lichess_db_puzzle.csv.zst` from <https://database.lichess.org>
//! (CC0). It has millions of lines, so the reader keeps one line in memory.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use crate::CoachError;
use crate::puzzle::{Attempt, Puzzle, Source};
use imperator_core::Game;

/// The puzzles that a person wants.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// A puzzle must have one of these themes. An empty list permits all.
    pub themes: Vec<String>,
    /// The lowest and the highest rating.
    pub rating: (u16, u16),
    /// The lowest popularity, from -100 to 100.
    pub popularity: i32,
}

impl Default for Filter {
    fn default() -> Filter {
        Filter {
            themes: Vec::new(),
            rating: (0, u16::MAX),
            popularity: -100,
        }
    }
}

/// A line of the database is much shorter than this.
const LINE: u64 = 16 * 1024;

/// The puzzles of the database that agree with a filter, one after the other.
///
/// A line with a fault gives an error, and the next line is still there.
pub struct Puzzles<R> {
    input: R,
    columns: Columns,
    filter: Filter,
    number: usize,
    line: Vec<u8>,
    /// The input cannot continue.
    stopped: bool,
}

/// The place of each field. Lichess adds new fields at the end.
struct Columns {
    id: usize,
    fen: usize,
    moves: usize,
    rating: usize,
    popularity: usize,
    themes: usize,
    url: usize,
}

/// Opens the database. A file with the name `.zst` is compressed.
pub fn open(path: &Path, filter: Filter) -> Result<Puzzles<Box<dyn BufRead + Send>>, CoachError> {
    let file = File::open(path)?;
    let compressed = path.extension().is_some_and(|kind| kind == "zst");
    let input: Box<dyn BufRead + Send> = if compressed {
        let decoder = zstd::Decoder::new(file)?;
        Box::new(BufReader::new(decoder))
    } else {
        Box::new(BufReader::new(file))
    };
    Puzzles::new(input, filter)
}

impl<R: BufRead> Puzzles<R> {
    pub fn new(input: R, filter: Filter) -> Result<Puzzles<R>, CoachError> {
        let mut puzzles = Puzzles {
            input,
            columns: Columns {
                id: 0,
                fen: 0,
                moves: 0,
                rating: 0,
                popularity: 0,
                themes: 0,
                url: 0,
            },
            filter,
            number: 0,
            line: Vec::new(),
            stopped: false,
        };
        puzzles.read()?;
        let header = String::from_utf8_lossy(&puzzles.line).into_owned();
        let names: Vec<&str> = header.trim().split(',').collect();
        let find = |name: &str| {
            let place = names.iter().position(|other| *other == name);
            place.ok_or_else(|| CoachError::Database(1, format!("the column {name} is not there")))
        };
        puzzles.columns = Columns {
            id: find("PuzzleId")?,
            fen: find("FEN")?,
            moves: find("Moves")?,
            rating: find("Rating")?,
            popularity: find("Popularity")?,
            themes: find("Themes")?,
            url: find("GameUrl")?,
        };
        Ok(puzzles)
    }

    /// The number of lines after the first one that the reader saw.
    pub fn line(&self) -> usize {
        self.number.saturating_sub(1)
    }

    /// Goes over some lines and does not look at them. The names of the
    /// puzzles have no order, so the next lines are as good as a random
    /// selection. Returns false if the file has fewer lines.
    pub fn skip_lines(&mut self, count: usize) -> Result<bool, CoachError> {
        for _ in 0..count {
            if !self.read()? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Reads the next line. Returns false at the end.
    fn read(&mut self) -> Result<bool, CoachError> {
        self.line.clear();
        self.number += 1;
        let mut part = (&mut self.input).take(LINE);
        let size = part.read_until(b'\n', &mut self.line)?;
        if size as u64 == LINE && self.line.last() != Some(&b'\n') {
            return Err(CoachError::Database(self.number, "it is too long".into()));
        }
        Ok(size > 0)
    }

    fn parse(&self) -> Result<Option<Puzzle>, String> {
        let text = std::str::from_utf8(&self.line).map_err(|_| "it is not text")?;
        let fields: Vec<&str> = text.trim_end().split(',').collect();
        let field = |place: usize| fields.get(place).copied().ok_or("a field is not there");
        let columns = &self.columns;
        let rating: u16 = field(columns.rating)?
            .parse()
            .map_err(|_| "the rating is not a number")?;
        let popularity: i32 = field(columns.popularity)?
            .parse()
            .map_err(|_| "the popularity is not a number")?;
        let themes: Vec<&str> = field(columns.themes)?.split_whitespace().collect();
        let (low, high) = self.filter.rating;
        let wanted = self.filter.themes.is_empty()
            || themes
                .iter()
                .any(|theme| self.filter.themes.iter().any(|other| other == theme));
        // The board is slow, so it comes after the filter.
        if !(low..=high).contains(&rating) || popularity < self.filter.popularity || !wanted {
            return Ok(None);
        }
        // The first move belongs to the opponent.
        let mut moves = field(columns.moves)?.split_whitespace();
        let last = moves.next().ok_or("it has no moves")?;
        let mut game = Game::from_fen(field(columns.fen)?).map_err(|error| error.to_string())?;
        game.play_uci(last).map_err(|error| error.to_string())?;
        let puzzle = Puzzle {
            id: field(columns.id)?.to_string(),
            fen: game.fen(),
            last: Some(last.to_string()),
            solution: moves.map(str::to_string).collect(),
            rating: Some(rating),
            themes: themes.into_iter().map(str::to_string).collect(),
            source: Source::Lichess {
                url: field(columns.url)?.to_string(),
            },
        };
        Attempt::new(&puzzle).map_err(|error| error.to_string())?;
        Ok(Some(puzzle))
    }
}

impl<R: BufRead> Iterator for Puzzles<R> {
    type Item = Result<Puzzle, CoachError>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.stopped {
            match self.read() {
                Ok(true) => {}
                Ok(false) => return None,
                Err(error) => {
                    self.stopped = true;
                    return Some(Err(error));
                }
            }
            if self.line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match self.parse() {
                Ok(Some(puzzle)) => return Some(Ok(puzzle)),
                Ok(None) => {}
                Err(problem) => {
                    return Some(Err(CoachError::Database(self.number, problem)));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    const HEADER: &str = "PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,\
                          GameUrl,OpeningTags,DailyDate\n";
    const FIRST: &str = "00008,r6k/pp2r2p/4Rp1Q/3p4/8/1N1P2R1/PqP2bPP/7K b - - 0 24,\
                         f2g3 e6e7 b2b1 b3c1 b1c1 h6c1,1866,76,95,10675,\
                         crushing hangingPiece long middlegame,\
                         https://lichess.org/game/787zsVup/black#48,,\n";
    const SECOND: &str = "0000D,5rk1/1p3ppp/pq3b2/8/8/1P1Q1N2/P4PPP/3R2K1 w - - 2 27,\
                          d3d6 f8d8 d6d8 f6d8,1460,75,96,37953,advantage endgame short,\
                          https://lichess.org/game/F8M8OS71#53,,\n";

    fn read(text: &str, filter: Filter) -> Vec<Result<Puzzle, CoachError>> {
        Puzzles::new(text.as_bytes(), filter).unwrap().collect()
    }

    fn ids(filter: Filter) -> Vec<String> {
        let text = format!("{HEADER}{FIRST}{SECOND}");
        let found = read(&text, filter).into_iter();
        found.map(|puzzle| puzzle.unwrap().id).collect()
    }

    #[test]
    fn the_first_move_belongs_to_the_opponent() {
        let found = read(&format!("{HEADER}{FIRST}"), Filter::default());
        let puzzle = found[0].as_ref().unwrap();
        assert!(
            puzzle
                .fen
                .starts_with("r6k/pp2r2p/4Rp1Q/3p4/8/1N1P2b1/PqP3PP/7K w")
        );
        assert_eq!(puzzle.last.as_deref(), Some("f2g3"));
        assert_eq!(puzzle.solution, ["e6e7", "b2b1", "b3c1", "b1c1", "h6c1"]);
        assert_eq!(puzzle.rating, Some(1866));
        assert_eq!(puzzle.themes.len(), 4);
    }

    #[test]
    fn the_filter_selects_the_theme_and_the_rating() {
        assert_eq!(ids(Filter::default()), ["00008", "0000D"]);
        let themes = |names: &[&str]| Filter {
            themes: names.iter().map(|name| name.to_string()).collect(),
            ..Filter::default()
        };
        assert_eq!(ids(themes(&["endgame", "fork"])), ["0000D"]);
        // `end` is a part of a name, not a theme.
        assert!(ids(themes(&["end"])).is_empty());
        let rating = Filter {
            rating: (1500, 1866),
            ..Filter::default()
        };
        assert_eq!(ids(rating), ["00008"]);
        let popular = Filter {
            popularity: 96,
            ..Filter::default()
        };
        assert_eq!(ids(popular), ["0000D"]);
    }

    #[test]
    fn a_bad_line_does_not_stop_the_next_one() {
        let bad = [
            "x,not a fen,e2e4 e7e5,1500,1,1,1,a,u,,\n",
            "x,5rk1/1p3ppp/pq3b2/8/8/1P1Q1N2/P4PPP/3R2K1 w - - 2 27,d3d6 a1a1,1500,1,1,1,a,u\n",
            "x,y\n",
            "\u{fffd},,,,\n\n",
        ];
        let text = format!("{HEADER}{}{SECOND}", bad.concat());
        let found = read(&text, Filter::default());
        assert_eq!(found.len(), 5);
        assert!(found[..4].iter().all(Result::is_err) && found[4].is_ok());
        assert!(found[2].as_ref().unwrap_err().to_string().contains('4'));
    }

    #[test]
    fn a_line_with_no_end_stops_the_reader() {
        let text = format!("{HEADER}{}", "x".repeat(LINE as usize * 3));
        let found = read(&text, Filter::default());
        assert_eq!(found.len(), 1);
        assert!(found[0].is_err());
        assert!(Puzzles::new("a,b\n".as_bytes(), Filter::default()).is_err());
    }

    /// Counts the bytes that the reader asks for.
    struct Counted<R>(R, Rc<Cell<usize>>);

    impl<R: Read> Read for Counted<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let size = self.0.read(buffer)?;
            self.1.set(self.1.get() + size);
            Ok(size)
        }
    }

    #[test]
    fn reads_only_the_part_that_it_needs() {
        let text = format!("{HEADER}{}", SECOND.repeat(50_000));
        let count = Rc::new(Cell::new(0));
        let input = BufReader::new(Counted(text.as_bytes(), count.clone()));
        let mut puzzles = Puzzles::new(input, Filter::default()).unwrap();
        assert!(puzzles.next().unwrap().is_ok());
        assert!(count.get() < 20_000, "{} bytes", count.get());
        assert!(puzzles.line.capacity() < 20_000);
    }

    #[test]
    fn a_later_part_of_the_file_continues_there() {
        let text = format!("{HEADER}{FIRST}{SECOND}");
        let mut puzzles = Puzzles::new(text.as_bytes(), Filter::default()).unwrap();
        assert!(puzzles.skip_lines(1).unwrap());
        assert_eq!(puzzles.next().unwrap().unwrap().id, "0000D");
        assert_eq!(puzzles.line(), 2);
        assert!(!puzzles.skip_lines(1).unwrap());
    }

    #[test]
    fn opens_a_compressed_file() {
        let folder = std::env::temp_dir();
        let path = folder.join(format!("imperator-puzzles-{}.csv.zst", std::process::id()));
        let text = format!("{HEADER}{FIRST}{SECOND}");
        let bytes = zstd::encode_all(text.as_bytes(), 1).unwrap();
        std::fs::write(&path, bytes).unwrap();
        let count = open(&path, Filter::default()).unwrap().count();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(count, 2);
    }
}
