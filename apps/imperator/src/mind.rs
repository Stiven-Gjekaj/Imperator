//! The thread that has the models. It gives the moves of the bots.
//!
//! The window sends a question and continues. The answer arrives later
//! through a function that the window gives.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use imperator_brain::{Brain, Config, Player, Taste};
use imperator_coach::Cancel;
use imperator_core::{Elo, Game};
use imperator_maia::Prediction;
use imperator_timing::{Model, Situation, entropy, recaptures};
use shakmaty::{Move, Position};

/// The longest search of Stockfish for one move.
const SEARCH: Duration = Duration::from_secs(2);

/// The hash table of Stockfish in megabytes. A move has 50,000 nodes, and this
/// size holds millions. The size of the engine, 512, takes the application
/// above its limit of 1 GB.
const HASH: usize = 64;

fn config() -> Config {
    let mut config = Config::default();
    config.options.hash = HASH;
    config
}

/// The clock of the side that thinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub start: Duration,
    pub increment: Duration,
    pub left: Duration,
}

/// One question about a move.
#[derive(Clone, Debug)]
pub struct Question {
    pub game: Game,
    pub elo: Elo,
    pub opponent: Elo,
    pub temperature: f32,
    /// `None` answers immediately.
    pub pace: Option<Time>,
    /// Multiplies the time of a human. 1 is the usual pace.
    pub slow: f32,
    pub taste: Arc<Taste>,
    /// The expected points at the last move of this side.
    pub before: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Thought {
    pub play: Move,
    /// The time from the question to the move, as a human needs it.
    pub wait: Duration,
    /// The expected points of this side, from 0 to 1.
    pub points: f32,
    /// The part of the games with a draw.
    pub draw: f32,
}

pub enum Answer {
    /// The models are there.
    Ready,
    Thought(Thought),
    /// The moves of a human.
    Humans(Prediction),
}

type Reply = Box<dyn FnOnce(Result<Answer, String>) + Send>;

enum Ask {
    Load(PathBuf, Reply),
    Prepare(Elo),
    Move(u64, Box<Question>, Reply),
    Humans(Box<Question>, Reply),
    /// A longer work that uses the models, for example a part of a review.
    /// It runs when no bot has to move.
    Work(Work),
}

/// A part of a longer work. The answer `true` asks for one more turn. It must
/// stop soon after somebody cancels it, because a bot then has to move.
pub type Work = Box<dyn FnMut(&mut Brain, &Cancel) -> bool + Send>;

/// The address of the thread. A copy speaks with the same thread.
#[derive(Clone)]
pub struct Mind {
    ask: Sender<Ask>,
    /// The questions with a smaller number are not interesting now.
    ticket: Arc<AtomicU64>,
    /// Stops the part of the longer work that runs now.
    cancel: Arc<Mutex<Cancel>>,
}

impl Mind {
    pub fn start() -> Mind {
        let (ask, questions) = unbounded();
        let ticket = Arc::new(AtomicU64::new(0));
        let valid = ticket.clone();
        let cancel = Arc::new(Mutex::new(Cancel::default()));
        let current = cancel.clone();
        thread::Builder::new()
            .name("mind".to_string())
            .spawn(move || run(&questions, &valid, &current))
            .expect("the system starts a thread");
        Mind {
            ask,
            ticket,
            cancel,
        }
    }

    fn send(&self, ask: Ask) {
        let first = matches!(ask, Ask::Move(..) | Ask::Humans(..));
        // The thread stops only together with the program.
        let _ = self.ask.send(ask);
        if first {
            self.cancel.lock().expect("no thread stops here").cancel();
        }
    }

    /// Loads the models of a folder.
    pub fn load(
        &self,
        models: PathBuf,
        reply: impl FnOnce(Result<Answer, String>) + Send + 'static,
    ) {
        self.send(Ask::Load(models, Box::new(reply)));
    }

