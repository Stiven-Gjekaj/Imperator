//! The coach next to the board: it compares the moves of a game with the
//! moves of people at the same level.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use imperator_coach::explain::Explanation;
use imperator_coach::rating::{Evidence, Rating, rate};
use imperator_coach::review::{Choice, Evaluation};
use imperator_coach::time::Pace;
use imperator_coach::{MoveReview, Quality, Review, Reviewer, Setup, Side, puzzle, speech};
use imperator_core::Elo;
use imperator_core::pgn::{Arrow, Brush, Eval, Note, Record, Score};
use imperator_export::ReviewPage;
use imperator_library::{Document, Library, LibraryError, NewCard, openings};
use serde::{Deserialize, Serialize};
use shakmaty::san::San;
use shakmaty::{ByColor, Color, Square};
use slint::{ComponentHandle, SharedString};

use crate::app::{App, later, with};
use crate::library_view::model;
use crate::table::{Bot, Seat, Table, now_unix};
use crate::tree::ROOT;
use crate::voice::Voice;
use crate::words::{mark, t, tf};
use crate::{log, pick, ui};

/// The version of the documents that this file writes.
const VERSION: u32 = 1;

#[derive(Default)]
pub struct ReviewView {
    /// The review that the window shows. An older one does not write there.
    turn: Arc<AtomicU64>,
    state: Cell<i32>,
    moves: RefCell<Vec<MoveReview>>,
    /// The height of the graph after each move, for White.
    graph: RefCell<Vec<f32>>,
    /// The number of moves in the game.
    length: Cell<usize>,
    levels: Cell<ByColor<u16>>,
    pub done: RefCell<Option<Rc<Review>>>,
    rating: RefCell<String>,
    puzzles: RefCell<String>,
    voice: RefCell<Voice>,
}

/// What one game tells about the level of the person.
#[derive(Serialize, Deserialize)]
struct Proof {
    date: i64,
    evidence: Evidence,
}

impl App {
    pub fn connect_review(&self) {
        let data = self.window.global::<ui::ReviewData>();
        data.set_ready(true);
        data.on_start(|| with(|app| app.start_review()));
        data.on_go(|part| {
            with(|app| {
                let length = app.review.length.get() as f32;
                app.go_to_ply((part * length).round() as usize);
            });
        });
        // A moment is the position after the move, so that the panel tells
        // about this move.
        data.on_go_ply(|ply| with(|app| app.go_to_ply(ply as usize + 1)));
        data.on_try_again(|| with(|app| app.try_again()));
        data.on_show_best(|| with(|app| app.show_best()));
        data.on_say(|| with(|app| app.say_review()));
        data.on_share(|| with(|app| app.share_review()));
        let side = self.window.global::<ui::SideData>();
        side.on_review(|| with(|app| app.start_review()));
    }

    /// The window forgets the review. A review that runs continues, and the
    /// library gets it.
    pub fn close_review(&self) {
        let view = &self.review;
        view.turn.fetch_add(1, Ordering::Relaxed);
        view.state.set(0);
        view.moves.borrow_mut().clear();
        view.graph.borrow_mut().clear();
        view.done.replace(None);
        view.rating.borrow_mut().clear();
        view.puzzles.borrow_mut().clear();
        view.voice.borrow_mut().stop();
        self.window.global::<ui::SideData>().set_tab(0);
        self.show_review_state();
    }

