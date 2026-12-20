//! One game at the table: the two players, the game, and the list of moves.
//!
//! This file has no window and no thread. It tells who must do something
//! next, and the caller does it.

use std::cell::Cell;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use imperator_brain::Taste;
use imperator_coach::endgame::{ENDGAMES, Endgame, Goal};
use imperator_core::pgn::Record;
use imperator_core::{Elo, Game};
use imperator_match::{Action, Ending, Event, Match, MatchError, Reason, Saved, TimeControl};
use serde::{Deserialize, Serialize};
use shakmaty::{ByColor, Color, KnownOutcome, Position};

use crate::mind::{Question, Thought, Time};
use crate::tree::Tree;
use crate::words::{mark, t, tf};

/// A bot with no clock thinks as in a game of ten minutes.
const CALM: Duration = Duration::from_secs(600);

/// A bot as it sits at the table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bot {
    pub name: String,
    pub elo: u16,
    /// The key of the opponent in the list, or an empty text.
    #[serde(default)]
    pub key: String,
    /// It waits as long as a human before it moves.
    pub human_time: bool,
    /// Multiplies the time of a human.
    #[serde(default = "one")]
    pub slow: f32,
}

fn slot(id: Option<i64>) -> Arc<OnceLock<i64>> {
    Arc::new(id.map_or_else(OnceLock::new, OnceLock::from))
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Seat {
    /// A person at this computer.
    Person(String),
    Bot(Bot),
    /// A person or a bot that plays through the network.
    Remote(String),
}

impl Seat {
    pub fn name(&self) -> &str {
        match self {
            Seat::Person(name) | Seat::Remote(name) => name,
            Seat::Bot(bot) => &bot.name,
        }
    }

    pub fn bot(&self) -> Option<&Bot> {
        match self {
            Seat::Bot(bot) => Some(bot),
            _ => None,
        }
    }

    pub fn is_person(&self) -> bool {
        matches!(self, Seat::Person(_))
    }
}

/// All that the disk keeps of a game that runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub play: Saved,
    pub white: Seat,
    pub black: Seat,
    pub hints: u32,
    /// A game of the ladder, see P15.
    #[serde(default)]
    pub ladder: bool,
    /// The endgame that the person practises, as its place in the list.
    #[serde(default)]
    pub drill: Option<usize>,
    /// The number of the game in the library, if it is there.
    #[serde(default)]
    pub id: Option<i64>,
    /// The start of the game, in seconds after 1970.
    #[serde(default)]
    pub date: i64,
    #[serde(default)]
    pub first: usize,
}

/// A game that a person looks at. Nobody plays it.
#[derive(Clone, Debug)]
pub struct Study {
    pub record: Record,
    /// The side of the person, if the person played the game.
    pub side: Option<Color>,
}

/// Where the game runs. A different program has the last word about a game
/// with a friend or on Lichess.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Here,
    Friend,
    Lichess,
}

/// What a bot thinks about its game.
#[derive(Clone, Copy, Debug, Default)]
struct Mood {
    points: Option<f32>,
    draw: f32,
    /// The moves in a row with almost no hope.
    hopeless: u8,
}

pub struct Table {
    pub play: Match,
    /// The number of moves that were on the board before the game, for example
    /// the moves of an opening.
    pub first: usize,
    pub seats: ByColor<Seat>,
    pub tree: Tree,
    /// The number of hints that the person used.
    pub hints: u32,
    pub ladder: bool,
    /// The endgame that the person practises. The bot then never agrees to a
    /// draw and never resigns.
    pub drill: Option<&'static Endgame>,
    /// The number of the game in the library. The thread of the library
    /// writes it when the game gets there.
    pub id: Arc<OnceLock<i64>>,
    pub date: i64,
    pub study: Option<Study>,
    /// The library has a text of the moves that this window wrote.
    wrote: Cell<bool>,
    pub place: Place,
    /// The address of a game that runs on a site.
    pub site: Option<String>,
    /// The styles of the two bots. The disk does not keep them.
    pub tastes: ByColor<Arc<Taste>>,
    moods: ByColor<Mood>,
}

