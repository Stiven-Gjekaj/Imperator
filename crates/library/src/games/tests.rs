use imperator_match::{Action, Match, TimeControl};
use shakmaty::ByColor;
use std::time::Duration;

use super::*;
use crate::testing::{Folder, finished, library, new, running, saved};

fn positions(library: &Library, id: i64) -> Vec<(i64, usize)> {
    let sql = "SELECT key, ply FROM positions WHERE game = ?1 ORDER BY ply";
    let mut query = library.db.prepare(sql).unwrap();
    let rows = query.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)));
    rows.unwrap().map(Result::unwrap).collect()
}

fn expected(moves: &str) -> Vec<(i64, usize)> {
    let game = replay(0, &saved("").fen, moves).unwrap();
    let positions = game.positions().iter().enumerate();
    positions
        .map(|(ply, position)| (key(position) as i64, ply))
        .collect()
}

/// The value is not closed, as after a crash. A second connection reads only
/// what is in the file.
#[test]
fn a_game_continues_after_a_crash_at_each_move() {
    let folder = Folder::new("crash");
    let path = folder.path().join("library.db");
    let mut library = Library::open(&path).unwrap();
    let control = TimeControl {
        start: Duration::from_secs(60),
        increment: Duration::ZERO,
    };
    let controls = ByColor {
        white: Some(control),
        black: Some(control),
    };
    let mut game = Match::new(Game::default(), controls);
    let mut new = new(Color::White, Some(1500));
    new.setup = Some(r#"{"seed": 7}"#.into());
    let id = library.start(&new, &game.save(Duration::ZERO)).unwrap();
    for (index, m) in ["f2f3", "e7e5", "g2g4", "d8h4"].into_iter().enumerate() {
        let now = Duration::from_secs(index as u64);
        let play = game.game().clone().play_uci(m).unwrap();
        game.act(game.turn(), Action::Play(play), now).unwrap();
        let state = game.save(now);
        library.save(id, &state).unwrap();

        let other = Library::open(&path).unwrap();
        assert_eq!(other.saved(id).unwrap(), Some(state.clone()));
        let running = other.running().unwrap();
        if index < 3 {
            assert_eq!(running[0].saved, state);
            assert_eq!(running[0].setup, new.setup);
            assert!(Match::open(&running[0].saved).is_ok());
        } else {
            assert!(running.is_empty(), "the mate ends the game");
        }
    }
    std::mem::forget(library);
    let library = Library::open(&path).unwrap();
    let game = library.summary(id).unwrap();
    assert_eq!(game.reason, Some(Reason::Checkmate));
    assert_eq!(game.points, Some(Points::Loss));
    assert_eq!((game.moves, game.level), (4, Some(1500)));
    assert_eq!(game.opponent, "Imperator");
    assert_eq!(game.date, Some(1000));
}

#[test]
fn a_takeback_changes_the_moves_the_notes_and_the_positions() {
    let mut library = library();
    let id = running(&mut library, "e2e4 c7c5 g1f3");
    assert_eq!(positions(&library, id), expected("e2e4 c7c5 g1f3"));
    library.set_note(id, 1, "stays").unwrap();
    library.set_note(id, 3, "goes away").unwrap();
    for moves in ["e2e4 c7c5", "e2e4 e7e5", "e2e4 e7e5 g1f3 b8c6", ""] {
        library.save(id, &saved(moves)).unwrap();
        assert_eq!(positions(&library, id), expected(moves), "{moves}");
        if !moves.is_empty() {
            assert_eq!(library.notes(id).unwrap(), [(1, "stays".into())]);
        }
    }
    assert_eq!(library.summary(id).unwrap().opening, None);
}

#[test]
fn a_takeback_opens_a_finished_game_again() {
    let mut library = library();
    let id = finished(&mut library, Color::White, None, "draw", "e2e4 c7c5");
    assert!(library.running().unwrap().is_empty());
    library.save(id, &saved("e2e4")).unwrap();
    let game = &library.running().unwrap()[0].game;
    assert_eq!((game.result, game.points, game.reason), (None, None, None));
}

#[test]
fn a_wrong_move_does_not_change_the_game() {
    let mut library = library();
    let id = running(&mut library, "e2e4");
    let result = library.save(id, &saved("e2e4 e2e4"));
    assert!(matches!(result, Err(LibraryError::BadGame { .. })));
    assert_eq!(library.saved(id).unwrap(), Some(saved("e2e4")));
    let result = library.save(99, &saved(""));
    assert!(matches!(result, Err(LibraryError::NoGame(99))));
    let result = library.start(&new(Color::White, None), &saved("a1a8"));
    assert!(result.is_err());
    assert_eq!(library.running().unwrap().len(), 1);
}

#[test]
fn one_bad_game_does_not_hide_the_others() {
    let mut library = library();
    let bad = running(&mut library, "");
    let good = running(&mut library, "");
    let sql = "UPDATE games SET saved = '{' WHERE id = ?1";
    library.db.execute(sql, [bad]).unwrap();
    let running = library.running().unwrap();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].game.id, good);
}

#[test]
fn keeps_the_marks_the_tags_and_the_notes() {
    let mut library = library();
    let id = running(&mut library, "e2e4");
    library.set_favorite(id, true).unwrap();
    library.set_hints(id, true).unwrap();
    library
        .set_tags(id, &[" good ", "end\ngame", "", "good"])
        .unwrap();
    let game = library.summary(id).unwrap();
    assert!(game.favorite && game.hints);
    assert_eq!(game.tags, ["end game", "good"]);
    let tags = library.tags().unwrap();
    assert_eq!(tags, [("end game".into(), 1), ("good".into(), 1)]);

    assert_eq!(library.set_note(id, 1, "first").unwrap(), None);
    let old = library.set_note(id, 1, "second").unwrap();
    assert_eq!(old.as_deref(), Some("first"));
    library.set_note(id, 1, " ").unwrap();
    assert!(library.notes(id).unwrap().is_empty());

    // A move keeps the marks.
    library.save(id, &saved("e2e4 e7e5")).unwrap();
    assert!(library.summary(id).unwrap().favorite);
    assert!(matches!(
        library.set_favorite(99, true),
        Err(LibraryError::NoGame(99))
    ));
    assert!(library.set_tags(99, &["a"]).is_err());
}

#[test]
fn a_delete_has_an_undo_until_the_purge() {
    let mut library = library();
    let ids = ["e2e4", "d2d4", "c2c4"].map(|moves| running(&mut library, moves));
    assert_eq!(library.delete(&ids[..2], 100).unwrap(), 2);
    // A second delete keeps the first time.
    assert_eq!(library.delete(&ids[..1], 900).unwrap(), 0);
    assert_eq!(library.running().unwrap().len(), 1);
    assert_eq!(library.undelete(&ids[1..2]).unwrap(), 1);
    assert_eq!(library.running().unwrap().len(), 2);

    assert_eq!(library.purge(100).unwrap(), 0);
    assert_eq!(library.purge(101).unwrap(), 1);
    assert!(library.summary(ids[0]).is_err());
    assert!(positions(&library, ids[0]).is_empty());
    assert_eq!(positions(&library, ids[1]).len(), 2);
    assert_eq!(library.undelete(&ids[..1]).unwrap(), 0);
}
