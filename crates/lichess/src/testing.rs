//! A small server on this computer that plays the part of Lichess.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::http::Pace;
use crate::{Site, Token};

pub(crate) fn token() -> Token {
    Token::new("lip_OnlyForATest").unwrap()
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub method: String,
    pub path: String,
    headers: HashMap<String, String>,
    pub body: String,
}

impl Request {
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }
}

pub(crate) enum Reply {
    Whole(u16, String, String),
    /// The parts of a stream. It ends when the sender is gone.
    Stream(mpsc::Receiver<String>),
    /// The same, with an empty line when there is nothing to say.
    Alive(mpsc::Receiver<String>),
}

impl Reply {
    pub fn ok() -> Reply {
        Reply::status(200, "{\"ok\":true}")
    }

    pub fn json(body: &str) -> Reply {
        Reply::status(200, body)
    }

    pub fn status(status: u16, body: &str) -> Reply {
        Reply::Whole(status, String::new(), body.to_string())
    }

    pub fn redirect(to: &str) -> Reply {
        Reply::Whole(307, format!("Location: {to}\r\n"), String::new())
    }

    /// Lines, and then the last parts.
    pub fn lines(lines: &[&str], rest: &[&str]) -> Reply {
        let (sender, parts) = mpsc::channel();
        for line in lines {
            sender.send(format!("{line}\n")).unwrap();
        }
        for part in rest {
            sender.send(part.to_string()).unwrap();
        }
        Reply::Stream(parts)
    }

    /// One part, and then nothing.
    pub fn silent(part: &str) -> Reply {
        let (sender, parts) = mpsc::channel();
        sender.send(part.to_string()).unwrap();
        std::mem::forget(sender);
        Reply::Stream(parts)
    }
}

pub(crate) struct Server {
    pub site: Site,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl Server {
    pub fn start(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut site = Site::local(listener.local_addr().unwrap().port());
        site.pace = Pace {
            pause: Duration::from_millis(400),
            delay: (Duration::from_millis(20), Duration::from_millis(80)),
            silence: Duration::from_millis(600),
            answer: Duration::from_millis(400),
        };
        let seen: Arc<Mutex<Vec<Request>>> = Arc::default();
        let log = seen.clone();
        let answer = Arc::new(answer);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, answer) = (log.clone(), answer.clone());
                std::thread::spawn(move || {
                    if let Some(request) = read(&stream) {
                        log.lock().unwrap().push(request.clone());
                        // The program can close the connection first.
                        let _ = write(stream, answer(&request));
                    }
                });
            }
        });
        Server { site, seen }
    }

    pub fn seen(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }

    /// The requests, for example `GET /api/account`.
    pub fn paths(&self) -> Vec<String> {
        let seen = self.seen();
        let line = |r: &Request| format!("{} {}", r.method, r.path);
        seen.iter().map(line).collect()
    }
}

fn read(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut words = first.split_whitespace();
    let (method, path) = (words.next()?.to_string(), words.next()?.to_string());
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        headers.insert(name.to_lowercase(), value.to_string());
    }
    let length = headers
        .get("content-length")
        .map_or(0, |n| n.parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let body = String::from_utf8(body).ok()?;
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

fn write(mut stream: TcpStream, reply: Reply) -> std::io::Result<()> {
    match reply {
        Reply::Whole(status, headers, body) => write!(
            stream,
            "HTTP/1.1 {status} X\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
        Reply::Stream(parts) => {
            write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")?;
            for part in parts {
                stream.write_all(part.as_bytes())?;
            }
            Ok(())
        }
        Reply::Alive(parts) => {
            write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")?;
            loop {
                let part = match parts.recv_timeout(Duration::from_millis(100)) {
                    Ok(part) => part,
                    Err(mpsc::RecvTimeoutError::Timeout) => "\n".to_string(),
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                };
                stream.write_all(part.as_bytes())?;
            }
        }
    }
}
