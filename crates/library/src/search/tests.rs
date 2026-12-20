use imperator_core::Game;

use super::*;
use crate::testing::{finished, library, new, saved};
use shakmaty::KnownOutcome;

fn ids(library: &Library, query: Query) -> Vec<i64> {
    let page = library.search(&query).unwrap();
    page.games.iter().map(|game| game.id).collect()
}

fn filter(library: &Library, filter: Filter) -> Vec<i64> {
    let query = Query {
        filter,
        ascending: true,
        ..Query::default()
    };
    ids(library, query)
}

fn position(moves: &str) -> Option<Chess> {
    let mut game = Game::default();
    for m in moves.split_whitespace() {
        game.play_uci(m).unwrap();
    }
    Some(game.position().clone())
}

/// Three games with different data. Their numbers are 1, 2, and 3.
fn three() -> Library {
    let mut library = library();
    let (white, black) = (Color::White, Color::Black);
    finished(&mut library, white, Some(1200), "white", "e2e4 c7c5");
    finished(&mut library, black, Some(1600), "white", "d2d4 d7d5 c2c4");
    let mut friend = new(white, None);
    friend.source = Source::Friend;
    friend.black = "Édouard 100%".into();
    friend.date = 5000;
    library.start(&friend, &saved("g1f3 d7d5 d2d4")).unwrap();
    library
}

#[test]
fn finds_games_by_each_field() {
    let mut library = three();
    library.set_favorite(2, true).unwrap();
    library.set_hints(1, true).unwrap();
    library.set_tags(3, &["Home"]).unwrap();
    library.set_note(2, 1, "a strange plan").unwrap();
    let none = Filter::default;
    let text = |text: &str| Filter {
        text: text.into(),
        ..none()
    };
    let cases: Vec<(Filter, &[i64])> = vec![
        (none(), &[1, 2, 3]),
        (text("SICILIAN ana"), &[1]),
        (text("édouard"), &[3]),
        (text("home"), &[3]),
        (text("strange"), &[2]),
        (text("sicilian strange"), &[]),
        // These characters have no special meaning.
        (text("100%"), &[3]),
        (text("%"), &[3]),
        (text("' OR 1=1 --"), &[]),
        (
            Filter {
                source: Some(Source::Friend),
                ..none()
            },
            &[3],
        ),
        (
            Filter {
                side: Some(Color::Black),
                ..none()
            },
            &[2],
        ),
        (
            Filter {
                level: Some(1200..=1599),
                ..none()
            },
            &[1],
        ),
        (
            Filter {
                points: Some(Points::Loss),
                ..none()
            },
            &[2],
        ),
        (
            Filter {
                opening: Some("queen's gambit".into()),
                ..none()
            },
            &[2],
        ),
        (
            Filter {
                opening: Some("b2".into()),
                ..none()
            },
            &[1],
        ),
        (
            Filter {
                from: Some(1001),
                ..none()
            },
            &[3],
        ),
        (
            Filter {
                until: Some(5000),
                ..none()
            },
            &[1, 2],
        ),
        (
            Filter {
                tag: Some("Home".into()),
                ..none()
            },
            &[3],
        ),
        (
            Filter {
                favorite: Some(true),
                ..none()
            },
            &[2],
        ),
        (
            Filter {
                hints: Some(false),
                ..none()
            },
            &[2, 3],
        ),
        (
            Filter {
                running: Some(true),
                ..none()
            },
            &[3],
        ),
        (
            Filter {
                side: Some(Color::White),
                points: Some(Points::Win),
                ..text("ana")
            },
            &[1],
        ),
    ];
    for (one, expected) in cases {
        assert_eq!(filter(&library, one.clone()), expected, "{one:?}");
    }
}

#[test]
fn sorts_and_gives_pages() {
    let mut library = three();
    for level in [900, 900, 900, 2000] {
        finished(&mut library, Color::White, Some(level), "draw", "");
    }
    let query = |sort, ascending, offset, limit| Query {
        filter: Filter::default(),
        sort,
        ascending,
        offset,
        limit,
    };
    // The game 3 has no level, so it is always the last one.
    let up = ids(&library, query(Sort::Level, true, 0, 100));
    assert_eq!(up, [4, 5, 6, 1, 2, 7, 3]);
    let down = ids(&library, query(Sort::Level, false, 0, 100));
    assert_eq!(down, [7, 2, 1, 6, 5, 4, 3]);
    assert_eq!(ids(&library, query(Sort::Date, false, 0, 1)), [3]);
    let pages = (0..4).flat_map(|page| ids(&library, query(Sort::Level, true, page * 2, 2)));
    assert_eq!(pages.collect::<Vec<_>>(), up);
    let page = library.search(&query(Sort::Moves, true, 6, 2)).unwrap();
    assert_eq!((page.games.len(), page.total), (1, 7));
    for sort in [Sort::White, Sort::Black, Sort::Result, Sort::Opening] {
        assert_eq!(ids(&library, query(sort, true, 0, 100)).len(), 7);
    }
}

