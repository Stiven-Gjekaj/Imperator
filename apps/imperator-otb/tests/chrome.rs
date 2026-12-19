//! Plays full games on the local board in a browser without a window.
//!
//! The browser gives the pictures and takes the mouse events, so the test
//! needs no permission of the system. It needs Google Chrome or Chromium, and
//! the files of `scripts/fetch_models.py`. `IMPERATOR_BROWSER` gives a
//! different browser.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use base64::Engine;
use image::RgbaImage;
use imperator_brain::{Brain, Config};
use imperator_control::{Hand, Method, Mouse, MouseError, Point, Speed};
use imperator_core::{Elo, Game, files};
use imperator_otb::{Clock, Flags, Note, Players, Table, open};
use imperator_vision::{Area, CaptureError, Grid, Screen, Templates};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::{Value, json};
use shakmaty::ByColor;

const FULL: Area = Area {
    x: 0,
    y: 0,
    width: 700,
    height: 640,
};

type Answers = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;

/// A browser. The commands go through two pipes, so that two threads can wait
/// for different answers.
struct Browser {
    child: Mutex<Child>,
    input: Mutex<ChildStdin>,
    answers: Answers,
    count: AtomicU64,
    session: String,
    profile: PathBuf,
}

impl Browser {
    fn open() -> Browser {
        let program = std::env::var("IMPERATOR_BROWSER").unwrap_or_else(|_| {
            let mac = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
            let name = if Path::new(mac).exists() {
                mac
            } else {
                "google-chrome"
            };
            name.into()
        });
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("imperator-chrome-{}-{count}", std::process::id());
        let profile = std::env::temp_dir().join(name);
        // The browser reads commands from file 3 and writes answers to file 4.
        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                "exec \"$0\" \"$@\" 3<&0 4>&1 </dev/null >/dev/null 2>&1",
            ])
            .arg(program)
            .args(["--headless", "--remote-debugging-pipe", "--no-first-run"])
            .args(["--disable-background-networking", "--hide-scrollbars"])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let answers = Answers::default();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let waiting = answers.clone();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            while output.read_until(0, &mut text).is_ok_and(|size| size > 0) {
                text.pop();
                let answer: Value = serde_json::from_slice(&text).unwrap();
                let sender = answer["id"]
                    .as_u64()
                    .and_then(|id| waiting.lock().unwrap().remove(&id));
                if let Some(sender) = sender {
                    let _ = sender.send(answer);
                }
                text.clear();
            }
        });
        let mut browser = Browser {
            input: Mutex::new(child.stdin.take().unwrap()),
            child: Mutex::new(child),
            answers,
            count: AtomicU64::new(1),
            session: String::new(),
            profile,
        };
        let target = browser.call("Target.createTarget", json!({ "url": "about:blank" }));
        let id = target["targetId"].clone();
        let attach = json!({ "targetId": id, "flatten": true });
        let session = browser.call("Target.attachToTarget", attach);
        browser.session = session["sessionId"].as_str().unwrap().into();
        browser.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": FULL.width, "height": FULL.height,
                "deviceScaleFactor": 1, "mobile": false,
            }),
        );
        browser
    }

    fn call(&self, method: &str, parameters: Value) -> Value {
        let answer = self.ask(method, parameters, Duration::from_secs(20));
        answer.unwrap_or_else(|| panic!("the browser does not answer {method}"))
    }

    /// Returns `None` if there is no answer in time.
    fn ask(&self, method: &str, parameters: Value, time: Duration) -> Option<Value> {
        let id = self.count.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": parameters });
        if !self.session.is_empty() {
            message["sessionId"] = json!(self.session);
        }
        let (sender, answer) = mpsc::channel();
        self.answers.lock().unwrap().insert(id, sender);
        let text = format!("{message}\0");
        self.input
            .lock()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        let answer = answer.recv_timeout(time).ok()?;
        assert!(answer["error"].is_null(), "{method}: {}", answer["error"]);
        Some(answer["result"].clone())
    }

    fn evaluate(&self, text: &str) -> Value {
        let parameters = json!({ "expression": text, "returnByValue": true });
        let answer = self.call("Runtime.evaluate", parameters);
        assert!(answer["exceptionDetails"].is_null(), "{answer}");
        answer["result"]["value"].clone()
    }

    /// Opens the local board with the first position of a game.
    fn board(&self, options: &str) {
        let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/board/index.html");
        let page = std::fs::canonicalize(page).unwrap();
        let url = format!("file://{}#{options}", page.display()).replace(' ', "%20");
        // A change after # does not load the page.
        self.call("Page.navigate", json!({ "url": "about:blank" }));
        self.call("Page.navigate", json!({ "url": url }));
        let ready = "document.querySelector('.piece') !== null";
        while self.evaluate(ready) != json!(true) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn mouse(&self, kind: &str, (x, y): Point, buttons: u8) {
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": kind, "x": x, "y": y, "buttons": buttons, "clickCount": 1,
                "button": if kind == "mouseMoved" && buttons == 0 { "none" } else { "left" },
            }),
        );
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

