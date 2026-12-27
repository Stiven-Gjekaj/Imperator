//! The player that looks at a board in a different program and moves its
//! pieces with the mouse.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, bounded};
use image::{Rgba, RgbaImage};
use imperator_brain::Taste;
use imperator_control::{Hand, Method, Speed};
use imperator_core::{Elo, Game, files};
use imperator_export::{Picture, Theme};
use imperator_match::TimeControl;
use imperator_otb::{Flags, Mind as Chooser, Note, Start, Table};
use imperator_vision::{CaptureError, Grid, Hint, Screen, Templates, read};
use shakmaty::{Board, ByColor, Chess, Color, KnownOutcome, Move, Position};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString};

use crate::app::{App, later, with};
use crate::board_view::update;
use crate::mind::{Mind, Question, Time};
use crate::persona_view::Past;
use crate::words::{t, tf};
use crate::{log, system, ui};

const SEEING: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const MOVING: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
/// The time to show the board before the picture.
const SECONDS: i32 = 5;
const NOTES: usize = 12;
/// The mouse needs about this time for a move.
const MOUSE: Duration = Duration::from_millis(700);
/// The time between two looks at the stop of the person.
const TICK: Duration = Duration::from_millis(100);
/// The size of the picture that shows what the program understands.
const SIZE: u32 = 560;
/// The time controls of the page. `None` plays immediately.
const CLOCKS: [Option<(u64, u64)>; 6] = [
    None,
    Some((1, 0)),
    Some((3, 2)),
    Some((5, 3)),
    Some((10, 5)),
    Some((30, 20)),
];

#[derive(Default)]
pub struct ScreenView {
    /// The switches of the player that runs.
    live: RefCell<Option<Flags>>,
    boards: RefCell<Vec<Known>>,
    learned: RefCell<Option<Templates>>,
    /// Counts the pictures, so that an old one changes nothing.
    turn: Cell<u64>,
    notes: RefCell<VecDeque<String>>,
}

/// A board with pieces that the program knows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    name: String,
    folder: PathBuf,
    /// The person taught it.
    own: bool,
}

impl App {
    pub fn connect_screen(&self) {
        let data = self.window.global::<ui::ScreenData>();
        data.set_themes(ModelRc::from(self.lists.sights.clone()));
        data.set_notes(ModelRc::from(self.lists.notes.clone()));
        data.set_possible(cfg!(any(target_os = "macos", windows)));
        data.on_permit_seeing(|| {
            // The question of macOS puts the program into the list.
            imperator_vision::permission::ask();
            system::open_page(SEEING);
        });
        data.on_permit_moving(|| {
            // The same for the mouse.
            let _ = imperator_control::SystemMouse::open();
            system::open_page(MOVING);
        });
        data.on_check_again(|| with(|app| app.show_screen()));
        data.on_theme(|place| with(|app| app.select_screen_board(place as usize)));
        data.on_remove_theme(|| with(|app| app.remove_screen_board()));
        data.on_changed(|| with(|app| app.screen_choices()));
        data.on_learn(|| with(|app| app.learn_step(ui::Learn::Prepare)));
        data.on_cancel(|| with(|app| app.learn_step(ui::Learn::None)));
        data.on_accept(|| with(|app| app.learn_step(ui::Learn::Name)));
        data.on_take(|| with(|app| app.take_picture()));
        data.on_save(|| with(|app| app.save_screen_board()));
        data.on_start(|| with(|app| app.start_screen()));
        data.on_pause(|| with(|app| app.pause_screen()));
        data.on_stop(|| with(|app| app.stop_screen()));
        // Nobody can stop the player without the window.
        self.window.window().on_close_requested(|| {
            with(|app| app.stop_screen());
            slint::CloseRequestResponse::HideWindow
        });
        let prefs = self.prefs.borrow();
        data.set_side(prefs.sc_side);
        data.set_white(prefs.sc_white.into());
        data.set_black(prefs.sc_black.into());
        data.set_clock(prefs.sc_clock);
        data.set_clicks(prefs.sc_clicks);
        data.set_speed(prefs.sc_speed);
        data.set_live(prefs.sc_live);
    }

