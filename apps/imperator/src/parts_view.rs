//! Downloads the models and Stockfish, and shows how far they are.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::thread;

use imperator_core::files;
use imperator_models::{Event, Part, Source, State, Transfer, all, missing, parts, ready, state};
use slint::{ComponentHandle, ModelRc};

use crate::app::{App, later, with};
use crate::board_view::update;
use crate::words::{t, tf};
use crate::{log, pick, system, ui};

#[derive(Default)]
pub struct PartsView {
    transfer: RefCell<Option<Transfer>>,
    /// What each part reported last.
    news: RefCell<HashMap<String, News>>,
    /// A higher number makes the events of an older transfer invalid.
    turn: Cell<u64>,
}

#[derive(Clone)]
enum News {
    Moves { done: u64, total: u64, speed: u64 },
    Waits,
    Installs,
    Failed(String),
}

/// A size as a person reads it.
pub fn size_text(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1e6;
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1000.0)
    } else if megabytes >= 1.0 {
        format!("{megabytes:.0} MB")
    } else {
        format!("{:.0} kB", bytes as f64 / 1e3)
    }
}

/// The parts that the window shows: those of a full installation.
fn list() -> Vec<Part> {
    parts().unwrap_or_default()
}

impl App {
    pub fn connect_parts(&self) {
        let data = self.window.global::<ui::PartsData>();
        data.set_rows(ModelRc::from(self.lists.parts.clone()));
        data.on_download(|| with(|app| app.download(Source::Network)));
        data.on_cancel(|| with(|app| app.cancel_download()));
        data.on_folder(|| {
            pick::folder(|app, folder| app.download(Source::Folder(folder)));
        });
        data.on_link(|url| {
            // Only an address of the program opens, and not the text itself.
            let known = all().unwrap_or_default();
            let known = known.iter().map(|part| part.license.url);
            if let Some(url) = known.into_iter().find(|known| *known == url.as_str()) {
                system::open_page(url);
            }
        });
        self.show_parts();
    }

    /// True if a person can play with the files that are there.
    pub fn can_play(&self) -> bool {
        ready(&files::models())
    }

    fn download(&self, source: Source) {
        if source == Source::Network && !self.prefs.borrow().net_models {
            self.toast(t(
                "The download of models is off in the settings of the network.",
            ));
            return;
        }
        let folder = files::models();
        let parts = match missing(&folder) {
            Ok(parts) => parts,
            Err(error) => return self.toast(error.to_string()),
        };
        self.parts.news.borrow_mut().clear();
        let transfer = Transfer::start(folder, source, parts);
        let events = transfer.events().clone();
        let turn = self.parts.turn.get() + 1;
        self.parts.turn.set(turn);
        self.parts.transfer.replace(Some(transfer));
        thread::spawn(move || {
            for event in events {
                later(move |app| {
                    if app.parts.turn.get() == turn {
                        app.part_event(event);
                    }
                });
            }
        });
        self.show_parts();
    }

    fn cancel_download(&self) {
        self.parts.turn.set(self.parts.turn.get() + 1);
        self.parts.transfer.replace(None);
        self.parts.news.borrow_mut().clear();
        self.show_parts();
    }

    fn part_event(self: &std::rc::Rc<App>, event: Event) {
        let change = |name: String, news: Option<News>| {
            let mut all = self.parts.news.borrow_mut();
            match news {
                Some(news) => all.insert(name, news),
                None => all.remove(&name),
            };
        };
        match event {
            Event::Progress {
                name,
                done,
                total,
                speed,
            } => change(name, Some(News::Moves { done, total, speed })),
            Event::Interrupted { name, problem } => {
                log::say(format!("{name} waits for the network: {problem}"));
                change(name, Some(News::Waits));
            }
            Event::Installing { name } => change(name, Some(News::Installs)),
            Event::Done { name, ready } => {
                change(name, None);
                // The small model is sufficient for the first game, and the
                // large one then takes its place.
                if ready {
                    self.load_models();
                }
            }
            Event::Failed { name, error } => {
                log::say(format!("{name} is not there: {error}"));
                change(name, Some(News::Failed(error.to_string())));
            }
            Event::Cancelled => {
                self.parts.transfer.replace(None);
            }
            Event::Finished { complete } => {
                self.parts.transfer.replace(None);
                if complete {
                    self.toast(t("All models are there."));
                }
            }
        }
        self.show_parts();
    }

    pub fn show_parts(&self) {
        let folder = files::models();
        let missing = missing(&folder).unwrap_or_default();
        let news = self.parts.news.borrow();
        let runs = self.parts.transfer.borrow().is_some();
        let mut problem = String::new();
        let rows = list().into_iter().map(|part| {
            let absent = missing.iter().any(|one| one.name == part.name);
            let before = match state(&folder, &part) {
                State::Partial(bytes) => bytes,
                _ => 0,
            };
            let portion = before as f32 / part.size.max(1) as f32;
            let (state, portion, text) = match news.get(&part.name) {
                _ if !absent => (3, 1.0, t("There")),
                Some(News::Moves { done, total, speed }) => (
                    2,
                    *done as f32 / (*total).max(1) as f32,
                    tf(
                        "{} of {}, {} per second",
                        &[&size_text(*done), &size_text(*total), &size_text(*speed)],
                    ),
                ),
                Some(News::Waits) => (2, portion, t("Waits for the network")),
                Some(News::Installs) => (2, 1.0, t("Nearly complete")),
                Some(News::Failed(error)) => {
                    problem = error.clone();
                    (4, portion, t("A problem"))
                }
                None if runs => (1, portion, t("Waits")),
                None if before > 0 => (1, portion, tf("{} are there", &[&size_text(before)])),
                None => (0, 0.0, String::new()),
            };
            ui::PartRow {
                title: part.title.as_str().into(),
                about: tf(
                    "{}, license {}",
                    &[&size_text(part.size), &part.license.name],
                )
                .into(),
                url: part.license.url.into(),
                state,
                part: portion.clamp(0.0, 1.0),
                text: text.into(),
            }
        });
        update(&self.lists.parts, rows.collect());
        let data = self.window.global::<ui::PartsData>();
        let total: u64 = missing.iter().map(|part| part.size).sum();
        data.set_total(size_text(total).into());
        data.set_complete(missing.is_empty());
        data.set_runs(runs);
        data.set_problem(problem.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_short() {
        assert_eq!(size_text(950), "1 kB");
        assert_eq!(size_text(24_300_000), "24 MB");
        assert_eq!(size_text(1_240_000_000), "1.2 GB");
    }
}
