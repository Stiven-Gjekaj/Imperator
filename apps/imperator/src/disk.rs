//! Writes the files of the person on a thread, so that the window never
//! waits for the disk.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;

use crossbeam_channel::{Sender, unbounded};

type Reply = Box<dyn FnOnce(Result<(), String>) + Send>;

enum Order {
    Write(PathBuf, Vec<u8>),
    /// A file that the person asked for. The answer tells about a problem.
    Save(PathBuf, Vec<u8>, Reply),
    Remove(PathBuf),
    /// Answers when each order before it is complete.
    Tell(Sender<()>),
}

#[derive(Clone)]
pub struct Disk {
    orders: Sender<Order>,
}

impl Disk {
    pub fn start() -> Disk {
        let (orders, list) = unbounded();
        thread::Builder::new()
            .name("disk".to_string())
            .spawn(move || {
                for order in list {
                    let done = match order {
                        Order::Write(path, data) => write(&path, &data),
                        Order::Save(path, data, reply) => {
                            reply(write(&path, &data).map_err(|error| error.to_string()));
                            Ok(())
                        }
                        Order::Remove(path) => remove(&path),
                        Order::Tell(reply) => {
                            let _ = reply.send(());
                            Ok(())
                        }
                    };
                    if let Err(error) = done {
                        crate::log::say(format!("the disk refuses a file: {error}"));
                    }
                }
            })
            .expect("the system starts a thread");
        Disk { orders }
    }

    pub fn write(&self, path: PathBuf, data: impl Into<Vec<u8>>) {
        let _ = self.orders.send(Order::Write(path, data.into()));
    }

    pub fn save(
        &self,
        path: PathBuf,
        data: Vec<u8>,
        done: impl FnOnce(Result<(), String>) + Send + 'static,
    ) {
        let _ = self.orders.send(Order::Save(path, data, Box::new(done)));
    }

    pub fn remove(&self, path: PathBuf) {
        let _ = self.orders.send(Order::Remove(path));
    }

    /// Waits for all orders. The program calls this before it stops.
    pub fn finish(&self) {
        let (reply, done) = unbounded();
        if self.orders.send(Order::Tell(reply)).is_ok() {
            let _ = done.recv();
        }
    }
}

/// Writes the full file or nothing. A crash cannot leave half of a file.
fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    let mut file = File::create(&new)?;
    file.write_all(data)?;
    file.sync_all()?;
    fs::rename(&new, path)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_in_order_and_leaves_no_half_file() {
        let folder = std::env::temp_dir().join(format!("imperator-disk-{}", std::process::id()));
        let path = folder.join("deep").join("a.json");
        let disk = Disk::start();
        for text in ["one", "two", "three"] {
            disk.write(path.clone(), text.to_string());
        }
        disk.finish();
        assert_eq!(fs::read_to_string(&path).unwrap(), "three");
        assert!(!path.with_extension("new").exists());
        disk.remove(path.clone());
        disk.remove(path.clone());
        disk.finish();
        assert!(!path.exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
