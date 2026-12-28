//! The list of opponents, and the page that makes a new one.

use std::path::Path;
use std::sync::Arc;

use imperator_core::pgn::Records;
use imperator_library::openings;
use imperator_opponents::{Opponent, Portrait, Style, elo, slowness, taste};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use crate::app::{App, with};
use crate::board_view::update;
use crate::pick;
use crate::rating::opponent_text;
use crate::roster::Entry;
use crate::setup_view::level_words;
use crate::table::{Bot, Seat, Table};
use crate::ui;
use crate::words::{t, tf};

const FILE: pick::Kind = ("Imperator opponent", &["json"]);
/// The openings that an opponent can have.
const MOST: usize = 16;

/// What the page for a new opponent has that the window does not need.
#[derive(Default)]
pub struct Maker {
    portraits: Vec<Portrait>,
    found: Vec<String>,
}

pub fn picture(portrait: &Portrait) -> Image {
    match portrait {
        Portrait::Svg(svg) => Image::load_from_svg_data(svg.as_bytes()),
        Portrait::Png(png) => Image::load_from_data(png, Some("png")),
    }
    .unwrap_or_default()
}

impl App {
    pub fn connect_opponents(&self) {
        let data = self.window.global::<ui::SetupData>();
        data.set_opponents(ModelRc::from(self.lists.opponents.clone()));
        data.on_make_opponent(|| with(|app| app.make_opponent()));
        data.on_import_opponent(|| {
            pick::open(FILE, |app, path| app.open_opponent(&path));
        });
        data.on_share_opponent(|place| with(|app| app.share_opponent(place)));
        data.on_remove_opponent(|place| with(|app| app.remove_opponent(place)));

        let data = self.window.global::<ui::MakerData>();
        data.set_openings(ModelRc::from(self.lists.maker_openings.clone()));
        data.set_found(ModelRc::from(self.lists.maker_found.clone()));
        data.on_level_changed(|| {
            with(|app| {
                let data = app.window.global::<ui::MakerData>();
                data.set_level_text(t(level_words(data.get_level())).into());
            });
        });
        data.on_find(|text| with(|app| app.find_for_maker(&text)));
        data.on_add_opening(|place| {
            with(|app| {
                let name = app.maker.borrow().found.get(place as usize).cloned();
                let list = &app.lists.maker_openings;
                if let Some(name) = name
                    && list.row_count() < MOST
                    && !list.iter().any(|old| old == name.as_str())
                {
                    list.push(name.into());
                }
                app.window.global::<ui::MakerData>().set_search("".into());
            });
        });
        data.on_drop_opening(|place| {
            with(|app| {
                app.lists.maker_openings.remove(place as usize);
            });
        });
        data.on_own_picture(|| {
            let kind = ("Picture", &["svg", "png"] as &[&str]);
            pick::open(kind, |app, path| {
                let read = std::fs::read(&path).map_err(|error| error.to_string());
                let picture = read
                    .and_then(|file| Portrait::from_file(&file).map_err(|error| error.to_string()));
                match picture {
                    Ok(picture) => {
                        app.maker.borrow_mut().portraits.push(picture);
                        app.show_portraits();
                        let data = app.window.global::<ui::MakerData>();
                        data.set_portrait(app.maker.borrow().portraits.len() as i32 - 1);
                    }
                    Err(error) => app.toast(error),
                }
            });
        });
        data.on_learn(|| {
            pick::open(("PGN", &["pgn", "txt"]), |app, path| app.learn(&path));
        });
        data.on_save(|| with(|app| app.save_opponent()));
        data.on_close(|| {
            with(|app| app.window.global::<ui::MakerData>().set_open(false));
        });
        self.show_opponents();
        let place = self.roster.borrow().place(&self.prefs.borrow().opponent);
        self.window
            .global::<ui::SetupData>()
            .set_opponent(place.map_or(-1, |place| place as i32));
    }

