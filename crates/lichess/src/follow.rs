//! One game on Lichess, as the actions and events of `imperator_match`.
//!
//! Lichess has the last word. It sends all moves and the two clocks each time,
//! and this module finds what changed.

use std::time::Duration;

use imperator_core::Game;
use imperator_match::{Ending, Event, Reason, Saved, TimeControl};
use serde::Deserialize;
use shakmaty::{ByColor, Color, KnownOutcome, Position};

use crate::challenge::{RawPlayer, RawVariant, Rival};
use crate::http::clean;

/// All that is necessary to draw the game and to think about a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    /// The address of the game is `https://lichess.org/` and this text.
    pub id: String,
    pub color: Color,
    pub rival: Rival,
    pub rated: bool,
    /// The moves, the clocks, and the ending that Lichess gives. The time of
    /// a move is `None` if Imperator was not there.
    pub game: Saved,
    /// Imperator must move. Look here, and not at the ending of a `Match`:
    /// Lichess can continue after a third repetition.
    pub your_turn: bool,
    /// The clock of the side to move runs. It starts after one move of each
    /// side.
    pub runs: bool,
}

/// The end of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Over {
    /// `None` is a game with no result, for example an aborted game.
    pub ending: Option<Ending>,
    /// The word of Lichess, for example `mate` or `aborted`.
    pub status: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GameFull {
    pub id: String,
    variant: RawVariant,
    clock: Option<RawClock>,
    #[serde(default)]
    rated: bool,
    white: RawPlayer,
    black: RawPlayer,
    initial_fen: String,
    pub state: GameState,
}

#[derive(Clone, Debug, Deserialize)]
struct RawClock {
    initial: u64,
    increment: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct GameState {
    moves: String,
    wtime: u64,
    btime: u64,
    status: String,
    winner: Option<String>,
    #[serde(default)]
    wdraw: bool,
    #[serde(default)]
    bdraw: bool,
    #[serde(default)]
    wtakeback: bool,
    #[serde(default)]
    btakeback: bool,
}

impl GameState {
    pub fn moves(&self) -> usize {
        self.moves.split_whitespace().count()
    }

    pub fn runs(&self) -> bool {
        matches!(self.status.as_str(), "created" | "started")
    }
}

pub(crate) struct Follow {
    pub id: String,
    pub color: Color,
    pub rival: Rival,
    rated: bool,
    controls: ByColor<Option<TimeControl>>,
    pub game: Game,
    /// The moves in the words of Lichess.
    words: Vec<String>,
    clocks: Vec<Option<Duration>>,
    left: ByColor<Option<Duration>>,
    draws: ByColor<bool>,
    takebacks: ByColor<bool>,
    pub over: Option<Over>,
}

impl Follow {
    /// Reads the first line of a game. `me` is the identifier of the account.
    pub fn open(full: &GameFull, me: &str) -> Result<Follow, &'static str> {
        let color = if full.white.id == me {
            Color::White
        } else if full.black.id == me {
            Color::Black
        } else {
            return Err("the account does not play in this game");
        };
        if !matches!(
            full.variant.key.as_str(),
            "standard" | "chess960" | "fromPosition"
        ) {
            return Err("Imperator does not know this variant");
        }
        let game = match full.initial_fen.as_str() {
            "startpos" => Game::default(),
            fen => Game::from_fen(fen).map_err(|_| "the first position is not valid")?,
        };
        let control = full.clock.as_ref().map(|clock| TimeControl {
            start: Duration::from_millis(clock.initial),
            increment: Duration::from_millis(clock.increment),
        });
        let rival = match color {
            Color::White => &full.black,
            Color::Black => &full.white,
        };
        Ok(Follow {
            id: full.id.clone(),
            color,
            rival: rival.rival(),
            rated: full.rated,
            controls: ByColor::new_with(|_| control),
            game,
            words: Vec::new(),
            clocks: Vec::new(),
            left: ByColor::new_with(|_| control.map(|control| control.start)),
            draws: ByColor::new_with(|_| false),
            takebacks: ByColor::new_with(|_| false),
            over: None,
        })
    }

