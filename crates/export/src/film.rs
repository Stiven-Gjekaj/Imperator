//! A game, or a part of it, as a row of pictures.

use std::fmt::Write;
use std::ops::RangeInclusive;
use std::time::Duration;

use imperator_core::pgn::{Note, Record};
use resvg::tiny_skia::{Pixmap, Transform};
use shakmaty::{Color as Side, KnownOutcome, Position};

use crate::drawing::{self, FONT, escape};
use crate::picture::{Picture, Pieces, Slide, document, steps};
use crate::{ExportError, Theme};

/// The colors of the two bars with the names.
const BAR: &str = "#1e1721";
const INK: &str = "#f5eee1";
const QUIET: &str = "#a898a6";
const ACTIVE: &str = "#8e2a63";

/// The time of a piece on its way, and the number of pictures for it.
const SLIDE: Duration = Duration::from_millis(180);
const SLIDES: u32 = 6;

/// A game that becomes a GIF file or a video. Change the fields, then write
/// it.
#[derive(Clone, Debug)]
pub struct Film<'a> {
    pub record: &'a Record,
    pub theme: &'a Theme,
    /// The side at the bottom.
    pub side: Side,
    /// The positions to show: 0 is the start, and 1 is after the first move.
    pub moves: RangeInclusive<usize>,
    /// The width in pixels, from 160 to 1440. The real width is a multiple
    /// of 16.
    pub size: u32,
    /// The time of each position, from 50 milliseconds to 20 seconds.
    pub speed: Duration,
    /// The time of the last position.
    pub hold: Duration,
    pub coordinates: bool,
    /// The bars with the names and the result.
    pub names: bool,
    /// The clocks in the bars. The game must have them.
    pub clocks: bool,
    /// The arrows and the circles of the notes.
    pub marks: bool,
}

/// One picture and the time that it stays.
pub(crate) struct Frame {
    pub pixmap: Pixmap,
    pub time: Duration,
}

