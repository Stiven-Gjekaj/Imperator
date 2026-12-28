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
use crate::export_view::ExportView;
use crate::friend_view::FriendView;
use crate::library_view::LibraryView;
use crate::lichess_view::{self, LichessView};
use crate::looks::Looks;
use crate::mind::{Answer, Mind};
use crate::opponents_view::Maker;
use crate::parts_view::PartsView;
use crate::persona_view::PersonaView;
use crate::prefs::{self, Prefs};
use crate::review_view::ReviewView;
use crate::roster::Roster;
use crate::screen_view::ScreenView;
use crate::sound::Speaker;
use crate::store::Store;
use crate::table::Table;
use crate::train_view::TrainView;
use crate::ui;
use crate::words::{self, t, tf};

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
#[derive(Default)]
pub struct Lists {
    pub rows: Rc<VecModel<ui::MoveRow>>,
    pub openings: Rc<VecModel<slint::SharedString>>,
    pub opponents: Rc<VecModel<ui::Opponent>>,
    pub maker_openings: Rc<VecModel<slint::SharedString>>,
    pub maker_found: Rc<VecModel<slint::SharedString>>,
    pub editor: Rc<VecModel<i32>>,
    pub games: Rc<VecModel<ui::GameRow>>,
    pub commands: Rc<VecModel<ui::CommandRow>>,
    pub keys: Rc<VecModel<ui::CommandRow>>,
    pub boards: Rc<VecModel<ui::BoardChoice>>,
    pub pieces: Rc<VecModel<ui::PieceChoice>>,
    pub parts: Rc<VecModel<ui::PartRow>>,
    pub friends: Rc<VecModel<ui::FriendRow>>,
    pub chat: Rc<VecModel<ui::ChatLine>>,
    pub themes: Rc<VecModel<ui::ThemeRow>>,
    pub bots: Rc<VecModel<ui::BotRow>>,
    /// The boards that the screen player knows.
    pub sights: Rc<VecModel<ui::ThemeRow>>,
    /// What the screen player tells.
    pub notes: Rc<VecModel<slint::SharedString>>,
    /// What occurred on Lichess.
    pub lines: Rc<VecModel<slint::SharedString>>,
    /// The opponents that can play for the account on Lichess.
    pub faces: Rc<VecModel<ui::ThemeRow>>,
}

/// The work that a button of the window does later.
pub type Reply<T> = Box<dyn FnOnce(&Rc<App>, T)>;

