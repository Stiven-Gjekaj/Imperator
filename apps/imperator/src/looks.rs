//! Gives the window the colors, the pieces, and the sizes that the person
//! selected.

use std::cell::RefCell;
use std::fs;
use std::thread;

use imperator_export::{Board, BoardPicture, Color, Colors, PieceSet, Sound, SoundSet, Theme};
use shakmaty::Role;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use crate::app::{App, later};
use crate::comfort::{self, Comfort};
use crate::words::t;
use crate::{log, ui};

/// The colors, the picture, the pieces, and the sounds of the person. It has
/// the form of a theme, so that an own theme and a shared one are the same.
const OWN_FILE: &str = "look.imperator-theme";
/// The choice that means "from the own theme".
pub const OWN: &str = "own";
/// The size of a small board in the settings.
const SAMPLE: u32 = 64;

/// The own look, and the sounds that the board uses now.
#[derive(Default)]
pub struct Looks {
    own: RefCell<Option<Theme>>,
    sounds: RefCell<Option<SoundSet>>,
    /// The name of the picture that the window shows, so that it does not
    /// decode the same file again.
    picture: RefCell<Option<BoardPicture>>,
    samples: std::cell::Cell<bool>,
    /// What the person selected for the full system.
    comfort: std::cell::Cell<Comfort>,
}

pub fn color(color: Color) -> slint::Color {
    slint::Color::from_argb_u8(color.alpha, color.red, color.green, color.blue)
}

pub fn to_color(color: slint::Color) -> Color {
    let color = color.to_argb_u8();
    Color {
        red: color.red,
        green: color.green,
        blue: color.blue,
        alpha: color.alpha,
    }
}

/// The colors in the order of the settings page.
pub fn color_list(colors: &mut Colors) -> [&mut Color; 9] {
    [
        &mut colors.light,
        &mut colors.dark,
        &mut colors.last_move,
        &mut colors.selected,
        &mut colors.check,
        &mut colors.legal,
        &mut colors.premove,
        &mut colors.arrow,
        &mut colors.circle,
    ]
}

/// The pictures in the order that the window uses, see `board_view::kind`.
pub fn pictures(set: &PieceSet) -> Vec<Image> {
    use shakmaty::Color;
    let roles = [
        Role::King,
        Role::Queen,
        Role::Rook,
        Role::Bishop,
        Role::Knight,
        Role::Pawn,
    ];
    let pieces = Color::ALL
        .into_iter()
        .flat_map(|side| roles.map(|role| role.of(side)));
    pieces.map(|piece| picture(set, piece)).collect()
}

fn picture(set: &PieceSet, piece: shakmaty::Piece) -> Image {
    Image::load_from_svg_data(set.svg(piece).as_bytes()).unwrap_or_default()
}

fn image(size: u32, rgba: &[u8]) -> Image {
    let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, size, size);
    Image::from_rgba8_premultiplied(pixels)
}

/// Two by two squares from the corner of a picture of a board.
fn sample(picture: &BoardPicture) -> Option<Vec<u8>> {
    let (size, rgba) = picture.to_rgba().ok()?;
    let part = size / 4;
    let mut small = Vec::with_capacity((SAMPLE * SAMPLE * 4) as usize);
    for y in 0..SAMPLE {
        for x in 0..SAMPLE {
            let (x, y) = (x * part / SAMPLE, y * part / SAMPLE);
            let at = ((y * size + x) * 4) as usize;
            small.extend_from_slice(rgba.get(at..at + 4)?);
        }
    }
    Some(small)
}

impl App {
    /// Reads the own look of the person.
    pub fn load_look(&self) {
        let path = self.file(OWN_FILE);
        let Ok(file) = fs::read(&path) else { return };
        match Theme::from_file(&file) {
            Ok(theme) => {
                self.looks.own.replace(Some(theme));
            }
            Err(error) => {
                log::say(format!("{} has a fault: {error}", path.display()));
                let _ = fs::rename(&path, path.with_extension("fault"));
            }
        }
    }

    /// A restore calls this before it reads the look again.
    pub fn forget_look(&self) {
        self.looks.own.replace(None);
    }

    /// Changes the own look. Its other parts come from the look of now.
    pub fn change_look(&self, change: impl FnOnce(&mut Theme)) {
        let mut theme = match &*self.looks.own.borrow() {
            Some(theme) => theme.clone(),
            None => self.theme(),
        };
        change(&mut theme);
        match theme.to_file() {
            Ok(file) => self.disk.write(self.file(OWN_FILE), file),
            Err(error) => self.toast(error.to_string()),
        }
        self.looks.own.replace(Some(theme));
    }

    pub fn has_own_look(&self) -> bool {
        self.looks.own.borrow().is_some()
    }

    /// The theme of now, for the window, a picture, or a page.
    pub fn theme(&self) -> Theme {
        let prefs = self.prefs.borrow();
        let own = self.looks.own.borrow();
        let boards = Board::all();
        let board = boards.iter().find(|board| board.id == prefs.board);
        let mut theme = match &*own {
            Some(own) if prefs.board == OWN => own.clone(),
            _ => Theme::from_board(board.unwrap_or(&boards[0])),
        };
        if let Some(set) = PieceSet::find(&prefs.pieces) {
            theme.pieces = set;
        }
        if let Some(set) = SoundSet::find(&prefs.sounds) {
            theme.sounds = set;
        }
        if let Some(own) = &*own {
            if prefs.pieces == OWN {
                theme.pieces = own.pieces.clone();
            }
            if prefs.sounds == OWN {
                theme.sounds = own.sounds.clone();
            }
        }
        theme
    }

