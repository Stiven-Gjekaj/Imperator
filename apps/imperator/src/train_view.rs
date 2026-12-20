//! The training: puzzles, openings, endgames, and the plan of the day.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use imperator_coach::endgame::{ENDGAMES, Goal};
use imperator_coach::guess::{Question, questions};
use imperator_coach::lichess::{self, Filter};
use imperator_coach::opening::{Judgement, Opening, Practice};
use imperator_coach::plan::{Available, Item, Task, plan};
use imperator_coach::puzzle::{Answer, Attempt, Source};
use imperator_coach::review::Choice;
use imperator_coach::{CoachError, Puzzle, Side};
use imperator_core::{Elo, Game};
use imperator_export::Sound;
use imperator_library::{Card, Document, Library, LibraryError, NewCard, openings};
use imperator_maia::Prediction;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use shakmaty::san::SanPlus;
use shakmaty::{ByColor, CastlingMode, Color, Move, Position, Square};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode};

use crate::app::{App, later, with};
use crate::board::ends;
use crate::board_view::update;
use crate::library_view::model;
use crate::parts_view::size_text;
use crate::setup;
use crate::table::{Bot, Seat, Table, now_unix};
use crate::words::{mark, t, tf};
use crate::{log, mind, system, ui};

/// The version of the documents that this file writes.
const VERSION: u32 = 1;
const PUZZLES: &str = "https://database.lichess.org/lichess_db_puzzle.csv.zst";
const PUZZLE_FILE: &str = "lichess_db_puzzle.csv.zst";
/// The puzzles of one lesson.
const LESSON: usize = 10;
/// A lesson with more own errors than this is too long.
const OWN: usize = 20;
const GUESSES: usize = 5;
/// The length of the game that gives the positions to guess.
const GUESS_GAME: usize = 60;
/// The distance from the rating of the person to the rating of a puzzle.
const NEAR: u16 = 100;
/// The time before the other side answers.
const ANSWER: Duration = Duration::from_millis(450);

/// The themes of Lichess that a person can select.
const THEMES: [(&str, &str); 18] = [
    ("mate", mark("Mate")),
    ("mateIn1", mark("Mate in one")),
    ("mateIn2", mark("Mate in two")),
    ("backRankMate", mark("Back rank")),
    ("fork", mark("Fork")),
    ("pin", mark("Pin")),
    ("skewer", mark("Skewer")),
    ("discoveredAttack", mark("Discovered attack")),
    ("hangingPiece", mark("Free piece")),
    ("trappedPiece", mark("Trapped piece")),
    ("deflection", mark("Deflection")),
    ("sacrifice", mark("Sacrifice")),
    ("promotion", mark("Promotion")),
    ("quietMove", mark("Quiet move")),
    ("defensiveMove", mark("Defence")),
    ("opening", mark("Opening")),
    ("middlegame", mark("Middlegame")),
    ("endgame", mark("Endgame")),
];

/// The plan of one day, and the parts that are complete.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Today {
    day: u32,
    items: Vec<Item>,
    done: Vec<usize>,
}

/// An opening that the person learns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Learned {
    side: Side,
}

/// All that the page reads from the library.
struct Progress {
    due: usize,
    next: Option<i64>,
    learned: Vec<(String, Side)>,
    drills: Vec<String>,
    today: Option<Today>,
    own: Vec<String>,
}

/// A puzzle, and the card that it comes from.
struct Open {
    card: Option<Card>,
    puzzle: Puzzle,
    attempt: Attempt,
    failed: bool,
    solved: bool,
    /// The number of hints for the next move.
    hints: u8,
}

struct Puzzles {
    waiting: VecDeque<(Option<Card>, Puzzle)>,
    now: Option<Open>,
    total: usize,
    right: usize,
}

struct Line {
    opening: Opening,
    side: Side,
    elo: u16,
    practice: Practice,
    /// The moves of the people in the position now.
    people: Option<Prediction>,
}

struct Guesses {
    waiting: VecDeque<Question>,
    now: Option<(Question, Game)>,
    answered: bool,
    total: usize,
    points: u32,
}

enum Kind {
    Puzzles(Box<Puzzles>),
    Line(Box<Line>),
    Guesses(Guesses),
}

/// What the panel says.
#[derive(Default)]
struct Say {
    note: String,
    tone: i32,
    words: Vec<String>,
    people: Vec<ui::People>,
}

struct Lesson {
    title: String,
    kind: Kind,
    say: Say,
}

#[derive(Default)]
pub struct TrainView {
    lesson: RefCell<Option<Lesson>>,
    /// The place of the lesson in the plan.
    task: Cell<Option<usize>>,
    today: RefCell<Today>,
    /// A higher number makes each older answer invalid.
    turn: Arc<AtomicU64>,
    /// The lesson has the board now. The game gets its side and its blindfold
    /// back later.
    game_look: Cell<Option<(bool, bool)>>,
    learned: RefCell<Vec<(String, Side)>>,
    /// The openings that the search found, as places in the list.
    found: RefCell<Vec<usize>>,
    wait: Timer,
    stop: RefCell<Option<Arc<AtomicBool>>>,
    part: Cell<(u64, u64)>,
}

fn today() -> u32 {
    u32::try_from(now_unix() / 86_400).unwrap_or_default()
}

impl App {
    pub fn connect_train(&self) {
        let data = self.window.global::<ui::TrainData>();
        data.on_task(|place| with(|app| app.start_task(place as usize)));
        data.on_own(|| with(|app| app.start_own(None, OWN)));
        data.on_lichess(|| with(|app| app.start_lichess(None, LESSON)));
        data.on_theme(|place| with(|app| app.switch_theme(place as usize)));
        data.on_download(|| with(|app| app.download_puzzles()));
        data.on_cancel(|| {
            with(|app| {
                app.train.stop_download();
                app.show_puzzle_file();
            });
        });
        data.on_remove(|| with(|app| app.ask_to_remove_puzzles()));
        data.on_find(|text| with(|app| app.find_practice(&text)));
        data.on_start_opening(|| with(|app| app.start_selected_opening()));
        data.on_drill(|place| with(|app| app.start_drill(place as usize)));
        data.on_guess(|| with(|app| app.start_guess()));
        data.on_changed(|| {
            with(|app| {
                let data = app.window.global::<ui::TrainData>();
                app.choose(|prefs| {
                    prefs.puzzle_rating = data.get_rating() as u16;
                    prefs.train_level = data.get_level() as u16;
                });
            });
        });
        data.on_hint(|| with(|app| app.lesson_hint()));
        data.on_solve(|| with(|app| app.lesson_solve()));
        data.on_next(|| with(|app| app.lesson_next()));
        data.on_again(|| with(|app| app.lesson_again()));
        data.on_play(|| with(|app| app.lesson_to_game()));
        data.on_game(|| with(|app| app.lesson_game()));
        data.on_open_link(|| {
            with(|app| {
                let data = app.window.global::<ui::TrainData>();
                system::open_lichess_game(&data.get_link());
            });
        });
        data.on_leave(|| with(|app| app.leave_lesson()));
        let prefs = self.prefs.borrow().clone();
        let usual = if prefs.rating > 0 {
            prefs.rating
        } else {
            prefs.level
        };
        let choice = |own: u16| if own > 0 { own } else { usual };
        data.set_rating(choice(prefs.puzzle_rating).clamp(600, 2800).into());
        data.set_level(choice(prefs.train_level).clamp(600, 2600).into());
        data.set_themes(ModelRc::from(self.lists.themes.clone()));
        self.find_practice("");
        self.show_themes();
    }