    /// Starts Stockfish before the game if a level needs it.
    pub fn prepare(&self, elo: Elo) {
        self.send(Ask::Prepare(elo));
    }

    /// Asks for a move. A question that came before is then cancelled.
    pub fn think(
        &self,
        question: Question,
        reply: impl FnOnce(Result<Answer, String>) + Send + 'static,
    ) {
        let ticket = self.ticket.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(Ask::Move(ticket, Box::new(question), Box::new(reply)));
    }

    /// Asks which moves humans play. The question stays valid when a bot gets
    /// one, so the caller looks if the answer is still interesting.
    pub fn humans(
        &self,
        question: Question,
        reply: impl FnOnce(Result<Answer, String>) + Send + 'static,
    ) {
        self.send(Ask::Humans(Box::new(question), Box::new(reply)));
    }

    /// Asks for a move on a board that is not in this program. The question
    /// cancels no other question, and it comes after the moves of the bots.
    pub fn think_apart(
        &self,
        question: Question,
        reply: impl FnOnce(Result<Thought, String>) + Send + 'static,
    ) {
        let mut reply = Some(reply);
        self.work(Box::new(move |brain, _| {
            if let Some(reply) = reply.take() {
                reply(think(brain, &question));
            }
            false
        }));
    }

    /// Runs a longer work between the moves.
    pub fn work(&self, work: Work) {
        self.send(Ask::Work(work));
    }

    /// Stops the part of the longer work that runs now. The work then looks
    /// if somebody still needs it.
    pub fn interrupt(&self) {
        self.cancel.lock().expect("no thread stops here").cancel();
    }

