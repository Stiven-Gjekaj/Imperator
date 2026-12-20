//! Two programs on one computer with real connections. No test uses a public
//! relay or a public lookup.

use std::time::Instant;

use imperator_match::{Action, Reason};
use shakmaty::Color;

use super::*;
use crate::session::Board;
use crate::wire::FirstColor;

const WAIT: Duration = Duration::from_secs(20);

struct Player {
    link: Link,
    identity: Identity,
    board: Option<Board>,
    saved: Option<Box<SavedLink>>,
}

impl Player {
    fn open(config: Config, start: Start) -> Player {
        let identity = config.identity.clone();
        Player {
            link: open(config, start).unwrap(),
            identity,
            board: None,
            saved: None,
        }
    }

    /// Reads events until one of them gives an answer.
    fn until<T>(&mut self, mut answer: impl FnMut(&Event) -> Option<T>) -> T {
        let end = Instant::now() + WAIT;
        let mut seen = Vec::new();
        loop {
            let Ok(event) = self.link.events.recv_deadline(end) else {
                panic!("the event did not come after {seen:?}");
            };
            if let Event::Board(board) = &event {
                self.board = Some((**board).clone());
            }
            if let Event::Save(saved) = &event {
                self.saved = Some(saved.clone());
            }
            if let Some(answer) = answer(&event) {
                return answer;
            }
            seen.push(event);
        }
    }

    fn until_moves(&mut self, moves: usize) -> Board {
        let now = self.board.clone();
        if let Some(board) = now.filter(|board| board.game.moves.len() == moves) {
            return board;
        }
        self.until(|event| match event {
            Event::Board(board) if board.game.moves.len() == moves => Some((**board).clone()),
            _ => None,
        })
    }

    fn send(&self, command: Command) {
        self.link.commands.send(command).unwrap();
    }

    fn play(&self, text: &str) {
        let board = self.board.as_ref().unwrap();
        let game = imperator_match::Match::open(&board.game).unwrap();
        let play = game.game().clone().play_uci(text).unwrap();
        self.send(Command::Act(Action::Play(play)));
    }
}

fn config(name: &str) -> Config {
    Config {
        network: Network::Local,
        ..Config::new(Identity::new(), name)
    }
}

fn settings() -> Settings {
    Settings {
        control: Some("300+2".parse().unwrap()),
        first: FirstColor::HostIsWhite,
        watch: Some(Duration::from_millis(500)),
        ..Settings::default()
    }
}

fn host(config: Config) -> (Player, Invite, Invite) {
    let start = Start::Host {
        settings: settings(),
        friend: None,
    };
    let mut host = Player::open(config, start);
    let (play, watch) = host.until(|event| match event {
        Event::Invite { play, watch } => Some((play.clone().unwrap(), watch.clone().unwrap())),
        _ => None,
    });
    // The invite goes through a message as text.
    let copy = |invite: Invite| invite.to_string().parse().unwrap();
    (host, copy(play), copy(watch))
}

fn accept(host: &mut Player, guest: &mut Player) {
    guest.until(|event| matches!(event, Event::Arrived { .. }).then_some(()));
    guest.send(Command::Accept);
    host.until_moves(0);
    guest.until_moves(0);
}

/// Plays moves in turn. `first` is the number of moves that are there.
fn play(white: &mut Player, black: &mut Player, moves: &str, first: usize) {
    for (i, text) in moves.split_whitespace().enumerate() {
        let i = first + i;
        if i.is_multiple_of(2) {
            white.play(text);
        } else {
            black.play(text);
        }
        white.until_moves(i + 1);
        black.until_moves(i + 1);
    }
}