    pub fn show_screen(&self) {
        let data = self.window.global::<ui::ScreenData>();
        data.set_can_see(source::permitted_to_see());
        data.set_can_move(source::permitted_to_move());
        let screens = 1..=source::screens();
        let screens = screens.map(|number| tf("Screen {}", &[&number]).into());
        data.set_screens(crate::library_view::model(screens.collect()));
        self.show_screen_boards();
    }

    fn show_screen_boards(&self) {
        let own = self.file("boards");
        let mut boards = known(&files::templates().join("local"), false);
        boards.extend(known(&own, true));
        let chosen = self.prefs.borrow().sc_board.clone();
        let place = boards.iter().position(|one| one.name == chosen);
        let place = place.unwrap_or(0);
        let rows = boards.iter().enumerate().map(|(index, one)| ui::ThemeRow {
            name: one.name.as_str().into(),
            on: index == place,
        });
        update(&self.lists.sights, rows.collect());
        let data = self.window.global::<ui::ScreenData>();
        data.set_fixed(boards.get(place).is_none_or(|one| !one.own));
        self.screen.boards.replace(boards);
    }

    fn screen_board(&self) -> Option<Known> {
        let boards = self.screen.boards.borrow();
        let chosen = &self.prefs.borrow().sc_board;
        let one = boards.iter().find(|one| one.name == *chosen);
        one.or(boards.first()).cloned()
    }

    fn select_screen_board(&self, place: usize) {
        let name = self.screen.boards.borrow().get(place).cloned();
        if let Some(one) = name {
            self.choose(|prefs| prefs.sc_board = one.name);
            self.show_screen_boards();
        }
    }

    fn remove_screen_board(&self) {
        let Some(one) = self.screen_board().filter(|one| one.own) else {
            return;
        };
        let templates = match Templates::load(&one.folder) {
            Ok(templates) => templates,
            Err(error) => return self.toast(error.to_string()),
        };
        if let Err(error) = std::fs::remove_dir_all(&one.folder) {
            return self.toast(error.to_string());
        }
        self.show_screen_boards();
        self.toast_undo(tf("{} is deleted.", &[&one.name]), move |app| {
            if let Err(error) = templates.save(&one.folder) {
                app.toast(error.to_string());
            }
            app.choose(|prefs| prefs.sc_board = one.name);
            app.show_screen_boards();
        });
    }

    fn screen_choices(&self) {
        let data = self.window.global::<ui::ScreenData>();
        self.choose(|prefs| {
            prefs.sc_side = data.get_side();
            prefs.sc_white = data.get_white() as u16;
            prefs.sc_black = data.get_black() as u16;
            prefs.sc_clock = data.get_clock();
            prefs.sc_clicks = data.get_clicks();
            prefs.sc_speed = data.get_speed();
            prefs.sc_live = data.get_live();
        });
    }

    // The four steps that teach a board.

    fn learn_step(&self, step: ui::Learn) {
        self.screen.turn.set(self.screen.turn.get() + 1);
        self.window.global::<ui::ScreenData>().set_step(step);
    }

    fn take_picture(&self) {
        self.learn_step(ui::Learn::Waits);
        let data = self.window.global::<ui::ScreenData>();
        data.set_seconds(SECONDS);
        data.set_problem("".into());
        let turn = self.screen.turn.get();
        let number = data.get_screen() as usize;
        let theme = self.theme();
        thread::spawn(move || {
            for left in (0..SECONDS).rev() {
                thread::sleep(Duration::from_secs(1));
                later(move |app| {
                    if app.screen.turn.get() == turn {
                        app.window.global::<ui::ScreenData>().set_seconds(left);
                    }
                });
            }
            let lesson = source::screen(number)
                .and_then(|mut screen| screen.capture(None))
                .map(|image| lesson(&image, &theme));
            later(move |app| {
                if app.screen.turn.get() == turn {
                    app.show_learned(lesson);
                }
            });
        });
    }