impl Table {
    pub fn new(start: Game, seats: ByColor<Seat>, controls: ByColor<Option<TimeControl>>) -> Table {
        Table {
            tree: Tree::from_game(&start),
            first: start.moves().len(),
            play: Match::new(start, controls),
            seats,
            hints: 0,
            ladder: false,
            drill: None,
            id: Arc::default(),
            date: now_unix(),
            study: None,
            wrote: Cell::new(false),
            place: Place::Here,
            site: None,
            tastes: ByColor::default(),
            moods: ByColor::default(),
        }
    }

    pub fn keep(&self, now: Duration) -> Kept {
        Kept {
            play: self.play.save(now),
            white: self.seats.white.clone(),
            black: self.seats.black.clone(),
            hints: self.hints,
            ladder: self.ladder,
            drill: self
                .drill
                .and_then(|drill| ENDGAMES.iter().position(|one| one == drill)),
            id: self.id.get().copied(),
            date: self.date,
            first: self.first,
        }
    }

    /// Opens a game that is complete, with its notes and its variations.
    pub fn study(record: Record, id: Option<i64>, side: Option<Color>) -> Table {
        let name = |tag| record.tag(tag).unwrap_or("?").to_string();
        let seats = ByColor {
            white: Seat::Remote(name("White")),
            black: Seat::Remote(name("Black")),
        };
        let mut table = Table::new(record.game.at(0), seats, ByColor::default());
        for play in record.game.moves() {
            let turn = table.play.turn();
            // A file can continue a game after a draw by the rules.
            if table
                .play
                .act(turn, Action::Play(*play), Duration::ZERO)
                .is_err()
            {
                break;
            }
        }
        table.tree = Tree::from_record(&record);
        table.id = slot(id);
        table.study = Some(Study { record, side });
        table
    }

    /// The game with all that the tree has.
    pub fn record(&self) -> Record {
        let mut record = match &self.study {
            Some(study) => study.record.clone(),
            None => self.plain_record(),
        };
        self.tree.write(&mut record);
        record
    }

    /// The game as PGN, if the tree has more than the plain game: a note, a
    /// sign, or a variation.
    pub fn changed_text(&self) -> Option<String> {
        let before = match &self.study {
            Some(study) => study.record.to_string(),
            None => {
                let mut record = self.plain_record();
                Tree::from_game(self.play.game()).write(&mut record);
                record.clocks = self.play.clocks().to_vec();
                record.to_string()
            }
        };
        let now = self.record().to_string();
        (now != before).then_some(now)
    }

    /// The text that the library needs now. It also needs the plain text after
    /// the person took back each change, because it still has the older text.
    pub fn text_to_store(&self) -> Option<String> {
        let text = self.changed_text();
        let older = self.wrote.replace(text.is_some());
        text.or_else(|| older.then(|| self.record().to_string()))
    }

    fn plain_record(&self) -> Record {
        let mut record = Record::default();
        let (day, time) = imperator_library::moment(self.date);
        record.set_tag("Event", "Imperator");
        record.set_tag("Site", self.site.as_deref().unwrap_or("?"));
        record.set_tag("Date", day.clone());
        record.set_tag("Round", "?");
        record.set_tag("White", self.seats.white.name());
        record.set_tag("Black", self.seats.black.name());
        record.set_outcome(self.play.ending().map(|ending| match ending.winner {
            Some(winner) => KnownOutcome::Decisive { winner },
            None => KnownOutcome::Draw,
        }));
        record.set_tag("UTCDate", day);
        record.set_tag("UTCTime", time);
        for (side, tag) in [(Color::White, "WhiteElo"), (Color::Black, "BlackElo")] {
            if let Some(bot) = self.seats.get(side).bot() {
                record.set_tag(tag, bot.elo.to_string());
            }
        }
        if let Some(control) = self.play.controls().white {
            record.set_tag("TimeControl", control.to_string());
        }
        record
    }

