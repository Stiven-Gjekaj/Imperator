//! Gets one part and puts it into its place.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::parts::{Kind, Part};
use crate::worker::{Event, Source};
use crate::{ModelsError, archive, disk, place};

/// The number of tries with no new byte before the download stops.
const TRIES: u32 = 4;
const REPORT: Duration = Duration::from_millis(100);

/// Why a transfer is not complete.
#[derive(Debug)]
pub enum Stop {
    Cancelled,
    Fault(ModelsError),
}

impl From<ModelsError> for Stop {
    fn from(error: ModelsError) -> Stop {
        Stop::Fault(error)
    }
}

/// What each transfer of a worker shares.
pub struct Context<'a> {
    pub folder: &'a Path,
    pub source: &'a Source,
    pub send: &'a dyn Fn(Event),
    pub cancelled: &'a dyn Fn() -> bool,
    pub limits: Limits,
}

#[derive(Clone, Copy)]
pub struct Limits {
    /// The first pause after a lost connection. Each pause is two times
    /// longer than the one before it.
    pub pause: Duration,
    /// A server that sends nothing for this time has a fault.
    pub silence: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            pause: Duration::from_secs(1),
            silence: Duration::from_secs(20),
        }
    }
}

/// Gets a part. It returns false if the correct part was there.
pub fn obtain(context: &Context<'_>, part: &Part) -> Result<bool, Stop> {
    let stop = context.cancelled;
    match place::correct(context.folder, part, stop) {
        None => return Err(Stop::Cancelled),
        Some(true) => return Ok(false),
        Some(false) => {}
    }
    let partial = place::partial(context.folder, part);
    let parent = partial.parent().unwrap_or(context.folder);
    std::fs::create_dir_all(parent).map_err(disk::fault(parent))?;
    let mut resumed = place::state(context.folder, part) != place::State::Absent
        && matches!(context.source, Source::Network);
    loop {
        if !resumed {
            remove(&partial)?;
        }
        let sha256 = match context.source {
            Source::Network => download(context, part, &partial)?,
            Source::Folder(folder) => copy(context, part, folder, &partial)?,
        };
        if sha256 == part.sha256 {
            break;
        }
        remove(&partial)?;
        // The old half of the file can be the fault. Try one time without it.
        if !std::mem::take(&mut resumed) {
            return Err(Stop::Fault(ModelsError::Hash {
                name: part.name.clone(),
            }));
        }
    }
    if stop() {
        return Err(Stop::Cancelled);
    }
    (context.send)(Event::Installing {
        name: part.name.clone(),
    });
    install(context.folder, part, &partial)?;
    Ok(true)
}

fn remove(path: &Path) -> Result<(), ModelsError> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(disk::fault(path)(error)),
        _ => Ok(()),
    }
}

/// Puts a file with a correct hash into its place.
fn install(folder: &Path, part: &Part, partial: &Path) -> Result<(), ModelsError> {
    let target = place::target(folder, part);
    let Kind::Program {
        program, license, ..
    } = &part.kind
    else {
        return std::fs::rename(partial, &target).map_err(disk::fault(&target));
    };
    let text = Path::new(license).file_name().unwrap_or_default();
    let stamp = place::stamp(folder, part);
    // The stamp tells that the program is complete, so it is the last file.
    remove(&stamp)?;
    archive::extract(
        partial,
        &part.name,
        license,
        &target.with_file_name(text),
        false,
    )?;
    archive::extract(partial, &part.name, program, &target, true)?;
    disk::replace(&stamp, |file| {
        let size = part.sha256.len() as u64;
        file.write_all(part.sha256.as_bytes())
            .map_err(|error| disk::write_fault(&stamp, &part.name, size, error))
    })?;
    remove(partial)
}

/// Copies a part from a folder of the person and gives its hash.
fn copy(context: &Context<'_>, part: &Part, folder: &Path, partial: &Path) -> Result<String, Stop> {
    // The folder `models` has the archive of a program in a folder of it.
    let source = [folder.to_path_buf(), folder.join("stockfish")]
        .map(|folder| folder.join(&part.name))
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| ModelsError::NotInFolder {
            folder: folder.into(),
            name: part.name.clone(),
        })?;
    let mut input = File::open(&source).map_err(disk::fault(&source))?;
    let mut output = File::create(partial).map_err(disk::fault(partial))?;
    let mut sink = Sink::new(context, part, 0, Sha256::new());
    sink.fill(&mut input, &mut output, partial)?
        .map_err(|error| disk::fault(&source)(error))?;
    output.sync_all().map_err(disk::fault(partial))?;
    Ok(disk::text(sink.hasher))
}

