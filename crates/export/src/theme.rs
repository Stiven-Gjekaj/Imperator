//! The colors, the pieces, and the sounds of the board.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use shakmaty::{Color as Side, Piece, Role};

use crate::{BoardPicture, ExportError, clean_line, drawing, wave};

const KIND: &str = "imperator-theme";
const VERSION: u32 = 1;
/// The largest file with a theme.
const LIMIT: usize = 24 << 20;
const NAME: usize = 60;
/// The name of the picture of the board in the file.
const BOARD: &str = "board";

/// A color with its opacity. The text is `#rrggbb` or `#rrggbbaa`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl FromStr for Color {
    type Err = ExportError;

    fn from_str(text: &str) -> Result<Color, ExportError> {
        let digits = text.strip_prefix('#').unwrap_or_default();
        let good = digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        let number = match digits.len() {
            6 if good => u32::from_str_radix(digits, 16).map(|rgb| rgb << 8 | 0xff),
            8 if good => u32::from_str_radix(digits, 16),
            _ => {
                let text = clean_line(text, 20);
                let problem = format!("\"{text}\" is not a color such as #b58863");
                return Err(ExportError::Value(problem));
            }
        };
        let [red, green, blue, alpha] = number.unwrap_or_default().to_be_bytes();
        Ok(Color {
            red,
            green,
            blue,
            alpha,
        })
    }
}

impl TryFrom<String> for Color {
    type Error = ExportError;

    fn try_from(text: String) -> Result<Color, ExportError> {
        text.parse()
    }
}

impl From<Color> for String {
    fn from(color: Color) -> String {
        color.to_string()
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)?;
        if self.alpha < 255 {
            write!(f, "{:02x}", self.alpha)?;
        }
        Ok(())
    }
}

/// The colors of a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub light: Color,
    pub dark: Color,
    pub last_move: Color,
    pub selected: Color,
    pub check: Color,
    /// The points on the squares where a piece can go.
    pub legal: Color,
    pub premove: Color,
    /// An arrow with the first brush.
    pub arrow: Color,
    /// A circle with the first brush.
    pub circle: Color,
}

/// One of the boards of the application.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    /// The piece set that agrees best with the board.
    pub pieces: String,
    /// With a picture, these are the mean colors of its squares.
    pub colors: Colors,
    /// The id of a [`BoardPicture`] to show in place of the plain squares.
    #[serde(default)]
    pub picture: Option<String>,
}

impl Board {
    pub fn all() -> Vec<Board> {
        serde_json::from_str(include_str!("../../../assets/boards.json"))
            .expect("a test reads the boards of the application")
    }
}

/// The six roles for the two sides, in the order of [`PieceSet::pieces`].
const ROLES: [(Role, char); 6] = [
    (Role::King, 'K'),
    (Role::Queen, 'Q'),
    (Role::Rook, 'R'),
    (Role::Bishop, 'B'),
    (Role::Knight, 'N'),
    (Role::Pawn, 'P'),
];

/// The pictures of the twelve pieces as SVG text.
#[derive(Clone, PartialEq, Eq)]
pub struct PieceSet {
    /// The name that a person sees.
    name: String,
    /// The name of a set of the application.
    id: Option<&'static str>,
    files: [Arc<str>; 12],
}

impl fmt::Debug for PieceSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PieceSet({})", self.name)
    }
}

macro_rules! piece_set {
    ($id:literal) => {
        [
            include_str!(concat!("../../../assets/pieces/", $id, "/wK.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/wQ.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/wR.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/wB.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/wN.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/wP.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/bK.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/bQ.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/bR.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/bB.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/bN.svg")),
            include_str!(concat!("../../../assets/pieces/", $id, "/bP.svg")),
        ]
    };
}

