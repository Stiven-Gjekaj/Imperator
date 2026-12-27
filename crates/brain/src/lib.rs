//! Chooses a move for an Elo level from Maia-3 and Stockfish.

pub mod habit;
mod persona;
pub mod policy;
mod style;
mod taste;

use std::path::{Path, PathBuf};
use std::time::Duration;

use imperator_core::{Elo, Game, files};
use imperator_maia::{Maia, MaiaError, Prediction, Provider};
use imperator_stockfish::{Limit, Line, Options, Stockfish, StockfishError};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use shakmaty::{Color, Move, Position};

pub use persona::{Change, Lesson, Persona, Turn};
pub use policy::Tier;
pub use style::{Calibration, CalibrationError, Level, Style};
pub use taste::{Book, Manner, Taste};

#[derive(Debug, thiserror::Error)]
pub enum BrainError {
    #[error(transparent)]
    Maia(#[from] MaiaError),
    #[error(transparent)]
    Stockfish(#[from] StockfishError),
    #[error("the game is at its end")]
    GameOver,
}

/// Who plays, and how long the search can take.
#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub elo: Elo,
    pub opponent: Elo,
    /// Multiplies the temperature of the level. The usual value is 1.
    pub temperature: f32,
    /// The time on the clock. A person plays worse with a short clock.
    pub left: Option<Duration>,
}

impl Player {
    pub fn new(elo: Elo) -> Player {
        Player {
            elo,
            opponent: elo,
            temperature: 1.0,
            left: None,
        }
    }
}

/// A move, and what the models said about it.
#[derive(Clone, Debug)]
pub struct Choice {
    pub play: Move,
    pub prediction: Prediction,
    /// The lines of Stockfish. A level that plays only human moves has none.
    pub lines: Vec<Line>,
    /// The level made a careless move on purpose.
    pub careless: bool,
}

pub struct Config {
    pub stockfish: PathBuf,
    pub options: Options,
    /// The number of lines that Stockfish compares.
    pub lines: usize,
    pub nodes: u64,
    pub calibration: Calibration,
}

impl Default for Config {
    /// Stockfish uses one thread, as in the matches that set the levels. More
    /// threads reach a lower depth with the same number of nodes, and the
    /// level is then not correct.
    fn default() -> Config {
        Config {
            stockfish: files::stockfish(),
            options: Options {
                threads: 1,
                ..Options::default()
            },
            lines: 5,
            nodes: 50_000,
            calibration: Calibration::default(),
        }
    }
}

pub struct Brain {
    maia: Maia,
    /// Starts when a level needs it for the first time.
    stockfish: Option<Stockfish>,
    config: Config,
    random: StdRng,
}

impl Brain {
    /// Loads the best Maia-3 model in a folder.
    pub fn load(models: &Path, config: Config) -> Result<Brain, BrainError> {
        Ok(Brain {
            maia: Maia::from_folder(models, Provider::Auto)?,
            stockfish: None,
            config,
            random: rand::make_rng(),
        })
    }

