//! The page of the settings.

use std::path::Path;
use std::rc::Rc;
use std::{fs, thread};

use imperator_core::files;
use imperator_export::{Board, BoardPicture, ExportError, PieceSet, Sound, SoundSet, Theme};
use slint::{ComponentHandle, ModelRc};

use crate::app::{App, copy, later, with};
use crate::commands::{COMMANDS, plain};
use crate::library_view::model;
use crate::licenses;
use crate::looks::{OWN, color_list, to_color};
use crate::words::{self, t, tf};
use crate::{log, pick, system, ui, update};

const THEME: pick::Kind = ("Imperator theme", &["imperator-theme", "json"]);
const PICTURE: pick::Kind = ("Picture", &["png", "jpg", "jpeg", "svg"]);
const ISSUES: &str = "https://github.com/Stiven-Gjekaj/Imperator/issues";
/// A picture, a sound, or a theme that is larger is a mistake.
const LARGEST: u64 = 1 << 26;

/// Reads a file that the person selected.
pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let fault = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let size = fs::metadata(path).map_err(|error| fault(&error))?.len();
    if size > LARGEST {
        return Err(fault(&t("the file is too large")));
    }
    fs::read(path).map_err(|error| fault(&error))
}

/// The name of a file without its ending.
fn stem(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

impl App {
    pub fn connect_settings(&self) {
        let data = self.window.global::<ui::SettingsData>();
        data.set_keys(ModelRc::from(self.lists.keys.clone()));
        data.set_boards(ModelRc::from(self.lists.boards.clone()));
        data.set_pieces(ModelRc::from(self.lists.pieces.clone()));
        data.on_language_changed(|| with(|app| app.change_language()));
        data.set_version(env!("CARGO_PKG_VERSION").into());
        data.set_data_folder(log::scrub(&files::data().display().to_string()).into());
        data.on_changed(|| with(|app| app.read_settings()));
        data.on_section_changed(|| with(|app| app.show_settings()));
        data.on_hex(|color| to_color(color).to_string().into());
        data.on_color_changed(|index, color| {
            with(|app| app.change_color(index, to_color(color)));
        });
        data.on_color_typed(|index, text| {
            let color = text.trim().parse();
            if let Ok(color) = color {
                with(|app| app.change_color(index, color));
            }
            color.is_ok()
        });
        data.on_own_picture(|| pick::open(PICTURE, |app, path| app.own_picture(&path)));
        data.on_no_picture(|| {
            with(|app| app.change_board(|theme| theme.picture = None));
        });
        data.on_own_pieces(|| pick::folder(|app, folder| app.own_pieces(&folder)));
        data.on_own_sounds(|| pick::folder(|app, folder| app.own_sounds(&folder)));
        data.on_share_theme(|| with(|app| app.share_theme()));
        data.on_open_theme(|| pick::open(THEME, |app, path| app.open_theme(&path)));
        data.on_listen(|index| {
            let sound = usize::try_from(index)
                .ok()
                .and_then(|at| Sound::ALL.get(at));
            if let Some(sound) = sound {
                with(|app| app.sound(*sound));
            }
        });
        data.on_change_key(|id| {
            with(|app| {
                let data = app.window.global::<ui::SettingsData>();
                let same = data.get_waits() == id;
                data.set_waits(if same { "".into() } else { id });
                app.window.invoke_focus_board();
            });
        });
        data.on_clear_key(|id| {
            with(|app| app.set_keys(&id, String::new()));
        });
        data.on_reset_keys(|| {
            with(|app| {
                let before = app.prefs.borrow().keys.clone();
                app.choose(|prefs| prefs.keys.clear());
                app.show_keys();
                app.toast_undo(t("All commands have their usual keys."), move |app| {
                    app.choose(|prefs| prefs.keys = before);
                    app.show_keys();
                });
            });
        });
        data.on_show_licenses(|| {
            with(|app| {
                let lines = licenses::lines().into_iter().map(Into::into);
                let data = app.window.global::<ui::SettingsData>();
                data.set_licenses(model(lines.collect()));
            });
        });
        data.on_open_data(|| {
            let folder = files::data();
            let _ = fs::create_dir_all(&folder);
            system::open_folder(&folder);
        });
        data.on_search_update(|| with(|app| app.search_update(true)));
        data.on_report(|| with(|app| app.open_report()));
        let report = self.window.global::<ui::ReportData>();
        report.on_copy(|text| {
            with(|app| {
                app.toast(if copy(&text) {
                    t("The report is on the clipboard.")
                } else {
                    t("The clipboard does not answer.")
                });
            });
        });
        report.on_page(|| system::open_page(ISSUES));
        self.show_settings();
    }

    /// Takes the next key for a command, if one waits. Escape stops it.
    pub fn take_key(&self, name: &str) -> bool {
        let data = self.window.global::<ui::SettingsData>();
        let id = data.get_waits();
        let alone = ["", "ctrl+", "meta+", "alt+", "shift+"].contains(&name);
        if id.is_empty() || alone || name.chars().any(char::is_control) {
            return false;
        }
        data.set_waits("".into());
        if name == "escape" {
            return true;
        }
        let key = plain(name);
        // Only one command can have a key.
        if let Some(other) = self.command_of(&key)
            && other.id != id.as_str()
        {
            let keys = self.keys_of(other);
            let rest: Vec<&str> = keys.split_whitespace().filter(|one| *one != key).collect();
            self.set_keys(other.id, rest.join(" "));
            self.toast(tf("The command \"{}\" lost this key.", &[&t(other.name)]));
        }
        self.set_keys(&id, key);
        true
    }

    fn set_keys(&self, id: &str, keys: String) {
        if COMMANDS.iter().any(|command| command.id == id) {
            self.choose(|prefs| {
                prefs.keys.insert(id.to_string(), keys);
            });
        }
        self.show_keys();
    }

    /// The first language is the one of the system.
    fn change_language(&self) {
        let place = self.window.global::<ui::SettingsData>().get_language();
        let languages = words::languages();
        let place = usize::try_from(place - 1).ok();
        let code = place.map_or("", |place| languages.get(place).map_or("", |one| one.0));
        self.choose(|prefs| prefs.language = code.to_string());
        words::select(code);
        // These texts change only when the program writes them again.
        self.connect_setup();
        self.show_opponents();
        self.show_keys();
        self.show_settings();
        self.show();
    }

    /// Writes all choices into the page.
    pub fn show_settings(&self) {
        let prefs = self.prefs.borrow().clone();
        let data = self.window.global::<ui::SettingsData>();
        data.set_scheme(prefs.scheme);
        let languages = words::languages();
        let place = languages.iter().position(|one| one.0 == prefs.language);
        data.set_language(place.map_or(0, |place| place as i32 + 1));
        if languages.len() > 1 {
            let names = languages.into_iter().map(|(_, name)| name);
            let names = [t("As the system")].into_iter().chain(names);
            data.set_languages(model(names.map(Into::into).collect()));
        }
        data.set_zoom(prefs.zoom * 100.0);
        data.set_reduce_motion(prefs.reduce_motion);
        data.set_panel(prefs.panel);
        data.set_show_moves(prefs.show_moves);
        data.set_show_captured(prefs.show_captured);
        data.set_show_opening(prefs.show_opening);
        data.set_show_portraits(prefs.show_portraits);
        data.set_board(prefs.board.into());
        data.set_piece_set(prefs.pieces.into());
        let sounds = SoundSet::all();
        let sounds = sounds
            .iter()
            .position(|set| set.id() == Some(&prefs.sounds));
        let last = SoundSet::all().len();
        data.set_sounds(sounds.unwrap_or(last) as i32);
        data.set_show_targets(prefs.show_targets);
        data.set_show_last(prefs.show_last);
        data.set_show_check(prefs.show_check);
        data.set_coordinates(prefs.coordinates);
        data.set_premove(prefs.premove);
        data.set_queen(prefs.queen);
        data.set_slide(prefs.slide as f32);
        data.set_volume((prefs.volume * 100.0).round());
        data.set_persona_on(prefs.persona_on);
        data.set_persona_form(prefs.persona_form);
        data.set_persona_learns(prefs.persona_learns);
        data.set_persona_screen(prefs.persona_screen);
        self.show_persona();
        data.set_name(prefs.name.into());
        data.set_other_names(prefs.other_names.into());
        data.set_rating(if prefs.rating == 0 {
            "".into()
        } else {
            prefs.rating.to_string().into()
        });
        data.set_net_models(prefs.net_models);
        data.set_net_friend(prefs.net_friend);
        data.set_net_lichess(prefs.net_lichess);
        data.set_net_import(prefs.net_import);
        data.set_net_puzzles(prefs.net_puzzles);
        data.set_net_update(prefs.net_update);
        data.set_waits("".into());
        // The lists need time, so only a visible page gets them.
        if self.window.global::<ui::Shell>().get_page() == ui::Page::Settings {
            self.show_choices();
            self.show_keys();
            self.show_parts();
        }
    }

    fn read_settings(&self) {
        let data = self.window.global::<ui::SettingsData>();
        self.choose(|prefs| {
            prefs.scheme = data.get_scheme();
            prefs.zoom = data.get_zoom() / 100.0;
            prefs.reduce_motion = data.get_reduce_motion();
            prefs.panel = data.get_panel();
            prefs.show_moves = data.get_show_moves();
            prefs.show_captured = data.get_show_captured();
            prefs.show_opening = data.get_show_opening();
            prefs.show_portraits = data.get_show_portraits();
            prefs.board = data.get_board().into();
            prefs.pieces = data.get_piece_set().into();
            let sounds = SoundSet::all();
            let set = usize::try_from(data.get_sounds()).ok();
            let set = set.and_then(|at| sounds.get(at)?.id());
            prefs.sounds = set.unwrap_or(OWN).to_string();
            prefs.show_targets = data.get_show_targets();
            prefs.show_last = data.get_show_last();
            prefs.show_check = data.get_show_check();
            prefs.coordinates = data.get_coordinates();
            prefs.premove = data.get_premove();
            prefs.queen = data.get_queen();
            prefs.slide = data.get_slide() as u32;
            prefs.volume = data.get_volume() / 100.0;
            prefs.name = data.get_name().into();
            prefs.other_names = data.get_other_names().into();
            // A rating that nobody can have is a mistake, or not complete.
            let rating = data.get_rating().trim().parse().unwrap_or(0);
            prefs.rating = if (100..=4000).contains(&rating) {
                rating
            } else {
                0
            };
            prefs.persona_on = data.get_persona_on();
            prefs.persona_form = data.get_persona_form();
            prefs.persona_learns = data.get_persona_learns();
            prefs.persona_screen = data.get_persona_screen();
            prefs.net_models = data.get_net_models();
            prefs.net_friend = data.get_net_friend();
            prefs.net_lichess = data.get_net_lichess();
            prefs.net_import = data.get_net_import();
            prefs.net_puzzles = data.get_net_puzzles();
            prefs.net_update = data.get_net_update();
        });
        self.lichess_permission();
        self.show_looks();
        self.show_choices();
        self.show();
    }

    /// Changes the board of the own look, and selects it.
    fn change_board(&self, change: impl FnOnce(&mut Theme)) {
        let now = self.theme();
        self.change_look(|theme| {
            theme.colors = now.colors;
            theme.picture = now.picture;
            change(theme);
        });
        self.choose(|prefs| {
            // The pieces of the board stay when the board becomes an own one.
            if prefs.pieces.is_empty() {
                let boards = Board::all();
                let board = boards.iter().find(|board| board.id == prefs.board);
                prefs.pieces = board.map_or_else(|| OWN.to_string(), |board| board.pieces.clone());
            }
            prefs.board = OWN.to_string();
        });
        self.show_looks();
        self.show_settings();
    }

    fn change_color(&self, index: i32, color: imperator_export::Color) {
        self.change_board(|theme| {
            let mut colors = color_list(&mut theme.colors);
            let place = usize::try_from(index).ok();
            if let Some(one) = place.and_then(|place| colors.get_mut(place)) {
                **one = color;
            }
        });
    }

    fn own_picture(&self, path: &Path) {
        let picture = read(path).and_then(|file| {
            BoardPicture::own(&stem(path), &file).map_err(|error| error.to_string())
        });
        match picture {
            Ok(picture) => self.change_board(|theme| theme.picture = Some(picture)),
            Err(error) => self.toast(error),
        }
    }

    fn own_pieces(&self, folder: &Path) {
        let set = PieceSet::own(&stem(folder), |piece| {
            let path = folder.join(format!("{}.svg", PieceSet::file_name(piece)));
            read(&path).map_err(ExportError::Value)
        });
        match set {
            Ok(set) => {
                self.change_look(|theme| theme.pieces = set);
                self.choose(|prefs| prefs.pieces = OWN.to_string());
                self.show_looks();
                self.show_settings();
            }
            Err(error) => self.toast(error.to_string()),
        }
    }

    fn own_sounds(&self, folder: &Path) {
        let set = SoundSet::own(&stem(folder), |sound| {
            let name = match sound {
                Sound::Move => "move.wav",
                Sound::Capture => "capture.wav",
                Sound::Check => "check.wav",
                Sound::End => "end.wav",
                Sound::LowTime => "low_time.wav",
            };
            read(&folder.join(name)).map_err(ExportError::Value)
        });
        match set {
            Ok(set) => {
                self.change_look(|theme| theme.sounds = set);
                self.choose(|prefs| prefs.sounds = OWN.to_string());
                self.show_looks();
                self.show_settings();
                self.sound(Sound::Move);
            }
            Err(error) => self.toast(error.to_string()),
        }
    }

    fn share_theme(&self) {
        let name = self.theme().name;
        self.ask_text(&t("The name of the theme"), "", &name, |app, name| {
            let mut theme = app.theme();
            theme.name = name;
            match theme.to_file() {
                Ok(file) => {
                    let name = format!("{}.imperator-theme", theme.name);
                    pick::save(&name, THEME, |app, path| app.write_file(path, file));
                }
                Err(error) => app.toast(error.to_string()),
            }
        });
    }

    /// Takes the theme of a file. The person can go back.
    pub fn open_theme(&self, path: &Path) {
        let theme =
            read(path).and_then(|file| Theme::from_file(&file).map_err(|error| error.to_string()));
        let theme = match theme {
            Ok(theme) => theme,
            Err(error) => return self.toast(error),
        };
        let before = (self.prefs.borrow().clone(), self.has_own_look());
        let look = self.theme();
        let name = theme.name.clone();
        let id = |id: Option<&str>| id.unwrap_or(OWN).to_string();
        let (pieces, sounds) = (id(theme.pieces.id()), id(theme.sounds.id()));
        self.change_look(|own| *own = theme);
        self.choose(|prefs| {
            prefs.board = OWN.to_string();
            prefs.pieces = pieces;
            prefs.sounds = sounds;
        });
        self.show_looks();
        self.show_settings();
        let text = tf("The board has the theme \"{}\".", &[&name]);
        self.toast_undo(text, move |app| {
            let (prefs, own) = before;
            if own {
                app.change_look(|theme| *theme = look);
            }
            app.choose(|now| {
                now.board = prefs.board;
                now.pieces = prefs.pieces;
                now.sounds = prefs.sounds;
            });
            app.show_looks();
            app.show_settings();
        });
    }

    /// Asks for a new version. Without a click of the person, only a new
    /// version gives a message.
    pub fn search_update(&self, loud: bool) {
        if !loud && !self.prefs.borrow().net_update {
            return;
        }
        thread::spawn(move || {
            let answer = update::search();
            later(move |app| match answer {
                Ok(Some(version)) => app.ask(
                    &tf("Version {} is there", &[&version]),
                    &t("You download it from the page of the project. Your data stays."),
                    &t("Open the page"),
                    |_| system::open_page(update::PAGE),
                ),
                Ok(None) if loud => app.toast(t("You have the newest version.")),
                Err(error) if loud => app.toast(tf("No answer about a new version: {}", &[&error])),
                _ => {}
            });
        });
    }

    /// Makes a report that the person reads, and that goes nowhere.
    pub fn open_report(self: &Rc<App>) {
        let text = format!(
            "Imperator {}\nSystem: {} {}\nModels: {}\n\n\
             What did you do?\n\n\nWhat did you expect?\n\n\nMessages of the program:\n{}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            if self.can_play() { "present" } else { "absent" },
            log::last(),
        );
        let data = self.window.global::<ui::ReportData>();
        data.set_text(log::scrub(&text).into());
        data.set_open(true);
    }
}
