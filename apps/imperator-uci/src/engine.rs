//! The loop that answers the commands.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;
use imperator_brain::{Brain, Calibration, Choice, Config, Persona, Player, Taste};
use imperator_core::{Game, files};
use imperator_opponents::{Opponent, elo, slowness, taste};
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
    /// The style and the pace of the selected opponent.
    taste: Taste,
    slow: f32,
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
            taste: Taste::default(),
            slow: 1.0,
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
                    self.sit_down();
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
        if name.eq_ignore_ascii_case("character") {
            self.become_character();
        }
        if name.eq_ignore_ascii_case("personality") {
            let number = self.settings.personality;
            self.taste.person = (number != 0).then(|| Persona::born(number));
            self.sit_down();
        }
        if self.brain.is_some() {
            self.configure()?;
        }
        Ok(())
    }

    /// Gives the personality its form for a new game.
    fn sit_down(&mut self) {
        if let Some(person) = &mut self.taste.person {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            person.sit_down(now.map_or(0, |now| now.as_secs()), &mut rand::rng());
        }
    }

    /// Takes the style, the pace, and the level of an opponent.
    fn become_character(&mut self) {
        (self.taste, self.slow) = (Taste::default(), 1.0);
        let Some(name) = &self.settings.character else {
            return;
        };
        match character(name) {
            Ok(opponent) => {
                self.taste = taste(&opponent);
                self.slow = slowness(&opponent);
                self.settings.elo = elo(&opponent);
            }
            Err(error) => println!("info string error: {error:#}"),
        }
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
            left: match go.wait {
                Wait::Clock(clock) => clock.left(side),
                _ => None,
            },
        };
        let nodes = go.nodes.unwrap_or(self.settings.nodes);
        self.brain()?;
        let brain = self.brain.as_mut().expect("the brain is there");
        brain.configure(|config| config.nodes = nodes);
        let choice = brain.choose_as(&game, player, &self.taste, go.wait.limit(side))?;
        report(&choice, game.mode(), start.elapsed());
        let end = match go.wait {
            Wait::Stop => None,
            _ => Some(start + self.think_time(&go, &game, &choice, side)),
        };
        let mode = game.mode();
        self.game = Some(game);
        let stay = self.wait(end);
        println!("bestmove {}", choice.play.to_uci(mode));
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
        let swing = points - last;
        let person = self.taste.person.as_ref();
        let slow = self.slow * person.map_or(1.0, |person| person.slowness(swing));
        let moves = &choice.prediction.moves;
        let situation = Situation {
            elo: self.settings.level().get(),
            ply: game.moves().len(),
            legal_moves: moves.len(),
            entropy: entropy(moves.iter().map(|(_, chance)| *chance)),
            swing,
            recapture: recaptures(game, choice.play),
            start: self.start,
            left,
            increment: clock.increment(side),
        };
        self.timing
            .sample(&situation, &mut rand::rng())
            .mul_f32(slow)
            .min(left / 4)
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

/// Finds a built-in opponent by its key, or reads the file of one.
fn character(name: &str) -> anyhow::Result<Opponent> {
    let built_in = Opponent::all().into_iter().find(|(key, _)| key == name);
    match built_in {
        Some((_, opponent)) => Ok(opponent),
        None => {
            let file =
                std::fs::read(name).with_context(|| format!("cannot read the opponent {name}"))?;
            Ok(Opponent::from_file(&file)?)
        }
    }
}

/// Tells the GUI about the choice.
fn report(choice: &Choice, mode: CastlingMode, time: Duration) {
    let time = time.as_millis();
    for (index, line) in choice.lines.iter().enumerate() {
        let score = match line.score {
            Score::Centipawns(cp) => format!("cp {cp}"),
            Score::Mate(moves) => format!("mate {moves}"),
        };
        let moves: Vec<String> = line
            .moves
            .iter()
            .map(|m| m.to_uci(mode).to_string())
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
        choice.play.to_uci(mode),
        chance.map_or(0.0, |(_, chance)| chance * 100.0)
    );
}