    /// Makes the choices the same each time.
    pub fn set_seed(&mut self, seed: u64) {
        self.random = StdRng::seed_from_u64(seed);
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Changes the configuration. Stockfish starts again if it needs to.
    pub fn configure(&mut self, change: impl FnOnce(&mut Config)) {
        let before = (self.config.stockfish.clone(), self.config.options);
        change(&mut self.config);
        if before != (self.config.stockfish.clone(), self.config.options) {
            self.stockfish = None;
        }
    }

    /// Starts the parts that a level needs, so that the first move is not
    /// slow.
    pub fn prepare(&mut self, elo: Elo) -> Result<(), BrainError> {
        if self.tier(elo) != Tier::Human {
            self.stockfish()?;
        }
        Ok(())
    }

    pub fn new_game(&mut self) -> Result<(), BrainError> {
        if let Some(stockfish) = &mut self.stockfish {
            stockfish.new_game()?;
        }
        Ok(())
    }

    fn tier(&self, elo: Elo) -> Tier {
        Tier::of(elo.get(), self.config.calibration.style(elo))
    }

    /// The Stockfish process. Other parts use it for an analysis.
    pub fn stockfish(&mut self) -> Result<&mut Stockfish, BrainError> {
        if self.stockfish.is_none() {
            let process = Stockfish::start(&self.config.stockfish, self.config.options)?;
            self.stockfish = Some(process);
        }
        Ok(self.stockfish.as_mut().expect("the process is there"))
    }

    /// The human model alone, for a training with no Stockfish.
    pub fn maia(&mut self) -> &mut Maia {
        &mut self.maia
    }

    /// The two engines together, for the analysis of a game.
    pub fn engines(&mut self) -> Result<(&mut Maia, &mut Stockfish), BrainError> {
        self.stockfish()?;
        let stockfish = self.stockfish.as_mut().expect("the process is there");
        Ok((&mut self.maia, stockfish))
    }

    /// The moves of a human in the position now.
    pub fn predict(&mut self, game: &Game, player: Player) -> Result<Prediction, BrainError> {
        let (own, other) = (player.elo.get(), player.opponent.get());
        Ok(self.maia.predict(game.positions(), own, other)?)
    }

    /// Chooses a move. `time` is the longest time for Stockfish.
    pub fn choose(
        &mut self,
        game: &Game,
        player: Player,
        time: Option<Duration>,
    ) -> Result<Choice, BrainError> {
        self.choose_as(game, player, &Taste::default(), time)
    }

    /// Chooses a move with the taste of an opponent.
    #[tracing::instrument(level = "debug", skip_all, fields(elo = %player.elo))]
    pub fn choose_as(
        &mut self,
        game: &Game,
        player: Player,
        taste: &Taste,
        time: Option<Duration>,
    ) -> Result<Choice, BrainError> {
        if game.position_is_final() {
            return Err(BrainError::GameOver);
        }
        let mut player = player;
        if let Some(person) = &taste.person {
            player.elo = Elo::nearest(i64::from(player.elo.get()) + person.form().round() as i64);
            if let Some(left) = player.left {
                player.temperature *= person.temperature(left);
            }
        }
        let prediction = self.predict(game, player)?;
        let book = taste.book.moves(game.position(), &prediction.moves);
        // A taste with no book uses no random number here, so that a seed
        // gives the same moves as without a taste.
        if !book.is_empty() && self.random.random_bool(taste::LOYALTY) {
            return Ok(Choice {
                play: self.sample(&book),
                prediction,
                lines: Vec::new(),
                careless: false,
            });
        }
        let mut style = self.config.calibration.style(player.elo);
        style.temperature *= player.temperature;
        let tier = Tier::of(player.elo.get(), style);
        let careless = prediction.moves.len() > 1
            && self
                .random
                .random_bool(style.blunder_rate.clamp(0.0, 1.0).into());
        let lines = if tier == Tier::Human || careless || prediction.moves.len() == 1 {
            Vec::new()
        } else {
            let limit = Limit {
                nodes: self.config.nodes,
                time,
            };
            let count = self.config.lines;
            self.stockfish()?.analyse(game, count, limit)?
        };
        let moves = if careless {
            policy::careless(&prediction.moves)
        } else {
            policy::weights(&prediction.moves, &lines, tier, style)
        };
        let moves = taste.bend(game, moves);
        let favorite = match &taste.person {
            Some(person) if self.random.random_bool(person.loyalty(game).into()) => {
                person.favorite(game, &moves)
            }
            _ => None,
        };
        Ok(Choice {
            play: favorite.unwrap_or_else(|| self.sample(&moves)),
            prediction,
            lines,
            careless,
        })
    }

    /// The human moves and the points at one half move of a game, for
    /// [`Persona::learn`].
    pub fn recall(&mut self, game: &Game, ply: usize, player: Player) -> Result<Turn, BrainError> {
        let Prediction { moves, value } = self.predict(&game.at(ply), player)?;
        Ok(Turn {
            ply,
            moves,
            points: value.expectation(),
        })
    }

    /// The game that a person likes most: the person plays its favorite moves,
    /// and the other side plays the most frequent move of the humans.
    pub fn favorite_line(
        &mut self,
        person: &Persona,
        side: Color,
        start: &Game,
        moves: usize,
        player: Player,
    ) -> Result<Game, BrainError> {
        let mut game = start.clone();
        while game.moves().len() < moves && !game.position_is_final() {
            let Prediction { moves, .. } = self.predict(&game, player)?;
            let play = if game.position().turn() == side {
                person.favorite(&game, &moves)
            } else {
                let best = moves.iter().max_by(|a, b| a.1.total_cmp(&b.1));
                best.map(|(m, _)| *m)
            };
            let Some(play) = play else { break };
            game.play(play).expect("the model gives legal moves");
        }
        Ok(game)
    }

    fn sample(&mut self, moves: &[(Move, f32)]) -> Move {
        let mut point: f32 = self.random.random();
        for (m, weight) in moves {
            point -= weight;
            if point < 0.0 {
                return *m;
            }
        }
        // The sum of the weights can be a very small amount below 1.
        moves
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("a position that is not final has a move")
            .0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_uses_the_threads_of_the_matches() {
        assert_eq!(Config::default().options.threads, 1);
    }
}
