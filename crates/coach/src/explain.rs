//! Says in words why a move is an error.
//!
//! Each rule reads only the position and the two lines of Stockfish. A rule
//! that is not certain says nothing. No text comes from a language model.

use std::collections::BTreeMap;
use std::fmt;

use imperator_analysis::{gain, value};
use imperator_stockfish::{Line, Score};
use serde::{Deserialize, Serialize};
use shakmaty::san::SanPlus;
use shakmaty::{Bitboard, Chess, Color, Move, Position, Role, Square, attacks};

/// The rule that gave an explanation. It is the key of a translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// `moves`
    AllowsMate,
    /// `moves`, `san`
    MissesMate,
    /// No parameter.
    Stalemate,
    /// `piece`, `square`, `san`: a piece had no defender and still has none.
    LeavesUndefended,
    /// `piece`, `square`, `san`: the piece had a defender before the move.
    RemovesDefender,
    /// `piece`, `square`, `san`: the piece that moved has no defender.
    MovesToUndefended,
    /// `piece`, `square`, `attacker`, `san`
    CheaperAttacker,
    /// `piece`, `square`, `san`, `first`, `second`
    AllowsFork,
    /// `piece`, `square`, `san`: the piece is pinned to its king and lost.
    AllowsPin,
    /// No parameter.
    LosesExchange,
    /// `material`
    LosesMaterial,
    /// `piece`, `square`, `san`
    MissesFreePiece,
    /// `piece`, `square`, `san`, `first`, `second`
    MissesFork,
    /// `piece`, `square`, `san`
    MissesPin,
    /// `material`, `san`
    MissesMaterial,
}

/// The reason for an error, for a person and for a translation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    pub rule: Rule,
    /// The values of the names in braces in [`Rule::pattern`].
    pub parameters: BTreeMap<String, String>,
    /// The English text.
    pub text: String,
}

impl Rule {
    /// The English text, with a name in braces for each parameter.
    pub fn pattern(self) -> &'static str {
        match self {
            Rule::AllowsMate => "This permits mate in {moves}.",
            Rule::MissesMate => "{san} gives mate in {moves}.",
            Rule::Stalemate => "This is stalemate, and the game is a draw.",
            Rule::LeavesUndefended => {
                "This leaves the {piece} on {square} with no defender. {san} wins it."
            }
            Rule::RemovesDefender => {
                "After this move, the {piece} on {square} has no defender. {san} wins it."
            }
            Rule::MovesToUndefended => {
                "The {piece} on {square} has no defender there. {san} wins it."
            }
            Rule::CheaperAttacker => "A {attacker} can take the {piece} on {square} with {san}.",
            Rule::AllowsFork => {
                "This permits a fork. After {san}, the {piece} on {square} attacks the {first} \
                 and the {second}."
            }
            Rule::AllowsPin => {
                "After {san}, the {piece} on {square} is pinned to the king and is lost."
            }
            Rule::LosesExchange => "This loses a rook for a minor piece.",
            Rule::LosesMaterial => "This loses {material}.",
            Rule::MissesFreePiece => "The {piece} on {square} has no defender. {san} wins it.",
            Rule::MissesFork => {
                "{san} is a fork. The {piece} on {square} attacks the {first} and the {second}."
            }
            Rule::MissesPin => {
                "{san} wins the {piece} on {square}, because it is pinned to the king."
            }
            Rule::MissesMaterial => "{san} wins {material}.",
        }
    }

    fn explain(self, parameters: &[(&str, String)]) -> Explanation {
        let mut text = self.pattern().to_string();
        for (name, value) in parameters {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        Explanation {
            rule: self,
            parameters: parameters
                .iter()
                .map(|(name, value)| (name.to_string(), value.clone()))
                .collect(),
            text,
        }
    }
}