    fn show_learned(&self, lesson: Result<Lesson, CaptureError>) {
        self.learn_step(ui::Learn::Look);
        let data = self.window.global::<ui::ScreenData>();
        self.screen.learned.replace(None);
        let lesson = match lesson {
            Ok(lesson) => lesson,
            Err(error) => {
                data.set_seen(Image::default());
                return data.set_problem(t(&error.to_string()).into());
            }
        };
        data.set_seen(picture(&lesson.seen));
        match lesson.result {
            Ok((templates, understood)) => {
                data.set_understood(picture(&understood));
                data.set_problem("".into());
                self.screen.learned.replace(Some(templates));
            }
            Err(problem) => data.set_problem(t(problem).into()),
        }
    }

    fn save_screen_board(&self) {
        let data = self.window.global::<ui::ScreenData>();
        let names: Vec<_> = {
            let boards = self.screen.boards.borrow();
            boards.iter().map(|one| one.name.clone()).collect()
        };
        let Some(name) = free_name(&data.get_name(), &names) else {
            return self.toast(t("A name needs a letter or a digit."));
        };
        let Some(templates) = self.screen.learned.borrow().clone() else {
            return;
        };
        if let Err(error) = templates.save(&self.file("boards").join(&name)) {
            return self.toast(error.to_string());
        }
        data.set_name("".into());
        self.toast(tf("The program knows {} now.", &[&name]));
        self.choose(|prefs| prefs.sc_board = name);
        self.learn_step(ui::Learn::None);
        self.show_screen_boards();
    }

    // The player.

    fn start_screen(&self) {
        if self.screen.live.borrow().is_some() {
            return;
        }
        if !self.play.ready.get() {
            return self.toast(t("The bots need the models."));
        }
        self.screen_choices();
        let data = self.window.global::<ui::ScreenData>();
        let fen = data.get_fen();
        let start = match fen.trim() {
            "" => Ok(Start::Scan(hint(data.get_side(), data.get_next()))),
            fen => Game::from_fen(fen).map(Start::Game),
        };
        let start = match start {
            Ok(start) => start,
            Err(error) => return self.toast(error.to_string()),
        };
        let Some(board) = self.screen_board() else {
            return;
        };
        let templates = match Templates::load(&board.folder) {
            Ok(templates) => templates,
            Err(error) => return self.toast(error.to_string()),
        };
        let prefs = self.prefs.borrow();
        let order = Order {
            sides: ByColor {
                white: prefs.sc_side != 1,
                black: prefs.sc_side != 0,
            },
            levels: levels(prefs.sc_side, prefs.sc_white, prefs.sc_black),
            clock: usize::try_from(prefs.sc_clock)
                .ok()
                .and_then(|place| CLOCKS.get(place).copied().flatten())
                .map(|(minutes, seconds)| TimeControl {
                    start: Duration::from_secs(minutes * 60),
                    increment: Duration::from_secs(seconds),
                }),
            method: if prefs.sc_clicks {
                Method::Clicks
            } else {
                Method::Drag
            },
            speed: Speed(prefs.sc_speed.clamp(0.5, 5.0)),
        };
        drop(prefs);
        let flags = Flags::default();
        flags.live.store(data.get_live(), Ordering::Relaxed);
        data.set_keys(source::listen(&flags));
        data.set_paused(false);
        data.set_runs(true);
        self.screen.notes.borrow_mut().clear();
        update(&self.lists.notes, Vec::new());
        self.screen.live.replace(Some(flags.clone()));
        let number = data.get_screen() as usize;
        let mind = self.mind.clone();
        thread::spawn(move || {
            let result = play(number, templates, start, mind, &order, &flags);
            // Escape stops only with Shift, and a fault also ends the threads.
            flags.quit.store(true, Ordering::Relaxed);
            later(move |app| app.screen_ended(result));
        });
    }

    fn pause_screen(&self) {
        if let Some(flags) = &*self.screen.live.borrow() {
            flags.pause.fetch_xor(true, Ordering::Relaxed);
        }
    }

    /// Stops the player. The mouse stops in the middle of a movement, and a
    /// piece goes back to its square.
    pub fn stop_screen(&self) {
        if let Some(flags) = &*self.screen.live.borrow() {
            flags.pause.store(true, Ordering::Relaxed);
            flags.quit.store(true, Ordering::Relaxed);
        }
    }