    /// Opens a game from the disk. The clocks stop until the game resumes.
    pub fn open(kept: Kept) -> Result<Table, MatchError> {
        let play = Match::open(&kept.play)?;
        Ok(Table {
            tree: Tree::from_game(play.game()),
            play,
            first: kept.first,
            seats: ByColor {
                white: kept.white,
                black: kept.black,
            },
            hints: kept.hints,
            ladder: kept.ladder,
            drill: kept.drill.and_then(|place| ENDGAMES.get(place)),
            id: slot(kept.id),
            date: kept.date,
            study: None,
            wrote: Cell::new(false),
            place: Place::Here,
            site: None,
            tastes: ByColor::default(),
            moods: ByColor::default(),
        })
    }

    pub fn over(&self) -> bool {
        self.study.is_some() || self.play.ending().is_some()
    }

    /// The sides that the people at this computer move.
    pub fn hands(&self) -> ByColor<bool> {
        self.seats.as_ref().map(Seat::is_person)
    }

    /// The side that sits at the bottom of the board.
    pub fn bottom(&self) -> Color {
        if let Some(study) = &self.study {
            return study.side.unwrap_or(Color::White);
        }
        if self.seats.black.is_person() && !self.seats.white.is_person() {
            Color::Black
        } else {
            Color::White
        }
    }

    /// True if the result tells something about a level: the two sides start
    /// from the usual position and have the same clock.
    pub fn is_even(&self) -> bool {
        let controls = self.play.controls();
        controls.white == controls.black
            && self.play.game().positions()[0] == *Game::default().position()
    }

    /// The side of the only person at this computer.
    pub fn person(&self) -> Option<Color> {
        if let Some(study) = &self.study {
            return study.side;
        }
        let hands = self.hands();
        (hands.white != hands.black).then(|| hands.find(|hand| *hand).expect("one is true"))
    }

    /// True if one of the two players is somebody in the network.
    pub fn remote(&self) -> bool {
        self.seats
            .iter()
            .any(|seat| matches!(seat, Seat::Remote(_)))
    }

    pub fn act(
        &mut self,
        side: Color,
        action: Action,
        now: Duration,
    ) -> Result<Vec<Event>, MatchError> {
        let events = self.play.act(side, action, now)?;
        for event in &events {
            self.follow(*event);
        }
        Ok(events)
    }

    /// Takes the game of the other program: the moves, the clocks, and the
    /// result. The offers stay, because a saved game does not have them.
    pub fn sync(&mut self, game: &Saved, runs: bool, now: Duration) -> Result<(), MatchError> {
        let mut play = Match::open(game)?;
        let before = self.play.game().moves();
        let after = play.game().moves().to_vec();
        let longer = after.len() > before.len();
        // A takeback removes all offers.
        let shorter = after.len() < before.len();
        if after.starts_with(before) {
            let clocks = play.clocks();
            let watches = self.live();
            for (place, one) in after.iter().enumerate().skip(before.len()) {
                if let Some(new) = self.tree.extend(*one) {
                    self.tree.node_mut(new).clock = clocks.get(place).copied().flatten();
                    if watches {
                        self.tree.go(new);
                    }
                }
            }
        } else {
            self.tree = Tree::from_game(play.game());
        }
        if play.ending().is_none() && !shorter {
            let turn = play.turn();
            // A move is the answer to an offer of the other side.
            let offers = [
                (self.play.draw_offer(), Action::OfferDraw),
                (
                    self.play.takeback_offer().filter(|_| !longer),
                    Action::AskTakeback,
                ),
            ];
            for (side, action) in offers {
                if let Some(side) = side.filter(|side| !longer || *side != turn) {
                    let _ = play.act(side, action, now);
                }
            }
        }
        if runs {
            play.resume(now);
        }
        self.play = play;
        Ok(())
    }

    /// Ends a game that has no result. Afterwards a person can look at it.
    pub fn stop(&mut self) {
        self.study = Some(Study {
            record: self.record(),
            side: self.person(),
        });
        self.place = Place::Here;
    }

