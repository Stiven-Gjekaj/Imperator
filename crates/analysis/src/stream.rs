//! Analyses a game and gives each position as soon as it is ready.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use imperator_core::Game;
use imperator_maia::{Maia, MaiaError, Prediction};
use imperator_stockfish::{Limit, Line, Stockfish, StockfishError};
use shakmaty::{Chess, Move, Position};

use crate::{
    AnalysisError, Options, Played, Quality, Report, USUAL, end, human, loss, report, trap,
};

/// Stops an analysis from a different thread or from its own callback.
///
/// The analysis stops after the search that it does now. This takes less than
/// 300 milliseconds.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a streamed analysis calculates.
#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub options: Options,
    /// The first position to give, as a number of moves from the start. After
    /// a cancelled analysis, this continues it.
    pub from: usize,
    /// Also asks Maia-3 for players who are this number of Elo stronger.
    pub stronger: Option<u16>,
    /// The nodes of a second search for the two best moves. It happens only
    /// in the positions where the player made a mistake or a blunder.
    pub alternatives: Option<u64>,
}

impl Request {
    pub fn new(options: Options) -> Request {
        Request {
            options,
            from: 0,
            stronger: None,
            alternatives: None,
        }
    }
}

/// One position of the game, with all that the analysis knows about it.
#[derive(Clone, Debug)]
pub struct Step {
    /// The number of moves before this position.
    pub ply: usize,
    pub report: Report,
    /// Each legal move with its probability at the level of the player.
    pub humans: Prediction,
    /// The same for the stronger players.
    pub stronger: Option<Prediction>,
    pub best: Line,
    /// The line that starts with the move of the game.
    pub played: Option<Line>,
    /// The two best moves from the second search.
    pub alternatives: Vec<Line>,
}

/// The part of Maia-3 that the analysis uses.
trait Humans: Send {
    fn predict(&mut self, games: &[(&[Chess], u16, u16)])
    -> Result<Vec<Prediction>, AnalysisError>;
}

impl Humans for Maia {
    fn predict(
        &mut self,
        games: &[(&[Chess], u16, u16)],
    ) -> Result<Vec<Prediction>, AnalysisError> {
        Ok(self.predict_all(games)?)
    }
}

/// The part of Stockfish that the analysis uses.
trait Engine {
    fn best(
        &mut self,
        game: &Game,
        lines: usize,
        limit: Limit,
    ) -> Result<Vec<Line>, StockfishError>;
    fn only(&mut self, game: &Game, m: Move, limit: Limit) -> Result<Option<Line>, StockfishError>;
}

impl Engine for Stockfish {
    fn best(
        &mut self,
        game: &Game,
        lines: usize,
        limit: Limit,
    ) -> Result<Vec<Line>, StockfishError> {
        self.analyse(game, lines, limit)
    }

    fn only(&mut self, game: &Game, m: Move, limit: Limit) -> Result<Option<Line>, StockfishError> {
        self.analyse_move(game, m, limit)
    }
}

/// Analyses each move of a game and gives the positions in their order.
///
/// Returns true if the analysis is complete, and false if it was cancelled.
pub fn stream(
    maia: &mut Maia,
    stockfish: &mut Stockfish,
    game: &Game,
    request: &Request,
    cancel: &Cancel,
    give: impl FnMut(Step),
) -> Result<bool, AnalysisError> {
    run(maia, stockfish, game, request, cancel, give)
}

/// The first result must arrive quickly, so the first run of Maia-3 is small.
const FIRST: usize = 4;
const NEXT: usize = 16;

type Predictions = Result<Vec<(Prediction, Option<Prediction>)>, AnalysisError>;

fn run(
    humans: &mut impl Humans,
    engine: &mut impl Engine,
    game: &Game,
    request: &Request,
    cancel: &Cancel,
    mut give: impl FnMut(Step),
) -> Result<bool, AnalysisError> {
    let positions: Vec<Game> = (request.from..=game.moves().len())
        .map(|ply| game.at(ply))
        .filter(|game| !game.position_is_final())
        .collect();
    // The thread of Maia-3 also stops when this function has an error.
    let stop = Cancel::default();
    let (sender, receiver) = channel::<Predictions>();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let sender = sender;
            for part in parts(positions.len()) {
                if cancel.is_cancelled() || stop.is_cancelled() {
                    break;
                }
                let result = predict(humans, &positions[part], request);
                let failed = result.is_err();
                if sender.send(result).is_err() || failed {
                    break;
                }
            }
        });
        let mut work = Work {
            engine,
            game,
            request,
            positions: &positions,
            lines: Vec::new(),
        };
        let result = work.run(&receiver, cancel, &mut give);
        stop.cancel();
        result
    })
}

