//! Plays on a board on the screen with the mouse.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Context;
use clap::{ArgGroup, Args, Parser, Subcommand};
use imperator_brain::{Brain, Config};
use imperator_control::{Hand, Method, Speed, SystemMouse};
use imperator_core::{Elo, Game, files};
use imperator_otb::{Clock, Flags, Players, Table, What};
use imperator_vision::{Display, Grid, Screen, Templates, read};
use shakmaty::{Board, ByColor};

/// Plays on a board on the screen with the mouse.
///
/// Use this program only for a board that two players use on this computer.
/// Do not use it to play against other people on a website.
#[derive(Parser)]
#[command(version)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Learns the pieces of a theme from the first position of a game.
    Calibrate(Calibrate),
    /// Plays one side or two sides.
    Play(Play),
    /// Writes the moves that other players make on the board.
    Watch(Look),
}

#[derive(Args)]
struct Calibrate {
    /// The name of the theme, for example `lichess/cburnett`.
    #[arg(long)]
    theme: String,
    /// Reads a picture file and not the screen.
    #[arg(long)]
    picture: Option<PathBuf>,
    /// The number of the screen. The main screen is 0.
    #[arg(long, default_value_t = 0)]
    screen: usize,
    /// The seconds before the program takes the picture.
    #[arg(long, default_value_t = 3)]
    wait: u64,
}

#[derive(Args)]
struct Look {
    /// The name of the theme that `calibrate` made.
    #[arg(long)]
    theme: String,
    /// The number of the screen. The main screen is 0.
    #[arg(long, default_value_t = 0)]
    screen: usize,
    /// The position on the board, if it is not the first position of a game.
    #[arg(long)]
    fen: Option<String>,
}

#[derive(Args)]
#[command(group(ArgGroup::new("side").required(true).multiple(true).args(["white", "black"])))]
struct Play {
    #[command(flatten)]
    look: Look,
    /// The program plays White at this Lichess blitz rating.
    #[arg(long)]
    white: Option<Elo>,
    /// The program plays Black at this Lichess blitz rating.
    #[arg(long)]
    black: Option<Elo>,
    /// The seconds for each side, and the seconds that each move adds.
    #[arg(long, default_value = "300+3")]
    time: Clock,
    /// Plays each move immediately.
    #[arg(long)]
    fast: bool,
    /// Clicks on the two squares and does not drag the piece.
    #[arg(long)]
    clicks: bool,
    /// The speed of the mouse. 1 is the speed of a human.
    #[arg(long, default_value_t = 1.0)]
    speed: f32,
    /// Stops after this number of games.
    #[arg(long)]
    games: Option<usize>,
}

