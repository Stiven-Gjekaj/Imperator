//! Makes a table from the choices on the page for a new game.

use std::time::Duration;

use imperator_core::Game;
use imperator_library::openings;
use imperator_match::TimeControl;
use shakmaty::{ByColor, Color, Position, Role};

use crate::table::{Bot, Seat, Table};
use crate::words::mark;

/// The presets on the page, in minutes and seconds.
const CLOCKS: [(u32, u32); 5] = [(1, 0), (3, 2), (5, 3), (10, 5), (30, 20)];

/// What the bot gives before the game starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Odds {
    #[default]
    Nothing,
    Pawn,
    Knight,
    Rook,
    Queen,
    /// The bot has a quarter of the time of the person.
    Time,
}

impl Odds {
    pub const ALL: [(Odds, &str); 6] = [
        (Odds::Nothing, mark("Nothing")),
        (Odds::Pawn, mark("Pawn")),
        (Odds::Knight, mark("Knight")),
        (Odds::Rook, mark("Rook")),
        (Odds::Queen, mark("Queen")),
        (Odds::Time, mark("Time")),
    ];
}

pub struct Plan {
    /// The game starts at its last position.
    pub start: Game,
    pub players: Players,
    pub control: Option<TimeControl>,
    pub odds: Odds,
}

pub enum Players {
    /// The person, the side of the person, and the bot.
    Bot(String, Color, Bot),
    People(String, String),
    Bots(Bot, Bot),
}

/// Reads the clock of the page: none, a preset, or an own one.
pub fn control(choice: i32, minutes: u32, increment: u32) -> Option<TimeControl> {
    let (minutes, increment) = match usize::try_from(choice).ok()? {
        0 => return None,
        preset => *CLOCKS
            .get(preset - 1)
            .unwrap_or(&(minutes.max(1), increment)),
    };
    Some(TimeControl {
        start: Duration::from_secs(u64::from(minutes) * 60),
        increment: Duration::from_secs(increment.into()),
    })
}

pub fn table(plan: Plan) -> Result<Table, String> {
    let Plan {
        mut start,
        players,
        control,
        odds,
    } = plan;
    let mut controls = ByColor {
        white: control,
        black: control,
    };
    let seats = match players {
        Players::Bot(name, side, bot) => {
            match odds {
                Odds::Nothing => {}
                Odds::Time => {
                    if let Some(control) = controls.get_mut(!side) {
                        control.start /= 4;
                        control.increment /= 4;
                    }
                }
                _ => start = without(&start, !side, odds)?,
            }
            let mut seats = ByColor {
                white: Seat::Person(name.clone()),
                black: Seat::Person(name),
            };
            *seats.get_mut(!side) = Seat::Bot(bot);
            seats
        }
        Players::People(white, black) => ByColor {
            white: Seat::Person(white),
            black: Seat::Person(black),
        },
        Players::Bots(white, black) => ByColor {
            white: Seat::Bot(white),
            black: Seat::Bot(black),
        },
    };
    if start.position_is_final() {
        return Err("The game is already over in this position.".to_string());
    }
    Ok(Table::new(start, seats, controls))
}

/// Removes a piece of the side. The queen side gives the knight and the rook,
/// and the file f gives the pawn, as the old masters did it.
fn without(game: &Game, side: Color, odds: Odds) -> Result<Game, String> {
    let role = match odds {
        Odds::Pawn => Role::Pawn,
        Odds::Knight => Role::Knight,
        Odds::Rook => Role::Rook,
        _ => Role::Queen,
    };
    let mut setup = game.position().to_setup(shakmaty::EnPassantMode::Legal);
    let mut men = setup.board.by_piece(role.of(side)).into_iter();
    let square = if role == Role::Pawn {
        let mut men: Vec<_> = men.collect();
        men.sort_by_key(|square| square.file().distance(shakmaty::File::F));
        men.first().copied()
    } else {
        men.next()
    };
    let square = square.ok_or("The bot does not have this piece in the position.")?;
    setup.board.discard_piece_at(square);
    setup.castling_rights.discard(square);
    let mode = shakmaty::CastlingMode::detect(&setup);
    setup
        .position(mode)
        .map(Game::from_position)
        .map_err(|error: shakmaty::PositionError<shakmaty::Chess>| error.to_string())
}

