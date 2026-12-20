//! The review of a game as one HTML file.
//!
//! The file has the board, the moves, the graph, and the comments. It needs
//! no other file, and its rules do not let it use the network. The texts are
//! data for the page, so a text from a PGN file cannot become a part of it.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use imperator_core::Game;
use imperator_core::pgn::{Eval, Note, Record, Score, Variation};
use serde_json::{Value, json};
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color as Side, KnownOutcome, Position, Square};

use crate::film::{clock_text, player};
use crate::picture::{brush, steps};
use crate::{Picture, Theme, clean, clean_line, drawing};

const PAGE: &str = include_str!("page/page.html");
/// The signs that one text can have.
const TEXT: usize = 20_000;

/// A game with its review. Change the fields, then write it.
///
/// The notes of the record have the comments, the evaluations, the arrows,
/// and the marks such as `??`.
#[derive(Clone, Debug)]
pub struct ReviewPage<'a> {
    pub record: &'a Record,
    pub theme: &'a Theme,
    /// The side at the bottom.
    pub side: Side,
    /// Some sentences about the full game.
    pub summary: String,
    /// The rows of a table: a name, then the values of White and of Black.
    /// For example `["Accuracy", "91%", "78%"]`.
    pub rows: Vec<[String; 3]>,
    /// The number of moves up to a key moment, and a text about it.
    pub moments: Vec<(usize, String)>,
}

impl<'a> ReviewPage<'a> {
    pub fn new(record: &'a Record, theme: &'a Theme) -> ReviewPage<'a> {
        ReviewPage {
            record,
            theme,
            side: Side::White,
            summary: String::new(),
            rows: Vec::new(),
            moments: Vec::new(),
        }
    }

    /// The HTML file.
    pub fn to_html(&self) -> String {
        let record = self.record;
        let players = [Side::White, Side::Black].map(|side| player(record, side));
        let title = format!("{} - {}", players[0].0, players[1].0);
        let mut tree = Tree::new(self.theme);
        let main = tree.line(&Line::of_record(record), None);
        let last = main.len() - 1;
        let moments = self.moments.iter();
        let moments =
            moments.map(|(moves, text)| json!([main[(*moves).min(last)], clean(text, TEXT)]));
        let rows = self.rows.iter();
        let rows = rows.map(|row| row.each_ref().map(|text| clean_line(text, 200)));
        let pieces = crate::PieceSet::pieces().map(|piece| {
            let file = BASE64_STANDARD.encode(self.theme.pieces.svg(piece));
            (piece.char().to_string(), Value::from(file))
        });
        let data = json!({
            "title": title,
            "about": about(record),
            "result": record.outcome.map(result),
            "players": players,
            "black": self.side == Side::Black,
            "colors": self.theme.colors,
            "picture": self.theme.picture.as_ref().map(|picture| picture.link()),
            "pieces": pieces.collect::<serde_json::Map<_, _>>(),
            "summary": clean(&self.summary, TEXT),
            "rows": rows.collect::<Vec<_>>(),
            "moments": moments.collect::<Vec<_>>(),
            "main": main,
            "nodes": tree.nodes,
        });
        // With no "<" the data cannot close its element.
        let data = data.to_string().replace('<', "\\u003c");
        let (start, rest) = PAGE.split_once("@@TITLE@@").unwrap_or((PAGE, ""));
        let (middle, end) = rest.split_once("@@DATA@@").unwrap_or((rest, ""));
        let title = drawing::escape(&title);
        [start, &title, middle, &data, end].concat()
    }
}

/// The place, the date, and the opening.
fn about(record: &Record) -> String {
    let tag = |name: &str| {
        let text = clean_line(record.tag(name).unwrap_or_default(), 200);
        let empty = text.chars().all(|c| matches!(c, '?' | '.' | '-'));
        (!empty).then_some(text)
    };
    let names = ["Event", "Site", "Date", "Opening", "ECO", "Termination"];
    let mut parts: Vec<String> = names.into_iter().filter_map(tag).collect();
    parts.extend(record.outcome.map(|outcome| result(outcome).to_string()));
    parts.join(" · ")
}