    fn start_review(&self) {
        if self.review.state.get() != 0 {
            return;
        }
        let (record, slot, side, date) = {
            let table = self.table.borrow();
            let Some(table) = &*table else { return };
            if !table.over() || table.play.game().moves().is_empty() {
                return;
            }
            (table.record(), table.id.clone(), table.person(), table.date)
        };
        let setup = self.review_setup(&record, side);
        let turn = self.review.turn.fetch_add(1, Ordering::Relaxed) + 1;
        self.begin_review(record.game.moves().len(), &setup);
        self.review.state.set(1);
        self.show_review_state();

        let mut reviewer = Reviewer::new(record.game, setup);
        // After the moves, the coach measures the level of each player.
        let mut left: Option<Vec<Side>> = None;
        let store = self.store.clone();
        let age = store.age();
        self.mind.work(Box::new(move |brain, cancel| {
            let (maia, stockfish) = match brain.engines() {
                Ok(engines) => engines,
                Err(error) => {
                    let text = error.to_string();
                    later(move |app| app.review_failed(turn, text));
                    return false;
                }
            };
            let Some(sides) = &mut left else {
                let give = |one: &MoveReview| {
                    let one = one.clone();
                    later(move |app| app.review_move(turn, one));
                };
                match reviewer.run(maia, stockfish, cancel, give) {
                    Ok(true) => {
                        let review = reviewer.clone().finish();
                        later(move |app| app.review_complete(turn, review));
                        left = Some(vec![Side::Black, Side::White]);
                        return true;
                    }
                    Ok(false) => return true,
                    Err(error) => {
                        let text = error.to_string();
                        later(move |app| app.review_failed(turn, text));
                        return false;
                    }
                }
            };
            if let Some(next) = sides.last() {
                match reviewer.measure(maia, *next, cancel) {
                    Ok(true) => {
                        sides.pop();
                    }
                    Ok(false) => {}
                    Err(error) => {
                        log::say(format!("the coach cannot measure the level: {error}"));
                        sides.clear();
                    }
                }
                return true;
            }
            if store.age() != age {
                return false;
            }
            let review = reviewer.clone().finish();
            let slot = slot.clone();
            store.ask(
                move |library| keep(library, slot.get().copied(), &review, side, date),
                move |app, (rating, puzzles)| {
                    if app.review.turn.load(Ordering::Relaxed) == turn {
                        app.review.rating.replace(rating);
                        app.review.puzzles.replace(puzzles);
                        app.show_review_state();
                    }
                },
            );
            false
        }));
    }

    /// The levels: the file, then the setting of the person, then the level of
    /// the opponent.
    fn review_setup(&self, record: &Record, side: Option<Color>) -> Setup {
        let mut setup = Setup::of(record);
        let known = |color: Color| {
            let tag = color.fold_wb("WhiteElo", "BlackElo");
            let elo: Option<i64> = record.tag(tag).and_then(|text| text.parse().ok());
            elo.map(|elo| Elo::nearest(elo).get())
        };
        let own = Some(self.prefs.borrow().rating).filter(|rating| *rating > 0);
        for color in Color::ALL {
            let mine = own.filter(|_| side == Some(color));
            let level = known(color).or(mine).or(known(!color)).or(own);
            let level = level.unwrap_or(1500);
            match color {
                Color::White => setup.elo.white = level,
                Color::Black => setup.elo.black = level,
            }
        }
        if setup.opening.is_none() {
            setup.opening = openings::of(&record.game).map(|one| one.name.to_string());
        }
        setup
    }

    fn begin_review(&self, length: usize, setup: &Setup) {
        let view = &self.review;
        view.length.set(length);
        view.levels.set(ByColor {
            white: setup.elo.white,
            black: setup.elo.black,
        });
        view.graph.replace(vec![0.5]);
        self.window.global::<ui::SideData>().set_tab(1);
    }

    /// Shows a review from the library.
    pub fn show_review(&self, review: Review) {
        let setup = Setup {
            elo: review.elo,
            ..Setup::default()
        };
        self.begin_review(review.moves.len(), &setup);
        self.review.moves.replace(review.moves.clone());
        self.mark_moves();
        self.review_complete(self.review.turn.load(Ordering::Relaxed), review);
    }

    fn review_failed(&self, turn: u64, text: String) {
        if turn == self.review.turn.load(Ordering::Relaxed) {
            self.review.state.set(0);
            self.show_review_state();
        }
        self.toast(text);
    }

