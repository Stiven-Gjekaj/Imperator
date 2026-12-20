//! The tests of the transfers, with a small local server.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::Instant;

use super::*;
use crate::parts::Kind;
use crate::place::{State, state};
use crate::testing::{Folder, model, tar_gz};

fn program(url: &str, bytes: &[u8]) -> Part {
    Part {
        kind: Kind::Program {
            name: "stockfish".into(),
            program: "stockfish/stockfish-test".into(),
            license: "stockfish/Copying.txt".into(),
        },
        ..model("stockfish-test.tar.gz", url, bytes)
    }
}

fn contents(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i * i / 7 + i) as u8).collect()
}

/// What the server does with one request.
#[derive(Clone, Copy)]
enum Answer {
    Full,
    /// Closes the connection after some bytes of the body.
    Cut(usize),
    /// Sends the full file, also when the request has a range.
    NoRange,
    Status(u16),
    /// Sends some bytes and then nothing more.
    Silent(usize),
}

struct Server {
    url: String,
    /// The `Range` header of each request.
    ranges: Arc<Mutex<Vec<Option<String>>>>,
}

/// Serves one file for each path. After the last answer, it uses
/// [`Answer::Full`].
fn serve(files: Vec<(&str, Vec<u8>)>, answers: Vec<Answer>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let seen = ranges.clone();
    let files: Vec<_> = files
        .into_iter()
        .map(|(name, bytes)| (format!("/{name}"), bytes))
        .collect();
    std::thread::spawn(move || {
        let mut answers = answers.into_iter();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let Some((path, range)) = request(&mut stream) else {
                continue;
            };
            let answer = answers.next().unwrap_or(Answer::Full);
            let bytes = files.iter().find(|(name, _)| *name == path);
            seen.lock().unwrap().push(range.clone());
            // The other side can be gone after a cancel.
            let _ = reply(
                &mut stream,
                bytes.map(|(_, bytes)| &bytes[..]),
                range,
                answer,
            );
        }
    });
    Server { url, ranges }
}

fn request(stream: &mut TcpStream) -> Option<(String, Option<String>)> {
    let mut lines = BufReader::new(stream).lines();
    let first = lines.next()?.ok()?;
    let mut range = None;
    for line in lines {
        let line = line.ok()?.to_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("range: ") {
            range = Some(value.to_string());
        }
    }
    Some((first.split(' ').nth(1)?.into(), range))
}

fn reply(
    stream: &mut TcpStream,
    bytes: Option<&[u8]>,
    range: Option<String>,
    answer: Answer,
) -> std::io::Result<()> {
    let status =
        |code| format!("HTTP/1.1 {code} x\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    let bytes = match (bytes, answer) {
        (_, Answer::Status(code)) => return stream.write_all(status(code).as_bytes()),
        (None, _) => return stream.write_all(status(404).as_bytes()),
        (Some(bytes), _) => bytes,
    };
    let first = range
        .filter(|_| !matches!(answer, Answer::NoRange))
        .map(|range| {
            let range = range.strip_prefix("bytes=").unwrap().to_string();
            range.trim_end_matches('-').parse::<usize>().unwrap()
        });
    let body = &bytes[first.unwrap_or(0).min(bytes.len())..];
    let head = match first {
        Some(first) => format!(
            "206 x\r\nContent-Range: bytes {first}-{}/{}",
            bytes.len() - 1,
            bytes.len()
        ),
        None => "200 x".into(),
    };
    write!(
        stream,
        "HTTP/1.1 {head}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    match answer {
        Answer::Cut(count) => stream.write_all(&body[..count]),
        Answer::Silent(count) => {
            stream.write_all(&body[..count])?;
            // This ends when the client closes the connection.
            stream.read(&mut [0]).map(drop)
        }
        _ => stream.write_all(body),
    }
}

fn start(folder: &Folder, source: Source, parts: Vec<Part>) -> Transfer {
    let limits = Limits {
        pause: Duration::from_millis(1),
        silence: Duration::from_millis(500),
    };
    Transfer::with_limits(folder.path().into(), source, parts, limits)
}

fn all(transfer: &Transfer) -> Vec<Event> {
    let mut events = Vec::new();
    let limit = Instant::now() + Duration::from_secs(30);
    while let Ok(event) = transfer.events().recv_deadline(limit) {
        events.push(event);
    }
    assert!(Instant::now() < limit, "the transfer did not stop");
    events
}

fn complete(events: &[Event]) -> bool {
    matches!(events.last(), Some(Event::Finished { complete: true }))
}

