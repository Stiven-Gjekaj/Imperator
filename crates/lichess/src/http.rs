//! The requests. The async runtime does not leave this crate.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, RETRY_AFTER};
use reqwest::{Method, RequestBuilder, Response, StatusCode, Url, redirect};
use serde::de::DeserializeOwned;

use crate::{LichessError, Token};

/// The longest answer that is not a stream.
const ANSWER_LIMIT: usize = 4 << 20;
/// The longest line of a stream.
const LINE_LIMIT: usize = 1 << 20;

/// The times that the rules of Lichess give. Tests make them short.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pace {
    /// The pause after the answer 429.
    pub pause: Duration,
    /// The first and the longest delay before a new connection.
    pub delay: (Duration, Duration),
    /// A stream gives an empty line each 7 seconds. After this silence the
    /// connection is lost.
    pub silence: Duration,
    /// The time for an answer to a challenge, or for the end of a game.
    pub answer: Duration,
}

const PACE: Pace = Pace {
    pause: Duration::from_secs(65),
    delay: (Duration::from_secs(1), Duration::from_secs(60)),
    silence: Duration::from_secs(20),
    answer: Duration::from_secs(30),
};

/// Lichess, or a server on this computer for a test.
///
/// All copies of one value share the rules for the number of requests. Make
/// one value and copy it.
#[derive(Clone, Debug)]
pub struct Site {
    base: Url,
    pub(crate) pace: Pace,
    gate: Arc<Gate>,
}

#[derive(Debug, Default)]
struct Gate {
    /// Lichess permits one request at a time.
    one: tokio::sync::Mutex<()>,
    closed_until: Mutex<Option<Instant>>,
}

impl Default for Site {
    fn default() -> Site {
        Site::with("https://lichess.org/")
    }
}

impl Site {
    /// A server on this computer, for a test.
    pub fn local(port: u16) -> Site {
        Site::with(&format!("http://127.0.0.1:{port}/"))
    }

    fn with(base: &str) -> Site {
        Site {
            base: base.parse().expect("the two addresses are valid"),
            pace: PACE,
            gate: Arc::default(),
        }
    }

    fn pause_left(&self) -> Option<Duration> {
        let until = *self.gate.closed_until.lock().expect("no thread stops here");
        until?
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
    }

    fn close(&self, time: Duration) {
        let mut until = self.gate.closed_until.lock().expect("no thread stops here");
        *until = (*until).max(Some(Instant::now() + time));
    }
}

/// Runs async work to its end in this thread.
pub(crate) fn block<T>(
    work: impl Future<Output = Result<T, LichessError>>,
) -> Result<T, LichessError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(LichessError::Thread)?
        .block_on(work)
}

/// The client of one runtime.
#[derive(Clone, Debug)]
pub(crate) struct Http {
    pub site: Site,
    token: Option<Token>,
    client: reqwest::Client,
}

impl Http {
    pub fn new(site: &Site, token: Option<&Token>) -> Result<Http, LichessError> {
        let client = reqwest::Client::builder()
            .user_agent("imperator")
            // A new address must not receive the token.
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(site.pace.silence)
            .build()
            .map_err(|error| network(&error))?;
        Ok(Http {
            site: site.clone(),
            token: token.cloned(),
            client,
        })
    }

    /// The parts of the path are words of this crate, or identifiers that it
    /// looked at.
    fn url(&self, path: &str) -> Result<Url, LichessError> {
        let url = self.site.base.join(path);
        url.map_err(|_| LichessError::Settings("an address is not valid"))
    }

