//! Reads games from a PGN file.

use std::io::Read;
use std::ops::ControlFlow;
use std::time::Duration;

use pgn_reader::{RawComment, RawTag, Reader, SanPlus, Visitor};

use crate::Game;

#[derive(Debug, thiserror::Error)]
pub enum PgnError {
    #[error("cannot read the PGN file: {0}")]
    Read(#[from] std::io::Error),
    #[error("game {number}: {problem}")]
    Game { number: usize, problem: String },
}

/// A game with the data that the PGN file has about it.
#[derive(Clone, Debug, Default)]
pub struct Record {
    pub tags: Vec<(String, String)>,
    pub game: Game,
    /// The clock of the player after each move.
    pub clocks: Vec<Option<Duration>>,
}

impl Record {
    pub fn tag(&self, name: &str) -> Option<&str> {
        let tag = self.tags.iter().find(|(other, _)| other == name);
        tag.map(|(_, value)| value.as_str())
    }

    /// The first clock and the increment, from a tag such as `300+3`.
    pub fn time_control(&self) -> Option<(Duration, Duration)> {
        let (start, increment) = self.tag("TimeControl")?.split_once('+')?;
        let seconds = |text: &str| text.parse().ok().map(Duration::from_secs);
        Some((seconds(start)?, seconds(increment)?))
    }
}

/// The games of a PGN file, one after the other.
pub struct Records<R> {
    reader: Reader<R>,
    number: usize,
}

impl<R: Read> Records<R> {
    pub fn new(input: R) -> Records<R> {
        Records {
            reader: Reader::new(input),
            number: 0,
        }
    }
}

impl<R: Read> Iterator for Records<R> {
    type Item = Result<Record, PgnError>;

    /// A game with a fault gives an error, and the next game is still there.
    fn next(&mut self) -> Option<Self::Item> {
        let game = self.reader.read_game(&mut Builder).transpose()?;
        self.number += 1;
        Some(match game {
            Ok(Ok(record)) => Ok(record),
            Ok(Err(problem)) => Err(PgnError::Game {
                number: self.number,
                problem,
            }),
            Err(error) => Err(error.into()),
        })
    }
}

struct Builder;

impl Visitor for Builder {
    type Tags = Record;
    type Movetext = Record;
    type Output = Result<Record, String>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Record> {
        ControlFlow::Continue(Record::default())
    }

    fn tag(
        &mut self,
        record: &mut Record,
        name: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        record.tags.push((text(name), text(&value.decode())));
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, mut record: Record) -> ControlFlow<Self::Output, Record> {
        let standard = ["Standard", "From Position"];
        if let Some(variant) = record.tag("Variant")
            && !standard.contains(&variant)
        {
            return ControlFlow::Break(Err(format!("the variant {variant} is not chess")));
        }
        if let Some(fen) = record.tag("FEN") {
            match Game::from_fen(fen) {
                Ok(game) => record.game = game,
                Err(error) => return ControlFlow::Break(Err(error.to_string())),
            }
        }
        ControlFlow::Continue(record)
    }

    fn san(&mut self, record: &mut Record, san: SanPlus) -> ControlFlow<Self::Output> {
        let played = match san.san.to_move(record.game.position()) {
            Ok(m) => record.game.play(m).map_err(|error| error.to_string()),
            Err(error) => Err(format!("{san}: {error}")),
        };
        match played {
            Ok(()) => {
                record.clocks.push(None);
                ControlFlow::Continue(())
            }
            Err(error) => ControlFlow::Break(Err(error)),
        }
    }

    fn comment(
        &mut self,
        record: &mut Record,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        if let Some(last) = record.clocks.last_mut() {
            *last = last.or(clock(&String::from_utf8_lossy(comment.as_bytes())));
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, record: Record) -> Self::Output {
        Ok(record)
    }
}

/// The time in a comment such as `[%clk 0:02:58]`.
fn clock(comment: &str) -> Option<Duration> {
    let (_, text) = comment.split_once("[%clk")?;
    let (text, _) = text.split_once(']')?;
    let mut seconds = 0.0;
    for part in text.trim().split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Duration::try_from_secs_f64(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Result<Record, PgnError>> {
        Records::new(text.as_bytes()).collect()
    }

    #[test]
    fn reads_the_tags_the_moves_and_the_clocks() {
        let games = read(
            "[White \"A\"]\n[TimeControl \"300+3\"]\n\n\
             1. e4 { [%clk 0:05:00] } e5 { [%eval 0.1] [%clk 0:04:58.5] } 2. Nf3 (2. f4) 1-0\n",
        );
        let record = games[0].as_ref().unwrap();
        assert_eq!(record.tag("White"), Some("A"));
        assert_eq!(record.game.moves().len(), 3);
        assert_eq!(record.clocks[1], Some(Duration::from_millis(298_500)));
        assert_eq!(record.clocks[2], None);
        let (start, increment) = record.time_control().unwrap();
        assert_eq!((start.as_secs(), increment.as_secs()), (300, 3));
    }

    #[test]
    fn a_game_with_a_fault_does_not_stop_the_next_game() {
        let games = read(
            "[White \"A\"]\n\n1. e4 Ke4 *\n\n\
             [FEN \"8/5P1k/8/8/8/8/5K2/8 w - - 0 1\"]\n\n1. f8=Q *\n\n\
             [Variant \"Atomic\"]\n\n1. e4 *\n",
        );
        assert_eq!(games.len(), 3);
        assert!(games[0].is_err());
        assert_eq!(games[1].as_ref().unwrap().game.moves().len(), 1);
        assert!(games[2].is_err());
    }
}
