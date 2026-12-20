use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc as std_mpsc};

use imperator_core::Game;
use imperator_match::{Event as Change, Reason, Saved};
use shakmaty::Color;

use super::*;
use crate::account::test_bot;
use crate::challenge::tests::raw;
use crate::follow::tests::{FULL, state};
use crate::testing::{Reply, Request, Server, token};

const GAME: &str = "PKDb4v2U";

/// What the server says to the next requests.
#[derive(Default)]
struct Script {
    /// The open streams. A test writes into them, and drops them.
    streams: HashMap<String, std_mpsc::Sender<String>>,
    /// The first lines of a stream that opens.
    first: HashMap<String, Vec<String>>,
    /// Answers that each occur one time.
    once: HashMap<String, VecDeque<(u16, String)>>,
    title: &'static str,
}

struct World {
    server: Server,
    script: Arc<Mutex<Script>>,
    bot: Bot,
}

const EVENTS: &str = "/api/stream/event";

fn game_stream(id: &str) -> String {
    format!("/api/bot/game/stream/{id}")
}

fn serve(script: &Mutex<Script>, request: &Request) -> Reply {
    let mut script = script.lock().unwrap();
    let path = request.path.as_str();
    if request.header("authorization") != "Bearer lip_OnlyForATest" {
        return Reply::status(401, "{}");
    }
    let once = script.once.get_mut(path).and_then(VecDeque::pop_front);
    if let Some((status, body)) = once {
        return Reply::status(status, &body);
    }
    if path == "/api/account" {
        let title = script.title;
        return Reply::json(&format!(
            r#"{{"id":"bot0","username":"Bot0","title":"{title}"}}"#
        ));
    }
    if path.contains("/stream/") {
        let (sender, lines) = std_mpsc::channel();
        for line in script.first.get(path).into_iter().flatten() {
            sender.send(format!("{line}\n")).unwrap();
        }
        script.streams.insert(path.to_string(), sender);
        return Reply::Alive(lines);
    }
    Reply::ok()
}

impl World {
    fn new(filter: Filter, change: impl FnOnce(&mut Script)) -> World {
        let mut first = Script {
            title: "BOT",
            ..Script::default()
        };
        first.first.insert(game_stream(GAME), vec![FULL.into()]);
        change(&mut first);
        let script = Arc::new(Mutex::new(first));
        let shared = script.clone();
        let server = Server::start(move |request| serve(&shared, request));
        let config = Config {
            site: server.site.clone(),
            filter,
            open: true,
        };
        let bot = start(config, &token()).unwrap();
        World {
            server,
            script,
            bot,
        }
    }

    fn ready() -> World {
        let world = World::new(Filter::default(), |_| {});
        assert!(matches!(world.next(), Event::Ready(me) if me.name == "Bot0"));
        world.until("the event stream", |w| w.is_open(EVENTS));
        world
    }

    /// A game where Imperator is Black, after the first board.
    fn playing() -> World {
        let world = World::ready();
        world.say(EVENTS, &game_start(GAME));
        let board = world.board();
        assert_eq!((board.color, board.your_turn), (Color::Black, false));
        world
    }

