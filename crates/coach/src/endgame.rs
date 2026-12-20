//! Basic endgames with a goal. Stockfish verified each one.

use imperator_core::Game;
use serde::Serialize;

use crate::review::Side;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    Win,
    Draw,
}

/// A position to play against the bot. The person has the first move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Endgame {
    /// The key of a translation.
    pub id: &'static str,
    pub name: &'static str,
    /// The idea of the solution in one sentence or two.
    pub idea: &'static str,
    pub fen: &'static str,
    pub goal: Goal,
}

impl Endgame {
    pub fn game(&self) -> Game {
        Game::from_fen(self.fen).expect("a test reads each position")
    }

    /// The side of the person.
    pub fn side(&self) -> Side {
        shakmaty::Position::turn(self.game().position()).into()
    }

    /// Looks if a game that started here is at its end, and if the person
    /// has the goal.
    pub fn result(&self, game: &Game) -> Option<bool> {
        let winner = game.outcome()?.winner();
        Some(match self.goal {
            Goal::Win => winner.map(Side::from) == Some(self.side()),
            Goal::Draw => winner.is_none_or(|winner| Side::from(winner) == self.side()),
        })
    }
}

const fn new(
    id: &'static str,
    name: &'static str,
    goal: Goal,
    fen: &'static str,
    idea: &'static str,
) -> Endgame {
    Endgame {
        id,
        name,
        idea,
        fen,
        goal,
    }
}

/// The set, from easy to hard.
pub const ENDGAMES: &[Endgame] = &[
    new(
        "queen",
        "Queen against king",
        Goal::Win,
        "8/8/8/4k3/8/8/8/4K2Q w - - 0 1",
        "Make the space of the king smaller with the queen. Then bring your own king.",
    ),
    new(
        "two_rooks",
        "Two rooks against king",
        Goal::Win,
        "8/8/8/4k3/8/8/8/R3K2R w - - 0 1",
        "One rook closes a rank, and the other rook gives check on the next one.",
    ),
    new(
        "rook",
        "Rook against king",
        Goal::Win,
        "8/8/8/4k3/8/8/8/R3K3 w - - 0 1",
        "Close the king in a box with the rook. Your king must help.",
    ),
    new(
        "pawn_win",
        "The king in front of its pawn",
        Goal::Win,
        "4k3/8/4K3/4P3/8/8/8/8 w - - 0 1",
        "A king on the sixth rank in front of its pawn always wins.",
    ),
    new(
        "pawn_draw",
        "Stop a pawn with the king",
        Goal::Draw,
        "8/4k3/8/4P3/4K3/8/8/8 b - - 0 1",
        "Stay in front of the pawn. Go straight back when you must, and take the opposition.",
    ),
    new(
        "edge_pawn",
        "The pawn on the edge",
        Goal::Draw,
        "2k5/8/8/1K6/P7/8/8/8 b - - 0 1",
        "Bring the king to the corner in front of the pawn. Nobody can force it to leave.",
    ),
    new(
        "queen_pawn",
        "Queen against a pawn that is almost a queen",
        Goal::Win,
        "8/8/8/8/Q7/8/3pk3/K7 w - - 0 1",
        "Force the king in front of its pawn with checks. Then your king comes nearer.",
    ),
    new(
        "bishop_pawn",
        "The pawn on the bishop file",
        Goal::Draw,
        "7K/8/8/8/8/1Q6/2pk4/8 b - - 0 1",
        "Go to the corner. If the queen takes the pawn, it is stalemate.",
    ),
    new(
        "lucena",
        "The bridge of Lucena",
        Goal::Win,
        "1K1k4/1P6/8/8/8/8/r7/2R5 w - - 0 1",
        "Put the rook on the fourth rank. It protects your king from the checks.",
    ),
    new(
        "philidor",
        "The defence of Philidor",
        Goal::Draw,
        "4k3/R7/7r/3KP3/8/8/8/8 b - - 0 1",
        "Keep the rook on the sixth rank. When the pawn goes there, give checks from behind.",
    ),
    new(
        "two_bishops",
        "Two bishops against king",
        Goal::Win,
        "8/8/8/4k3/8/8/8/2B1KB2 w - - 0 1",
        "The two bishops together make a wall. Push the king into a corner.",
    ),
    new(
        "opposite_bishops",
        "Bishops of opposite colors",
        Goal::Draw,
        "8/5k2/8/3bPK2/3P4/8/8/4B3 b - - 0 1",
        "Control the squares in front of the pawns with the bishop and the king.",
    ),
    new(
        "outside_pawn",
        "The pawn that is far away",
        Goal::Win,
        "8/5p2/4k1p1/7p/P3K2P/6P1/5P2/8 w - - 0 1",
        "The far pawn takes the king away. Then your king takes the other pawns.",
    ),
    new(
        "queen_rook",
        "Queen against rook",
        Goal::Win,
        "1k6/1r6/2K5/Q7/8/8/8/8 w - - 0 1",
        "Give the move to the other side. Then the rook must leave its king, and you win it.",
    ),
    new(
        "bishop_knight",
        "Bishop and knight against king",
        Goal::Win,
        "6k1/8/5K2/4N3/8/8/3B4/8 w - - 0 1",
        "The mate is only possible in a corner with the color of the bishop.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::play;

    #[test]
    fn each_position_is_legal_and_has_its_own_name() {
        for (index, endgame) in ENDGAMES.iter().enumerate() {
            assert!(Game::from_fen(endgame.fen).is_ok(), "{}", endgame.id);
            assert!(endgame.game().outcome().is_none(), "{}", endgame.id);
            assert!(ENDGAMES[..index].iter().all(|other| other.id != endgame.id));
        }
    }

    fn set(goal: Goal) -> Endgame {
        let fen = "7k/8/5K2/6Q1/8/8/8/8 w - - 0 1";
        new("x", "x", goal, fen, "x")
    }

    #[test]
    fn the_goal_decides_the_result() {
        let mate = play(set(Goal::Win).game(), "g5g7");
        let stalemate = play(set(Goal::Win).game(), "g5g6");
        assert_eq!(set(Goal::Win).result(&mate), Some(true));
        assert_eq!(set(Goal::Win).result(&stalemate), Some(false));
        assert_eq!(set(Goal::Draw).result(&stalemate), Some(true));
        assert_eq!(set(Goal::Win).result(&set(Goal::Win).game()), None);
        let lost = new("x", "x", Goal::Draw, "8/8/8/8/8/5k2/6q1/7K w - - 0 1", "x");
        let lost_game = lost.game();
        assert!(lost_game.outcome().is_some());
        assert_eq!(lost.result(&lost_game), Some(false));
    }
}