fn fault(events: &[Event]) -> String {
    let error = events.iter().find_map(|event| match event {
        Event::Failed { error, .. } => Some(error.to_string()),
        _ => None,
    });
    error.expect("a part failed")
}

#[test]
fn gets_each_part_in_the_order_and_reports_the_progress() {
    let archive = tar_gz(&[
        ("stockfish/stockfish-test", b"program"),
        ("stockfish/Copying.txt", b"license"),
    ]);
    let small = contents(300_000);
    let server = serve(
        vec![
            ("stockfish-test.tar.gz", archive.clone()),
            ("maia3-5m.fp16.onnx", small.clone()),
        ],
        vec![],
    );
    let folder = Folder::new("order");
    let parts = vec![
        program(&server.url, &archive),
        model("maia3-5m.fp16.onnx", &server.url, &small),
    ];
    let events = all(&start(&folder, Source::Network, parts.clone()));
    assert!(complete(&events), "{events:?}");
    let done: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Done { name, ready } => Some((name.as_str(), *ready)),
            _ => None,
        })
        .collect();
    assert_eq!(
        done,
        [
            ("stockfish-test.tar.gz", false),
            ("maia3-5m.fp16.onnx", true)
        ]
    );
    let last = events.iter().rev().find_map(|event| match event {
        Event::Progress { done, total, .. } => Some((*done, *total)),
        _ => None,
    });
    assert_eq!(last, Some((300_000, 300_000)));

    assert_eq!(folder.read("maia3-5m.fp16.onnx"), small);
    let name = format!("stockfish/stockfish{}", std::env::consts::EXE_SUFFIX);
    assert_eq!(folder.read(&name), b"program");
    assert_eq!(folder.read("stockfish/Copying.txt"), b"license");
    let files = std::fs::read_dir(folder.path().join("stockfish")).unwrap();
    assert_eq!(files.count(), 3, "the archive must go away");

    // A second transfer needs no request.
    let requests = server.ranges.lock().unwrap().len();
    assert!(complete(&all(&start(&folder, Source::Network, parts))));
    assert_eq!(server.ranges.lock().unwrap().len(), requests);
}

#[test]
fn continues_after_a_lost_connection() {
    let bytes = contents(500_000);
    let server = serve(
        vec![("a.onnx", bytes.clone())],
        vec![Answer::Cut(200_000), Answer::Status(503), Answer::Full],
    );
    let folder = Folder::new("lost");
    let part = model("a.onnx", &server.url, &bytes);
    let events = all(&start(&folder, Source::Network, vec![part]));
    assert!(complete(&events), "{events:?}");
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Interrupted { .. }))
    );
    assert_eq!(folder.read("a.onnx"), bytes);
    let range = Some("bytes=200000-".to_string());
    assert_eq!(*server.ranges.lock().unwrap(), [None, range.clone(), range]);
}

#[test]
fn continues_after_a_silent_server() {
    let bytes = contents(500_000);
    let server = serve(vec![("a.onnx", bytes.clone())], vec![Answer::Silent(1000)]);
    let folder = Folder::new("silent");
    let part = model("a.onnx", &server.url, &bytes);
    assert!(complete(&all(&start(&folder, Source::Network, vec![part]))));
    assert_eq!(folder.read("a.onnx"), bytes);
    assert_eq!(server.ranges.lock().unwrap().len(), 2);
}

#[test]
fn a_new_transfer_continues_the_file_of_an_old_one() {
    let bytes = contents(500_000);
    let server = serve(vec![("a.onnx", bytes.clone())], vec![]);
    let folder = Folder::new("old-part");
    folder.write("a.onnx.part", &bytes[..123_456]);
    let part = model("a.onnx", &server.url, &bytes);
    assert_eq!(state(folder.path(), &part), State::Partial(123_456));
    let events = all(&start(&folder, Source::Network, vec![part.clone()]));
    assert!(complete(&events));
    assert_eq!(folder.read("a.onnx"), bytes);
    assert_eq!(state(folder.path(), &part), State::Present);
    assert_eq!(
        *server.ranges.lock().unwrap(),
        [Some("bytes=123456-".into())]
    );
}

#[test]
fn starts_again_if_the_server_knows_no_range() {
    let bytes = contents(400_000);
    let server = serve(vec![("a.onnx", bytes.clone())], vec![Answer::NoRange]);
    let folder = Folder::new("no-range");
    folder.write("a.onnx.part", &bytes[..1000]);
    let part = model("a.onnx", &server.url, &bytes);
    assert!(complete(&all(&start(&folder, Source::Network, vec![part]))));
    assert_eq!(folder.read("a.onnx"), bytes);
    assert_eq!(server.ranges.lock().unwrap().len(), 1);
}