static PIECES: [(&str, &str, [&str; 12]); 18] = [
    ("classic", "Classic", piece_set!("classic")),
    ("print", "Print", piece_set!("print")),
    ("legion", "Legion", piece_set!("legion")),
    ("marble", "Marble", piece_set!("marble")),
    // These sets come from Lichess.
    ("merida", "Merida", piece_set!("merida")),
    ("mpchess", "MPChess", piece_set!("mpchess")),
    ("chessnut", "Chessnut", piece_set!("chessnut")),
    ("letter", "Letter", piece_set!("letter")),
    ("pirouetti", "Pirouetti", piece_set!("pirouetti")),
    ("pixel", "Pixel", piece_set!("pixel")),
    ("shapes", "Shapes", piece_set!("shapes")),
    ("rhosgfx", "RhosGFX", piece_set!("rhosgfx")),
    ("fantasy", "Fantasy", piece_set!("fantasy")),
    ("spatial", "Spatial", piece_set!("spatial")),
    ("celtic", "Celtic", piece_set!("celtic")),
    ("kiwen-suwi", "Kiwen-suwi", piece_set!("kiwen-suwi")),
    ("firi", "Firi", piece_set!("firi")),
    ("mono", "Mono", piece_set!("mono")),
];

impl PieceSet {
    /// The sets of the application.
    pub fn all() -> Vec<PieceSet> {
        let sets = PIECES.iter().map(|(id, name, files)| PieceSet {
            name: name.to_string(),
            id: Some(id),
            files: files.map(Arc::from),
        });
        sets.collect()
    }

    /// A set of the application by its id.
    pub fn find(id: &str) -> Option<PieceSet> {
        PieceSet::all().into_iter().find(|set| set.id == Some(id))
    }

    /// A set from twelve SVG files of a person. The set keeps the shapes
    /// only.
    pub fn own(
        name: &str,
        file: impl Fn(Piece) -> Result<Vec<u8>, ExportError>,
    ) -> Result<PieceSet, ExportError> {
        let mut files = Vec::with_capacity(12);
        for piece in PieceSet::pieces() {
            files.push(Arc::from(drawing::clean(&file(piece)?)?));
        }
        Ok(PieceSet {
            name: own_name(name)?,
            id: None,
            files: files.try_into().expect("there are twelve pieces"),
        })
    }

    /// Each piece one time.
    pub fn pieces() -> impl Iterator<Item = Piece> {
        let sides = [Side::White, Side::Black].into_iter();
        sides.flat_map(|color| ROLES.map(|(role, _)| Piece { color, role }))
    }

    /// The name of the file of a piece, for example `wK` for the white king.
    pub fn file_name(piece: Piece) -> String {
        let (_, letter) = ROLES[role_index(piece.role)];
        format!("{}{letter}", piece.color.fold_wb('w', 'b'))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The id of a set of the application, or `None` for an own set.
    pub fn id(&self) -> Option<&'static str> {
        self.id
    }

    /// The picture of a piece.
    pub fn svg(&self, piece: Piece) -> &str {
        &self.files[role_index(piece.role) + piece.color.fold_wb(0, 6)]
    }
}

fn role_index(role: Role) -> usize {
    ROLES
        .iter()
        .position(|(other, _)| *other == role)
        .unwrap_or(0)
}

pub fn own_name(name: &str) -> Result<String, ExportError> {
    let name = clean_line(name, NAME);
    if name.is_empty() {
        return Err(ExportError::Value("a name is necessary".to_string()));
    }
    Ok(name)
}

/// When a sound plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    Move,
    Capture,
    Check,
    End,
    LowTime,
}

impl Sound {
    pub const ALL: [Sound; 5] = [
        Sound::Move,
        Sound::Capture,
        Sound::Check,
        Sound::End,
        Sound::LowTime,
    ];
}

/// Five sounds as WAV files.
#[derive(Clone, PartialEq, Eq)]
pub struct SoundSet {
    name: String,
    id: Option<&'static str>,
    files: [Arc<[u8]>; 5],
}

impl fmt::Debug for SoundSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SoundSet({})", self.name)
    }
}

macro_rules! sound_set {
    ($id:literal) => {
        [
            include_bytes!(concat!("../../../assets/sounds/", $id, "/move.wav")),
            include_bytes!(concat!("../../../assets/sounds/", $id, "/capture.wav")),
            include_bytes!(concat!("../../../assets/sounds/", $id, "/check.wav")),
            include_bytes!(concat!("../../../assets/sounds/", $id, "/end.wav")),
            include_bytes!(concat!("../../../assets/sounds/", $id, "/low_time.wav")),
        ]
    };
}

static SOUNDS: [(&str, &str, [&[u8]; 5]); 6] = [
    ("wood", "Wood", sound_set!("wood")),
    ("glass", "Glass", sound_set!("glass")),
    // These sets come from Lichess.
    ("futuristic", "Futuristic", sound_set!("futuristic")),
    ("nes", "NES", sound_set!("nes")),
    ("piano", "Piano", sound_set!("piano")),
    ("sfx", "SFX", sound_set!("sfx")),
];