/// The result of an error, compared with the best line. Each line starts in
/// `position` and has its score for the side to move.
///
/// The list is empty if no rule is certain. It has two explanations at most:
/// what the move permits, and what it misses.
pub fn explain(position: &Chess, played: &Line, best: &Line) -> Vec<Explanation> {
    let (Some(&error), Some(&good)) = (played.moves.first(), best.moves.first()) else {
        return Vec::new();
    };
    if error == good {
        return Vec::new();
    }
    let after = next(position, error);
    if after.is_stalemate() {
        let winning = best.score.expectation() > 0.75;
        return if winning {
            vec![Rule::Stalemate.explain(&[])]
        } else {
            Vec::new()
        };
    }
    let mates = mates(position, played, best);
    if !mates.is_empty() {
        return mates;
    }
    // Without a loss of material, no rule below is certain.
    let (wins, loses) = (
        gain(position, &best.moves).0,
        -gain(position, &played.moves).0,
    );
    let cost = wins + loses;
    if cost < 1 {
        return Vec::new();
    }
    let found = if loses > 0 {
        let reply = &played.moves[1..];
        fork(&after, reply)
            .map(|fork| fork.explain(Rule::AllowsFork))
            .or_else(|| pin(&after, reply).map(|pin| pin.explain(Rule::AllowsPin)))
            .or_else(|| hanging(position, &after, error, reply, cost))
            // If the best line also loses material, the move is not the cause.
            .or_else(|| {
                let lost =
                    (wins >= 0).then(|| lost(position, &played.moves, position.turn()))??;
                Some(match lost {
                    Lost::Exchange => Rule::LosesExchange.explain(&[]),
                    other => Rule::LosesMaterial.explain(&[("material", other.to_string())]),
                })
            })
    } else {
        free(position, &best.moves, error, cost)
            .or_else(|| fork(position, &best.moves).map(|fork| fork.explain(Rule::MissesFork)))
            .or_else(|| pin(position, &best.moves).map(|pin| pin.explain(Rule::MissesPin)))
            // If the move also wins material, the difference has no name.
            .or_else(|| {
                let won = (loses == 0).then(|| lost(position, &best.moves, !position.turn()))??;
                Some(
                    Rule::MissesMaterial
                        .explain(&[("material", won.to_string()), ("san", san(position, good))]),
                )
            })
    };
    found.into_iter().collect()
}

/// The material that one side loses in a line, with a name that is exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lost {
    Queen,
    Rook,
    Piece,
    Exchange,
    Pawns(i32),
}

impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Lost::Queen => f.write_str("a queen"),
            Lost::Rook => f.write_str("a rook"),
            Lost::Piece => f.write_str("a piece"),
            Lost::Exchange => f.write_str("a rook for a minor piece"),
            Lost::Pawns(1) => f.write_str("a pawn"),
            Lost::Pawns(count) => write!(f, "{count} pawns"),
        }
    }
}

/// Counts the pieces and not their values, because two pawns are not the
/// exchange. An unusual trade has no name. One pawn for a piece is possible.
fn lost(position: &Chess, line: &[Move], side: Color) -> Option<Lost> {
    let end = gain(position, line).1;
    // A promotion changes the number of the pieces, and nobody lost one.
    if line.iter().any(|m| m.is_promotion()) {
        return None;
    }
    let count = |board: &Chess, role: Role| {
        let pieces = board.board().by_role(role);
        let of = |color| (pieces & board.board().by_color(color)).count() as i32;
        of(side) - of(!side)
    };
    let change = |role| count(position, role) - count(&end, role);
    let minor = change(Role::Knight) + change(Role::Bishop);
    let pawns = change(Role::Pawn);
    match (change(Role::Queen), change(Role::Rook), minor) {
        (1, 0, 0) if pawns >= -1 => Some(Lost::Queen),
        (0, 1, 0) if pawns >= -1 => Some(Lost::Rook),
        (0, 0, 1) if pawns >= -1 => Some(Lost::Piece),
        (0, 1, -1) if pawns >= 0 => Some(Lost::Exchange),
        (0, 0, 0) if pawns >= 1 => Some(Lost::Pawns(pawns)),
        _ => None,
    }
}

fn mates(position: &Chess, played: &Line, best: &Line) -> Vec<Explanation> {
    let mut found = Vec::new();
    let loses = |score: Score| matches!(score, Score::Mate(moves) if moves < 0);
    if let Score::Mate(moves) = played.score
        && moves < 0
        && !loses(best.score)
    {
        found.push(Rule::AllowsMate.explain(&[("moves", (-moves).to_string())]));
    }
    if let Score::Mate(moves) = best.score
        && moves > 0
        && !matches!(played.score, Score::Mate(other) if other > 0)
    {
        found.push(Rule::MissesMate.explain(&[
            ("moves", moves.to_string()),
            ("san", san(position, best.moves[0])),
        ]));
    }
    found
}

