use std::io::Write;
use std::process::{Command, Stdio};

/// A chess GUI reads the standard output, so a log line there is a fault.
#[test]
fn the_log_goes_only_to_the_standard_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_imperator-uci"))
        .env("IMPERATOR_LOG", "trace")
        .output()
        .unwrap();
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

/// Runs the engine with some input, and gives the lines of its answer.
fn talk(input: &str) -> Vec<String> {
    let mut engine = Command::new(env!("CARGO_BIN_EXE_imperator-uci"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = engine.stdin.take().unwrap();
    pipe.write_all(input.as_bytes()).unwrap();
    let output = engine.wait_with_output().unwrap();
    drop(pipe);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().map(str::to_string).collect()
}

fn answers(lines: &[String]) -> Vec<&str> {
    let moves = lines
        .iter()
        .filter_map(|line| line.strip_prefix("bestmove "));
    moves.collect()
}

#[test]
fn introduces_itself_without_the_models() {
    let lines = talk("uci\nquit\n");
    assert!(lines[0].starts_with("id name Imperator"));
    assert!(lines.iter().any(|line| line.contains("UCI_Elo")));
    assert_eq!(lines.last().unwrap(), "uciok");
}

#[test]
fn a_fault_in_the_position_gives_no_move() {
    let lines = talk("position startpos moves e2e5\ngo\nquit\n");
    assert!(lines[0].contains("error"));
    assert_eq!(answers(&lines), ["0000"]);
}

#[test]
fn a_checkmate_gives_no_move() {
    let lines = talk("position startpos moves f2f3 e7e5 g2g4 d8h4\ngo\nquit\n");
    assert_eq!(answers(&lines), ["0000"]);
}

#[test]
#[ignore = "needs the models"]
fn plays_at_each_tier() {
    for elo in [400, 1500, 2300, 3000] {
        let lines = talk(&format!(
            "uci\nsetoption name UCI_Elo value {elo}\nsetoption name Threads value 1\n\
             setoption name Hash value 16\nsetoption name Nodes value 5000\nisready\n\
             ucinewgame\nposition startpos moves e2e4\n\
             go wtime 1000 btime 1000\nisready\ngo infinite\nstop\nquit\n"
        ));
        assert_eq!(answers(&lines).len(), 2, "{lines:?}");
        assert!(answers(&lines).iter().all(|m| *m != "0000"));
    }
}

#[test]
#[ignore = "needs the models"]
fn waits_like_a_human_only_if_the_user_wants_it() {
    let time = |human: bool| {
        let lines = talk(&format!(
            "setoption name HumanTiming value {human}\nisready\nposition startpos moves e2e4\n\
             go wtime 600000 btime 600000\nisready\nposition startpos moves d2d4\n\
             go wtime 600000 btime 600000\nstop\nquit\n"
        ));
        assert_eq!(answers(&lines).len(), 2);
        // The second `isready` gets its answer before the move if the engine
        // waits.
        lines.iter().rposition(|line| line == "readyok").unwrap()
            < lines
                .iter()
                .position(|line| line.starts_with("bestmove"))
                .unwrap()
    };
    assert!(time(true));
    assert!(!time(false));
}
