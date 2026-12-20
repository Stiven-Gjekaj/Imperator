//! The thread that plays. One event stream, one game at a time.

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use crossbeam_channel as channel;
use imperator_match::Action;
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::account::{Account, account};
use crate::challenge::{Challenge, Filter, Offer, RawChallenge, Refusal, is_id};
use crate::follow::{Board, Follow, GameFull, GameState, Over};
use crate::http::{Http, answer};
use crate::{LichessError, Site, Token};

/// The first text to the other player.
pub const GREETING: &str =
    "Hello! I am Imperator, a chess program. I use Maia-3 and Stockfish. Good luck!";

/// How often Imperator sends a request again when the connection fails.
const TRIES: u32 = 5;

#[derive(Clone, Debug)]
pub struct Config {
    pub site: Site,
    pub filter: Filter,
    /// Accept challenges from the start.
    pub open: bool,
}

/// What the window asks.
#[derive(Clone, Debug)]
pub enum Command {
    /// Accept challenges, or refuse all of them.
    Open(bool),
    Filter(Filter),
    Challenge(Offer),
    CancelChallenge,
    /// An act in the game that runs.
    Act(Action),
    /// Ends a game that has less than two moves, with no result.
    Abort,
    /// Use these two after [`Event::Away`] with the time zero.
    ClaimWin,
    ClaimDraw,
    /// Completes the game, and then stops the thread.
    StopAfterGame,
    /// Stops the thread now. A game that runs continues on Lichess, and its
    /// clock also. A new start finds the game again.
    Stop,
}

/// What occurred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The account is correct, and the bot waits for games.
    Ready(Account),
    /// A challenge came. `refusal` is `None` if Imperator accepts it.
    Invited {
        challenge: Challenge,
        refusal: Option<Refusal>,
    },
    /// The own challenge did not become a game.
    ChallengeEnded(String),
    /// The full state. It comes at the start, after each change, and after a
    /// move that Lichess did not take. Save it in the library.
    Board(Box<Board>),
    /// What changed in the game. The board with this change comes after it.
    Game(imperator_match::Event),
    /// The other player left. A claim is possible after this time. `None` is
    /// a player that came back.
    Away(Option<Duration>),
    /// The game is complete. The last board came before it.
    Over(Over),
    /// The connection is lost. Imperator connects again after this time.
    Lost(Duration),
    Back,
    /// Lichess asks for a pause with no requests.
    Paused(Duration),
    /// A sentence for the person.
    Notice(String),
    /// The last event.
    Closed(Closed),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Stopped,
    AfterGame,
    /// Lichess does not accept the token.
    Refused,
    /// The account has no title BOT. Imperator does not play with it.
    NotBot,
    Fault,
}

/// The bot with its thread. Drop it to stop the thread.
#[derive(Debug)]
pub struct Bot {
    pub commands: channel::Sender<Command>,
    pub events: channel::Receiver<Event>,
}

/// Starts the thread. The token stays in the memory of the thread only.
pub fn start(config: Config, token: &Token) -> Result<Bot, LichessError> {
    let http_token = token.clone();
    let (commands, command_source) = channel::bounded::<Command>(64);
    let (event_sink, events) = channel::unbounded();
    let (inbox_sink, inbox) = mpsc::unbounded_channel();
    let bridge = inbox_sink.clone();
    let thread = |name: &str| std::thread::Builder::new().name(format!("imperator-{name}"));
    thread("lichess-commands")
        .spawn(move || {
            for command in command_source {
                if bridge.send(In::Command(command)).is_err() {
                    return;
                }
            }
            let _ = bridge.send(In::Command(Command::Stop));
        })
        .map_err(LichessError::Thread)?;
    thread("lichess")
        .spawn(move || {
            let sink = event_sink.clone();
            let result = crate::http::block(async {
                let http = Http::new(&config.site, Some(&http_token))?;
                Ok(Run::new(config, http, sink, inbox_sink).run(inbox).await)
            });
            let _ = event_sink.send(match result {
                Ok(closed) => Event::Closed(closed),
                Err(error) => {
                    let _ = event_sink.send(Event::Notice(error.to_string()));
                    Event::Closed(Closed::Fault)
                }
            });
        })
        .map_err(LichessError::Thread)?;
    Ok(Bot { commands, events })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Events,
    Game(String),
}

