//! A game with a friend on a different computer.
//!
//! The link crate decides about the game. The window shows its board, and
//! sends what the person does.

use std::cell::{Cell, RefCell};
use std::fs;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use crossbeam_channel::Sender;
use imperator_link::{
    Address, Board, Closed, Command, Config, Event, FirstColor, Friends, Identity, Invite, Key,
    Link, Network, Person, Purpose, SavedLink, Score, Settings, Start,
};
use imperator_match::{Event as Change, Saved, TimeControl};
use shakmaty::{ByColor, Color};
use slint::{ComponentHandle, ModelRc};

use crate::app::{App, copy, later, paste, with};
use crate::board_view::update;
use crate::table::{Place, Seat, Table};
use crate::words::{t, tf};
use crate::{log, secrets, setup, ui};

const FRIENDS: &str = "friends.json";
const LINK: &str = "friend.json";
/// The delays for a person who watches, as the page shows them.
const DELAYS: [u64; 4] = [0, 30, 120, 300];
/// A closed link still tells the result to a person who was away.
const FAREWELL: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct FriendView {
    live: RefCell<Option<Live>>,
    /// A higher number makes the events of an older link invalid.
    turn: Cell<u64>,
    identity: RefCell<Option<Identity>>,
    friends: RefCell<Friends>,
    saved: RefCell<Option<Box<SavedLink>>>,
}

struct Live {
    commands: Sender<Command>,
    host: bool,
    watches: bool,
    who: Option<Person>,
    address: Option<Address>,
    settings: Settings,
    /// The last state that the link gave.
    board: Option<Box<Board>>,
    /// The person leaves, and the board then closes.
    leaves: bool,
}

/// The clock of a game in a few words.
pub fn clock_name(control: Option<TimeControl>) -> String {
    match control {
        None => t("no clock"),
        Some(control) => {
            let start = control.start.as_secs();
            let increment = control.increment.as_secs();
            if start % 60 == 0 {
                format!("{}+{increment}", start / 60)
            } else {
                tf("{} seconds +{}", &[&start, &increment])
            }
        }
    }
}

/// The points of a match. The link counts them in half points.
fn points(half: u16) -> String {
    let whole = half / 2;
    match (half % 2, whole) {
        (0, _) => whole.to_string(),
        (_, 0) => "½".to_string(),
        _ => format!("{whole}½"),
    }
}

fn score_text(score: Score, host: bool, games: u8) -> String {
    let (mine, other) = if host {
        (score.host, score.guest)
    } else {
        (score.guest, score.host)
    };
    tf(
        "{} : {} after {} of {} games",
        &[&points(mine), &points(other), &score.games, &games],
    )
}

/// The settings of the host, in sentences for the guest.
fn terms(settings: &Settings) -> Vec<String> {
    let mut lines = vec![
        tf("Clock: {}", &[&clock_name(settings.control)]),
        match settings.first {
            FirstColor::Random => t("The color is random."),
            FirstColor::HostIsWhite => t("You play Black in the first game."),
            FirstColor::HostIsBlack => t("You play White in the first game."),
        },
    ];
    if settings.games > 1 {
        lines.push(tf("A match of {} games", &[&settings.games]));
    }
    if let Some(fen) = &settings.fen {
        lines.push(tf("The first position is {}", &[fen]));
    }
    if let Some(delay) = settings.watch {
        lines.push(tf(
            "Other people can watch, {} seconds later.",
            &[&delay.as_secs()],
        ));
    }
    lines
}

fn table_of(board: &Board, names: ByColor<Seat>) -> Result<Table, String> {
    let first = Saved {
        moves: Vec::new(),
        clocks: Vec::new(),
        ending: None,
        ..board.game.clone()
    };
    let start = imperator_match::Match::open(&first).map_err(|error| error.to_string())?;
    let mut table = Table::new(start.game().clone(), names, start.controls());
    table.place = Place::Friend;
    Ok(table)
}