fn next(position: &Chess, m: Move) -> Chess {
    let mut after = position.clone();
    after.play_unchecked(m);
    after
}

fn san(position: &Chess, m: Move) -> String {
    SanPlus::from_move(position.clone(), m).to_string()
}

pub(crate) fn name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

/// The piece that a move takes on its own square. A capture in passing takes
/// a pawn on a different square, so no rule uses it.
fn taken(position: &Chess, m: Move) -> Option<(Role, Square)> {
    let square = m.to();
    (m.is_capture() && !m.is_en_passant())
        .then(|| position.board().role_at(square))
        .flatten()
        .map(|role| (role, square))
}

/// True if nothing can take back on the square of a capture. A piece that
/// cannot take back because of a pin is still a defender.
fn undefended(position: &Chess, capture: Move) -> bool {
    let after = next(position, capture);
    let board = after.board();
    board
        .attacks_to(capture.to(), after.turn(), board.occupied())
        .is_empty()
}

/// The first reply takes a piece that has no defender, or a piece that is
/// worth more than the one that takes it.
fn hanging(
    before: &Chess,
    after: &Chess,
    error: Move,
    reply: &[Move],
    cost: i32,
) -> Option<Explanation> {
    let &capture = reply.first()?;
    let (role, square) = taken(after, capture)?;
    let piece = |rule: Rule, more: &[(&str, String)]| {
        let mut parameters = vec![
            ("piece", name(role).to_string()),
            ("square", square.to_string()),
            ("san", san(after, capture)),
        ];
        parameters.extend_from_slice(more);
        rule.explain(&parameters)
    };
    // A piece that takes a pawn and is lost is still lost. After a larger
    // capture, the result is a trade.
    let won = taken(before, error).map_or(0, |(role, _)| value(role));
    if undefended(after, capture) && won < value(role) && cost + won.min(1) >= value(role) {
        let side = before.turn();
        let board = before.board();
        let rule = if error.to() == square {
            Rule::MovesToUndefended
        } else if board.attacks_to(square, side, board.occupied()).any() {
            Rule::RemovesDefender
        } else {
            Rule::LeavesUndefended
        };
        return Some(piece(rule, &[]));
    }
    let difference = value(role) - value(capture.role());
    let cheaper = capture.role() != Role::King && difference > 0 && cost >= difference;
    cheaper.then(|| {
        piece(
            Rule::CheaperAttacker,
            &[("attacker", name(capture.role()).to_string())],
        )
    })
}

/// The best move takes a piece that has no defender. The error does not take
/// it.
fn free(position: &Chess, best: &[Move], error: Move, cost: i32) -> Option<Explanation> {
    let &capture = best.first()?;
    let (role, square) = taken(position, capture)?;
    (undefended(position, capture) && error.to() != square && cost >= value(role)).then(|| {
        Rule::MissesFreePiece.explain(&[
            ("piece", name(role).to_string()),
            ("square", square.to_string()),
            ("san", san(position, capture)),
        ])
    })
}

struct Fork {
    piece: Role,
    square: Square,
    san: String,
    targets: [Role; 2],
}

impl Fork {
    fn explain(&self, rule: Rule) -> Explanation {
        rule.explain(&[
            ("piece", name(self.piece).to_string()),
            ("square", self.square.to_string()),
            ("san", self.san.clone()),
            ("first", name(self.targets[0]).to_string()),
            ("second", name(self.targets[1]).to_string()),
        ])
    }
}