fn parts(count: usize) -> impl Iterator<Item = Range<usize>> {
    let mut start = 0;
    std::iter::from_fn(move || {
        let size = if start == 0 { FIRST } else { NEXT };
        let part = start..(start + size).min(count);
        start = part.end;
        (!part.is_empty()).then_some(part)
    })
}

fn predict(humans: &mut impl Humans, positions: &[Game], request: &Request) -> Predictions {
    let ask = |more: u16| -> Vec<(&[Chess], u16, u16)> {
        positions
            .iter()
            .map(|game| {
                let (own, other) = request.options.ratings(game.position().turn());
                let (own, other) = (own.saturating_add(more), other.saturating_add(more));
                (game.positions(), own, other)
            })
            .collect()
    };
    let usual = humans.predict(&ask(0))?;
    let stronger = match request.stronger {
        Some(more) => humans.predict(&ask(more))?.into_iter().map(Some).collect(),
        None => vec![None; usual.len()],
    };
    if usual.len() != positions.len() || stronger.len() != positions.len() {
        return Err(MaiaError::Shape.into());
    }
    Ok(usual.into_iter().zip(stronger).collect())
}

/// The thread of Stockfish. It does not wait for Maia-3 while there is a
/// position to search.
struct Work<'a, E> {
    engine: &'a mut E,
    game: &'a Game,
    request: &'a Request,
    positions: &'a [Game],
    /// The best line of each position that the engine searched.
    lines: Vec<Option<Line>>,
}