impl App {
    pub fn connect_friend(&self) {
        let data = self.window.global::<ui::FriendData>();
        data.set_friends(ModelRc::from(self.lists.friends.clone()));
        data.set_chat(ModelRc::from(self.lists.chat.clone()));
        data.set_relay_only(self.prefs.borrow().relay_only);
        data.set_relay(self.prefs.borrow().relay.as_str().into());
        data.set_chat_on(self.prefs.borrow().chat);
        data.on_make(|| with(|app| app.host(None)));
        data.on_join(|| with(|app| app.join_text()));
        data.on_accept(|| with(|app| app.tell_friend(Command::Accept)));
        data.on_leave(|| with(|app| app.ask_to_leave_friend()));
        data.on_copy(|watch| {
            with(|app| {
                let data = app.window.global::<ui::FriendData>();
                let text = if watch {
                    data.get_watch_invite()
                } else {
                    data.get_invite()
                };
                app.toast(if copy(&text) {
                    t("The invite is on the clipboard.")
                } else {
                    t("The clipboard does not answer.")
                });
            });
        });
        data.on_resume(|| {
            with(|app| {
                let saved = app.friend.saved.borrow().clone();
                if let Some(saved) = saved {
                    let settings = saved.settings().clone();
                    app.open_link(Start::Continue(saved), false, settings);
                }
            });
        });
        data.on_forget(|| {
            with(|app| {
                let before = app.friend.saved.borrow().clone();
                app.forget_link();
                app.toast_undo(
                    t("The game is deleted. Your friend cannot continue it."),
                    move |app| app.remember_link(before),
                );
            });
        });
        data.on_relay_changed(|| {
            with(|app| {
                let data = app.window.global::<ui::FriendData>();
                let (only, relay) = (data.get_relay_only(), data.get_relay().trim().to_string());
                app.choose(|prefs| {
                    prefs.relay_only = only;
                    prefs.relay = relay;
                });
            });
        });
        data.on_keep_friend(|| with(|app| app.keep_friend()));
        data.on_friend(|index, action| with(|app| app.friend_action(index, &action)));
        data.on_say(|text| with(|app| app.tell_friend(Command::Chat(text.to_string()))));
        data.on_chat_changed(|| {
            with(|app| {
                let on = app.window.global::<ui::FriendData>().get_chat_on();
                app.choose(|prefs| prefs.chat = on);
                app.tell_friend(Command::ShowChat(on));
            });
        });
        data.on_to_game(|| with(|app| app.go(ui::Page::Play)));
        let friends = fs::read_to_string(self.file(FRIENDS)).unwrap_or_default();
        self.friend
            .friends
            .replace(serde_json::from_str(&friends).unwrap_or_default());
        let saved = fs::read_to_string(self.file(LINK)).unwrap_or_default();
        self.friend.saved.replace(serde_json::from_str(&saved).ok());
        self.show_friend();
    }

    /// Writes the page again.
    pub fn show_friend(&self) {
        let data = self.window.global::<ui::FriendData>();
        data.set_allowed(self.prefs.borrow().net_friend);
        let friends = self.friend.friends.borrow();
        let rows = friends.all().iter().map(|friend| ui::FriendRow {
            name: friend.name.as_str().into(),
            key: friend.key.to_string().into(),
        });
        update(&self.lists.friends, rows.collect());
        let saved = self.friend.saved.borrow();
        let name = saved.as_ref().map(|saved| self.friend_name(saved.peer()));
        data.set_saved(name.unwrap_or_default().into());
        let live = self.friend.live.borrow();
        let who = live.as_ref().and_then(|live| live.who.as_ref());
        data.set_known(who.is_some_and(|who| friends.find(who.key).is_some()));
        data.set_who(
            who.map_or_else(String::new, |who| self.friend_name(who))
                .into(),
        );
        data.set_host(live.as_ref().is_some_and(|live| live.host));
        data.set_watches(live.as_ref().is_some_and(|live| live.watches));
    }

