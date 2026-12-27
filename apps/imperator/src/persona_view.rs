//! The personality of the Imperator on this computer.
//!
//! There is one persona for each library, so a backup also keeps it. It plays
//! each game of the bot with no character, and it learns from these games.

use std::cell::{Cell, RefCell};

use imperator_brain::{Lesson, Persona, Player, Taste, Turn};
use imperator_core::{Elo, Game};
use imperator_library::{Document, openings};
use imperator_match::Reason;
use shakmaty::{Color, Position};
use slint::{ComponentHandle, SharedString};

use crate::app::{App, later, with};
use crate::library_view::model;
use crate::table::{Seat, Table, now_unix};
use crate::words::{mark, t, tf};
use crate::{log, ui};

const KIND: &str = "persona";
const NAME: &str = "imperator";
const VERSION: u32 = 1;
/// A game with fewer half moves teaches nothing.
const SHORT: usize = 8;
/// The settings page shows this many openings that the persona left.
const STORY: usize = 6;
/// The number of half moves that give an opening its name.
const LINE: usize = 8;
/// A habit is clear from this distance to the mean of the humans, in spreads.
const CLEAR: f32 = 0.7;
/// The place of the page in the settings.
const SECTION: i32 = 5;

/// The habits in the order of `imperator_brain::habit::NAMES`: a person with
/// more of it, and a person with less.
const HABITS: [[&str; 2]; 16] = [
    [
        mark("It likes to attack the king."),
        mark("It seldom attacks the king."),
    ],
    [
        mark("It likes to exchange pieces."),
        mark("It keeps its pieces on the board."),
    ],
    [mark("It likes to capture."), mark("It is slow to capture.")],
    [
        mark("It likes to give check."),
        mark("It seldom gives check."),
    ],
    [
        mark("It moves its pawns often."),
        mark("It seldom moves its pawns."),
    ],
    [
        mark("It likes its knights."),
        mark("It seldom moves its knights."),
    ],
    [
        mark("It likes its bishops."),
        mark("It seldom moves its bishops."),
    ],
    [
        mark("It likes its rooks."),
        mark("It seldom moves its rooks."),
    ],
    [
        mark("It moves its queen often."),
        mark("It seldom moves its queen."),
    ],
    [
        mark("It moves its king often."),
        mark("It seldom moves its king."),
    ],
    [mark("It castles early."), mark("It castles late.")],
    [
        mark("It goes forward."),
        mark("It likes to go back and wait."),
    ],
    [
        mark("It plays in the center."),
        mark("It plays at the edge of the board."),
    ],
    [
        mark("It plays on the side of the king."),
        mark("It plays on the side of the queen."),
    ],
    [
        mark("It takes risks."),
        mark("It is careful with its pieces."),
    ],
    [mark("It likes long moves."), mark("It likes short moves.")],
];

#[derive(Default)]
pub struct PersonaView {
    /// `None` until the library gives it.
    person: RefCell<Option<Persona>>,
    /// Counts the searches for its openings, so that an old one shows nothing.
    turn: Cell<u64>,
}

/// A game that the persona played.
pub struct Past {
    game: Game,
    side: Color,
    /// The first half move of the game that a player selected.
    from: usize,
    elo: Elo,
    surprise: Option<f32>,
}

impl Past {
    /// A game against a player of the same level. `score` is the result for
    /// the persona, if somebody knows it.
    pub fn new(game: Game, side: Color, elo: Elo, score: Option<f32>) -> Past {
        Past {
            game,
            side,
            from: 0,
            elo,
            surprise: score.map(|score| score - 0.5),
        }
    }

    /// The game at the table, if the persona played it against somebody else.
    /// `rating` is the rating of the person, or 0.
    fn of(table: &Table, rating: u16) -> Option<Past> {
        if table.drill.is_some() || table.study.is_some() {
            return None;
        }
        let own = |side| {
            let seat: &Seat = table.seats.get(side);
            seat.bot().filter(|bot| bot.key.is_empty())
        };
        let side = Color::ALL.into_iter().find(|side| own(*side).is_some())?;
        if table.seats.get(!side).bot().is_some() {
            return None;
        }
        let elo = Elo::nearest(own(side)?.elo.into());
        let other = match table.seats.get(!side) {
            Seat::Person(_) if rating > 0 => Elo::nearest(rating.into()),
            _ => elo,
        };
        let abandoned = |reason| reason == Reason::Abandoned;
        let known = table.is_even() && !abandoned(table.play.ending()?.reason);
        let score = table.score_of(side).filter(|_| known);
        Some(Past {
            game: table.play.game().clone(),
            side,
            from: table.first,
            elo,
            surprise: score.map(|score| score - expected(elo, other)),
        })
    }

