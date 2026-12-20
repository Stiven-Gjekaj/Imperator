//! Reads games from the PGN format.
//!
//! A [`Record`] has the game and all the data that a file can have about it.
//! [`Records`] reads the games of a file.

use std::io::{self, Read};
use std::ops::ControlFlow;
use std::time::Duration;

use pgn_reader::{Nag, RawComment, RawTag, Reader, SanPlus, Skip, Visitor};
use shakmaty::san::San;
use shakmaty::{KnownOutcome, Outcome, Square};

use crate::Game;

/// A variation inside a variation, and so on. More is a fault in the file.
const DEPTH: usize = 64;
/// The longest comment in bytes.
const COMMENT: usize = 1 << 20;
/// The longest line with a tag in bytes.
const TAG: usize = 1 << 15;

#[derive(Debug, thiserror::Error)]
pub enum PgnError {
    #[error("cannot read the PGN file: {0}")]
    Read(#[from] io::Error),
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
    /// The note before the first move.
    pub start: Note,
    /// The note of each move. It can have fewer notes than moves.
    pub notes: Vec<Note>,
    pub variations: Vec<Variation>,
    /// The result after the last move, or `None` for `*`. The tag `Result` is separate.
    pub outcome: Option<KnownOutcome>,
}

/// Other moves in place of the moves of the game.
#[derive(Clone, Debug, Default)]
pub struct Variation {
    /// The number of moves before it. The first move of the variation is in
    /// place of the move with this index.
    pub at: usize,
    /// The moves. The first position is the position before them.
    pub game: Game,
    pub clocks: Vec<Option<Duration>>,
    pub start: Note,
    pub notes: Vec<Note>,
    pub variations: Vec<Variation>,
}

/// What a file says about one move.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// The text with no commands.
    pub comment: String,
    pub eval: Option<Eval>,
    pub arrows: Vec<Arrow>,
    pub circles: Vec<Circle>,
    /// The numbers of the signs, for example 1 for `!` and 4 for `??`.
    pub nags: Vec<u8>,
}

impl Note {
    pub fn is_empty(&self) -> bool {
        *self == Note::default()
    }
}

