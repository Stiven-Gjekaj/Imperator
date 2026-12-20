//! The opponents: eight come with the program, and a person makes others.

use std::fs;
use std::path::{Path, PathBuf};

use imperator_opponents::Opponent;

#[derive(Clone, Debug)]
pub struct Entry {
    /// The name of the file, or the id of a built-in opponent.
    pub key: String,
    pub own: bool,
    pub opponent: Opponent,
}

/// All opponents. The own ones are files in one folder.
pub struct Roster {
    folder: PathBuf,
    list: Vec<Entry>,
}

impl Roster {
    /// Reads the folder. A file with a fault stays there, and the list does
    /// not show it.
    pub fn read(folder: PathBuf) -> Roster {
        let built_in = Opponent::all().into_iter().map(|(key, opponent)| Entry {
            key,
            own: false,
            opponent,
        });
        let mut own: Vec<Entry> = fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .filter_map(|file| entry(&file.ok()?.path()))
            .collect();
        own.sort_by(|a, b| a.opponent.name.cmp(&b.opponent.name));
        Roster {
            folder,
            list: built_in.chain(own).collect(),
        }
    }

    pub fn list(&self) -> &[Entry] {
        &self.list
    }

    pub fn place(&self, key: &str) -> Option<usize> {
        self.list.iter().position(|one| one.key == key)
    }

    pub fn find(&self, key: &str) -> Option<&Opponent> {
        self.place(key).map(|place| &self.list[place].opponent)
    }

    /// Adds an opponent of a person. It gets a name for its file that no
    /// other one has. The caller writes the file.
    pub fn add(&mut self, opponent: Opponent) -> &Entry {
        let name: String = opponent
            .name
            .to_lowercase()
            .chars()
            .map(|letter| {
                if letter.is_alphanumeric() {
                    letter
                } else {
                    '-'
                }
            })
            .take(40)
            .collect();
        let key = (1..)
            .map(|number| format!("own-{name}-{number}"))
            .find(|key| self.place(key).is_none() && !self.path(key).exists())
            .expect("a number is free");
        self.put(Entry {
            key,
            own: true,
            opponent,
        })
    }

    /// Puts an entry back after an undo.
    pub fn put(&mut self, entry: Entry) -> &Entry {
        self.list.push(entry);
        self.list.last().expect("the list has an entry")
    }

    pub fn remove(&mut self, key: &str) -> Option<Entry> {
        let place = self.place(key).filter(|place| self.list[*place].own)?;
        Some(self.list.remove(place))
    }

    pub fn path(&self, key: &str) -> PathBuf {
        self.folder.join(format!("{key}.json"))
    }
}

fn entry(path: &Path) -> Option<Entry> {
    let key = path.file_stem()?.to_str()?.to_string();
    if path.extension()? != "json" {
        return None;
    }
    match Opponent::from_file(&fs::read(path).ok()?) {
        Ok(opponent) => Some(Entry {
            key,
            own: true,
            opponent,
        }),
        Err(error) => {
            crate::log::say(format!("{}: {error}", path.display()));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_own_opponent_returns_after_a_new_start() {
        let folder = std::env::temp_dir().join(format!("imperator-roster-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("broken.json"), "{").unwrap();
        let mut roster = Roster::read(folder.clone());
        let count = roster.list().len();
        let mut new = roster.list()[0].opponent.clone();
        new.name = "Aunt / Ida".to_string();
        // A file keeps a smaller form of the picture.
        let new = Opponent::from_file(&new.to_file().unwrap()).unwrap();
        let entry = roster.add(new.clone()).clone();
        assert!(!entry.key.contains('/'));
        fs::write(roster.path(&entry.key), new.to_file().unwrap()).unwrap();
        assert_ne!(roster.add(new.clone()).key, entry.key);

        let mut again = Roster::read(folder.clone());
        assert_eq!(again.list().len(), count + 1);
        assert_eq!(again.find(&entry.key), Some(&new));
        let built_in = again.list()[0].key.clone();
        assert!(again.remove(&built_in).is_none());
        assert!(again.remove(&entry.key).is_some());
        fs::remove_dir_all(folder).unwrap();
    }
}
