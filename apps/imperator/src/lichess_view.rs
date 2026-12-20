//! The bot account on Lichess: the token, the challenges, and its games.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use imperator_export::Sound;
use imperator_lichess::{
    Account, Board, Bot as Link, Challenge, Check, Closed, Command, Config, Event, Filter, Offer,
    OnlineBot, Refusal, Site, SystemStore, Token, TokenStore,
};
use imperator_match::{Action, Event as Change, Match, TimeControl};
use shakmaty::{ByColor, Color};
use slint::{ComponentHandle, ModelRc};

use crate::app::{App, copy, later, with};
use crate::board_view::update;
use crate::friend_view::sentence;
use crate::mind::Answer;
use crate::opponents_view;
use crate::prefs::Prefs;
use crate::table::{Bot, Place, Seat, Table, now_unix};
use crate::words::{mark, t, tf};
use crate::{log, system, ui};

/// The lines about challenges that the page keeps.
const LINES: usize = 40;
const BOTS: u16 = 60;
/// The time controls that the bot offers, in minutes and seconds.
const CLOCKS: [(u64, u64); 5] = [(1, 0), (3, 2), (5, 3), (10, 5), (30, 20)];

/// The bot that is online.
struct Live {
    link: Link,
    /// Lichess accepted the account.
    ready: bool,
    /// The last value that the link got for new challenges.
    open: bool,
    /// The bot stops after this game.
    last: bool,
    board: Option<Box<Board>>,
}

pub struct LichessView {
    store: Arc<dyn TokenStore>,
    token: RefCell<Option<Token>>,
    account: RefCell<Option<Account>>,
    live: RefCell<Option<Live>>,
    bots: RefCell<Vec<OnlineBot>>,
    lines: RefCell<VecDeque<String>>,
}

impl Default for LichessView {
    fn default() -> LichessView {
        LichessView {
            store: store(),
            token: RefCell::default(),
            account: RefCell::default(),
            live: RefCell::default(),
            bots: RefCell::default(),
            lines: RefCell::default(),
        }
    }
}

/// A test uses a server on this computer, and it must not touch the key store.
#[cfg(debug_assertions)]
fn test_port() -> Option<u16> {
    std::env::var("IMPERATOR_LICHESS").ok()?.parse().ok()
}

#[cfg(not(debug_assertions))]
fn test_port() -> Option<u16> {
    None
}

pub fn site() -> Site {
    test_port().map_or_else(Site::default, Site::local)
}

fn store() -> Arc<dyn TokenStore> {
    match test_port() {
        Some(_) => Arc::new(imperator_lichess::MemoryStore::default()),
        None => Arc::new(SystemStore::default()),
    }
}

impl App {
    pub fn connect_lichess(&self) {
        let data = self.window.global::<ui::LichessData>();
        data.set_bots(ModelRc::from(self.lists.bots.clone()));
        data.set_lines(ModelRc::from(self.lists.lines.clone()));
        data.set_opponents(ModelRc::from(self.lists.faces.clone()));
        data.on_token_page(|| system::open_page(imperator_lichess::TOKEN_PAGE));
        data.on_connect(|| with(|app| app.connect_account()));
        data.on_upgrade(|| with(|app| app.ask_to_upgrade()));
        data.on_disconnect(|| with(|app| app.ask_to_disconnect()));
        data.on_profile(|| {
            with(|app| {
                app.toast(if copy(imperator_lichess::PROFILE) {
                    t("The text is on the clipboard. Put it into the profile of the account.")
                } else {
                    t("The clipboard does not answer.")
                });
            });
        });
        data.on_start(|| with(|app| app.start_lichess_bot()));
        data.on_stop(|| with(|app| app.ask_to_stop_lichess()));
        data.on_stop_after(|| with(|app| app.stop_after_game()));
        data.on_changed(|| with(|app| app.lichess_choices()));
        data.on_opponent(|place| with(|app| app.lichess_opponent(place)));
        data.on_find(|| with(|app| app.find_bots()));
        data.on_challenge(|place| with(|app| app.challenge(place as usize)));
        data.on_to_game(|| with(|app| app.go(ui::Page::Play)));
        let prefs = self.prefs.borrow();
        data.set_level(prefs.li_level.into());
        data.set_rated(prefs.li_rated);
        data.set_people(prefs.li_people);
        data.set_other_bots(prefs.li_bots);
        data.set_chess960(prefs.li_960);
        data.set_only_ratings(prefs.li_ratings);
        data.set_lowest(prefs.li_lowest.into());
        data.set_highest(prefs.li_highest.into());
        data.set_fastest(prefs.li_fastest as f32);
        data.set_slowest(prefs.li_slowest as f32);
    }