/// An evaluation from the view of White.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eval {
    pub score: Score,
    pub depth: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Centipawns(i32),
    /// The moves to the mate. A negative number is a mate by Black.
    Mate(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Arrow {
    pub brush: Brush,
    pub from: Square,
    pub to: Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Circle {
    pub brush: Brush,
    pub square: Square,
}

/// The color of an arrow or a circle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Brush {
    #[default]
    Green,
    Red,
    Yellow,
    Blue,
}

impl Brush {
    const ALL: [(char, Brush); 4] = [
        ('G', Brush::Green),
        ('R', Brush::Red),
        ('Y', Brush::Yellow),
        ('B', Brush::Blue),
    ];

    fn from_letter(letter: char) -> Option<Brush> {
        let pair = Brush::ALL.iter().find(|(other, _)| *other == letter);
        pair.map(|(_, brush)| *brush)
    }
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

// ------------------------------------------------------------------ the reader

/// The games of a PGN file, one after the other.
pub struct Records<R> {
    reader: Reader<Guard<R>>,
    number: usize,
    stopped: bool,
}

impl<R: Read> Records<R> {
    pub fn new(input: R) -> Records<R> {
        Records {
            reader: Reader::build(Guard::new(input))
                .set_supported_tag_line_length(TAG)
                .finish(),
            number: 0,
            stopped: false,
        }
    }
}

impl<R: Read> Iterator for Records<R> {
    type Item = Result<Record, PgnError>;

    /// A game with a fault gives an error, and the next game is still there.
    /// A fault of the input itself is the last item.
    fn next(&mut self) -> Option<Self::Item> {
        if self.stopped {
            return None;
        }
        let game = self.reader.read_game(&mut Builder).transpose()?;
        self.number += 1;
        let number = self.number;
        let fault = |problem| Err(PgnError::Game { number, problem });
        Some(match game {
            Ok(Ok(record)) => Ok(record),
            Ok(Err(problem)) => fault(problem),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => fault(error.to_string()),
            Err(error) => {
                self.stopped = true;
                Err(error.into())
            }
        })
    }
}

/// Closes a comment that has no end.
///
/// Without this, a `{` with no `}` takes all the games after it. A new game
/// starts at a line with `[Event "` after an empty line.
struct Guard<R> {
    input: R,
    raw: Vec<u8>,
    ready: Vec<u8>,
    given: usize,
    inside: Inside,
    /// The bytes of the line until now, for the start of a game only.
    line: Vec<u8>,
    empty_before: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Inside {
    Moves,
    Comment,
    /// A tag or a comment until the end of the line.
    Line,
}

const EVENT: &[u8] = b"[Event \"";
/// The reader of the moves knows from this comment that there is a fault.
const NO_END: &[u8] = b"\0no end\0";

impl<R: Read> Guard<R> {
    fn new(input: R) -> Guard<R> {
        Guard {
            input,
            raw: vec![0; 1 << 14],
            ready: Vec::new(),
            given: 0,
            inside: Inside::Moves,
            line: Vec::new(),
            empty_before: false,
        }
    }

    fn pass(&mut self, byte: u8) {
        self.ready.push(byte);
        if byte == b'\n' {
            self.empty_before = self.line.iter().all(|byte| *byte == b'\r');
            self.line.clear();
            if self.inside == Inside::Line {
                self.inside = Inside::Moves;
            }
            return;
        }
        if self.line.len() < EVENT.len() {
            self.line.push(byte);
        }
        let first = self.line.len() == 1;
        match self.inside {
            Inside::Moves => match byte {
                b'{' => self.inside = Inside::Comment,
                b';' => self.inside = Inside::Line,
                b'[' | b'%' if first => self.inside = Inside::Line,
                _ => {}
            },
            Inside::Comment if byte == b'}' => self.inside = Inside::Moves,
            Inside::Comment if self.empty_before && self.line == EVENT => {
                self.ready.truncate(self.ready.len() - EVENT.len());
                self.ready.extend_from_slice(b"}{");
                self.ready.extend_from_slice(NO_END);
                self.ready.extend_from_slice(b"}\n\n");
                self.ready.extend_from_slice(EVENT);
                self.inside = Inside::Line;
            }
            Inside::Comment | Inside::Line => {}
        }
    }
}

impl<R: Read> Read for Guard<R> {
    fn read(&mut self, target: &mut [u8]) -> io::Result<usize> {
        // The start of a game can be in two parts of the input. So the last
        // bytes of a comment wait until it is clear what they are.
        loop {
            let waits = self.inside == Inside::Comment && EVENT.starts_with(&self.line);
            let held = if waits { self.line.len() } else { 0 };
            let end = self.ready.len() - held;
            if self.given < end {
                let count = target.len().min(end - self.given);
                target[..count].copy_from_slice(&self.ready[self.given..self.given + count]);
                self.given += count;
                return Ok(count);
            }
            self.ready.drain(..self.given);
            self.given = 0;
            let mut raw = std::mem::take(&mut self.raw);
            let count = loop {
                match self.input.read(&mut raw) {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    other => break other,
                }
            };
            if let Ok(count) = count {
                raw[..count].iter().for_each(|byte| self.pass(*byte));
            }
            self.raw = raw;
            if count? == 0 {
                self.line.clear();
                if self.ready.is_empty() {
                    return Ok(0);
                }
            }
        }
    }
}

/// The game that the reader builds.
struct Building {
    tags: Vec<(String, String)>,
    outcome: Option<KnownOutcome>,
    /// The game, and the variations that are open now.
    lines: Vec<Variation>,
    comment: Vec<u8>,
    /// A null move starts a part of a variation that a game cannot hold. This
    /// is the number of open variations in that part.
    skipped: Option<usize>,
}

impl Building {
    /// The line that gets the next move. There is always the game itself.
    fn line(&mut self) -> &mut Variation {
        self.lines.last_mut().expect("the game is a line")
    }

    fn note(&mut self) -> &mut Note {
        let line = self.line();
        line.notes.last_mut().unwrap_or(&mut line.start)
    }
}

struct Builder;

type Step = ControlFlow<Result<Record, String>>;

fn fault(problem: impl Into<String>) -> Step {
    ControlFlow::Break(Err(problem.into()))
}

impl Visitor for Builder {
    type Tags = Vec<(String, String)>;
    type Movetext = Building;
    type Output = Result<Record, String>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(Vec::new())
    }

    fn tag(&mut self, tags: &mut Self::Tags, name: &[u8], value: RawTag<'_>) -> Step {
        let name = tag_name(&String::from_utf8_lossy(name));
        if !name.is_empty() {
            tags.push((name, unescape(value.as_bytes())));
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: Self::Tags) -> ControlFlow<Self::Output, Building> {
        let tag = |name: &str| tags.iter().find(|(other, _)| other == name);
        let standard = ["Standard", "From Position"];
        if let Some((_, variant)) = tag("Variant")
            && !standard.contains(&variant.as_str())
        {
            return ControlFlow::Break(Err(format!("the variant {variant} is not chess")));
        }
        let game = match tag("FEN") {
            Some((_, fen)) => match Game::from_fen(fen) {
                Ok(game) => game,
                Err(error) => return ControlFlow::Break(Err(error.to_string())),
            },
            None => Game::default(),
        };
        ControlFlow::Continue(Building {
            tags,
            outcome: None,
            lines: vec![Variation {
                game,
                ..Variation::default()
            }],
            comment: Vec::new(),
            skipped: None,
        })
    }

    fn san(&mut self, building: &mut Building, san: SanPlus) -> Step {
        if building.skipped.is_some() {
            return ControlFlow::Continue(());
        }
        if san.san == San::Null && building.lines.len() > 1 {
            building.skipped = Some(0);
            return ControlFlow::Continue(());
        }
        let line = building.line();
        let played = match san.san.to_move(line.game.position()) {
            Ok(m) => line.game.play(m).map_err(|error| error.to_string()),
            Err(error) => Err(format!("{san}: {error}")),
        };
        if let Err(error) = played {
            return fault(error);
        }
        line.clocks.push(None);
        line.notes.push(Note::default());
        ControlFlow::Continue(())
    }

    fn nag(&mut self, building: &mut Building, nag: Nag) -> Step {
        if building.skipped.is_none() {
            building.note().nags.push(nag.0);
        }
        ControlFlow::Continue(())
    }

    fn partial_comment(&mut self, building: &mut Building, part: RawComment<'_>) -> Step {
        building.comment.extend_from_slice(part.as_bytes());
        if building.comment.len() > COMMENT {
            return fault("a comment is too long");
        }
        ControlFlow::Continue(())
    }

    fn comment(&mut self, building: &mut Building, comment: RawComment<'_>) -> Step {
        if comment.as_bytes() == NO_END {
            return fault("a comment has no end");
        }
        building.comment.extend_from_slice(comment.as_bytes());
        let bytes = std::mem::take(&mut building.comment);
        if building.skipped.is_some() {
            return ControlFlow::Continue(());
        }
        let clock = read_comment(&String::from_utf8_lossy(&bytes), building.note());
        if let Some(last) = building.line().clocks.last_mut() {
            *last = last.or(clock);
        }
        ControlFlow::Continue(())
    }

    fn begin_variation(&mut self, building: &mut Building) -> ControlFlow<Self::Output, Skip> {
        if let Some(open) = &mut building.skipped {
            *open += 1;
            return ControlFlow::Continue(Skip(false));
        }
        if building.lines.len() > DEPTH {
            return ControlFlow::Break(Err("too many variations in variations".to_string()));
        }
        let parent = building.line();
        let Some(at) = parent.game.moves().len().checked_sub(1) else {
            return ControlFlow::Break(Err("a variation has no move before it".to_string()));
        };
        let game = Game::from_position(parent.game.positions()[at].clone());
        building.lines.push(Variation {
            at,
            game,
            ..Variation::default()
        });
        ControlFlow::Continue(Skip(false))
    }

    fn end_variation(&mut self, building: &mut Building) -> Step {
        match &mut building.skipped {
            Some(0) => building.skipped = None,
            Some(open) => {
                *open -= 1;
                return ControlFlow::Continue(());
            }
            None => {}
        }
        if building.lines.len() < 2 {
            return fault("a variation ends but does not start");
        }
        if let Some(done) = building.lines.pop()
            && !done.game.moves().is_empty()
        {
            building.line().variations.push(done);
        }
        ControlFlow::Continue(())
    }

    fn outcome(&mut self, building: &mut Building, outcome: Outcome) -> Step {
        if building.lines.len() == 1 {
            building.outcome = outcome.known();
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, mut building: Building) -> Self::Output {
        let line = building.lines.pop().unwrap_or_default();
        if !building.lines.is_empty() {
            return Err("a variation has no end".to_string());
        }
        Ok(Record {
            tags: building.tags,
            game: line.game,
            clocks: line.clocks,
            start: line.start,
            notes: line.notes,
            variations: line.variations,
            outcome: building.outcome,
        })
    }
}

/// The value of a tag without the signs that protect `"` and `\`.
fn unescape(raw: &[u8]) -> String {
    let mut value = Vec::with_capacity(raw.len());
    let mut bytes = raw.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        let next = bytes.next_if(|next| byte == b'\\' && matches!(next, b'\\' | b'"'));
        value.push(next.unwrap_or(byte));
    }
    String::from_utf8_lossy(&value).into_owned()
}

/// Adds the data of a comment to a note, and gives the clock. A command that
/// this function does not know stays in the text.
fn read_comment(comment: &str, note: &mut Note) -> Option<Duration> {
    let mut clock = None;
    let mut text = String::new();
    let mut rest = comment;
    while let Some(start) = rest.find("[%")
        && let Some(length) = rest[start..].find(']')
    {
        let end = start + length;
        let command = &rest[start + 2..end];
        let (name, value) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        if command_value(name, value.trim(), note, &mut clock).is_some() {
            text.push_str(&rest[..start]);
            text.truncate(text.trim_end().len());
            rest = rest[end + 1..].trim_start();
            if !text.is_empty() && !rest.is_empty() {
                text.push(' ');
            }
        } else {
            text.push_str(&rest[..=end]);
            rest = &rest[end + 1..];
        }
    }
    text.push_str(rest);
    let text = text.trim();
    if !text.is_empty() {
        if !note.comment.is_empty() {
            note.comment.push(' ');
        }
        note.comment.push_str(text);
    }
    clock
}

/// Reads one command, such as `eval` with the value `0.34`.
fn command_value(
    name: &str,
    value: &str,
    note: &mut Note,
    clock: &mut Option<Duration>,
) -> Option<()> {
    match name {
        "clk" => *clock = clock.or(Some(read_clock(value)?)),
        "eval" => note.eval = note.eval.or(Some(read_eval(value)?)),
        "cal" => {
            let arrows: Option<Vec<Arrow>> = value.split(',').map(read_arrow).collect();
            note.arrows.extend(arrows?);
        }
        "csl" => {
            let circles: Option<Vec<Circle>> = value.split(',').map(read_circle).collect();
            note.circles.extend(circles?);
        }
        _ => return None,
    }
    Some(())
}

/// A time such as `0:02:58` or `0:02:58.5`.
fn read_clock(text: &str) -> Option<Duration> {
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    let mut seconds = 0u64;
    for number in whole.split(':') {
        seconds = seconds.checked_mul(60)?.checked_add(digits(number)?)?;
    }
    digits(part)?;
    let nanos = format!("{part:0<9}")[..9].parse().ok()?;
    Some(Duration::new(seconds, nanos))
}

/// A number from digits only, with no sign.
fn digits(text: &str) -> Option<u64> {
    let only = text.bytes().all(|byte| byte.is_ascii_digit());
    only.then(|| text.parse().ok())?
}

/// An evaluation such as `0.34`, `#-3`, or `0.34,20` with the depth.
fn read_eval(text: &str) -> Option<Eval> {
    let (score, depth) = match text.split_once(',') {
        Some((score, depth)) => (score, Some(depth.trim().parse().ok()?)),
        None => (text, None),
    };
    let score = match score.strip_prefix('#') {
        Some(moves) => Score::Mate(moves.parse().ok()?),
        None => {
            let pawns: f64 = score.parse().ok()?;
            let limit = f64::from(i32::MAX);
            let cents = (pawns * 100.0).round();
            (cents.abs() < limit).then_some(Score::Centipawns(cents as i32))?
        }
    };
    Some(Eval { score, depth })
}

/// An arrow such as `Ge2e4`.
fn read_arrow(text: &str) -> Option<Arrow> {
    let (brush, squares) = read_brush(text)?;
    Some(Arrow {
        brush,
        from: squares.get(..2)?.parse().ok()?,
        to: squares.get(2..)?.parse().ok()?,
    })
}

/// A circle such as `Re4`.
fn read_circle(text: &str) -> Option<Circle> {
    let (brush, square) = read_brush(text)?;
    let square = square.parse().ok()?;
    Some(Circle { brush, square })
}

fn read_brush(text: &str) -> Option<(Brush, &str)> {
    let text = text.trim();
    let brush = Brush::from_letter(text.chars().next()?)?;
    Some((brush, &text[1..]))
}

/// The name of a tag. It has letters, digits, and `_` only.
fn tag_name(text: &str) -> String {
    let good = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
    text.chars().filter(good).collect()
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

    fn one(text: &str) -> Record {
        let mut games = read(text);
        assert_eq!(games.len(), 1);
        games.remove(0).unwrap()
    }

    const FULL: &str = r#"[Event "A \"big\" game \\ {1}"]
[White "Ana"]
[Result "1-0"]

{ The start. } 1. e4 $1 { [%csl Gd5,Re5] [%cal Ge2e4,Bd2d4] [%eval 0.34,20] [%clk
0:05:00.25] Good, [%emt 0:00:01] and  two spaces. } (1. d4 { One. } 1... d5 $6 (1... Nf6)
2. c4) (1. c4) 1... e5 { [%eval -1.05] } 2. Nf3 { [%eval #-3] } 1-0
"#;

    #[test]
    fn reads_all_the_data_of_a_game() {
        let record = one(FULL);
        assert_eq!(record.tag("Event"), Some(r#"A "big" game \ {1}"#));
        assert_eq!(record.start.comment, "The start.");
        let note = &record.notes[0];
        assert_eq!(note.comment, "Good, [%emt 0:00:01] and  two spaces.");
        assert_eq!(note.nags, [1]);
        assert_eq!(note.arrows.len(), 2);
        assert_eq!(note.arrows[1].brush, Brush::Blue);
        assert_eq!(note.circles[0].square, Square::D5);
        assert_eq!(note.eval.unwrap().depth, Some(20));
        assert_eq!(record.notes[1].eval.unwrap().score, Score::Centipawns(-105));
        assert_eq!(record.notes[2].eval.unwrap().score, Score::Mate(-3));
        assert_eq!(record.variations.len(), 2);
        let first = &record.variations[0];
        assert_eq!((first.at, first.game.moves().len()), (0, 3));
        assert_eq!(first.notes[1].nags, [6]);
        assert_eq!(first.variations[0].at, 1);
        assert_eq!(record.outcome.unwrap().to_string(), "1-0");
    }

    #[test]
    fn a_comment_with_no_end_does_not_take_the_next_game() {
        let text = "[Event \"A\"]\n\n1. e4 { no end\n\n[Event \"B {\"]\n\n1. d4 d5 *\n\n\
                    [Event \"C\"]\n\n1. c4 { no end";
        // The parts of the input must not change the result.
        struct Slow<'a>(&'a [u8]);
        impl Read for Slow<'_> {
            fn read(&mut self, target: &mut [u8]) -> io::Result<usize> {
                let count = self.0.len().min(target.len()).min(1);
                target[..count].copy_from_slice(&self.0[..count]);
                self.0 = &self.0[count..];
                Ok(count)
            }
        }
        for games in [read(text), Records::new(Slow(text.as_bytes())).collect()] {
            assert_eq!(games.len(), 3);
            assert!(matches!(games[0], Err(PgnError::Game { number: 1, .. })));
            assert_eq!(games[1].as_ref().unwrap().game.moves().len(), 2);
            assert!(matches!(games[2], Err(PgnError::Game { number: 3, .. })));
        }
    }

    #[test]
    fn variations_with_a_fault_give_an_error() {
        let deep = format!("1. e4 {} *", "(1. d4 ".repeat(100));
        for text in [
            "(1. e4) *",
            "1. e4 (1. d4 *",
            "1. e4 ) *",
            "1. e4 (1. Ke5) *",
            &deep,
        ] {
            let games = read(&format!(
                "[White \"A\"]\n\n{text}\n\n[White \"B\"]\n\n1. d4 *\n"
            ));
            assert_eq!(games.len(), 2, "{text}");
            assert!(games[0].is_err(), "{text}");
            assert!(games[1].is_ok(), "{text}");
        }
    }

    #[test]
    fn a_null_move_ends_the_text_of_a_variation() {
        let record = one("1. e4 (1. d4 -- (1... d5 {x}) 2. c4) (1. --) 1... e5 $2 *");
        assert_eq!(record.variations.len(), 1);
        assert_eq!(record.variations[0].game.moves().len(), 1);
        assert_eq!(record.notes[1].nags, [2]);
    }

    #[test]
    fn bad_commands_stay_in_the_text() {
        let comment = "[%clk 1:xx] [%clk -1] [%eval nan] [%eval inf] [%cal Ge2] [%csl Ze4] [%";
        let record = one(&format!("1. e4 {{ {comment} }} *"));
        assert_eq!(record.notes[0].comment, comment);
        assert_eq!(record.clocks[0], None);
        assert_eq!(read_clock("99999999999999999999:00"), None);
        assert_eq!(read_clock("999999999999999999:00:00"), None);
        assert_eq!(read_arrow("G\u{e9}e2e4"), None);
    }

    #[test]
    fn a_fault_of_the_input_is_the_last_item() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("the disk is away"))
            }
        }
        let games: Vec<_> = Records::new(Broken).take(5).collect();
        assert!(matches!(games[..], [Err(PgnError::Read(_))]));
    }
}