/// Downloads the rest of a part and gives the hash of the full file.
fn download(context: &Context<'_>, part: &Part, partial: &Path) -> Result<String, Stop> {
    let mut output = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(partial)
        .map_err(disk::fault(partial))?;
    let mut hasher = Sha256::new();
    if !disk::hash(&output, &mut hasher, context.cancelled).map_err(disk::fault(partial))? {
        return Err(Stop::Cancelled);
    }
    let done = output.stream_position().map_err(disk::fault(partial))?;
    let mut sink = Sink::new(context, part, done, hasher);
    let agent = agent(part.url.starts_with("https:"), context.limits.silence);
    let mut tries = 0;
    let mut pause = context.limits.pause;
    while sink.done < part.size {
        let before = sink.done;
        match request(&agent, part, &mut sink, &mut output, partial)? {
            Ok(()) => break,
            Err(error) => {
                if sink.done > before {
                    tries = 0;
                    pause = context.limits.pause;
                }
                tries += 1;
                let again = !matches!(error, ModelsError::Status { status, .. }
                    if status < 500 && status != 408 && status != 429);
                if !again || tries >= TRIES {
                    return Err(error.into());
                }
                tracing::warn!(part = part.name, %error, "the download stopped for a moment");
                (context.send)(Event::Interrupted {
                    name: part.name.clone(),
                    problem: error.to_string(),
                });
                wait(pause, context.cancelled)?;
                pause *= 2;
            }
        }
    }
    output.sync_all().map_err(disk::fault(partial))?;
    Ok(disk::text(sink.hasher))
}

fn wait(pause: Duration, cancelled: &dyn Fn() -> bool) -> Result<(), Stop> {
    let end = Instant::now() + pause;
    while Instant::now() < end {
        if cancelled() {
            return Err(Stop::Cancelled);
        }
        std::thread::sleep(pause.min(Duration::from_millis(50)));
    }
    Ok(())
}

/// `secure` refuses a redirect to an address with no encryption.
pub fn agent(secure: bool, silence: Duration) -> Agent {
    Agent::config_builder()
        .https_only(secure)
        .http_status_as_error(false)
        .user_agent("imperator")
        .timeout_connect(Some(silence))
        .timeout_per_read(Some(silence))
        .build()
        .new_agent()
}

/// Sends one request. The outer error stops the transfer. After the inner
/// error, a new request can continue.
fn request(
    agent: &Agent,
    part: &Part,
    sink: &mut Sink<'_>,
    output: &mut File,
    partial: &Path,
) -> Result<Result<(), ModelsError>, Stop> {
    let host = host(&part.url);
    let lost = |problem: String| ModelsError::Network {
        host: host.clone(),
        problem,
    };
    let mut request = agent.get(&part.url);
    if sink.done > 0 {
        request = request.header("Range", format!("bytes={}-", sink.done));
    }
    let response = match request.call() {
        Ok(response) => response,
        Err(error) => return Ok(Err(lost(error.to_string()))),
    };
    let status = response.status().as_u16();
    let first = response
        .headers()
        .get("content-range")
        .and_then(|value| value.to_str().ok())
        .and_then(first_byte);
    match status {
        206 if first == Some(sink.done) => {}
        // The server does not continue a file, or the half file is too long.
        200 | 206 | 416 => {
            output
                .set_len(0)
                .and_then(|()| output.seek(SeekFrom::Start(0)))
                .map_err(disk::fault(partial))?;
            sink.restart();
            if status != 200 {
                let problem = "the server did not send the requested part of the file";
                return Ok(Err(lost(problem.into())));
            }
        }
        _ => {
            return Ok(Err(ModelsError::Status {
                host,
                name: part.name.clone(),
                status,
            }));
        }
    }
    let mut body = response.into_body();
    if let Err(error) = sink.fill(&mut body.as_reader(), output, partial)? {
        return Ok(Err(lost(error.to_string())));
    }
    if sink.done < part.size {
        return Ok(Err(lost("the connection closed too early".into())));
    }
    Ok(Ok(()))
}

