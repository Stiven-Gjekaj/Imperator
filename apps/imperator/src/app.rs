//! The application: it connects the window, the game, and the thread that
//! thinks. Everything here runs on the thread of the window.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use imperator_core::{Elo, files};
use shakmaty::{Color, Move};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use crate::board_view::BoardView;
use crate::disk::Disk;
use crate::mind::{Answer, Mind};
use crate::prefs::{self, Prefs};
use crate::table::Table;
use crate::ui;
use crate::words::t;

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Runs a function on the thread of the window. Other threads give their
/// results through this.
pub fn later(work: impl FnOnce(&Rc<App>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with(work));
}

/// Runs a function with the application, if it still exists.
pub fn with(work: impl FnOnce(&Rc<App>)) {
    let app = APP.with_borrow(|app| app.clone());
    if let Some(app) = app {
        work(&app);
    }
}

/// The models that the lists of the window read.
pub struct Lists {
    pub rows: Rc<VecModel<ui::MoveRow>>,
    pub openings: Rc<VecModel<slint::SharedString>>,
}

pub struct App {
    pub window: ui::MainWindow,
    pub board: BoardView,
    pub mind: Mind,
    pub disk: Disk,
    pub lists: Lists,
    pub prefs: RefCell<Prefs>,
    pub table: RefCell<Option<Table>>,
    /// The state of the game that only the window needs.
    pub play: Play,
    data: PathBuf,
    begin: Instant,
}

#[derive(Default)]
pub struct Play {
    /// A higher number makes each older answer of a bot invalid.
    pub turn: Cell<u64>,
    pub thinks: Cell<bool>,
    /// A thought that came early waits here.
    pub wait: Timer,
    /// Moves the clocks of the window.
    pub clock: Timer,
    pub paused: Cell<bool>,
    /// The hint for the position now, and the number of steps that the
    /// person saw.
    pub hint: Cell<Option<Move>>,
    pub hint_step: Cell<u8>,
    /// The models are there.
    pub ready: Cell<bool>,
    /// The openings that the search found, as places in the list.
    pub found: RefCell<Vec<usize>>,
}

impl App {
    pub fn start(window: ui::MainWindow) -> Rc<App> {
        let data = files::data();
        let board = BoardView::new(&window, |play| with(|app| app.person_plays(play)));
        let app = Rc::new(App {
            board,
            mind: Mind::start(),
            disk: Disk::start(),
            lists: Lists {
                rows: Rc::default(),
                openings: Rc::default(),
            },
            prefs: RefCell::new(Prefs::read(&prefs::path(&data))),
            table: RefCell::default(),
            play: Play::default(),
            data,
            begin: Instant::now(),
            window,
        });
        APP.set(Some(app.clone()));
        let data = app.window.global::<ui::GameData>();
        data.set_rows(ModelRc::from(app.lists.rows.clone()));
        app.connect_game();
        app.connect_setup();
        app.connect_shell();
        app.show_looks();
        app.load_models();
        app.resume();
        app
    }

    /// Writes all that waits, and forgets the application.
    pub fn stop(&self) {
        self.mind.forget();
        self.keep_table();
        self.disk.finish();
        APP.set(None);
    }

    /// The time since the program started. The clocks use it.
    pub fn now(&self) -> Duration {
        self.begin.elapsed()
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.data.join(name)
    }

    /// Changes the choices of the person and writes them.
    pub fn choose(&self, change: impl FnOnce(&mut Prefs)) {
        let text = {
            let mut prefs = self.prefs.borrow_mut();
            let before = prefs.clone();
            change(&mut prefs);
            (*prefs != before).then(|| prefs.text())
        };
        if let Some(text) = text {
            self.disk.write(prefs::path(&self.data), text);
        }
    }

    /// Shows a short message at the bottom of the window.
    pub fn toast(&self, text: impl Into<slint::SharedString>) {
        let shell = self.window.global::<ui::Shell>();
        // An empty text first starts the time again.
        shell.set_toast("".into());
        shell.set_can_undo(false);
        shell.set_toast(text.into());
    }

    fn load_models(self: &Rc<App>) {
        let setup = self.window.global::<ui::SetupData>();
        setup.set_ready(false);
        setup.set_status(t("The models start.").into());
        self.mind.load(files::models(), |answer| {
            later(move |app| {
                let setup = app.window.global::<ui::SetupData>();
                match answer {
                    Ok(Answer::Ready) => {
                        app.play.ready.set(true);
                        setup.set_ready(true);
                        setup.set_status("".into());
                        app.prepare_bots();
                        app.next();
                    }
                    Ok(_) => {}
                    Err(error) => setup.set_status(error.into()),
                }
            });
        });
    }

    /// Starts Stockfish now if a bot of this game needs it.
    pub fn prepare_bots(&self) {
        if let Some(table) = &*self.table.borrow() {
            for bot in table.seats.iter().filter_map(|seat| seat.bot()) {
                self.mind.prepare(Elo::nearest(bot.elo.into()));
            }
        }
    }

    /// The name of the person in a game.
    pub fn name(&self) -> String {
        let name = self.prefs.borrow().name.trim().to_string();
        if name.is_empty() { t("You") } else { name }
    }

    fn connect_shell(&self) {
        let shell = self.window.global::<ui::Shell>();
        shell.on_key(|name| {
            let mut used = false;
            with(|app| used = app.key(&name));
            used
        });
        shell.on_answer(|yes| {
            with(|app| {
                app.window.global::<ui::Shell>().set_question("".into());
                if yes {
                    app.leave_game();
                }
            });
        });
    }

    /// Starts or stops the thread that moves the clocks of the window. With
    /// no clock the program does no work between two moves.
    pub fn run_clock(&self, runs: bool) {
        if runs == self.play.clock.running() {
            return;
        }
        if runs {
            let step = Duration::from_millis(100);
            self.play
                .clock
                .start(TimerMode::Repeated, step, || with(|app| app.tick()));
        } else {
            self.play.clock.stop();
        }
    }

    pub fn side_at_bottom(&self) -> Color {
        Color::from_white(!self.board.look(|board| board.flipped))
    }
}

/// Puts a text on the clipboard of the system.
pub fn copy(text: &str) -> bool {
    arboard::Clipboard::new()
        .and_then(|mut board| board.set_text(text))
        .is_ok()
}