    /// The board shows a lesson now, and not the game.
    pub fn in_lesson(&self) -> bool {
        self.train.lesson.borrow().is_some()
            && self.window.global::<ui::Shell>().get_page() == ui::Page::Train
    }

    /// Gives the board to the lesson or to the game.
    pub fn lend_board(&self) {
        let look = self.window.global::<ui::Look>();
        match (self.in_lesson(), self.train.game_look.get()) {
            (true, None) => {
                let flipped = self.board.look(|board| board.flipped);
                self.train.game_look.set(Some((flipped, look.get_blind())));
                look.set_blind(false);
                self.board.change(|board| board.cancel());
                self.show_lesson();
            }
            (false, Some((flipped, blind))) => {
                self.train.game_look.set(None);
                look.set_blind(blind);
                self.board.change(|board| {
                    board.cancel();
                    board.flipped = flipped;
                });
                self.show();
            }
            _ => {}
        }
    }

    /// Turns the board for a new game. A lesson keeps its own side.
    pub fn turn_board(&self, flipped: bool) {
        if let Some((_, blind)) = self.train.game_look.get() {
            return self.train.game_look.set(Some((flipped, blind)));
        }
        self.board.change(|board| {
            board.cancel();
            board.flipped = flipped;
        });
    }

    pub fn show_training(&self) {
        let data = self.window.global::<ui::TrainData>();
        data.set_ready(self.play.ready.get());
        self.show_puzzle_file();
        self.store.ask(read_progress, |app, progress| {
            app.show_progress(progress);
        });
    }

    fn show_progress(&self, progress: Progress) {
        let data = self.window.global::<ui::TrainData>();
        data.set_due(progress.due as i32);
        let text = match progress.next {
            _ if progress.due > 0 => t("These errors from your games are waiting."),
            Some(next) => tf(
                "Nothing is waiting now. The next puzzle comes {}.",
                &[&when(next - now_unix())],
            ),
            None => t("Review a game with the coach, and your errors become puzzles."),
        };
        data.set_due_text(text.into());
        let names: Vec<String> = progress.learned.iter().map(|one| one.0.clone()).collect();
        let drills = ENDGAMES.iter().map(|one| ui::DrillRow {
            name: t(one.name).into(),
            goal: t(goal(one.goal)).into(),
            done: progress.drills.iter().any(|id| id == one.id),
        });
        data.set_drills(model(drills.collect()));
        self.train.learned.replace(progress.learned);
        let mut day = match progress.today {
            Some(day) if day.day == today() => day,
            _ => {
                let available = Available {
                    own: progress.own,
                    lichess: self.file(PUZZLE_FILE).exists(),
                    openings: names,
                };
                let day = Today {
                    day: today(),
                    items: plan(today(), &available),
                    done: Vec::new(),
                };
                self.keep_today(&day);
                day
            }
        };
        // A person can solve the own puzzles with no plan too.
        if progress.due == 0 {
            let own = |item: &Item| matches!(item.task, Task::Own { .. });
            let place = day.items.iter().position(own);
            if let Some(place) = place.filter(|place| !day.done.contains(place)) {
                day.done.push(place);
                self.keep_today(&day);
            }
        }
        self.train.today.replace(day);
        self.show_plan();
    }

    fn keep_today(&self, day: &Today) {
        let json = serde_json::to_string(day).expect("the plan is plain data");
        self.store.tell(move |library| {
            library.put_document(&document("plan", "today", json))?;
            Ok(())
        });
    }

    fn show_plan(&self) {
        let data = self.window.global::<ui::TrainData>();
        let day = self.train.today.borrow();
        let rows = day.items.iter().enumerate().map(|(place, item)| {
            let title = match &item.task {
                Task::Own { puzzles } if puzzles.len() == 1 => t("One of your errors"),
                Task::Own { puzzles } => tf("{} of your errors", &[&puzzles.len()]),
                Task::Lichess { count: 1 } => t("One puzzle from Lichess"),
                Task::Lichess { count } => tf("{} puzzles from Lichess", &[count]),
                Task::Opening { name } => name.clone(),
                Task::Endgame { index } => ENDGAMES
                    .get(*index)
                    .map_or_else(String::new, |one| t(one.name)),
            };
            ui::TaskRow {
                title: title.into(),
                time: tf("{} min", &[&item.seconds.div_ceil(60)]).into(),
                done: day.done.contains(&place),
            }
        });
        data.set_plan(model(rows.collect()));
        let left = day.items.len() - day.done.len().min(day.items.len());
        data.set_plan_text(
            match left {
                0 => t("The plan of today is complete. Tomorrow brings a new one."),
                _ => t("Short and regular training is better than a long evening."),
            }
            .into(),
        );
    }

    /// A part of the plan is complete.
    fn task_done(&self, fits: impl Fn(usize, &Task) -> bool) {
        let day = {
            let mut day = self.train.today.borrow_mut();
            let place =
                day.items.iter().enumerate().position(|(place, item)| {
                    fits(place, &item.task) && !day.done.contains(&place)
                });
            let Some(place) = place else { return };
            day.done.push(place);
            day.clone()
        };
        self.keep_today(&day);
        self.show_plan();
    }

    fn start_task(&self, place: usize) {
        let task = {
            let day = self.train.today.borrow();
            day.items.get(place).map(|item| item.task.clone())
        };
        match task {
            Some(Task::Own { puzzles }) => self.start_own(Some(place), puzzles.len()),
            Some(Task::Lichess { count }) => self.start_lichess(Some(place), count as usize),
            Some(Task::Endgame { index }) => self.start_drill(index),
            Some(Task::Opening { name }) => {
                let side = self.train.learned.borrow();
                let side = side.iter().find(|one| one.0 == name);
                let side = side.map_or(Side::White, |one| one.1);
                let one = openings::all().iter().find(|one| one.name == name);
                if let Some(one) = one {
                    self.start_opening(Some(place), one, side);
                }
            }
            None => {}
        }
    }