    pub fn open_opponent(&self, path: &Path) {
        let read = std::fs::read(path).map_err(|error| error.to_string());
        let new =
            read.and_then(|file| Opponent::from_file(&file).map_err(|error| error.to_string()));
        match new {
            Ok(new) => self.add_opponent(new),
            Err(error) => self.toast(error),
        }
    }

    pub fn show_opponents(&self) {
        let roster = self.roster.borrow();
        let rows = roster.list().iter().map(|one| ui::Opponent {
            key: one.key.as_str().into(),
            name: one.opponent.name.as_str().into(),
            level: one.opponent.level as i32,
            level_text: opponent_text(&one.key, one.opponent.level as u16).into(),
            // The text of an own opponent has no translation, and stays.
            text: t(&one.opponent.text).into(),
            portrait: picture(&one.opponent.portrait),
            own: one.own,
        });
        update(&self.lists.opponents, rows.collect());
    }

    /// The bot for a place in the list.
    pub fn bot_of(&self, place: i32, human_time: bool) -> Option<Bot> {
        let roster = self.roster.borrow();
        let one = roster.list().get(usize::try_from(place).ok()?)?;
        Some(bot(one, human_time))
    }

    /// The picture of a bot at the board. A bot with no character has none.
    pub fn face(&self, key: &str) -> Image {
        let place = self.roster.borrow().place(key);
        let row = place.and_then(|place| self.lists.opponents.row_data(place));
        row.map_or_else(Image::default, |row| row.portrait)
    }

    /// The styles are not on the disk, so a game that returns needs them.
    ///
    /// A bot with no character is the Imperator of this computer. In an
    /// endgame of the training, it plays with no personality.
    pub fn give_tastes(&self, table: &mut Table) {
        let own = |seat: &Seat| seat.bot().is_some_and(|bot| bot.key.is_empty());
        if table.drill.is_none() && table.seats.iter().any(own) {
            let taste = Arc::new(self.persona_sits());
            for side in shakmaty::Color::ALL {
                if own(table.seats.get(side)) {
                    *table.tastes.get_mut(side) = taste.clone();
                }
            }
        }
        let roster = self.roster.borrow();
        for side in shakmaty::Color::ALL {
            let bot = table.seats.get(side).bot();
            if let Some(opponent) = bot.and_then(|bot| roster.find(&bot.key)) {
                *table.tastes.get_mut(side) = Arc::new(taste(opponent));
            }
        }
    }

    fn make_opponent(&self) {
        let built_in = Opponent::all().into_iter().map(|(_, one)| one.portrait);
        self.maker.replace(Maker {
            portraits: built_in.collect(),
            ..Maker::default()
        });
        self.show_portraits();
        self.lists.maker_openings.set_vec(Vec::new());
        let data = self.window.global::<ui::MakerData>();
        data.set_name("".into());
        data.set_text("".into());
        data.set_error("".into());
        data.set_learned("".into());
        data.set_search("".into());
        data.set_attack(0);
        data.set_exchange(0);
        data.set_speed(0);
        data.set_portrait(0);
        data.invoke_level_changed();
        data.set_open(true);
    }

    fn show_portraits(&self) {
        let pictures: Vec<Image> = self.maker.borrow().portraits.iter().map(picture).collect();
        self.window
            .global::<ui::MakerData>()
            .set_portraits(ModelRc::new(VecModel::from(pictures)));
    }

    fn find_for_maker(&self, text: &str) {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let mut names: Vec<&str> = openings::all()
            .iter()
            .flat_map(|one| [one.family(), one.name])
            .filter(|name| {
                let name = name.to_lowercase();
                words.iter().all(|word| name.contains(word.as_str()))
            })
            .collect();
        names.sort_by_key(|name| (name.len(), *name));
        names.dedup();
        names.truncate(8);
        let rows = names.iter().map(|name| SharedString::from(*name));
        update(&self.lists.maker_found, rows.collect());
        self.maker.borrow_mut().found = names.into_iter().map(str::to_string).collect();
    }