#[test]
fn replaces_an_old_part_with_wrong_bytes() {
    let bytes = contents(400_000);
    for old in [vec![1; 1000], vec![1; 400_000], vec![1; 400_001]] {
        let server = serve(vec![("a.onnx", bytes.clone())], vec![]);
        let folder = Folder::new("wrong-part");
        folder.write("a.onnx.part", &old);
        let part = model("a.onnx", &server.url, &bytes);
        assert!(complete(&all(&start(&folder, Source::Network, vec![part]))));
        assert_eq!(folder.read("a.onnx"), bytes);
    }
}

#[test]
fn replaces_a_damaged_file_of_the_correct_size() {
    let bytes = contents(1000);
    let server = serve(vec![("a.onnx", bytes.clone())], vec![]);
    let folder = Folder::new("damaged");
    folder.write("a.onnx", &[1; 1000]);
    let part = model("a.onnx", &server.url, &bytes);
    assert!(complete(&all(&start(&folder, Source::Network, vec![part]))));
    assert_eq!(folder.read("a.onnx"), bytes);
}

#[test]
fn refuses_a_wrong_hash_and_continues_with_the_next_part() {
    let good = contents(1000);
    let longer = [&good[..], b"more"].concat();
    for bad in [vec![1; 1000], longer] {
        let server = serve(vec![("bad.onnx", bad), ("good.onnx", good.clone())], vec![]);
        let folder = Folder::new("hash");
        let parts = vec![
            model("bad.onnx", &server.url, &good),
            model("good.onnx", &server.url, &good),
        ];
        let events = all(&start(&folder, Source::Network, parts));
        assert_eq!(
            fault(&events),
            "bad.onnx is not the expected file. Its SHA-256 hash is different."
        );
        assert!(matches!(
            events.last(),
            Some(Event::Finished { complete: false })
        ));
        assert!(!folder.path().join("bad.onnx").exists());
        assert!(!folder.path().join("bad.onnx.part").exists());
        assert_eq!(folder.read("good.onnx"), good);
    }
}

#[test]
fn tells_the_status_and_stops_after_some_tries() {
    let bytes = contents(1000);
    let server = serve(vec![], vec![]);
    let folder = Folder::new("status");
    let part = model("a.onnx", &server.url, &bytes);
    let events = all(&start(&folder, Source::Network, vec![part.clone()]));
    assert!(fault(&events).ends_with("refused the download of a.onnx with the status 404."));
    assert_eq!(server.ranges.lock().unwrap().len(), 1);

    let server = serve(vec![], vec![Answer::Status(503); 10]);
    let part = model("a.onnx", &server.url, &bytes);
    let events = all(&start(&folder, Source::Network, vec![part]));
    assert!(fault(&events).contains("status 503"));
    assert_eq!(server.ranges.lock().unwrap().len(), 4);

    // Nobody listens on this port after the listener is gone.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let part = model("a.onnx", &format!("http://{port}"), &bytes);
    let events = all(&start(&folder, Source::Network, vec![part]));
    assert!(fault(&events).starts_with(&format!("The connection to {port} failed")));
}

#[test]
fn a_cancel_keeps_the_bytes_for_the_next_transfer() {
    let bytes = contents(3_000_000);
    let server = serve(
        vec![("a.onnx", bytes.clone())],
        vec![Answer::Silent(1_000_000)],
    );
    let folder = Folder::new("cancel");
    let part = model("a.onnx", &server.url, &bytes);
    let transfer = start(&folder, Source::Network, vec![part.clone()]);
    for event in transfer.events() {
        if matches!(event, Event::Progress { done, .. } if done > 0) {
            break;
        }
    }
    transfer.cancel();
    let events = all(&transfer);
    assert!(
        matches!(events.last(), Some(Event::Cancelled)),
        "{events:?}"
    );
    let State::Partial(before) = state(folder.path(), &part) else {
        panic!("the bytes are gone");
    };
    assert!(complete(&all(&start(&folder, Source::Network, vec![part]))));
    assert_eq!(folder.read("a.onnx"), bytes);
    let ranges = server.ranges.lock().unwrap();
    assert_eq!(ranges[1], Some(format!("bytes={before}-")));
}

#[test]
fn two_transfers_do_not_write_at_the_same_time() {
    let bytes = contents(2_000_000);
    let server = serve(vec![("a.onnx", bytes.clone())], vec![]);
    let folder = Folder::new("two");
    let part = model("a.onnx", &server.url, &bytes);
    let first = start(&folder, Source::Network, vec![part.clone()]);
    let second = start(&folder, Source::Network, vec![part]);
    assert!(complete(&all(&first)) && complete(&all(&second)));
    assert_eq!(folder.read("a.onnx"), bytes);
    assert_eq!(server.ranges.lock().unwrap().len(), 1);
}