impl<'a> Film<'a> {
    /// The full game with one second for each move.
    pub fn new(record: &'a Record, theme: &'a Theme) -> Film<'a> {
        Film {
            record,
            theme,
            side: Side::White,
            moves: 0..=record.game.moves().len(),
            size: 480,
            speed: Duration::from_secs(1),
            hold: Duration::from_secs(3),
            coordinates: true,
            names: true,
            clocks: true,
            marks: true,
        }
    }

    /// The width and the height of the pictures. The two are even numbers,
    /// because a video needs this.
    pub fn dimensions(&self) -> (u32, u32) {
        let size = self.size.clamp(160, 1440) / 16 * 16;
        (size, size + 2 * self.bar(size))
    }

    fn bar(&self, size: u32) -> u32 {
        if self.names || self.clocks {
            size.div_ceil(26) * 2
        } else {
            0
        }
    }

    /// Makes each picture and gives it to `each`. With `smooth`, the pieces
    /// slide to their squares.
    ///
    /// `progress` gets the number of complete positions and the number of all
    /// positions. The work stops when it answers `false`.
    pub(crate) fn frames(
        &self,
        smooth: bool,
        progress: &mut dyn FnMut(usize, usize) -> bool,
        each: &mut dyn FnMut(Frame) -> Result<(), ExportError>,
    ) -> Result<(), ExportError> {
        let last = self.record.game.moves().len();
        let (start, end) = (*self.moves.start(), (*self.moves.end()).min(last));
        if start > end {
            let problem = "this part of the game has no position".to_string();
            return Err(ExportError::Value(problem));
        }
        let limits = (Duration::from_millis(50), Duration::from_secs(20));
        let speed = self.speed.clamp(limits.0, limits.1);
        let hold = self.hold.clamp(limits.0, limits.1);
        let pieces = Pieces::new(self.theme, self.dimensions().0)?;
        let total = end - start + 1;
        for (done, moves) in (start..=end).enumerate() {
            if !progress(done, total) {
                return Err(ExportError::Stopped);
            }
            let mut time = if moves == end { hold } else { speed };
            if smooth && moves > start && speed > SLIDE * 2 {
                for step in 1..SLIDES {
                    let part = step as f32 / SLIDES as f32;
                    // The piece starts and stops softly.
                    let part = part * part * (3.0 - 2.0 * part);
                    let pixmap = self.paint(&pieces, moves, Some(part))?;
                    let time = SLIDE / SLIDES;
                    each(Frame { pixmap, time })?;
                }
                time = time.saturating_sub(SLIDE / SLIDES * (SLIDES - 1));
            }
            let pixmap = self.paint(&pieces, moves, None)?;
            each(Frame { pixmap, time })?;
        }
        progress(total, total);
        Ok(())
    }

    /// Paints the position after some number of moves. With `part`, the piece
    /// of the last move is between its squares.
    fn paint(
        &self,
        pieces: &Pieces,
        moves: usize,
        part: Option<f32>,
    ) -> Result<Pixmap, ExportError> {
        let game = &self.record.game;
        let (width, height) = self.dimensions();
        let bar = self.bar(width);
        let mut target = drawing::pixmap(width, height)?;
        let mut picture = Picture::of_game(game, moves);
        let mut slides = Vec::new();
        if let Some(part) = part {
            let before = game.positions()[moves - 1].board();
            picture.board = before.clone();
            picture.check = None;
            for (from, to) in steps(&game.moves()[moves - 1]) {
                if let Some(piece) = before.piece_at(from) {
                    slides.push(Slide {
                        piece,
                        from,
                        to,
                        part,
                    });
                }
            }
        } else if self.marks {
            picture = picture.with_note(self.note(moves));
        }
        picture.side = self.side;
        picture.coordinates = self.coordinates;
        let (top, size) = (bar as f32, width as f32);
        picture.paint(self.theme, pieces, &mut target, top, size, &slides)?;
        if bar > 0 {
            let content = self.bars(moves, width as f32, bar as f32);
            let tree = drawing::parse(&document(width as f32, height as f32, &content))?;
            resvg::render(&tree, Transform::identity(), &mut target.as_mut());
        }
        Ok(target)
    }

    fn note(&self, moves: usize) -> &Note {
        match moves.checked_sub(1) {
            Some(index) => self.record.notes.get(index).unwrap_or(&self.record.start),
            None => &self.record.start,
        }
    }

    /// The bars above and below the board.
    fn bars(&self, moves: usize, width: f32, bar: f32) -> String {
        let game = &self.record.game;
        let font = (bar * 0.48).round();
        let mut out = format!("<g font-family=\"'{FONT}'\" font-size=\"{font}\">");
        for (side, top) in [(!self.side, 0.0), (self.side, width + bar)] {
            let _ = write!(
                out,
                "<path d=\"M0 {top}h{width}v{bar}H0z\" fill=\"{BAR}\"/>"
            );
            let base = top + bar * 0.5 + font * 0.36;
            let gap = bar * 0.3;
            let mut right = width - gap;
            if self.clocks
                && let Some(time) = self.clock(side, moves)
            {
                let text = clock_text(time);
                let box_width = text.chars().count() as f32 * font * 0.64 + gap;
                let turn = game.positions()[moves].turn() == side;
                if turn && !self.at_end(moves) {
                    let _ = write!(
                        out,
                        "<rect x=\"{}\" y=\"{}\" width=\"{box_width}\" height=\"{}\" \
                         rx=\"{}\" fill=\"{ACTIVE}\"/>",
                        width - box_width - gap / 2.0,
                        top + bar * 0.14,
                        bar * 0.72,
                        bar * 0.14
                    );
                }
                let _ = write!(
                    out,
                    "<text x=\"{right}\" y=\"{base}\" text-anchor=\"end\" fill=\"{INK}\">{text}</text>"
                );
                right -= box_width + gap;
            }
            if !self.names {
                continue;
            }
            if let Some(score) = self.score(side, moves) {
                let _ = write!(
                    out,
                    "<text x=\"{right}\" y=\"{base}\" text-anchor=\"end\" font-weight=\"bold\" \
                     fill=\"#e3bf6e\">{score}</text>"
                );
                right -= font * 2.0;
            }
            let room = ((right - gap) / (font * 0.64)).max(0.0) as usize;
            let (name, rating) = self.name(side, room);
            let _ = write!(
                out,
                "<text x=\"{gap}\" y=\"{base}\" fill=\"{INK}\">{} <tspan fill=\"{QUIET}\">{}</tspan></text>",
                escape(&name),
                escape(&rating)
            );
        }
        out.push_str("</g>");
        out
    }

    fn at_end(&self, moves: usize) -> bool {
        self.record.outcome.is_some() && moves == self.record.game.moves().len()
    }

    /// The points of a side, when the film shows the end of the game.
    fn score(&self, side: Side, moves: usize) -> Option<&'static str> {
        let outcome = self.record.outcome.filter(|_| self.at_end(moves))?;
        Some(match outcome {
            KnownOutcome::Draw => "½",
            KnownOutcome::Decisive { winner } if winner == side => "1",
            KnownOutcome::Decisive { .. } => "0",
        })
    }

    /// The name and the rating in this number of signs.
    fn name(&self, side: Side, room: usize) -> (String, String) {
        let (mut name, rating) = player(self.record, side);
        let length = name.chars().count();
        let free = room.saturating_sub(rating.chars().count() + 1);
        if length > free {
            name = name.chars().take(free.saturating_sub(1)).collect();
            name = format!("{}…", name.trim_end());
        }
        (name, rating)
    }

    /// The clock of a side after some number of moves.
    fn clock(&self, side: Side, moves: usize) -> Option<Duration> {
        let record = self.record;
        if record.clocks.iter().all(Option::is_none) {
            return None;
        }
        let played = (0..moves).rev();
        let mut own = played.filter(|index| record.game.positions()[*index].turn() == side);
        let last = own.find_map(|index| record.clocks.get(index).copied().flatten());
        last.or_else(|| record.time_control().map(|(start, _)| start))
    }
}