    /// The half moves of the persona.
    fn plies(&self) -> impl Iterator<Item = usize> + use<> {
        let first = self.game.positions()[0].turn();
        let odd = usize::from(first != self.side);
        (self.from..self.game.moves().len()).filter(move |ply| ply % 2 == odd)
    }
}

impl App {
    pub fn connect_persona(&self) {
        let data = self.window.global::<ui::SettingsData>();
        data.on_persona_forget(|| {
            with(|app| {
                app.ask(
                    &t("Forget its games?"),
                    &t("Imperator stays the same person. It loses all that it learned from its games."),
                    &t("Forget"),
                    |app| app.change_persona(|person| person.forget()),
                );
            });
        });
        data.on_persona_new(|| {
            with(|app| {
                app.ask(
                    &t("Make a new person?"),
                    &t("A different Imperator comes, with different habits and different openings. The person of now goes away."),
                    &t("Make a new person"),
                    |app| app.change_persona(|person| *person = born()),
                );
            });
        });
        self.load_persona();
    }

    /// Reads the persona from the library. The first start makes one.
    pub fn load_persona(&self) {
        self.store.ask(
            |library| library.document(KIND, NAME),
            |app, found| {
                let read = found.map(|found| serde_json::from_str::<Persona>(&found.json));
                let person = match read {
                    Some(Ok(person)) => person,
                    Some(Err(error)) => {
                        log::say(format!("the personality has a fault: {error}"));
                        born()
                    }
                    None => born(),
                };
                app.persona.person.replace(Some(person));
                app.save_persona();
                app.show_persona();
            },
        );
    }

    fn save_persona(&self) {
        let Some(person) = &*self.persona.person.borrow() else {
            return;
        };
        let document = Document {
            kind: KIND.to_string(),
            name: NAME.to_string(),
            version: VERSION,
            game: None,
            json: serde_json::to_string(person).expect("a persona is plain data"),
        };
        self.store
            .tell(move |library| library.put_document(&document));
    }

    /// Changes the persona after a question. The person can take it back.
    fn change_persona(&self, change: impl FnOnce(&mut Persona)) {
        let before = self.persona.person.borrow().clone();
        let Some(before) = before else { return };
        if let Some(person) = &mut *self.persona.person.borrow_mut() {
            change(person);
        }
        self.save_persona();
        self.show_persona();
        self.toast_undo(t("Imperator is different now."), move |app| {
            app.persona.person.replace(Some(before));
            app.save_persona();
            app.show_persona();
        });
    }

    /// The style of Imperator for a new game, with the form of today.
    pub fn persona_sits(&self) -> Taste {
        let (on, form) = {
            let prefs = self.prefs.borrow();
            (prefs.persona_on, prefs.persona_form)
        };
        let mut person = None;
        if on && let Some(one) = &mut *self.persona.person.borrow_mut() {
            one.sit_down(now(), &mut rand::rng());
            let mut one = one.clone();
            if !form {
                one.rest();
            }
            person = Some(one);
        }
        if person.is_some() {
            self.save_persona();
        }
        Taste {
            person,
            ..Taste::default()
        }
    }

    pub fn learn_from_table(&self, table: &Table) {
        let rating = self.prefs.borrow().rating;
        if let Some(past) = Past::of(table, rating) {
            self.learn_from(past);
        }
    }

    pub fn learn_from_screen(&self, past: Past) {
        if self.prefs.borrow().persona_screen {
            self.learn_from(past);
        }
    }