    fn screen_note(&self, note: &Note) {
        let pause = match note {
            Note::Paused | Note::Refused(_) => Some(true),
            Note::Resumed => Some(false),
            _ => None,
        };
        if let Some(pause) = pause {
            self.window.global::<ui::ScreenData>().set_paused(pause);
        }
        let over = match note {
            Note::Over(_) => Some(true),
            Note::NewGame | Note::Scanned { .. } | Note::Played(_) => Some(false),
            _ => None,
        };
        if let Some(over) = over {
            self.window.global::<ui::ScreenData>().set_over(over);
        }
        self.screen_line(words(note));
    }

    fn screen_line(&self, text: String) {
        let mut notes = self.screen.notes.borrow_mut();
        notes.push_front(text);
        notes.truncate(NOTES);
        let rows = notes.iter().map(|note| SharedString::from(note.as_str()));
        update(&self.lists.notes, rows.collect());
    }

    fn screen_ended(&self, result: Result<(), String>) {
        self.screen.live.take();
        let data = self.window.global::<ui::ScreenData>();
        data.set_runs(false);
        data.set_paused(false);
        data.set_over(false);
        // The next board can have different players.
        data.set_agreed(false);
        data.set_next(0);
        let text = match result {
            Ok(()) => t("The screen player stopped."),
            Err(error) => {
                log::say(format!("the screen player has a fault: {error}"));
                t(&error)
            }
        };
        self.screen_line(text.clone());
        self.toast(text);
        self.show_screen();
    }
}

/// What the person wants from the player.
struct Order {
    sides: ByColor<bool>,
    levels: ByColor<Elo>,
    clock: Option<TimeControl>,
    method: Method,
    speed: Speed,
}

/// What the person tells about the position on the board. `next` is 0 if the
/// program must find the side that moves.
fn hint(side: i32, next: i32) -> Hint {
    let color = |white| match white {
        0 => Some(Color::White),
        1 => Some(Color::Black),
        _ => None,
    };
    Hint {
        side: color(side),
        turn: color(next - 1),
    }
}

/// The side of the person gets the level of the program, because the program
/// does not know the person.
fn levels(side: i32, white: u16, black: u16) -> ByColor<Elo> {
    let (white, black) = match side {
        0 => (white, white),
        1 => (black, black),
        _ => (white, black),
    };
    ByColor {
        white: Elo::nearest(white.into()),
        black: Elo::nearest(black.into()),
    }
}