    /// Writes the page again. The first time it reads the key store, but only
    /// if the person connected an account before.
    pub fn show_lichess(&self) {
        let allowed = self.prefs.borrow().net_lichess;
        let known = !self.prefs.borrow().li_account.is_empty();
        let data = self.window.global::<ui::LichessData>();
        data.set_allowed(allowed);
        self.show_lichess_opponents();
        self.show_account();
        if allowed
            && known
            && self.lichess_view.token.borrow().is_none()
            && data.get_stage() != ui::BotStage::Busy
        {
            data.set_stage(ui::BotStage::Busy);
            let store = self.lichess_view.store.clone();
            let site = self.lichess.clone();
            thread::spawn(move || {
                let token = store.load();
                let answer = match token {
                    Ok(Some(token)) => {
                        let check = imperator_lichess::check(&site, &token);
                        check.map(|check| Some((token, check)))
                    }
                    Ok(None) => Ok(None),
                    Err(error) => Err(error),
                };
                later(move |app| match answer {
                    Ok(Some((token, check))) => app.account_is_there(token, check),
                    Ok(None) => {
                        app.choose(|prefs| prefs.li_account.clear());
                        app.show_account();
                    }
                    Err(error) => app.account_fails(&error.to_string()),
                });
            });
        }
    }

    fn show_account(&self) {
        let data = self.window.global::<ui::LichessData>();
        let account = self.lichess_view.account.borrow();
        let live = self.lichess_view.live.borrow();
        data.set_stage(match (&*account, &*live) {
            (_, Some(live)) if live.board.is_some() => ui::BotStage::Plays,
            (_, Some(_)) => ui::BotStage::Waits,
            (Some(account), None) if account.bot => ui::BotStage::Ready,
            (Some(_), None) => ui::BotStage::Person,
            (None, None) => ui::BotStage::Nobody,
        });
        data.set_last(live.as_ref().is_some_and(|live| live.last));
        if let Some(account) = &*account {
            data.set_account(account.name.as_str().into());
            data.set_games(account.games as f32);
        }
        let status = match &*live {
            Some(live) if !live.ready => t("The program connects to Lichess."),
            Some(Live {
                board: Some(board), ..
            }) => tf("The bot plays against {}.", &[&rival(board)]),
            Some(live) if live.open => t("The bot waits for a challenge."),
            Some(_) => {
                t("Your own game is on the board. The bot accepts no challenge until it is over.")
            }
            None => String::new(),
        };
        data.set_status(status.into());
    }

    fn account_is_there(&self, token: Token, check: Check) {
        let name = check.account.name.clone();
        self.choose(|prefs| prefs.li_account = name);
        self.lichess_view.token.replace(Some(token));
        self.lichess_view.account.replace(Some(check.account));
        let data = self.window.global::<ui::LichessData>();
        data.set_extra(check.extra.join(", ").into());
        self.show_account();
    }

    fn account_fails(&self, error: &str) {
        self.show_account();
        self.toast(sentence(&t(error)));
    }