impl SoundSet {
    /// The sets of the application.
    pub fn all() -> Vec<SoundSet> {
        let sets = SOUNDS.iter().map(|(id, name, files)| SoundSet {
            name: name.to_string(),
            id: Some(id),
            files: files.map(Arc::from),
        });
        sets.collect()
    }

    /// A set of the application by its id.
    pub fn find(id: &str) -> Option<SoundSet> {
        SoundSet::all().into_iter().find(|set| set.id == Some(id))
    }

    /// A set from five WAV files of a person.
    pub fn own(
        name: &str,
        file: impl Fn(Sound) -> Result<Vec<u8>, ExportError>,
    ) -> Result<SoundSet, ExportError> {
        let mut files = Vec::with_capacity(5);
        for sound in Sound::ALL {
            files.push(Arc::from(wave::clean(&file(sound)?)?));
        }
        Ok(SoundSet {
            name: own_name(name)?,
            id: None,
            files: files.try_into().expect("there are five sounds"),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The id of a set of the application, or `None` for an own set.
    pub fn id(&self) -> Option<&'static str> {
        self.id
    }

    /// A sound as a WAV file.
    pub fn wav(&self, sound: Sound) -> &[u8] {
        &self.files[sound as usize]
    }
}

/// All that a person selects for the board. It is one file to share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub colors: Colors,
    /// A picture in place of the plain squares.
    pub picture: Option<BoardPicture>,
    pub pieces: PieceSet,
    pub sounds: SoundSet,
}

impl Default for Theme {
    /// The first board of the application.
    fn default() -> Theme {
        Theme::from_board(&Board::all()[0])
    }
}

/// The file of a theme.
#[derive(Serialize, Deserialize)]
struct File {
    kind: String,
    version: u32,
    name: String,
    colors: Colors,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    picture: Option<Set>,
    pieces: Set,
    sounds: Set,
}

/// The id of a set of the application, or the files of an own set.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Set {
    Own {
        name: String,
        files: BTreeMap<String, String>,
    },
    BuiltIn {
        id: String,
    },
}

impl Set {
    fn new(name: &str, id: Option<&str>, files: impl Iterator<Item = (String, String)>) -> Set {
        match id {
            Some(id) => Set::BuiltIn { id: id.to_string() },
            None => Set::Own {
                name: name.to_string(),
                files: files.collect(),
            },
        }
    }
}

impl Theme {
    /// A board of the application with the pieces that agree with it.
    pub fn from_board(board: &Board) -> Theme {
        let pieces = PieceSet::find(&board.pieces);
        Theme {
            name: board.name.clone(),
            colors: board.colors,
            picture: board.picture.as_deref().and_then(BoardPicture::find),
            pieces: pieces.unwrap_or_else(|| PieceSet::all().remove(0)),
            sounds: SoundSet::all().remove(0),
        }
    }

    /// The content of the file to share.
    pub fn to_file(&self) -> Result<Vec<u8>, ExportError> {
        let pieces = PieceSet::pieces().map(|piece| {
            let svg = self.pieces.svg(piece).to_string();
            (PieceSet::file_name(piece), svg)
        });
        let sounds = Sound::ALL.map(|sound| {
            let wav = BASE64_STANDARD.encode(self.sounds.wav(sound));
            (sound_name(sound), wav)
        });
        let picture = self.picture.as_ref().map(|picture| {
            let file = BASE64_STANDARD.encode(picture.file());
            let files = std::iter::once((BOARD.to_string(), file));
            Set::new(picture.name(), picture.id(), files)
        });
        let file = File {
            kind: KIND.to_string(),
            version: VERSION,
            name: own_name(&self.name)?,
            colors: self.colors,
            picture,
            pieces: Set::new(&self.pieces.name, self.pieces.id, pieces),
            sounds: Set::new(&self.sounds.name, self.sounds.id, sounds.into_iter()),
        };
        Ok(serde_json::to_vec_pretty(&file)?)
    }