fn play(
    number: usize,
    templates: Templates,
    start: Start,
    mind: Mind,
    order: &Order,
    flags: &Flags,
) -> Result<(), String> {
    let screen = source::screen(number).map_err(|error| error.to_string())?;
    let mouse = source::mouse().map_err(|error| error.to_string())?;
    let eyes = imperator_otb::open(screen, templates, start, flags.clone());
    let hand = Hand::new(mouse, order.speed, rand::make_rng(), flags.pause.clone());
    let result = Arc::default();
    let mut players = Players::new(mind, order.levels, order.clock, flags.clone());
    players.result = Arc::clone(&result);
    // A program that plays the two sides learns nothing from itself.
    players.learns = order.sides.white != order.sides.black;
    let table = Table::new(
        eyes,
        hand,
        players,
        order.sides,
        order.method,
        flags.clone(),
        |note| {
            if let Note::Over(outcome) = &note {
                *result.lock().expect("no thread stops here") = Some(*outcome);
            }
            later(move |app| app.screen_note(&note));
        },
    );
    table
        .run(None)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Asks the thread with the models for the moves.
struct Players {
    mind: Mind,
    levels: ByColor<Elo>,
    clock: Option<TimeControl>,
    flags: Flags,
    left: ByColor<Duration>,
    points: ByColor<Option<f32>>,
    /// The personality in this game. The window gives it at the first move.
    taste: Option<Arc<Taste>>,
    /// The game after the last move of the program, and its side.
    last: Option<(Game, Color)>,
    result: Arc<Mutex<Option<KnownOutcome>>>,
    learns: bool,
}

impl Players {
    fn new(mind: Mind, levels: ByColor<Elo>, clock: Option<TimeControl>, flags: Flags) -> Players {
        let left = clock.map_or(Duration::ZERO, |clock| clock.start);
        Players {
            mind,
            levels,
            clock,
            flags,
            left: ByColor::new_with(|_| left),
            points: ByColor::new_with(|_| None),
            taste: None,
            last: None,
            result: Arc::default(),
            learns: false,
        }
    }

    /// Waits for an answer, but not after the stop of the person.
    fn wait<T>(&self, answer: &Receiver<T>) -> anyhow::Result<T> {
        loop {
            match answer.recv_timeout(TICK) {
                Ok(answer) => return Ok(answer),
                Err(RecvTimeoutError::Timeout) if !self.flags.stopped() => {}
                Err(_) => anyhow::bail!("the player stopped"),
            }
        }
    }

    fn taste(&mut self) -> anyhow::Result<Arc<Taste>> {
        if let Some(taste) = &self.taste {
            return Ok(taste.clone());
        }
        let (reply, answer) = bounded(1);
        later(move |app| {
            let _ = reply.send(app.persona_sits());
        });
        let taste = Arc::new(self.wait(&answer)?);
        self.taste = Some(taste.clone());
        Ok(taste)
    }

    /// The game is over, or the board shows a different one.
    fn learn(&mut self) {
        let result = self.result.lock().expect("no thread stops here").take();
        let Some((game, side)) = self.last.take().filter(|_| self.learns) else {
            return;
        };
        let elo = *self.levels.get(side);
        let past = Past::new(game, side, elo, result.map(|result| score(result, side)));
        later(move |app| app.learn_from_screen(past));
    }
}

/// The person can stop the player after a game, and no next game comes.
impl Drop for Players {
    fn drop(&mut self) {
        self.learn();
    }
}

fn score(result: KnownOutcome, side: Color) -> f32 {
    match result {
        KnownOutcome::Decisive { winner } => f32::from(u8::from(winner == side)),
        KnownOutcome::Draw => 0.5,
    }
}

impl Chooser for Players {
    fn think(&mut self, game: &Game) -> anyhow::Result<(Move, Duration)> {
        let side = game.position().turn();
        let question = Question {
            game: game.clone(),
            elo: *self.levels.get(side),
            opponent: *self.levels.get(!side),
            temperature: 1.0,
            pace: self.clock.map(|clock| Time {
                start: clock.start,
                increment: clock.increment,
                left: *self.left.get(side),
            }),
            slow: 1.0,
            taste: self.taste()?,
            before: *self.points.get(side),
        };
        let (reply, answer) = bounded(1);
        self.mind.think_apart(question, move |thought| {
            let _ = reply.send(thought);
        });
        let thought = self.wait(&answer)?.map_err(anyhow::Error::msg)?;
        let mut after = game.clone();
        after.play(thought.play)?;
        self.last = Some((after, side));
        self.points.get_mut(side).replace(thought.points);
        if let Some(clock) = self.clock {
            let left = self.left.get_mut(side);
            *left = left.saturating_sub(thought.wait.max(MOUSE)) + clock.increment;
        }
        Ok((thought.play, thought.wait.saturating_sub(MOUSE)))
    }

    fn new_game(&mut self) -> anyhow::Result<()> {
        self.learn();
        self.taste = None;
        if let Some(clock) = self.clock {
            self.left = ByColor::new_with(|_| clock.start);
        }
        self.points = ByColor::new_with(|_| None);
        Ok(())
    }
}

/// What the program learned from one picture.
struct Lesson {
    /// The board with the lines between its squares, or the full screen.
    seen: RgbaImage,
    result: Result<(Templates, RgbaImage), &'static str>,
}

fn lesson(image: &RgbaImage, theme: &Theme) -> Lesson {
    let Some(grid) = Grid::find(image) else {
        return Lesson {
            seen: image.clone(),
            result: Err(
                "There is no board in this picture. If you see no windows here, permit Imperator to see the screen.",
            ),
        };
    };
    let seen = with_lines(image, &grid);
    let result = Templates::cut(image, &grid)
        .ok()
        .filter(|(templates, bottom)| {
            read(image, &grid, *bottom, templates).as_ref() == Ok(&Board::new())
        });
    let result = result.and_then(|(templates, bottom)| {
        let mut board = Picture::new(&Chess::default());
        board.side = bottom;
        let file = board.to_png(theme, SIZE).ok()?;
        let understood = image::load_from_memory(&file).ok()?.into_rgba8();
        Some((templates, understood))
    });
    Lesson {
        seen,
        result: result
            .ok_or("The program sees a board, but not the first position of a game. Put each piece on its first square, and remove each mark."),
    }
}

/// The part of a picture with the board. Lines show the edges of the squares.
fn with_lines(image: &RgbaImage, grid: &Grid) -> RgbaImage {
    const LINE: Rgba<u8> = Rgba([255, 0, 160, 255]);
    let edge = grid.width.max(grid.height) / 2.0;
    let left = (grid.left - edge).max(0.0) as u32;
    let top = (grid.top - edge).max(0.0) as u32;
    let width = ((grid.width * 8.0 + 2.0 * edge) as u32).min(image.width() - left);
    let height = ((grid.height * 8.0 + 2.0 * edge) as u32).min(image.height() - top);
    let mut part = image::imageops::crop_imm(image, left, top, width, height).to_image();
    let (x, y) = (grid.left - left as f32, grid.top - top as f32);
    let (right, bottom) = (x + 8.0 * grid.width, y + 8.0 * grid.height);
    let mut dot = |x: f32, y: f32| {
        if let Some(pixel) = part.get_pixel_mut_checked(x as u32, y as u32) {
            *pixel = LINE;
        }
    };
    // The page shows the picture smaller. A thin line then disappears.
    let thick = (width / 250).max(2);
    for line in 0..=8 {
        let (across, down) = (x + line as f32 * grid.width, y + line as f32 * grid.height);
        for thick in 0..thick {
            let thick = thick as f32;
            for at in y as u32..=bottom as u32 {
                dot(across + thick, at as f32);
            }
            for at in x as u32..=right as u32 {
                dot(at as f32, down + thick);
            }
        }
    }
    part
}

fn picture(image: &RgbaImage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        image.as_raw(),
        image.width(),
        image.height(),
    ))
}