    /// Keeps an offer, or the answer to it, that the other program reports.
    /// All other events come with the next [`Table::sync`].
    pub fn hear(&mut self, event: Event, now: Duration) {
        let (side, action) = match event {
            Event::DrawOffered(side) => (side, Action::OfferDraw),
            Event::DrawDeclined(side) => (side, Action::AnswerDraw(false)),
            Event::TakebackAsked(side) => (side, Action::AskTakeback),
            Event::TakebackDeclined(side) => (side, Action::AnswerTakeback(false)),
            _ => return,
        };
        let _ = self.play.act(side, action, now);
    }

    /// Goes back so that the side can select another move. The caller has the
    /// permission.
    pub fn take_back(&mut self, side: Color, now: Duration) -> Option<Event> {
        let moves = self.play.before_last_move_of(side)?;
        let event = self.play.take_back_to(moves, now);
        self.follow(event);
        Some(event)
    }

    /// Changes the list of moves as the game changes.
    pub fn follow(&mut self, event: Event) {
        match event {
            Event::Played { play, .. } => {
                let last = self.tree.last();
                let watches = self.tree.at() == last;
                if let Some(new) = self.tree.extend(play) {
                    self.tree.node_mut(new).clock = self.play.clocks().last().copied().flatten();
                    if watches {
                        self.tree.go(new);
                    }
                }
            }
            Event::TakenBack(_) => self.tree = Tree::from_game(self.play.game()),
            _ => {}
        }
    }

    /// The board shows the position of the game, and not an older one.
    pub fn live(&self) -> bool {
        self.tree.at() == self.tree.last()
    }

    /// The question for a bot that must move now.
    pub fn question(&self, now: Duration) -> Option<Question> {
        if self.over() {
            return None;
        }
        self.question_of_turn(now)
    }

    /// The same question, also if the rules of this program ended the game.
    pub fn question_of_turn(&self, now: Duration) -> Option<Question> {
        let side = self.play.turn();
        let bot = self.seats.get(side).bot()?;
        let control = *self.play.controls().get(side);
        let time = match (control, self.play.left(side, now)) {
            (Some(control), Some(left)) => Time {
                start: control.start,
                increment: control.increment,
                left,
            },
            _ => Time {
                start: CALM,
                increment: Duration::ZERO,
                left: CALM,
            },
        };
        let elo = Elo::nearest(bot.elo.into());
        let other = self.seats.get(!side).bot();
        Some(Question {
            game: self.play.game().clone(),
            elo,
            opponent: other.map_or(elo, |bot| Elo::nearest(bot.elo.into())),
            temperature: 1.0,
            pace: bot.human_time.then_some(time),
            slow: bot.slow,
            taste: self.tastes.get(side).clone(),
            before: self.moods.get(side).points,
        })
    }

    /// What a bot does with its thought: it plays, or it has no hope and
    /// resigns. `luck` is a number from 0 to 1.
    ///
    /// The hope comes from Maia-3 for the level of the bot. A beginner can
    /// still win a game with a queen less, so a beginner plays on. P9 of the
    /// specification asks for this, and not for a fixed evaluation.
    pub fn decide(&mut self, side: Color, thought: &Thought, luck: f32) -> Action {
        let mood = self.moods.get_mut(side);
        mood.points = Some(thought.points);
        mood.draw = thought.draw;
        mood.hopeless = if thought.points < 0.035 {
            mood.hopeless + 1
        } else {
            0
        };
        let against_person = self.drill.is_none() && !matches!(self.seats.get(!side), Seat::Bot(_));
        if against_person && mood.hopeless >= 3 && luck < 0.4 {
            Action::Resign
        } else {
            Action::Play(thought.play)
        }
    }

    /// A bot accepts a draw when it does not expect more from the game.
    pub fn accepts_draw(&self, side: Color) -> bool {
        if self.drill.is_some() {
            return false;
        }
        let mood = self.moods.get(side);
        let moves = self.play.game().moves().len();
        match mood.points {
            // Nobody agrees to a draw in the first moves.
            Some(_) if moves < 20 => false,
            Some(points) => points < 0.42 || (points < 0.55 && mood.draw > 0.35),
            None => false,
        }
    }

