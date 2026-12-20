//! The thread that gets the parts.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossbeam_channel::{Receiver, unbounded};

use crate::parts::Part;
use crate::transfer::{Context, Limits, Stop, obtain};
use crate::{ModelsError, disk, place};

/// Where the parts come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Network,
    /// A folder with the downloaded files, for a computer with no network.
    Folder(PathBuf),
}

/// What a [`Transfer`] reports. `name` is [`Part::name`].
#[derive(Debug)]
pub enum Event {
    Progress {
        name: String,
        done: u64,
        total: u64,
        /// Bytes for each second, as a mean of the last three seconds.
        speed: u64,
    },
    /// The connection stopped. The transfer tries again without a request.
    Interrupted { name: String, problem: String },
    /// All bytes are there with the correct hash.
    Installing { name: String },
    /// The part is in its place.
    Done {
        name: String,
        /// True if a person can play now.
        ready: bool,
    },
    /// This part is not there. The transfer continues with the next one,
    /// except when the disk is full.
    Failed { name: String, error: ModelsError },
    /// The last event after [`Transfer::cancel`].
    Cancelled,
    /// The last event. `complete` is false if a part failed.
    Finished { complete: bool },
}

/// Gets some parts, one after the other, on its own thread.
///
/// A transfer that stops for any reason keeps the bytes that it has. A new
/// transfer from the network continues with them. To drop the value also
/// cancels the transfer.
pub struct Transfer {
    events: Receiver<Event>,
    cancelled: Arc<AtomicBool>,
}

impl Transfer {
    /// Starts to get `parts` into `folder`, in their order.
    pub fn start(folder: PathBuf, source: Source, parts: Vec<Part>) -> Transfer {
        Transfer::with_limits(folder, source, parts, Limits::default())
    }

    fn with_limits(folder: PathBuf, source: Source, parts: Vec<Part>, limits: Limits) -> Transfer {
        let (sender, events) = unbounded();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        std::thread::spawn(move || {
            // The receiver can be gone. Then the flag stops the thread.
            let send = |event| drop(sender.send(event));
            let context = Context {
                folder: &folder,
                source: &source,
                send: &send,
                cancelled: &|| flag.load(Ordering::Relaxed),
                limits,
            };
            send(run(&context, &parts));
        });
        Transfer { events, cancelled }
    }

    /// The channel closes after [`Event::Finished`] or [`Event::Cancelled`].
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    /// Asks the thread to stop, and returns immediately. If the network is
    /// silent, the thread can need 20 seconds. A new transfer to the same
    /// folder waits for it.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn run(context: &Context<'_>, parts: &[Part]) -> Event {
    let mut complete = true;
    let _lock = match lock(context) {
        Ok(lock) => lock,
        Err(Stop::Cancelled) => return Event::Cancelled,
        Err(Stop::Fault(error)) => {
            if let Some(part) = parts.first() {
                (context.send)(Event::Failed {
                    name: part.name.clone(),
                    error,
                });
            }
            return Event::Finished { complete: false };
        }
    };
    for part in parts {
        let name = part.name.clone();
        match obtain(context, part) {
            Ok(_) => (context.send)(Event::Done {
                name,
                ready: place::ready(context.folder),
            }),
            Err(Stop::Cancelled) => return Event::Cancelled,
            Err(Stop::Fault(error)) => {
                tracing::warn!(part = name, %error, "cannot get a part");
                complete = false;
                let full = matches!(error, ModelsError::DiskFull { .. });
                (context.send)(Event::Failed { name, error });
                if full {
                    break;
                }
            }
        }
    }
    Event::Finished { complete }
}

/// Waits until no other transfer writes to the folder, also one of a different
/// process. The system removes the lock when a process stops.
fn lock(context: &Context<'_>) -> Result<Option<File>, Stop> {
    let folder: &Path = context.folder;
    std::fs::create_dir_all(folder).map_err(disk::fault(folder))?;
    let path = folder.join(".lock");
    let file = File::create(&path).map_err(disk::fault(&path))?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) => {}
            // Some network disks have no locks.
            Err(std::fs::TryLockError::Error(_)) => return Ok(None),
        }
        if (context.cancelled)() {
            return Err(Stop::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests;