    fn review_move(&self, turn: u64, one: MoveReview) {
        let view = &self.review;
        if turn != view.turn.load(Ordering::Relaxed) {
            return;
        }
        view.graph.borrow_mut().push(height(one.after));
        view.moves.borrow_mut().push(one);
        self.mark_moves();
        self.show_review_state();
    }

    fn review_complete(&self, turn: u64, review: Review) {
        let view = &self.review;
        if turn != view.turn.load(Ordering::Relaxed) {
            return;
        }
        view.state.set(2);
        view.graph
            .replace(review.graph.iter().map(|point| point.white).collect());
        view.moves.replace(review.moves.clone());
        view.done.replace(Some(Rc::new(review)));
        self.show_review_state();
    }

    /// Gives the moves of the list their signs. A sign of a person stays.
    fn mark_moves(&self) {
        if let Some(table) = &mut *self.table.borrow_mut() {
            let main = table.tree.main();
            for one in &*self.review.moves.borrow() {
                let Some(node) = main.get(one.ply) else { break };
                let nags = &mut table.tree.node_mut(*node).note.nags;
                if let Some(nag) = nag(one.quality)
                    && !nags.iter().any(|nag| (1..=6).contains(nag))
                {
                    nags.push(nag);
                }
            }
        }
    }

    fn go_to_ply(&self, ply: usize) {
        self.walk(|tree| {
            let node = match ply {
                0 => Some(ROOT),
                ply => tree.main().get(ply - 1).copied(),
            };
            if let Some(node) = node {
                tree.go(node);
            }
        });
    }

    /// The parts of the panel that do not depend on the position.
    fn show_review_state(&self) {
        let view = &self.review;
        let data = self.window.global::<ui::ReviewData>();
        let length = view.length.get().max(1);
        data.set_state(view.state.get());
        data.set_progress(view.moves.borrow().len() as f32 / length as f32);
        data.set_graph(path(&view.graph.borrow(), length).into());
        data.set_rating(view.rating.borrow().as_str().into());
        data.set_saved_puzzles(view.puzzles.borrow().as_str().into());
        let side = match &*self.table.borrow() {
            Some(table) => table.person(),
            None => None,
        };
        match &*view.done.borrow() {
            Some(review) => {
                data.set_moments(model(moments(review)));
                data.set_facts(model(facts(review)));
                data.set_time(time_text(review, side).into());
            }
            None => {
                data.set_moments(model(Vec::new()));
                data.set_facts(model(Vec::new()));
                data.set_time(SharedString::new());
            }
        }
        // The list of moves has new signs, and the position has a new text.
        self.show();
    }

    /// The parts of the panel for the move that led to the board.
    pub fn show_move_review(&self, table: &Table) {
        let view = &self.review;
        if view.state.get() == 0 {
            return;
        }
        let data = self.window.global::<ui::ReviewData>();
        let tree = &table.tree;
        let ply = tree.here().depth;
        data.set_here((ply as f32 / view.length.get().max(1) as f32).min(1.0));
        let moves = view.moves.borrow();
        let one = Some(tree.at())
            .filter(|node| *node != ROOT && tree.is_main(*node))
            .and_then(|_| moves.get(ply - 1));
        let Some(one) = one else {
            data.set_title(SharedString::new());
            data.set_evaluation(SharedString::new());
            return;
        };
        data.set_title(title(one).into());
        data.set_tone(tone(one.quality));
        data.set_evaluation(evaluation(one.after).into());
        data.set_best(best(one).into());
        data.set_cost(
            tf(
                "It costs {} percent of a point. The position is now {}.",
                &[&percent(one.cost), &evaluation(one.after)],
            )
            .into(),
        );
        let words = words(one).into_iter().map(SharedString::from).collect();
        data.set_words(model(words));
        let color = Color::from(one.side);
        let level = *view.levels.get().get(color);
        data.set_people_title(tf("Players at level {} play here:", &[&level]).into());
        data.set_people(model(people(one)));
        data.set_can_try(one.quality != Quality::Good);
    }

