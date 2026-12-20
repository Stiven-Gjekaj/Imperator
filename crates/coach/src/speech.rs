//! The English text that a voice reads aloud. The window has the voice.

use imperator_analysis::Quality;

use crate::explain::Explanation;
use crate::review::{MoveReview, Review, Side};

/// A move in words, for example `knight takes e5, check` for `Nxe5+`.
pub fn say(san: &str) -> String {
    let plain = san.trim_end_matches(['+', '#']);
    let end = match san.chars().last() {
        Some('#') => ", checkmate",
        Some('+') => ", check",
        _ => "",
    };
    let words = match plain {
        "O-O" => "castles short".to_string(),
        "O-O-O" => "castles long".to_string(),
        _ => piece_move(plain),
    };
    words + end
}

fn piece(letter: char) -> Option<&'static str> {
    Some(match letter {
        'N' => "knight",
        'B' => "bishop",
        'R' => "rook",
        'Q' => "queen",
        'K' => "king",
        _ => return None,
    })
}

fn piece_move(san: &str) -> String {
    let (san, promotion) = match san.split_once('=') {
        Some((san, role)) => (san, role.chars().next().and_then(piece)),
        None => (san, None),
    };
    // A text from a file can have any characters, so no index can panic.
    let Some(split) = san
        .len()
        .checked_sub(2)
        .filter(|at| san.is_char_boundary(*at))
    else {
        return san.to_string();
    };
    let (start, square) = san.split_at(split);
    let mut letters = start.chars().peekable();
    let mut words: Vec<String> = Vec::new();
    if let Some(name) = letters.peek().copied().and_then(piece) {
        words.push(name.into());
        letters.next();
    }
    let rest: String = letters.collect();
    let from = rest.trim_end_matches('x');
    if !from.is_empty() {
        words.push(from.into());
    }
    if rest.ends_with('x') {
        words.push("takes".into());
    } else if !from.is_empty() {
        words.push("to".into());
    }
    words.push(square.into());
    let mut text = words.join(" ");
    if let Some(name) = promotion {
        text += &format!(" and becomes a {name}");
    }
    text
}

fn explanation(explanation: &Explanation) -> String {
    let mut text = explanation.rule.pattern().to_string();
    for (name, value) in &explanation.parameters {
        let value = if name == "san" {
            say(value)
        } else {
            value.clone()
        };
        text = text.replace(&format!("{{{name}}}"), &value);
    }
    // The name of a move can be the first word of a sentence.
    let mut sentences = text.split(". ").map(capital).collect::<Vec<_>>();
    sentences.retain(|sentence| !sentence.is_empty());
    sentences.join(". ")
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        // A square stays small, because a voice reads `E5` as a name.
        Some(first) if !is_square(text) => first.to_uppercase().chain(letters).collect(),
        _ => text.to_string(),
    }
}

fn is_square(text: &str) -> bool {
    text.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
}

fn percent(share: f32) -> String {
    format!("{:.0} percent", share * 100.0)
}

fn name(side: Side) -> &'static str {
    match side {
        Side::White => "White",
        Side::Black => "Black",
    }
}

/// The text for one move.
pub fn of_move(review: &MoveReview) -> String {
    let judgement = match review.quality {
        Quality::Good => "This is a good move.",
        Quality::Inaccuracy => "This is an inaccuracy.",
        Quality::Mistake => "This is a mistake.",
        Quality::Blunder => "This is a blunder.",
    };
    let mut parts = vec![
        format!(
            "Move {}. {} plays {}.",
            review.number,
            name(review.side),
            say(&review.played.san)
        ),
        judgement.to_string(),
    ];
    parts.extend(review.explanations.iter().map(explanation));
    if review.quality != Quality::Good {
        parts.push(format!("The best move is {}.", say(&review.best.san)));
        if let Some(next) = &review.next_level {
            parts.push(format!(
                "At the level of {}, {} of the players find it.",
                next.elo,
                percent(next.play.share)
            ));
        }
    }
    parts.join(" ")
}

