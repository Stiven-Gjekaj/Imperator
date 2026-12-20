//! Two or more sessions with a network that a test controls.

use imperator_match::Reason;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use shakmaty::Position;

use super::host::HostSecrets;
use super::*;
use crate::invite::Purpose;
use crate::people::Identity;
use crate::wire::FirstColor;

const HOST: usize = 0;
const GUEST: usize = 1;

fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

fn secs(time: u64) -> Duration {
    Duration::from_secs(time)
}

fn secrets(seed: u8) -> HostSecrets {
    HostSecrets {
        link: [seed; 16],
        color: [seed.wrapping_add(1); 16],
        play: [seed.wrapping_add(2); 16],
        watch: [seed.wrapping_add(3); 16],
    }
}

fn key(i: usize) -> Key {
    Identity::from_secret(&[i as u8 + 1; 32]).key()
}

fn settings(control: Option<&str>) -> Settings {
    Settings {
        control: control.map(|text| text.parse().unwrap()),
        first: FirstColor::HostIsWhite,
        ..Settings::default()
    }
}

/// What the network does with a message.
#[derive(Clone, Copy)]
struct Weather {
    /// The least and the most, in milliseconds.
    delay: (u64, u64),
    loss: f64,
    twice: f64,
}

const GOOD: Weather = Weather {
    delay: (20, 20),
    loss: 0.0,
    twice: 0.0,
};

struct Node {
    session: Session,
    events: Vec<Event>,
    saved: Option<SavedLink>,
    conn: Option<Conn>,
}

/// The host is node 0. Each other node connects to it.
struct World {
    now: Duration,
    nodes: Vec<Node>,
    flying: Vec<(Duration, usize, Conn, Vec<u8>)>,
    weather: Weather,
    /// With `false`, nobody can connect.
    open: bool,
    conns: Conn,
    random: StdRng,
}

impl World {
    fn new(sessions: Vec<Session>) -> World {
        let nodes = sessions.into_iter().map(|session| Node {
            session,
            events: Vec::new(),
            saved: None,
            conn: None,
        });
        World {
            now: Duration::ZERO,
            nodes: nodes.collect(),
            flying: Vec::new(),
            weather: GOOD,
            open: true,
            conns: 0,
            random: StdRng::seed_from_u64(1),
        }
    }

    fn two(settings: Settings) -> World {
        let host = Session::host("Anna", settings, None, secrets(1)).unwrap();
        let ticket = host.tickets().0;
        let guest = Session::guest("Ben", key(HOST), ticket, [9; 16]);
        World::new(vec![host, guest])
    }

    /// Two sessions with a game that runs.
    fn playing(settings: Settings) -> World {
        let mut world = World::two(settings);
        world.run(200);
        world.command(GUEST, Command::Accept);
        world.run(200);
        assert!(world.nodes[GUEST].session.table.plays());
        world
    }

    fn step(&mut self) {
        self.now += ms(10);
        for i in 1..self.nodes.len() {
            if self.open && self.nodes[i].session.wants_connection() {
                self.conns += 1;
                let conn = self.conns;
                self.nodes[i].conn = Some(conn);
                self.nodes[HOST].session.visited(conn, key(i), self.now);
                self.nodes[i].session.connected(conn, self.now);
            }
        }
        for i in 0..self.nodes.len() {
            if self.now.as_millis().is_multiple_of(50) {
                self.nodes[i].session.tick(self.now);
            }
            self.collect(i);
        }
        let now = self.now;
        let (due, later): (Vec<_>, Vec<_>) = self.flying.drain(..).partition(|(at, ..)| *at <= now);
        self.flying = later;
        for (_, to, conn, bytes) in due {
            self.nodes[to].session.received(conn, &bytes, now);
            self.collect(to);
        }
    }

    fn collect(&mut self, i: usize) {
        while let Some(output) = self.nodes[i].session.take_output() {
            match output {
                Output::Event(Event::Save(saved)) => {
                    // The disk keeps text.
                    let text = serde_json::to_string(&saved).unwrap();
                    self.nodes[i].saved = Some(serde_json::from_str(&text).unwrap());
                }
                Output::Event(event) => self.nodes[i].events.push(event),
                Output::Send(conn, message) => {
                    let to = match i {
                        HOST => (1..self.nodes.len()).find(|n| self.nodes[*n].conn == Some(conn)),
                        _ => Some(HOST),
                    };
                    let Some(to) = to else { continue };
                    let copies = 1 + usize::from(self.random.random_bool(self.weather.twice));
                    for _ in 0..copies {
                        if self.random.random_bool(self.weather.loss) {
                            continue;
                        }
                        let (least, most) = self.weather.delay;
                        let delay = self.random.random_range(least..=most);
                        let at = self.now + ms(delay);
                        self.flying.push((at, to, conn, message.to_bytes()));
                    }
                }
                Output::Close(conn) => self.cut(conn),
            }
        }
    }