    /// Looks at each move of the game again. This runs between the moves of
    /// the bots, one position at a time.
    fn learn_from(&self, past: Past) {
        let wanted = {
            let prefs = self.prefs.borrow();
            prefs.persona_on && prefs.persona_learns
        };
        if !wanted || past.game.moves().len() < past.from + SHORT {
            return;
        }
        let mut plies = past.plies();
        let mut turns = Vec::new();
        let mut past = Some(past);
        self.mind.work(Box::new(move |brain, _| {
            let Some(now) = &past else { return false };
            if let Some(ply) = plies.next() {
                match brain.recall(&now.game, ply, Player::new(now.elo)) {
                    Ok(turn) => turns.push(turn),
                    Err(error) => {
                        log::say(format!("Imperator cannot learn from a game: {error}"));
                        return false;
                    }
                }
                return true;
            }
            if let Some(past) = past.take() {
                let turns = std::mem::take(&mut turns);
                later(move |app| app.learned(&past, &turns));
            }
            false
        }));
    }

    fn learned(&self, past: &Past, turns: &[Turn]) {
        if let Some(person) = &mut *self.persona.person.borrow_mut() {
            person.learn(&Lesson {
                game: &past.game,
                from: past.from,
                turns,
                surprise: past.surprise,
                time: now(),
            });
        }
        self.save_persona();
        self.show_persona();
    }

    /// Shows the persona in the settings, if the person looks at that page.
    pub fn show_persona(&self) {
        let data = self.window.global::<ui::SettingsData>();
        if data.get_section() != SECTION {
            return;
        }
        let Some(person) = self.persona.person.borrow().clone() else {
            return;
        };
        let lines = |lines: Vec<String>| model(lines.into_iter().map(SharedString::from).collect());
        data.set_persona_games(match person.games {
            0 => t("It has no games yet.").into(),
            1 => t("It learned from 1 game.").into(),
            games => tf("It learned from {} games.", &[&games]).into(),
        });
        data.set_persona_habits(lines(vec![habits(&person).join(" ")]));
        data.set_persona_story(lines(story(&person)));
        let turn = self.persona.turn.get() + 1;
        self.persona.turn.set(turn);
        let elo = Elo::nearest(self.prefs.borrow().level.into());
        let mut starts = starts().into_iter();
        let mut found = Vec::new();
        self.mind.work(Box::new(move |brain, _| {
            if let Some((text, side, start)) = starts.next() {
                let line = brain.favorite_line(&person, side, &start, LINE, Player::new(elo));
                if let Some(one) = line.ok().and_then(|game| openings::of(&game)) {
                    found.push((text, one.name));
                }
                return true;
            }
            let found = std::mem::take(&mut found);
            later(move |app| {
                if app.persona.turn.get() == turn {
                    let names = found.iter().map(|(text, name)| tf(text, &[name]));
                    let names = names.map(SharedString::from).collect();
                    let data = app.window.global::<ui::SettingsData>();
                    data.set_persona_openings(model(names));
                }
            });
            false
        }));
    }
}

/// The points that a player gets in the mean against a different level.
fn expected(own: Elo, other: Elo) -> f32 {
    let more = f32::from(other.get()) - f32::from(own.get());
    1.0 / (1.0 + 10f32.powf(more / 400.0))
}

fn born() -> Persona {
    Persona::born(rand::random())
}

fn now() -> u64 {
    now_unix().try_into().unwrap_or(0)
}

