//! One link with no network. It reads messages and commands, and gives
//! messages and events. The caller gives the time, so a test needs no wait.

mod guest;
mod host;
mod saved;

pub(crate) use host::HostSecrets;
pub use saved::SavedLink;

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use imperator_match::{Action, Event as Change, Saved};
use shakmaty::{CastlingMode, Color};

use crate::invite::Ticket;
use crate::people::{Key, NAME_LIMIT, Person, clean};
use crate::table::{Score, Step, Table};
use crate::wire::{Act, Bye, CHAT_LIMIT, Entry, Message, Party, Secret, Settings};

/// A connection. The network part gives the numbers.
pub(crate) type Conn = u64;

/// The other program shows with this interval that it is there.
const PING: Duration = Duration::from_secs(1);
/// After this time with no message, the connection is lost.
const SILENCE: Duration = Duration::from_secs(6);
/// The clocks wait this long for a person who is away.
pub const AWAY_LIMIT: Duration = Duration::from_secs(60);
/// A person can be away this many times in one game.
pub const AWAY_TIMES: u8 = 2;
/// Between two games, the link waits longer.
const BETWEEN_GAMES: Duration = Duration::from_secs(300);
/// The network can use this much time for each move.
const DELAY: Duration = Duration::from_secs(1);
/// After a lost connection, the two programs do not know the same time.
const SLACK: Duration = Duration::from_secs(7);
/// The largest sum of the differences that a program permits.
const DISPUTE: Duration = Duration::from_secs(15);
/// Each move takes this much from the sum, so a long match with a slow
/// network does not stop.
const FORGIVE: Duration = Duration::from_millis(250);
/// A closed link tells the reason to a program that comes back.
const FAREWELL: Duration = Duration::from_secs(120);
/// A longer record is not a match of chess games.
const LOG_LIMIT: usize = 20_000;
/// A program asks for lost messages at most once in this time.
const AGAIN: Duration = Duration::from_millis(200);
/// The most messages in one answer to [`Message::Again`].
const BATCH: usize = 200;
/// Chat texts for each ten seconds.
const CHATS: usize = 10;

/// What the window asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The guest agrees to the settings, and the game starts.
    Accept,
    Act(Action),
    /// Asks for the next game with the other color, or agrees to it.
    NextGame,
    Chat(String),
    /// Turns the chat on or off. Off also hides the texts of the friend.
    ShowChat(bool),
    /// Leaves the link. A game that has no result is lost.
    ///
    /// To continue later, drop the [`crate::Link`] and keep the last
    /// [`SavedLink`].
    Leave,
    /// Cuts the connection for a test.
    #[cfg(test)]
    Cut,
}

/// What changed. The window reads these.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The host is ready. A game with a friend has no invite to play. The
    /// second invite is for people who watch.
    Invite {
        play: Option<crate::Invite>,
        watch: Option<crate::Invite>,
    },
    /// The other person is there. The guest now looks at the settings and
    /// sends [`Command::Accept`].
    Arrived {
        who: Person,
        settings: Settings,
    },
    /// The place of the other program. Keep it with the friend.
    Address(crate::Address),
    /// A game started. It has the number and the own color. The color is
    /// `None` for a person who watches.
    Started {
        number: u16,
        color: Option<Color>,
    },
    /// The same events as in a game at one computer. The own move of a guest
    /// comes here after the host has it, so draw the piece immediately.
    Game(Change),
    /// The state after each change.
    Board(Box<Board>),
    /// A person asks for the next game.
    NextAsked {
        mine: bool,
    },
    Chat {
        mine: bool,
        text: String,
    },
    /// The connection is lost and the clocks stop. The link waits this long.
    /// `None` is with no limit.
    Lost {
        wait: Option<Duration>,
    },
    /// The connection is there again and the clocks run.
    Back,
    /// The number of people who watch.
    Watchers(u8),
    /// Keep this to continue after a restart. Write it immediately.
    Save(Box<SavedLink>),
    /// The link did not do a command, or refused a visitor.
    Notice(String),
    /// The link is at its end.
    Closed(Closed),
}

/// All that the window shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub number: u16,
    /// The own color. `None` is a person who watches.
    pub color: Option<Color>,
    /// The game. `left` has the clocks at the time of this event.
    pub game: Saved,
    /// The side whose clock runs now.
    pub runs: Option<Color>,
    pub score: Score,
}