    /// Reads a file from another person. The theme has no path, no link, and
    /// no script.
    pub fn from_file(file: &[u8]) -> Result<Theme, ExportError> {
        ExportError::limit("the theme", file.len(), LIMIT)?;
        check_kind(file, KIND, VERSION, "a theme of Imperator")?;
        let file: File = serde_json::from_slice(file)?;
        let unknown = |id: &str| {
            let id = clean_line(id, NAME);
            ExportError::Value(format!("this version has no set with the name \"{id}\""))
        };
        let missing = |name: &str| ExportError::Value(format!("the theme has no file {name}"));
        let pieces = match &file.pieces {
            Set::BuiltIn { id } => PieceSet::find(id).ok_or_else(|| unknown(id))?,
            Set::Own { name, files } => PieceSet::own(name, |piece| {
                let key = PieceSet::file_name(piece);
                let svg = files.get(&key).ok_or_else(|| missing(&key))?;
                Ok(svg.as_bytes().to_vec())
            })?,
        };
        let picture = file.picture.as_ref().map(|picture| match picture {
            Set::BuiltIn { id } => BoardPicture::find(id).ok_or_else(|| unknown(id)),
            Set::Own { name, files } => {
                let file = files.get(BOARD).ok_or_else(|| missing(BOARD))?;
                let damaged = |_| ExportError::Png("its text is damaged".to_string());
                BoardPicture::own(name, &BASE64_STANDARD.decode(file).map_err(damaged)?)
            }
        });
        let sounds = match &file.sounds {
            Set::BuiltIn { id } => SoundSet::find(id).ok_or_else(|| unknown(id))?,
            Set::Own { name, files } => SoundSet::own(name, |sound| {
                let key = sound_name(sound);
                let wav = files.get(&key).ok_or_else(|| missing(&key))?;
                let damaged = |_| ExportError::Sound("its text is damaged");
                BASE64_STANDARD.decode(wav).map_err(damaged)
            })?,
        };
        Ok(Theme {
            name: own_name(&file.name)?,
            colors: file.colors,
            picture: picture.transpose()?,
            pieces,
            sounds,
        })
    }
}

fn sound_name(sound: Sound) -> String {
    let name = match sound {
        Sound::Move => "move",
        Sound::Capture => "capture",
        Sound::Check => "check",
        Sound::End => "end",
        Sound::LowTime => "low_time",
    };
    name.to_string()
}