    /// Each of the two ends learns that the connection is gone.
    fn cut(&mut self, conn: Conn) {
        // What is on its way arrives, because a close comes after it.
        let end = self.now + ms(200);
        for i in 1..self.nodes.len() {
            if self.nodes[i].conn == Some(conn) {
                let (now, rest): (Vec<_>, Vec<_>) = self
                    .flying
                    .drain(..)
                    .partition(|(at, _, c, _)| *c == conn && *at <= end);
                self.flying = rest;
                self.nodes[i].conn = None;
                for (_, to, _, bytes) in now {
                    self.nodes[to].session.received(conn, &bytes, self.now);
                }
                self.nodes[i].session.closed(conn, self.now);
                self.nodes[HOST].session.closed(conn, self.now);
            }
        }
    }

    /// The cable is out. The messages on their way are gone.
    fn pull(&mut self) {
        self.open = false;
        self.flying.clear();
        for i in 1..self.nodes.len() {
            if let Some(conn) = self.nodes[i].conn.take() {
                self.nodes[i].session.closed(conn, self.now);
                self.nodes[HOST].session.closed(conn, self.now);
            }
        }
    }

    fn run(&mut self, time: u64) {
        let end = self.now + ms(time);
        while self.now < end {
            self.step();
        }
    }

    fn command(&mut self, i: usize, command: Command) {
        self.nodes[i].session.command(command, self.now);
        self.collect(i);
    }

    fn play(&mut self, i: usize, text: &str) {
        let game = &self.nodes[i].session.table.game;
        let play = game.game().clone().play_uci(text).unwrap();
        self.command(i, Command::Act(Action::Play(play)));
    }

    /// Plays moves. The host is White.
    fn moves(&mut self, moves: &str, wait: u64) {
        for text in moves.split_whitespace() {
            let turn = self.nodes[HOST].session.table.turn();
            self.play(turn as usize, text);
            self.run(wait);
        }
    }

    /// Starts a program again from its disk.
    fn restart(&mut self, i: usize) {
        if let Some(conn) = self.nodes[GUEST].conn.take() {
            self.flying.clear();
            self.nodes[HOST + GUEST - i].session.closed(conn, self.now);
        }
        let saved = self.nodes[i].saved.clone().unwrap();
        self.nodes[i].session = Session::open(&saved, self.now).unwrap();
    }

    fn closed(&self, i: usize) -> Option<&Closed> {
        self.nodes[i].events.iter().find_map(|event| match event {
            Event::Closed(why) => Some(why),
            _ => None,
        })
    }

    fn ending(&self, i: usize) -> Option<(Option<Color>, Reason)> {
        let ending = self.nodes[i].session.table.game.ending();
        ending.map(|ending| (ending.winner, ending.reason))
    }

    fn left(&self, i: usize, side: Color) -> Duration {
        let board = self.nodes[i].session.board(self.now);
        board.game.left[usize::from(side.is_black())].unwrap()
    }

    fn check_same_record(&self) {
        let (host, guest) = (&self.nodes[HOST].session, &self.nodes[GUEST].session);
        assert_eq!(host.log, guest.log);
        assert_eq!(host.table.game.clocks(), guest.table.game.clocks());
        assert_eq!(host.table.game.ending(), guest.table.game.ending());
        assert_eq!(host.table.score, guest.table.score);
    }

