//! Gets a file that changes from time to time, so that nobody knows its hash.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, Write};
use std::path::Path;
use std::time::Duration;

use crate::transfer::{agent, first_byte, host};
use crate::{ModelsError, disk};

/// The number of tries with no new byte before the download stops.
const TRIES: u32 = 4;
const SILENCE: Duration = Duration::from_secs(20);

/// Downloads `url` to `path`. `progress` gets the bytes that are there and the
/// size of the file, and it returns false to stop. The result is false if it
/// did this.
///
/// The file gets its name only when it is complete. After a lost connection,
/// the download continues only if the server still has the same file.
pub fn fetch(
    url: &str,
    path: &Path,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<bool, ModelsError> {
    fetch_with(url, path, progress, Duration::from_secs(1))
}

fn fetch_with(
    url: &str,
    path: &Path,
    progress: &mut dyn FnMut(u64, u64) -> bool,
    mut pause: Duration,
) -> Result<bool, ModelsError> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(disk::fault(folder))?;
    }
    let partial = disk::with_suffix(path, ".partial");
    let mut output = File::create(&partial).map_err(disk::fault(&partial))?;
    let agent = agent(url.starts_with("https:"), SILENCE);
    let mut state = State::default();
    let mut tries = 0;
    let done = loop {
        let before = state.done;
        match state.request(&agent, url, &partial, &mut output, progress) {
            Ok(done) => break done,
            Err(error) => {
                tries = if state.done > before { 1 } else { tries + 1 };
                let again = matches!(error, ModelsError::Network { .. })
                    || matches!(error, ModelsError::Status { status, .. }
                        if status >= 500 || status == 408 || status == 429);
                if !again || tries >= TRIES {
                    drop(output);
                    let _ = std::fs::remove_file(&partial);
                    return Err(error);
                }
                std::thread::sleep(pause);
                pause *= 2;
            }
        }
    };
    if done {
        output.sync_all().map_err(disk::fault(&partial))?;
        drop(output);
        std::fs::rename(&partial, path).map_err(disk::fault(path))?;
    } else {
        drop(output);
        let _ = std::fs::remove_file(&partial);
    }
    Ok(done)
}

#[derive(Default)]
struct State {
    done: u64,
    /// The name of this version of the file on the server.
    tag: Option<String>,
}

impl State {
    fn request(
        &mut self,
        agent: &ureq::Agent,
        url: &str,
        partial: &Path,
        output: &mut File,
        progress: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<bool, ModelsError> {
        let host = host(url);
        let name = url.rsplit('/').next().unwrap_or(url).to_string();
        let lost = |problem: String| ModelsError::Network {
            host: host.clone(),
            problem,
        };
        let mut request = agent.get(url);
        if let Some(tag) = self.tag.as_ref().filter(|_| self.done > 0) {
            request = request
                .header("Range", format!("bytes={}-", self.done))
                .header("If-Range", tag);
        }
        let response = request.call().map_err(|error| lost(error.to_string()))?;
        let status = response.status().as_u16();
        let header = |name: &str| {
            let value = response.headers().get(name)?;
            value.to_str().ok().map(str::to_string)
        };
        let same = status == 206
            && header("content-range").and_then(|range| first_byte(&range)) == Some(self.done);
        if status != 200 && !same {
            return Err(ModelsError::Status { host, name, status });
        }
        if !same {
            output
                .set_len(0)
                .and_then(|()| output.rewind())
                .map_err(disk::fault(partial))?;
            self.done = 0;
            // A weak tag does not promise equal bytes.
            self.tag = header("etag").filter(|tag| !tag.starts_with("W/"));
        }
        let rest = header("content-length").and_then(|size| size.parse::<u64>().ok());
        let total = rest.map_or(0, |rest| self.done + rest);
        let mut body = response.into_body();
        let mut body = body.as_reader();
        let mut block = vec![0; disk::BLOCK];
        loop {
            if !progress(self.done, total) {
                return Ok(false);
            }
            let count = match body.read(&mut block) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(lost(error.to_string())),
            };
            output.write_all(&block[..count]).map_err(|error| {
                let needed = total.saturating_sub(self.done);
                disk::write_fault(partial, &name, needed, error)
            })?;
            self.done += count as u64;
        }
        if self.done < total {
            return Err(lost("the connection closed too early".into()));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use super::*;
    use crate::testing::Folder;

    /// A server that gives each text to one request, and the requests.
    fn server(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let lines = lines
                    .map(Result::unwrap)
                    .take_while(|line| !line.is_empty());
                asked.push(lines.collect::<Vec<_>>().join("\n").to_lowercase());
                stream.write_all(answer.as_bytes()).unwrap();
            }
            asked
        });
        (url, thread)
    }

    fn answer(head: &str, size: usize, body: &str) -> String {
        format!("HTTP/1.1 {head}\r\nConnection: close\r\nContent-Length: {size}\r\n\r\n{body}")
    }

    #[test]
    fn a_lost_connection_continues_with_the_same_file() {
        let folder = Folder::new("fetch");
        let path = folder.path().join("file");
        let (url, server) = server(vec![
            answer("200 OK\r\nETag: \"one\"", 10, "01234"),
            answer(
                "206 Partial Content\r\nContent-Range: bytes 5-9/10",
                5,
                "56789",
            ),
        ]);
        let mut last = (0, 0);
        let mut progress = |done, total| {
            last = (done, total);
            true
        };
        assert!(fetch_with(&url, &path, &mut progress, Duration::ZERO).unwrap());
        assert_eq!(folder.read("file"), b"0123456789");
        assert_eq!(last, (10, 10));
        let asked = server.join().unwrap();
        assert!(asked[1].contains("range: bytes=5-"));
        assert!(asked[1].contains("if-range: \"one\""));
    }

    #[test]
    fn a_new_file_on_the_server_starts_again() {
        let folder = Folder::new("fetch-new");
        let path = folder.path().join("file");
        let (url, server) = server(vec![
            answer("200 OK\r\nETag: \"one\"", 10, "01234"),
            answer("200 OK\r\nETag: \"two\"", 3, "abc"),
        ]);
        assert!(fetch_with(&url, &path, &mut |_, _| true, Duration::ZERO).unwrap());
        assert_eq!(folder.read("file"), b"abc");
        server.join().unwrap();
    }

    #[test]
    fn a_stop_or_a_refusal_leaves_no_file() {
        let folder = Folder::new("fetch-stop");
        let path = folder.path().join("file");
        let (url, server) = server(vec![
            answer("200 OK", 10, "0123456789"),
            answer("404 Not Found", 0, ""),
        ]);
        assert!(!fetch_with(&url, &path, &mut |done, _| done == 0, Duration::ZERO).unwrap());
        let error = fetch_with(&url, &path, &mut |_, _| true, Duration::ZERO);
        assert!(matches!(
            error,
            Err(ModelsError::Status { status: 404, .. })
        ));
        server.join().unwrap();
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