    /// Reads the openings of the player who is in most of the games.
    fn learn(&self, path: &std::path::Path) {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) => return self.toast(error.to_string()),
        };
        let records: Vec<_> = Records::new(file).filter_map(Result::ok).collect();
        let Some((name, openings)) = imperator_opponents::learn(&records, MOST) else {
            return self.toast(t("The file has no games."));
        };
        let data = self.window.global::<ui::MakerData>();
        data.set_learned(tf("Learned from {} games of {}.", &[&records.len(), &name]).into());
        if data.get_name().trim().is_empty() {
            data.set_name(name.into());
        }
        let openings = openings.into_iter().map(SharedString::from);
        update(&self.lists.maker_openings, openings.collect());
    }

    fn save_opponent(&self) {
        let data = self.window.global::<ui::MakerData>();
        let maker = self.maker.borrow();
        let place = usize::try_from(data.get_portrait()).unwrap_or(0);
        let new = Opponent {
            name: data.get_name().trim().to_string(),
            text: data.get_text().trim().to_string(),
            level: data.get_level().clamp(400, 3000) as u32,
            style: Style {
                attack: data.get_attack(),
                exchange: data.get_exchange(),
                speed: data.get_speed(),
            },
            openings: self.lists.maker_openings.iter().map(String::from).collect(),
            portrait: maker.portraits[place.min(maker.portraits.len() - 1)].clone(),
        };
        drop(maker);
        // The writer looks at each value.
        match new.to_file() {
            Ok(_) => {
                data.set_open(false);
                self.add_opponent(new);
            }
            Err(error) => data.set_error(error.to_string().into()),
        }
    }

    fn add_opponent(&self, new: Opponent) {
        let entry = self.roster.borrow_mut().add(new).clone();
        self.write_opponent(&entry);
        self.show_opponents();
        let data = self.window.global::<ui::SetupData>();
        data.set_opponent(self.lists.opponents.row_count() as i32 - 1);
        self.toast(tf("{} is ready to play.", &[&entry.opponent.name]));
    }

    fn write_opponent(&self, entry: &Entry) {
        match entry.opponent.to_file() {
            Ok(file) => {
                let path = self.roster.borrow().path(&entry.key);
                self.disk.write(path, file);
            }
            Err(error) => self.toast(error.to_string()),
        }
    }

    fn share_opponent(&self, place: i32) {
        let one = {
            let roster = self.roster.borrow();
            roster.list().get(place as usize).cloned()
        };
        let Some(one) = one else { return };
        let name = format!("{}.json", one.opponent.name);
        pick::save(&name, FILE, move |app, path| match one.opponent.to_file() {
            Ok(file) => app.write_file(path, file),
            Err(error) => app.toast(error.to_string()),
        });
    }

    fn remove_opponent(&self, place: i32) {
        let key = {
            let roster = self.roster.borrow();
            roster.list().get(place as usize).map(|one| one.key.clone())
        };
        let gone = key.and_then(|key| self.roster.borrow_mut().remove(&key));
        let Some(gone) = gone else { return };
        self.disk.remove(self.roster.borrow().path(&gone.key));
        self.window.global::<ui::SetupData>().set_opponent(-1);
        self.show_opponents();
        let text = tf("{} is deleted.", &[&gone.opponent.name]);
        self.toast_undo(text, move |app| {
            app.write_opponent(&gone);
            app.roster.borrow_mut().put(gone);
            app.show_opponents();
        });
    }
}

pub fn bot(one: &Entry, human_time: bool) -> Bot {
    Bot {
        name: one.opponent.name.clone(),
        elo: elo(&one.opponent).get(),
        key: one.key.clone(),
        human_time,
        slow: slowness(&one.opponent),
    }
}
