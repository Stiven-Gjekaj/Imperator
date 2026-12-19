//! The lines that a chess GUI sends.

use imperator_core::{Game, GameError};
use shakmaty_uci::{UciMessage, UciTimeControl};

use crate::{Clock, Wait};

/// A command from the GUI.
#[derive(Debug)]
pub enum Command {
    Uci,
    IsReady,
    NewGame,
    Position(Result<Game, GameError>),
    SetOption {
        name: String,
        value: String,
    },
    Go(Go),
    /// The opponent played the move that the engine waited for.
    PonderHit,
    Stop,
    Quit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Go {
    pub wait: Wait,
    pub nodes: Option<u64>,
}

impl Command {
    /// Reads a line. UCI tells an engine to ignore a line that it does not
    /// know, so such a line gives `None`.
    pub fn read(line: &str) -> Option<Command> {
        let line = line.trim();
        let word = line.split_whitespace().next()?;
        let message: Option<UciMessage> = line.parse().ok();
        Some(match message {
            Some(UciMessage::Uci) => Command::Uci,
            Some(UciMessage::IsReady) => Command::IsReady,
            Some(UciMessage::UciNewGame) => Command::NewGame,
            Some(UciMessage::PonderHit) => Command::PonderHit,
            Some(UciMessage::Stop) => Command::Stop,
            Some(UciMessage::Quit) => Command::Quit,
            Some(UciMessage::SetOption { name, value }) => Command::SetOption {
                name,
                value: value.unwrap_or_default(),
            },
            Some(UciMessage::Go {
                time_control,
                search_control,
            }) => Command::Go(Go {
                wait: wait(time_control),
                nodes: search_control.and_then(|search| search.nodes),
            }),
            _ if word == "position" => Command::Position(position(line)),
            // A GUI waits without an end for the answer to `go`.
            _ if word == "go" => Command::Go(Go::default()),
            _ => return None,
        })
    }
}

fn wait(control: Option<UciTimeControl>) -> Wait {
    match control {
        None => Wait::None,
        Some(UciTimeControl::Infinite) => Wait::Stop,
        Some(UciTimeControl::Ponder) => Wait::Stop,
        Some(UciTimeControl::MoveTime(time)) => Wait::Exactly(time),
        Some(UciTimeControl::TimeLeft {
            white_time,
            black_time,
            white_increment,
            black_increment,
            moves_to_go,
        }) => Wait::Clock(Clock {
            white: white_time,
            black: black_time,
            white_increment: white_increment.unwrap_or_default(),
            black_increment: black_increment.unwrap_or_default(),
            moves_to_go: moves_to_go.map(u32::from),
        }),
    }
}

fn position(line: &str) -> Result<Game, GameError> {
    let text = line.strip_prefix("position").unwrap_or(line).trim();
    let (start, moves) = text.split_once("moves").unwrap_or((text, ""));
    let mut game = match start.trim().strip_prefix("fen") {
        Some(fen) => Game::from_fen(fen.trim())?,
        None => Game::default(),
    };
    for m in moves.split_whitespace() {
        game.play_uci(m)?;
    }
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn reads_a_position_with_moves() {
        let Some(Command::Position(Ok(game))) =
            Command::read("position startpos moves e2e4 e7e5 g1f3")
        else {
            panic!("not a position");
        };
        assert_eq!(game.moves().len(), 3);
        let fen = "8/5P1k/8/8/8/8/5K2/8 w - - 0 1";
        let Some(Command::Position(Ok(game))) =
            Command::read(&format!("position fen {fen} moves f7f8n"))
        else {
            panic!("not a position");
        };
        assert!(game.fen().starts_with("5N2/"));
    }

    #[test]
    fn reports_a_move_that_is_not_legal() {
        let command = Command::read("position startpos moves e2e5");
        assert!(matches!(command, Some(Command::Position(Err(_)))));
    }

    #[test]
    fn reads_the_clock() {
        let Some(Command::Go(go)) = Command::read("go wtime 60000 btime 50000 winc 1000 binc 2000")
        else {
            panic!("not a go command");
        };
        let Wait::Clock(clock) = go.wait else {
            panic!("no clock");
        };
        assert_eq!(clock.white, Some(Duration::from_secs(60)));
        assert_eq!(clock.black_increment, Duration::from_secs(2));
    }

    #[test]
    fn answers_each_go_command() {
        for line in ["go", "go depth 9", "go wtime -20 btime 100", "go what"] {
            assert!(
                matches!(Command::read(line), Some(Command::Go(_))),
                "{line}"
            );
        }
        let Some(Command::Go(go)) = Command::read("go nodes 500") else {
            panic!("not a go command");
        };
        assert_eq!(go.nodes, Some(500));
        assert!(matches!(
            Command::read("go infinite"),
            Some(Command::Go(Go {
                wait: Wait::Stop,
                ..
            }))
        ));
    }

    #[test]
    fn ignores_a_line_that_it_does_not_know() {
        assert!(Command::read("hello engine").is_none());
        assert!(Command::read("").is_none());
    }
}