    /// A training shows the moves of people and of engines, so it waits until
    /// the game with a friend is complete.
    fn can_train(&self) -> bool {
        let free = !self.mirror_runs();
        if !free {
            self.toast(t(
                "A game with a friend or on Lichess is on the board. Complete it first.",
            ));
        }
        free
    }

    fn needs_models(&self) -> bool {
        let ready = self.play.ready.get();
        if !ready {
            self.toast(t("The bots need the models."));
        }
        !ready
    }

    fn begin(&self, task: Option<usize>, title: String, kind: Kind) {
        // The clocks of a game must not run while nobody sees them.
        let runs = match &*self.table.borrow() {
            Some(table) => !table.over(),
            None => false,
        };
        if runs && !self.play.paused.get() {
            self.pause();
        }
        self.train.task.set(task);
        self.train.lesson.replace(Some(Lesson {
            title,
            kind,
            say: Say::default(),
        }));
        self.window.global::<ui::TrainData>().set_open(true);
        self.lend_board();
        self.window.invoke_focus_board();
    }

    pub fn leave_lesson(&self) {
        self.next_turn();
        let left = self.train.lesson.take();
        if matches!(left, Some(Lesson { kind: Kind::Guesses(one), .. }) if one.total == 0) {
            self.mind.interrupt();
        }
        self.window.global::<ui::TrainData>().set_open(false);
        self.lend_board();
        self.show_training();
    }