/// Reads the first fields of a shared file before all the others. Thus a file
/// of a newer version gives a clear message.
pub fn check_kind(
    file: &[u8],
    kind: &str,
    version: u32,
    what: &'static str,
) -> Result<(), ExportError> {
    #[derive(Deserialize)]
    struct Head {
        #[serde(default)]
        kind: String,
        #[serde(default)]
        version: u32,
    }
    let head: Head = serde_json::from_slice(file).map_err(|_| ExportError::Kind(what))?;
    if head.kind != kind {
        return Err(ExportError::Kind(what));
    }
    if head.version > version {
        return Err(ExportError::Newer);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const SHAPE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\">\
                         <path d=\"M1 1h7v7z\"/></svg>";

    fn own_theme() -> Theme {
        Theme {
            name: "Mine".to_string(),
            pieces: PieceSet::own("Shapes", |_| Ok(SHAPE.as_bytes().to_vec())).unwrap(),
            sounds: SoundSet::own("Noise", |_| Ok(wave::tests::file(8_000, 9))).unwrap(),
            ..Theme::default()
        }
    }

    fn changed(theme: &Theme, change: impl Fn(&mut Value)) -> Result<Theme, ExportError> {
        let mut file: Value = serde_json::from_slice(&theme.to_file().unwrap()).unwrap();
        change(&mut file);
        Theme::from_file(&serde_json::to_vec(&file).unwrap())
    }

    #[test]
    fn each_board_has_its_piece_set() {
        let boards = Board::all();
        for (index, board) in boards.iter().enumerate() {
            assert!(PieceSet::find(&board.pieces).is_some(), "{}", board.id);
            let same = boards.iter().position(|other| other.id == board.id);
            assert_eq!(same, Some(index), "{}", board.id);
        }
    }

    #[test]
    fn each_piece_set_draws_its_twelve_pieces() {
        for (id, _, _) in &PIECES {
            let set = PieceSet::find(id).unwrap();
            let pictures = PieceSet::pieces().map(|piece| {
                let png = drawing::svg_to_png(set.svg(piece), 48).unwrap();
                let pixels = drawing::read_png(&png, 48).unwrap();
                let full = pixels.pixels().iter().filter(|pixel| pixel.alpha() > 200);
                assert!(full.count() > 48 * 48 / 20, "{id} {piece:?}");
                png
            });
            let pictures: Vec<_> = pictures.collect();
            for (index, picture) in pictures.iter().enumerate() {
                assert!(!pictures[..index].contains(picture), "{id} {index}");
            }
        }
    }

    #[test]
    fn each_sound_set_has_usable_sounds() {
        for set in SoundSet::all() {
            for sound in Sound::ALL {
                assert!(wave::clean(set.wav(sound)).is_ok(), "{set:?} {sound:?}");
            }
        }
    }

    #[test]
    fn a_color_has_six_or_eight_digits() {
        for text in ["#b58863", "#00ff0080"] {
            assert_eq!(text.parse::<Color>().unwrap().to_string(), text);
        }
        for text in [
            "",
            "#",
            "b58863",
            "#b5886",
            "#b5886\u{e9}",
            "#+58863",
            "red;}",
        ] {
            assert!(text.parse::<Color>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_theme_is_the_same_after_a_round_trip() {
        let wood = Board::all()
            .into_iter()
            .find(|board| board.picture.is_some());
        let wood = Theme::from_board(&wood.unwrap());
        let picture = wood.picture.clone().unwrap();
        let file = String::from_utf8(wood.to_file().unwrap()).unwrap();
        assert!(file.len() < 2_000 && file.contains(picture.id().unwrap()));
        let mut own = own_theme();
        own.picture = Some(BoardPicture::own("Mine", picture.file()).unwrap());
        for theme in [Theme::default(), own_theme(), wood, own] {
            let file = theme.to_file().unwrap();
            assert_eq!(Theme::from_file(&file).unwrap(), theme);
        }
    }

    #[test]
    fn a_set_of_the_application_is_only_a_name_in_the_file() {
        let file = String::from_utf8(Theme::default().to_file().unwrap()).unwrap();
        assert!(file.len() < 2_000 && !file.contains("<svg"));
    }

    #[test]
    fn the_files_of_another_person_become_clean() {
        let theme = changed(&own_theme(), |file| {
            file["name"] = json!(" A\u{202e}\n\tB\0 ");
            file["pieces"]["files"]["wK"] = json!(SHAPE.replace(
                "<path",
                "<image href=\"/etc/passwd\" width=\"9\" height=\"9\"/><script>x()</script><path"
            ));
        })
        .unwrap();
        assert_eq!(theme.name, "A B");
        let king = theme.pieces.svg(Side::White.king());
        assert!(king.contains("<path") && !king.contains("passwd") && !king.contains("script"));
    }

    #[test]
    fn refuses_a_theme_that_is_not_correct() {
        let own = own_theme();
        type Change = fn(&mut Value);
        let refused: [(&str, Change); 11] = [
            ("another kind", |file| file["kind"] = json!("x")),
            ("a newer version", |file| file["version"] = json!(2)),
            ("no name", |file| file["name"] = json!(" \n")),
            ("a path for a set", |file| {
                file["pieces"] = json!({"id": "../../secret"})
            }),
            ("a path for a board", |file| {
                file["picture"] = json!({"id": "../boards/wood.jpg"})
            }),
            ("a bad board", |file| {
                file["picture"] = json!({"name": "a", "files": {"board": "AAAA"}})
            }),
            ("a bad color", |file| file["colors"]["light"] = json!("red")),
            ("no king", |file| {
                file["pieces"]["files"]
                    .as_object_mut()
                    .unwrap()
                    .remove("wK");
            }),
            ("a bad piece", |file| {
                file["pieces"]["files"]["wK"] = json!("<svg")
            }),
            ("a bad sound", |file| {
                file["sounds"]["files"]["move"] = json!("%%")
            }),
            ("no sound", |file| {
                file["sounds"]["files"]["move"] = json!("")
            }),
        ];
        for (what, change) in refused {
            assert!(changed(&own, change).is_err(), "{what}");
        }
        let newer = changed(&own, |file| file["version"] = json!(2));
        assert!(matches!(newer, Err(ExportError::Newer)));
        assert!(matches!(
            Theme::from_file(b"GIF89a"),
            Err(ExportError::Kind(_))
        ));
        assert!(Theme::from_file(&vec![b' '; LIMIT + 1]).is_err());
    }
}