    /// The own name for a friend wins, because the friend selects the other
    /// one.
    fn friend_name(&self, who: &Person) -> String {
        let friends = self.friend.friends.borrow();
        friends
            .find(who.key)
            .map(|friend| friend.name.clone())
            .or(Some(who.name.clone()))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| t("Friend"))
    }

    fn write_friends(&self) {
        if let Ok(text) = serde_json::to_string_pretty(&*self.friend.friends.borrow()) {
            self.disk.write(self.file(FRIENDS), text);
        }
        self.show_friend();
    }

    fn settings_of_page(&self) -> Settings {
        let data = self.window.global::<ui::FriendData>();
        let fen = data.get_fen().trim().to_string();
        let delay = usize::try_from(data.get_watch())
            .ok()
            .and_then(|place| DELAYS.get(place));
        Settings {
            control: setup::control(
                data.get_clock(),
                data.get_minutes() as u32,
                data.get_increment() as u32,
            ),
            first: match data.get_color() {
                0 => FirstColor::HostIsWhite,
                1 => FirstColor::HostIsBlack,
                _ => FirstColor::Random,
            },
            fen: Some(fen).filter(|fen| !fen.is_empty()),
            games: data.get_games().clamp(1.0, 99.0) as u8,
            watch: delay
                .filter(|delay| **delay > 0)
                .map(|delay| Duration::from_secs(*delay)),
        }
    }

    fn host(&self, friend: Option<Key>) {
        let settings = self.settings_of_page();
        if let Err(error) = settings.check() {
            return self.toast(tf("The invite is not possible: {}.", &[&t(error)]));
        }
        let start = Start::Host {
            settings: settings.clone(),
            friend,
        };
        self.open_link(start, true, settings);
    }

    fn join_text(&self) {
        let data = self.window.global::<ui::FriendData>();
        match data.get_paste().trim().parse::<Invite>() {
            Ok(invite) => {
                data.set_paste("".into());
                self.open_link(Start::Join(invite), false, Settings::default());
            }
            Err(error) => self.toast(tf("This does not work: {}.", &[&error])),
        }
    }

    /// Takes an invite from the clipboard.
    pub fn paste_invite(&self) -> bool {
        let invite = paste().filter(|text| text.trim().parse::<Invite>().is_ok());
        if let Some(text) = &invite {
            self.window
                .global::<ui::FriendData>()
                .set_paste(text.trim().into());
            self.go(ui::Page::Friend);
        }
        invite.is_some()
    }

    fn friend_action(&self, index: i32, action: &str) {
        let friend = {
            let friends = self.friend.friends.borrow();
            let place = usize::try_from(index).ok();
            place.and_then(|place| friends.all().get(place)).cloned()
        };
        let Some(friend) = friend else { return };
        let key = friend.key;
        match action {
            "invite" => self.host(Some(key)),
            "join" => {
                let address = friend.address.unwrap_or_else(|| Address::of(key));
                self.open_link(Start::Friend(address), false, Settings::default());
            }
            "name" => self.ask_text(
                &t("The name of this friend"),
                "",
                &friend.name,
                move |app, text| {
                    if !text.trim().is_empty() {
                        app.friend.friends.borrow_mut().name(key, &text);
                        app.write_friends();
                    }
                },
            ),
            "remove" => {
                let before = self.friend.friends.borrow().clone();
                self.friend.friends.borrow_mut().remove(key);
                self.write_friends();
                self.toast_undo(tf("{} is not in the list now.", &[&friend.name]), |app| {
                    app.friend.friends.replace(before);
                    app.write_friends();
                });
            }
            _ => {}
        }
    }

    fn keep_friend(&self) {
        let live = self.friend.live.borrow();
        let Some(live) = &*live else { return };
        let Some(who) = live.who.clone() else { return };
        let name = self.friend_name(&who);
        {
            let mut friends = self.friend.friends.borrow_mut();
            friends.name(who.key, &name);
            if let Some(address) = &live.address {
                friends.saw(address);
            }
        }
        self.write_friends();
        self.toast(tf("{} is in the list of your friends.", &[&name]));
    }

    /// Reads the identity in a thread, because the key store can ask the
    /// person. Then the link starts.
    fn open_link(&self, start: Start, host: bool, settings: Settings) {
        if !self.prefs.borrow().net_friend {
            return self.toast(t(
                "Games with a friend are off in the settings of the network.",
            ));
        }
        if self.friend_is_there() || self.lichess_is_there() || self.mirror_runs() {
            return self.toast(t("Complete the other game first."));
        }
        let turn = self.friend.turn.get() + 1;
        self.friend.turn.set(turn);
        self.stage(ui::Stage::Opens, "");
        let known = self.friend.identity.borrow().clone();
        if let Some(identity) = known {
            return self.start_link(turn, identity, start, host, settings);
        }
        thread::spawn(move || {
            let (identity, problem) = secrets::identity();
            later(move |app| {
                if let Some(problem) = problem {
                    log::say(format!("the key store does not operate: {problem}"));
                    app.toast(t(
                        "The key store of the system does not operate. Your friends will not know you after a restart.",
                    ));
                }
                app.friend.identity.replace(Some(identity.clone()));
                app.start_link(turn, identity, start, host, settings);
            });
        });
    }

    fn start_link(
        &self,
        turn: u64,
        identity: Identity,
        start: Start,
        host: bool,
        settings: Settings,
    ) {
        if turn != self.friend.turn.get() {
            return;
        }
        let watches = matches!(&start, Start::Join(invite) if invite.purpose() == Purpose::Watch);
        let who = match &start {
            Start::Continue(saved) => Some(saved.peer().clone()),
            _ => None,
        };
        let mut config = Config::new(identity, &self.name());
        config.relay_only = self.prefs.borrow().relay_only;
        config.network = network(&self.prefs.borrow().relay);
        let Link { commands, events } = match imperator_link::open(config, start) {
            Ok(link) => link,
            Err(error) => {
                self.stage(ui::Stage::Idle, "");
                return self.toast(tf("This does not work: {}.", &[&error]));
            }
        };
        let chat = self.prefs.borrow().chat;
        let _ = commands.send(Command::ShowChat(chat));
        self.friend.live.replace(Some(Live {
            commands,
            host,
            watches,
            who,
            address: None,
            settings,
            board: None,
            leaves: false,
        }));
        self.lists.chat.set_vec(Vec::new());
        thread::spawn(move || {
            for event in events {
                later(move |app| {
                    if turn == app.friend.turn.get() {
                        app.friend_event(event);
                    }
                });
            }
        });
        self.show_friend();
    }

    pub fn tell_friend(&self, command: Command) {
        if let Some(live) = &*self.friend.live.borrow() {
            let _ = live.commands.try_send(command);
        }
    }

    pub fn friend_is_there(&self) -> bool {
        self.friend.live.borrow().is_some()
    }

    fn stage(&self, stage: ui::Stage, status: &str) {
        let data = self.window.global::<ui::FriendData>();
        data.set_stage(stage);
        data.set_status(status.into());
        if stage == ui::Stage::Idle || stage == ui::Stage::Opens {
            data.set_invite("".into());
            data.set_watch_invite("".into());
        }
    }

    fn friend_event(self: &Rc<App>, event: Event) {
        match event {
            Event::Invite { play, watch } => {
                let data = self.window.global::<ui::FriendData>();
                let text = |invite: Option<Invite>| match invite {
                    Some(invite) => invite.to_string().into(),
                    None => slint::SharedString::new(),
                };
                let alone = play.is_none();
                data.set_invite(text(play));
                data.set_watch_invite(text(watch));
                let status = if alone {
                    t("Your friend now selects \"Join\" next to your name.")
                } else {
                    String::new()
                };
                self.stage(ui::Stage::Waits, &status);
            }
            Event::Arrived { who, settings } => self.friend_arrives(who, settings),
            Event::Address(address) => {
                self.friend.friends.borrow_mut().saw(&address);
                if let Some(live) = &mut *self.friend.live.borrow_mut() {
                    live.address = Some(address);
                }
                self.write_friends();
            }
            Event::Started { .. } => {
                if let Some(live) = &mut *self.friend.live.borrow_mut() {
                    live.board = None;
                }
                self.stage(ui::Stage::Plays, "");
                self.status("");
            }
            Event::Game(change) => {
                let now = self.now();
                if let Some(table) = self.friend_table().as_mut() {
                    table.hear(change, now);
                }
                if let Change::DrawDeclined(side) | Change::TakebackDeclined(side) = change
                    && self.friend_side() != Some(side)
                {
                    self.toast(t("The offer is declined."));
                }
            }
            Event::Board(board) => self.friend_board(board),
            Event::NextAsked { mine } => {
                let text = if mine {
                    t("You asked for the next game.")
                } else {
                    tf("{} asks for the next game.", &[&self.other_name()])
                };
                self.status(&text);
            }
            Event::Chat { mine, text } => {
                self.lists.chat.push(ui::ChatLine {
                    mine,
                    text: text.as_str().into(),
                });
                let side = self.window.global::<ui::SideData>();
                if !mine && side.get_tab() != 2 {
                    self.toast(format!("{}: {text}", self.other_name()));
                }
            }
            Event::Lost { wait } => {
                self.play.offline.set(true);
                if let Some(table) = self.friend_table().as_mut() {
                    table.play.pause(self.now());
                }
                let text = match wait {
                    Some(wait) => tf(
                        "The connection is lost, and the clocks stop. The link waits {} seconds.",
                        &[&wait.as_secs()],
                    ),
                    None => t("The connection is lost. The link waits for your friend."),
                };
                self.status(&text);
                self.show();
            }
            Event::Back => {
                self.play.offline.set(false);
                self.status("");
                self.show();
            }
            Event::Watchers(count) => {
                self.toast(match count {
                    1 => t("1 person watches."),
                    _ => tf("{} people watch.", &[&count]),
                });
            }
            Event::Save(saved) => {
                if let Ok(text) = serde_json::to_string(&saved) {
                    self.disk.write(self.file(LINK), text);
                }
            }
            Event::Notice(text) => {
                self.toast(sentence(&t(&text)));
                // A move that the link refused goes back.
                let board = match &*self.friend.live.borrow() {
                    Some(live) => live.board.clone(),
                    None => None,
                };
                if let Some(board) = board {
                    self.friend_board(board);
                }
            }
            Event::Closed(why) => self.friend_closed(why),
        }
    }

    fn friend_arrives(&self, who: Person, settings: Settings) {
        let (host, plays) = match &mut *self.friend.live.borrow_mut() {
            Some(live) => {
                live.who = Some(who);
                live.settings = settings.clone();
                (live.host, live.board.is_some())
            }
            None => return,
        };
        self.show_friend();
        if plays {
            return;
        }
        let data = self.window.global::<ui::FriendData>();
        data.set_terms(crate::library_view::model(
            terms(&settings).into_iter().map(Into::into).collect(),
        ));
        let status = if host {
            t("Your friend reads the settings of the game.")
        } else {
            t("Your friend wants to play with these settings:")
        };
        self.stage(ui::Stage::Reads, &status);
    }

    /// The table, if the game of the friend is on the board.
    fn friend_table(&self) -> FriendTable<'_> {
        FriendTable(self.table.borrow_mut())
    }

    fn friend_side(&self) -> Option<Color> {
        let live = self.friend.live.borrow();
        live.as_ref()?.board.as_ref()?.color
    }

    fn other_name(&self) -> String {
        let live = self.friend.live.borrow();
        let who = live.as_ref().and_then(|live| live.who.as_ref());
        who.map_or_else(|| t("Friend"), |who| self.friend_name(who))
    }

    fn friend_board(self: &Rc<App>, board: Box<Board>) {
        let other = self.other_name();
        let (new, score) = {
            let mut live = self.friend.live.borrow_mut();
            let Some(live) = &mut *live else { return };
            let new = live.board.is_none();
            live.board = Some(board.clone());
            let score = (live.settings.games > 1 && !live.watches)
                .then(|| score_text(board.score, live.host, live.settings.games));
            (new, score)
        };
        if new {
            let names = match board.color {
                Some(side) => {
                    let mut seats = ByColor::new_with(|_| Seat::Remote(other.clone()));
                    *seats.get_mut(side) = Seat::Person(self.name());
                    seats
                }
                None => ByColor {
                    white: Seat::Remote(t("White")),
                    black: Seat::Remote(t("Black")),
                },
            };
            match table_of(&board, names) {
                Ok(table) => {
                    self.play.offline.set(false);
                    self.window.global::<ui::SideData>().set_chat(true);
                    self.sit(table);
                    self.stage(ui::Stage::Plays, "");
                    self.go(ui::Page::Play);
                }
                Err(error) => return self.toast(error),
            }
        }
        self.window
            .global::<ui::GameData>()
            .set_score(score.unwrap_or_default().into());
        let now = self.now();
        let news = {
            let mut held = self.friend_table();
            let Some(table) = held.as_mut() else { return };
            let moves = table.play.game().moves().len();
            let over = table.play.ending().is_some();
            if let Err(error) = table.sync(&board.game, board.runs.is_some(), now) {
                log::say(format!("a game with a friend has a fault: {error}"));
            }
            let longer = table.play.game().moves().len() > moves;
            (longer, !over && table.play.ending().is_some())
        };
        self.mirrored(news.0, news.1);
    }

    fn friend_closed(self: &Rc<App>, why: Closed) {
        let Some(live) = self.friend.live.take() else {
            return;
        };
        // The thread of the link ends when nobody holds the sender.
        let commands = live.commands;
        thread::spawn(move || {
            thread::sleep(FAREWELL);
            drop(commands);
        });
        self.play.offline.set(false);
        self.status("");
        self.stage(ui::Stage::Idle, "");
        self.window.global::<ui::SideData>().set_chat(false);
        let runs = self
            .friend_table()
            .as_mut()
            .is_some_and(|table| !table.over());
        // A game that a problem stopped can continue after a restart.
        if matches!(why, Closed::Network(_)) && live.board.is_some() && runs {
            let saved = fs::read_to_string(self.file(LINK)).unwrap_or_default();
            self.friend.saved.replace(serde_json::from_str(&saved).ok());
        } else {
            self.forget_link();
        }
        let text = sentence(&t(&why.to_string()));
        if live.leaves {
            self.leave_game();
        } else if runs {
            // The game has no result. The person can still look at it.
            if let Some(table) = self.friend_table().as_mut() {
                table.stop();
            }
            self.status(&text);
        } else {
            self.toast(text);
        }
        self.show_friend();
        self.show();
    }

    fn remember_link(&self, saved: Option<Box<SavedLink>>) {
        let text = saved.as_ref().map(serde_json::to_string);
        if let Some(Ok(text)) = text {
            self.disk.write(self.file(LINK), text);
            self.friend.saved.replace(saved);
            self.show_friend();
        }
    }

    fn forget_link(&self) {
        self.friend.saved.replace(None);
        self.disk.remove(self.file(LINK));
        self.show_friend();
    }

    /// Leaves the link, with a question if a game runs.
    pub fn ask_to_leave_friend(&self) {
        let (runs, waits) = {
            let runs = self
                .friend_table()
                .as_mut()
                .is_some_and(|table| !table.over());
            let live = self.friend.live.borrow();
            let watches = live.as_ref().is_some_and(|live| live.watches);
            (runs && !watches, live.is_none())
        };
        if waits {
            // The link is not open yet.
            self.friend.turn.set(self.friend.turn.get() + 1);
            return self.stage(ui::Stage::Idle, "");
        }
        if runs {
            self.ask(
                &t("Leave this game?"),
                &t("The game is not complete, so you lose it."),
                &t("Leave the game"),
                |app| app.leave_friend(),
            );
        } else {
            self.leave_friend();
        }
    }

    fn leave_friend(&self) {
        if let Some(live) = &mut *self.friend.live.borrow_mut() {
            live.leaves = true;
        }
        self.tell_friend(Command::Leave);
    }
}