#[test]
fn two_programs_play_a_game_and_a_friend_watches() {
    let (mut host, invite, watch) = host(config("Anna"));
    let mut guest = Player::open(config("Ben"), Start::Join(invite));
    accept(&mut host, &mut guest);
    let mut watcher = Player::open(config("Carl"), Start::Join(watch));
    play(&mut host, &mut guest, "f2f3 e7e5 g2g4 d8h4", 0);
    for player in [&mut host, &mut guest, &mut watcher] {
        let board = player.until(|event| match event {
            Event::Board(board) if board.game.ending.is_some() => Some(board.clone()),
            _ => None,
        });
        let end = Some(("black".to_string(), Reason::Checkmate));
        assert_eq!(board.game.ending, end);
        assert_eq!(board.score.guest, 2);
    }
    assert_eq!(watcher.board.unwrap().color, None);
    let (host, guest) = (host.board.unwrap(), guest.board.unwrap());
    assert_eq!(host.color, Some(Color::White));
    assert_eq!(guest.color, Some(Color::Black));
    assert_eq!(host.game.clocks, guest.game.clocks);
}

#[test]
fn a_game_continues_after_the_connection_is_lost() {
    let (mut host, invite, _) = host(config("Anna"));
    let mut guest = Player::open(config("Ben"), Start::Join(invite));
    accept(&mut host, &mut guest);
    play(&mut host, &mut guest, "e2e4 e7e5", 0);
    for (i, who) in ["guest", "host"].into_iter().enumerate() {
        let player = if who == "guest" { &guest } else { &host };
        player.send(Command::Cut);
        for player in [&mut host, &mut guest] {
            player.until(|event| matches!(event, Event::Lost { .. }).then_some(()));
            player.until(|event| matches!(event, Event::Back).then_some(()));
        }
        let moves = ["g1f3 b8c6", "f1b5 a7a6"][i];
        play(&mut host, &mut guest, moves, 2 + 2 * i);
    }
    let (host, guest) = (host.board.unwrap().game, guest.board.unwrap().game);
    assert_eq!((host.moves, host.clocks), (guest.moves, guest.clocks));
}

#[test]
fn a_game_continues_after_each_program_starts_again() {
    let (mut host, invite, _) = host(config("Anna"));
    let mut guest = Player::open(config("Ben"), Start::Join(invite));
    accept(&mut host, &mut guest);
    play(&mut host, &mut guest, "e2e4 e7e5", 0);

    let again = |player: Player| {
        let mut player = player;
        while let Ok(event) = player.link.events.try_recv() {
            if let Event::Save(saved) = event {
                player.saved = Some(saved);
            }
        }
        let config = Config {
            identity: player.identity.clone(),
            ..config("x")
        };
        let text = serde_json::to_string(&player.saved.unwrap()).unwrap();
        drop(player.link);
        let saved = serde_json::from_str(&text).unwrap();
        Player::open(config, Start::Continue(saved))
    };
    let mut guest = again(guest);
    guest.until(|event| matches!(event, Event::Back).then_some(()));
    host.until(|event| matches!(event, Event::Back).then_some(()));
    play(&mut host, &mut guest, "g1f3 b8c6", 2);

    let mut host = again(host);
    host.until(|event| matches!(event, Event::Back).then_some(()));
    guest.until(|event| matches!(event, Event::Back).then_some(()));
    play(&mut host, &mut guest, "f1b5 a7a6", 4);
}

#[test]
fn a_friend_comes_with_no_invite() {
    let (mut anna, ben) = (config("Anna"), config("Ben"));
    let free = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    anna.port = Some(port);
    let mut address = Address::of(anna.identity.key());
    address.0 = address.0.with_ip_addr(([127, 0, 0, 1], port).into());
    let start = Start::Host {
        settings: Settings::default(),
        friend: Some(ben.identity.key()),
    };
    let mut host = Player::open(anna, start);
    host.until(|event| {
        let none = Event::Invite {
            play: None,
            watch: None,
        };
        (*event == none).then_some(())
    });
    let mut guest = Player::open(ben, Start::Friend(address));
    let seen = host.until(|event| match event {
        Event::Address(address) => Some(address.clone()),
        _ => None,
    });
    assert_eq!(seen.key(), guest.identity.key());
    assert!(seen.0.ip_addrs().next().is_some());
    accept(&mut host, &mut guest);
    guest.send(Command::Leave);
    assert_eq!(closed(&mut host), Closed::TheyLeft);
}