    /// The move that the panel shows.
    fn reviewed(&self) -> Option<MoveReview> {
        let table = self.table.borrow();
        let tree = &table.as_ref()?.tree;
        let ply = tree.here().depth.checked_sub(1)?;
        tree.is_main(tree.at())
            .then(|| self.review.moves.borrow().get(ply).cloned())?
    }

    /// Plays the position before the error again, against the same level.
    fn try_again(&self) {
        let Some(one) = self.reviewed() else { return };
        let side = Color::from(one.side);
        let new = {
            let table = self.table.borrow();
            let Some(table) = &*table else { return };
            let start = table.tree.node(table.tree.at()).parent;
            let start = table.tree.game(start);
            let other = table.seats.get(!side);
            let bot = other.bot().cloned().unwrap_or_else(|| Bot {
                name: "Imperator".to_string(),
                elo: *self.review.levels.get().get(!side),
                key: String::new(),
                human_time: true,
                slow: 1.0,
            });
            let mut seats = ByColor::new_with(|_| Seat::Person(self.name()));
            *seats.get_mut(!side) = Seat::Bot(bot);
            Table::new(start, seats, ByColor::default())
        };
        self.sit(new);
        self.note(&t("Find a better move here. The game then continues."));
    }

    /// Puts the best line into the list of moves as a variation.
    fn show_best(&self) {
        let Some(one) = self.reviewed() else { return };
        self.walk(|tree| {
            let mut node = tree.node(tree.at()).parent;
            let mut first = None;
            for text in &one.best_line {
                let Ok(san) = text.parse::<San>() else { break };
                let Ok(play) = san.to_move(&tree.node(node).position) else {
                    break;
                };
                let Some(new) = tree.add(node, play) else {
                    break;
                };
                first.get_or_insert(new);
                node = new;
            }
            if let Some(first) = first {
                tree.go(first);
            }
        });
    }

    fn say_review(&self) {
        let Some(one) = self.reviewed() else { return };
        let done = self.review.voice.borrow_mut().say(&speech::of_move(&one));
        if done.is_err() {
            self.toast(t("This system has no voice that the program can use."));
        }
    }

    /// The game with the marks, the evaluations, and the texts of the coach.
    pub fn reviewed_record(&self) -> Option<Record> {
        let mut record = self.table.borrow().as_ref()?.record();
        for one in &*self.review.moves.borrow() {
            let Some(note) = record.notes.get_mut(one.ply) else {
                break;
            };
            note.eval.get_or_insert(eval(one.after));
            if one.quality == Quality::Good {
                continue;
            }
            let mut text = vec![best(one)];
            text.extend(words(one));
            if !note.comment.is_empty() {
                text.insert(0, note.comment.clone());
            }
            note.comment = text.join(" ");
        }
        Some(record)
    }

    pub fn share_review(&self) {
        let Some(mut record) = self.reviewed_record() else {
            return;
        };
        let Some(review) = self.review.done.borrow().clone() else {
            return;
        };
        for one in &review.moves {
            if let Some(note) = record.notes.get_mut(one.ply) {
                judge(note, one.quality, one.after);
            }
            // The best move is an arrow at the position before the error.
            if one.quality == Quality::Good {
                continue;
            }
            let arrow = arrow(&one.best.uci);
            let note = match one.ply.checked_sub(1) {
                Some(ply) => record.notes.get_mut(ply),
                None => Some(&mut record.start),
            };
            if let Some((note, arrow)) = note.zip(arrow) {
                note.arrows.push(arrow);
            }
        }
        let side = match &*self.table.borrow() {
            Some(table) => table.person(),
            None => None,
        };
        let theme = self.theme();
        let mut page = ReviewPage::new(&record, &theme);
        page.side = side.unwrap_or(Color::White);
        page.summary = [
            speech::of_review(&review, side.map(Into::into)),
            self.review.rating.borrow().clone(),
        ]
        .join(" ");
        page.rows = facts(&review)
            .into_iter()
            .map(|fact| [fact.name.into(), fact.white.into(), fact.black.into()])
            .collect();
        page.moments = moments(&review)
            .into_iter()
            .map(|moment| {
                let text = format!("{}. {}", moment.title, moment.text);
                (moment.ply as usize + 1, text)
            })
            .collect();
        let html = page.to_html();
        pick::save("review.html", ("HTML", &["html"]), move |app, path| {
            app.write_file(path, html.into());
        });
    }
}