fn main() -> ExitCode {
    imperator_core::telemetry::init();
    let result = match Arguments::parse().command {
        Command::Calibrate(arguments) => calibrate(&arguments),
        Command::Play(arguments) => play(&arguments),
        Command::Watch(arguments) => watch(&arguments),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// The folder of a theme. The name must stay in the folder for templates.
fn folder(theme: &str) -> anyhow::Result<PathBuf> {
    let plain = |part: &str| {
        let good = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        !part.is_empty() && part.chars().all(good)
    };
    anyhow::ensure!(
        theme.split('/').count() == 2 && theme.split('/').all(plain),
        "write the theme as site/theme, with letters, digits, - and _"
    );
    Ok(files::templates().join(theme))
}

fn calibrate(arguments: &Calibrate) -> anyhow::Result<()> {
    let folder = folder(&arguments.theme)?;
    let image = match &arguments.picture {
        Some(path) => image::open(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .into_rgba8(),
        None => {
            let mut screen = Display::open(arguments.screen)?;
            println!(
                "Show the first position of a game. I take a picture in {} seconds.",
                arguments.wait
            );
            std::thread::sleep(Duration::from_secs(arguments.wait));
            screen.capture(None)?
        }
    };
    let grid = Grid::find(&image).context(
        "there is no board in the picture. On macOS, permit this program in System \
         Settings, Privacy & Security, Screen Recording",
    )?;
    let (templates, bottom) = Templates::cut(&image, &grid)?;
    let board = read(&image, &grid, bottom, &templates);
    anyhow::ensure!(
        board == Ok(Board::new()),
        "the picture does not show the first position, or something covers the board"
    );
    templates.save(&folder)?;
    println!("The pieces are in {}", folder.display());
    Ok(())
}

fn load(look: &Look) -> anyhow::Result<(Display, Templates, Game)> {
    let folder = folder(&look.theme)?;
    let templates = templates(&folder, &look.theme)?;
    let game = match &look.fen {
        Some(fen) => Game::from_fen(fen)?,
        None => Game::default(),
    };
    Ok((Display::open(look.screen)?, templates, game))
}

fn templates(folder: &Path, theme: &str) -> anyhow::Result<Templates> {
    Templates::load(folder).with_context(|| {
        format!("the theme {theme} is not ready: run `imperator-otb calibrate --theme {theme}`")
    })
}

fn play(arguments: &Play) -> anyhow::Result<()> {
    anyhow::ensure!(
        (0.1..=20.0).contains(&arguments.speed),
        "the speed must be a number from 0.1 to 20"
    );
    let (screen, templates, game) = load(&arguments.look)?;
    let mouse = SystemMouse::open()?;
    let flags = Flags::default();
    if flags.listen() {
        println!("Escape pauses the program. Shift and Escape stop it.");
    } else {
        eprintln!("warning: I cannot read the keyboard. Use Ctrl+C here to stop the program.");
    }
    let levels = [
        (arguments.white, arguments.black),
        (arguments.black, arguments.white),
    ];
    let [white, black] = levels.map(|(own, other)| own.or(other));
    let levels = ByColor { white, black };
    let levels = levels.map(|level| level.expect("one side has a level"));
    let mut brain = Brain::load(&files::models(), Config::default())?;
    for level in levels {
        brain.prepare(level)?;
    }
    let clock = (!arguments.fast).then_some(arguments.time);
    let method = if arguments.clicks {
        Method::Clicks
    } else {
        Method::Drag
    };
    let hand = Hand::new(
        mouse,
        Speed(arguments.speed),
        rand::make_rng(),
        flags.pause.clone(),
    );
    let table = Table::new(
        imperator_otb::open(screen, templates, game, flags.clone()),
        hand,
        Players::new(brain, levels, clock),
        ByColor {
            white: arguments.white.is_some(),
            black: arguments.black.is_some(),
        },
        method,
        flags,
        |note| println!("{note}"),
    );
    let game = table.run(arguments.games)?;
    println!("The last position is {}", game.fen());
    Ok(())
}

fn watch(arguments: &Look) -> anyhow::Result<()> {
    let (screen, templates, game) = load(arguments)?;
    let flags = Flags::default();
    flags.listen();
    for event in imperator_otb::open(screen, templates, game, flags) {
        let event = event?;
        match event.what {
            What::Found | What::Scanned => println!("I see the board."),
            What::NewGame => println!("A new game starts."),
            What::Unclear => println!("The board does not show a position of this game."),
            What::Clear => println!("I see the position again."),
            What::Played(moves) => {
                let names = moves
                    .iter()
                    .map(|m| m.to_uci(shakmaty::CastlingMode::Standard).to_string());
                println!(
                    "{}  {}",
                    names.collect::<Vec<_>>().join(" "),
                    event.game.fen()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_are_correct() {
        use clap::CommandFactory;
        Arguments::command().debug_assert();
    }

    #[test]
    fn the_program_plays_one_side_or_two() {
        let read = |text: &str| Arguments::try_parse_from(text.split_whitespace());
        let usual = "imperator-otb play --theme a/b";
        assert!(read(usual).is_err());
        for sides in ["--white 900", "--black 900", "--white 900 --black 2000"] {
            assert!(read(&format!("{usual} {sides}")).is_ok(), "{sides}");
        }
    }

    #[test]
    fn a_theme_stays_in_its_folder() {
        assert!(
            folder("lichess/cburnett")
                .unwrap()
                .ends_with("lichess/cburnett")
        );
        for name in ["", "brown", "../x", "a/../b", "/etc/x", "a/b/c", "a/"] {
            assert!(folder(name).is_err(), "{name}");
        }
    }
}
