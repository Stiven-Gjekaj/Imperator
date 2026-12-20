use super::*;

const SECOND: Duration = Duration::from_secs(1);

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn game(fen: Option<&str>, control: Option<&str>) -> Match {
    let start = fen.map_or_else(Game::default, |fen| Game::from_fen(fen).unwrap());
    let control = control.map(|text| text.parse().unwrap());
    Match::new(start, ByColor::new_with(|_| control))
}

/// Plays moves in UCI notation, one each second from `start`.
fn play(game: &mut Match, moves: &str, start: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for (i, text) in moves.split_whitespace().enumerate() {
        let mut copy = game.game().clone();
        let m = copy.play_uci(text).unwrap();
        let side = game.turn();
        events = game
            .act(side, Action::Play(m), at(start + i as u64))
            .unwrap();
    }
    events
}

fn ending(winner: Option<Color>, reason: Reason) -> Option<Ending> {
    Some(Ending { winner, reason })
}

#[test]
fn finds_each_result_on_the_board() {
    let white = Some(Color::White);
    let black = Some(Color::Black);
    let shuffle = "g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8";
    for (fen, moves, winner, reason) in [
        (None, "f2f3 e7e5 g2g4 d8h4", black, Reason::Checkmate),
        (None, shuffle, None, Reason::Repetition),
        (
            Some("7k/8/8/6Q1/8/8/8/K7 w - - 0 1"),
            "g5g6",
            None,
            Reason::Stalemate,
        ),
        (
            Some("7k/8/8/8/8/8/1p6/K7 w - - 0 1"),
            "a1b2",
            None,
            Reason::Material,
        ),
        (
            Some("7k/8/8/8/8/8/R7/K7 w - - 99 80"),
            "a2a3",
            None,
            Reason::FiftyMoves,
        ),
        (
            Some("7k/8/6K1/8/8/8/8/R7 w - - 0 1"),
            "a1a8",
            white,
            Reason::Checkmate,
        ),
    ] {
        let mut game = game(fen, None);
        let events = play(&mut game, moves, 0);
        assert_eq!(game.ending(), ending(winner, reason), "{moves}");
        assert_eq!(events.last(), Some(&Event::Ended(game.ending().unwrap())));
        let error = game.act(Color::White, Action::Resign, at(99)).unwrap_err();
        assert!(matches!(error, MatchError::Over));
    }
}

#[test]
fn the_clock_runs_after_two_moves_and_adds_the_increment() {
    let mut game = game(None, Some("60+2"));
    play(&mut game, "e2e4", 50);
    assert_eq!(game.left(Color::Black, at(500)), Some(at(60)));
    play(&mut game, "e7e5", 500);
    assert_eq!(game.left(Color::White, at(510)), Some(at(50)));
    play(&mut game, "g1f3", 510);
    assert_eq!(game.left(Color::White, at(520)), Some(at(52)));
    assert_eq!(game.left(Color::Black, at(520)), Some(at(50)));
    assert_eq!(game.clocks(), [Some(at(60)), Some(at(60)), Some(at(52))]);
}

#[test]
fn a_side_with_no_time_loses_if_the_other_side_can_win() {
    let mut first = game(None, Some("60+0"));
    play(&mut first, "e2e4 e7e5", 0);
    assert_eq!(first.tick(at(60)), None);
    let lost = ending(Some(Color::Black), Reason::Time);
    assert_eq!(first.tick(at(61)), lost.map(Event::Ended));
    assert_eq!(first.tick(at(62)), None);

    let fen = "7k/8/8/8/8/8/P7/K7 w - - 0 1";
    let mut second = game(Some(fen), Some("60+0"));
    play(&mut second, "a2a3 h8h7", 0);
    second.tick(at(100));
    assert_eq!(second.ending(), ending(None, Reason::Time));
}

#[test]
fn a_late_move_loses_on_time() {
    let mut game = game(None, Some("10+0"));
    play(&mut game, "e2e4 e7e5", 0);
    let events = play(&mut game, "g1f3", 30);
    assert_eq!(events.len(), 1);
    assert_eq!(game.ending(), ending(Some(Color::Black), Reason::Time));
    assert_eq!(game.game().moves().len(), 2);
}