/// Writes the review, the proof of the level, and the puzzles. It gives the
/// text about the rating and the text about the puzzles.
fn keep(
    library: &mut Library,
    id: Option<i64>,
    review: &Review,
    side: Option<Color>,
    date: i64,
) -> Result<(String, String), LibraryError> {
    let proof = side.and_then(|side| *review.evidence.get(side.into()));
    let Some(id) = id else {
        let rating = proof.map_or_else(String::new, |proof| rating(&rate(&[proof]), 1));
        return Ok((rating, String::new()));
    };
    let mut put = |kind: &str, json: String| {
        library.put_document(&Document {
            kind: kind.to_string(),
            name: id.to_string(),
            version: VERSION,
            game: Some(id),
            json,
        })
    };
    put("review", serde_json::to_string(review)?)?;
    let Some((side, evidence)) = side.zip(proof) else {
        return Ok((String::new(), String::new()));
    };
    put("proof", serde_json::to_string(&Proof { date, evidence })?)?;
    let text = match rate(&[evidence]) {
        one @ Rating::Found { .. } => rating(&one, 1),
        // One game does not give a useful range. Many games can.
        Rating::NotEnough { .. } => {
            let mut all: Vec<Proof> = library
                .documents("proof")?
                .iter()
                .filter_map(|text| serde_json::from_str(&text.json).ok())
                .collect();
            all.sort_by_key(|proof| proof.date);
            let all: Vec<Evidence> = all.iter().map(|proof| proof.evidence).collect();
            rating(&rate(&all), all.len())
        }
    };
    let puzzles = puzzle::from_review(review, side.into(), &id.to_string());
    for puzzle in &puzzles {
        let card = NewCard {
            name: puzzle.id.clone(),
            game: Some(id),
            version: VERSION,
            json: serde_json::to_string(puzzle)?,
        };
        library.add_card(&card, now_unix())?;
    }
    let puzzles = match puzzles.len() {
        0 => String::new(),
        1 => t("One error is now a puzzle in your training."),
        more => tf("{} errors are now puzzles in your training.", &[&more]),
    };
    Ok((text, puzzles))
}

fn rating(rating: &Rating, games: usize) -> String {
    match rating {
        Rating::Found {
            games: 1,
            elo,
            low,
            high,
        } => tf("You played like {}, between {} and {}.", &[elo, low, high]),
        Rating::Found {
            games,
            elo,
            low,
            high,
        } => tf(
            "In your last {} reviewed games, you played like {}, between {} and {}.",
            &[games, elo, low, high],
        ),
        Rating::NotEnough {
            needed: Some(needed),
            ..
        } => tf(
            "The coach needs {} reviewed games to find your rating. It has {}.",
            &[needed, &games],
        ),
        Rating::NotEnough { .. } => String::new(),
    }
}

fn eval(evaluation: Evaluation) -> Eval {
    Eval {
        score: match evaluation {
            Evaluation::Centipawns(cp) => Score::Centipawns(cp),
            Evaluation::Mate(moves) => Score::Mate(moves),
        },
        depth: None,
    }
}

/// Gives a move the sign and the evaluation of the review. A file can have the
/// signs of a different program, and the page must agree with its own text.
fn judge(note: &mut Note, quality: Quality, after: Evaluation) {
    note.nags.retain(|nag| !matches!(nag, 2 | 4 | 6));
    note.nags.extend(nag(quality));
    note.eval = Some(eval(after));
}

fn nag(quality: Quality) -> Option<u8> {
    match quality {
        Quality::Good => None,
        Quality::Inaccuracy => Some(6),
        Quality::Mistake => Some(2),
        Quality::Blunder => Some(4),
    }
}