/// The first position of Chess960 with this number, from 0 to 959. The rule
/// is the numbering of Reinhard Scharnagl, where 518 is the usual position.
pub fn chess960(number: u32) -> Game {
    let mut row = [' '; 8];
    let (rest, light) = (number / 4, number % 4);
    row[light as usize * 2 + 1] = 'b';
    let (rest, dark) = (rest / 4, rest % 4);
    row[dark as usize * 2] = 'b';
    let (knights, queen) = (rest / 6, rest % 6);
    fn put(row: &mut [char; 8], free: u32, man: char) {
        let place = (0..8).filter(|place| row[*place] == ' ').nth(free as usize);
        row[place.expect("the row has space")] = man;
    }
    put(&mut row, queen, 'q');
    let pairs = [
        (0, 1),
        (0, 2),
        (0, 3),
        (0, 4),
        (1, 2),
        (1, 3),
        (1, 4),
        (2, 3),
        (2, 4),
        (3, 4),
    ];
    let (first, second) = pairs[knights.min(9) as usize];
    // The second knight goes first, so that the first number does not change.
    put(&mut row, second, 'n');
    put(&mut row, first, 'n');
    for man in ['r', 'k', 'r'] {
        put(&mut row, 0, man);
    }
    let black: String = row.iter().collect();
    let white = black.to_uppercase();
    let rooks: String = (0..8)
        .filter(|place| row[*place] == 'r')
        .map(|place| (b'a' + place as u8) as char)
        .collect();
    let fen = format!(
        "{black}/pppppppp/8/8/8/8/PPPPPPPP/{white} w {}{rooks} - 0 1",
        rooks.to_uppercase()
    );
    Game::from_fen(&fen).expect("each number is a legal position")
}

/// The most openings that a list shows.
const FOUND: usize = 8;

/// The openings that have each word of the search in the name or in the code.
pub fn find_openings(text: &str) -> Vec<usize> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let all = openings::all();
    let mut found: Vec<usize> = (0..all.len())
        .filter(|place| {
            let name = format!("{} {}", all[*place].eco, all[*place].name).to_lowercase();
            words.iter().all(|word| name.contains(word.as_str()))
        })
        .collect();
    // The short names come first, because they are the main lines.
    found.sort_by_key(|place| (all[*place].name.len(), *place));
    found.truncate(FOUND);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot() -> Bot {
        Bot {
            name: "Imperator".to_string(),
            elo: 1500,
            key: String::new(),
            human_time: true,
            slow: 1.0,
        }
    }

    fn plan(odds: Odds, side: Color) -> Plan {
        Plan {
            start: Game::default(),
            players: Players::Bot("Ann".to_string(), side, bot()),
            control: control(3, 0, 0),
            odds,
        }
    }

    #[test]
    fn the_clocks_of_the_page() {
        assert_eq!(control(0, 9, 9), None);
        assert_eq!(control(2, 9, 9).unwrap().to_string(), "180+2");
        assert_eq!(control(6, 9, 7).unwrap().to_string(), "540+7");
    }

    #[test]
    fn the_bot_gives_a_piece_and_the_person_keeps_all() {
        let pieces = |odds, side| {
            let fen = table(plan(odds, side)).unwrap().play.game().fen();
            fen.split(" - ").next().unwrap().to_string()
        };
        assert_eq!(
            pieces(Odds::Rook, Color::White),
            "1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQk"
        );
        assert_eq!(
            pieces(Odds::Knight, Color::Black),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/R1BQKBNR w KQkq"
        );
        assert_eq!(
            pieces(Odds::Pawn, Color::White),
            "rnbqkbnr/ppppp1pp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq"
        );
        let table = table(plan(Odds::Time, Color::White)).unwrap();
        let times = table.play.controls().map(|one| one.unwrap().to_string());
        assert_eq!(
            (times.white.as_str(), times.black.as_str()),
            ("300+3", "75+0")
        );
    }

    #[test]
    fn only_an_even_game_tells_about_a_level() {
        let even = |plan| table(plan).unwrap().is_even();
        for (odds, name) in Odds::ALL {
            let expected = odds == Odds::Nothing;
            assert_eq!(even(plan(odds, Color::White)), expected, "{name}");
        }
        let mut own = plan(Odds::Nothing, Color::White);
        own.start = Game::from_fen("4k3/8/8/8/8/8/8/Q3K3 w - - 0 1").unwrap();
        assert!(!even(own));
    }

    #[test]
    fn refuses_a_position_that_is_over() {
        let mut plan = plan(Odds::Nothing, Color::White);
        plan.start = Game::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
        assert!(table(plan).is_err());
    }

    #[test]
    fn each_number_is_a_different_position() {
        let usual = chess960(518).fen();
        assert_eq!(usual, Game::default().fen());
        let all: std::collections::HashSet<String> =
            (0..960).map(|number| chess960(number).fen()).collect();
        assert_eq!(all.len(), 960);
    }
}