pub struct App {
    pub window: ui::MainWindow,
    pub board: BoardView,
    pub mind: Mind,
    pub disk: Disk,
    pub store: Store,
    /// All requests to Lichess go through one value, because it obeys the
    /// limits of the site.
    pub lichess: imperator_lichess::Site,
    pub lists: Lists,
    pub roster: RefCell<Roster>,
    pub maker: RefCell<Maker>,
    pub editor: RefCell<shakmaty::Setup>,
    pub library: LibraryView,
    pub review: ReviewView,
    pub looks: Looks,
    pub speaker: Speaker,
    pub parts: PartsView,
    pub film: ExportView,
    pub friend: FriendView,
    pub train: TrainView,
    pub lichess_view: LichessView,
    pub screen: ScreenView,
    pub persona: PersonaView,
    pub prefs: RefCell<Prefs>,
    pub table: RefCell<Option<Table>>,
    /// The state of the game that only the window needs.
    pub play: Play,
    undo: RefCell<Option<Reply<()>>>,
    question: RefCell<Option<Reply<String>>>,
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
    /// The connection to the other program is lost.
    pub offline: Cell<bool>,
    /// The sound for a short time played in this game.
    pub warned: Cell<bool>,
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
            store: Store::open(data.join("library.db")),
            lichess: lichess_view::site(),
            lists: Lists::default(),
            roster: RefCell::new(Roster::read(data.join("opponents"))),
            maker: RefCell::default(),
            editor: RefCell::new(shakmaty::Setup::initial()),
            library: LibraryView::default(),
            review: ReviewView::default(),
            looks: Looks::default(),
            speaker: Speaker::start(),
            parts: PartsView::default(),
            film: ExportView::default(),
            friend: FriendView::default(),
            train: TrainView::default(),
            lichess_view: LichessView::default(),
            screen: ScreenView::default(),
            persona: PersonaView::default(),
            prefs: RefCell::new(Prefs::read(&prefs::path(&data))),
            table: RefCell::default(),
            play: Play::default(),
            undo: RefCell::default(),
            question: RefCell::default(),
            data,
            begin: Instant::now(),
            window,
        });
        APP.set(Some(app.clone()));
        words::select(&app.prefs.borrow().language);
        let data = app.window.global::<ui::GameData>();
        data.set_rows(ModelRc::from(app.lists.rows.clone()));
        app.connect_game();
        app.connect_setup();
        app.connect_opponents();
        app.connect_editor();
        app.connect_library();
        app.connect_review();
        app.connect_shell();
        app.connect_commands();
        app.connect_export();
        app.connect_parts();
        app.load_look();
        app.show_looks();
        app.read_comfort();
        // A test selects the size of the window, for example "480x640".
        #[cfg(debug_assertions)]
        if let Ok(size) = std::env::var("IMPERATOR_SIZE")
            && let Some((width, height)) = size.split_once('x')
            && let (Ok(width), Ok(height)) = (width.parse(), height.parse())
        {
            let size = slint::LogicalSize::new(width, height);
            app.window.window().set_size(size);
        }
        app.connect_persona();
        crate::rating::connect(&app.window);
        app.connect_settings();
        app.connect_welcome();
        app.connect_friend();
        app.connect_train();
        app.connect_lichess();
        app.connect_screen();
        app.connect_drop();
        app.load_models();
        app.resume();
        app.search_update(false);
        app
    }

    /// Writes all that waits, and forgets the application.
    pub fn stop(&self) {
        self.stop_screen();
        self.mind.forget();
        self.keep_table();
        self.disk.finish();
        self.store.finish();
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
        self.show_toast(text.into(), None);
    }

    /// Shows a message with a button that takes the last action back.
    pub fn toast_undo(
        &self,
        text: impl Into<slint::SharedString>,
        undo: impl FnOnce(&Rc<App>) + 'static,
    ) {
        self.show_toast(text.into(), Some(Box::new(move |app, ()| undo(app))));
    }

    fn show_toast(&self, text: slint::SharedString, undo: Option<Reply<()>>) {
        let shell = self.window.global::<ui::Shell>();
        // An empty text first starts the time again.
        shell.set_toast("".into());
        shell.set_can_undo(undo.is_some());
        shell.set_toast(text);
        self.undo.replace(undo);
    }

    /// Asks before a work that a person cannot take back.
    pub fn ask(&self, title: &str, text: &str, yes: &str, done: impl FnOnce(&Rc<App>) + 'static) {
        self.show_question(title, text, yes, None, Box::new(move |app, _| done(app)));
    }

    /// Asks for a line of text.
    pub fn ask_text(
        &self,
        title: &str,
        text: &str,
        value: &str,
        done: impl FnOnce(&Rc<App>, String) + 'static,
    ) {
        self.show_question(title, text, &t("OK"), Some(value), Box::new(done));
    }

    fn show_question(
        &self,
        title: &str,
        text: &str,
        yes: &str,
        value: Option<&str>,
        done: Reply<String>,
    ) {
        let shell = self.window.global::<ui::Shell>();
        shell.set_question_text(text.into());
        shell.set_yes(yes.into());
        shell.set_question_field(value.is_some());
        shell.set_question_value(value.unwrap_or_default().into());
        shell.set_question(title.into());
        self.question.replace(Some(done));
    }

    /// The library file has a fault, so nothing stays after this start.
    pub fn no_library(&self, error: &str) {
        self.toast(tf("The library does not open: {}", &[&error]));
    }

    /// Writes a file that the person asked for.
    pub fn write_file(&self, path: PathBuf, data: Vec<u8>) {
        let name = path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        self.disk.save(path, data, move |done| {
            later(move |app| match done {
                Ok(()) => app.toast(tf("{} is on the disk.", &[&name])),
                Err(error) => app.toast(error),
            });
        });
    }

    pub fn load_models(self: &Rc<App>) {
        let setup = self.window.global::<ui::SetupData>();
        setup.set_ready(false);
        setup.set_absent(!self.can_play());
        if !self.can_play() {
            setup.set_status(t("The bots need the models.").into());
            return;
        }
        setup.set_status(t("The models start.").into());
        self.mind.load(files::models(), |answer| {
            later(move |app| {
                let setup = app.window.global::<ui::SetupData>();
                match answer {
                    Ok(Answer::Ready) => {
                        app.play.ready.set(true);
                        setup.set_ready(true);
                        app.window.global::<ui::TrainData>().set_ready(true);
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
                let shell = app.window.global::<ui::Shell>();
                shell.set_question("".into());
                let work = app.question.take();
                if yes && let Some(work) = work {
                    work(app, shell.get_question_value().into());
                }
                app.window.invoke_focus_board();
            });
        });
        shell.on_undo(|| {
            with(|app| {
                app.window.global::<ui::Shell>().set_toast("".into());
                if let Some(undo) = app.undo.take() {
                    undo(app, ());
                }
            });
        });
        shell.on_toast_done(|| with(|app| drop(app.undo.take())));
        shell.on_page_changed(|| with(|app| app.page_changed()));
    }

    /// A page reads its data when it becomes visible.
    pub fn page_changed(&self) {
        let page = self.window.global::<ui::Shell>().get_page();
        self.lend_board();
        match page {
            ui::Page::Train => self.show_training(),
            ui::Page::Library => self.show_library(),
            ui::Page::Settings => {
                self.read_comfort();
                self.show_settings();
            }
            ui::Page::Friend => self.show_friend(),
            ui::Page::Screen => self.show_screen(),
            ui::Page::Lichess => self.show_lichess(),
            _ => {}
        }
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

/// The text on the clipboard of the system.
pub fn paste() -> Option<String> {
    let text = arboard::Clipboard::new().and_then(|mut board| board.get_text());
    text.ok().filter(|text| !text.trim().is_empty())
}

/// Puts a text on the clipboard of the system.
pub fn copy(text: &str) -> bool {
    arboard::Clipboard::new()
        .and_then(|mut board| board.set_text(text))
        .is_ok()
}