    fn notices(&self, i: usize) -> Vec<&str> {
        let events = self.nodes[i].events.iter();
        events
            .filter_map(|event| match event {
                Event::Notice(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn two_programs_play_one_game_with_the_same_record() {
    let mut world = World::two(settings(Some("60+1")));
    world.run(200);
    let arrived = |i: usize, name: &str| Event::Arrived {
        who: Person {
            key: key(i),
            name: name.into(),
        },
        settings: settings(Some("60+1")),
    };
    assert_eq!(world.nodes[HOST].events, [arrived(GUEST, "Ben")]);
    assert_eq!(world.nodes[GUEST].events, [arrived(HOST, "Anna")]);
    world.run(5000);
    assert!(!world.nodes[HOST].session.table.plays(), "nobody agreed");
    world.command(GUEST, Command::Accept);
    world.run(200);
    let started = |color| Event::Started {
        number: 1,
        color: Some(color),
    };
    assert!(world.nodes[HOST].events.contains(&started(Color::White)));
    assert!(world.nodes[GUEST].events.contains(&started(Color::Black)));

    world.moves("f2f3 e7e5 g2g4 d8h4", 3000);
    for i in [HOST, GUEST] {
        assert_eq!(
            world.ending(i),
            Some((Some(Color::Black), Reason::Checkmate))
        );
    }
    world.check_same_record();
    // White thought for 2980 ms after the move of Black arrived.
    let clocks = world.nodes[HOST].session.table.game.clocks();
    assert_eq!(clocks[2], Some(ms(60_000 + 1000 - 2980)));
    let score = world.nodes[GUEST].session.table.score;
    assert_eq!((score.host, score.guest, score.games), (0, 2, 1));
}

#[test]
fn a_castling_of_chess960_is_the_same_for_the_two_persons() {
    let start = "1k2r3/8/8/8/8/8/8/R4K1R w HAe - 0 1";
    let mut world = World::playing(Settings {
        fen: Some(start.to_string()),
        ..settings(None)
    });
    world.play(HOST, "f1h1");
    world.run(1000);
    world.check_same_record();
    for i in [HOST, GUEST] {
        let fen = world.nodes[i].session.table.game.game().fen();
        assert_eq!(fen, "1k2r3/8/8/8/8/8/8/R4RK1 b e - 1 1");
    }
}

#[test]
fn the_color_comes_from_two_secrets() {
    let colors: Vec<_> = (0..20u8)
        .map(|seed| {
            let settings = Settings::default();
            let host = Session::host("A", settings, None, secrets(seed)).unwrap();
            let ticket = host.tickets().0;
            let guest = Session::guest("B", key(HOST), ticket, [9; 16]);
            let mut world = World::new(vec![host, guest]);
            world.run(100);
            world.command(GUEST, Command::Accept);
            world.run(100);
            world.check_same_record();
            world.nodes[HOST].session.table.host
        })
        .collect();
    assert!(colors.contains(&Color::White) && colors.contains(&Color::Black));
}

#[test]
fn the_guest_finds_a_host_that_changes_its_secret() {
    let mut world = World::two(Settings::default());
    world.run(200);
    world.nodes[HOST].session.secret = Secret([77; 16]);
    world.command(GUEST, Command::Accept);
    world.run(200);
    assert!(matches!(world.closed(GUEST), Some(Closed::Fault(why)) if why.contains("secret")));
    assert!(matches!(world.closed(HOST), Some(Closed::Accused(_))));
}

#[test]
fn draw_takeback_chat_and_next_game_operate_for_the_two_persons() {
    let mut world = World::playing(Settings {
        games: 3,
        ..settings(None)
    });
    world.moves("e2e4 e7e5", 100);
    for (asks, answers) in [(HOST, GUEST), (GUEST, HOST)] {
        world.command(asks, Command::Act(Action::OfferDraw));
        world.run(100);
        world.command(answers, Command::Act(Action::AnswerDraw(false)));
        world.run(100);
        world.command(asks, Command::Act(Action::AskTakeback));
        world.run(100);
        world.command(answers, Command::Act(Action::AnswerTakeback(false)));
        world.run(100);
    }
    world.command(GUEST, Command::Act(Action::AskTakeback));
    world.run(100);
    world.command(HOST, Command::Act(Action::AnswerTakeback(true)));
    world.run(100);
    assert_eq!(
        world.nodes[GUEST].session.table.game.game().moves().len(),
        1
    );
    world.check_same_record();

    world.command(HOST, Command::Chat("hello\nBen".into()));
    world.run(100);
    let text = |mine| Event::Chat {
        mine,
        text: "hello Ben".into(),
    };
    assert!(world.nodes[GUEST].events.contains(&text(false)));
    assert!(world.nodes[HOST].events.contains(&text(true)));
    world.command(HOST, Command::ShowChat(false));
    world.command(GUEST, Command::Chat("are you there?".into()));
    world.command(HOST, Command::Chat("no".into()));
    world.run(100);
    assert_eq!(world.notices(HOST), ["the chat is off"]);
    let chats = |world: &World, i: usize| {
        let events = world.nodes[i].events.iter();
        events
            .filter(|event| matches!(event, Event::Chat { .. }))
            .count()
    };
    assert_eq!((chats(&world, HOST), chats(&world, GUEST)), (1, 2));

    world.command(HOST, Command::Act(Action::Resign));
    world.run(100);
    // The two persons ask at the same time.
    world.command(HOST, Command::NextGame);
    world.command(GUEST, Command::NextGame);
    world.run(200);
    world.check_same_record();
    let table = &world.nodes[GUEST].session.table;
    assert_eq!((table.number, table.host), (2, Color::Black));
    world.play(GUEST, "d2d4");
    world.run(100);
    world.check_same_record();
    assert_eq!(world.nodes[HOST].session.table.game.game().moves().len(), 1);
}

#[test]
fn acts_that_cross_give_one_record() {
    // Each pair starts in one moment, and no program knows the other act.
    let play = |text: &str| {
        let mut game = imperator_core::Game::default();
        for text in "e2e4 e7e5".split_whitespace() {
            game.play_uci(text).unwrap();
        }
        Command::Act(Action::Play(game.play_uci(text).unwrap()))
    };
    let act = Command::Act;
    for (setup, host, guest) in [
        (None, play("g1f3"), act(Action::Resign)),
        (None, play("g1f3"), act(Action::OfferDraw)),
        (None, play("g1f3"), act(Action::AskTakeback)),
        (None, act(Action::OfferDraw), act(Action::OfferDraw)),
        (None, act(Action::Resign), act(Action::Resign)),
        (
            Some((HOST, Action::OfferDraw)),
            play("g1f3"),
            act(Action::AnswerDraw(true)),
        ),
        (
            Some((HOST, Action::AskTakeback)),
            play("g1f3"),
            act(Action::AnswerTakeback(true)),
        ),
        (
            Some((GUEST, Action::AskTakeback)),
            act(Action::AnswerTakeback(true)),
            act(Action::OfferDraw),
        ),
    ] {
        let mut world = World::playing(settings(Some("60+0")));
        world.moves("e2e4 e7e5", 100);
        if let Some((i, action)) = setup {
            world.command(i, Command::Act(action));
            world.run(100);
        }
        world.command(HOST, host.clone());
        world.command(GUEST, guest.clone());
        world.run(500);
        world.check_same_record();
        assert_eq!(world.closed(GUEST), None, "{host:?} and {guest:?}");
        assert_eq!(world.closed(HOST), None, "{host:?} and {guest:?}");
        assert!(world.nodes[GUEST].session.pending.is_empty());
    }
}

/// Plays a random game with offers, texts, and takebacks.
fn random_game(seed: u64, weather: Weather, cuts: bool) {
    let mut world = World::playing(settings(Some("600+1")));
    world.random = StdRng::seed_from_u64(seed);
    world.weather = weather;
    let mut cut = 0;
    for turn in 0..400 {
        let who = world.random.random_range(0..2);
        let session = &world.nodes[who].session;
        let mine = session.table.turn() as usize == who;
        let legal = session.table.game.game().position().legal_moves();
        let choice = world.random.random_range(0..40);
        let command = match choice {
            0 => Command::Act(Action::OfferDraw),
            1 => Command::Act(Action::AnswerDraw(false)),
            2 => Command::Act(Action::AskTakeback),
            3 => Command::Act(Action::AnswerTakeback(true)),
            4 => Command::Chat(format!("text {turn}")),
            5 if turn > 300 => Command::Act(Action::Resign),
            6..10 => Command::NextGame,
            _ if mine && !legal.is_empty() => {
                let i = world.random.random_range(0..legal.len());
                Command::Act(Action::Play(legal[i]))
            }
            _ => Command::ShowChat(true),
        };
        world.command(who, command);
        let wait = world.random.random_range(10..400);
        world.run(wait);
        if cuts && cut < 2 && world.random.random_bool(0.01) {
            cut += 1;
            world.pull();
            world.run(2000);
            world.open = true;
        }
    }
    // The network gets good again, and each program gets what it needs.
    world.weather = GOOD;
    world.run(5000);
    for i in [HOST, GUEST] {
        assert_eq!(world.closed(i), None, "seed {seed}");
    }
    world.check_same_record();
    assert!(world.nodes[HOST].session.log.len() > 60, "seed {seed}");
    assert!(world.nodes[GUEST].session.pending.is_empty());
}

#[test]
fn random_games_with_delay_give_the_same_record() {
    for seed in 0..10 {
        let weather = Weather {
            delay: (10, 500),
            ..GOOD
        };
        random_game(seed, weather, false);
    }
}

#[test]
fn random_games_with_loss_wrong_order_and_duplicates_give_the_same_record() {
    for seed in 0..20 {
        let weather = Weather {
            delay: (5, 150),
            loss: 0.15,
            twice: 0.15,
        };
        random_game(seed, weather, false);
    }
}

#[test]
fn random_games_with_lost_connections_give_the_same_record() {
    for seed in 0..20 {
        let weather = Weather {
            delay: (5, 60),
            loss: 0.05,
            twice: 0.05,
        };
        random_game(seed, weather, true);
    }
}

#[test]
fn the_clocks_stop_while_a_person_is_away() {
    let mut world = World::playing(settings(Some("60+0")));
    world.moves("e2e4 e7e5", 1000);
    world.pull();
    let before = world.left(HOST, Color::White);
    world.run(50_000);
    assert_eq!(world.left(HOST, Color::White), before);
    world.open = true;
    world.run(100);
    for i in [HOST, GUEST] {
        let lost = Event::Lost {
            wait: Some(AWAY_LIMIT),
        };
        assert!(world.nodes[i].events.contains(&lost));
        assert!(world.nodes[i].events.contains(&Event::Back));
    }
    world.moves("g1f3 b8c6", 100);
    world.check_same_record();
}

#[test]
fn a_person_who_stays_away_loses() {
    let mut world = World::playing(settings(Some("600+0")));
    world.moves("e2e4 e7e5", 100);
    world.pull();
    world.run(59_000);
    assert_eq!(world.closed(HOST), None);
    world.run(1100);
    assert_eq!(world.closed(HOST), Some(&Closed::TheyWereAway));
    let end = Some((Some(Color::White), Reason::Abandoned));
    assert_eq!(world.ending(HOST), end);
}

#[test]
fn the_third_time_away_ends_the_game() {
    let mut world = World::playing(settings(Some("600+0")));
    world.moves("e2e4 e7e5", 100);
    for _ in 0..2 {
        world.pull();
        world.run(1000);
        world.open = true;
        world.run(1000);
        assert_eq!(world.closed(HOST), None);
    }
    world.pull();
    world.run(100);
    assert_eq!(world.closed(HOST), Some(&Closed::TheyWereAway));
}

#[test]
fn only_the_person_who_started_again_was_away() {
    let mut world = World::playing(settings(Some("600+0")));
    world.moves("e2e4 e7e5", 100);
    for _ in 0..2 {
        world.restart(GUEST);
        world.run(1000);
    }
    let table = &world.nodes[HOST].session.table;
    assert_eq!(table.times_away(Party::Guest), 2);
    assert_eq!(table.times_away(Party::Host), 0);
    // The host ends the game now, and the guest hears it when it comes back.
    world.pull();
    world.run(100);
    assert_eq!(world.closed(HOST), Some(&Closed::TheyWereAway));
    assert_eq!(world.closed(GUEST), None);
    world.open = true;
    world.run(500);
    assert_eq!(world.closed(GUEST), Some(&Closed::YouWereAway));
    assert_eq!(world.ending(HOST), world.ending(GUEST));
}

#[test]
fn each_program_continues_after_a_restart_at_each_move() {
    let moves: Vec<_> = "f2f3 e7e5 g2g4 d8h4".split_whitespace().collect();
    for who in [HOST, GUEST] {
        for stop in 0..moves.len() {
            let mut world = World::playing(settings(Some("60+1")));
            world.moves(&moves[..stop].join(" "), 500);
            world.restart(who);
            world.run(500);
            world.moves(&moves[stop..].join(" "), 500);
            assert_eq!(world.closed(who), None, "{who} after {stop} moves");
            world.check_same_record();
            let end = Some((Some(Color::Black), Reason::Checkmate));
            assert_eq!(world.ending(who), end);
        }
    }
}

#[test]
fn a_move_that_the_network_lost_arrives_after_a_restart() {
    let mut world = World::playing(settings(Some("60+0")));
    world.moves("e2e4", 500);
    world.play(GUEST, "e7e5");
    // The message did not go away before the program stopped.
    world.restart(GUEST);
    world.run(500);
    assert_eq!(world.nodes[HOST].session.table.game.game().moves().len(), 2);
    world.check_same_record();
}

#[test]
fn the_clock_of_a_program_that_started_again_does_not_go_back() {
    let mut world = World::playing(settings(Some("600+0")));
    world.moves("e2e4 e7e5", 100);
    world.run(60_000);
    // The last save of the host has no time for this move.
    let mut saved = world.nodes[HOST].saved.clone().unwrap();
    saved = {
        let mut value = serde_json::to_value(&saved).unwrap();
        let at = value["at"].as_u64().unwrap();
        value["at"] = (at - 60_000).into();
        serde_json::from_value(value).unwrap()
    };
    world.nodes[HOST].saved = Some(saved);
    world.restart(HOST);
    world.run(1000);
    assert_eq!(world.closed(GUEST), None);
    let left = world.left(HOST, Color::White);
    assert!((secs(537)..secs(541)).contains(&left), "{left:?}");
}

#[test]
fn a_saved_link_of_a_later_form_is_refused() {
    let mut world = World::playing(settings(None));
    world.moves("e2e4", 100);
    let saved = world.nodes[HOST].saved.clone().unwrap();
    let mut value = serde_json::to_value(&saved).unwrap();
    value["form"] = 2.into();
    let later = serde_json::from_value(value).unwrap();
    assert!(Session::open(&later, secs(0)).is_err());
}

#[test]
fn time_ends_the_game_on_the_two_computers() {
    for moves in ["e2e4 e7e5", "e2e4 e7e5 g1f3"] {
        let mut world = World::playing(settings(Some("10+0")));
        world.moves(moves, 100);
        world.run(12_000);
        let winner = match moves.split_whitespace().count() {
            2 => Color::Black,
            _ => Color::White,
        };
        let end = Some((Some(winner), Reason::Time));
        assert_eq!(world.ending(HOST), end);
        world.check_same_record();
    }
}

#[test]
fn a_small_delay_costs_no_time_and_a_large_one_does() {
    for (delay, cost) in [(300, 0), (2000, 1020)] {
        let mut world = World::playing(settings(Some("60+0")));
        world.moves("e2e4 e7e5 g1f3", 20);
        world.weather.delay = (delay, delay);
        world.run(4000);
        world.play(GUEST, "b8c6");
        world.run(4500);
        world.check_same_record();
        let clocks = world.nodes[GUEST].session.table.game.clocks();
        let used = secs(60) - clocks[3].unwrap();
        let expected = ms(4000 + cost);
        assert!(
            used.abs_diff(expected) <= ms(30),
            "{delay} ms: {used:?} is not {expected:?}"
        );
    }
}

impl World {
    /// Gives a message to a node, as if the other program sent it.
    fn forge(&mut self, to: usize, message: &Message) {
        let conn = self.nodes[GUEST].conn.unwrap();
        self.nodes[to]
            .session
            .received(conn, &message.to_bytes(), self.now);
        self.run(200);
    }

    fn next_entry(&self) -> u32 {
        count(self.nodes[GUEST].session.log.len())
    }
}

fn fault(world: &World, i: usize, part: &str) {
    match world.closed(i) {
        Some(Closed::Fault(why)) if why.contains(part) => {}
        other => panic!("{other:?} has no {part:?}"),
    }
}

#[test]
fn an_illegal_move_of_the_guest_stops_the_link() {
    for (act, part) in [
        (Act::Play("e7e4".into()), "e7e4 is not legal"),
        (Act::AnswerDraw(true), "no offer"),
    ] {
        let mut world = World::playing(settings(None));
        world.moves("e2e4", 100);
        let seen = world.next_entry();
        let request = Message::Request {
            n: 1,
            seen,
            spent: 0,
            act,
        };
        world.forge(HOST, &request);
        fault(&world, HOST, part);
        let told = world.closed(GUEST);
        assert!(matches!(told, Some(Closed::Accused(why)) if why.contains(part)));
        // The game has no result, because it is not complete.
        assert_eq!(world.ending(HOST), None);
    }
}

#[test]
fn the_guest_does_not_trust_the_host() {
    let act = |by, act, request| Entry::Act {
        by,
        spent: 0,
        act,
        request,
    };
    let play = |text: &str| Act::Play(text.into());
    for (entry, part) in [
        (act(Party::Host, play("e2e5"), None), "not legal"),
        (act(Party::Guest, Act::Resign, Some(1)), "did not do"),
        (act(Party::Guest, Act::Resign, None), "wrong person"),
        (act(Party::Host, play("e2e4"), Some(1)), "wrong person"),
        (Entry::Late { request: 4 }, "does not exist"),
        (Entry::Flag, "no clock runs"),
        (Entry::Hidden, "hides"),
    ] {
        let mut world = World::playing(settings(None));
        let n = world.next_entry();
        world.forge(GUEST, &Message::Entry { n, entry });
        fault(&world, GUEST, part);
    }
}

#[test]
fn a_host_cannot_change_the_clocks() {
    let start = || {
        let mut world = World::playing(settings(Some("300+0")));
        world.moves("e2e4 e7e5", 100);
        world
    };
    // The host says that it thought for no time.
    let mut world = start();
    world.run(20_000);
    let lie = |spent| Entry::Act {
        by: Party::Host,
        spent,
        act: Act::Play("g1f3".into()),
        request: None,
    };
    let n = world.next_entry();
    let entry = lie(0);
    world.forge(GUEST, &Message::Entry { n, entry });
    fault(&world, GUEST, "clocks");

    // The host says that the guest has no more time.
    let mut world = start();
    world.moves("g1f3", 1000);
    let n = world.next_entry();
    let entry = Entry::Flag;
    world.forge(GUEST, &Message::Entry { n, entry });
    fault(&world, GUEST, "clocks");

    // The host has no more time and says nothing.
    let mut world = start();
    world.nodes[HOST].session.clock.set(ms(0), false, world.now);
    world.run(316_000);
    fault(&world, GUEST, "no more time");
}

#[test]
fn only_the_invited_person_can_play() {
    let session = || Session::host("Anna", settings(None), None, secrets(1)).unwrap();
    let ticket = session().tickets().0;
    let guest = |ticket| Session::guest("Ben", key(HOST), ticket, [9; 16]);
    for wrong in [None, Some([0; 16])] {
        let mut world = World::new(vec![session(), guest(wrong)]);
        world.run(100);
        assert_eq!(world.closed(GUEST), Some(&Closed::Refused));
        assert!(world.nodes[HOST].events.is_empty());
    }
    // Two persons have the same invite.
    let mut world = World::new(vec![session(), guest(ticket), guest(ticket)]);
    world.run(100);
    world.command(GUEST, Command::Accept);
    world.run(100);
    assert_eq!(world.closed(2), Some(&Closed::Refused));
    assert!(world.nodes[GUEST].session.table.plays());

    // A friend needs no ticket, and a different person cannot use it.
    for (friend, plays) in [(key(GUEST), true), (key(7), false)] {
        let host = Session::host("Anna", settings(None), Some(friend), secrets(1)).unwrap();
        let mut world = World::new(vec![host, guest(None)]);
        world.run(100);
        assert_eq!(world.closed(GUEST).is_none(), plays);
    }
}

#[test]
fn two_versions_say_so_and_do_not_guess() {
    let mut world = World::two(settings(None));
    world.open = false;
    world.nodes[HOST].session.visited(1, key(GUEST), secs(0));
    let hello = br#"{"is":"hello","version":7,"a new field":[]}"#;
    world.nodes[HOST].session.received(1, hello, secs(0));
    let mut told = Vec::new();
    while let Some(output) = world.nodes[HOST].session.take_output() {
        told.push(output);
    }
    let why = Bye::Version(crate::wire::VERSION);
    assert_eq!(told[0], Output::Send(1, Message::Bye { why }));
    assert_eq!(told[1], Output::Close(1));
    let text = |output: &Output| format!("{output:?}").contains("1 here, 7 there");
    assert!(text(&told[2]));

    let mut guest = Session::guest("Ben", key(HOST), None, [9; 16]);
    guest.connected(1, secs(0));
    guest.received(1, br#"{"is":"welcome","version":7}"#, secs(0));
    let closed = std::iter::from_fn(|| guest.take_output()).any(|output| text(&output));
    assert!(closed && guest.is_closed());
}

#[test]
fn a_friend_watches_with_a_delay() {
    let settings = Settings {
        watch: Some(secs(5)),
        ..settings(Some("60+0"))
    };
    let host = Session::host("Anna", settings, None, secrets(1)).unwrap();
    let (play, watch) = host.tickets();
    let guest = Session::guest("Ben", key(HOST), play, [9; 16]);
    let watcher = Session::watcher("Carl", key(HOST), watch.unwrap());
    let stranger = Session::watcher("Dora", key(HOST), [0; 16]);
    let mut world = World::new(vec![host, guest, watcher, stranger]);
    world.run(100);
    world.command(GUEST, Command::Accept);
    world.run(100);
    world.command(GUEST, Command::Chat("a secret".into()));
    world.moves("e2e4 e7e5 g1f3", 1000);
    let moves = |world: &World| world.nodes[2].session.table.game.game().moves().len();
    assert_eq!(world.closed(3), Some(&Closed::Refused));
    assert_eq!(moves(&world), 0);
    for i in [HOST, GUEST] {
        assert!(world.nodes[i].events.contains(&Event::Watchers(1)));
    }
    world.run(3500);
    assert_eq!(moves(&world), 2);
    // The connection of the person who watches is lost for a short time.
    let conn = world.nodes[2].conn.unwrap();
    world.cut(conn);
    world.run(5000);
    assert_eq!(moves(&world), 3);
    let texts = format!("{:?}", world.nodes[2].session.log);
    assert!(!texts.contains("a secret") && texts.contains("Hidden"));
    world.command(2, Command::Act(Action::Resign));
    assert_eq!(world.notices(2), ["you only watch this game"]);
    assert!(world.nodes[HOST].session.table.plays());

    world.command(GUEST, Command::Leave);
    world.run(6000);
    assert_eq!(world.closed(HOST), Some(&Closed::TheyLeft));
    let end = Some((Some(Color::White), Reason::Abandoned));
    assert_eq!((world.ending(HOST), world.ending(GUEST)), (end, end));
}

#[test]
fn an_invite_has_the_purpose() {
    let host = crate::Address::of(key(HOST));
    let invite = crate::Invite::new(Purpose::Watch, [1; 16], host);
    assert_eq!(invite.purpose(), Purpose::Watch);
}

#[test]
fn too_many_texts_do_not_arrive() {
    let mut world = World::playing(settings(None));
    for i in 0..30 {
        world.command(GUEST, Command::Chat(format!("{i}")));
    }
    world.run(500);
    assert_eq!(world.nodes[HOST].session.log.len(), 1 + CHATS);
    assert_eq!(world.notices(GUEST).len(), 30 - CHATS);
}

#[test]
fn random_data_never_causes_a_panic() {
    let mut random = StdRng::seed_from_u64(5);
    let samples: Vec<Vec<u8>> = {
        let mut world = World::playing(settings(Some("60+0")));
        world.moves("e2e4 e7e5 g1f3", 100);
        let entries = world.nodes[HOST].session.log.iter().enumerate();
        let mut all: Vec<_> = entries
            .map(|(n, entry)| Message::Entry {
                n: count(n),
                entry: entry.clone(),
            })
            .collect();
        all.push(Message::Again { from: 0 });
        all.push(Message::Again { from: u32::MAX });
        all.push(Message::Ping {
            count: u32::MAX,
            have: u32::MAX,
            watchers: 255,
        });
        for act in [Act::NextGame, Act::AnswerTakeback(true), Act::Resign] {
            all.push(Message::Request {
                n: 1,
                seen: 1,
                spent: u64::MAX,
                act,
            });
        }
        all.push(Message::Entry {
            n: 2,
            entry: Entry::Back {
                missing: crate::wire::Missing::Both,
                elapsed: u64::MAX,
            },
        });
        all.iter().map(Message::to_bytes).collect()
    };
    for round in 0..3000 {
        let mut world = World::playing(settings(Some("60+0")));
        if round % 2 == 0 {
            world.moves("e2e4 e7e5", 100);
        }
        for _ in 0..4 {
            let mut bytes = samples[random.random_range(0..samples.len())].clone();
            for _ in 0..random.random_range(0..3) {
                let i = random.random_range(0..bytes.len());
                bytes[i] = random.random_range(b'0'..=b'}');
            }
            let to = random.random_range(0..2);
            if let Some(conn) = world.nodes[GUEST].conn {
                world.nodes[to].session.received(conn, &bytes, world.now);
            }
        }
        world.run(50);
        let _ = world.nodes[HOST].session.board(world.now);
        let _ = world.nodes[GUEST].session.board(world.now);
    }
}
