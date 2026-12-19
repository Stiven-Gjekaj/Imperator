//! The loop that answers the commands.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::Context;
use imperator_brain::{Brain, Calibration, Choice, Config, Player};
use imperator_core::{Game, files};
use imperator_protocol::{Command, Go, Settings, Wait};
use imperator_stockfish::{Options, Score};
use imperator_timing::{Model, Situation, entropy, recaptures};
use shakmaty::{CastlingMode, Color, Position};

pub struct Engine {
    commands: Receiver<Command>,
    /// Commands that came while the engine waited before its answer.
    later: VecDeque<Command>,
    settings: Settings,
    /// Loads at the first `isready` or `go`, so that `uci` has a fast answer.
    brain: Option<Brain>,
    /// `None` if the last position had a fault.
    game: Option<Game>,
    timing: Model,
    /// The largest clock of this game. UCI does not tell the clock at the
    /// start.
    start: Duration,
    /// The expected points at the last move.
    points: Option<f32>,
}

impl Engine {
    pub fn new(commands: Receiver<Command>) -> Engine {
        let config = Config::default();
        Engine {
            commands,
            later: VecDeque::new(),
            settings: Settings::new(config.options.threads, config.options.hash, config.nodes),
            brain: None,
            game: Some(Game::default()),
            timing: Model::default(),
            start: Duration::ZERO,
            points: None,
        }
    }

    pub fn run(mut self) -> anyhow::Result<()> {
        loop {
            let command = match self.later.pop_front() {
                Some(command) => command,
                None => match self.commands.recv() {
                    Ok(command) => command,
                    Err(_) => return Ok(()),
                },
            };
            match command {
                Command::Uci => self.introduce(),
                Command::IsReady => {
                    let level = self.settings.level();
                    self.brain()?.prepare(level)?;
                    println!("readyok");
                }
                Command::NewGame => {
                    self.start = Duration::ZERO;
                    self.points = None;
                    if let Some(brain) = &mut self.brain {
                        brain.new_game()?;
                    }
                }
                Command::SetOption { name, value } => self.set(&name, &value)?,
                Command::Position(Ok(game)) => self.game = Some(game),
                Command::Position(Err(error)) => {
                    println!("info string error: {error}");
                    self.game = None;
                }
                Command::Go(go) => {
                    if !self.go(go)? {
                        return Ok(());
                    }
                }
                Command::Stop | Command::PonderHit => {}
                Command::Quit => return Ok(()),
            }
        }
    }

    fn introduce(&self) {
        println!("id name Imperator {}", env!("CARGO_PKG_VERSION"));
        println!("id author Stiven Gjekaj");
        for line in self.settings.options() {
            println!("{line}");
        }
        println!("uciok");
    }

    fn set(&mut self, name: &str, value: &str) -> anyhow::Result<()> {
        if let Err(error) = self.settings.set(name, value) {
            println!("info string error: {error}");
            return Ok(());
        }
        if self.brain.is_some() {
            self.configure()?;
        }
        Ok(())
    }

    /// Sends the settings to the brain.
    fn configure(&mut self) -> anyhow::Result<()> {
        let calibration = match &self.settings.calibration {
            Some(path) => {
                let text = std::fs::read_to_string(path)
                    .with_context(|| format!("cannot read the calibration table {path}"))?;
                Calibration::from_json(&text)?
            }
            None => Calibration::default(),
        };
        let Some(brain) = &mut self.brain else {
            return Ok(());
        };
        brain.configure(|config| {
            config.options = Options {
                threads: self.settings.threads,
                hash: self.settings.hash,
            };
            config.nodes = self.settings.nodes;
            config.calibration = calibration;
        });
        if self.settings.seed != 0 {
            brain.set_seed(self.settings.seed);
        }
        Ok(())
    }