fn result(outcome: KnownOutcome) -> &'static str {
    match outcome {
        KnownOutcome::Draw => "Draw (1/2-1/2)",
        KnownOutcome::Decisive { winner } => winner.fold_wb("White wins (1-0)", "Black wins (0-1)"),
    }
}

/// The moves of a game or of a variation.
struct Line<'a> {
    game: &'a Game,
    start: &'a Note,
    notes: &'a [Note],
    variations: &'a [Variation],
    /// The text of the clocks of White and Black after each position.
    clocks: Vec<[String; 2]>,
}

impl<'a> Line<'a> {
    fn of_record(record: &'a Record) -> Line<'a> {
        let start = record.time_control().map(|(start, _)| clock_text(start));
        let known = record.clocks.iter().any(Option::is_some);
        let start = start.filter(|_| known).unwrap_or_default();
        Line {
            game: &record.game,
            start: &record.start,
            notes: &record.notes,
            variations: &record.variations,
            clocks: clocks(&record.game, &record.clocks, [start.clone(), start]),
        }
    }
}

fn clocks(
    game: &Game,
    clocks: &[Option<std::time::Duration>],
    mut now: [String; 2],
) -> Vec<[String; 2]> {
    let mut all = vec![now.clone()];
    for (index, position) in game.positions()[..game.moves().len()].iter().enumerate() {
        if let Some(clock) = clocks.get(index).copied().flatten() {
            now[position.turn().fold_wb(0, 1)] = clock_text(clock);
        }
        all.push(now.clone());
    }
    all
}

/// All positions of the page. A position knows its neighbors by their
/// numbers.
struct Tree<'a> {
    theme: &'a Theme,
    nodes: Vec<Value>,
}

impl Tree<'_> {
    fn new(theme: &Theme) -> Tree<'_> {
        let nodes = Vec::new();
        Tree { theme, nodes }
    }

    /// Adds a line and gives the numbers of its positions. The first number
    /// is the position before the first move, which a variation has from its
    /// parent: the number, and the half-moves before it.
    fn line(&mut self, line: &Line, parent: Option<(usize, usize)>) -> Vec<usize> {
        let first = match parent {
            Some((number, _)) => number,
            None => {
                self.add(line, 0, 0);
                self.nodes.len() - 1
            }
        };
        let before = parent.map_or(0, |(_, before)| before);
        let mut numbers = vec![first];
        for moves in 1..=line.game.moves().len() {
            let (number, back) = (self.nodes.len(), numbers[moves - 1]);
            self.add(line, moves, before + moves);
            self.nodes[number]["back"] = back.into();
            if moves > 1 || parent.is_none() {
                self.nodes[back]["next"] = number.into();
            } else {
                self.nodes[number]["intro"] = clean(&line.start.comment, TEXT).into();
            }
            numbers.push(number);
        }
        for variation in line.variations {
            let at = variation.at.min(line.game.moves().len());
            let own = Line {
                game: &variation.game,
                start: &variation.start,
                notes: &variation.notes,
                variations: &variation.variations,
                clocks: clocks(&variation.game, &variation.clocks, line.clocks[at].clone()),
            };
            let ids = self.line(&own, Some((numbers[at], before + at)));
            // The page shows it after the move that it replaces.
            let shown = numbers.get(at + 1).or(numbers.last()).copied();
            if let (Some(shown), true) = (shown, ids.len() > 1)
                && let Some(lines) = self.nodes[shown]["lines"].as_array_mut()
            {
                lines.push(ids[1..].into());
            }
        }
        numbers
    }

    fn add(&mut self, line: &Line, moves: usize, ply: usize) {
        let game = line.game;
        let position = &game.positions()[moves];
        let empty = Note::default();
        let note = match moves.checked_sub(1) {
            None => line.start,
            Some(index) => line.notes.get(index).unwrap_or(&empty),
        };
        let last = moves.checked_sub(1).map(|index| {
            let before = &game.positions()[index];
            (before, game.moves()[index])
        });
        let san = last.map(|(before, play)| SanPlus::from_move(before.clone(), play).to_string());
        let white = last.is_some_and(|(before, _)| before.turn() == Side::White);
        let number = last.map(|(before, _)| {
            let dots = before.turn().fold_wb(".", "...");
            format!("{}{dots}", before.fullmoves())
        });
        let number_of = |square: Square| u32::from(square);
        let squares = last.and_then(|(_, play)| steps(&play).first().copied());
        let squares = squares.map(|(from, to)| vec![number_of(from), number_of(to)]);
        let colors = &self.theme.colors;
        let arrows = note.arrows.iter().filter(|arrow| arrow.from != arrow.to);
        let arrows = arrows.map(|arrow| {
            let color = brush(arrow.brush, colors.arrow);
            json!([color, number_of(arrow.from), number_of(arrow.to)])
        });
        let circles = note.circles.iter();
        let circles = circles
            .map(|circle| json!([brush(circle.brush, colors.circle), number_of(circle.square)]));
        self.nodes.push(json!({
            "ply": ply,
            "board": position.board().board_fen().to_string(),
            "san": san,
            "number": number,
            "white": white,
            "last": squares.unwrap_or_default(),
            "check": Picture::new(position).check.map(number_of),
            "mark": note.nags.iter().find_map(|nag| mark(*nag)),
            "comment": clean(&note.comment, TEXT),
            "eval": note.eval.map(eval_text).unwrap_or_default(),
            "chance": chance(position, note.eval),
            "clocks": line.clocks[moves],
            "arrows": arrows.collect::<Vec<_>>(),
            "circles": circles.collect::<Vec<_>>(),
            "lines": [],
            "back": null,
            "next": null,
        }));
    }
}

