//! A game: the positions and the moves from the start to now.

use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::zobrist::Zobrist64;
use shakmaty::{CastlingMode, Chess, EnPassantMode, KnownOutcome, Move, Outcome, Position};

#[derive(Clone, Debug, thiserror::Error)]
pub enum GameError {
    #[error("the FEN is not valid: {0}")]
    Fen(String),
    #[error("the move {0} is not legal here")]
    Move(String),
}

/// The positions of a game. There is always one position or more.
#[derive(Clone, Debug)]
pub struct Game {
    positions: Vec<Chess>,
    moves: Vec<Move>,
}

impl Default for Game {
    fn default() -> Game {
        Game::from_position(Chess::default())
    }
}

impl Game {
    pub fn from_position(position: Chess) -> Game {
        Game {
            positions: vec![position],
            moves: Vec::new(),
        }
    }

    pub fn from_fen(fen: &str) -> Result<Game, GameError> {
        let fen: Fen = fen
            .parse()
            .map_err(|error| GameError::Fen(format!("{error}")))?;
        let setup = fen.clone().into_setup();
        let position = fen
            .into_position(CastlingMode::detect(&setup))
            .map_err(|error| GameError::Fen(format!("{error}")))?;
        Ok(Game::from_position(position))
    }

    /// The position now.
    pub fn position(&self) -> &Chess {
        self.positions.last().expect("a game has a position")
    }

    /// How the moves of this game write a castling.
    pub fn mode(&self) -> CastlingMode {
        self.positions[0].castles().mode()
    }

    /// Each position, with the oldest first.
    pub fn positions(&self) -> &[Chess] {
        &self.positions
    }

    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// The game as it was after some number of moves.
    pub fn at(&self, moves: usize) -> Game {
        let moves = moves.min(self.moves.len());
        Game {
            positions: self.positions[..=moves].to_vec(),
            moves: self.moves[..moves].to_vec(),
        }
    }

    /// Plays a move if it is legal.
    pub fn play(&mut self, m: Move) -> Result<(), GameError> {
        let next = self
            .position()
            .clone()
            .play(m)
            .map_err(|_| GameError::Move(m.to_string()))?;
        self.positions.push(next);
        self.moves.push(m);
        Ok(())
    }

    /// Plays a move in UCI notation, for example `e2e4`.
    pub fn play_uci(&mut self, text: &str) -> Result<Move, GameError> {
        let error = || GameError::Move(text.to_string());
        let m = text
            .parse::<UciMove>()
            .map_err(|_| error())?
            .to_move(self.position())
            .map_err(|_| error())?;
        self.play(m)?;
        Ok(m)
    }

    pub fn fen(&self) -> String {
        Fen::from_position(self.position(), EnPassantMode::Legal).to_string()
    }

    /// True if the side to move has no legal move or no side can win. A draw
    /// by repetition or by the rule of 50 moves is not final, because a
    /// player must claim it.
    pub fn position_is_final(&self) -> bool {
        self.position().is_game_over()
    }

    /// The number of times that this position was on the board, with now.
    pub fn repetitions(&self) -> usize {
        let key = key(self.position());
        self.positions
            .iter()
            .filter(|p| self::key(p) == key)
            .count()
    }

    /// The result, with the draws by repetition and by the rule of 50 moves.
    pub fn outcome(&self) -> Option<KnownOutcome> {
        if let Outcome::Known(outcome) = self.position().outcome() {
            return Some(outcome);
        }
        (self.position().halfmoves() >= 100 || self.repetitions() >= 3)
            .then_some(KnownOutcome::Draw)
    }
}

/// A number that is the same for two positions that count as a repetition.
pub fn key(position: &Chess) -> u64 {
    position.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(game: &mut Game, moves: &str) {
        for m in moves.split_whitespace() {
            game.play_uci(m).unwrap();
        }
    }

    #[test]
    fn refuses_a_move_that_is_not_legal() {
        let mut game = Game::default();
        assert!(game.play_uci("e2e5").is_err());
        assert!(game.play_uci("nonsense").is_err());
        assert_eq!(game.positions().len(), 1);
    }

    #[test]
    fn refuses_a_position_with_no_king() {
        assert!(Game::from_fen("8/8/8/8/8/8/8/K7 w - - 0 1").is_err());
        assert!(Game::from_fen("not a fen").is_err());
    }

    #[test]
    fn goes_back_to_a_previous_move() {
        let mut game = Game::default();
        play(&mut game, "e2e4 e7e5 g1f3");
        let before = game.fen();
        play(&mut game, "b8c6");
        assert_eq!(game.at(3).fen(), before);
        assert_eq!(game.at(99).moves().len(), 4);
    }

    #[test]
    fn the_third_repetition_is_a_draw() {
        let mut game = Game::default();
        play(&mut game, "g1f3 g8f6 f3g1 f6g8");
        assert_eq!((game.repetitions(), game.outcome()), (2, None));
        play(&mut game, "g1f3 g8f6 f3g1 f6g8");
        assert_eq!(game.outcome(), Some(KnownOutcome::Draw));
    }

    #[test]
    fn fifty_moves_with_no_progress_are_a_draw() {
        let game = Game::from_fen("8/8/4k3/8/8/4K3/7R/8 w - - 100 90").unwrap();
        assert_eq!(game.outcome(), Some(KnownOutcome::Draw));
        assert!(!game.position_is_final());
    }

    #[test]
    fn knows_a_checkmate() {
        let mut game = Game::default();
        play(&mut game, "f2f3 e7e5 g2g4 d8h4");
        assert_eq!(
            game.outcome().unwrap().winner(),
            Some(shakmaty::Color::Black)
        );
    }

    #[test]
    fn plays_a_castling_of_chess960() {
        let mut game = Game::from_fen("1k2r3/8/8/8/8/8/8/R4KR1 w GAe - 0 1").unwrap();
        assert_eq!(game.mode(), CastlingMode::Chess960);
        let castling = game.play_uci("f1g1").unwrap();
        assert_eq!(castling.to_uci(game.mode()).to_string(), "f1g1");
        assert_eq!(game.fen(), "1k2r3/8/8/8/8/8/8/R4RK1 b k - 1 1");
        assert_eq!(Game::default().mode(), CastlingMode::Standard);
    }
}