impl<E: Engine> Work<'_, E> {
    fn run(
        &mut self,
        predictions: &Receiver<Predictions>,
        cancel: &Cancel,
        give: &mut impl FnMut(Step),
    ) -> Result<bool, AnalysisError> {
        let limit = Limit::nodes(self.request.options.nodes);
        let mut ready = Vec::new();
        let mut index = 0;
        while index < self.positions.len() {
            if cancel.is_cancelled() {
                return Ok(false);
            }
            match predictions.try_recv() {
                Ok(more) => ready.extend(more?),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
            // The cost of a move comes from the search of the next position.
            let searched = (index + 2).min(self.positions.len());
            if self.lines.len() >= searched && ready.len() > index {
                let (humans, stronger) = ready[index].clone();
                if let Some(step) = self.step(index, humans, stronger)? {
                    give(step);
                }
                index += 1;
            } else if let Some(position) = self.positions.get(self.lines.len()) {
                let line = self.engine.best(position, 1, limit)?.into_iter().next();
                self.lines.push(line);
            } else {
                match predictions.recv() {
                    Ok(more) => ready.extend(more?),
                    Err(_) if cancel.is_cancelled() => return Ok(false),
                    Err(_) => return Err(MaiaError::Shape.into()),
                }
            }
        }
        Ok(true)
    }

    fn step(
        &mut self,
        index: usize,
        humans: Prediction,
        stronger: Option<Prediction>,
    ) -> Result<Option<Step>, AnalysisError> {
        let options = self.request.options;
        let limit = Limit::nodes(options.nodes);
        let position = &self.positions[index];
        let ply = self.request.from + index;
        let Some(best) = self.lines[index].clone() else {
            return Ok(None);
        };
        let played = self.game.moves().get(ply).map(|&m| self.after(index, m));
        let mut report = report(position, &humans, &best, options);
        report.played = played.as_ref().map(|line| {
            let m = line.moves[0];
            let loss = if m == best.moves[0] {
                0.0
            } else {
                loss(&best, line.score)
            };
            Played {
                play: human(position, &humans, m),
                loss,
                quality: Quality::of(loss),
            }
        });
        let (usual, chance) = humans.moves[0];
        if chance >= USUAL && usual != best.moves[0] {
            let line = match &played {
                Some(line) if line.moves[0] == usual => Some(line.clone()),
                _ => self.engine.only(position, usual, limit)?,
            };
            report.trap = line.and_then(|line| trap(position, &humans, &best, &line));
        }
        let error = report
            .played
            .as_ref()
            .is_some_and(|played| played.quality >= Quality::Mistake);
        let alternatives = match self.request.alternatives {
            Some(nodes) if error => self.engine.best(position, 2, Limit::nodes(nodes))?,
            _ => Vec::new(),
        };
        Ok(Some(Step {
            ply,
            report,
            humans,
            stronger,
            best,
            played,
            alternatives,
        }))
    }

    /// The line after a move of the game. The evaluation after the move is
    /// the evaluation of the next position, so it needs no search.
    fn after(&self, index: usize, m: Move) -> Line {
        match self.lines.get(index + 1) {
            Some(Some(next)) => {
                let mut moves = vec![m];
                moves.extend(&next.moves);
                Line {
                    score: next.score.flip(),
                    depth: next.depth,
                    moves,
                }
            }
            _ => Line {
                score: end(self.game),
                depth: 0,
                moves: vec![m],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_maia::Value;
    use imperator_stockfish::Score;

    /// Players who like each legal move equally, and who need some time.
    struct Equal {
        calls: Vec<(usize, u16)>,
    }

    impl Humans for Equal {
        fn predict(
            &mut self,
            games: &[(&[Chess], u16, u16)],
        ) -> Result<Vec<Prediction>, AnalysisError> {
            self.calls.push((games.len(), games[0].1));
            let one = |(positions, _, _): &(&[Chess], u16, u16)| {
                let moves = positions.last().unwrap().legal_moves();
                let chance = 1.0 / moves.len() as f32;
                Prediction {
                    moves: moves.into_iter().map(|m| (m, chance)).collect(),
                    value: Value {
                        loss: 0.0,
                        draw: 1.0,
                        win: 0.0,
                    },
                }
            };
            Ok(games.iter().map(one).collect())
        }
    }

    /// An engine that likes the first legal move. Each position has a value
    /// for White.
    struct First {
        white: Vec<i32>,
        double: usize,
        fails: bool,
    }

    impl First {
        fn new(white: &[i32]) -> First {
            First {
                white: white.into(),
                double: 0,
                fails: false,
            }
        }
    }

    impl Engine for First {
        fn best(
            &mut self,
            game: &Game,
            lines: usize,
            _: Limit,
        ) -> Result<Vec<Line>, StockfishError> {
            if self.fails {
                return Err(StockfishError::Stopped);
            }
            self.double += usize::from(lines == 2);
            let white = self.white.get(game.moves().len()).copied().unwrap_or(0);
            let score = Score::Centipawns(white);
            let turn = game.position().turn();
            Ok(game
                .position()
                .legal_moves()
                .into_iter()
                .take(lines)
                .map(|m| Line {
                    score: turn.fold_wb(score, score.flip()),
                    depth: 1,
                    moves: vec![m],
                })
                .collect())
        }

        fn only(&mut self, _: &Game, _: Move, _: Limit) -> Result<Option<Line>, StockfishError> {
            Ok(None)
        }
    }

    const OPTIONS: Options = Options {
        white: 1500,
        black: 1700,
        nodes: 1,
    };

    fn play(moves: &str) -> Game {
        let mut game = Game::default();
        for m in moves.split_whitespace() {
            game.play_uci(m).unwrap();
        }
        game
    }

    fn collect(game: &Game, request: &Request, engine: &mut First) -> (Vec<Step>, bool) {
        let mut steps = Vec::new();
        let mut humans = Equal { calls: Vec::new() };
        let cancel = Cancel::default();
        let done = run(&mut humans, engine, game, request, &cancel, |step| {
            steps.push(step)
        });
        (steps, done.unwrap())
    }

    #[test]
    fn gives_each_position_one_time_and_in_order() {
        let game = play(&"g1f3 g8f6 f3g1 f6g8 ".repeat(10));
        let (steps, done) = collect(&game, &Request::new(OPTIONS), &mut First::new(&[]));
        let plies: Vec<usize> = steps.iter().map(|step| step.ply).collect();
        assert!(done);
        assert_eq!(plies, (0..=40).collect::<Vec<_>>());
        assert!(steps[40].report.played.is_none());
    }

    #[test]
    fn the_cost_comes_from_the_next_position() {
        let game = play("e2e4 e7e5 g1f3");
        let (steps, _) = collect(
            &game,
            &Request::new(OPTIONS),
            &mut First::new(&[0, 0, 500, 500]),
        );
        let loss = |ply: usize| steps[ply].report.played.as_ref().unwrap().loss;
        assert_eq!(loss(0), 0.0);
        assert!(loss(1) > 0.3);
        assert_eq!(loss(2), 0.0);
    }

    #[test]
    fn a_checkmate_costs_nothing() {
        let game = play("f2f3 e7e5 g2g4 d8h4");
        let (steps, done) = collect(&game, &Request::new(OPTIONS), &mut First::new(&[]));
        assert!(done);
        assert_eq!(steps.len(), 4);
        let last = steps[3].played.as_ref().unwrap();
        assert_eq!(last.score, Score::Mate(1));
        assert_eq!(steps[3].report.played.as_ref().unwrap().loss, 0.0);
    }

    #[test]
    fn a_cancelled_analysis_stops_and_can_continue() {
        let game = play(&"g1f3 g8f6 f3g1 f6g8 ".repeat(10));
        let cancel = Cancel::default();
        let mut plies = Vec::new();
        let request = Request::new(OPTIONS);
        let mut humans = Equal { calls: Vec::new() };
        let mut engine = First::new(&[]);
        let done = run(&mut humans, &mut engine, &game, &request, &cancel, |step| {
            plies.push(step.ply);
            if step.ply == 9 {
                cancel.cancel();
            }
        });
        assert!(!done.unwrap());
        assert_eq!(plies, (0..=9).collect::<Vec<_>>());
        let request = Request {
            from: 10,
            ..request
        };
        let (rest, done) = collect(&game, &request, &mut engine);
        assert!(done);
        assert_eq!(rest[0].ply, 10);
        assert_eq!(rest.len(), 31);
    }

    #[test]
    fn asks_also_for_stronger_players() {
        let game = play("e2e4");
        let request = Request {
            stronger: Some(200),
            ..Request::new(OPTIONS)
        };
        let mut humans = Equal { calls: Vec::new() };
        let mut count = 0;
        let cancel = Cancel::default();
        let engine = &mut First::new(&[]);
        run(&mut humans, engine, &game, &request, &cancel, |step| {
            count += usize::from(step.stronger.is_some());
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(humans.calls, [(2, 1500), (2, 1700)]);
    }

    #[test]
    fn looks_for_alternatives_only_after_an_error() {
        let game = play("e2e4 e7e5 g1f3");
        let request = Request {
            alternatives: Some(1),
            ..Request::new(OPTIONS)
        };
        let mut engine = First::new(&[0, 0, 500, 500]);
        let (steps, _) = collect(&game, &request, &mut engine);
        assert_eq!(engine.double, 1);
        assert_eq!(steps[1].alternatives.len(), 2);
        assert!(steps[0].alternatives.is_empty());
    }

    #[test]
    fn an_engine_that_stops_gives_an_error() {
        let mut engine = First::new(&[]);
        engine.fails = true;
        let mut humans = Equal { calls: Vec::new() };
        let cancel = Cancel::default();
        let request = Request::new(OPTIONS);
        let result = run(
            &mut humans,
            &mut engine,
            &play("e2e4"),
            &request,
            &cancel,
            |_| {},
        );
        assert!(matches!(result, Err(AnalysisError::Stockfish(_))));
    }

    /// `imperator-cli analyse --json` prints a report, and version 1 has
    /// these fields.
    #[test]
    fn the_json_has_the_fields_of_version_1() {
        let game = play("e2e4");
        let engine = &mut First::new(&[30, 20]);
        let (steps, _) = collect(&game, &Request::new(OPTIONS), engine);
        let json = serde_json::to_value(&steps[0].report).unwrap();
        let names = |value: &serde_json::Value| -> Vec<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(
            names(&json),
            [
                "best",
                "elo",
                "evaluation",
                "humans",
                "number",
                "played",
                "side",
                "trap"
            ]
        );
        assert_eq!(
            names(&json["played"]),
            ["loss", "probability", "quality", "san"]
        );
        assert_eq!(json["evaluation"], "+0.30");
        assert_eq!(json["side"], "white");
        assert_eq!(json["played"]["quality"], "good");
    }
}