    /// Takes the state that Lichess has now, and gives what changed.
    pub fn state(&mut self, state: &GameState) -> Result<Vec<Event>, &'static str> {
        if self.over.is_some() {
            return Ok(Vec::new());
        }
        let mut events = Vec::new();
        let words: Vec<&str> = state.moves.split_whitespace().collect();
        let same = words
            .iter()
            .zip(&self.words)
            .take_while(|(new, old)| **new == old.as_str())
            .count();
        if same < self.words.len() {
            self.game = self.game.at(same);
            self.words.truncate(same);
            self.clocks.truncate(same);
            events.push(Event::TakenBack(same));
        }
        let timed = self.controls.white.is_some();
        self.left = ByColor {
            white: timed.then(|| Duration::from_millis(state.wtime)),
            black: timed.then(|| Duration::from_millis(state.btime)),
        };
        let played = words.len() > same;
        for (i, word) in words.iter().enumerate().skip(same) {
            let side = self.game.position().turn();
            let play = self
                .game
                .play_uci(word)
                .map_err(|_| "Lichess sent a move that is not legal")?;
            // Lichess gives the clocks of now only. They are the clocks after
            // the last move.
            let last = i + 1 == words.len();
            let left = if last { *self.left.get(side) } else { None };
            self.words.push(word.to_string());
            self.clocks.push(left);
            events.push(Event::Played { side, play, left });
        }
        let quiet = !played && events.is_empty();
        self.over = over(state, &self.game);
        let offers = [
            (Color::White, state.wdraw, state.wtakeback),
            (Color::Black, state.bdraw, state.btakeback),
        ];
        for (side, draw, takeback) in offers {
            let had_draw = std::mem::replace(self.draws.get_mut(side), draw);
            let had_takeback = std::mem::replace(self.takebacks.get_mut(side), takeback);
            if self.over.is_some() {
                continue;
            }
            // A move is also the answer "no", and needs no event.
            match (had_draw, draw) {
                (false, true) => events.push(Event::DrawOffered(side)),
                (true, false) if quiet => events.push(Event::DrawDeclined(!side)),
                _ => {}
            }
            match (had_takeback, takeback) {
                (false, true) => events.push(Event::TakebackAsked(side)),
                (true, false) if quiet => events.push(Event::TakebackDeclined(!side)),
                _ => {}
            }
        }
        if let Some(ending) = self.over.as_ref().and_then(|over| over.ending) {
            events.push(Event::Ended(ending));
        }
        Ok(events)
    }

    pub fn my_turn(&self) -> bool {
        self.over.is_none() && self.game.position().turn() == self.color
    }

    pub fn moves(&self) -> usize {
        self.words.len()
    }

    pub fn rival_offers_draw(&self) -> bool {
        *self.draws.get(!self.color)
    }

    pub fn rival_asks_takeback(&self) -> bool {
        *self.takebacks.get(!self.color)
    }

    /// The rules give a draw here if a player claims it. The other ways to
    /// play in Imperator give this draw with no claim.
    pub fn can_claim_draw(&self) -> bool {
        self.over.is_none()
            && !self.game.position_is_final()
            && self.game.outcome() == Some(KnownOutcome::Draw)
    }

    pub fn board(&self) -> Board {
        let ending = self.over.as_ref().and_then(|over| over.ending);
        let mode = self.game.mode();
        Board {
            id: self.id.clone(),
            color: self.color,
            rival: self.rival.clone(),
            rated: self.rated,
            game: Saved {
                fen: self.game.at(0).fen(),
                moves: self
                    .game
                    .moves()
                    .iter()
                    .map(|m| m.to_uci(mode).to_string())
                    .collect(),
                controls: [self.controls.white, self.controls.black],
                clocks: self.clocks.clone(),
                left: [self.left.white, self.left.black],
                ending: ending.map(|ending| {
                    let winner = match ending.winner {
                        Some(Color::White) => "white",
                        Some(Color::Black) => "black",
                        None => "draw",
                    };
                    (winner.to_string(), ending.reason)
                }),
            },
            your_turn: self.my_turn(),
            runs: self.over.is_none() && self.controls.white.is_some() && self.moves() >= 2,
        }
    }
}

fn over(state: &GameState, game: &Game) -> Option<Over> {
    let winner = match state.winner.as_deref() {
        Some("white") => Some(Color::White),
        Some("black") => Some(Color::Black),
        _ => None,
    };
    let reason = match state.status.as_str() {
        "created" | "started" => return None,
        "mate" => Some(Reason::Checkmate),
        "stalemate" => Some(Reason::Stalemate),
        "resign" => Some(Reason::Resignation),
        "outoftime" => Some(Reason::Time),
        "insufficientMaterialClaim" => Some(Reason::Material),
        "draw" => Some(draw_reason(game)),
        // The player left, did not start, or Lichess stopped the player.
        "timeout" => Some(Reason::Abandoned),
        _ => winner.map(|_| Reason::Abandoned),
    };
    Some(Over {
        ending: reason.map(|reason| Ending { winner, reason }),
        status: clean(&state.status, 40),
    })
}