#[test]
fn only_the_other_side_answers_an_offer() {
    let (white, black) = (Color::White, Color::Black);
    let mut game = game(None, None);
    play(&mut game, "e2e4", 0);
    game.act(white, Action::OfferDraw, SECOND).unwrap();
    assert!(game.act(white, Action::AnswerDraw(true), SECOND).is_err());
    assert_eq!(game.draw_offer(), Some(white));
    // A move declines the offer.
    play(&mut game, "e7e5", 2);
    assert_eq!(game.draw_offer(), None);
    game.act(white, Action::OfferDraw, SECOND).unwrap();
    game.act(black, Action::OfferDraw, SECOND).unwrap();
    assert_eq!(game.ending(), ending(None, Reason::Agreement));
}

#[test]
fn a_takeback_gives_the_time_back() {
    let (white, black) = (Color::White, Color::Black);
    let mut game = game(None, Some("60+0"));
    assert!(game.act(white, Action::AskTakeback, at(0)).is_err());
    play(&mut game, "e2e4 e7e5", 0);
    play(&mut game, "g1f3", 21);
    assert_eq!(game.left(white, at(21)), Some(at(40)));
    game.act(white, Action::AskTakeback, at(22)).unwrap();
    let events = game.act(black, Action::AnswerTakeback(true), at(23));
    assert_eq!(events.unwrap(), [Event::TakenBack(2)]);
    assert_eq!(game.left(white, at(23)), Some(at(60)));
    assert_eq!(game.left(white, at(33)), Some(at(50)));
    // White is on move, so the last own move is two moves back.
    assert_eq!(game.before_last_move_of(white), Some(0));
    assert_eq!(game.before_last_move_of(black), Some(1));
}

#[test]
fn a_pause_stops_the_clock() {
    let mut game = game(None, Some("60+0"));
    play(&mut game, "e2e4 e7e5", 0);
    game.pause(at(11));
    assert_eq!(game.tick(at(900)), None);
    game.resume(at(1000));
    assert_eq!(game.left(Color::White, at(1010)), Some(at(40)));
}

#[test]
fn a_game_continues_after_a_crash_at_each_move() {
    let moves: Vec<_> = "f2f3 e7e5 g2g4 d8h4".split_whitespace().collect();
    for stop in 0..=moves.len() {
        let mut game = game(None, Some("60+1"));
        play(&mut game, &moves[..stop].join(" "), 0);
        let text = serde_json::to_string(&game.save(at(20))).unwrap();
        let saved: Saved = serde_json::from_str(&text).unwrap();
        let mut open = Match::open(&saved).unwrap();
        assert_eq!(open.save(at(0)), saved);
        open.resume(at(0));
        play(&mut open, &moves[stop..].join(" "), 0);
        let lost = ending(Some(Color::Black), Reason::Checkmate);
        assert_eq!(open.ending(), lost, "a crash after {stop} moves");
    }
}

#[test]
fn a_game_from_an_opening_keeps_the_clocks_of_its_own_moves() {
    let mut opening = Game::default();
    opening.play_uci("e2e4").unwrap();
    opening.play_uci("c7c5").unwrap();
    let control: TimeControl = "60+0".parse().unwrap();
    let mut game = Match::new(opening, ByColor::new_with(|_| Some(control)));
    game.resume(at(0));
    let knight = game.game().clone().play_uci("g1f3").unwrap();
    game.act(Color::White, Action::Play(knight), at(10))
        .unwrap();
    assert_eq!(game.clocks(), [Some(at(60)), Some(at(60)), Some(at(50))]);
    let saved = game.save(at(12));
    let open = Match::open(&saved).unwrap();
    assert_eq!(open.save(at(0)), saved);
    assert_eq!(open.left(Color::Black, at(0)), Some(at(58)));
    game.act(Color::White, Action::AskTakeback, at(12)).unwrap();
    game.act(Color::Black, Action::AnswerTakeback(true), at(12))
        .unwrap();
    assert_eq!(game.game().moves().len(), 2);
    assert_eq!(game.left(Color::White, at(12)), Some(at(60)));
}

#[test]
fn a_damaged_game_gives_an_error() {
    let mut saved = game(None, None).save(at(0));
    saved.moves.push("e2e5".into());
    assert!(matches!(Match::open(&saved), Err(MatchError::Clocks)));
    saved.clocks.push(None);
    assert!(matches!(Match::open(&saved), Err(MatchError::Game(_))));
}