#[test]
fn finds_a_position_after_a_different_order_of_moves() {
    let mut library = three();
    let mut query = Query {
        filter: Filter {
            position: position("d2d4 d7d5"),
            ..Filter::default()
        },
        ..Query::default()
    };
    assert_eq!(ids(&library, query.clone()), [2]);
    assert_eq!(library.search(&query).unwrap().games[0].ply, Some(2));

    query.filter.position = position("d2d4 d7d5 g1f3");
    assert_eq!(library.search(&query).unwrap().games[0].ply, Some(3));
    query.filter.position = position("");
    assert_eq!(library.search(&query).unwrap().total, 3);
    query.filter.text = "sicilian".into();
    assert_eq!(ids(&library, query.clone()), [1]);
    library.delete(&[1], 0).unwrap();
    assert_eq!(ids(&library, query), [0; 0]);
}

#[test]
fn shows_the_deleted_games_only_if_the_filter_asks() {
    let mut library = three();
    library.delete(&[1, 3], 0).unwrap();
    assert_eq!(filter(&library, Filter::default()), [2]);
    let deleted = Filter {
        deleted: true,
        ..Filter::default()
    };
    assert_eq!(filter(&library, deleted), [1, 3]);
}

#[test]
fn the_first_of_some_equal_positions_counts() {
    let mut library = library();
    finished(
        &mut library,
        Color::White,
        None,
        "draw",
        "g1f3 g8f6 f3g1 f6g8 g1f3",
    );
    let query = Query {
        filter: Filter {
            position: position("g1f3"),
            ..Filter::default()
        },
        ..Query::default()
    };
    let page = library.search(&query).unwrap();
    assert_eq!((page.total, page.games[0].ply), (1, Some(1)));
}

#[test]
fn a_different_position_with_the_same_key_is_not_a_result() {
    let library = three();
    let wanted = position("a2a3").unwrap();
    // Nobody can make such a collision quickly, so the test writes one.
    for ply in [0, 2] {
        library
            .db
            .execute(
                "INSERT INTO positions (key, game, ply) VALUES (?1, 1, ?2)",
                rusqlite::params![key(&wanted) as i64, ply],
            )
            .unwrap();
    }
    let found = filter(
        &library,
        Filter {
            position: Some(wanted),
            ..Filter::default()
        },
    );
    assert_eq!(found, [0; 0]);
}

/// The budget of the specification. Run it with `--release`:
///
/// `cargo test --release -p imperator-library -- --ignored --nocapture`
#[test]
#[ignore = "makes 10,000 games"]
fn a_search_in_10000_games_needs_less_than_100_ms() {
    use crate::testing::Folder;
    use crate::{Import, openings};
    use imperator_core::pgn::Record;
    use shakmaty::Position;
    use std::time::{Duration, Instant};

    // A simple generator, so that each run has the same games.
    let mut seed = 1_u64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let lines = openings::all();
    let records = (0..10_000).map(|number| {
        let mut record = Record {
            game: lines[random(lines.len())].game(),
            ..Record::default()
        };
        while record.game.moves().len() < 80 {
            let moves = record.game.position().legal_moves();
            if moves.is_empty() {
                break;
            }
            record.game.play(moves[random(moves.len())]).unwrap();
        }
        let winner = [Color::White, Color::Black][random(2)];
        record.set_tag("White", "Ana");
        record.set_tag("Black", format!("Player {}", random(500)));
        record.set_tag("Date", format!("2024.{:02}.10", number % 12 + 1));
        record.set_outcome(Some(KnownOutcome::Decisive { winner }));
        record
    });
    let folder = Folder::new("speed");
    let path = folder.path().join("library.db");
    let mut library = Library::open(&path).unwrap();
    let how = Import {
        names: vec!["ana".into()],
        ..Import::default()
    };
    let start = Instant::now();
    assert_eq!(library.import(records, &how).unwrap().len(), 10_000);
    println!("import of 10,000 games: {:?}", start.elapsed());

    let text = |text: &str| Filter {
        text: text.into(),
        ..Filter::default()
    };
    let at = |moves: &str| Filter {
        position: position(moves),
        ..Filter::default()
    };
    let cases = [
        ("all", Filter::default()),
        ("two words", text("sicilian 77")),
        ("no result", text("nobody")),
        ("the first position", at("")),
        ("after 1. e4 c5", at("e2e4 c7c5")),
        (
            "an opening and a result",
            Filter {
                opening: Some("french".into()),
                points: Some(Points::Win),
                ..Filter::default()
            },
        ),
    ];
    // A new connection has an empty cache.
    drop(library);
    let library = Library::open(&path).unwrap();
    for (name, filter) in cases {
        let mut slowest = Duration::ZERO;
        let mut total = 0;
        for sort in [Sort::Date, Sort::Opening, Sort::White] {
            let query = Query {
                filter: filter.clone(),
                sort,
                ..Query::default()
            };
            let start = Instant::now();
            total = library.search(&query).unwrap().total;
            slowest = slowest.max(start.elapsed());
        }
        println!("{name}: {total} games, {slowest:?}");
        assert!(slowest < Duration::from_millis(100), "{name}: {slowest:?}");
    }
    let start = Instant::now();
    library.statistics(&Filter::default()).unwrap();
    println!("statistics: {:?}", start.elapsed());
}