/// The first move of the line attacks two pieces, nothing can take the piece
/// that moved, and its next move takes one of the two.
fn fork(position: &Chess, line: &[Move]) -> Option<Fork> {
    let [first, _, second, ..] = *line else {
        return None;
    };
    let after = next(position, first);
    let (board, square) = (after.board(), first.to());
    let piece = board.role_at(square)?;
    if first.is_castle() || piece == Role::King || can_take(&after, square) {
        return None;
    }
    let victims: Bitboard = board.attacks_from(square) & board.by_color(after.turn());
    let mut targets: Vec<(Square, Role)> = victims
        .into_iter()
        .filter_map(|square| Some((square, board.role_at(square)?)))
        .filter(|&(square, role)| {
            let defenders = board.attacks_to(square, after.turn(), board.occupied());
            role == Role::King
                || value(role) > value(piece)
                || (role != Role::Pawn && defenders.is_empty())
        })
        .collect();
    let wins = second.from() == Some(square)
        && second.is_capture()
        && targets.iter().any(|(target, _)| *target == second.to());
    if targets.len() < 2 || !wins || gain(position, line).0 < 2 {
        return None;
    }
    let order = |role: Role| if role == Role::King { 99 } else { value(role) };
    targets.sort_by_key(|(_, role)| std::cmp::Reverse(order(*role)));
    Some(Fork {
        piece,
        square,
        san: san(position, first),
        targets: [targets[0].1, targets[1].1],
    })
}

fn can_take(position: &Chess, square: Square) -> bool {
    position
        .legal_moves()
        .iter()
        .any(|m| m.is_capture() && m.to() == square)
}

struct Pin {
    piece: Role,
    square: Square,
    san: String,
}

impl Pin {
    fn explain(&self, rule: Rule) -> Explanation {
        rule.explain(&[
            ("piece", name(self.piece).to_string()),
            ("square", self.square.to_string()),
            ("san", self.san.clone()),
        ])
    }
}