/// The sign of a mark. The other numbers of a PGN file have no sign here.
fn mark(nag: u8) -> Option<&'static str> {
    Some(match nag {
        1 => "!",
        2 => "?",
        3 => "!!",
        4 => "??",
        5 => "!?",
        6 => "?!",
        7 => "□",
        _ => return None,
    })
}

fn eval_text(eval: Eval) -> String {
    match eval.score {
        Score::Centipawns(score) => format!("{:+.2}", f64::from(score) / 100.0),
        Score::Mate(moves) if moves < 0 => format!("-M{}", moves.unsigned_abs()),
        Score::Mate(moves) => format!("+M{moves}"),
    }
}

/// The chance of White to win, from 0 to 100.
fn chance(position: &Chess, eval: Option<Eval>) -> Option<f64> {
    if let Some(outcome) = position.outcome().known() {
        return Some(match outcome {
            KnownOutcome::Draw => 50.0,
            KnownOutcome::Decisive { winner } => winner.fold_wb(100.0, 0.0),
        });
    }
    Some(match eval?.score {
        Score::Mate(moves) if moves < 0 => 0.0,
        Score::Mate(_) => 100.0,
        Score::Centipawns(score) => {
            // Lichess measured this number with its games.
            let chance = 100.0 / (1.0 + (-0.003_682_08 * f64::from(score)).exp());
            (chance * 10.0).round() / 10.0
        }
    })
}

#[cfg(test)]
mod tests {
    use imperator_core::pgn::Records;

    use super::*;

    fn data(page: &str) -> Value {
        let (_, rest) = page.split_once("id=\"data\">").unwrap();
        let (data, _) = rest.split_once("</script>").unwrap();
        serde_json::from_str(data).unwrap()
    }

    fn page(pgn: &str, change: impl Fn(&mut ReviewPage)) -> String {
        let record = Records::new(pgn.as_bytes()).next().unwrap().unwrap();
        let theme = Theme::default();
        let mut page = ReviewPage::new(&record, &theme);
        change(&mut page);
        page.to_html()
    }

    const GAME: &str = "[White \"A\"]\n[Black \"B\"]\n[TimeControl \"60+0\"]\n\n\
        1. e4 $1 { [%eval 0.3] [%clk 0:00:58] [%csl Re4] } e5 { [%eval #-3] } \
        ( { Better: } 1... c5 { Sharp } 2. Nf3 ( 2. c3 d5 ) d6 ) 2. Qh5 $4 Nc6 3. Bc4 Nf6 4. Qxf7# 1-0\n";