/// The name and the rating of a player. A rating that is not a number is
/// empty.
pub(crate) fn player(record: &Record, side: Side) -> (String, String) {
    let tag = |name: &str| crate::clean_line(record.tag(name).unwrap_or_default(), 200);
    let mut name = tag(side.fold_wb("White", "Black"));
    if name.is_empty() || name == "?" {
        name = side.fold_wb("White", "Black").to_string();
    }
    let mut rating = tag(side.fold_wb("WhiteElo", "BlackElo"));
    if !rating.chars().all(|c| c.is_ascii_digit()) {
        rating.clear();
    }
    (name, rating)
}

/// A clock such as `1:02:03`, `4:59`, or `0:09.8`.
pub(crate) fn clock_text(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else if seconds < 20 {
        format!("0:{rest:02}.{}", time.subsec_millis() / 100)
    } else {
        format!("{minutes}:{rest:02}")
    }
}

#[cfg(test)]
pub mod tests {
    use imperator_core::pgn::Records;

    use super::*;

    pub fn record() -> Record {
        let text = "[White \"A <b>&\"]\n[Black \"A name that is much too long for the bar of a small film\"]\n\
                    [WhiteElo \"1500\"]\n[BlackElo \"<i>\"]\n[TimeControl \"60+1\"]\n\n\
                    1. e4 { [%clk 0:00:59] } e5 { [%clk 0:00:08.5] } 2. Qh5 { [%cal Gh5f7] } Nc6 \
                    3. Bc4 Nf6 4. Qxf7# 1-0\n";
        Records::new(text.as_bytes()).next().unwrap().unwrap()
    }

    fn times(film: &Film, smooth: bool) -> Vec<Duration> {
        let mut times = Vec::new();
        let mut each = |frame: Frame| {
            assert_eq!(
                (frame.pixmap.width(), frame.pixmap.height()),
                film.dimensions()
            );
            times.push(frame.time);
            Ok(())
        };
        film.frames(smooth, &mut |_, _| true, &mut each).unwrap();
        times
    }

    #[test]
    fn each_position_has_its_time() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 170;
        assert_eq!(film.dimensions(), (160, 188));
        assert_eq!(times(&film, false).len(), 8);
        let total: Duration = times(&film, false).iter().sum();
        assert_eq!(total, Duration::from_secs(10));
        let smooth = times(&film, true);
        assert_eq!(smooth.len(), 8 + 7 * 5);
        assert_eq!(smooth.iter().sum::<Duration>(), total);
        film.moves = 2..=3;
        film.names = false;
        film.clocks = false;
        assert_eq!(film.dimensions(), (160, 160));
        assert_eq!(times(&film, false).len(), 2);
    }

    #[test]
    fn a_wrong_part_gives_an_error_and_not_a_panic() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 160;
        film.moves = 90..=99;
        let result = film.frames(true, &mut |_, _| true, &mut |_| Ok(()));
        assert!(matches!(result, Err(ExportError::Value(_))));
        film.moves = 7..=99;
        assert_eq!(times(&film, true).len(), 1);
    }

    #[test]
    fn a_person_can_stop_the_work() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 160;
        let mut count = 0;
        let mut each = |_| {
            count += 1;
            Ok(())
        };
        let result = film.frames(false, &mut |done, total| done < total / 2, &mut each);
        assert!(matches!(result, Err(ExportError::Stopped)));
        assert_eq!(count, 4);
    }

    #[test]
    fn the_bars_have_the_names_the_clocks_and_the_result() {
        let (record, theme) = (record(), Theme::default());
        let film = Film::new(&record, &theme);
        let first = film.bars(0, 480.0, 38.0);
        assert!(first.contains("A &lt;b&gt;&amp; <tspan fill=\"#a898a6\">1500</tspan>"));
        assert_eq!(first.matches(">1:00<").count(), 2);
        assert!(first.contains("…") && !first.contains("<i>"));
        assert!(!first.contains("#e3bf6e"));
        let later = film.bars(3, 480.0, 38.0);
        assert!(later.contains(">0:59<") && later.contains(">0:08.5<"));
        let last = film.bars(7, 480.0, 38.0);
        assert!(last.contains("#e3bf6e\">1<") && last.contains("#e3bf6e\">0<"));
        assert!(!last.contains("<rect"));
    }
}