    /// Takes the token that the person pasted.
    fn connect_account(&self) {
        let data = self.window.global::<ui::LichessData>();
        let token = match Token::new(&data.get_token()) {
            Ok(token) => token,
            Err(error) => return self.account_fails(&error.to_string()),
        };
        data.set_token("".into());
        data.set_stage(ui::BotStage::Busy);
        let site = self.lichess.clone();
        let store = self.lichess_view.store.clone();
        thread::spawn(move || {
            let answer = imperator_lichess::check(&site, &token);
            let kept = match &answer {
                Ok(_) => store.save(&token),
                Err(_) => Ok(()),
            };
            later(move |app| {
                if let Err(error) = kept {
                    log::say(format!("the token does not stay: {error}"));
                    app.toast(t(
                        "The key store of the system does not operate. You must give the token again after a restart.",
                    ));
                }
                match answer {
                    Ok(check) => app.account_is_there(token, check),
                    Err(error) => app.account_fails(&error.to_string()),
                }
            });
        });
    }

    fn ask_to_upgrade(&self) {
        self.ask_text(
            &t("Make this account a bot account?"),
            &t("Nobody can undo this. The account then plays only as a bot, and everybody can see it. Write the name of the account to confirm."),
            "",
            |app, name| {
                let Some(token) = app.lichess_view.token.borrow().clone() else {
                    return;
                };
                let data = app.window.global::<ui::LichessData>();
                data.set_stage(ui::BotStage::Busy);
                let site = app.lichess.clone();
                thread::spawn(move || {
                    let answer = imperator_lichess::upgrade(&site, &token, &name);
                    later(move |app| match answer {
                        Ok(account) => {
                            app.lichess_view.account.replace(Some(account));
                            app.show_account();
                        }
                        Err(error) => app.account_fails(&error.to_string()),
                    });
                });
            },
        );
    }

    fn ask_to_disconnect(&self) {
        self.ask(
            &t("Remove the token?"),
            &t("This computer then forgets the account. The token stays valid on Lichess until you delete it there."),
            &t("Remove"),
            |app| {
                let store = app.lichess_view.store.clone();
                thread::spawn(move || {
                    if let Err(error) = store.remove() {
                        later(move |app| app.toast(error.to_string()));
                    }
                });
                app.choose(|prefs| prefs.li_account.clear());
                app.lichess_view.token.replace(None);
                app.lichess_view.account.replace(None);
                app.show_account();
            },
        );
    }

    // The choices.

    fn lichess_choices(&self) {
        let data = self.window.global::<ui::LichessData>();
        self.choose(|prefs| {
            prefs.li_level = data.get_level() as u16;
            prefs.li_rated = data.get_rated();
            prefs.li_people = data.get_people();
            prefs.li_bots = data.get_other_bots();
            prefs.li_960 = data.get_chess960();
            prefs.li_ratings = data.get_only_ratings();
            prefs.li_lowest = data.get_lowest() as u16;
            prefs.li_highest = data.get_highest() as u16;
            prefs.li_fastest = data.get_fastest() as u32;
            prefs.li_slowest = data.get_slowest() as u32;
        });
        let filter = filter(&self.prefs.borrow());
        self.tell_lichess(Command::Filter(filter));
    }

    fn lichess_opponent(&self, place: i32) {
        let roster = self.roster.borrow();
        let one = usize::try_from(place).ok();
        let key = one.and_then(|place| roster.list().get(place));
        let key = key.map(|one| one.key.clone()).unwrap_or_default();
        drop(roster);
        self.choose(|prefs| prefs.li_opponent = key);
        self.show_lichess_opponents();
    }

    fn show_lichess_opponents(&self) {
        let key = self.prefs.borrow().li_opponent.clone();
        let roster = self.roster.borrow();
        let rows = roster.list().iter().map(|one| ui::ThemeRow {
            name: one.opponent.name.as_str().into(),
            on: one.key == key,
        });
        update(&self.lists.faces, rows.collect());
        let data = self.window.global::<ui::LichessData>();
        data.set_plain(roster.find(&key).is_none());
    }

    /// The bot that sits at the board for the account.
    fn lichess_seat(&self) -> Seat {
        let prefs = self.prefs.borrow();
        let roster = self.roster.borrow();
        let place = roster.place(&prefs.li_opponent);
        let mut bot = match place {
            Some(place) => opponents_view::bot(&roster.list()[place], true),
            None => Bot {
                name: String::new(),
                elo: prefs.li_level,
                key: String::new(),
                human_time: true,
                slow: 1.0,
            },
        };
        let account = self.lichess_view.account.borrow();
        bot.name = account
            .as_ref()
            .map_or_else(|| "Imperator".to_string(), |account| account.name.clone());
        Seat::Bot(bot)
    }