/// The text for a review. With a side, it speaks to the player of that side.
/// The moments come in the order of the game.
pub fn of_review(review: &Review, side: Option<Side>) -> String {
    let mut parts = Vec::new();
    let sides = match side {
        Some(side) => vec![(side, "Your accuracy".to_string(), "You")],
        None => [Side::White, Side::Black]
            .map(|side| (side, format!("The accuracy of {}", name(side)), name(side)))
            .into(),
    };
    for (side, accuracy, player) in sides {
        if let Some(value) = review.accuracy.get(side).all {
            parts.push(format!("{accuracy} is {value:.0} percent."));
        }
        let count = |quality| {
            let same = |m: &&MoveReview| m.side == side && m.quality == quality;
            review.moves.iter().filter(same).count()
        };
        let number = |count: usize, one: &str| match count {
            0 => format!("no {one}"),
            1 => format!("one {one}"),
            more => format!("{more} {one}s"),
        };
        parts.push(format!(
            "{player} made {} and {}.",
            number(count(Quality::Blunder), "blunder"),
            number(count(Quality::Mistake), "mistake")
        ));
    }
    let mut plies: Vec<usize> = review.moments.iter().map(|moment| moment.ply).collect();
    plies.sort_unstable();
    let moments: Vec<&MoveReview> = plies
        .iter()
        .filter_map(|ply| review.moves.iter().find(|m| m.ply == *ply))
        .collect();
    match moments.len() {
        0 => parts.push("No move decided the game.".into()),
        1 => parts.push("One moment decided the game.".into()),
        more => parts.push(format!("{more} moments decided the game.")),
    }
    parts.extend(moments.into_iter().map(of_move));
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::Setup;
    use crate::review::tests::review;

    #[test]
    fn reads_a_move_in_words() {
        for (san, words) in [
            ("e4", "e4"),
            ("exd5", "e takes d5"),
            ("Nf3", "knight f3"),
            ("Nxe5+", "knight takes e5, check"),
            ("Rad1", "rook a to d1"),
            ("R1xa3", "rook 1 takes a3"),
            ("O-O", "castles short"),
            ("O-O-O#", "castles long, checkmate"),
            ("bxa8=Q+", "b takes a8 and becomes a queen, check"),
        ] {
            assert_eq!(say(san), words);
        }
    }

    #[test]
    fn a_strange_text_does_not_stop_the_program() {
        for text in ["", "+", "é", "=", "xé", "N"] {
            say(text);
        }
    }

    fn lost_queen() -> Review {
        // The queen goes to a square where a pawn takes it.
        let mut found = review(
            "e2e4 e7e5 d1h5 b8c6 h5e5",
            Setup::default(),
            &[
                ("e2e4", [0, 0]),
                ("e7e5", [0, 0]),
                ("g1f3", [0, 0]),
                ("b8c6", [0, 0]),
                ("g1f3", [0, -900]),
            ],
        );
        let (position, played) = crate::testing::line(
            &found.moves[4].fen,
            "h5e5 c6e5",
            imperator_stockfish::Score::Centipawns(-900),
        );
        let (_, best) = crate::testing::line(
            &found.moves[4].fen,
            "g1f3",
            imperator_stockfish::Score::Centipawns(0),
        );
        found.moves[4].explanations = crate::explain::explain(&position, &played, &best);
        found
    }

    #[test]
    fn reads_a_move_and_its_reason() {
        let review = lost_queen();
        assert_eq!(
            of_move(&review.moves[4]),
            "Move 3. White plays queen takes e5, check. This is a blunder. \
             The queen on e5 has no defender there. Knight takes e5 wins it. \
             The best move is knight f3."
        );
        assert_eq!(
            of_move(&review.moves[0]),
            "Move 1. White plays e4. This is a good move."
        );
    }

    #[test]
    fn reads_the_review_of_one_player() {
        let review = lost_queen();
        let text = of_review(&review, Some(Side::White));
        assert!(
            text.contains("You made one blunder and no mistake."),
            "{text}"
        );
        assert!(
            text.contains("One moment decided the game. Move 3."),
            "{text}"
        );
        let text = of_review(&review, Some(Side::Black));
        assert!(text.contains("You made no blunder and no mistake."));
        let text = of_review(&review, None);
        assert!(
            text.contains("White made one blunder and no mistake. The accuracy of Black"),
            "{text}"
        );
        assert!(!text.contains("You"), "{text}");
    }
}