/// The first byte in a header such as `bytes 100-199/200`.
pub fn first_byte(header: &str) -> Option<u64> {
    let (first, _) = header.strip_prefix("bytes ")?.split_once('-')?;
    first.trim().parse().ok()
}

pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest).into()
}

/// Takes bytes, and reports the progress and the speed.
struct Sink<'a> {
    context: &'a Context<'a>,
    part: &'a Part,
    hasher: Sha256,
    done: u64,
    /// The time and the bytes of some moments of the last seconds.
    moments: VecDeque<(Instant, u64)>,
}

impl<'a> Sink<'a> {
    fn new(context: &'a Context<'a>, part: &'a Part, done: u64, hasher: Sha256) -> Sink<'a> {
        let sink = Sink {
            context,
            part,
            hasher,
            done,
            moments: [(Instant::now(), done)].into(),
        };
        sink.report();
        sink
    }

    fn restart(&mut self) {
        self.hasher = Sha256::new();
        self.done = 0;
        self.moments = [(Instant::now(), 0)].into();
    }

    /// Copies the input up to the size of the part. One more byte makes the
    /// hash wrong. The inner error is a fault of the input.
    fn fill(
        &mut self,
        input: &mut dyn Read,
        output: &mut dyn Write,
        path: &Path,
    ) -> Result<std::io::Result<()>, Stop> {
        let mut block = vec![0; disk::BLOCK];
        loop {
            if (self.context.cancelled)() {
                return Err(Stop::Cancelled);
            }
            let count = match input.read(&mut block) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Ok(Err(error)),
            };
            let needed = self.part.size.saturating_sub(self.done);
            output
                .write_all(&block[..count])
                .map_err(|error| disk::write_fault(path, &self.part.name, needed, error))?;
            self.hasher.update(&block[..count]);
            self.done += count as u64;
            let last = self.moments.back().map(|(time, _)| time.elapsed());
            if self.moments.len() == 1 || last.is_none_or(|time| time >= REPORT) {
                self.moments.push_back((Instant::now(), self.done));
                // This keeps the last three seconds.
                if self.moments.len() > 30 {
                    self.moments.pop_front();
                }
                self.report();
            }
            if self.done > self.part.size {
                break;
            }
        }
        self.report();
        Ok(Ok(()))
    }

    fn report(&self) {
        let speed = match (self.moments.front(), self.moments.back()) {
            (Some((start, first)), Some((end, last))) if end > start => {
                let seconds = end.duration_since(*start).as_secs_f64();
                ((last - first) as f64 / seconds) as u64
            }
            _ => 0,
        };
        (self.context.send)(Event::Progress {
            name: self.part.name.clone(),
            done: self.done.min(self.part.size),
            total: self.part.size,
            speed,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, model};

    /// A disk with space for some bytes.
    struct Disk(usize);

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                return Err(ErrorKind::StorageFull.into());
            }
            let count = bytes.len().min(self.0);
            self.0 -= count;
            Ok(count)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_full_disk_gives_a_clear_error() {
        let folder = Folder::new("full");
        let context = Context {
            folder: folder.path(),
            source: &Source::Network,
            send: &|_| {},
            cancelled: &|| false,
            limits: Limits::default(),
        };
        let part = model("model.onnx", "", &[7; 1000]);
        let mut sink = Sink::new(&context, &part, 0, Sha256::new());
        let result = sink.fill(&mut &[7; 1000][..], &mut Disk(400), folder.path());
        let Err(Stop::Fault(error)) = result else {
            panic!("the disk is full");
        };
        assert_eq!(
            error.to_string(),
            "The disk is full. model.onnx needs 1000 more bytes."
        );
    }

    #[test]
    fn reads_the_first_byte_of_a_range() {
        assert_eq!(first_byte("bytes 100-199/200"), Some(100));
        assert_eq!(first_byte("bytes */200"), None);
        assert_eq!(first_byte("nonsense"), None);
    }
}