/// The first move of the line pins a piece to its king, and the next move of
/// the same side takes the piece.
fn pin(position: &Chess, line: &[Move]) -> Option<Pin> {
    let [first, answer, second, ..] = *line else {
        return None;
    };
    let after = next(position, first);
    let (board, from) = (after.board(), first.to());
    let side = after.turn();
    let king = board.king_of(side)?;
    if first.is_castle() || can_take(&after, from) || !board.sliders().contains(from) {
        return None;
    }
    let between = attacks::between(from, king) & board.occupied();
    let square = between.single_square()?;
    let piece = board.role_at(square)?;
    let pinned = board.by_color(side).contains(square)
        && board.attacks_from(from).contains(square)
        // Without the piece, the slider attacks the king.
        && attacks::attacks(from, board.piece_at(from)?, board.occupied() ^ between)
            .contains(king);
    let lost = answer.from() != Some(square) && second.is_capture() && second.to() == square;
    (pinned && lost && piece != Role::Pawn && gain(position, line).0 >= 2).then(|| Pin {
        piece,
        square,
        san: san(position, first),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::line;

    const EVEN: Score = Score::Centipawns(0);
    const BAD: Score = Score::Centipawns(-400);
    const GOOD: Score = Score::Centipawns(400);

    /// The explanations of the first line, when the second one is the best.
    fn of(fen: &str, played: (&str, Score), best: (&str, Score)) -> Vec<Explanation> {
        let (position, played) = line(fen, played.0, played.1);
        let (_, best) = line(fen, best.0, best.1);
        explain(&position, &played, &best)
    }

    fn rules(fen: &str, played: (&str, Score), best: (&str, Score)) -> Vec<Rule> {
        let found = of(fen, played, best);
        for explanation in &found {
            assert!(!explanation.text.contains('{'), "{}", explanation.text);
        }
        found.iter().map(|one| one.rule).collect()
    }

    #[test]
    fn says_that_a_move_permits_mate() {
        let fen = "rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2";
        let found = of(fen, ("g2g4 d8h4", Score::Mate(-1)), ("e2e4", EVEN));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "This permits mate in 1.");
        assert_eq!(found[0].parameters["moves"], "1");
    }

    #[test]
    fn a_mate_that_nobody_can_stop_needs_no_explanation() {
        let fen = "rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2";
        let lost = (("g2g4", Score::Mate(-1)), ("e2e4", Score::Mate(-5)));
        assert!(rules(fen, lost.0, lost.1).is_empty());
    }

    #[test]
    fn names_the_mate_that_a_move_misses() {
        let fen = "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1";
        let best = ("a1a8", Score::Mate(1));
        let found = of(fen, ("h2h3 h7h6", GOOD), best);
        assert_eq!(found[0].text, "Ra8# gives mate in 1.");
        // A slower mate is still a win.
        assert!(rules(fen, ("a1a7", Score::Mate(4)), best).is_empty());
    }

    #[test]
    fn knows_a_stalemate() {
        let fen = "7k/8/5K2/6Q1/8/8/8/8 w - - 0 1";
        let mate = ("g5g7", Score::Mate(1));
        assert_eq!(rules(fen, ("g5g6", EVEN), mate), [Rule::Stalemate]);
        // A draw that saves a lost game is not an error.
        assert!(rules(fen, ("g5g6", EVEN), ("f6f7", BAD)).is_empty());
    }

    #[test]
    fn a_piece_that_had_no_defender_still_has_none() {
        // The bishop on b2 attacks the knight on f6.
        let fen = "4k3/8/5n2/8/8/8/1B5P/4K3 b - - 0 1";
        let found = of(
            fen,
            ("e8d8 b2f6 d8c8 h2h4", BAD),
            ("f6g4 h2h3 g4e5 b2e5", EVEN),
        );
        // The best line here also loses the knight, so nothing is certain.
        assert!(found.is_empty());
        let found = of(fen, ("e8d8 b2f6 d8c8", BAD), ("f6g4 h2h3 g4h6", EVEN));
        assert_eq!(found[0].rule, Rule::LeavesUndefended);
        assert_eq!(
            found[0].text,
            "This leaves the knight on f6 with no defender. Bxf6+ wins it."
        );
    }

    #[test]
    fn a_piece_loses_its_defender() {
        // The king on e7 defends the knight.
        let fen = "8/4k3/5n2/8/8/8/1B5P/4K3 b - - 0 1";
        let found = rules(fen, ("e7d7 b2f6 d7c7", BAD), ("e7e6 h2h3", EVEN));
        assert_eq!(found, [Rule::RemovesDefender]);
    }

    #[test]
    fn a_piece_moves_to_a_square_with_no_defender() {
        let fen = "4k3/8/8/3n4/8/8/1B5P/4K3 b - - 0 1";
        let found = rules(fen, ("d5f6 b2f6 e8d7", BAD), ("e8e7 h2h3", EVEN));
        assert_eq!(found, [Rule::MovesToUndefended]);
    }

    #[test]
    fn a_defended_piece_is_not_without_defender() {
        // The pawn on g7 takes back, so Black loses nothing.
        let fen = "4k3/6p1/8/3n4/8/8/1B5P/4K3 b - - 0 1";
        let found = rules(fen, ("d5f6 b2f6 g7f6", BAD), ("e8e7 h2h3", EVEN));
        assert!(found.is_empty());
    }

    #[test]
    fn a_pawn_takes_a_defended_rook() {
        let fen = "4k3/8/4p3/8/8/2P5/3R4/4K3 w - - 0 1";
        let found = of(
            fen,
            ("d2d5 e6d5 e1e2 e8e7", BAD),
            ("d2d4 e8e7", Score::Centipawns(100)),
        );
        // Nothing defends d5 here.
        assert_eq!(found[0].rule, Rule::MovesToUndefended);
        let fen = "4k3/8/4p3/8/2P5/8/3R4/4K3 w - - 0 1";
        let found = of(fen, ("d2d5 e6d5 c4d5 e8e7", BAD), ("d2d4 e8e7", GOOD));
        assert_eq!(found[0].rule, Rule::CheaperAttacker);
        assert_eq!(found[0].text, "A pawn can take the rook on d5 with exd5.");
    }

    #[test]
    fn a_trade_is_not_a_cheaper_attacker() {
        let fen = "3rk3/8/8/8/8/p7/3R4/2K5 w - - 0 1";
        let best = ("d2d8 e8d8 c1b1 d8d7 b1a2 d7d6 a2a3", GOOD);
        let found = of(fen, ("c1c2 d8d2 c2d2", EVEN), best);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "Rxd8+ wins a pawn.");
    }

    /// A black knight on d4 can go to c2 and attack the king and the rook.
    const FORK: &str = "4k3/8/8/8/3n4/8/6PP/R3K3 w - - 0 1";

    #[test]
    fn says_that_a_move_permits_a_fork() {
        let found = of(FORK, ("h2h3 d4c2 e1d2 c2a1", BAD), ("e1d2 e8e7", GOOD));
        assert_eq!(found[0].rule, Rule::AllowsFork);
        assert_eq!(
            found[0].text,
            "This permits a fork. After Nc2+, the knight on c2 attacks the king and the rook."
        );
    }

    #[test]
    fn a_piece_that_somebody_can_take_gives_no_fork() {
        // The bishop on d3 can take the knight on c2.
        let fen = "4k3/8/8/8/3n4/3B4/6PP/R3K3 w - - 0 1";
        let found = rules(fen, ("h2h3 d4c2 e1d2 c2a1", BAD), ("e1d2 e8e7", GOOD));
        assert!(!found.contains(&Rule::AllowsFork));
    }

    #[test]
    fn names_the_fork_that_a_move_misses() {
        let fen = "4k3/8/8/8/3n4/8/6PP/R3K3 b - - 0 1";
        let found = of(
            fen,
            ("e8e7 e1d2", Score::Centipawns(-200)),
            ("d4c2 e1d2 c2a1 d2c1", GOOD),
        );
        assert_eq!(found[0].rule, Rule::MissesFork);
        assert_eq!(found[0].parameters["second"], "rook");
    }

    #[test]
    fn says_that_a_piece_is_lost_in_a_pin() {
        // Re1 pins the bishop on e5 to the king on e8, then f4 attacks it
        // and takes it.
        let fen = "4k3/8/8/4b3/5P2/8/8/R5K1 w - - 0 1";
        let (position, best) = line(fen, "a1e1 e8d7 e1e5", GOOD);
        // The king left the line, but the rook still takes the bishop.
        assert!(pin(&position, &best.moves).is_some());
        let found = of(fen, ("g1g2 e5a1", BAD), ("a1e1 e8d7 e1e5 d7d6", GOOD));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_rook_pins_the_knight() {
        let fen = "4k3/8/8/4n3/8/8/6PP/R5K1 b - - 0 1";
        let found = of(
            fen,
            ("e8e7 a1e1 e7d6 e1e5 d6e5", BAD),
            ("e8d7 a1e1 e5c6", EVEN),
        );
        // The king takes back, so White wins no piece.
        assert!(found.iter().all(|one| one.rule != Rule::AllowsPin));
        let found = of(fen, ("e8f8 a1a8 f8e7 a8a1", EVEN), ("e8d7 a1e1 e5c6", EVEN));
        assert!(found.is_empty());
        let fen = "4k3/8/8/4n3/7p/8/6PP/R5K1 b - - 0 1";
        let found = of(
            fen,
            ("h4h3 a1e1 h3g2 e1e5 e8f7 g1g2", BAD),
            ("e8d7 a1e1 e5c6", EVEN),
        );
        assert_eq!(found[0].rule, Rule::AllowsPin);
        assert_eq!(
            found[0].text,
            "After Re1, the knight on e5 is pinned to the king and is lost."
        );
    }

    #[test]
    fn names_the_pin_that_a_move_misses() {
        // The pawn on d6 defends the knight, so it is not free.
        let fen = "4k3/8/3p4/4n3/7p/5P2/6PP/R5K1 w - - 0 1";
        let (position, best) = line(fen, "a1e1 h4h3 f3f4 h3g2 f4e5", GOOD);
        // The second move does not take the knight, so the rule is silent.
        assert!(pin(&position, &best.moves).is_none());
        let fen = "4k3/8/8/4n3/7p/8/6PP/R5K1 w - - 0 1";
        let found = rules(fen, ("g1f1 e8d7", EVEN), ("a1e1 h4h3 e1e5 e8f7 g2h3", GOOD));
        assert_eq!(found, [Rule::MissesPin]);
    }

    #[test]
    fn knows_the_loss_of_the_exchange() {
        // The rook on e3 takes a defended bishop.
        let fen = "4k3/8/3p4/4b3/8/4R3/8/4K3 w - - 0 1";
        let found = rules(fen, ("e3e5 d6e5 e1e2", BAD), ("e1e2 e8e7", GOOD));
        assert_eq!(found, [Rule::LosesExchange]);
        // The rook can also take the bishop one move later.
        let fen = "4k3/8/3p4/4b3/8/4R1P1/5P2/4K3 w - - 0 1";
        let found = rules(fen, ("e3e4 e8d7 e4e5 d6e5 e1e2", BAD), ("e1e2 e8e7", GOOD));
        assert_eq!(found, [Rule::LosesExchange]);
    }

    #[test]
    fn names_a_free_piece() {
        let fen = "4k3/8/8/4b3/8/5N2/8/4K3 w - - 0 1";
        let found = of(fen, ("e1e2 e8e7", EVEN), ("f3e5 e8e7", GOOD));
        assert_eq!(
            found[0].text,
            "The bishop on e5 has no defender. Nxe5 wins it."
        );
        // A pawn defends the bishop now, so the trade wins nothing.
        let fen = "4k3/8/3p4/4b3/8/5N2/8/4K3 w - - 0 1";
        assert!(rules(fen, ("e1e2 e8e7", EVEN), ("f3e5 d6e5", GOOD)).is_empty());
    }

    #[test]
    fn says_nothing_when_the_material_stays() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let found = rules(start, ("g2g4 d7d5", BAD), ("e2e4 e7e5", EVEN));
        assert!(found.is_empty());
    }

    #[test]
    fn two_pawns_are_not_the_exchange() {
        // From a game on Lichess. White loses two pawns. The rooks and the
        // minor pieces are equal.
        let fen = "r3k1nr/1pp1q1pp/2n1bp2/4p3/1pQ1P3/2P1BN2/PP3PPP/RN1R2K1 w kq - 3 13";
        let found = of(
            fen,
            ("c4e2 a8a2 a1a2 e6a2 e2b5 a2b1 d1b1 b4c3 h2h3", BAD),
            ("c4b5 e6c8 e3c5 e7e6", EVEN),
        );
        assert!(found.iter().all(|one| one.rule != Rule::LosesExchange));
    }

    #[test]
    fn a_trade_of_pawns_wins_nothing() {
        // From a game on Lichess. The pawn takes a pawn, and a pawn takes it.
        let fen = "2kr2nr/pbpq2pp/1pn1pp2/2Pp4/1P1P4/P1N1PN2/5PPP/R2QKB1R w KQ - 1 11";
        let found = of(
            fen,
            ("c5b6 c7b6 a3a4 d7e7 a1b1 c6b4 a4a5 b6a5 f1e2", BAD),
            ("b4b5 c6b8 c5c6 b8c6 b5c6 d7c6 c3b5", EVEN),
        );
        assert_eq!(found[0].text, "This loses 2 pawns.");
    }

    #[test]
    fn a_player_who_takes_the_piece_does_not_miss_it() {
        // Blackmar-Diemer. The queen takes the pawn, and the knight is better.
        let fen = "rnbqkbnr/ppp1pppp/8/8/3P4/5p2/PPP3PP/RNBQKBNR w KQkq - 0 4";
        let found = rules(
            fen,
            ("d1f3 d8d4 b1c3 g8f6", EVEN),
            ("g1f3 g8f6 b1c3 g7g6", Score::Centipawns(20)),
        );
        assert!(!found.contains(&Rule::MissesFreePiece));
    }

    #[test]
    fn a_promotion_is_not_a_lost_queen() {
        let fen = "4k3/8/8/8/8/8/p6P/4K3 w - - 0 1";
        let found = rules(fen, ("h2h3 a2a1q e1e2", BAD), ("e1d2 e8e7", EVEN));
        assert!(found.is_empty());
    }

    #[test]
    fn tells_the_material_when_no_other_rule_is_certain() {
        // The queen comes first and takes the knight later.
        let fen = "3qk3/8/8/8/6N1/8/6PP/6K1 w - - 0 1";
        let found = of(fen, ("h2h3 d8d4 g1h2 d4g4 h3g4", BAD), ("g4e3 e8e7", EVEN));
        // White gets the queen for the knight here.
        assert!(found.is_empty());
        let found = of(
            fen,
            ("g1h1 d8c8 h1g1 c8g4 g1f2 g4f4", BAD),
            ("g4e3 e8e7", EVEN),
        );
        assert_eq!(found[0].text, "This loses a piece.");
    }

    #[test]
    fn the_explanation_survives_json() {
        let found = of(FORK, ("h2h3 d4c2 e1d2 c2a1", BAD), ("e1d2 e8e7", GOOD));
        let json = serde_json::to_string(&found).unwrap();
        assert!(json.contains("\"allows_fork\""));
        let back: Vec<Explanation> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, found);
    }
}