    /// Asks the system for the size of the text and for the motion.
    pub fn read_comfort(&self) {
        std::thread::spawn(|| {
            let comfort = comfort::read();
            later(move |app| {
                if app.looks.comfort.replace(comfort) != comfort {
                    app.show_looks();
                }
            });
        });
    }

    /// Applies all choices about the look of the window.
    pub fn show_looks(&self) {
        let prefs = self.prefs.borrow().clone();
        let window = self.window.global::<ui::Theme>();
        window.set_scheme(match prefs.scheme {
            1 => ui::Scheme::Light,
            2 => ui::Scheme::Dark,
            _ => ui::Scheme::System,
        });
        let comfort = self.looks.comfort.get();
        let still = prefs.reduce_motion || comfort.still;
        window.set_zoom((prefs.zoom * comfort.scale).clamp(0.8, 2.0));
        window.set_motion(!still);

        let look = self.window.global::<ui::Look>();
        let theme = self.theme();
        look.set_pieces(ModelRc::new(VecModel::from(pictures(&theme.pieces))));
        let colors = &theme.colors;
        look.set_light(color(colors.light));
        look.set_dark(color(colors.dark));
        look.set_last(color(colors.last_move));
        look.set_select(color(colors.selected));
        look.set_wait(color(colors.premove));
        look.set_check(color(colors.check));
        look.set_target(color(colors.legal));
        if *self.looks.picture.borrow() != theme.picture {
            let picture = theme.picture.as_ref();
            let picture = picture.and_then(|picture| picture.to_rgba().ok());
            look.set_textured(picture.is_some());
            look.set_picture(
                picture.map_or_else(Image::default, |(size, rgba)| image(size, &rgba)),
            );
            self.looks.picture.replace(theme.picture);
        }
        look.set_coordinates(prefs.coordinates);
        look.set_show_targets(prefs.show_targets);
        look.set_show_last(prefs.show_last);
        look.set_show_check(prefs.show_check);
        let slide = if still { 0 } else { prefs.slide };
        look.set_slide(i64::from(slide));
        let game = self.window.global::<ui::GameData>();
        game.set_panel(prefs.panel);
        game.set_show_moves(prefs.show_moves);
        game.set_show_captured(prefs.show_captured);
        game.set_show_opening(prefs.show_opening);
        game.set_show_portraits(prefs.show_portraits);
        self.looks.sounds.replace(Some(theme.sounds));
        self.board.change(|view| {
            view.premove = prefs.premove;
            view.queen = prefs.queen;
        });
    }

    pub fn sound(&self, sound: Sound) {
        if let Some(set) = &*self.looks.sounds.borrow() {
            let volume = self.prefs.borrow().volume;
            self.speaker.play(set.wav(sound), volume);
        }
    }

    /// Fills the lists of boards, pieces, and sounds in the settings.
    pub fn show_choices(&self) {
        let data = self.window.global::<ui::SettingsData>();
        let theme = self.theme();
        let own = self.has_own_look();

        if self.lists.boards.row_count() == 0 {
            let boards = Board::all();
            let rows = boards.iter().map(|board| ui::BoardChoice {
                id: board.id.as_str().into(),
                name: board.name.as_str().into(),
                light: color(board.colors.light),
                dark: color(board.colors.dark),
                sample: Image::default(),
            });
            self.lists.boards.set_vec(rows.collect::<Vec<_>>());
            let knight = Role::Knight.of(shakmaty::Color::White);
            let queen = Role::Queen.of(shakmaty::Color::Black);
            let sets = PieceSet::all().into_iter().map(|set| ui::PieceChoice {
                id: set.id().unwrap_or_default().into(),
                name: set.name().into(),
                first: picture(&set, knight),
                second: picture(&set, queen),
            });
            self.lists.pieces.set_vec(sets.collect::<Vec<_>>());
            let names = SoundSet::all().into_iter().map(|set| set.name().into());
            let mut names: Vec<slint::SharedString> = names.collect();
            names.push(t("Own").into());
            data.set_sound_names(ModelRc::new(VecModel::from(names)));
            self.load_samples(boards);
        }
        data.set_own_look(own);
        let mut colors = theme.colors;
        let colors = color_list(&mut colors).map(|one| color(*one));
        data.set_colors(ModelRc::new(VecModel::from(colors.to_vec())));
        data.set_has_picture(theme.picture.is_some());
    }

    /// Makes the small boards on a different thread, because the pictures are
    /// large.
    fn load_samples(&self, boards: Vec<Board>) {
        if self.looks.samples.replace(true) {
            return;
        }
        thread::spawn(move || {
            for (place, board) in boards.iter().enumerate() {
                let found = board.picture.as_deref().and_then(BoardPicture::find);
                let Some(small) = found.as_ref().and_then(sample) else {
                    continue;
                };
                later(move |app| {
                    if let Some(mut row) = app.lists.boards.row_data(place) {
                        row.sample = image(SAMPLE, &small);
                        app.lists.boards.set_row_data(place, row);
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_board_is_the_corner_of_the_large_one() {
        let boards = Board::all();
        let name = boards.iter().find_map(|board| board.picture.as_deref());
        let picture = BoardPicture::find(name.unwrap()).unwrap();
        let small = sample(&picture).unwrap();
        let (_, rgba) = picture.to_rgba().unwrap();
        assert_eq!(small.len(), (SAMPLE * SAMPLE * 4) as usize);
        assert_eq!(small[..4], rgba[..4]);
    }

    #[test]
    fn a_color_stays_the_same_on_its_way() {
        let one = Color {
            red: 1,
            green: 200,
            blue: 30,
            alpha: 99,
        };
        assert_eq!(to_color(color(one)), one);
    }
}