/// The boards in a folder, in the order of the alphabet.
fn known(folder: &std::path::Path, own: bool) -> Vec<Known> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut boards: Vec<_> = entries
        .filter(|entry| entry.path().join("white-king.png").is_file())
        .filter_map(|entry| {
            Some(Known {
                name: entry.file_name().into_string().ok()?,
                folder: entry.path(),
                own,
            })
        })
        .collect();
    boards.sort_by(|a, b| a.name.cmp(&b.name));
    boards
}

/// A name that is also the name of a folder. It gets a number if the name is
/// not free.
fn free_name(text: &str, names: &[String]) -> Option<String> {
    let plain = |one: char| one.is_alphanumeric() || " -_".contains(one);
    let name: String = text.chars().filter(|one| plain(*one)).take(40).collect();
    let name = name.trim().to_string();
    if !name.chars().any(char::is_alphanumeric) {
        return None;
    }
    // Some systems do not see a difference between `a` and `A`.
    let taken = |name: &str| {
        let name = name.to_lowercase();
        names.iter().any(|one| one.to_lowercase() == name)
    };
    if !taken(&name) {
        return Some(name);
    }
    (2..)
        .map(|number| format!("{name} {number}"))
        .find(|name| !taken(name))
}

fn words(note: &Note) -> String {
    match note {
        Note::NoBoard => t(
            "The program does not see the board. Show the full board with the position of the game, and select the correct board here.",
        ),
        Note::Found(Color::White) => t("The program sees the board. White is at the bottom."),
        Note::Found(Color::Black) => t("The program sees the board. Black is at the bottom."),
        Note::Scanned { bottom, turn } => {
            let bottom = match bottom {
                Color::White => t("The program sees the board. White is at the bottom."),
                Color::Black => t("The program sees the board. Black is at the bottom."),
            };
            let turn = match turn {
                Color::White => t("White moves next."),
                Color::Black => t("Black moves next."),
            };
            format!("{bottom} {turn}")
        }
        Note::Played(text) => text.clone(),
        Note::NewGame => t("A new game starts."),
        Note::Over(outcome) => tf("The game is over: {}", &[outcome]),
        Note::Unclear => {
            t("The board does not show a position of this game. The program waits until it does.")
        }
        Note::Clear => t("The program sees the position again."),
        Note::Refused(play) => tf(
            "The board does not take the move {}. Make the move yourself, or select Continue to try again.",
            &[play],
        ),
        Note::Waits => t(
            "The board does not take the move of the program. The program waits for the move of the other side.",
        ),
        Note::Paused => t("Pause."),
        Note::Resumed => t("The program continues."),
    }
}