fn tone(quality: Quality) -> i32 {
    match quality {
        Quality::Good => 1,
        Quality::Inaccuracy => 2,
        Quality::Mistake | Quality::Blunder => 3,
    }
}

fn percent(part: f32) -> String {
    format!("{:.0}", part * 100.0)
}

/// The part of the points for White. Lichess measured this curve.
fn height(evaluation: Evaluation) -> f32 {
    match evaluation {
        Evaluation::Centipawns(cp) => 1.0 / (1.0 + (-0.003_682_08 * cp as f32).exp()),
        Evaluation::Mate(moves) => f32::from(moves > 0),
    }
}

fn evaluation(evaluation: Evaluation) -> String {
    match evaluation {
        Evaluation::Centipawns(cp) => format!("{:+.1}", cp as f32 / 100.0),
        Evaluation::Mate(moves) if moves < 0 => format!("-#{}", -moves),
        Evaluation::Mate(moves) => format!("#{moves}"),
    }
}

/// The white part of the graph, in a box of 1000 by 100.
fn path(points: &[f32], length: usize) -> String {
    let Some(last) = points.len().checked_sub(1) else {
        return String::new();
    };
    let x = |place: usize| 1000.0 * place as f32 / length as f32;
    let mut path = "M 0 100".to_string();
    for (place, white) in points.iter().enumerate() {
        path += &format!(" L {:.1} {:.1}", x(place), 100.0 * (1.0 - white));
    }
    path + &format!(" L {:.1} 100 Z", x(last))
}

fn numbered(one: &MoveReview) -> String {
    let dots = match one.side {
        Side::White => ".",
        Side::Black => "...",
    };
    format!("{}{dots} {}", one.number, one.played.san)
}

/// The title has the symbol too, so the color is never the only sign.
fn title(one: &MoveReview) -> String {
    let text = match one.quality {
        Quality::Good if one.played.uci == one.best.uci => mark("{} is the best move"),
        Quality::Good => mark("{} is good"),
        Quality::Inaccuracy => mark("{}?! is an inaccuracy"),
        Quality::Mistake => mark("{}? is a mistake"),
        Quality::Blunder => mark("{}?? is a blunder"),
    };
    tf(text, &[&numbered(one)])
}

fn best(one: &MoveReview) -> String {
    if one.played.uci == one.best.uci {
        return String::new();
    }
    let line = one.best_line.iter().skip(1).take(5);
    let line: Vec<&str> = line.map(String::as_str).collect();
    if line.is_empty() {
        tf("The best move is {}.", &[&one.best.san])
    } else {
        tf(
            "The best move is {}, and then {}.",
            &[&one.best.san, &line.join(" ")],
        )
    }
}

/// The reason in the language of the person.
fn explained(one: &Explanation) -> String {
    let mut text = t(one.rule.pattern());
    for (name, value) in &one.parameters {
        text = text.replace(&format!("{{{name}}}"), &t(value));
    }
    text
}

fn words(one: &MoveReview) -> Vec<String> {
    let mut list: Vec<String> = one.explanations.iter().map(explained).collect();
    if let Some(trap) = &one.trap {
        list.push(tf(
            "The usual trap of this level is {}: {} percent of the players fall into it.",
            &[&trap.play.san, &percent(trap.play.share)],
        ));
    }
    if let Some(next) = &one.next_level {
        list.push(tf(
            "The next level: {} percent of the players at {} find {}. At your level, {} percent find it.",
            &[
                &percent(next.play.share),
                &next.elo,
                &next.play.san,
                &percent(next.here),
            ],
        ));
    }
    if let Some((time, pace)) = one.time.and_then(|time| Some((time, time.pace?))) {
        let text = match pace {
            Pace::TooFast => mark("You used only {} seconds in a difficult position."),
            Pace::TooSlow => mark("You used {} seconds in an easy position."),
        };
        list.push(tf(text, &[&format!("{:.0}", time.seconds)]));
    }
    list
}