/// All that arrives at the loop.
enum In {
    Command(Command),
    Account(Result<Account, LichessError>),
    Open(Source),
    Line(Source, String),
    Lost(Source, Duration),
    /// The stream cannot open again.
    Failed(Source, LichessError),
    Pause(Duration),
    Posted(Kind, Result<String, LichessError>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    /// A move, with the number of moves before it.
    Move(String, usize),
    Accept(String),
    Challenge,
    /// An act of the person. The person reads the error.
    Act,
    /// An error has no effect.
    Quiet,
}

struct Post {
    kind: Kind,
    path: String,
    form: Vec<(&'static str, String)>,
    /// It is safe to send this request two times.
    again: bool,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum EventLine {
    GameStart {
        game: GameInfo,
    },
    GameFinish {
        game: GameInfo,
    },
    Challenge {
        challenge: RawChallenge,
    },
    ChallengeCanceled {
        challenge: RawChallenge,
    },
    ChallengeDeclined {
        challenge: RawChallenge,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameInfo {
    game_id: String,
    compat: Option<Compat>,
}

#[derive(Deserialize)]
struct Compat {
    bot: bool,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum GameLine {
    GameFull(Box<GameFull>),
    GameState(GameState),
    #[serde(rename_all = "camelCase")]
    OpponentGone {
        gone: bool,
        claim_win_in_seconds: Option<u64>,
    },
    #[serde(other)]
    Other,
}

/// Imperator has one of these.
enum Slot {
    Free,
    /// A challenge is accepted or sent, and the game did not start.
    Waits {
        /// `None` is an own challenge with no answer of Lichess.
        id: Option<String>,
        mine: bool,
        since: Instant,
    },
    Plays(Box<Play>),
}

struct Play {
    id: String,
    /// `None` before the first line of the stream.
    follow: Option<Follow>,
    /// The number of moves before the own move that is on its way.
    sent: Option<usize>,
    claimed: Option<usize>,
    /// The time when the event stream said that the game is complete.
    finished: Option<Instant>,
    stream: JoinHandle<()>,
}

impl Drop for Play {
    fn drop(&mut self) {
        self.stream.abort();
    }
}

struct Run {
    http: Http,
    filter: Filter,
    open: bool,
    stopping: bool,
    me: Option<Account>,
    slot: Slot,
    /// Games that started while another game runs.
    queue: VecDeque<String>,
    /// Games that Imperator does not open again.
    complete: HashSet<String>,
    /// The event stream and the game stream.
    lost: [bool; 2],
    closed: Option<Closed>,
    events: channel::Sender<Event>,
    inbox: mpsc::UnboundedSender<In>,
    posts: mpsc::UnboundedSender<Post>,
    poster: JoinHandle<()>,
}

impl Run {
    fn new(
        config: Config,
        http: Http,
        events: channel::Sender<Event>,
        inbox: mpsc::UnboundedSender<In>,
    ) -> Run {
        let (posts, source) = mpsc::unbounded_channel();
        let poster = tokio::spawn(send_posts(http.clone(), source, inbox.clone()));
        Run {
            http,
            filter: config.filter,
            open: config.open,
            stopping: false,
            me: None,
            slot: Slot::Free,
            queue: VecDeque::new(),
            complete: HashSet::new(),
            lost: [false; 2],
            closed: None,
            events,
            inbox,
            posts,
            poster,
        }
    }

    async fn run(mut self, mut inbox: mpsc::UnboundedReceiver<In>) -> Closed {
        let first = tokio::spawn(read_account(self.http.clone(), self.inbox.clone()));
        let mut stream = None;
        let mut clock = tokio::time::interval(self.http.site.pace.answer / 10);
        let closed = loop {
            tokio::select! {
                Some(input) = inbox.recv() => self.take(input),
                _ = clock.tick() => self.tick(),
            }
            if self.me.is_some() && stream.is_none() {
                stream = Some(self.read("api/stream/event".into(), Source::Events));
            }
            if self.stopping && self.queue.is_empty() && matches!(self.slot, Slot::Free) {
                self.close(Closed::AfterGame);
            }
            if let Some(closed) = self.closed {
                break closed;
            }
        };
        first.abort();
        if let Some(stream) = stream {
            stream.abort();
        }
        self.slot = Slot::Free;
        // The last acts, for example a resignation, go out first.
        drop(self.posts);
        let _ = tokio::time::timeout(Duration::from_secs(3), self.poster).await;
        closed
    }

    fn read(&self, path: String, source: Source) -> JoinHandle<()> {
        tokio::spawn(read_stream(
            self.http.clone(),
            path,
            source,
            self.inbox.clone(),
        ))
    }

    fn emit(&mut self, event: Event) {
        if self.events.send(event).is_err() {
            self.close(Closed::Stopped);
        }
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.emit(Event::Notice(text.into()));
    }

    fn close(&mut self, closed: Closed) {
        self.closed.get_or_insert(closed);
    }

    fn post(&self, kind: Kind, path: String) {
        let again = true;
        let form = Vec::new();
        self.send(Post {
            kind,
            path,
            form,
            again,
        });
    }

    fn send(&self, post: Post) {
        // The sender of the posts stops after this loop only.
        let _ = self.posts.send(post);
    }

    fn game_post(&self, kind: Kind, id: &str, what: &str) {
        self.post(kind, format!("api/bot/game/{id}/{what}"));
    }

    fn take(&mut self, input: In) {
        match input {
            In::Command(command) => self.command(command),
            In::Account(Ok(account)) if account.bot => {
                self.me = Some(account.clone());
                self.emit(Event::Ready(account));
            }
            In::Account(Ok(_)) => self.close(Closed::NotBot),
            In::Account(Err(LichessError::Refused)) => self.close(Closed::Refused),
            In::Account(Err(error)) => {
                self.notice(error.to_string());
                self.close(Closed::Fault);
            }
            In::Pause(time) => self.emit(Event::Paused(time)),
            In::Posted(kind, result) => self.posted(kind, result),
            In::Open(source) => self.connection(&source, false, Duration::ZERO),
            In::Lost(source, wait) => self.connection(&source, true, wait),
            In::Failed(Source::Game(id), LichessError::NotFound) => {
                if self.plays(&id) {
                    self.finish(Over {
                        ending: None,
                        status: "unknown".into(),
                    });
                }
            }
            In::Failed(_, _) => self.close(Closed::Refused),
            In::Line(_, line) if line.is_empty() => {}
            In::Line(Source::Events, line) => match answer(&line) {
                Ok(line) => self.event_line(line),
                Err(_) => tracing::warn!("Lichess sent an event that Imperator does not know"),
            },
            In::Line(Source::Game(id), line) => {
                if self.plays(&id) {
                    match answer(&line) {
                        Ok(line) => self.game_line(line),
                        Err(_) => self.give_up("the state of the game is not valid"),
                    }
                }
            }
        }
    }

    fn connection(&mut self, source: &Source, lost: bool, wait: Duration) {
        let place = match source {
            Source::Events => 0,
            Source::Game(id) if self.plays(id) => 1,
            Source::Game(_) => return,
        };
        let before = self.lost.contains(&true);
        self.lost[place] = lost;
        if lost {
            self.emit(Event::Lost(wait));
        } else if before && !self.lost.contains(&true) {
            self.emit(Event::Back);
        }
    }

    fn plays(&self, id: &str) -> bool {
        matches!(&self.slot, Slot::Plays(play) if play.id == id)
    }

    fn event_line(&mut self, line: EventLine) {
        match line {
            EventLine::GameStart { game } => self.game_starts(game),
            EventLine::GameFinish { game } => {
                self.queue.retain(|id| *id != game.game_id);
                if let Slot::Plays(play) = &mut self.slot
                    && play.id == game.game_id
                {
                    play.finished = Some(Instant::now());
                }
            }
            EventLine::Challenge { challenge } => self.challenged(&challenge),
            EventLine::ChallengeCanceled { challenge } => {
                self.challenge_ends(&challenge.id, "the challenge is canceled");
            }
            EventLine::ChallengeDeclined { challenge } => {
                self.challenge_ends(&challenge.id, &challenge.reason());
            }
            EventLine::Other => {}
        }
    }

    fn game_starts(&mut self, game: GameInfo) {
        let id = game.game_id;
        let known = self.plays(&id) || self.queue.contains(&id) || self.complete.contains(&id);
        if known || !is_id(&id) {
            return;
        }
        if game.compat.is_some_and(|compat| !compat.bot) {
            self.complete.insert(id);
            self.notice("a bot cannot play one of the games of this account");
            return;
        }
        if matches!(self.slot, Slot::Plays(_)) {
            // Lichess ends the game only if it has less than two moves. If
            // not, Imperator plays it after this one.
            self.game_post(Kind::Quiet, &id, "abort");
            self.queue.push_back(id);
            return;
        }
        self.play(id);
    }

    fn play(&mut self, id: String) {
        let path = format!("api/bot/game/stream/{id}");
        let stream = self.read(path, Source::Game(id.clone()));
        self.slot = Slot::Plays(Box::new(Play {
            id,
            follow: None,
            sent: None,
            claimed: None,
            finished: None,
            stream,
        }));
    }

    fn challenged(&mut self, raw: &RawChallenge) {
        let challenge = raw.challenge();
        let mine = self
            .me
            .as_ref()
            .is_some_and(|me| me.id == challenge.from.id);
        let known = matches!(&self.slot, Slot::Waits { id: Some(id), .. } if *id == raw.id);
        if mine || known || !is_id(&raw.id) {
            return;
        }
        let free = self.open && !self.stopping && matches!(self.slot, Slot::Free);
        // Tell the true reason before the reason that can change.
        let look = self.filter.look(&challenge);
        let refusal = look.err().or((!free).then_some(Refusal::Busy));
        let id = &raw.id;
        match refusal {
            Some(refusal) => self.send(Post {
                kind: Kind::Quiet,
                path: format!("api/challenge/{id}/decline"),
                form: vec![("reason", refusal.word().to_string())],
                again: true,
            }),
            None => {
                self.post(
                    Kind::Accept(id.clone()),
                    format!("api/challenge/{id}/accept"),
                );
                self.slot = Slot::Waits {
                    id: Some(id.clone()),
                    mine: false,
                    since: Instant::now(),
                };
            }
        }
        self.emit(Event::Invited { challenge, refusal });
    }

    fn challenge_ends(&mut self, ended: &str, reason: &str) {
        let Slot::Waits { id, mine, .. } = &self.slot else {
            return;
        };
        if id.as_deref() != Some(ended) {
            return;
        }
        let mine = *mine;
        self.slot = Slot::Free;
        if mine {
            self.emit(Event::ChallengeEnded(reason.to_string()));
        } else {
            self.notice("the other player canceled the challenge");
        }
    }

    fn game_line(&mut self, line: GameLine) {
        let Slot::Plays(play) = &mut self.slot else {
            return;
        };
        let state = match line {
            GameLine::GameFull(full) => {
                if play.follow.is_none() {
                    let me = self.me.as_ref().map_or("", |me| &me.id);
                    match Follow::open(&full, me) {
                        Ok(follow) => play.follow = Some(follow),
                        Err(reason) => return self.give_up(reason),
                    }
                    let moves = full.state.moves();
                    let id = play.id.clone();
                    if moves < 2 && full.state.runs() {
                        self.greet(&id);
                    }
                }
                full.state
            }
            GameLine::GameState(state) => state,
            GameLine::OpponentGone {
                gone,
                claim_win_in_seconds: seconds,
            } => {
                let time = Duration::from_secs(seconds.unwrap_or(0));
                return self.emit(Event::Away(gone.then_some(time)));
            }
            GameLine::Other => return,
        };
        self.state(&state);
    }

    fn greet(&self, id: &str) {
        self.send(Post {
            kind: Kind::Quiet,
            path: format!("api/bot/game/{id}/chat"),
            form: vec![("room", "player".into()), ("text", GREETING.into())],
            again: false,
        });
    }

    fn state(&mut self, state: &GameState) {
        let Slot::Plays(play) = &mut self.slot else {
            return;
        };
        let Some(follow) = &mut play.follow else {
            return;
        };
        let events = match follow.state(state) {
            Ok(events) => events,
            Err(reason) => return self.give_up(reason),
        };
        if follow.moves() != play.sent.unwrap_or(usize::MAX) {
            play.sent = None;
        }
        let taken_back = |event: &_| matches!(event, imperator_match::Event::TakenBack(_));
        if events.iter().any(taken_back) {
            play.sent = None;
        }
        let (board, over) = (follow.board(), follow.over.clone());
        let claim = follow.can_claim_draw() && play.claimed != Some(follow.moves());
        if claim {
            play.claimed = Some(follow.moves());
        }
        let id = play.id.clone();
        for event in events {
            self.emit(Event::Game(event));
        }
        self.emit(Event::Board(Box::new(board)));
        if claim {
            self.game_post(Kind::Quiet, &id, "draw/yes");
        }
        if let Some(over) = over {
            self.finish(over);
        }
    }

    /// Imperator does not understand the game, so the other player must not
    /// wait for a move.
    fn give_up(&mut self, reason: &str) {
        if let Slot::Plays(play) = &self.slot {
            self.game_post(Kind::Quiet, &play.id, "abort");
            self.game_post(Kind::Quiet, &play.id, "resign");
        }
        self.notice(format!("Imperator left the game: {reason}"));
        self.finish(Over {
            ending: None,
            status: "unknown".into(),
        });
    }

    fn finish(&mut self, over: Over) {
        if let Slot::Plays(play) = &self.slot {
            self.complete.insert(play.id.clone());
        }
        self.slot = Slot::Free;
        self.lost[1] = false;
        self.emit(Event::Over(over));
        if let Some(next) = self.queue.pop_front() {
            self.play(next);
        }
    }

    fn tick(&mut self) {
        let limit = self.http.site.pace.answer;
        match &self.slot {
            Slot::Waits { id, mine, since } if since.elapsed() > limit => {
                let (id, mine) = (id.clone(), *mine);
                self.slot = Slot::Free;
                if mine {
                    if let Some(id) = id {
                        self.post(Kind::Quiet, format!("api/challenge/{id}/cancel"));
                    }
                    self.emit(Event::ChallengeEnded("there is no answer".into()));
                } else {
                    self.notice("the game did not start");
                }
            }
            Slot::Plays(play) if play.finished.is_some_and(|since| since.elapsed() > limit) => {
                self.finish(Over {
                    ending: None,
                    status: "unknown".into(),
                });
            }
            _ => {}
        }
    }

    fn posted(&mut self, kind: Kind, result: Result<String, LichessError>) {
        let error = match (result, &mut self.slot) {
            (Ok(body), Slot::Waits { id, mine: true, .. }) if kind == Kind::Challenge => {
                #[derive(Deserialize)]
                struct Created {
                    id: String,
                }
                match answer::<Created>(&body) {
                    Ok(created) if is_id(&created.id) => {
                        *id = Some(created.id);
                        return;
                    }
                    _ => LichessError::Answer,
                }
            }
            (Ok(_), _) => return,
            (Err(error), _) => error,
        };
        if matches!(error, LichessError::Refused) && kind != Kind::Quiet {
            return self.close(Closed::Refused);
        }
        match kind {
            Kind::Quiet => tracing::debug!(%error, "a request had no effect"),
            Kind::Act => self.notice(error.to_string()),
            Kind::Accept(id) => {
                if matches!(&self.slot, Slot::Waits { id: Some(i), .. } if *i == id) {
                    self.slot = Slot::Free;
                    self.notice("the challenge is not there now");
                }
            }
            Kind::Challenge => {
                if matches!(self.slot, Slot::Waits { mine: true, .. }) {
                    self.slot = Slot::Free;
                    self.emit(Event::ChallengeEnded(error.to_string()));
                }
            }
            Kind::Move(id, moves) => {
                let Slot::Plays(play) = &mut self.slot else {
                    return;
                };
                let Some(follow) = play.follow.as_ref().filter(|_| play.id == id) else {
                    return;
                };
                // If the move is on the board, the first request arrived.
                if play.sent != Some(moves) || follow.moves() != moves {
                    return;
                }
                let board = follow.board();
                play.sent = None;
                self.notice(format!("Lichess did not take the move: {error}"));
                self.emit(Event::Board(Box::new(board)));
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Open(open) => self.open = open,
            Command::Filter(filter) => self.filter = filter,
            Command::Stop => self.close(Closed::Stopped),
            Command::StopAfterGame => {
                self.stopping = true;
                self.cancel();
            }
            Command::CancelChallenge => self.cancel(),
            Command::Challenge(offer) => self.challenge(&offer),
            Command::Act(action) => {
                if let Err(reason) = self.act(action) {
                    self.notice(reason);
                }
            }
            Command::Abort => self.whole_game("abort"),
            Command::ClaimWin => self.whole_game("claim-victory"),
            Command::ClaimDraw => self.whole_game("claim-draw"),
        }
    }

    fn whole_game(&mut self, what: &str) {
        match &self.slot {
            Slot::Plays(play) => self.game_post(Kind::Act, &play.id, what),
            _ => self.notice("there is no game"),
        }
    }

    /// The slot stays in use until Lichess confirms, because the other bot
    /// can accept at the same time.
    fn cancel(&mut self) {
        if let Slot::Waits {
            id: Some(id),
            mine: true,
            ..
        } = &self.slot
        {
            self.post(Kind::Quiet, format!("api/challenge/{id}/cancel"));
        }
    }

    fn challenge(&mut self, offer: &Offer) {
        let reason = match offer.form() {
            _ if self.me.is_none() => "the connection is not ready",
            _ if self.stopping || !matches!(self.slot, Slot::Free) => {
                "Imperator plays one game at a time"
            }
            Err(reason) => reason,
            Ok(form) => {
                self.send(Post {
                    kind: Kind::Challenge,
                    path: format!("api/challenge/{}", offer.to.id),
                    form,
                    again: false,
                });
                self.slot = Slot::Waits {
                    id: None,
                    mine: true,
                    since: Instant::now(),
                };
                return;
            }
        };
        self.emit(Event::ChallengeEnded(reason.into()));
    }

    fn act(&mut self, action: Action) -> Result<(), &'static str> {
        let Slot::Plays(play) = &mut self.slot else {
            return Err("there is no game");
        };
        let follow = play.follow.as_ref().ok_or("the game is not ready")?;
        let id = play.id.clone();
        let (kind, what, again) = match action {
            Action::Play(m) => {
                if !follow.my_turn() {
                    return Err("the other side must move");
                }
                if play.sent.is_some() {
                    return Err("the last move is on its way");
                }
                if follow.game.clone().play(m).is_err() {
                    return Err("the move is not legal");
                }
                let moves = follow.moves();
                play.sent = Some(moves);
                let uci = m.to_uci(follow.game.mode());
                let kind = Kind::Move(id.clone(), moves);
                (kind, format!("move/{uci}"), true)
            }
            Action::Resign => (Kind::Act, "resign".into(), true),
            Action::OfferDraw => (Kind::Act, "draw/yes".into(), true),
            // With no offer, the word "yes" makes a new offer.
            Action::AnswerDraw(_) if !follow.rival_offers_draw() => {
                return Err("there is no offer to answer");
            }
            Action::AnswerDraw(yes) => (Kind::Act, format!("draw/{}", word(yes)), true),
            Action::AskTakeback => (Kind::Act, "takeback/yes".into(), false),
            Action::AnswerTakeback(_) if !follow.rival_asks_takeback() => {
                return Err("there is no offer to answer");
            }
            Action::AnswerTakeback(yes) => (Kind::Act, format!("takeback/{}", word(yes)), false),
        };
        self.send(Post {
            kind,
            path: format!("api/bot/game/{id}/{what}"),
            form: Vec::new(),
            again,
        });
        Ok(())
    }
}

fn word(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// A delay that grows.
struct Delay {
    range: (Duration, Duration),
    next: Duration,
}

impl Delay {
    fn new(http: &Http) -> Delay {
        let range = http.site.pace.delay;
        Delay {
            range,
            next: range.0,
        }
    }

    fn take(&mut self) -> Duration {
        let now = self.next;
        self.next = (now * 2).min(self.range.1);
        now
    }
}

async fn read_account(http: Http, inbox: mpsc::UnboundedSender<In>) {
    let mut delay = Delay::new(&http);
    loop {
        let result = account(&http).await;
        let wait = match &result {
            Err(LichessError::TooMany(time)) => {
                let _ = inbox.send(In::Pause(*time));
                *time
            }
            Err(LichessError::Network(_)) => {
                let wait = delay.take();
                let _ = inbox.send(In::Lost(Source::Events, wait));
                wait
            }
            _ => {
                let _ = inbox.send(In::Account(result));
                return;
            }
        };
        tokio::time::sleep(wait).await;
    }
}

/// Reads a stream, and opens it again after a fault. The delay goes back to
/// its start only after a connection that lived for some time. Thus two
/// programs with one token do not fight for the stream.
async fn read_stream(http: Http, path: String, source: Source, inbox: mpsc::UnboundedSender<In>) {
    let mut delay = Delay::new(&http);
    loop {
        let begin = Instant::now();
        let wait = match http.stream(&path, "application/x-ndjson").await {
            Ok(mut lines) => {
                let _ = inbox.send(In::Open(source.clone()));
                while let Ok(Some(line)) = lines.next().await {
                    if inbox.send(In::Line(source.clone(), line)).is_err() {
                        return;
                    }
                }
                if begin.elapsed() > delay.range.1 {
                    delay = Delay::new(&http);
                }
                delay.take()
            }
            Err(LichessError::TooMany(time)) => {
                let _ = inbox.send(In::Pause(time));
                time
            }
            Err(error @ (LichessError::Refused | LichessError::NotFound)) => {
                let _ = inbox.send(In::Failed(source, error));
                return;
            }
            Err(_) => delay.take(),
        };
        if inbox.send(In::Lost(source.clone(), wait)).is_err() {
            return;
        }
        tokio::time::sleep(wait).await;
    }
}

/// Sends one request after the other.
async fn send_posts(
    http: Http,
    mut posts: mpsc::UnboundedReceiver<Post>,
    inbox: mpsc::UnboundedSender<In>,
) {
    while let Some(post) = posts.recv().await {
        let mut delay = Delay::new(&http);
        let mut tries = 1;
        let result = loop {
            let result = http.post(&post.path, &post.form).await;
            let wait = match &result {
                Err(LichessError::TooMany(time)) => {
                    let _ = inbox.send(In::Pause(*time));
                    *time
                }
                Err(LichessError::Network(_)) => delay.take(),
                _ => break result,
            };
            if !post.again || tries == TRIES {
                break result;
            }
            tries += 1;
            tokio::time::sleep(wait).await;
        };
        let _ = inbox.send(In::Posted(post.kind, result));
    }
}

#[cfg(test)]
mod tests;