    /// True if the person has the goal of the endgame. Nothing before the end.
    pub fn drill_done(&self) -> Option<bool> {
        let drill = self.drill?;
        let winner = self.play.ending()?.winner;
        let side = Color::from(drill.side());
        Some(winner == Some(side) || (winner.is_none() && drill.goal == Goal::Draw))
    }

    /// The points of the side at the bottom, for the level that adapts.
    pub fn score_of(&self, side: Color) -> Option<f32> {
        Some(match self.play.ending()?.winner {
            Some(winner) if winner == side => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        })
    }
}

/// The time of now, in seconds after 1970.
pub fn now_unix() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs() as i64)
}

/// The level after a game, so that the next result is nearer to even. The
/// step gets smaller with each game.
pub fn adapted(level: u16, score: f32, games: u32) -> u16 {
    let step = (160.0 * 0.85f32.powi(games.min(40) as i32)).max(30.0);
    let level = f32::from(level) + step * (score - 0.5) * 2.0;
    Elo::nearest(level.round() as i64).get()
}

/// The result in words.
pub fn result_text(ending: Ending) -> (&'static str, &'static str) {
    let title = match ending.winner {
        Some(color) => color.fold_wb(mark("White wins"), mark("Black wins")),
        None => mark("Draw"),
    };
    let reason = match ending.reason {
        Reason::Checkmate => mark("Checkmate"),
        Reason::Stalemate => mark("Stalemate"),
        Reason::Material => mark("No side can win"),
        Reason::Repetition => mark("The same position three times"),
        Reason::FiftyMoves => mark("Fifty moves with no progress"),
        Reason::Time => mark("The time is over"),
        Reason::Resignation => mark("Resignation"),
        Reason::Agreement => mark("The players agreed"),
        Reason::Abandoned => mark("One side left the game"),
    };
    (title, reason)
}

pub fn side_name(color: Color) -> &'static str {
    color.fold_wb(mark("White"), mark("Black"))
}

/// The captured pieces of each side, and the difference of material for
/// White. The pieces that the first position does not have are not captured.
/// A promotion can make the numbers unusual, so a number never goes
/// below zero.
pub fn captured(
    start: &shakmaty::Chess,
    position: &shakmaty::Chess,
) -> (ByColor<Vec<shakmaty::Role>>, i32) {
    use shakmaty::Role;
    let values = [
        (Role::Pawn, 1),
        (Role::Knight, 3),
        (Role::Bishop, 3),
        (Role::Rook, 5),
        (Role::Queen, 9),
    ];
    let count = |position: &shakmaty::Chess, color: Color, role: Role| {
        position.board().by_piece(role.of(color)).count()
    };
    let lost = ByColor::new_with(|color| {
        values
            .iter()
            .flat_map(|(role, _)| {
                let now = count(position, color, *role);
                let lost = count(start, color, *role).saturating_sub(now);
                std::iter::repeat_n(*role, lost)
            })
            .collect()
    });
    let value = |color| {
        values
            .iter()
            .map(|(role, value)| count(position, color, *role) as i32 * value)
            .sum::<i32>()
    };
    (lost, value(Color::White) - value(Color::Black))
}

/// The two clocks as a person says them, or nothing without a clock.
pub fn clock_words(table: &Table, now: Duration) -> Option<String> {
    let one = |color: Color| {
        let seconds = table.play.left(color, now)?.as_secs();
        let (minutes, seconds) = (seconds / 60, seconds % 60);
        let time = if minutes == 0 {
            tf("{} seconds", &[&seconds])
        } else {
            tf("{} minutes {} seconds", &[&minutes, &seconds])
        };
        Some(format!("{}: {time}", t(side_name(color))))
    };
    let clocks: Vec<String> = Color::ALL.into_iter().filter_map(one).collect();
    (!clocks.is_empty()).then(|| format!("{}.", clocks.join(". ")))
}