fn people(one: &MoveReview) -> Vec<ui::People> {
    let row = |choice: &Choice| ui::People {
        r#move: choice.san.as_str().into(),
        share: choice.share,
        shown: if choice.share < 0.01 {
            "< 1%".into()
        } else {
            format!("{}%", percent(choice.share)).into()
        },
        played: choice.uci == one.played.uci,
    };
    let mut rows: Vec<ui::People> = one.humans.iter().map(row).collect();
    if !rows.iter().any(|row| row.played) {
        rows.push(row(&one.played));
    }
    rows
}

fn moments(review: &Review) -> Vec<ui::Moment> {
    let find = |ply| review.moves.iter().find(|one| one.ply == ply);
    review
        .moments
        .iter()
        .filter_map(|moment| find(moment.ply))
        .map(|one| ui::Moment {
            ply: one.ply as i32,
            title: title(one).into(),
            text: words(one)
                .into_iter()
                .next()
                .unwrap_or_else(|| best(one))
                .into(),
            tone: tone(one.quality),
        })
        .collect()
}

fn facts(review: &Review) -> Vec<ui::Fact> {
    let show = |value: Option<f32>| {
        value.map_or_else(|| "-".into(), |value| format!("{value:.0}%").into())
    };
    let all = &review.accuracy;
    let rows = [
        (mark("All moves"), all.white.all, all.black.all),
        (mark("Opening"), all.white.opening, all.black.opening),
        (mark("Middle"), all.white.middle, all.black.middle),
        (mark("End"), all.white.end, all.black.end),
    ];
    rows.into_iter()
        .filter(|(_, white, black)| white.is_some() || black.is_some())
        .map(|(name, white, black)| ui::Fact {
            name: t(name).into(),
            white: show(white),
            black: show(black),
        })
        .collect()
}

fn time_text(review: &Review, side: Option<Color>) -> String {
    let Some((side, time)) = side.zip(review.time.as_ref()) else {
        return String::new();
    };
    let own = time.get(side.into());
    tf(
        "Time: your usual move took {} seconds. {} moves were fast in a difficult position, and {} moves were slow in an easy one.",
        &[
            &format!("{:.0}", own.usual),
            &own.too_fast.len(),
            &own.too_slow.len(),
        ],
    )
}

fn arrow(uci: &str) -> Option<Arrow> {
    let square = |part: std::ops::Range<usize>| uci.get(part)?.parse::<Square>().ok();
    Some(Arrow {
        brush: Brush::Green,
        from: square(0..2)?,
        to: square(2..4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graph_goes_from_side_to_side() {
        assert_eq!(path(&[], 4), "");
        let line = path(&[0.5, 1.0, 0.0], 2);
        assert_eq!(
            line,
            "M 0 100 L 0.0 50.0 L 500.0 0.0 L 1000.0 100.0 L 1000.0 100 Z"
        );
    }

    #[test]
    fn the_evaluation_is_from_the_view_of_white() {
        assert_eq!(evaluation(Evaluation::Centipawns(-125)), "-1.2");
        assert_eq!(evaluation(Evaluation::Mate(3)), "#3");
        assert_eq!(evaluation(Evaluation::Mate(-2)), "-#2");
        assert!(height(Evaluation::Mate(-2)) < height(Evaluation::Centipawns(0)));
    }

    #[test]
    fn the_page_has_the_signs_of_the_review() {
        let mut note = Note {
            nags: vec![2, 10],
            ..Note::default()
        };
        judge(&mut note, Quality::Blunder, Evaluation::Mate(-2));
        assert_eq!(note.nags, [10, 4]);
        assert_eq!(note.eval.unwrap().score, Score::Mate(-2));
        judge(&mut note, Quality::Good, Evaluation::Centipawns(0));
        assert_eq!(note.nags, [10]);
    }

    #[test]
    fn an_arrow_needs_two_squares() {
        let found = arrow("e7e8q").unwrap();
        assert_eq!((found.from, found.to), (Square::E7, Square::E8));
        assert!(arrow("e7").is_none());
    }
}