/// The screen and the mouse of this computer.
#[cfg(not(debug_assertions))]
mod source {
    use imperator_control::{Mouse, MouseError};

    use super::*;

    pub fn permitted_to_see() -> bool {
        imperator_vision::permission::permitted()
    }

    pub fn permitted_to_move() -> bool {
        imperator_control::permission::permitted()
    }

    pub fn screens() -> usize {
        imperator_vision::Display::count()
    }

    pub fn listen(flags: &Flags) -> bool {
        flags.listen()
    }

    pub fn screen(number: usize) -> Result<imperator_vision::Display, CaptureError> {
        imperator_vision::Display::open(number)
    }

    pub fn mouse() -> Result<impl Mouse, MouseError> {
        imperator_control::SystemMouse::open()
    }
}

/// The same, or a board in the memory for a test. The variable
/// `IMPERATOR_SCREEN` selects the board in the memory.
#[cfg(debug_assertions)]
#[path = "screen_test.rs"]
mod source;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_safe_folder_and_is_free() {
        let names = ["Wood".to_string(), "wood 2".to_string()];
        assert_eq!(free_name("../Wood/", &names).as_deref(), Some("Wood 3"));
        assert_eq!(free_name(" Blue  ", &names).as_deref(), Some("Blue"));
        assert_eq!(free_name("../..", &names), None);
        assert_eq!(free_name(" - ", &names), None);
    }

    #[test]
    fn the_page_tells_the_side_and_the_next_move() {
        let of = |side, next| {
            let hint = hint(side, next);
            (hint.side, hint.turn)
        };
        assert_eq!(of(1, 0), (Some(Color::Black), None));
        assert_eq!(of(0, 2), (Some(Color::White), Some(Color::Black)));
        assert_eq!(of(2, 1), (None, Some(Color::White)));
    }

    #[test]
    fn the_program_gives_its_level_to_a_person() {
        let of = |side| levels(side, 900, 2000).map(|elo| elo.get());
        assert_eq!(
            of(0),
            ByColor {
                white: 900,
                black: 900
            }
        );
        assert_eq!(
            of(1),
            ByColor {
                white: 2000,
                black: 2000
            }
        );
        assert_eq!(
            of(2),
            ByColor {
                white: 900,
                black: 2000
            }
        );
    }

    #[test]
    fn learns_a_board_and_tells_about_a_wrong_position() {
        let theme = Theme::default();
        let picture = |fen: &str| {
            let game = Game::from_fen(fen).unwrap();
            let file = Picture::new(game.position()).to_png(&theme, 640).unwrap();
            let board = image::load_from_memory(&file).unwrap().into_rgba8();
            let mut screen = RgbaImage::from_pixel(900, 760, Rgba([90, 90, 90, 255]));
            image::imageops::overlay(&mut screen, &board, 60, 50);
            screen
        };
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let taught = lesson(&picture(start), &theme);
        assert_eq!(taught.result.map(|_| ()), Ok(()));
        let later = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        assert!(lesson(&picture(later), &theme).result.is_err());
        let empty = RgbaImage::from_pixel(900, 760, Rgba([90, 90, 90, 255]));
        let nothing = lesson(&empty, &theme);
        assert!(nothing.result.is_err());
        assert_eq!(nothing.seen.dimensions(), (900, 760));
    }
}