    // The bot online.

    pub fn lichess_is_there(&self) -> bool {
        self.lichess_view.live.borrow().is_some()
    }

    pub fn tell_lichess(&self, command: Command) {
        if let Some(live) = &*self.lichess_view.live.borrow() {
            let _ = live.link.commands.try_send(command);
        }
    }

    /// A person can play a game while the bot is online. The bot then accepts
    /// no challenge, because there is one board.
    pub fn open_lichess(&self) {
        let free = match &*self.table.borrow() {
            Some(table) => table.over() || table.place == Place::Lichess,
            None => true,
        };
        let changed = match &mut *self.lichess_view.live.borrow_mut() {
            Some(live) if live.open != free => {
                live.open = free;
                true
            }
            _ => false,
        };
        if changed {
            self.tell_lichess(Command::Open(free));
            self.show_account();
        }
    }

    fn start_lichess_bot(&self) {
        if !self.prefs.borrow().net_lichess || self.lichess_is_there() {
            return;
        }
        if !self.play.ready.get() {
            return self.toast(t("The bots need the models."));
        }
        if self.friend_is_there() {
            return self.toast(t("Complete the other game first."));
        }
        let Some(token) = self.lichess_view.token.borrow().clone() else {
            return;
        };
        let config = Config {
            site: self.lichess.clone(),
            filter: filter(&self.prefs.borrow()),
            // The board must be free first.
            open: false,
        };
        let link = match imperator_lichess::start(config, &token) {
            Ok(link) => link,
            Err(error) => return self.toast(error.to_string()),
        };
        let events = link.events.clone();
        self.lichess_view.live.replace(Some(Live {
            link,
            ready: false,
            open: false,
            last: false,
            board: None,
        }));
        thread::spawn(move || {
            for event in events {
                let end = matches!(event, Event::Closed(_));
                later(move |app| app.lichess_event(event));
                if end {
                    return;
                }
            }
        });
        self.open_lichess();
        self.show_account();
    }

    /// Stops the bot, with a question if a game runs.
    pub fn ask_to_stop_lichess(&self) {
        let runs = match &*self.lichess_view.live.borrow() {
            Some(live) => live.board.is_some(),
            None => return,
        };
        if runs {
            self.ask(
                &t("Stop the bot now?"),
                &t("The game continues on Lichess, and its clock also. The bot finds the game again if you start it in time."),
                &t("Stop now"),
                |app| app.tell_lichess(Command::Stop),
            );
        } else {
            self.tell_lichess(Command::Stop);
        }
    }

    fn stop_after_game(&self) {
        if let Some(live) = &mut *self.lichess_view.live.borrow_mut() {
            live.last = true;
        }
        self.tell_lichess(Command::StopAfterGame);
        self.show_account();
    }

    /// Writes a line into the list of the page, with the newest one first.
    fn lichess_line(&self, text: String) {
        let (_, time) = system::local(now_unix());
        let mut lines = self.lichess_view.lines.borrow_mut();
        lines.push_front(format!("{}  {text}", time.get(..5).unwrap_or(&time)));
        lines.truncate(LINES);
        let rows = lines.iter().map(|line| line.as_str().into());
        update(&self.lists.lines, rows.collect());
    }