/// The time on a clock, as the window shows it.
pub fn clock_text(left: Duration) -> String {
    let tenths = left.as_millis().div_ceil(100);
    let seconds = left.as_millis().div_ceil(1000);
    if left < Duration::from_secs(20) {
        format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
    } else if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::ZERO;

    fn bot(elo: u16) -> Seat {
        Seat::Bot(Bot {
            name: "Test".to_string(),
            elo,
            key: String::new(),
            human_time: true,
            slow: 1.0,
        })
    }

    fn person() -> Seat {
        Seat::Person("You".to_string())
    }

    fn table(white: Seat, black: Seat) -> Table {
        Table::new(
            Game::default(),
            ByColor { white, black },
            ByColor::new_with(|_| Some("300+3".parse().unwrap())),
        )
    }

    fn play(table: &mut Table, moves: &str) {
        for text in moves.split_whitespace() {
            let side = table.play.turn();
            let play = table.play.game().clone().play_uci(text).unwrap();
            table.act(side, Action::Play(play), NOW).unwrap();
        }
    }

    fn thought(table: &Table, points: f32) -> Thought {
        Thought {
            play: table.play.game().position().legal_moves()[0],
            wait: NOW,
            points,
            draw: 0.1,
        }
    }

    #[test]
    fn asks_only_a_bot_that_must_move() {
        let mut table = table(person(), bot(1500));
        assert!(table.question(NOW).is_none());
        play(&mut table, "e2e4");
        let question = table.question(NOW).unwrap();
        assert_eq!(question.elo.get(), 1500);
        assert_eq!(question.game.moves().len(), 1);
        assert_eq!(question.pace.unwrap().start, Duration::from_secs(300));
        table.act(Color::White, Action::Resign, NOW).unwrap();
        assert!(table.question(NOW).is_none());
    }

    /// The library still has the older text after the person takes back a
    /// change, so it needs the plain text one time.
    #[test]
    fn a_taken_back_note_also_goes_to_the_library() {
        let mut table = table(person(), bot(1500));
        let play = table.play.game().clone().play_uci("e2e4").unwrap();
        table.act(Color::White, Action::Play(play), NOW).unwrap();
        assert_eq!(table.text_to_store(), None);
        table.tree.node_mut(1).note.comment = "Good".to_string();
        assert!(table.text_to_store().unwrap().contains("Good"));
        table.tree.node_mut(1).note.comment.clear();
        let text = table.text_to_store().unwrap();
        assert!(text.contains("e4") && !text.contains("Good"));
        assert_eq!(table.text_to_store(), None);
    }

    #[test]
    fn a_bot_never_gives_up_in_a_practice() {
        let find = |goal| ENDGAMES.iter().find(|one| one.goal == goal).unwrap();
        let drill = find(Goal::Win);
        let mut table = Table::new(
            drill.game(),
            ByColor {
                white: person(),
                black: bot(3000),
            },
            ByColor::default(),
        );
        table.drill = Some(drill);
        let side = Color::from(drill.side());
        let thought = |table: &Table| Thought {
            play: table.play.game().position().legal_moves()[0],
            wait: NOW,
            points: 0.0,
            draw: 0.0,
        };
        for _ in 0..5 {
            let thought = thought(&table);
            assert!(matches!(
                table.decide(!side, &thought, 0.0),
                Action::Play(_)
            ));
        }
        assert!(!table.accepts_draw(!side));
        assert_eq!(table.drill_done(), None);
        let mut table = Table::open(table.keep(NOW)).unwrap();
        assert_eq!(table.drill, Some(drill));
        table.act(!side, Action::Resign, NOW).unwrap();
        assert_eq!(table.drill_done(), Some(true));
        // A draw is a success only if it was the goal.
        let mut table = Table::new(
            drill.game(),
            ByColor::new_with(|_| person()),
            ByColor::default(),
        );
        table.act(side, Action::OfferDraw, NOW).unwrap();
        table.act(!side, Action::AnswerDraw(true), NOW).unwrap();
        table.drill = Some(drill);
        assert_eq!(table.drill_done(), Some(false));
        table.drill = Some(find(Goal::Draw));
        assert_eq!(table.drill_done(), Some(true));
    }

    #[test]
    fn follows_the_game_of_another_program() {
        let remote = || Seat::Remote("Bo".to_string());
        let mut host = table(person(), remote());
        let mut mine = table(remote(), person());
        mine.sync(&host.play.save(NOW), true, NOW).unwrap();
        play(&mut host, "e2e4 e7e5");
        mine.sync(&host.play.save(NOW), true, NOW).unwrap();
        assert_eq!(mine.play.save(NOW), host.play.save(NOW));
        assert!(mine.live());

        // The own move is on the board before the host answers.
        play(&mut mine, "g1f3");
        play(&mut host, "g1f3");
        mine.sync(&host.play.save(NOW), true, NOW).unwrap();
        assert_eq!(mine.tree.rows().len(), 2);

        // An offer stays until the other side moves.
        mine.hear(Event::DrawOffered(Color::White), NOW);
        mine.sync(&host.play.save(NOW), true, NOW).unwrap();
        assert_eq!(mine.play.draw_offer(), Some(Color::White));
        play(&mut host, "b8c6");
        mine.sync(&host.play.save(NOW), true, NOW).unwrap();
        assert_eq!(mine.play.draw_offer(), None);

        // A takeback, and a move that the host does not have.
        mine.hear(Event::TakebackAsked(Color::Black), NOW);
        assert_eq!(mine.play.takeback_offer(), Some(Color::Black));
        host.take_back(Color::Black, NOW);
        mine.sync(&host.play.save(NOW), true, NOW).unwrap();
        assert_eq!(mine.play.game().moves().len(), 3);
        assert_eq!(mine.play.takeback_offer(), None);
        let later = Duration::from_secs(5);
        assert!(mine.play.left(Color::Black, later) < mine.play.left(Color::Black, NOW));
    }

    /// The moves, the clocks, and the result do not depend on who plays.
    #[test]
    fn the_same_game_gives_the_same_record_for_each_player() {
        let moves = "f2f3 e7e5 g2g4 d8h4";
        let remote = || Seat::Remote("Bo".to_string());
        let record = |table: &Table| {
            let record = table.record();
            (record.game.moves().to_vec(), record.clocks, record.outcome)
        };
        let mut people = table(person(), person());
        play(&mut people, moves);
        assert!(people.over());
        let expected = record(&people);
        for (other, place) in [
            (bot(1500), Place::Here),
            (remote(), Place::Friend),
            (remote(), Place::Lichess),
        ] {
            let mut here = table(person(), other);
            here.place = place;
            play(&mut here, moves);
            assert_eq!(record(&here), expected);
            // The other side of a connection gets the game, and not the acts.
            let mut there = table(remote(), person());
            there.sync(&here.play.save(NOW), true, NOW).unwrap();
            assert_eq!(record(&there), expected);
        }
    }

    #[test]
    fn the_start_after_an_opening_stays_known() {
        let mut opening = Game::default();
        for text in ["e2e4", "c7c5"] {
            opening.play_uci(text).unwrap();
        }
        let seats = ByColor::new_with(|_| person());
        let mut table = Table::new(opening.clone(), seats, ByColor::default());
        play(&mut table, "g1f3");
        let again = Table::open(table.keep(NOW)).unwrap();
        assert_eq!(again.play.game().moves().len(), 3);
        let start = again.play.game().at(again.first);
        assert_eq!(start.moves(), opening.moves());
    }

    #[test]
    fn a_saved_game_continues_with_the_same_players() {
        let mut first = table(person(), bot(900));
        play(&mut first, "e2e4 e7e5");
        first.hints = 2;
        let text = serde_json::to_string(&first.keep(NOW)).unwrap();
        let second = Table::open(serde_json::from_str(&text).unwrap()).unwrap();
        assert_eq!(second.keep(NOW), first.keep(NOW));
        assert_eq!(second.tree.main().len(), 2);
    }

    #[test]
    fn a_bot_resigns_only_after_some_moves_with_no_hope() {
        let mut table = table(person(), bot(1500));
        let lost = thought(&table, 0.01);
        let resigns =
            |table: &mut Table, luck| table.decide(Color::Black, &lost, luck) == Action::Resign;
        assert!(!resigns(&mut table, 0.0));
        assert!(!resigns(&mut table, 0.0));
        assert!(!resigns(&mut table, 0.9));
        assert!(resigns(&mut table, 0.0));
        let hope = thought(&table, 0.2);
        table.decide(Color::Black, &hope, 0.0);
        assert!(!resigns(&mut table, 0.0));
    }

    #[test]
    fn a_bot_takes_a_draw_when_it_stands_worse() {
        let mut table = table(person(), bot(1500));
        let bad = thought(&table, 0.2);
        table.decide(Color::Black, &bad, 1.0);
        assert!(!table.accepts_draw(Color::Black), "the game is too short");
        let long = Game::from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 0 1").unwrap();
        let mut table = Table::new(
            long,
            ByColor {
                white: person(),
                black: bot(1500),
            },
            ByColor::new_with(|_| None),
        );
        play(
            &mut table,
            "a1a2 e8e7 a2a3 e7e6 a3a4 e6e5 a4b4 e5d5 b4b5 d5c4 b5b6 c4c5 b6a6 c5b5 a6a1 b5b4 a1b1 b4c3 b1c1 c3b2",
        );
        let bad = thought(&table, 0.2);
        table.decide(Color::Black, &bad, 1.0);
        assert!(table.accepts_draw(Color::Black));
        let good = thought(&table, 0.7);
        table.decide(Color::Black, &good, 1.0);
        assert!(!table.accepts_draw(Color::Black));
    }

    #[test]
    fn a_person_who_looks_back_stays_there() {
        let mut table = table(person(), bot(1500));
        play(&mut table, "e2e4");
        table.tree.back();
        play(&mut table, "e7e5");
        assert!(!table.live());
        table.tree.end();
        assert!(table.live());
    }

    #[test]
    fn a_takeback_goes_to_the_own_move() {
        let mut table = table(person(), bot(1500));
        play(&mut table, "e2e4 e7e5");
        table.take_back(Color::White, NOW);
        assert_eq!(table.play.turn(), Color::White);
        assert_eq!(table.tree.main().len(), 0);
        play(&mut table, "e2e4");
        table.take_back(Color::White, NOW);
        assert_eq!(table.tree.main().len(), 0);
    }

    #[test]
    fn the_level_follows_the_results() {
        assert!(adapted(1500, 1.0, 0) > 1600);
        assert!(adapted(1500, 0.0, 0) < 1400);
        assert_eq!(adapted(1500, 0.5, 3), 1500);
        assert_eq!(adapted(1500, 1.0, 100), 1530);
        assert_eq!(adapted(3000, 1.0, 0), 3000);
    }

    #[test]
    fn counts_the_captured_pieces() {
        let mut table = table(person(), person());
        play(&mut table, "e2e4 d7d5 e4d5 d8d5 b1c3 d5a5");
        let (lost, difference) =
            captured(&shakmaty::Chess::default(), table.play.game().position());
        assert_eq!(lost.white, [shakmaty::Role::Pawn]);
        assert_eq!(lost.black, [shakmaty::Role::Pawn]);
        assert_eq!(difference, 0);
        // A game from an endgame starts with no captured piece.
        let start = ENDGAMES[0].game();
        let (lost, difference) = captured(start.position(), start.position());
        assert!(lost.white.is_empty() && lost.black.is_empty());
        assert_eq!(difference, 9);
    }

    #[test]
    fn writes_the_clock() {
        let text = |millis| clock_text(Duration::from_millis(millis));
        assert_eq!(text(300_000), "5:00");
        assert_eq!(text(299_001), "5:00");
        assert_eq!(text(3_600_000), "1:00:00");
        assert_eq!(text(9_950), "0:10.0");
        assert_eq!(text(0), "0:00.0");
    }
}