    #[test]
    fn the_page_has_each_move_and_its_notes() {
        let data = data(&page(GAME, |page| {
            page.moments.push((3, "An early queen".to_string()));
            page.moments.push((900, "The end".to_string()));
            page.rows.push(["Accuracy", "91%", "78%"].map(String::from));
        }));
        let nodes = data["nodes"].as_array().unwrap();
        assert_eq!(data["main"], json!([0, 1, 2, 3, 4, 5, 6, 7]));
        assert_eq!(
            data["moments"],
            json!([[3, "An early queen"], [7, "The end"]])
        );
        let first = &nodes[1];
        assert_eq!(
            (
                &first["san"],
                &first["number"],
                &first["mark"],
                &first["eval"]
            ),
            (&json!("e4"), &json!("1."), &json!("!"), &json!("+0.30"))
        );
        assert_eq!(first["last"], json!([12, 28]));
        assert_eq!(first["clocks"], json!(["0:58", "1:00"]));
        assert_eq!(first["circles"][0][1], 28);
        assert_eq!(first["chance"], 52.8);
        assert_eq!(
            (&nodes[2]["chance"], &nodes[2]["eval"]),
            (&json!(0.0), &json!("-M3"))
        );
        assert_eq!(nodes[3]["chance"], Value::Null);
        assert_eq!(
            (&nodes[7]["chance"], &nodes[7]["check"]),
            (&json!(100.0), &json!(60))
        );
        assert_eq!(nodes[7]["next"], Value::Null);
    }

    #[test]
    fn a_variation_has_its_place() {
        let data = data(&page(GAME, |_| {}));
        let nodes = &data["nodes"];
        // The line is in place of the first move of Black.
        assert_eq!(nodes[2]["lines"], json!([[8, 9, 10]]));
        assert_eq!(
            (&nodes[8]["san"], &nodes[8]["intro"]),
            (&json!("c5"), &json!("Better:"))
        );
        assert_eq!(
            (&nodes[8]["back"], &nodes[8]["next"]),
            (&json!(1), &json!(9))
        );
        assert_eq!(
            (&nodes[1]["next"], &nodes[8]["ply"]),
            (&json!(2), &json!(2))
        );
        assert_eq!(nodes[9]["lines"], json!([[11, 12]]));
        assert_eq!(
            (&nodes[11]["back"], &nodes[11]["ply"]),
            (&json!(8), &json!(3))
        );
        assert_eq!(nodes[8]["clocks"], json!(["0:58", "1:00"]));
    }

    #[test]
    fn a_text_cannot_become_a_part_of_the_page() {
        let bad = "</script><img src=x onerror=alert(1)><!--<script>@@DATA@@";
        let pgn =
            format!("[White \"{bad}\"]\n[Event \"{bad}\"]\n\n{{ {bad} }} 1. e4 {{ {bad} }} *\n");
        let page = page(&pgn, |page| {
            page.summary = bad.to_string();
            page.rows.push([bad, bad, bad].map(String::from));
            page.moments.push((1, bad.to_string()));
        });
        assert!(!page.contains("<img"));
        assert_eq!(
            page.matches("<script").count(),
            PAGE.matches("<script").count()
        );
        assert_eq!(page.matches("</script>").count(), 2);
        let data = data(&page);
        assert_eq!(data["summary"], bad);
        assert_eq!(data["nodes"][1]["comment"], bad);
        assert!(data["title"].as_str().unwrap().contains(bad));
    }

    #[test]
    fn the_page_has_no_address() {
        let page = page(GAME, |_| {});
        let addresses = page.matches("http").count();
        // One is the name of SVG, and one is a name in the rules of the page.
        assert_eq!(addresses, 2);
        assert!(page.contains("http://www.w3.org/2000/svg"));
        assert!(page.contains("default-src 'none'"));
    }

    #[test]
    fn a_game_with_no_moves_has_a_page() {
        let data = data(&page("[Result \"*\"]\n\n*\n", |_| {}));
        assert_eq!(data["main"], json!([0]));
        assert_eq!(data["title"], "White - Black");
    }
}