    fn until(&self, what: &str, done: impl Fn(&World) -> bool) {
        let begin = Instant::now();
        while !done(self) {
            assert!(begin.elapsed() < Duration::from_secs(5), "no {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn is_open(&self, path: &str) -> bool {
        self.script.lock().unwrap().streams.contains_key(path)
    }

    fn say(&self, path: &str, line: &str) {
        let script = self.script.lock().unwrap();
        script.streams[path].send(format!("{line}\n")).unwrap();
    }

    fn state(&self, moves: &str, rest: &str) {
        self.say(&game_stream(GAME), &state(moves, rest));
    }

    /// The connection of a stream stops.
    fn cut(&self, path: &str) {
        self.script.lock().unwrap().streams.remove(path).unwrap();
    }

    fn once(&self, path: &str, status: u16, body: &str) {
        let mut script = self.script.lock().unwrap();
        let answers = script.once.entry(path.into()).or_default();
        answers.push_back((status, body.into()));
    }

    fn next(&self) -> Event {
        let wait = Duration::from_secs(5);
        self.bot.events.recv_timeout(wait).expect("an event")
    }

    fn wait<T>(&self, find: impl Fn(Event) -> Option<T>) -> T {
        loop {
            if let Some(found) = find(self.next()) {
                return found;
            }
        }
    }

    fn board(&self) -> Board {
        self.wait(|event| match event {
            Event::Board(board) => Some(*board),
            _ => None,
        })
    }

    fn notice(&self) -> String {
        self.wait(|event| match event {
            Event::Notice(text) => Some(text),
            _ => None,
        })
    }

    fn over(&self) -> Over {
        self.wait(|event| match event {
            Event::Over(over) => Some(over),
            _ => None,
        })
    }

    fn closed(&self) -> Closed {
        self.wait(|event| match event {
            Event::Closed(closed) => Some(closed),
            _ => None,
        })
    }

    fn command(&self, command: Command) {
        self.bot.commands.send(command).unwrap();
    }

    fn play(&self, board: &Saved, text: &str) {
        let mut game = Game::from_fen(&board.fen).unwrap();
        for m in &board.moves {
            game.play_uci(m).unwrap();
        }
        self.command(Command::Act(Action::Play(game.play_uci(text).unwrap())));
    }

    fn count(&self, path: &str) -> usize {
        self.server.paths().iter().filter(|p| *p == path).count()
    }

    fn arrives(&self, path: &str) {
        self.until(path, |w| w.count(path) > 0);
    }
}

fn game_start(id: &str) -> String {
    format!(
        r#"{{"type":"gameStart","game":{{"fullId":"{id}NmIx","gameId":"{id}","fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","color":"black","lastMove":"","source":"friend","status":{{"id":20,"name":"started"}},"hasMoved":false,"opponent":{{"id":"akeem","username":"Akeem","rating":1601}},"isMyTurn":false,"secondsLeft":300,"compat":{{"bot":true,"board":true}},"id":"{id}"}}}}"#
    )
}

fn event(kind: &str, challenge: &str) -> String {
    format!(r#"{{"type":"{kind}","challenge":{challenge},"compat":{{"bot":true,"board":true}}}}"#)
}

fn mate() -> &'static str {
    r#""status":"mate","winner":"black""#
}

#[test]
fn plays_one_game_from_the_challenge_to_the_mate() {
    let world = World::ready();
    world.say(EVENTS, &event("challenge", &raw(GAME, "Akeem", false)));
    assert!(matches!(world.next(), Event::Invited { refusal: None, .. }));
    world.arrives("POST /api/challenge/PKDb4v2U/accept");
    world.say(EVENTS, &game_start(GAME));
    assert!(!world.board().your_turn);

    world.state("f2f3", "");
    let board = world.board();
    assert!(board.your_turn);
    world.play(&board.game, "e7e5");
    world.arrives("POST /api/bot/game/PKDb4v2U/move/e7e5");
    world.state("f2f3 e7e5", "");
    assert!(!world.board().your_turn);
    world.state("f2f3 e7e5 g2g4", "");
    world.play(&world.board().game, "d8h4");
    world.arrives("POST /api/bot/game/PKDb4v2U/move/d8h4");
    world.state("f2f3 e7e5 g2g4 d8h4", mate());
    assert!(matches!(world.next(), Event::Game(Change::Played { .. })));
    assert!(matches!(world.next(), Event::Game(Change::Ended(_))));
    let Event::Board(last) = world.next() else {
        panic!("the last board comes before the end");
    };
    assert_eq!(last.game.ending, Some(("black".into(), Reason::Checkmate)));
    let Event::Over(over) = world.next() else {
        panic!("the game is complete");
    };
    assert_eq!(over.ending.unwrap().winner, Some(Color::Black));

    // The chat tells the other player who plays.
    let seen = world.server.seen();
    let chat = seen.iter().find(|r| r.path.ends_with("/chat")).unwrap();
    for word in ["room=player", "Imperator", "Maia-3", "Stockfish"] {
        assert!(chat.body.contains(word), "{}", chat.body);
    }
    // The bot waits for the next game.
    world.say(
        EVENTS,
        &event("challenge", &raw("abcd1234", "Akeem", false)),
    );
    assert!(matches!(world.next(), Event::Invited { refusal: None, .. }));
}

#[test]
fn refuses_a_challenge_with_the_reason() {
    let world = World::ready();
    world.say(EVENTS, &event("challenge", &raw("rated123", "Akeem", true)));
    let Event::Invited { refusal, .. } = world.next() else {
        panic!("a challenge came");
    };
    assert_eq!(refusal, Some(Refusal::Rated));
    world.arrives("POST /api/challenge/rated123/decline");
    assert_eq!(world.server.seen().last().unwrap().body, "reason=casual");

    world.command(Command::Filter(Filter {
        rated: true,
        ..Filter::default()
    }));
    world.command(Command::Open(false));
    world.command(Command::Act(Action::Resign));
    assert_eq!(world.notice(), "there is no game");
    world.say(EVENTS, &event("challenge", &raw("rated124", "Akeem", true)));
    let Event::Invited { refusal, .. } = world.next() else {
        panic!("a challenge came");
    };
    assert_eq!(refusal, Some(Refusal::Busy));
    assert_eq!(world.count("POST /api/challenge/rated124/accept"), 0);
}

#[test]
fn plays_one_game_at_a_time() {
    let world = World::playing();
    world.say(
        EVENTS,
        &event("challenge", &raw("other123", "Aaron", false)),
    );
    world.arrives("POST /api/challenge/other123/decline");
    // A second game starts in some other way.
    world.say(EVENTS, &game_start("other456"));
    world.arrives("POST /api/bot/game/other456/abort");
    assert!(!world.is_open(&game_stream("other456")));
    world.state("e2e4", r#""status":"resign","winner":"black""#);
    assert_eq!(world.over().status, "resign");
    // Lichess did not end the second game, so Imperator plays it now.
    world.until("the second game", |w| w.is_open(&game_stream("other456")));
}

#[test]
fn stops_after_this_game() {
    let world = World::playing();
    world.command(Command::StopAfterGame);
    world.say(
        EVENTS,
        &event("challenge", &raw("other123", "Aaron", false)),
    );
    world.arrives("POST /api/challenge/other123/decline");
    world.state("e2e4", r#""status":"aborted""#);
    assert_eq!(world.over().ending, None);
    assert_eq!(world.closed(), Closed::AfterGame);

    let world = World::ready();
    world.command(Command::StopAfterGame);
    assert_eq!(world.closed(), Closed::AfterGame);
}

#[test]
fn a_closed_channel_stops_the_thread() {
    let mut world = World::playing();
    let (commands, _) = channel::bounded(1);
    drop(std::mem::replace(&mut world.bot.commands, commands));
    assert_eq!(world.closed(), Closed::Stopped);
    assert!(world.bot.events.recv().is_err());
}

#[test]
fn the_last_act_goes_out_before_the_stop() {
    let world = World::playing();
    world.command(Command::Act(Action::Resign));
    world.command(Command::Stop);
    assert_eq!(world.closed(), Closed::Stopped);
    assert_eq!(world.count("POST /api/bot/game/PKDb4v2U/resign"), 1);
}

#[test]
fn a_lost_connection_opens_again_and_finds_the_moves() {
    let world = World::playing();
    let stream = game_stream(GAME);
    world.state("e2e4", "");
    let board = world.board();
    world.play(&board.game, "e7e5");
    world.arrives("POST /api/bot/game/PKDb4v2U/move/e7e5");
    let later = FULL.replace(r#""moves":"""#, r#""moves":"e2e4 e7e5 g1f3""#);
    let first = vec![later];
    world
        .script
        .lock()
        .unwrap()
        .first
        .insert(stream.clone(), first);
    world.cut(&stream);
    world.wait(|event| matches!(event, Event::Lost(_)).then_some(()));
    world.wait(|event| matches!(event, Event::Back).then_some(()));
    let board = world.board();
    assert_eq!(board.game.moves, ["e2e4", "e7e5", "g1f3"]);
    assert!(board.your_turn);
    // Imperator says hello one time.
    assert_eq!(world.count("POST /api/bot/game/PKDb4v2U/chat"), 1);

    // The event stream starts the same game again, with no effect.
    world.cut(EVENTS);
    world.until("the event stream", |w| w.is_open(EVENTS));
    world.say(EVENTS, &game_start(GAME));
    world.play(&board.game, "b8c6");
    world.arrives("POST /api/bot/game/PKDb4v2U/move/b8c6");
    assert_eq!(world.count(&format!("GET {stream}")), 2);
}

#[test]
fn the_delay_grows_to_its_limit() {
    let http = Http::new(&Site::default(), None).unwrap();
    let mut delay = Delay::new(&http);
    let seconds: Vec<u64> = (0..8).map(|_| delay.take().as_secs()).collect();
    assert_eq!(seconds, [1, 2, 4, 8, 16, 32, 60, 60]);
}

#[test]
fn a_stream_that_stops_each_time_waits_longer_each_time() {
    let world = World::ready();
    let mut waits = Vec::new();
    for _ in 0..3 {
        world.until("the event stream", |w| w.is_open(EVENTS));
        world.cut(EVENTS);
        waits.push(world.wait(|event| match event {
            Event::Lost(wait) => Some(wait),
            _ => None,
        }));
    }
    assert_eq!(waits, [20, 40, 80].map(Duration::from_millis));
}

#[test]
fn a_move_waits_after_too_many_requests_and_goes_out_again() {
    let world = World::playing();
    world.arrives("POST /api/bot/game/PKDb4v2U/chat");
    world.state("e2e4", "");
    let path = "/api/bot/game/PKDb4v2U/move/e7e5";
    world.once(path, 429, "{}");
    world.play(&world.board().game, "e7e5");
    let pause = world.wait(|event| match event {
        Event::Paused(time) => Some(time),
        _ => None,
    });
    assert_eq!(pause, world.server.site.pace.pause);
    let begin = Instant::now();
    world.until("second request", |w| w.count(&format!("POST {path}")) == 2);
    assert!(begin.elapsed() + Duration::from_millis(50) >= pause);
}

#[test]
fn a_move_that_lichess_refuses_comes_back() {
    let world = World::playing();
    world.state("e2e4", "");
    let board = world.board();
    let path = "/api/bot/game/PKDb4v2U/move/e7e5";
    world.once(path, 400, r#"{"error":"Not your turn"}"#);
    world.play(&board.game, "e7e5");
    assert!(world.notice().ends_with("Lichess says: Not your turn"));
    assert_eq!(world.board(), board);
    // The window can send a move again.
    world.play(&board.game, "e7e5");
    world.until("second request", |w| w.count(&format!("POST {path}")) == 2);
    // A second move at the same time is an error.
    world.play(&board.game, "d7d5");
    assert_eq!(world.notice(), "the last move is on its way");
}

#[test]
fn sends_each_act() {
    let world = World::playing();
    let post = |what: &str| format!("POST /api/bot/game/PKDb4v2U/{what}");
    let started = r#""status":"started""#;
    world.command(Command::Act(Action::AnswerDraw(true)));
    assert_eq!(world.notice(), "there is no offer to answer");
    world.command(Command::Act(Action::AnswerTakeback(true)));
    assert_eq!(world.notice(), "there is no offer to answer");
    world.state("", &format!(r#"{started},"wdraw":true,"wtakeback":true"#));
    assert_eq!(world.next(), Event::Game(Change::DrawOffered(Color::White)));
    world.board();
    for (command, what) in [
        (Command::Act(Action::AnswerDraw(false)), "draw/no"),
        (Command::Act(Action::AnswerTakeback(false)), "takeback/no"),
        (Command::Act(Action::AnswerTakeback(true)), "takeback/yes"),
        (Command::Act(Action::OfferDraw), "draw/yes"),
        (Command::Act(Action::Resign), "resign"),
        (Command::Abort, "abort"),
        (Command::ClaimWin, "claim-victory"),
        (Command::ClaimDraw, "claim-draw"),
    ] {
        world.command(command);
        world.arrives(&post(what));
    }
    world.once(
        "/api/bot/game/PKDb4v2U/abort",
        400,
        r#"{"error":"Too late"}"#,
    );
    world.command(Command::Abort);
    assert_eq!(world.notice(), "Lichess says: Too late");
}

#[test]
fn tells_that_the_other_player_left() {
    let world = World::playing();
    let gone = r#"{"type":"opponentGone","gone":true,"claimWinInSeconds":54}"#;
    world.say(&game_stream(GAME), gone);
    assert_eq!(world.next(), Event::Away(Some(Duration::from_secs(54))));
    let back = r#"{"type":"opponentGone","gone":false}"#;
    world.say(&game_stream(GAME), back);
    assert_eq!(world.next(), Event::Away(None));
}

#[test]
fn claims_the_draw_of_a_repetition() {
    let world = World::playing();
    let again = "g1f3 g8f6 f3g1 f6g8 ".repeat(2);
    world.state(again.trim(), "");
    world.arrives("POST /api/bot/game/PKDb4v2U/draw/yes");
    // The same state again makes no second claim.
    world.state(again.trim(), "");
    world.state(&format!("{again}e2e4"), "");
    world.wait(|event| match event {
        Event::Board(board) if board.game.moves.len() == 9 => Some(()),
        _ => None,
    });
    assert_eq!(world.count("POST /api/bot/game/PKDb4v2U/draw/yes"), 1);
}

#[test]
fn leaves_a_game_that_it_does_not_understand() {
    let world = World::new(Filter::default(), |script| {
        let atomic = FULL.replace("standard", "atomic");
        script.first.insert(game_stream(GAME), vec![atomic]);
        script.first.insert(EVENTS.into(), vec![game_start(GAME)]);
    });
    assert!(world.notice().contains("variant"));
    assert_eq!(world.over().ending, None);
    world.arrives("POST /api/bot/game/PKDb4v2U/resign");
    // The same game does not start again.
    world.say(EVENTS, &game_start(GAME));
    world.command(Command::StopAfterGame);
    assert_eq!(world.closed(), Closed::AfterGame);
}

#[test]
fn a_game_that_lichess_does_not_have_ends() {
    let world = World::ready();
    world.once(&game_stream(GAME), 404, "{}");
    world.say(EVENTS, &game_start(GAME));
    assert_eq!(world.over().status, "unknown");
}

fn offer(start: u64) -> Command {
    Command::Challenge(Offer {
        to: test_bot("Maia1"),
        control: imperator_match::TimeControl {
            start: Duration::from_secs(start),
            increment: Duration::from_secs(2),
        },
        rated: false,
        color: Some(Color::White),
    })
}

#[test]
fn challenges_another_bot() {
    let world = World::ready();
    world.once("/api/challenge/maia1", 200, &raw(GAME, "Bot0", false));
    world.command(offer(180));
    world.arrives("POST /api/challenge/maia1");
    let form = world.server.seen().pop().unwrap().body;
    assert_eq!(
        form,
        "clock.limit=180&clock.increment=2&rated=false&color=white&variant=standard"
    );
    // The stream repeats the own challenge. That is not an invitation.
    world.say(EVENTS, &event("challenge", &raw(GAME, "Bot0", false)));
    world.command(offer(180));
    assert_eq!(
        world.next(),
        Event::ChallengeEnded("Imperator plays one game at a time".into())
    );
    world.say(EVENTS, &game_start(GAME));
    assert_eq!(world.board().id, GAME);
}

fn ended(world: &World) -> String {
    world.wait(|event| match event {
        Event::ChallengeEnded(reason) => Some(reason),
        _ => None,
    })
}

#[test]
fn an_own_challenge_can_fail() {
    let world = World::ready();
    world.command(offer(181));
    assert_eq!(ended(&world), "Lichess does not have this time control");
    let path = "/api/challenge/maia1";

    world.once(path, 400, r#"{"error":"No"}"#);
    world.command(offer(180));
    assert_eq!(ended(&world), "Lichess says: No");

    let cancel = "POST /api/challenge/PKDb4v2U/cancel";
    world.once(path, 200, &raw(GAME, "Bot0", false));
    world.command(offer(180));
    assert_eq!(ended(&world), "there is no answer");
    world.arrives(cancel);

    world.once(path, 200, &raw("again123", "Bot0", false));
    world.command(offer(180));
    let begin = world.count("POST /api/challenge/maia1");
    world.until("the challenge", |w| {
        w.count("POST /api/challenge/maia1") >= begin.max(3)
    });
    std::thread::sleep(Duration::from_millis(50));
    let declined = raw("again123", "Bot0", false).replace(
        r#""rated""#,
        r#""declineReason":"I do not accept bots.","rated""#,
    );
    world.say(EVENTS, &event("challengeDeclined", &declined));
    assert_eq!(ended(&world), "I do not accept bots.");
}

#[test]
fn a_challenge_that_is_gone_makes_the_bot_free() {
    let world = World::ready();
    world.once("/api/challenge/first123/accept", 404, "{}");
    world.say(
        EVENTS,
        &event("challenge", &raw("first123", "Akeem", false)),
    );
    assert_eq!(world.notice(), "the challenge is not there now");
    world.say(
        EVENTS,
        &event("challenge", &raw("other123", "Akeem", false)),
    );
    world.arrives("POST /api/challenge/other123/accept");
    world.say(
        EVENTS,
        &event("challengeCanceled", &raw("other123", "Akeem", false)),
    );
    assert!(world.notice().contains("canceled"));
}

#[test]
fn plays_only_as_a_bot_with_a_good_token() {
    let world = World::new(Filter::default(), |script| script.title = "GM");
    assert_eq!(world.closed(), Closed::NotBot);
    assert_eq!(world.server.paths(), ["GET /api/account"]);
    let world = World::new(Filter::default(), |script| {
        let answers = VecDeque::from([(401, "{}".to_string())]);
        script.once.insert("/api/account".into(), answers);
    });
    assert_eq!(world.closed(), Closed::Refused);
}

#[test]
fn waits_for_a_server_that_has_a_fault() {
    let world = World::new(Filter::default(), |script| {
        let answers = VecDeque::from([(502, "{}".to_string()), (503, "{}".to_string())]);
        script.once.insert("/api/account".into(), answers);
    });
    assert!(matches!(world.next(), Event::Lost(_)));
    world.wait(|event| matches!(event, Event::Ready(_)).then_some(()));
}

#[test]
fn bad_data_never_causes_a_panic() {
    let world = World::playing();
    for line in [
        "{",
        "null",
        "{\"type\":\"gameStart\"}",
        "{\"type\":\"new\"}",
        "\u{1}",
    ] {
        world.say(EVENTS, line);
    }
    world.state("e2e4", "");
    assert!(world.board().your_turn);
    world.state("e2e4 e2e4", "");
    assert!(world.notice().contains("not legal"));
    assert_eq!(world.over().ending, None);
}

#[test]
fn no_event_shows_the_token() {
    let world = World::playing();
    world.state("e2e4", "");
    world.once(
        "/api/bot/game/PKDb4v2U/resign",
        400,
        r#"{"error":"lip_OnlyForATest is bad"}"#,
    );
    world.command(Command::Act(Action::Resign));
    assert_eq!(world.notice(), "Lichess says: (token) is bad");
}