    fn lichess_event(self: &Rc<App>, event: Event) {
        match event {
            Event::Ready(account) => {
                self.lichess_view.account.replace(Some(account));
                if let Some(live) = &mut *self.lichess_view.live.borrow_mut() {
                    live.ready = true;
                }
                self.show_account();
            }
            Event::Invited { challenge, refusal } => {
                self.lichess_line(invitation(&challenge, refusal));
            }
            Event::ChallengeEnded(text) => self.lichess_line(sentence(&t(&text))),
            Event::Board(board) => self.lichess_board(board),
            Event::Game(change) => self.lichess_change(change),
            Event::Away(Some(Duration::ZERO)) => self.tell_lichess(Command::ClaimWin),
            Event::Away(Some(time)) => self.status(&tf(
                "The other player left. The bot waits {} seconds.",
                &[&time.as_secs()],
            )),
            Event::Away(None) => self.status(""),
            Event::Over(over) => self.lichess_over(over.ending.is_some(), &over.status),
            Event::Lost(time) => {
                let text = tf(
                    "The connection is lost. The next try is in {} seconds.",
                    &[&time.as_secs()],
                );
                self.lichess_line(text.clone());
                self.lichess_status(&text);
            }
            Event::Back => {
                self.lichess_line(t("The connection is back."));
                self.lichess_status("");
            }
            Event::Paused(time) => self.lichess_line(tf(
                "Lichess asks for a pause of {} seconds.",
                &[&time.as_secs()],
            )),
            Event::Notice(text) => {
                let text = sentence(&t(&text));
                self.lichess_line(text.clone());
                self.toast(text);
            }
            Event::Closed(why) => self.lichess_closed(why),
        }
    }

    /// A line next to the board, if the game of the bot is there.
    fn lichess_status(&self, text: &str) {
        let here = match &*self.table.borrow() {
            Some(table) => table.place == Place::Lichess,
            None => false,
        };
        if here {
            self.status(text);
        }
    }