fn closed(player: &mut Player) -> Closed {
    player.until(|event| match event {
        Event::Closed(why) => Some(why.clone()),
        _ => None,
    })
}

#[test]
fn a_relay_carries_the_game_and_hides_the_addresses() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let relay = runtime.block_on(iroh::test_utils::run_relay_server());
    let (_, url, _server) = relay.unwrap();
    let hidden = |name| Config {
        network: Network::Relay(url.to_string()),
        relay_only: true,
        // A port must not open a direct connection.
        port: Some(0),
        trust_each_relay: true,
        ..config(name)
    };
    let (mut host, invite, _) = host(hidden("Anna"));
    assert_eq!(invite.address.0.ip_addrs().count(), 0);
    assert_eq!(invite.address.0.relay_urls().collect::<Vec<_>>(), [&url]);
    let mut guest = Player::open(hidden("Ben"), Start::Join(invite));
    let seen = host.until(|event| match event {
        Event::Address(address) => Some(address.clone()),
        _ => None,
    });
    assert_eq!(seen.0.ip_addrs().count(), 0, "{seen:?}");
    accept(&mut host, &mut guest);
    play(&mut host, &mut guest, "e2e4 e7e5 g1f3", 0);
}

#[test]
fn a_link_with_a_relay_only_opens_no_direct_socket() {
    let hidden = Config {
        network: Network::Public,
        relay_only: true,
        ..config("Anna")
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        // This does not wait for a relay.
        let endpoint = bind(&hidden, Some(40_000)).await.unwrap();
        assert_eq!(endpoint.bound_sockets(), []);
        endpoint.close().await;
    });
}

#[test]
fn a_visitor_with_random_data_does_not_stop_the_host() {
    let (mut host, invite, _) = host(config("Anna"));
    let address = invite.address.0.clone();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let endpoint = bind(&config("Mallory"), None).await.unwrap();
        for data in [&[0xff; 9000][..], &[0, 2, b'{', b'}'], &[0, 0], &[7]] {
            let mut pipe = connect(&endpoint, address.clone()).await.unwrap();
            let _ = pipe.send.write_all(data).await;
            let _ = pipe.send.finish();
            let answer = timeout(WAIT, read(&mut pipe.receive)).await.unwrap();
            if let Ok(answer) = answer {
                let message = Message::parse(&answer).unwrap();
                assert!(matches!(message, Message::Bye { .. }), "{message:?}");
            }
        }
        endpoint.close().await;
    });
    let mut guest = Player::open(config("Ben"), Start::Join(invite));
    accept(&mut host, &mut guest);
}

#[test]
fn a_wrong_start_gives_an_error_immediately() {
    let anna = config("Anna");
    let error = |config: Config, start| open(config, start).unwrap_err();
    let own = Start::Friend(Address::of(anna.identity.key()));
    assert!(matches!(error(anna.clone(), own), LinkError::Own));
    let host = |settings| Start::Host {
        settings,
        friend: None,
    };
    let bad = Settings {
        games: 0,
        ..Settings::default()
    };
    assert!(matches!(
        error(anna.clone(), host(bad)),
        LinkError::Settings(_)
    ));
    let hidden = Config {
        relay_only: true,
        ..anna.clone()
    };
    let start = host(Settings::default());
    assert!(matches!(error(hidden, start), LinkError::NoRelay));
    for url in ["", "relay", "ftp://relay.example"] {
        let config = Config {
            network: Network::Relay(url.into()),
            ..anna.clone()
        };
        let start = host(Settings::default());
        assert!(matches!(error(config, start), LinkError::Relay), "{url}");
    }
}

#[test]
fn the_threads_stop_when_the_window_drops_the_link() {
    let (host, _, _) = host(config("Anna"));
    let Link { commands, events } = host.link;
    drop(commands);
    let end = Instant::now() + WAIT;
    loop {
        match events.recv_deadline(end) {
            Ok(_) => {}
            Err(error) => {
                // The thread owned the other end of the channel.
                assert_eq!(error, channel::RecvTimeoutError::Disconnected);
                break;
            }
        }
    }
}