struct FriendTable<'a>(std::cell::RefMut<'a, Option<Table>>);

impl FriendTable<'_> {
    fn as_mut(&mut self) -> Option<&mut Table> {
        let table = self.0.as_mut();
        table.filter(|table| table.place == Place::Friend)
    }
}

/// A clause of the link crate as a sentence.
pub fn sentence(text: &str) -> String {
    let mut letters = text.trim_end_matches('.').chars();
    match letters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// Two windows on one computer test a game with no relay.
fn network(relay: &str) -> Network {
    #[cfg(debug_assertions)]
    if std::env::var_os("IMPERATOR_LOCAL").is_some() {
        return Network::Local;
    }
    if relay.is_empty() {
        Network::Public
    } else {
        Network::Relay(relay.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_half_points() {
        assert_eq!([0, 1, 2, 3].map(points), ["0", "½", "1", "1½"]);
        let score = Score {
            host: 3,
            guest: 1,
            games: 2,
        };
        assert!(score_text(score, true, 4).starts_with("1½ : ½"));
        assert!(score_text(score, false, 4).starts_with("½ : 1½"));
    }

    #[test]
    fn the_guest_reads_the_own_color() {
        let settings = Settings {
            control: Some("300+3".parse().unwrap()),
            first: FirstColor::HostIsWhite,
            games: 2,
            ..Settings::default()
        };
        let lines = terms(&settings);
        assert_eq!(lines[0], "Clock: 5+3");
        assert!(lines[1].contains("Black"));
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn a_clause_becomes_a_sentence() {
        assert_eq!(sentence("the chat is off"), "The chat is off.");
        assert_eq!(sentence(""), "");
    }
}