    fn brain(&mut self) -> anyhow::Result<&mut Brain> {
        if self.brain.is_none() {
            self.brain = Some(Brain::load(&files::models(), Config::default())?);
            self.configure()?;
        }
        Ok(self.brain.as_mut().expect("the brain is there"))
    }

    /// Answers one `go`. Returns false if the program must stop.
    fn go(&mut self, go: Go) -> anyhow::Result<bool> {
        let start = Instant::now();
        let game = match self.game.take() {
            Some(game) if !game.position_is_final() => game,
            game => {
                self.game = game;
                println!("bestmove 0000");
                return Ok(true);
            }
        };
        let side = game.position().turn();
        let level = self.settings.level();
        let player = Player {
            elo: level,
            opponent: self.settings.opponent.unwrap_or(level),
            temperature: self.settings.temperature as f32 / 100.0,
        };
        let nodes = go.nodes.unwrap_or(self.settings.nodes);
        let brain = self.brain()?;
        brain.configure(|config| config.nodes = nodes);
        let choice = brain.choose(&game, player, go.wait.limit(side))?;
        report(&choice, start.elapsed());
        let end = match go.wait {
            Wait::Stop => None,
            _ => Some(start + self.think_time(&go, &game, &choice, side)),
        };
        self.game = Some(game);
        let stay = self.wait(end);
        println!("bestmove {}", choice.play.to_uci(CastlingMode::Standard));
        Ok(stay)
    }

    /// The time of a human for this move. It is zero if the user does not want
    /// human times, or if the GUI sends no clock.
    fn think_time(&mut self, go: &Go, game: &Game, choice: &Choice, side: Color) -> Duration {
        let points = choice.prediction.value.expectation();
        let last = self.points.replace(points).unwrap_or(points);
        let Wait::Clock(clock) = go.wait else {
            return Duration::ZERO;
        };
        let Some(left) = clock.left(side) else {
            return Duration::ZERO;
        };
        self.start = self.start.max(left);
        if !self.settings.human_timing {
            return Duration::ZERO;
        }
        let moves = &choice.prediction.moves;
        let situation = Situation {
            elo: self.settings.level().get(),
            ply: game.moves().len(),
            legal_moves: moves.len(),
            entropy: entropy(moves.iter().map(|(_, chance)| *chance)),
            swing: points - last,
            recapture: recaptures(game, choice.play),
            start: self.start,
            left,
            increment: clock.increment(side),
        };
        self.timing.sample(&situation, &mut rand::rng())
    }

    /// Waits until a time, or until `stop` if there is no time. Returns false
    /// if the program must stop.
    fn wait(&mut self, end: Option<Instant>) -> bool {
        loop {
            let left = end.map_or(Duration::from_secs(3600), |end| {
                end.saturating_duration_since(Instant::now())
            });
            if left.is_zero() {
                return true;
            }
            match self.commands.recv_timeout(left) {
                Ok(Command::Stop | Command::PonderHit) => return true,
                Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => return false,
                Ok(Command::IsReady) => println!("readyok"),
                Ok(command) => self.later.push_back(command),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

/// Tells the GUI about the choice.
fn report(choice: &Choice, time: Duration) {
    let time = time.as_millis();
    for (index, line) in choice.lines.iter().enumerate() {
        let score = match line.score {
            Score::Centipawns(cp) => format!("cp {cp}"),
            Score::Mate(moves) => format!("mate {moves}"),
        };
        let moves: Vec<String> = line
            .moves
            .iter()
            .map(|m| m.to_uci(CastlingMode::Standard).to_string())
            .collect();
        println!(
            "info depth {} multipv {} score {score} time {time} pv {}",
            line.depth,
            index + 1,
            moves.join(" ")
        );
    }
    let moves = &choice.prediction.moves;
    let chance = moves.iter().find(|(m, _)| *m == choice.play);
    println!(
        "info string a human plays {} with a probability of {:.1} percent",
        choice.play.to_uci(CastlingMode::Standard),
        chance.map_or(0.0, |(_, chance)| chance * 100.0)
    );
}