/// Lichess has one word for all these draws.
fn draw_reason(game: &Game) -> Reason {
    if game.position().is_insufficient_material() {
        Reason::Material
    } else if game.repetitions() >= 3 {
        Reason::Repetition
    } else if game.position().halfmoves() >= 100 {
        Reason::FiftyMoves
    } else {
        Reason::Agreement
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The example of the documentation of Lichess.
    pub(crate) const FULL: &str = r#"{"id":"PKDb4v2U","variant":{"key":"standard","name":"Standard","short":"Std"},"speed":"blitz","perf":{"name":"Blitz"},"rated":false,"createdAt":1796185103036,"white":{"id":"akeem","name":"Akeem","title":null,"rating":1601,"provisional":true},"black":{"id":"bot0","name":"Bot0","title":"BOT","rating":1500,"provisional":true},"initialFen":"startpos","clock":{"initial":300000,"increment":0},"type":"gameFull","state":{"type":"gameState","moves":"","wtime":300000,"btime":300000,"winc":0,"binc":0,"status":"started"}}"#;

    pub(crate) fn state(moves: &str, rest: &str) -> String {
        let rest = if rest.is_empty() {
            r#""status":"started""#
        } else {
            rest
        };
        format!(
            r#"{{"type":"gameState","moves":"{moves}","wtime":290000,"btime":280000,"winc":0,"binc":0,{rest}}}"#
        )
    }

    fn open(full: &str) -> Follow {
        Follow::open(&serde_json::from_str(full).unwrap(), "bot0").unwrap()
    }

    fn take(follow: &mut Follow, moves: &str, rest: &str) -> Vec<Event> {
        let state: GameState = serde_json::from_str(&state(moves, rest)).unwrap();
        follow.state(&state).unwrap()
    }

    const LEFT: [Option<Duration>; 2] = [
        Some(Duration::from_secs(290)),
        Some(Duration::from_secs(280)),
    ];

    #[test]
    fn gives_each_move_with_the_clock_of_lichess() {
        let mut follow = open(FULL);
        assert_eq!(follow.color, Color::Black);
        assert_eq!(follow.rival.name, "Akeem");
        assert!(!follow.board().your_turn);
        let events = take(&mut follow, "e2e4", "");
        let [Event::Played { side, left, .. }] = events[..] else {
            panic!("{events:?}");
        };
        assert_eq!((side, left), (Color::White, LEFT[0]));
        assert!(follow.board().your_turn && !follow.board().runs);
        assert!(take(&mut follow, "e2e4", "").is_empty());
        assert_eq!(take(&mut follow, "e2e4 e7e5", "").len(), 1);
        let board = follow.board();
        assert!(board.runs && !board.your_turn);
        assert_eq!(board.game.moves, ["e2e4", "e7e5"]);
        assert_eq!(board.game.clocks, LEFT);
        assert_eq!(board.game.controls[0].unwrap().to_string(), "300+0");
        // The other crates can open this game.
        let game = imperator_match::Match::open(&board.game).unwrap();
        assert_eq!(game.left(Color::Black, Duration::ZERO), LEFT[1]);
    }

    #[test]
    fn finds_the_moves_of_a_lost_connection() {
        let mut follow = open(FULL);
        take(&mut follow, "e2e4", "");
        assert_eq!(take(&mut follow, "e2e4 e7e5 g1f3 b8c6", "").len(), 3);
        let board = follow.board();
        assert_eq!(board.game.clocks, [LEFT[0], None, None, LEFT[1]]);
        assert!(imperator_match::Match::open(&board.game).is_ok());
    }

    #[test]
    fn shows_offers_and_answers() {
        let mut follow = open(FULL);
        let started = r#""status":"started""#;
        let with = |flag: &str| format!("{started},\"{flag}\":true");
        take(&mut follow, "e2e4 e7e5", "");
        let events = take(&mut follow, "e2e4 e7e5", &with("wdraw"));
        assert_eq!(events, [Event::DrawOffered(Color::White)]);
        assert!(follow.rival_offers_draw());
        let events = take(&mut follow, "e2e4 e7e5", "");
        assert_eq!(events, [Event::DrawDeclined(Color::Black)]);
        // A move answers an offer.
        take(&mut follow, "e2e4 e7e5", &with("bdraw"));
        assert_eq!(take(&mut follow, "e2e4 e7e5 g1f3", "").len(), 1);

        let events = take(&mut follow, "e2e4 e7e5 g1f3", &with("wtakeback"));
        assert_eq!(events, [Event::TakebackAsked(Color::White)]);
        assert!(follow.rival_asks_takeback());
        let events = take(&mut follow, "e2e4 e7e5", "");
        assert_eq!(events, [Event::TakenBack(2)]);
        assert_eq!(follow.board().game.clocks.len(), 2);
    }

    #[test]
    fn knows_each_end() {
        let cases = [
            ("mate", Some("white"), Some(Reason::Checkmate)),
            ("resign", Some("black"), Some(Reason::Resignation)),
            ("outoftime", Some("white"), Some(Reason::Time)),
            ("outoftime", None, Some(Reason::Time)),
            ("timeout", Some("white"), Some(Reason::Abandoned)),
            ("stalemate", None, Some(Reason::Stalemate)),
            ("draw", None, Some(Reason::Agreement)),
            ("noStart", Some("white"), Some(Reason::Abandoned)),
            ("cheat", Some("black"), Some(Reason::Abandoned)),
            ("aborted", None, None),
            ("aWordOfTheFuture", None, None),
        ];
        for (status, winner, reason) in cases {
            let mut follow = open(FULL);
            let mut rest = format!(r#""status":"{status}""#);
            if let Some(winner) = winner {
                rest += &format!(r#","winner":"{winner}""#);
            }
            let events = take(&mut follow, "e2e4", &rest);
            let over = follow.over.clone().unwrap();
            assert_eq!(over.status, status);
            assert_eq!(over.ending.map(|e| e.reason), reason, "{status}");
            let side = over.ending.and_then(|e| e.winner);
            assert_eq!(side.map(|side| side.to_string()), winner.map(String::from));
            assert_eq!(events.len(), 1 + usize::from(reason.is_some()));
            assert!(!follow.board().your_turn);
            let opened = imperator_match::Match::open(&follow.board().game).unwrap();
            assert_eq!(opened.ending(), over.ending);
        }
    }

    #[test]
    fn a_repetition_continues_until_lichess_ends_the_game() {
        let mut follow = open(FULL);
        let again = "g1f3 g8f6 f3g1 f6g8 ".repeat(2);
        take(&mut follow, &format!("{again}e2e4"), "");
        assert!(!follow.can_claim_draw());
        let mut follow = open(FULL);
        take(&mut follow, again.trim(), "");
        assert!(follow.can_claim_draw() && follow.over.is_none());
        take(&mut follow, again.trim(), r#""status":"draw""#);
        let ending = follow.over.as_ref().unwrap().ending.unwrap();
        assert_eq!(ending.reason, Reason::Repetition);
        assert!(!follow.can_claim_draw());
    }

    #[test]
    fn reads_a_castling_of_chess960() {
        let fen = "1k2r3/8/8/8/8/8/8/R4K1R w HAe - 0 1";
        let full = FULL
            .replace("startpos", fen)
            .replace(r#""key":"standard""#, r#""key":"chess960""#);
        let mut follow = open(&full);
        take(&mut follow, "f1h1", "");
        assert_eq!(follow.game.fen(), "1k2r3/8/8/8/8/8/8/R4RK1 b k - 1 1");
        assert_eq!(follow.board().game.moves, ["f1h1"]);
        // In usual chess, Lichess can write the king on its rook.
        let mut follow = open(FULL);
        take(&mut follow, "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 e1h1", "");
        assert_eq!(follow.board().game.moves[6], "e1g1");
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        let full: GameFull = serde_json::from_str(FULL).unwrap();
        assert!(Follow::open(&full, "somebody").is_err());
        let full = serde_json::from_str(&FULL.replace("standard", "atomic")).unwrap();
        assert!(Follow::open(&full, "bot0").is_err());
        let mut follow = open(FULL);
        let bad: GameState = serde_json::from_str(&state("e2e5", "")).unwrap();
        assert!(follow.state(&bad).is_err());
    }
}