/// The three questions about the openings of a player.
fn starts() -> [(&'static str, Color, Game); 3] {
    let after = |text: &str| {
        let mut game = Game::default();
        game.play_uci(text).expect("the move is legal");
        game
    };
    [
        (mark("With White: {}"), Color::White, Game::default()),
        (mark("Against 1. e4: {}"), Color::Black, after("e2e4")),
        (mark("Against 1. d4: {}"), Color::Black, after("d2d4")),
    ]
}

/// The clear habits of a person, with the strongest first.
fn habits(person: &Persona) -> Vec<String> {
    let mut clear: Vec<(f32, &str)> = person
        .standing()
        .into_iter()
        .zip(HABITS)
        .filter(|(value, _)| value.abs() >= CLEAR)
        .map(|(value, [more, less])| (value.abs(), if value > 0.0 { more } else { less }))
        .collect();
    clear.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut lines: Vec<String> = clear.into_iter().map(|(_, text)| t(text)).collect();
    if person.pace() > 1.15 {
        lines.push(t("It thinks longer than most players."));
    } else if person.pace() < 0.87 {
        lines.push(t("It plays faster than most players."));
    }
    if lines.is_empty() {
        lines.push(t("Its habits are near the middle of all players."));
    }
    lines
}

/// The openings that the person left, with the newest first.
fn story(person: &Persona) -> Vec<String> {
    let lines = person.story.iter().rev().filter_map(|change| {
        let mut game = Game::default();
        for text in &change.line {
            game.play_uci(text).ok()?;
        }
        let name = openings::of(&game)?.name;
        let (day, _) = imperator_library::moment(change.time as i64);
        Some(format!("{}: {name}", day.replace('.', "-")))
    });
    lines.take(STORY).collect()
}

#[cfg(test)]
mod tests {
    use imperator_brain::Change;
    use imperator_match::Action;
    use shakmaty::ByColor;
    use std::time::Duration;

    use super::*;
    use crate::table::Bot;

    fn bot(key: &str) -> Seat {
        Seat::Bot(Bot {
            name: "Imperator".to_string(),
            elo: 1500,
            key: key.to_string(),
            human_time: false,
            slow: 1.0,
        })
    }

    fn person() -> Seat {
        Seat::Person("You".to_string())
    }

    /// A game where White resigns after two moves.
    fn over(white: Seat, black: Seat) -> Table {
        let seats = ByColor { white, black };
        let mut table = Table::new(Game::default(), seats, ByColor::default());
        for text in ["e2e4", "e7e5"] {
            let mut game = table.play.game().clone();
            game.play_uci(text).unwrap();
            let play = *game.moves().last().unwrap();
            let side = table.play.turn();
            table
                .play
                .act(side, Action::Play(play), Duration::ZERO)
                .unwrap();
        }
        table
            .play
            .act(Color::White, Action::Resign, Duration::ZERO)
            .unwrap();
        table
    }

    #[test]
    fn imperator_learns_only_from_its_own_games_with_others() {
        assert!(Past::of(&over(bot("ada"), person()), 0).is_none());
        assert!(Past::of(&over(bot(""), bot("")), 0).is_none());
        assert!(Past::of(&over(bot(""), bot("ada")), 0).is_none());
        assert!(Past::of(&over(person(), person()), 0).is_none());
        let past = Past::of(&over(person(), bot("")), 0).unwrap();
        assert_eq!(past.side, Color::Black);
        assert_eq!(past.surprise, Some(0.5));
        assert_eq!(past.plies().collect::<Vec<_>>(), [1]);
        let past = Past::of(&over(bot(""), person()), 0).unwrap();
        assert_eq!(past.surprise, Some(-0.5));
        assert_eq!(past.plies().collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn a_loss_against_a_strong_person_is_no_surprise() {
        let past = Past::of(&over(bot(""), person()), 2300).unwrap();
        assert!(past.surprise.unwrap() > -0.02);
    }

    #[test]
    fn a_game_from_a_picture_starts_with_the_side_that_moves() {
        let mut game = Game::from_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 1").unwrap();
        for text in ["e8e7", "e2e4", "e7e6"] {
            game.play_uci(text).unwrap();
        }
        let elo = Elo::nearest(1500);
        let past = Past::new(game.clone(), Color::White, elo, None);
        assert_eq!(past.plies().collect::<Vec<_>>(), [1]);
        assert_eq!(past.surprise, None);
        let past = Past::new(game, Color::Black, elo, Some(1.0));
        assert_eq!(past.plies().collect::<Vec<_>>(), [0, 2]);
    }

    #[test]
    fn the_page_tells_the_openings_that_went_away() {
        let mut person = Persona::born(1);
        assert!(story(&person).is_empty());
        for (time, line) in [(0, vec!["e2e4", "c7c5"]), (86_400, vec!["e2e4", "c7c6"])] {
            person.story.push(Change {
                time,
                line: line.into_iter().map(str::to_string).collect(),
            });
        }
        assert_eq!(
            story(&person),
            [
                "1970-01-02: Caro-Kann Defense",
                "1970-01-01: Sicilian Defense"
            ]
        );
        assert!(!habits(&person).is_empty());
    }
}