/// Why a link is at its end.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Closed {
    #[error("you left the link")]
    YouLeft,
    #[error("the other person left the link")]
    TheyLeft,
    #[error("the other person was away for too long")]
    TheyWereAway,
    #[error("you were away for too long")]
    YouWereAway,
    #[error("the other program does not permit this; ask for a new invite")]
    Refused,
    #[error("{0}")]
    Version(String),
    /// The other program did something that is not permitted.
    #[error("the link stopped, because {0}")]
    Fault(String),
    /// The other program says that this program did this.
    #[error("the other program stopped the link, because {0}")]
    Accused(String),
    #[error("the network does not operate: {0}")]
    Network(String),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Output {
    Send(Conn, Message),
    Close(Conn),
    Event(Event),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Host,
    Guest,
    Watcher,
}

/// The time to think for this move, as this program measures it.
#[derive(Clone, Copy, Debug, Default)]
struct Watch {
    before: Duration,
    since: Option<Duration>,
}

impl Watch {
    fn elapsed(&self, now: Duration) -> Duration {
        let runs = self.since.map(|since| now.saturating_sub(since));
        self.before.saturating_add(runs.unwrap_or_default())
    }

    fn set(&mut self, elapsed: Duration, runs: bool, now: Duration) {
        self.before = elapsed;
        self.since = runs.then_some(now);
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Request {
    n: u32,
    seen: u32,
    spent: u64,
    act: Act,
}

/// A person who watches.
#[derive(Debug)]
struct Watcher {
    /// The number of entries that this person has.
    sent: usize,
    heard: Duration,
}

#[derive(Debug)]
pub(crate) struct Session {
    role: Role,
    name: String,
    settings: Settings,
    /// The number of the link. The host makes it.
    link: [u8; 16],
    secret: Secret,
    commit: [u8; 32],
    /// The ticket to play, and the ticket to watch.
    play: Option<Ticket>,
    watch: Option<Ticket>,
    /// The person who can play with no ticket.
    friend: Option<Key>,
    peer: Option<Person>,
    /// Who the window knows about.
    announced: bool,
    accepted: bool,

    table: Table,
    log: Vec<Entry>,
    /// The time at which the host made each entry.
    made: Vec<Duration>,
    /// The requests of the guest with no answer.
    pending: VecDeque<Request>,
    /// The number of the last request, sent or received.
    requests: u32,
    /// A request until this number can be unknown to this program, because it
    /// started again.
    forgotten: u32,
    /// The guest has one entry or more.
    confirmed: bool,

    conn: Option<Conn>,
    /// The two programs know each other on this connection.
    live: bool,
    /// The clocks wait for [`Entry::Back`].
    halted: bool,
    lost: Option<Duration>,
    restarted: bool,
    /// The other program started again.
    they_restarted: bool,
    /// The most time that could be added while this program was closed.
    closed_for: Duration,
    clock: Watch,
    dispute: Duration,

    heard: Duration,
    pinged: Option<Duration>,
    asked: Option<Duration>,
    answered: Option<Duration>,
    /// A connection that did not say hello.
    strangers: HashMap<Conn, (Key, Duration)>,
    watchers: HashMap<Conn, Watcher>,
    watching: u8,
    chats: [VecDeque<Duration>; 2],
    show_chat: bool,

    farewell: Option<(Bye, Duration)>,
    out: VecDeque<Output>,
}

impl Session {
    fn new(role: Role, name: &str, settings: Settings) -> Result<Session, &'static str> {
        Ok(Session {
            role,
            name: clean(name, NAME_LIMIT),
            table: Table::new(&settings)?,
            settings,
            link: [0; 16],
            secret: Secret([0; 16]),
            commit: [0; 32],
            play: None,
            watch: None,
            friend: None,
            peer: None,
            announced: false,
            accepted: false,
            log: Vec::new(),
            made: Vec::new(),
            pending: VecDeque::new(),
            requests: 0,
            forgotten: 0,
            confirmed: false,
            conn: None,
            live: false,
            halted: false,
            lost: None,
            restarted: false,
            they_restarted: false,
            closed_for: Duration::ZERO,
            clock: Watch::default(),
            dispute: Duration::ZERO,
            heard: Duration::ZERO,
            pinged: None,
            asked: None,
            answered: None,
            strangers: HashMap::new(),
            watchers: HashMap::new(),
            watching: 0,
            chats: Default::default(),
            show_chat: true,
            farewell: None,
            out: VecDeque::new(),
        })
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn take_output(&mut self) -> Option<Output> {
        self.out.pop_front()
    }

    /// The link is at its end. It can still tell this to the other program.
    pub fn is_closed(&self) -> bool {
        self.farewell.is_some()
    }

    pub fn has_record(&self) -> bool {
        !self.log.is_empty()
    }

    /// There is nothing more to do, and the thread can stop.
    pub fn is_done(&self, now: Duration) -> bool {
        self.farewell
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
    }

    /// True if the guest must connect to the host.
    pub fn wants_connection(&self) -> bool {
        self.role != Role::Host && self.conn.is_none()
    }

    fn party(&self) -> Option<Party> {
        match self.role {
            Role::Host => Some(Party::Host),
            Role::Guest => Some(Party::Guest),
            Role::Watcher => None,
        }
    }

    fn is_mine(&self, party: Party) -> bool {
        self.party() == Some(party)
    }

    fn event(&mut self, event: Event) {
        // After the end, the window does not read more.
        if self.farewell.is_none() {
            self.out.push_back(Output::Event(event));
        }
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.event(Event::Notice(text.into()));
    }

    fn send(&mut self, message: Message) {
        if let Some(conn) = self.conn {
            self.out.push_back(Output::Send(conn, message));
        }
    }

    fn elapsed(&self, now: Duration) -> u64 {
        // The request has the time of a move that the host does not have.
        let sent = self.pending.iter().rev().find_map(|r| match r.act {
            Act::Play(_) => Some(r.spent),
            _ => None,
        });
        sent.unwrap_or_else(|| millis(self.clock.elapsed(now)))
    }

    pub fn board(&self, now: Duration) -> Board {
        let elapsed = if self.table.plays() {
            self.clock.elapsed(now)
        } else {
            Duration::ZERO
        };
        Board {
            number: self.table.number,
            color: self.party().map(|party| self.table.side(party)),
            game: self.table.game.save(self.table.time + elapsed),
            runs: (self.table.budget().is_some() && !self.halted).then(|| self.table.game.turn()),
            score: self.table.score,
        }
    }

    fn show_board(&mut self, now: Duration) {
        let board = Box::new(self.board(now));
        self.event(Event::Board(board));
    }

    fn save(&mut self, now: Duration) {
        if let Some(saved) = self.saved(now) {
            self.event(Event::Save(Box::new(saved)));
        }
    }

    /// Adds an entry that the table knows to the record.
    fn push(&mut self, entry: Entry, steps: Vec<Step>, now: Duration) {
        self.log.push(entry);
        self.made.push(now);
        let runs = !self.halted;
        for step in &steps {
            if let Step::Game(Change::Played { .. }) = step {
                self.dispute = self.dispute.saturating_sub(FORGIVE);
            }
            match step {
                Step::Started => self.clock.set(Duration::ZERO, runs, now),
                Step::Game(Change::Played { .. } | Change::TakenBack(_)) => {
                    self.clock.set(Duration::ZERO, runs, now);
                }
                Step::Back(elapsed) => {
                    self.halted = false;
                    self.restarted = false;
                    self.clock.set(*elapsed, true, now);
                }
                _ => {}
            }
        }
        self.save(now);
        for step in steps {
            self.tell(step, now);
        }
    }

    fn tell(&mut self, step: Step, now: Duration) {
        match step {
            Step::Started => {
                let color = self.party().map(|party| self.table.side(party));
                let number = self.table.number;
                self.event(Event::Started { number, color });
                self.show_board(now);
            }
            Step::Game(change) => {
                self.event(Event::Game(change));
                self.show_board(now);
            }
            Step::NextAsked(by) => {
                let mine = self.is_mine(by);
                self.event(Event::NextAsked { mine });
            }
            Step::Chat(by, text) => {
                let mine = self.is_mine(by);
                if self.show_chat && !text.is_empty() {
                    self.event(Event::Chat { mine, text });
                }
            }
            Step::Back(_) => {
                self.event(Event::Back);
                self.show_board(now);
            }
            Step::Nothing => {}
        }
    }

    /// Looks at an entry with a copy of the table.
    fn try_entry(&self, entry: &Entry) -> Result<(Table, Vec<Step>), String> {
        if self.log.len() >= LOG_LIMIT {
            return Err("the record of the link is too long".into());
        }
        let mut table = self.table.clone();
        let steps = table.apply(entry)?;
        Ok((table, steps))
    }

    pub fn command(&mut self, command: Command, now: Duration) {
        if self.is_closed() {
            return;
        }
        let act = match command {
            Command::Leave => {
                if let Some(me) = self.party() {
                    self.abandon(me, now);
                }
                return self.close(Closed::YouLeft, Bye::Left, now);
            }
            Command::ShowChat(show) => {
                self.show_chat = show;
                return;
            }
            Command::Accept => {
                if self.role == Role::Guest && self.announced && !self.accepted {
                    self.accepted = true;
                    self.save(now);
                    self.send_ready();
                }
                return;
            }
            #[cfg(test)]
            Command::Cut => {
                if let Some(conn) = self.conn {
                    self.closed(conn, now);
                }
                return;
            }
            Command::Act(action) => act_of(action, self.table.game.game().mode()),
            Command::NextGame => Act::NextGame,
            Command::Chat(text) => Act::Chat(clean(&text, CHAT_LIMIT)),
        };
        if let Err(reason) = self.do_act(act, now) {
            self.notice(reason);
        }
    }

    fn do_act(&mut self, act: Act, now: Duration) -> Result<(), String> {
        let me = self.party().ok_or("you only watch this game")?;
        if !self.live || self.halted {
            return Err("there is no connection to the other person now".into());
        }
        if let Act::Chat(text) = &act {
            if !self.show_chat {
                return Err("the chat is off".into());
            }
            if text.is_empty() {
                return Ok(());
            }
            if !self.may_chat(me, now) {
                return Err("wait a moment before the next text".into());
            }
        }
        let play = matches!(act, Act::Play(_));
        let waits = self
            .pending
            .iter()
            .any(|request| matches!(request.act, Act::Play(_)));
        if play && waits {
            return Err("the last move is on its way".into());
        }
        let elapsed = self.clock.elapsed(now);
        if play && self.table.turn() == me && self.table.budget().is_some_and(|b| elapsed >= b) {
            return Err("you have no more time".into());
        }
        let spent = if play { millis(elapsed) } else { 0 };
        let mut entry = Entry::Act {
            by: me,
            spent,
            act: act.clone(),
            request: None,
        };
        if self.role == Role::Host {
            return self.order(entry, now);
        }
        if let Entry::Act { request, .. } = &mut entry {
            *request = Some(self.requests + 1);
        }
        self.try_entry(&entry)?;
        self.ask(act, spent, now);
        Ok(())
    }

    /// Permits a few chat texts in ten seconds.
    fn may_chat(&mut self, by: Party, now: Duration) -> bool {
        let times = &mut self.chats[by as usize];
        while times
            .front()
            .is_some_and(|time| now.saturating_sub(*time) > Duration::from_secs(10))
        {
            times.pop_front();
        }
        let may = times.len() < CHATS;
        if may {
            times.push_back(now);
        }
        may
    }

    fn abandon(&mut self, who: Party, now: Duration) {
        let elapsed = self.clock.elapsed(now);
        if let Some(end) = self.table.abandon(who, elapsed) {
            self.clock.set(Duration::ZERO, false, now);
            self.event(Event::Game(end));
            self.show_board(now);
        }
    }

    fn close(&mut self, why: Closed, bye: Bye, now: Duration) {
        if self.is_closed() {
            return;
        }
        self.send(Message::Bye { why: bye.clone() });
        for conn in std::mem::take(&mut self.watchers).into_keys() {
            let why = Message::Bye { why: Bye::Left };
            self.out.push_back(Output::Send(conn, why));
        }
        self.event(Event::Closed(why));
        // A program with no connection can come back and ask.
        let told = self.conn.is_some() || self.peer.is_none();
        let wait = if told { SILENCE / 6 } else { FAREWELL };
        self.farewell = Some((bye, now + wait));
    }

    /// The other program did something that is not permitted.
    fn fault(&mut self, reason: impl Into<String>, now: Duration) {
        let reason = reason.into();
        let bye = Bye::Fault(reason.clone());
        self.close(Closed::Fault(reason), bye, now);
    }

    fn add_dispute(&mut self, difference: Duration) -> Result<(), String> {
        self.dispute = self.dispute.saturating_add(difference);
        if self.dispute > DISPUTE {
            return Err("the clocks of the two programs do not agree".into());
        }
        Ok(())
    }

    /// The other program says goodbye.
    fn bye(&mut self, why: Bye, now: Duration) {
        let closed = match why {
            Bye::Left => {
                if let Some(me) = self.party() {
                    self.abandon(!me, now);
                }
                Closed::TheyLeft
            }
            Bye::Abandoned => {
                if let Some(me) = self.party() {
                    self.abandon(me, now);
                }
                Closed::YouWereAway
            }
            Bye::Refused => Closed::Refused,
            Bye::Version(theirs) => Closed::Version(crate::wire::version_text(theirs)),
            Bye::Fault(reason) => Closed::Accused(reason),
        };
        self.event(Event::Closed(closed));
        self.farewell.get_or_insert((Bye::Left, now));
    }

    /// A connection of the player is gone.
    fn lose(&mut self, now: Duration) {
        let Some(conn) = self.conn.take() else {
            return;
        };
        self.out.push_back(Output::Close(conn));
        self.pinged = None;
        if !std::mem::take(&mut self.live) || self.is_closed() {
            return;
        }
        self.halted = !self.log.is_empty();
        self.lost = Some(now);
        let elapsed = self.clock.elapsed(now);
        self.clock.set(elapsed, false, now);
        let wait = self.patience();
        self.event(Event::Lost { wait });
        self.show_board(now);
        self.save(now);
    }

    /// The time that the link waits for the other person.
    fn patience(&self) -> Option<Duration> {
        let me = self.party()?;
        if self.restarted || self.log.is_empty() {
            return None;
        }
        Some(match self.table.plays() {
            true if self.table.times_away(!me) < AWAY_TIMES => AWAY_LIMIT,
            true => Duration::ZERO,
            false => BETWEEN_GAMES,
        })
    }

    /// The network lost a connection.
    pub fn closed(&mut self, conn: Conn, now: Duration) {
        self.strangers.remove(&conn);
        if self.watchers.remove(&conn).is_some() {
            self.count_watchers();
        }
        if self.conn == Some(conn) {
            self.lose(now);
        }
    }

    /// A message arrived.
    pub fn received(&mut self, conn: Conn, bytes: &[u8], now: Duration) {
        let message = Message::parse(bytes);
        match self.role {
            Role::Host => self.host_received(conn, message, bytes, now),
            _ if self.conn == Some(conn) => self.guest_received(message, bytes, now),
            _ => {}
        }
    }

    /// Call this often, for example ten times in a second.
    pub fn tick(&mut self, now: Duration) {
        if self.is_closed() {
            return;
        }
        if self.role == Role::Host {
            self.host_tick(now);
        } else {
            self.guest_tick(now);
        }
        if self.conn.is_some() && now.saturating_sub(self.heard) > SILENCE {
            self.lose(now);
        }
        if let (Some(lost), Some(me)) = (self.lost, self.party())
            && self
                .patience()
                .is_some_and(|wait| now.saturating_sub(lost) >= wait)
        {
            self.abandon(!me, now);
            self.close(Closed::TheyWereAway, Bye::Abandoned, now);
        }
    }

    fn ping_is_due(&mut self, now: Duration) -> bool {
        let due = self
            .pinged
            .is_none_or(|last| now.saturating_sub(last) >= PING);
        if due {
            self.pinged = Some(now);
        }
        due
    }

    /// Asks for lost messages, but not too often.
    fn ask_again(&mut self, from: u32, now: Duration) {
        if self
            .asked
            .is_none_or(|last| now.saturating_sub(last) >= AGAIN)
        {
            self.asked = Some(now);
            self.send(Message::Again { from });
        }
    }

    /// Permits an answer to [`Message::Again`], but not too often.
    fn may_answer(&mut self, now: Duration) -> bool {
        let may = self
            .answered
            .is_none_or(|last| now.saturating_sub(last) >= AGAIN / 2);
        if may {
            self.answered = Some(now);
        }
        may
    }
}

fn act_of(action: Action, mode: CastlingMode) -> Act {
    match action {
        Action::Play(play) => Act::Play(play.to_uci(mode).to_string()),
        Action::Resign => Act::Resign,
        Action::OfferDraw => Act::OfferDraw,
        Action::AnswerDraw(yes) => Act::AnswerDraw(yes),
        Action::AskTakeback => Act::AskTakeback,
        Action::AnswerTakeback(yes) => Act::AnswerTakeback(yes),
    }
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// A number that fits, because the record has a limit.
fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