    /// Makes all answers invalid that are on their way.
    fn next_turn(&self) -> u64 {
        self.train.wait.stop();
        self.train.turn.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn is_turn(&self, turn: u64) -> bool {
        self.train.turn.load(Ordering::Relaxed) == turn
    }

    fn change_lesson(&self, change: impl FnOnce(&mut Lesson)) {
        if let Some(lesson) = &mut *self.train.lesson.borrow_mut() {
            change(lesson);
        }
        self.show_lesson();
    }

    // Puzzles.

    fn start_own(&self, task: Option<usize>, count: usize) {
        if !self.can_train() {
            return;
        }
        let work = move |library: &mut Library| library.due_cards(now_unix(), count.max(1));
        self.store.ask(work, move |app, cards| {
            let puzzles = cards.into_iter().filter_map(|card| {
                let puzzle = serde_json::from_str::<Puzzle>(&card.json);
                let puzzle = puzzle.map_err(|error| log::say(format!("{}: {error}", card.name)));
                Some((Some(card), puzzle.ok()?))
            });
            let puzzles: VecDeque<_> = puzzles.collect();
            if puzzles.is_empty() {
                return app.toast(t("No puzzle is waiting now."));
            }
            app.start_puzzles(task, t("Your errors"), puzzles);
        });
    }

    fn start_lichess(&self, task: Option<usize>, count: usize) {
        if !self.can_train() {
            return;
        }
        let prefs = self.prefs.borrow().clone();
        let rating = self.window.global::<ui::TrainData>().get_rating() as u16;
        let filter = Filter {
            themes: prefs.puzzle_themes,
            rating: (rating.saturating_sub(NEAR), rating + NEAR),
            popularity: 80,
        };
        let path = self.file(PUZZLE_FILE);
        // A rare theme needs some seconds.
        let rare = !filter.themes.is_empty();
        if !path.exists() {
            return self.toast(t("Download the puzzles first."));
        }
        if rare {
            self.toast(t("The program searches the puzzles."));
        }
        let turn = self.next_turn();
        thread::spawn(move || {
            let found = select(&path, &filter, prefs.puzzle_line, count.max(1));
            later(move |app| {
                if !app.is_turn(turn) {
                    return;
                }
                match found {
                    Ok((puzzles, _)) if puzzles.is_empty() => {
                        app.toast(t("No puzzle has this rating and one of these themes."));
                    }
                    Ok((puzzles, line)) => {
                        app.choose(|prefs| prefs.puzzle_line = line);
                        let puzzles = puzzles.into_iter().map(|puzzle| (None, puzzle));
                        app.start_puzzles(task, t("Puzzles from Lichess"), puzzles.collect());
                    }
                    Err(error) => app.toast(error.to_string()),
                }
            });
        });
    }

    fn start_puzzles(
        &self,
        task: Option<usize>,
        title: String,
        waiting: VecDeque<(Option<Card>, Puzzle)>,
    ) {
        self.next_turn();
        let puzzles = Puzzles {
            total: waiting.len(),
            waiting,
            now: None,
            right: 0,
        };
        self.begin(task, title, Kind::Puzzles(Box::new(puzzles)));
        self.lesson_next();
    }

    /// Writes the result of a puzzle.
    fn keep_answer(&self, open: &Open) {
        let good = !open.failed;
        match &open.card {
            Some(card) => {
                let id = card.id;
                self.store.tell(move |library| {
                    library.answer_card(id, good, now_unix())?;
                    Ok(())
                });
            }
            // An error in a new puzzle comes back too.
            None if !good => {
                let Ok(json) = serde_json::to_string(&open.puzzle) else {
                    return;
                };
                let card = NewCard {
                    name: format!("lichess-{}", open.puzzle.id),
                    game: None,
                    version: VERSION,
                    json,
                };
                self.store.tell(move |library| {
                    library.add_card(&card, now_unix())?;
                    Ok(())
                });
            }
            None => {}
        }
    }

    fn puzzle_move(&self, uci: &str) {
        let mut sound = None;
        self.change_lesson(|lesson| {
            let Kind::Puzzles(puzzles) = &mut lesson.kind else {
                return;
            };
            let Some(open) = puzzles.now.as_mut().filter(|open| !open.solved) else {
                return;
            };
            open.hints = 0;
            let say = &mut lesson.say;
            match open.attempt.play(uci) {
                Ok(Answer::Wrong) => {
                    open.failed = true;
                    say.tone = 3;
                    say.note = t("This is not the move. Try again.");
                }
                Ok(Answer::Right { .. }) => {
                    say.tone = 1;
                    say.note = t("Correct. What is the next move?");
                    sound = sound_of(open.attempt.game());
                }
                Ok(Answer::Solved) => {
                    open.solved = true;
                    sound = sound_of(open.attempt.game());
                    puzzles.right += usize::from(!open.failed);
                    *say = solved(open);
                    with(|app| app.keep_answer(open));
                }
                Err(error) => say.note = error.to_string(),
            }
        });
        if let Some(sound) = sound {
            self.sound(sound);
        }
    }

    // Openings.

    /// The openings that the person learns come first.
    fn find_practice(&self, text: &str) {
        let mut found = setup::find_openings(text);
        if text.trim().is_empty() {
            let learned = self.train.learned.borrow();
            let place = |name: &str| openings::all().iter().position(|one| one.name == name);
            let mut own: Vec<usize> = learned.iter().filter_map(|one| place(&one.0)).collect();
            let count = found.len();
            found.retain(|place| !own.contains(place));
            own.append(&mut found);
            own.truncate(count);
            found = own;
        }
        let rows = found.iter().map(|place| {
            let one = &openings::all()[*place];
            SharedString::from(format!("{}  {}", one.name, one.moves))
        });
        let data = self.window.global::<ui::TrainData>();
        data.set_openings(model(rows.collect()));
        data.set_opening(-1);
        self.train.found.replace(found);
    }

    fn start_selected_opening(&self) {
        let data = self.window.global::<ui::TrainData>();
        let found = self.train.found.borrow();
        let place = usize::try_from(data.get_opening()).ok();
        let Some(place) = place.and_then(|row| found.get(row)) else {
            return;
        };
        let side = if data.get_side() == 1 {
            Side::Black
        } else {
            Side::White
        };
        self.start_opening(None, &openings::all()[*place], side);
    }

    fn start_opening(&self, task: Option<usize>, one: &openings::Opening, side: Side) {
        if !self.can_train() || self.needs_models() {
            return;
        }
        let game = one.game();
        let moves = game.moves().iter().map(|play| uci(*play)).collect();
        let opening = Opening {
            name: one.name.to_string(),
            moves,
        };
        let elo = self.window.global::<ui::TrainData>().get_level() as u16;
        let practice = match Practice::new(opening.clone(), side, elo) {
            Ok(practice) => practice,
            Err(error) => return self.toast(error.to_string()),
        };
        let json = serde_json::to_string(&Learned { side }).expect("the side is plain data");
        let name = opening.name.clone();
        self.store.tell(move |library| {
            library.put_document(&document("opening", &name, json))?;
            Ok(())
        });
        let line = Line {
            opening,
            side,
            elo,
            practice,
            people: None,
        };
        self.begin(task, one.name.to_string(), Kind::Line(Box::new(line)));
        self.change_lesson(|lesson| {
            lesson.say.note = t("Play the opening. The bot answers.");
        });
        self.ask_people();
    }

    /// Asks what people play in the position of the practice.
    fn ask_people(&self) {
        let turn = self.next_turn();
        let question = match &mut *self.train.lesson.borrow_mut() {
            Some(Lesson {
                kind: Kind::Line(line),
                ..
            }) => {
                line.people = None;
                if line.practice.game().position_is_final() {
                    return;
                }
                let elo = Elo::nearest(line.elo.into());
                mind::Question {
                    game: line.practice.game().clone(),
                    elo,
                    opponent: elo,
                    temperature: 1.0,
                    pace: None,
                    slow: 1.0,
                    taste: Arc::default(),
                    before: None,
                }
            }
            _ => return,
        };
        self.mind.humans(question, move |answer| {
            later(move |app| {
                if !app.is_turn(turn) {
                    return;
                }
                match answer {
                    Ok(mind::Answer::Humans(people)) => app.people_are_here(turn, people),
                    Ok(_) => {}
                    Err(error) => app.toast(error),
                }
            });
        });
    }

    fn people_are_here(&self, turn: u64, people: Prediction) {
        let mut mine = false;
        self.change_lesson(|lesson| {
            if let Kind::Line(line) = &mut lesson.kind {
                line.people = Some(people);
                mine = line.practice.is_turn();
            }
        });
        if !mine {
            self.train
                .wait
                .start(TimerMode::SingleShot, ANSWER, move || {
                    with(|app| {
                        if app.is_turn(turn) {
                            app.people_answer();
                        }
                    });
                });
        }
    }

    /// The bot plays as the people do.
    fn people_answer(&self) {
        let mut sound = None;
        self.change_lesson(|lesson| {
            let Kind::Line(line) = &mut lesson.kind else {
                return;
            };
            let Some(people) = line.people.take() else {
                return;
            };
            match line.practice.answer(&people, rand::rng().random()) {
                Ok(_) => sound = sound_of(line.practice.game()),
                Err(error) => lesson.say.note = error.to_string(),
            }
        });
        if let Some(sound) = sound {
            self.sound(sound);
        }
        self.ask_people();
    }

    fn line_move(&self, uci: &str) {
        let mut done = false;
        let mut sound = None;
        self.change_lesson(|lesson| {
            let Kind::Line(line) = &mut lesson.kind else {
                return;
            };
            let Some(people) = line.people.clone() else {
                return;
            };
            let before = line.practice.game().position().clone();
            let in_book = line.practice.book().is_some();
            let judgement = match line.practice.play(uci, &people) {
                Ok(judgement) => judgement,
                Err(error) => return lesson.say.note = error.to_string(),
            };
            sound = sound_of(line.practice.game());
            let played = line.practice.game().moves().last().copied();
            let say = &mut lesson.say;
            say.people = people_rows(&before, &people, played);
            say.words.clear();
            (say.tone, say.note) = match judgement {
                Judgement::Book => (1, t("This is a move of the opening.")),
                Judgement::Left { expected, played } => {
                    say.words = vec![tf(
                        "At this level, {} percent of the people play {}, and {} percent play {}.",
                        &[
                            &share(expected.share),
                            &expected.san,
                            &share(played.share),
                            &played.san,
                        ],
                    )];
                    (2, tf("The opening has {} here.", &[&expected.san]))
                }
                Judgement::After { .. } if in_book => (0, String::new()),
                Judgement::After { played } => (
                    0,
                    tf(
                        "The opening is behind you. At this level, {} percent of the people also play {}.",
                        &[&share(played.share), &played.san],
                    ),
                ),
            };
            let moves = line.practice.game().moves().len();
            done = moves >= line.opening.moves.len().min(8);
        });
        if let Some(sound) = sound {
            self.sound(sound);
        }
        if done && let Some(task) = self.train.task.get() {
            self.task_done(|place, _| place == task);
        }
        self.ask_people();
    }

    // Guesses.

    fn start_guess(&self) {
        if !self.can_train() || self.needs_models() {
            return;
        }
        let elo = self.window.global::<ui::TrainData>().get_level() as u16;
        let turn = self.next_turn();
        self.begin(
            None,
            tf("What do people at level {} play?", &[&elo]),
            Kind::Guesses(Guesses {
                waiting: VecDeque::new(),
                now: None,
                answered: false,
                total: 0,
                points: 0,
            }),
        );
        self.change_lesson(|lesson| {
            lesson.say.note = t("The human model plays a game for the questions.");
        });
        let valid = self.train.turn.clone();
        let begin = move || {
            let opening = Opening {
                name: String::new(),
                moves: Vec::new(),
            };
            Practice::new(opening, Side::White, elo).expect("no move is wrong")
        };
        let mut practice = begin();
        self.mind.work(Box::new(move |brain, cancel| {
            if valid.load(Ordering::Relaxed) != turn {
                return false;
            }
            let game = practice.game();
            if game.moves().len() < GUESS_GAME && !game.position_is_final() {
                let step = practice.people(brain.maia()).map_err(|e| e.to_string());
                let step = step.and_then(|people| {
                    let luck = rand::rng().random();
                    practice.answer(&people, luck).map_err(|e| e.to_string())
                });
                return match step {
                    Ok(_) => true,
                    Err(error) => {
                        later(move |app| app.toast(error));
                        false
                    }
                };
            }
            match questions(brain.maia(), game, elo, GUESSES, cancel) {
                Ok(None) => true,
                // A game with no good question is very rare.
                Ok(Some(list)) if list.is_empty() => {
                    practice = begin();
                    true
                }
                Ok(Some(list)) => {
                    let game = game.clone();
                    later(move |app| app.questions_are_here(turn, list, &game));
                    false
                }
                Err(error) => {
                    let text = error.to_string();
                    later(move |app| app.toast(text));
                    false
                }
            }
        }));
    }

    fn questions_are_here(&self, turn: u64, list: Vec<Question>, game: &Game) {
        if !self.is_turn(turn) {
            return;
        }
        log::say(format!(
            "{} questions from a game of {} moves",
            list.len(),
            game.moves().len()
        ));
        self.change_lesson(|lesson| {
            if let Kind::Guesses(guesses) = &mut lesson.kind {
                guesses.total = list.len();
                guesses.waiting = list.into();
            }
        });
        self.lesson_next();
    }

    fn guess_move(&self, uci: &str) {
        self.change_lesson(|lesson| {
            let Kind::Guesses(guesses) = &mut lesson.kind else {
                return;
            };
            let Some((question, game)) = guesses.now.as_mut().filter(|_| !guesses.answered) else {
                return;
            };
            let guess = match question.answer(uci) {
                Ok(guess) => guess,
                Err(error) => return lesson.say.note = error.to_string(),
            };
            let _ = game.play_uci(uci);
            guesses.answered = true;
            guesses.points += guess.points;
            let say = &mut lesson.say;
            (say.tone, say.note) = if guess.played == guess.usual {
                (1, t("This is the usual move: 100 points."))
            } else {
                let text = tf(
                    "The usual move is {}. You get {} points.",
                    &[&guess.usual.san, &guess.points],
                );
                (if guess.points >= 50 { 2 } else { 3 }, text)
            };
            say.people = choice_rows(&question.moves, &guess.played);
        });
        self.sound(Sound::Move);
    }

    // All lessons.

    /// The person made a move on the board of the lesson.
    pub fn lesson_plays(&self, play: Move) {
        let uci = uci(play);
        let kind = match &*self.train.lesson.borrow() {
            Some(lesson) => match lesson.kind {
                Kind::Puzzles(_) => 0,
                Kind::Line(_) => 1,
                Kind::Guesses(_) => 2,
            },
            None => return,
        };
        match kind {
            0 => self.puzzle_move(&uci),
            1 => self.line_move(&uci),
            _ => self.guess_move(&uci),
        }
    }

    /// The keys of a lesson.
    pub fn lesson_key(&self, name: &str) -> bool {
        if !self.in_lesson() {
            return false;
        }
        let data = self.window.global::<ui::TrainData>();
        match name {
            "enter" | "right" | "space" if data.get_can_next() => self.lesson_next(),
            "h" if data.get_can_hint() => self.lesson_hint(),
            "f" => self.board.change(|board| board.flipped = !board.flipped),
            "escape" => self.leave_lesson(),
            _ => return false,
        }
        true
    }

    fn lesson_hint(&self) {
        let play = match &mut *self.train.lesson.borrow_mut() {
            Some(Lesson {
                kind: Kind::Puzzles(puzzles),
                say,
                ..
            }) => {
                let Some(open) = &mut puzzles.now else { return };
                open.failed = true;
                open.hints = (open.hints + 1).min(2);
                say.tone = 0;
                say.note = if open.hints == 1 {
                    t("Look at this piece.")
                } else {
                    t("This is the move.")
                };
                let play = next_move(&open.attempt);
                play.map(|play| (play, open.hints))
            }
            _ => None,
        };
        self.show_lesson();
        if let Some((play, hints)) = play {
            let (from, to) = ends(play);
            let squares = if hints == 1 {
                vec![from]
            } else {
                vec![from, to]
            };
            self.board.change(|board| board.set_hint(squares));
        }
    }

    /// Plays the next correct move for the person.
    fn lesson_solve(&self) {
        let uci = match &mut *self.train.lesson.borrow_mut() {
            Some(Lesson {
                kind: Kind::Puzzles(puzzles),
                ..
            }) => {
                let Some(open) = &mut puzzles.now else { return };
                open.failed = true;
                open.attempt.hint().map(str::to_string)
            }
            _ => None,
        };
        if let Some(uci) = uci {
            self.puzzle_move(&uci);
        }
    }

    fn lesson_next(&self) {
        let mut complete = false;
        self.change_lesson(|lesson| match &mut lesson.kind {
            Kind::Puzzles(puzzles) => {
                // A fault in a puzzle goes to the next one.
                puzzles.now = loop {
                    let Some((card, puzzle)) = puzzles.waiting.pop_front() else {
                        break None;
                    };
                    match Attempt::new(&puzzle) {
                        Ok(attempt) => {
                            break Some(Open {
                                card,
                                puzzle,
                                attempt,
                                failed: false,
                                solved: false,
                                hints: 0,
                            });
                        }
                        Err(error) => log::say(format!("the puzzle {}: {error}", puzzle.id)),
                    }
                };
                lesson.say = Say::default();
                match &puzzles.now {
                    Some(open) => {
                        let side = open.attempt.game().position().turn();
                        lesson.say.note = find_text(side);
                    }
                    None => {
                        complete = true;
                        let good = puzzles.right * 2 >= puzzles.total;
                        lesson.say.tone = i32::from(good);
                        lesson.say.note = tf(
                            "You solved {} of {} with no error.",
                            &[&puzzles.right, &puzzles.total],
                        );
                        if puzzles.right < puzzles.total {
                            lesson.say.words = vec![t("The other ones come back tomorrow.")];
                        }
                    }
                }
            }
            Kind::Guesses(guesses) => {
                guesses.answered = false;
                guesses.now = guesses.waiting.pop_front().and_then(|question| {
                    let game = Game::from_fen(&question.fen).ok()?;
                    Some((question, game))
                });
                lesson.say = Say::default();
                match &guesses.now {
                    Some((_, game)) => {
                        let side = game.position().turn();
                        lesson.say.note = match side {
                            Color::White => t("White moves. What do most people play?"),
                            Color::Black => t("Black moves. What do most people play?"),
                        };
                    }
                    None => {
                        lesson.say.tone = 1;
                        lesson.say.note = tf(
                            "You have {} of {} points.",
                            &[&guesses.points, &(guesses.total * 100)],
                        );
                    }
                }
            }
            Kind::Line(_) => {}
        });
        if complete && let Some(task) = self.train.task.get() {
            self.task_done(|place, _| place == task);
        }
    }

    fn lesson_again(&self) {
        self.change_lesson(|lesson| {
            if let Kind::Line(line) = &mut lesson.kind
                && let Ok(new) = Practice::new(line.opening.clone(), line.side, line.elo)
            {
                line.practice = new;
                lesson.say = Say::default();
                lesson.say.note = t("Play the opening. The bot answers.");
            }
        });
        self.ask_people();
    }

    /// The practice of an opening becomes a game.
    fn lesson_to_game(&self) {
        let table = match &*self.train.lesson.borrow() {
            Some(Lesson {
                kind: Kind::Line(line),
                ..
            }) => {
                let mut seats = ByColor::new_with(|_| Seat::Person(self.name()));
                *seats.get_mut(!Color::from(line.side)) = Seat::Bot(Bot {
                    name: "Imperator".to_string(),
                    elo: line.elo,
                    key: String::new(),
                    human_time: true,
                    slow: 1.0,
                });
                Table::new(line.practice.game().clone(), seats, ByColor::default())
            }
            _ => return,
        };
        self.leave_lesson();
        self.go(ui::Page::Play);
        self.sit(table);
    }

    fn lesson_game(&self) {
        let game = match &*self.train.lesson.borrow() {
            Some(Lesson {
                kind: Kind::Puzzles(puzzles),
                ..
            }) => puzzles
                .now
                .as_ref()
                .and_then(|open| open.card.as_ref()?.game),
            _ => None,
        };
        if let Some(game) = game {
            self.go(ui::Page::Play);
            self.open_game(game);
        }
    }

    fn show_lesson(&self) {
        let lesson = self.train.lesson.borrow();
        let Some(lesson) = &*lesson else { return };
        let data = self.window.global::<ui::TrainData>();
        let mut last = None;
        let (game, side, hands, step) = match &lesson.kind {
            Kind::Puzzles(puzzles) => {
                let number = puzzles.total - puzzles.waiting.len();
                let open = puzzles.now.as_ref();
                data.set_can_hint(open.is_some_and(|open| !open.solved));
                data.set_can_next(open.is_some_and(|open| open.solved));
                let solved = open.filter(|open| open.solved);
                let game = solved.and_then(|open| open.card.as_ref()?.game);
                data.set_can_game(game.is_some());
                let link = match solved.map(|open| &open.puzzle.source) {
                    Some(Source::Lichess { url }) => url.as_str().into(),
                    _ => SharedString::new(),
                };
                data.set_link(link);
                if let Some(open) = open {
                    last = open.puzzle.last.as_deref().and_then(squares);
                }
                (
                    open.map(|open| open.attempt.game()),
                    // The person solves the side of the first move.
                    open.map(|open| open.attempt.game().at(0).position().turn()),
                    open.is_some_and(|open| !open.solved),
                    open.map(|_| tf("Puzzle {} of {}", &[&number, &puzzles.total])),
                )
            }
            Kind::Line(line) => {
                data.set_can_hint(false);
                data.set_can_next(false);
                data.set_can_game(false);
                data.set_link("".into());
                let mine = line.practice.is_turn() && line.people.is_some();
                (
                    Some(line.practice.game()),
                    Some(Color::from(line.side)),
                    mine,
                    Some(tf("People at level {}", &[&line.elo])),
                )
            }
            Kind::Guesses(guesses) => {
                let number = guesses.total - guesses.waiting.len();
                let now = guesses.now.as_ref();
                data.set_can_hint(false);
                data.set_can_next(now.is_some() && guesses.answered);
                data.set_can_game(false);
                data.set_link("".into());
                (
                    now.map(|(_, game)| game),
                    now.map(|(_, game)| game.at(0).position().turn()),
                    now.is_some() && !guesses.answered,
                    now.map(|_| {
                        tf(
                            "Question {} of {}, {} points",
                            &[&number, &guesses.total, &guesses.points],
                        )
                    }),
                )
            }
        };
        let line = matches!(lesson.kind, Kind::Line(_));
        // A lesson with no step has nothing left, or it did not start.
        let begins = matches!(&lesson.kind, Kind::Guesses(one) if one.total == 0);
        data.set_complete(step.is_none() && !begins);
        data.set_can_again(line);
        data.set_can_play(line);
        data.set_title(lesson.title.as_str().into());
        data.set_step(step.unwrap_or_default().into());
        let say = &lesson.say;
        data.set_note(say.note.as_str().into());
        data.set_tone(say.tone);
        data.set_words(model(
            say.words.iter().map(|text| text.as_str().into()).collect(),
        ));
        data.set_people(model(say.people.clone()));
        data.set_people_title(t("People at this level play here:").into());
        if !self.in_lesson() {
            return;
        }
        self.board.change(|board| {
            board.hands = ByColor::new_with(|color| hands && side == Some(color));
            let Some(game) = game else { return };
            // Each position with a new side turns the board one time.
            if game.moves().is_empty()
                && let Some(side) = side
            {
                board.flipped = side == Color::Black;
            }
            board.show(game.position().clone(), game.moves().last().copied());
            if game.moves().is_empty() {
                board.set_last(last);
            }
            board.set_hint(Vec::new());
        });
    }

    // Endgames.

    fn start_drill(&self, place: usize) {
        if !self.can_train() || self.needs_models() {
            return;
        }
        let Some(drill) = ENDGAMES.get(place) else {
            return;
        };
        let mut seats = ByColor::new_with(|_| Seat::Person(self.name()));
        *seats.get_mut(!Color::from(drill.side())) = Seat::Bot(Bot {
            name: "Imperator".to_string(),
            elo: Elo::MAX.get(),
            key: String::new(),
            human_time: false,
            slow: 1.0,
        });
        let mut table = Table::new(drill.game(), seats, ByColor::default());
        table.drill = Some(drill);
        self.go(ui::Page::Play);
        self.sit(table);
    }

    /// A practice of an endgame is at its end.
    pub fn drill_ended(&self, id: &str, good: bool) {
        if good {
            let document = document("endgame", id, "{}".to_string());
            self.store.tell(move |library| {
                library.put_document(&document)?;
                Ok(())
            });
        }
        let index = ENDGAMES.iter().position(|one| one.id == id);
        self.task_done(
            |_, task| matches!(task, Task::Endgame { index: own } if Some(*own) == index),
        );
    }

    // The file of the puzzles.

    fn show_themes(&self) {
        let prefs = self.prefs.borrow();
        let rows = THEMES.iter().map(|(id, name)| ui::ThemeRow {
            name: t(name).into(),
            on: prefs.puzzle_themes.iter().any(|one| one == id),
        });
        update(&self.lists.themes, rows.collect());
    }

    fn switch_theme(&self, place: usize) {
        let Some((id, _)) = THEMES.get(place) else {
            return;
        };
        self.choose(|prefs| {
            let before = prefs.puzzle_themes.len();
            prefs.puzzle_themes.retain(|one| one != id);
            if prefs.puzzle_themes.len() == before {
                prefs.puzzle_themes.push((*id).to_string());
            }
        });
        self.show_themes();
    }

    fn show_puzzle_file(&self) {
        let data = self.window.global::<ui::TrainData>();
        let runs = self.train.stop.borrow().is_some();
        data.set_puzzles(if runs {
            1
        } else {
            2 * i32::from(self.file(PUZZLE_FILE).exists())
        });
        let (done, total) = self.train.part.get();
        data.set_part(done as f32 / total.max(1) as f32);
        data.set_part_text(tf("{} of {}", &[&size_text(done), &size_text(total)]).into());
    }

    fn download_puzzles(&self) {
        if !self.prefs.borrow().net_puzzles {
            return self.toast(t(
                "The download of puzzles is off in the settings of the network.",
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.train.stop_download();
        self.train.stop.replace(Some(stop.clone()));
        self.train.part.set((0, 0));
        let path = self.file(PUZZLE_FILE);
        thread::spawn(move || {
            let mut said: Option<Instant> = None;
            let mut progress = |done, total| {
                if said.is_none_or(|time| time.elapsed() >= Duration::from_millis(100)) {
                    said = Some(Instant::now());
                    let stop = stop.clone();
                    later(move |app| {
                        if !stop.load(Ordering::Relaxed) {
                            app.train.part.set((done, total));
                            app.show_puzzle_file();
                        }
                    });
                }
                !stop.load(Ordering::Relaxed)
            };
            let result = imperator_models::fetch(PUZZLES, &path, &mut progress);
            later(move |app| {
                // A different download can run now.
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                app.train.stop.replace(None);
                match result {
                    Ok(_) => app.toast(t("The puzzles are there.")),
                    Err(error) => app.toast(error.to_string()),
                }
                app.show_puzzle_file();
            });
        });
        self.show_puzzle_file();
    }

    fn ask_to_remove_puzzles(&self) {
        self.ask(
            &t("Delete the puzzle file?"),
            &t("Your own puzzles stay. You can download the file again."),
            &t("Delete"),
            |app| {
                if let Err(error) = fs::remove_file(app.file(PUZZLE_FILE)) {
                    app.toast(error.to_string());
                }
                app.show_puzzle_file();
            },
        );
    }
}

impl TrainView {
    fn stop_download(&self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn read_progress(library: &mut Library) -> Result<Progress, LibraryError> {
    let now = now_unix();
    let (due, next) = library.card_plan(now)?;
    let own = library.due_cards(now, OWN)?;
    let learned = library.documents("opening")?.into_iter();
    let learned = learned.filter_map(|one| {
        let learned = serde_json::from_str::<Learned>(&one.json).ok()?;
        Some((one.name, learned.side))
    });
    let drills = library.documents("endgame")?.into_iter();
    let today = library.document("plan", "today")?;
    Ok(Progress {
        due,
        next,
        learned: learned.collect(),
        drills: drills.map(|one| one.name).collect(),
        today: today.and_then(|one| serde_json::from_str(&one.json).ok()),
        own: own.into_iter().map(|card| card.name).collect(),
    })
}

fn document(kind: &str, name: &str, json: String) -> Document {
    Document {
        kind: kind.to_string(),
        name: name.to_string(),
        version: VERSION,
        game: None,
        json,
    }
}

/// Takes the next puzzles that agree with the filter, after the line where
/// the last lesson stopped. At the end of the file it starts again. The second
/// value is the line for the next lesson.
fn select(
    path: &Path,
    filter: &Filter,
    line: usize,
    count: usize,
) -> Result<(Vec<Puzzle>, usize), CoachError> {
    let mut found = Vec::new();
    let mut puzzles = lichess::open(path, filter.clone())?;
    if puzzles.skip_lines(line)? {
        while found.len() < count {
            match puzzles.next() {
                Some(Ok(puzzle)) => found.push(puzzle),
                Some(Err(CoachError::Database(..))) => {}
                Some(Err(error)) => return Err(error),
                None => break,
            }
        }
        if found.len() == count || line == 0 {
            return Ok((found, puzzles.line()));
        }
    }
    let mut puzzles = lichess::open(path, filter.clone())?;
    while found.len() < count && puzzles.line() < line {
        match puzzles.next() {
            Some(Ok(puzzle)) if found.iter().all(|one| one.id != puzzle.id) => found.push(puzzle),
            Some(Ok(_)) | Some(Err(CoachError::Database(..))) => {}
            Some(Err(error)) => return Err(error),
            None => break,
        }
    }
    Ok((found, puzzles.line()))
}

fn uci(play: Move) -> String {
    play.to_uci(CastlingMode::Standard).to_string()
}

fn squares(uci: &str) -> Option<(Square, Square)> {
    Some((uci.get(0..2)?.parse().ok()?, uci.get(2..4)?.parse().ok()?))
}

fn next_move(attempt: &Attempt) -> Option<Move> {
    attempt.game().clone().play_uci(attempt.hint()?).ok()
}

fn sound_of(game: &Game) -> Option<Sound> {
    let play = game.moves().last()?;
    Some(if game.position().is_check() {
        Sound::Check
    } else if play.is_capture() {
        Sound::Capture
    } else {
        Sound::Move
    })
}

fn find_text(side: Color) -> String {
    match side {
        Color::White => t("White moves. Find the best move."),
        Color::Black => t("Black moves. Find the best move."),
    }
}

fn solved(open: &Open) -> Say {
    let (tone, note) = if open.failed {
        (
            2,
            t("This is the solution. The puzzle comes back tomorrow."),
        )
    } else {
        (1, t("Correct!"))
    };
    let mut words = Vec::new();
    match &open.puzzle.source {
        Source::Own {
            played,
            explanations,
            ..
        } => {
            let game = Game::from_fen(&open.puzzle.fen).ok();
            let san = game.and_then(|mut game| {
                let position = game.position().clone();
                let play = game.play_uci(played).ok()?;
                Some(SanPlus::from_move(position, play).to_string())
            });
            if let Some(san) = san {
                words.push(tf("In your game you played {}.", &[&san]));
            }
            words.extend(explanations.iter().map(|one| one.text.clone()));
        }
        Source::Lichess { .. } => {
            let names = THEMES
                .iter()
                .filter(|(id, _)| open.puzzle.themes.iter().any(|one| one == id));
            let names: Vec<String> = names.map(|(_, name)| t(name)).collect();
            if let Some(rating) = open.puzzle.rating {
                words.push(tf("The rating of this puzzle is {}.", &[&rating]));
            }
            if !names.is_empty() {
                words.push(format!("{}.", names.join(", ")));
            }
        }
    }
    Say {
        note,
        tone,
        words,
        people: Vec::new(),
    }
}

fn share(part: f32) -> String {
    match part {
        ..0.01 => t("less than 1"),
        _ => format!("{:.0}", part * 100.0),
    }
}

fn person_row(san: String, part: f32, played: bool) -> ui::People {
    ui::People {
        r#move: san.into(),
        share: part,
        shown: if part < 0.01 {
            "< 1%".into()
        } else {
            format!("{:.0}%", part * 100.0).into()
        },
        played,
    }
}

/// The five most usual moves, and the one of the person.
fn choice_rows(moves: &[Choice], played: &Choice) -> Vec<ui::People> {
    let place = moves.iter().position(|one| one.uci == played.uci);
    let rows = moves.iter().enumerate();
    let rows = rows.filter(|(row, _)| *row < 5 || Some(*row) == place);
    rows.map(|(row, one)| person_row(one.san.clone(), one.share, Some(row) == place))
        .collect()
}

fn people_rows(
    position: &shakmaty::Chess,
    people: &Prediction,
    played: Option<Move>,
) -> Vec<ui::People> {
    let rows = people.moves.iter().enumerate();
    let rows = rows.filter(|(row, one)| *row < 5 || Some(one.0) == played);
    rows.map(|(_, (play, part))| {
        let san = SanPlus::from_move(position.clone(), *play).to_string();
        person_row(san, *part, Some(*play) == played)
    })
    .collect()
}

fn goal(goal: Goal) -> &'static str {
    match goal {
        Goal::Win => mark("Win"),
        Goal::Draw => mark("Hold the draw"),
    }
}

/// A time that comes, in words.
fn when(seconds: i64) -> String {
    let hours = (seconds + 3599) / 3600;
    match hours {
        ..=1 => t("in one hour"),
        2..=36 => tf("in {} hours", &[&hours]),
        _ => tf("in {} days", &[&((hours + 12) / 24)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: [&str; 3] = [
        "00008,r6k/pp2r2p/4Rp1Q/3p4/8/1N1P2R1/PqP2bPP/7K b - - 0 24,f2g3 e6e7 b2b1 b3c1 b1c1 h6c1,1866,76,95,10675,hangingPiece middlegame,https://lichess.org/a,,",
        "0000D,5rk1/1p3ppp/pq3b2/8/8/1P1Q1N2/P4PPP/3R2K1 w - - 2 27,d3d6 f8d8 d6d8 f6d8,1460,75,96,37953,endgame short,https://lichess.org/b,,",
        "0000E,5rk1/1p3ppp/pq3b2/8/8/1P1Q1N2/P4PPP/3R2K1 w - - 2 27,d3d6 f8d8 d6d8 f6d8,1470,75,96,37953,endgame short,https://lichess.org/c,,",
    ];

    fn ids(found: &[Puzzle]) -> Vec<&str> {
        found.iter().map(|one| one.id.as_str()).collect()
    }

    #[test]
    fn each_lesson_has_new_puzzles_until_the_file_ends() {
        let path = std::env::temp_dir().join(format!("imperator-train-{}.csv", std::process::id()));
        let head = "PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags,DailyDate";
        fs::write(&path, format!("{head}\n{}\n", LINES.join("\n"))).unwrap();
        let all = Filter::default();
        let (found, line) = select(&path, &all, 0, 2).unwrap();
        assert_eq!((ids(&found), line), (vec!["00008", "0000D"], 2));
        let (found, line) = select(&path, &all, line, 2).unwrap();
        assert_eq!((ids(&found), line), (vec!["0000E", "00008"], 1));
        // A filter with few puzzles gives each one only one time.
        let end = Filter {
            themes: vec!["endgame".to_string()],
            ..Filter::default()
        };
        let (found, _) = select(&path, &end, 2, 5).unwrap();
        assert_eq!(ids(&found), ["0000E", "0000D"]);
        let (found, _) = select(&path, &end, 900, 5).unwrap();
        assert_eq!(ids(&found), ["0000D", "0000E"]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_own_move_is_always_in_the_list() {
        let game = Game::default();
        let legal = game.position().legal_moves();
        let moves: Vec<(Move, f32)> = legal.iter().map(|play| (*play, 0.05)).collect();
        let value = imperator_maia::Value {
            win: 0.3,
            draw: 0.4,
            loss: 0.3,
        };
        let people = Prediction { moves, value };
        let rows = people_rows(game.position(), &people, legal.last().copied());
        assert_eq!(rows.len(), 6);
        assert!(rows[5].played && rows.iter().filter(|row| row.played).count() == 1);
        assert_eq!(people_rows(game.position(), &people, None).len(), 5);
    }

    #[test]
    fn a_time_is_in_hours_or_in_days() {
        assert_eq!(when(20), "in one hour");
        assert_eq!(when(86_400), "in 24 hours");
        assert_eq!(when(3 * 86_400), "in 3 days");
    }
}