#[test]
fn imports_from_a_folder_with_the_same_check() {
    let archive = tar_gz(&[
        ("stockfish/stockfish-test", b"program"),
        ("stockfish/Copying.txt", b"license"),
    ]);
    let good = contents(1000);
    let (from, folder) = (Folder::new("from"), Folder::new("import"));
    from.write("stockfish-test.tar.gz", &archive);
    from.write("good.onnx", &good);
    from.write("bad.onnx", &[1; 1000]);
    let parts = vec![
        program("", &archive),
        model("good.onnx", "", &good),
        model("bad.onnx", "", &good),
        model("absent.onnx", "", &good),
    ];
    let events = all(&start(&folder, Source::Folder(from.path().into()), parts));
    let faults: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Failed { error, .. } => Some(error),
            _ => None,
        })
        .collect();
    assert!(
        matches!(
            faults[..],
            [ModelsError::Hash { .. }, ModelsError::NotInFolder { .. }]
        ),
        "{faults:?}"
    );
    assert_eq!(folder.read("good.onnx"), good);
    assert_eq!(folder.read("stockfish/Copying.txt"), b"license");
    assert!(!folder.path().join("bad.onnx").exists());
    // The source stays as it was.
    assert_eq!(std::fs::read_dir(from.path()).unwrap().count(), 3);
}

/// Makes a small disk image, so it needs macOS.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "makes and mounts a disk image"]
fn a_real_full_disk_stops_and_keeps_the_old_files() {
    let run = |arguments: &[&str]| {
        let result = std::process::Command::new("hdiutil")
            .args(arguments)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    };
    let folder = Folder::new("disk");
    let (image, mount) = (folder.path().join("a.dmg"), folder.path().join("mount"));
    let (image, mount) = (image.to_str().unwrap(), mount.to_str().unwrap());
    run(&[
        "create", "-size", "4m", "-fs", "HFS+", "-layout", "NONE", image,
    ]);
    run(&["attach", image, "-mountpoint", mount, "-nobrowse"]);
    let bytes = contents(8_000_000);
    let server = serve(vec![("a.onnx", bytes.clone())], vec![]);
    let part = model("a.onnx", &server.url, &bytes);
    let next = model("b.onnx", &server.url, &bytes);
    let transfer = Transfer::start(mount.into(), Source::Network, vec![part, next]);
    let events = all(&transfer);
    let absent = !Path::new(mount).join("a.onnx").exists();
    run(&["detach", mount]);
    assert!(fault(&events).starts_with("The disk is full. a.onnx needs"));
    assert!(absent);
    assert_eq!(server.ranges.lock().unwrap().len(), 1);
}

/// Reads the files of version 1 in `IMPERATOR_MODELS`, and writes nothing
/// there.
#[test]
#[ignore = "needs the Maia-3 files"]
fn the_real_models_have_the_expected_hashes() {
    let folder = imperator_models_folder();
    let models = crate::all().unwrap();
    let there: Vec<_> = models
        .iter()
        .filter(|part| part.kind == Kind::Model && folder.join(&part.name).is_file())
        .collect();
    assert!(!there.is_empty());
    for part in there {
        assert_eq!(
            place::correct(&folder, part, &|| false),
            Some(true),
            "{}",
            part.name
        );
    }
    assert!(place::ready(&folder));
}

/// Downloads the two parts that are necessary to play.
#[test]
#[ignore = "needs the network"]
fn the_real_addresses_give_the_expected_files() {
    let folder = Folder::new("real");
    let mut parts = crate::missing(folder.path()).unwrap();
    parts.retain(|part| part.necessary);
    let transfer = Transfer::start(folder.path().into(), Source::Network, parts);
    let limit = Instant::now() + Duration::from_secs(600);
    let mut last = None;
    while let Ok(event) = transfer.events().recv_deadline(limit) {
        last = Some(event);
    }
    assert!(
        matches!(last, Some(Event::Finished { complete: true })),
        "{last:?}"
    );
    assert!(place::ready(folder.path()));
    let name = format!("stockfish/stockfish{}", std::env::consts::EXE_SUFFIX);
    let mut child = std::process::Command::new(folder.path().join(name))
        .arg("uci")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut text = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    child.wait().unwrap();
    assert!(text.contains("Stockfish 19"), "{text}");
}

fn imperator_models_folder() -> PathBuf {
    match std::env::var_os("IMPERATOR_MODELS") {
        Some(folder) => folder.into(),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models"),
    }
}
