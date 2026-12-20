//! The thread that has the library. The window never waits for it.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;

use crossbeam_channel::{Sender, unbounded};
use imperator_library::{Library, LibraryError};

use crate::app::{App, later};

type Job = Box<dyn FnOnce(&mut Library) + Send>;

#[derive(Clone)]
pub struct Store {
    jobs: Sender<Job>,
}

impl Store {
    /// Opens the library. If its file has a fault, the program continues with
    /// an empty library that the disk does not keep, and it tells the person.
    pub fn open(path: PathBuf) -> Store {
        let (jobs, list) = unbounded::<Job>();
        thread::Builder::new()
            .name("library".to_string())
            .spawn(move || {
                let mut library = match start(&path) {
                    Ok(library) => library,
                    Err(error) => {
                        let text = error.to_string();
                        later(move |app| app.no_library(&text));
                        Library::in_memory().expect("the memory has space")
                    }
                };
                for job in list {
                    job(&mut library);
                }
            })
            .expect("the system starts a thread");
        Store { jobs }
    }

    /// Does a work with the library and gives the answer to the window. An
    /// error shows as a message.
    pub fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Library) -> Result<T, LibraryError> + Send + 'static,
        done: impl FnOnce(&Rc<App>, T) + Send + 'static,
    ) {
        let job: Job = Box::new(move |library| match work(library) {
            Ok(answer) => later(move |app| done(app, answer)),
            Err(error) => {
                let text = error.to_string();
                later(move |app| app.toast(text));
            }
        });
        let _ = self.jobs.send(job);
    }

    /// Does a work that has no answer.
    pub fn tell(
        &self,
        work: impl FnOnce(&mut Library) -> Result<(), LibraryError> + Send + 'static,
    ) {
        self.ask(work, |_, ()| {});
    }

    /// Waits for all works. The program calls this before it stops.
    pub fn finish(&self) {
        let (reply, done) = unbounded();
        let tell: Job = Box::new(move |_| {
            let _ = reply.send(());
        });
        if self.jobs.send(tell).is_ok() {
            let _ = done.recv();
        }
    }
}

fn start(path: &Path) -> Result<Library, LibraryError> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|problem| LibraryError::File {
            path: folder.to_path_buf(),
            problem,
        })?;
    }
    Library::open(path)
}
