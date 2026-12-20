//! Finds the level of a player from the moves of some games.
//!
//! For each level, Maia-3 gives the probability of each move. The level that
//! makes the moves most probable is the best guess.

use imperator_analysis::Cancel;
use imperator_core::Game;
use imperator_maia::{Maia, MaiaError};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};

use crate::review::Side;

/// The levels that the code asks Maia-3 about. They cover its training range.
pub const LEVELS: [u16; 6] = [600, 1000, 1400, 1800, 2200, 2600];

/// One careless move must not decide the result.
const FLOOR: f32 = 1e-3;
/// A cancel waits for one run of the network.
const PART: usize = 16;

/// The number of moves before a move, and the logarithm of its probability for
/// each of [`LEVELS`].
pub type MoveEvidence = (usize, [f32; LEVELS.len()]);

/// How probable the moves of one player in one game are at each level.
///
/// It is small, so each review keeps it. Thus a rating of many games needs no
/// new analysis.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    /// The moves with a choice. A forced move tells nothing.
    pub moves: u32,
    /// The logarithm of the probability of all moves, for each of [`LEVELS`].
    pub levels: [f32; LEVELS.len()],
}

impl Evidence {
    fn of(moves: &[MoveEvidence]) -> Evidence {
        let mut levels = [0.0; LEVELS.len()];
        for (_, chances) in moves {
            for (sum, chance) in levels.iter_mut().zip(chances) {
                *sum += chance;
            }
        }
        Evidence {
            moves: moves.len() as u32,
            levels,
        }
    }
}

/// How probable each move of one side is.
///
/// Returns `None` if it was cancelled. The rating of the opponent is the same
/// level, because a known rating of the opponent tells too much.
pub fn moves(
    maia: &mut Maia,
    game: &Game,
    side: Color,
    cancel: &Cancel,
) -> Result<Option<Vec<MoveEvidence>>, MaiaError> {
    let plies: Vec<usize> = (0..game.moves().len())
        .filter(|&ply| {
            let position = &game.positions()[ply];
            position.turn() == side && position.legal_moves().len() > 1
        })
        .collect();
    let mut found: Vec<_> = plies
        .iter()
        .map(|&ply| (ply, [0.0; LEVELS.len()]))
        .collect();
    let requests: Vec<(usize, usize)> = (0..plies.len())
        .flat_map(|index| (0..LEVELS.len()).map(move |level| (index, level)))
        .collect();
    for part in requests.chunks(PART) {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let games: Vec<(&[Chess], u16, u16)> = part
            .iter()
            .map(|&(index, level)| {
                let positions = &game.positions()[..=plies[index]];
                (positions, LEVELS[level], LEVELS[level])
            })
            .collect();
        for (&(index, level), prediction) in part.iter().zip(maia.predict_all(&games)?) {
            let played = game.moves()[plies[index]];
            let chance = prediction.moves.iter().find(|(m, _)| *m == played);
            found[index].1[level] = chance.map_or(0.0, |(_, chance)| *chance).max(FLOOR).ln();
        }
    }
    Ok(Some(found))
}

/// The evidence of one game for [`rate`]. Returns `None` if it was cancelled.
pub fn evidence(
    maia: &mut Maia,
    game: &Game,
    side: Side,
    cancel: &Cancel,
) -> Result<Option<Evidence>, MaiaError> {
    let found = moves(maia, game, side.into(), cancel)?;
    Ok(found.map(|moves| Evidence::of(&moves)))
}