    /// The bot answers the offers of the other player.
    fn lichess_change(&self, change: Change) {
        let now = self.now();
        let answer = match &mut *self.table.borrow_mut() {
            Some(table) if table.place == Place::Lichess => {
                table.hear(change, now);
                match change {
                    Change::DrawOffered(side) if table.seats.get(side).bot().is_none() => {
                        Some(Action::AnswerDraw(table.accepts_draw(!side)))
                    }
                    Change::TakebackAsked(side) if table.seats.get(side).bot().is_none() => {
                        Some(Action::AnswerTakeback(false))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(action) = answer {
            self.tell_lichess(Command::Act(action));
        }
    }

    fn lichess_board(&self, board: Box<Board>) {
        let before = match &mut *self.lichess_view.live.borrow_mut() {
            Some(live) => live.board.replace(board.clone()),
            None => return,
        };
        let new = before.is_none_or(|before| before.id != board.id);
        if new {
            if let Err(error) = self.sit_on_lichess(&board) {
                log::say(format!("a game on Lichess has a fault: {error}"));
                return self.toast(error);
            }
            self.show_account();
        }
        let now = self.now();
        let longer = match &mut *self.table.borrow_mut() {
            Some(table) if table.place == Place::Lichess => {
                let moves = table.play.game().moves().len();
                // The own move is on its way. The board without it is old.
                if !board.your_turn && board.game.moves.len() < moves {
                    return;
                }
                if let Err(error) = table.sync(&board.game, board.runs, now) {
                    log::say(format!("a game on Lichess has a fault: {error}"));
                }
                table.play.game().moves().len() > moves
            }
            _ => return,
        };
        // Lichess tells the end in a different event.
        self.mirrored(longer, false);
        if board.your_turn {
            self.play_on();
        }
    }

    fn sit_on_lichess(&self, board: &Board) -> Result<(), String> {
        let play = Match::open(&board.game).map_err(|error| error.to_string())?;
        let start = play.game().at(0);
        let mut seats = ByColor::new_with(|_| Seat::Remote(board.rival.name.clone()));
        *seats.get_mut(board.color) = self.lichess_seat();
        let mut table = Table::new(start, seats, play.controls());
        table.place = Place::Lichess;
        table.site = Some(format!("https://lichess.org/{}", board.id));
        self.sit(table);
        let kind = if board.rated {
            t("A rated game on Lichess")
        } else {
            t("A casual game on Lichess")
        };
        let data = self.window.global::<ui::GameData>();
        data.set_score(kind.into());
        // Only a person who looks at this page wants to see the board now.
        if self.window.global::<ui::Shell>().get_page() == ui::Page::Lichess {
            self.go(ui::Page::Play);
        }
        self.lichess_line(tf("A game against {} starts.", &[&rival(board)]));
        Ok(())
    }

    /// The rules of this program end a game after a third repetition. Lichess
    /// continues until a player claims the draw, so the bot must also move.
    fn play_on(&self) {
        let question = match &*self.table.borrow() {
            Some(table) if table.over() => table.question_of_turn(self.now()),
            _ => None,
        };
        let Some(question) = question else { return };
        let turn = self.play.turn.get();
        self.mind.think(question, move |answer| {
            later(move |app| {
                if turn != app.play.turn.get() {
                    return;
                }
                match answer {
                    Ok(Answer::Thought(thought)) => {
                        app.tell_lichess(Command::Act(Action::Play(thought.play)));
                    }
                    Ok(_) => {}
                    Err(error) => app.toast(error),
                }
            });
        });
    }

    fn lichess_over(&self, result: bool, status: &str) {
        if let Some(live) = &mut *self.lichess_view.live.borrow_mut() {
            live.board = None;
        }
        self.status("");
        let here = match &mut *self.table.borrow_mut() {
            Some(table) if table.place == Place::Lichess => {
                if !result {
                    table.stop();
                }
                true
            }
            _ => false,
        };
        if here && result {
            self.mirrored(false, true);
        } else if here {
            self.sound(Sound::End);
            self.status(&t("The game ended with no result."));
            self.show();
        }
        self.lichess_line(if result {
            t("The game is over.")
        } else {
            tf("The game ended with no result: {}.", &[&status])
        });
        self.open_lichess();
        self.show_account();
    }

    fn lichess_closed(&self, why: Closed) {
        self.lichess_view.live.replace(None);
        let here = match &mut *self.table.borrow_mut() {
            Some(table) if table.place == Place::Lichess && !table.over() => {
                table.stop();
                true
            }
            _ => false,
        };
        let text = match why {
            Closed::Stopped => t("The bot is offline."),
            Closed::AfterGame => t("The game is over, and the bot is offline."),
            Closed::Refused => t("Lichess does not accept the token. Make a new one."),
            Closed::NotBot => t("This account is not a bot account."),
            Closed::Fault => t("The connection to Lichess ended with a fault."),
        };
        if here {
            self.mind.forget();
            self.status(&text);
            self.show();
        }
        if why == Closed::Refused {
            self.lichess_view.token.replace(None);
            self.lichess_view.account.replace(None);
            self.choose(|prefs| prefs.li_account.clear());
        }
        self.lichess_line(text.clone());
        self.toast(text);
        self.show_account();
    }

    // The challenges of the bot.

    fn find_bots(&self) {
        let data = self.window.global::<ui::LichessData>();
        data.set_searches(true);
        let site = self.lichess.clone();
        thread::spawn(move || {
            let answer = imperator_lichess::online_bots(&site, BOTS);
            later(move |app| {
                let data = app.window.global::<ui::LichessData>();
                data.set_searches(false);
                match answer {
                    Ok(bots) => {
                        let own = app.prefs.borrow().li_account.clone();
                        let other = |bot: &OnlineBot| !bot.name().eq_ignore_ascii_case(&own);
                        let bots: Vec<_> = bots.into_iter().filter(other).collect();
                        app.lists.bots.set_vec(
                            bots.iter()
                                .map(|bot| ui::BotRow {
                                    name: bot.name().into(),
                                    ratings: ratings(bot).into(),
                                })
                                .collect::<Vec<_>>(),
                        );
                        app.lichess_view.bots.replace(bots);
                    }
                    Err(error) => app.toast(error.to_string()),
                }
            });
        });
    }

    fn challenge(&self, place: usize) {
        let Some(to) = self.lichess_view.bots.borrow().get(place).cloned() else {
            return;
        };
        let data = self.window.global::<ui::LichessData>();
        let clock = usize::try_from(data.get_clock()).unwrap_or_default();
        let (minutes, seconds) = CLOCKS[clock.min(CLOCKS.len() - 1)];
        let free = match &*self.lichess_view.live.borrow() {
            Some(live) => live.ready && live.open && live.board.is_none(),
            None => false,
        };
        if !free {
            return self.toast(t("The bot must be online, and it must have no game."));
        }
        self.lichess_line(tf("The bot challenges {}.", &[&to.name()]));
        self.tell_lichess(Command::Challenge(Offer {
            to,
            control: TimeControl {
                start: Duration::from_secs(minutes * 60),
                increment: Duration::from_secs(seconds),
            },
            rated: self.prefs.borrow().li_rated,
            color: None::<Color>,
        }));
    }

    /// The person switched the network for Lichess off.
    pub fn lichess_permission(&self) {
        if !self.prefs.borrow().net_lichess {
            self.tell_lichess(Command::Stop);
        }
    }
}

fn filter(prefs: &Prefs) -> Filter {
    let minutes = |one: u32| Duration::from_secs(u64::from(one) * 60);
    let fast = prefs.li_fastest.min(prefs.li_slowest);
    let slow = prefs.li_fastest.max(prefs.li_slowest);
    let low = prefs.li_lowest.min(prefs.li_highest);
    let high = prefs.li_lowest.max(prefs.li_highest);
    Filter {
        rated: prefs.li_rated,
        people: prefs.li_people,
        bots: prefs.li_bots,
        ratings: prefs.li_ratings.then_some(low..=high),
        start: minutes(fast)..=minutes(slow),
        chess960: prefs.li_960,
        ..Filter::default()
    }
}

fn rival(board: &Board) -> String {
    match board.rival.rating {
        Some(rating) => format!("{} ({rating})", board.rival.name),
        None => board.rival.name.clone(),
    }
}

/// The ratings of a bot, with the fast games first.
fn ratings(bot: &OnlineBot) -> String {
    let speeds = [
        ("bullet", mark("Bullet")),
        ("blitz", mark("Blitz")),
        ("rapid", mark("Rapid")),
    ];
    let texts = speeds.iter().filter_map(|(id, name)| {
        let rating = bot.rating(id)?;
        Some(format!("{} {rating}", t(name)))
    });
    texts.collect::<Vec<_>>().join(", ")
}

fn invitation(challenge: &Challenge, refusal: Option<Refusal>) -> String {
    let from = match challenge.from.rating {
        Some(rating) => format!("{} ({rating})", challenge.from.name),
        None => challenge.from.name.clone(),
    };
    let control = challenge
        .control
        .map_or_else(|| t("no clock"), |control| control.to_string());
    let Some(refusal) = refusal else {
        return tf("The bot accepts {}, {}.", &[&from, &control]);
    };
    let reason = match refusal {
        Refusal::Busy => mark("the bot has no time for it"),
        Refusal::Rated => mark("the game is rated"),
        Refusal::Variant => mark("the game has different rules"),
        Refusal::Control => mark("the clock is not possible"),
        Refusal::TooFast => mark("the game is too fast"),
        Refusal::TooSlow => mark("the game is too slow"),
        Refusal::OnlyPeople => mark("the other player is a bot"),
        Refusal::OnlyBots => mark("the other player is a person"),
        Refusal::Rating => mark("the rating is outside your limits"),
    };
    tf(
        "The bot refuses {}, {}: {}.",
        &[&from, &control, &t(reason)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_accepts_casual_games_only() {
        let prefs = Prefs::default();
        let filter = filter(&prefs);
        assert!(!filter.rated && filter.people && filter.bots && !filter.chess960);
        assert_eq!(filter.ratings, None);
    }

    #[test]
    fn limits_in_the_wrong_order_still_operate() {
        let prefs = Prefs {
            li_ratings: true,
            li_lowest: 2000,
            li_highest: 1000,
            li_fastest: 30,
            li_slowest: 3,
            ..Prefs::default()
        };
        let filter = filter(&prefs);
        assert_eq!(filter.ratings, Some(1000..=2000));
        let minutes = |one: u64| Duration::from_secs(one * 60);
        assert_eq!(filter.start, minutes(3)..=minutes(30));
    }
}