    pub fn request(&self, method: Method, path: &str) -> Result<RequestBuilder, LichessError> {
        let request = self.client.request(method, self.url(path)?);
        Ok(match &self.token {
            Some(token) => request.bearer_auth(token.secret()),
            None => request,
        })
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, LichessError> {
        let text = self.text(self.request(Method::GET, path)?).await?;
        answer(&text)
    }

    /// Sends a form. Most requests that change something have an empty one.
    pub async fn post(&self, path: &str, form: &[(&str, String)]) -> Result<String, LichessError> {
        let mut request = self.request(Method::POST, path)?;
        request = if form.is_empty() {
            request.header(reqwest::header::CONTENT_LENGTH, 0)
        } else {
            request.form(form)
        };
        self.text(request).await
    }

    /// Sends a request and reads all of the answer.
    pub async fn text(&self, request: RequestBuilder) -> Result<String, LichessError> {
        let _one = self.site.gate.one.lock().await;
        let mut response = self.send(request).await?;
        let bytes = read(&mut response, ANSWER_LIMIT).await?;
        String::from_utf8(bytes).map_err(|_| LichessError::Answer)
    }

    /// Opens a stream. Other requests can go out while the stream is open.
    pub async fn stream(&self, path: &str, accept: &str) -> Result<Lines, LichessError> {
        let _one = self.site.gate.one.lock().await;
        let request = self.request(Method::GET, path)?.header(ACCEPT, accept);
        Ok(Lines {
            response: self.send(request).await?,
            buffer: Vec::new(),
            complete: false,
        })
    }

    async fn send(&self, request: RequestBuilder) -> Result<Response, LichessError> {
        if let Some(left) = self.site.pause_left() {
            return Err(LichessError::TooMany(left));
        }
        let mut response = request.send().await.map_err(|error| network(&error))?;
        let status = response.status();
        tracing::debug!(%status, path = response.url().path(), "answer");
        match status {
            status if status.is_success() => Ok(response),
            StatusCode::TOO_MANY_REQUESTS => {
                let asked = response.headers().get(RETRY_AFTER);
                let asked = asked.and_then(|value| value.to_str().ok()?.parse().ok());
                // An absurd number must not stop the program for days.
                let asked = Duration::from_secs(asked.unwrap_or(0).min(3600));
                let pause = asked.max(self.site.pace.pause);
                self.site.close(pause);
                Err(LichessError::TooMany(pause))
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(LichessError::Refused),
            StatusCode::NOT_FOUND => Err(LichessError::NotFound),
            status if status.is_client_error() => {
                let body = read(&mut response, ANSWER_LIMIT).await?;
                Err(self.said(&body))
            }
            _ => Err(LichessError::Network("the server has a fault")),
        }
    }

    fn said(&self, body: &[u8]) -> LichessError {
        #[derive(serde::Deserialize)]
        struct Said {
            error: serde_json::Value,
        }
        let Ok(said) = serde_json::from_slice::<Said>(body) else {
            return LichessError::Answer;
        };
        let mut text = match said.error {
            serde_json::Value::String(text) => text,
            other => other.to_string(),
        };
        if let Some(token) = &self.token {
            text = text.replace(token.secret(), "(token)");
        }
        LichessError::Said(clean(&text, 200))
    }
}

/// A text of the network that is safe to show.
pub(crate) fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

/// The parser can put a part of the answer into its error. That error stays
/// here.
pub(crate) fn answer<T: DeserializeOwned>(text: &str) -> Result<T, LichessError> {
    serde_json::from_str(text).map_err(|_| LichessError::Answer)
}

fn network(error: &reqwest::Error) -> LichessError {
    LichessError::Network(if error.is_timeout() {
        "there is no answer"
    } else if error.is_connect() {
        "there is no connection"
    } else {
        "the connection stopped"
    })
}

async fn read(response: &mut Response, limit: usize) -> Result<Vec<u8>, LichessError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| network(&error))? {
        if bytes.len() + chunk.len() > limit {
            return Err(LichessError::Answer);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// The lines of an answer that has no end.
pub(crate) struct Lines {
    response: Response,
    buffer: Vec<u8>,
    complete: bool,
}

impl Lines {
    /// The next line with no line end. An empty line shows that the
    /// connection operates.
    pub async fn next(&mut self) -> Result<Option<String>, LichessError> {
        let mut from = 0;
        loop {
            if let Some(end) = self.buffer[from..].iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.buffer.drain(..=from + end).collect();
                line.pop();
                line.pop_if(|last| *last == b'\r');
                return text(line).map(Some);
            }
            if self.complete {
                let rest = std::mem::take(&mut self.buffer);
                return match rest.is_empty() {
                    true => Ok(None),
                    false => text(rest).map(Some),
                };
            }
            from = self.buffer.len();
            if from > LINE_LIMIT {
                return Err(LichessError::Answer);
            }
            match self.response.chunk().await {
                Ok(Some(chunk)) => self.buffer.extend_from_slice(&chunk),
                Ok(None) => self.complete = true,
                Err(error) => return Err(network(&error)),
            }
        }
    }
}

fn text(line: Vec<u8>) -> Result<String, LichessError> {
    String::from_utf8(line).map_err(|_| LichessError::Answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Reply, Server, token};

    fn get(server: &Server, path: &str) -> Result<String, LichessError> {
        block(async {
            let http = Http::new(&server.site, Some(&token()))?;
            http.text(http.request(Method::GET, path)?).await
        })
    }

    #[test]
    fn waits_after_too_many_requests() {
        let server = Server::start(|request| match request.path.as_str() {
            "/busy" => Reply::status(429, "{}"),
            _ => Reply::ok(),
        });
        assert!(get(&server, "ok").is_ok());
        assert!(matches!(
            get(&server, "busy"),
            Err(LichessError::TooMany(_))
        ));
        // No request goes out during the pause.
        assert!(matches!(get(&server, "ok"), Err(LichessError::TooMany(_))));
        assert_eq!(server.paths(), ["GET /ok", "GET /busy"]);
        std::thread::sleep(server.site.pace.pause);
        assert!(get(&server, "ok").is_ok());
        assert!(PACE.pause >= Duration::from_secs(60));
    }

    #[test]
    fn an_error_text_has_no_token() {
        let server = Server::start(|request| {
            let text = format!(
                "{{\"error\":\"bad \\u0007{}\"}}",
                request.header("authorization")
            );
            Reply::status(400, &text)
        });
        let error = get(&server, "x").unwrap_err();
        assert_eq!(error.to_string(), "Lichess says: bad Bearer (token)");
        assert!(!format!("{error:?}").contains(token().secret()));
        let http = Http::new(&server.site, Some(&token())).unwrap();
        assert!(!format!("{http:?}").contains(token().secret()));
    }

    #[test]
    fn a_redirect_does_not_receive_the_token() {
        let other = Server::start(|_| Reply::ok());
        let address = format!("{}stolen", other.site.base);
        let server = Server::start(move |_| Reply::redirect(&address));
        assert!(get(&server, "x").is_err());
        assert!(other.paths().is_empty());
    }

    #[test]
    fn says_that_there_is_no_server() {
        let port = {
            let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            free.local_addr().unwrap().port()
        };
        let result = block(async { Http::new(&Site::local(port), None)?.get::<u8>("x").await });
        assert!(matches!(result, Err(LichessError::Network(_))));
    }

    #[test]
    fn reads_the_lines_of_a_stream() {
        let server = Server::start(|_| Reply::lines(&["one", "", "two\r\nthr"], &["ee"]));
        let lines = block(async {
            let http = Http::new(&server.site, None)?;
            let mut stream = http.stream("x", "*/*").await?;
            let mut lines = Vec::new();
            while let Some(line) = stream.next().await? {
                lines.push(line);
            }
            Ok(lines)
        });
        assert_eq!(lines.unwrap(), ["one", "", "two", "thr", "ee"]);
    }

    #[test]
    fn a_silent_stream_is_lost() {
        let server = Server::start(|_| Reply::silent("one\n"));
        let result = block(async {
            let http = Http::new(&server.site, None)?;
            let mut stream = http.stream("x", "*/*").await?;
            assert_eq!(stream.next().await?.unwrap(), "one");
            stream.next().await
        });
        assert!(matches!(result, Err(LichessError::Network(_))));
    }
}