    /// Cancels the questions that have no answer yet. The answers that are
    /// on their way do not arrive.
    pub fn forget(&self) {
        self.ticket.fetch_add(1, Ordering::Relaxed);
    }
}

fn run(questions: &Receiver<Ask>, ticket: &AtomicU64, cancel: &Mutex<Cancel>) {
    let mut brain: Option<Brain> = None;
    let mut works: Vec<Work> = Vec::new();
    loop {
        // A bot move comes first. A long work continues only when no
        // question waits.
        let ask = if works.is_empty() {
            match questions.recv() {
                Ok(ask) => ask,
                Err(_) => return,
            }
        } else {
            // A question that comes after this line cancels the new work.
            let turn = Cancel::default();
            *cancel.lock().expect("no thread stops here") = turn.clone();
            if let Ok(ask) = questions.try_recv() {
                ask
            } else if let Some(brain) = &mut brain {
                let mut work = works.remove(0);
                if work(brain, &turn) {
                    works.push(work);
                }
                continue;
            } else {
                // The work waits for the models.
                match questions.recv() {
                    Ok(ask) => ask,
                    Err(_) => return,
                }
            }
        };
        let current = |number| ticket.load(Ordering::Relaxed) == number;
        match ask {
            Ask::Load(models, reply) => {
                let loaded = Brain::load(&models, config());
                reply(
                    loaded
                        .map(|new| {
                            brain = Some(new);
                            Answer::Ready
                        })
                        .map_err(|error| error.to_string()),
                );
            }
            Ask::Prepare(elo) => {
                // The first move tells about a problem.
                let _ = brain.as_mut().map(|brain| brain.prepare(elo));
            }
            Ask::Move(number, question, reply) if current(number) => {
                let answer = with(&mut brain, |brain| think(brain, &question));
                if current(number) {
                    reply(answer.map(Answer::Thought));
                }
            }
            Ask::Humans(question, reply) => {
                let answer = with(&mut brain, |brain| {
                    brain
                        .predict(&question.game, player(&question))
                        .map_err(|error| error.to_string())
                });
                reply(answer.map(Answer::Humans));
            }
            Ask::Move(..) => {}
            Ask::Work(work) => works.push(work),
        }
    }
}

fn with<T>(
    brain: &mut Option<Brain>,
    ask: impl FnOnce(&mut Brain) -> Result<T, String>,
) -> Result<T, String> {
    ask(brain.as_mut().ok_or("the models are not there yet")?)
}

fn player(question: &Question) -> Player {
    Player {
        elo: question.elo,
        opponent: question.opponent,
        temperature: question.temperature,
        left: question.pace.map(|time| time.left),
    }
}

fn think(brain: &mut Brain, question: &Question) -> Result<Thought, String> {
    let begin = Instant::now();
    let game = &question.game;
    // Stockfish gets a small part of a short clock.
    let search = question
        .pace
        .map_or(SEARCH, |time| SEARCH.min(time.left / 20));
    let choice = brain
        .choose_as(game, player(question), &question.taste, Some(search))
        .map_err(|error| error.to_string())?;
    let points = choice.prediction.value.expectation();
    let moves = &choice.prediction.moves;
    let swing = points - question.before.unwrap_or(points);
    let person = question.taste.person.as_ref();
    let slow = question.slow * person.map_or(1.0, |person| person.slowness(swing));
    let wait = question.pace.map_or(Duration::ZERO, |time| {
        Model::default()
            .sample(
                &Situation {
                    elo: question.elo.get(),
                    ply: game.moves().len(),
                    legal_moves: moves.len(),
                    entropy: entropy(moves.iter().map(|(_, chance)| *chance)),
                    swing,
                    recapture: recaptures(game, choice.play),
                    start: time.start,
                    left: time.left,
                    increment: time.increment,
                },
                &mut rand::rng(),
            )
            .mul_f32(slow)
            .min(time.left / 8 + time.increment / 2)
    });
    debug_assert!(game.position().is_legal(choice.play));
    Ok(Thought {
        play: choice.play,
        wait: wait.saturating_sub(begin.elapsed()),
        points,
        draw: choice.prediction.value.draw,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    use imperator_core::files;

    use super::*;

    /// The move that the engine for other programs gives for this seed.
    fn engine(moves: &[String], elo: i64) -> String {
        let name = format!("imperator-uci{}", std::env::consts::EXE_SUFFIX);
        let test = std::env::current_exe().unwrap();
        let program = test.ancestors().map(|folder| folder.join(&name));
        let program = program.skip(1).find(|path| path.is_file());
        let mut child = Command::new(program.expect("cargo build -p imperator-uci is done"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let game = if moves.is_empty() {
            "position startpos".to_string()
        } else {
            format!("position startpos moves {}", moves.join(" "))
        };
        writeln!(
            input,
            "uci\nsetoption name UCI_Elo value {elo}\nsetoption name Seed value 7\n\
             isready\n{game}\ngo movetime 20000"
        )
        .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let answer = lines
            .map(Result::unwrap)
            .find_map(|line| Some(line.strip_prefix("bestmove ")?.to_string()))
            .unwrap();
        writeln!(input, "quit").unwrap();
        child.wait().unwrap();
        answer
    }

    #[test]
    #[ignore = "needs the models and the program imperator-uci"]
    fn the_engine_and_the_window_select_the_same_move_for_one_seed() {
        let mut brain = Brain::load(&files::models(), config()).unwrap();
        for elo in [600, 1500, 2300, 2900] {
            let mut game = Game::default();
            let mut moves = Vec::new();
            for _ in 0..6 {
                let level = Elo::nearest(elo);
                let question = Question {
                    game: game.clone(),
                    elo: level,
                    opponent: level,
                    temperature: 1.0,
                    pace: None,
                    slow: 1.0,
                    taste: Arc::default(),
                    before: None,
                };
                brain.set_seed(7);
                let play = think(&mut brain, &question).unwrap().play;
                let text = play.to_uci(game.mode()).to_string();
                assert_eq!(text, engine(&moves, elo), "level {elo} after {moves:?}");
                game.play(play).unwrap();
                moves.push(text);
            }
        }
    }
}