struct Window(Arc<Browser>);

impl Screen for Window {
    fn capture(&mut self, area: Option<Area>) -> Result<RgbaImage, CaptureError> {
        let area = area.unwrap_or(FULL);
        let clip = json!({
            "x": area.x, "y": area.y, "width": area.width, "height": area.height, "scale": 1,
        });
        let parameters = json!({ "format": "png", "clip": clip });
        // The browser gives no picture if the page loads at the same time.
        let take = |_| {
            let time = Duration::from_secs(2);
            self.0
                .ask("Page.captureScreenshot", parameters.clone(), time)
        };
        let answer = (0..5).find_map(take).expect("the browser gives a picture");
        let text = answer["data"].as_str().unwrap();
        let data = base64::engine::general_purpose::STANDARD
            .decode(text)
            .unwrap();
        Ok(image::load_from_memory(&data).unwrap().into_rgba8())
    }

    fn area(&self) -> Area {
        FULL
    }
}

struct Pointer {
    browser: Arc<Browser>,
    place: Point,
    buttons: u8,
}

impl Mouse for Pointer {
    fn place(&mut self) -> Result<Point, MouseError> {
        Ok(self.place)
    }

    fn move_to(&mut self, to: Point) -> Result<(), MouseError> {
        self.place = to;
        self.browser.mouse("mouseMoved", to, self.buttons);
        Ok(())
    }

    fn press(&mut self) -> Result<(), MouseError> {
        self.buttons = 1;
        self.browser.mouse("mousePressed", self.place, 1);
        Ok(())
    }

    fn release(&mut self) -> Result<(), MouseError> {
        self.buttons = 0;
        self.browser.mouse("mouseReleased", self.place, 0);
        Ok(())
    }
}

/// Plays some games. Each second game has Black at the bottom. The page must
/// have all moves and no click without an effect.
fn play(levels: (i64, i64), games: usize, speed: f32, clock: Option<Clock>, method: Method) {
    let browser = Arc::new(Browser::open());
    let options = |flip: usize| format!("size=64&x=60&y=50&flip={flip}");
    browser.board(&options(0));
    let mut screen = Window(browser.clone());
    let image = screen.capture(None).unwrap();
    let grid = Grid::find(&image).unwrap();
    let (templates, _) = Templates::cut(&image, &grid).unwrap();

    let levels = ByColor {
        white: Elo::nearest(levels.0),
        black: Elo::nearest(levels.1),
    };
    let mut brain = Brain::load(&files::models(), Config::default()).unwrap();
    for level in levels {
        brain.prepare(level).unwrap();
    }
    let flags = Flags::default();
    let pointer = Pointer {
        browser: browser.clone(),
        place: (20.0, 600.0),
        buttons: 0,
    };
    let random = StdRng::seed_from_u64(3);
    let hand = Hand::new(pointer, Speed(speed), random, flags.pause.clone());
    let (mut played, mut finished) = (0, 0);
    let start = Instant::now();
    let table = Table::new(
        open(screen, templates, Game::default(), flags.clone()),
        hand,
        Players::new(brain, levels, clock),
        ByColor {
            white: true,
            black: true,
        },
        method,
        flags,
        |note| match note {
            Note::Played(_) => played += 1,
            Note::Over(outcome) => {
                let record = browser.evaluate("record");
                let moves = record["moves"].as_array().unwrap().len();
                println!(
                    "game {}: {outcome}, {played} moves, {} s, errors {}",
                    finished + 1,
                    start.elapsed().as_secs(),
                    record["errors"],
                );
                assert_eq!(record["errors"], 0);
                assert_eq!(moves, played);
                finished += 1;
                played = 0;
                if finished < games {
                    browser.board(&options(finished % 2));
                }
            }
            Note::Found(_) | Note::NewGame => {}
            note => panic!("{note}"),
        },
    );
    let game = table.run(Some(games)).unwrap();
    assert!(game.outcome().is_some());
    assert_eq!(finished, games);
}

#[test]
#[ignore = "it needs a browser and the models, and it takes some minutes"]
fn plays_ten_games_with_drags() {
    play((800, 1500), 10, 4.0, None, Method::Drag);
}

#[test]
#[ignore = "it needs a browser and the models, and it takes some minutes"]
fn plays_ten_games_with_clicks() {
    play((1900, 2500), 10, 4.0, None, Method::Clicks);
}

#[test]
#[ignore = "it needs a browser and the models, and it takes some minutes"]
fn plays_a_game_with_human_times() {
    let clock = "60+1".parse().unwrap();
    play((1100, 2200), 1, 1.0, Some(clock), Method::Drag);
}
