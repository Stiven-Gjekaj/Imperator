//! An opponent: a name, a picture, a level, and a style. It is one small file
//! that a person can share.

use std::fmt;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use serde::{Deserialize, Serialize};

use crate::theme::{check_kind, own_name};
use crate::{ExportError, clean, clean_line, drawing};

const KIND: &str = "imperator-opponent";
const VERSION: u32 = 1;
/// The bytes that the file and its picture can have.
const LIMIT: usize = 8 << 20;
const PICTURE: usize = 4 << 20;
/// The pixels on a side of a picture that a person gives, and of the picture
/// that the opponent keeps.
const LARGEST: u32 = 4_096;
const KEPT: u32 = 512;
const TEXT: usize = 500;
const OPENINGS: usize = 16;

/// The levels of the application, from the lowest to the highest.
const LEVELS: std::ops::RangeInclusive<u32> = 400..=3_000;

/// How the opponent selects its moves. Each value is from -100 to 100, and 0
/// changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    /// From "defend" to "attack".
    pub attack: i32,
    /// From "keep the pieces" to "exchange the pieces".
    pub exchange: i32,
    /// From "slow" to "fast".
    pub speed: i32,
}

/// The picture of an opponent. It has no path, no link, and no script.
#[derive(Clone, PartialEq, Eq)]
pub enum Portrait {
    Svg(Arc<str>),
    Png(Arc<[u8]>),
}

impl fmt::Debug for Portrait {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Portrait::Svg(svg) => write!(f, "Portrait::Svg({} bytes)", svg.len()),
            Portrait::Png(png) => write!(f, "Portrait::Png({} bytes)", png.len()),
        }
    }
}

impl Portrait {
    /// Reads an SVG or a PNG file of a person. A large PNG becomes smaller.
    pub fn from_file(file: &[u8]) -> Result<Portrait, ExportError> {
        ExportError::limit("the picture", file.len(), PICTURE)?;
        if !file.starts_with(b"\x89PNG\r\n\x1a\n") {
            return drawing::clean(file).map(|svg| Portrait::Svg(svg.into()));
        }
        let source = drawing::read_png(file, LARGEST)?;
        let largest = source.width().max(source.height());
        let scale = (KEPT as f32 / largest as f32).min(1.0);
        let side = |pixels: u32| ((pixels as f32 * scale).round() as u32).max(1);
        let mut target = drawing::pixmap(side(source.width()), side(source.height()))?;
        draw(&source, &mut target, 0.0, 0.0, scale);
        Ok(Portrait::Png(drawing::png(&target)?.into()))
    }

    /// The picture in the middle of a square box, as a PNG file.
    pub fn to_png(&self, size: u32) -> Result<Vec<u8>, ExportError> {
        let file = match self {
            Portrait::Svg(svg) => return drawing::svg_to_png(svg, size),
            Portrait::Png(file) => file,
        };
        let source = drawing::read_png(file, LARGEST)?;
        let mut target = drawing::pixmap(size, size)?;
        let (width, height) = (source.width() as f32, source.height() as f32);
        let scale = size as f32 / width.max(height);
        let free = |side: f32| (size as f32 - side * scale) / 2.0;
        draw(&source, &mut target, free(width), free(height), scale);
        drawing::png(&target)
    }
}

fn draw(source: &Pixmap, target: &mut Pixmap, x: f32, y: f32, scale: f32) {
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    // One large step jumps over pixels. So the picture first becomes smaller
    // in steps of a half.
    let mut half = None;
    let mut scale = scale;
    while scale < 0.5 {
        let source = half.as_ref().unwrap_or(source);
        let size = (source.width().div_ceil(2), source.height().div_ceil(2));
        let Some(mut next) = Pixmap::new(size.0, size.1) else {
            break;
        };
        let place = Transform::from_scale(0.5, 0.5);
        next.draw_pixmap(0, 0, source.as_ref(), &paint, place, None);
        half = Some(next);
        scale *= 2.0;
    }
    let source = half.as_ref().unwrap_or(source);
    let place = Transform::from_row(scale, 0.0, 0.0, scale, x, y);
    target.draw_pixmap(0, 0, source.as_ref(), &paint, place, None);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opponent {
    pub name: String,
    /// Some sentences about the opponent.
    pub text: String,
    /// A Lichess blitz rating.
    pub level: u32,
    pub style: Style,
    /// The names of openings from the Lichess list that the opponent prefers.
    pub openings: Vec<String>,
    pub portrait: Portrait,
}

/// The file of an opponent.
#[derive(Serialize, Deserialize)]
struct File {
    kind: String,
    version: u32,
    name: String,
    #[serde(default)]
    text: String,
    level: u32,
    #[serde(default)]
    style: Style,
    #[serde(default)]
    openings: Vec<String>,
    picture: Picture,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Picture {
    Svg(String),
    /// The bytes as base64.
    Png(String),
}

/// An opponent of the application in `assets/opponents.json`.
#[derive(Deserialize)]
struct BuiltIn {
    id: String,
    name: String,
    text: String,
    level: u32,
    style: Style,
    openings: Vec<String>,
}

macro_rules! portraits {
    ($($id:literal)*) => {
        [$(($id, include_str!(concat!("../../../assets/portraits/", $id, ".svg")))),*]
    };
}

static PORTRAITS: [(&str, &str); 8] =
    portraits!["pip" "tulla" "bruno" "vesna" "marek" "sabira" "corvin" "noctara"];

impl Opponent {
    /// The opponents of the application with their ids, from the lowest level
    /// to the highest level.
    pub fn all() -> Vec<(String, Opponent)> {
        let all: Vec<BuiltIn> =
            serde_json::from_str(include_str!("../../../assets/opponents.json"))
                .expect("a test reads the opponents of the application");
        let all = all.into_iter().map(|one| {
            let portrait = PORTRAITS.iter().find(|(id, _)| *id == one.id);
            let (_, svg) = portrait.expect("a test finds each portrait");
            let opponent = Opponent {
                name: one.name,
                text: one.text,
                level: one.level,
                style: one.style,
                openings: one.openings,
                portrait: Portrait::Svg(Arc::from(*svg)),
            };
            (one.id, opponent)
        });
        all.collect()
    }

    /// The content of the file to share. It fails when a value is not
    /// correct, so a person sees the problem before the file leaves.
    pub fn to_file(&self) -> Result<Vec<u8>, ExportError> {
        let opponent = self.clone().check()?;
        let file = File {
            kind: KIND.to_string(),
            version: VERSION,
            name: opponent.name,
            text: opponent.text,
            level: opponent.level,
            style: opponent.style,
            openings: opponent.openings,
            picture: match &opponent.portrait {
                Portrait::Svg(svg) => Picture::Svg(svg.to_string()),
                Portrait::Png(png) => Picture::Png(BASE64_STANDARD.encode(png)),
            },
        };
        Ok(serde_json::to_vec_pretty(&file)?)
    }

    /// Reads a file from another person.
    pub fn from_file(file: &[u8]) -> Result<Opponent, ExportError> {
        ExportError::limit("the opponent", file.len(), LIMIT)?;
        check_kind(file, KIND, VERSION, "an opponent of Imperator")?;
        let file: File = serde_json::from_slice(file)?;
        let portrait = match &file.picture {
            Picture::Svg(svg) => {
                drawing::clean(svg.as_bytes()).map(|svg| Portrait::Svg(svg.into()))
            }
            Picture::Png(text) => {
                let damaged = |_| ExportError::Png("its text is damaged".to_string());
                Portrait::from_file(&BASE64_STANDARD.decode(text).map_err(damaged)?)
            }
        };
        let opponent = Opponent {
            name: file.name,
            text: file.text,
            level: file.level,
            style: file.style,
            openings: file.openings,
            portrait: portrait?,
        };
        opponent.check()
    }

    /// Makes the texts clean and refuses the values that are not possible.
    fn check(mut self) -> Result<Opponent, ExportError> {
        self.name = own_name(&self.name)?;
        self.text = clean(&self.text, TEXT);
        if !LEVELS.contains(&self.level) {
            let (low, high) = (LEVELS.start(), LEVELS.end());
            let problem = format!("the level must be from {low} to {high}");
            return Err(ExportError::Value(problem));
        }
        let Style {
            attack,
            exchange,
            speed,
        } = self.style;
        if [attack, exchange, speed]
            .iter()
            .any(|value| !(-100..=100).contains(value))
        {
            let problem = "each style value must be from -100 to 100";
            return Err(ExportError::Value(problem.to_string()));
        }
        if self.openings.len() > OPENINGS {
            let problem = format!("an opponent can have {OPENINGS} openings at most");
            return Err(ExportError::Value(problem));
        }
        let names = self.openings.iter().map(|name| clean_line(name, 100));
        self.openings = names.filter(|name| !name.is_empty()).collect();
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const SHAPE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\">\
                         <script>x()</script><path d=\"M1 1h7v7z\"/></svg>";

    fn own() -> Opponent {
        Opponent {
            name: "Mine".to_string(),
            text: "Two\nlines".to_string(),
            level: 1_234,
            style: Style {
                attack: -100,
                exchange: 100,
                speed: 5,
            },
            openings: vec!["Dutch Defense".to_string()],
            portrait: Portrait::from_file(SHAPE.as_bytes()).unwrap(),
        }
    }

    fn red(width: u32, height: u32) -> Vec<u8> {
        let mut pixmap = Pixmap::new(width, height).unwrap();
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        pixmap.encode_png().unwrap()
    }

    #[test]
    fn the_application_has_eight_opponents() {
        let all = Opponent::all();
        assert_eq!(all.len(), PORTRAITS.len());
        assert!(all.is_sorted_by(|a, b| a.1.level < b.1.level));
        for (id, opponent) in all {
            assert_eq!(opponent.clone().check().unwrap(), opponent, "{id}");
            let png = opponent.portrait.to_png(64).unwrap();
            let pixmap = Pixmap::decode_png(&png).unwrap();
            assert!(
                pixmap.pixels().iter().all(|pixel| pixel.alpha() == 255),
                "{id}"
            );
        }
    }

    #[test]
    fn an_opponent_is_the_same_after_a_round_trip() {
        let mut opponent = own();
        assert_eq!(
            Opponent::from_file(&opponent.to_file().unwrap()).unwrap(),
            opponent
        );
        opponent.portrait = Portrait::from_file(&red(30, 20)).unwrap();
        assert_eq!(
            Opponent::from_file(&opponent.to_file().unwrap()).unwrap(),
            opponent
        );
    }

    #[test]
    fn a_picture_becomes_clean_and_small() {
        let Portrait::Svg(svg) = own().portrait else {
            panic!("the picture is an SVG file");
        };
        assert!(!svg.contains("script") && svg.contains("<path"));
        let portrait = Portrait::from_file(&red(2_000, 1_000)).unwrap();
        let Portrait::Png(png) = &portrait else {
            panic!("the picture is a PNG file");
        };
        let kept = Pixmap::decode_png(png).unwrap();
        assert_eq!((kept.width(), kept.height()), (512, 256));
        let middle = kept.pixel(256, 128).unwrap();
        assert_eq!((middle.red(), middle.alpha()), (255, 255));
        // The box is a square, so it has free space above.
        let square = Pixmap::decode_png(&portrait.to_png(100).unwrap()).unwrap();
        assert_eq!(square.pixel(50, 5).unwrap().alpha(), 0);
        assert_eq!(square.pixel(50, 50).unwrap().red(), 255);
        // A small file can say that it has very many pixels.
        let mut large = red(8, 8);
        large[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        assert!(Portrait::from_file(&large).is_err());
        assert!(Portrait::from_file(b"\x89PNG\r\n\x1a\n").is_err());
        assert!(Portrait::from_file(b"GIF89a").is_err());
    }

    #[test]
    fn refuses_an_opponent_that_is_not_correct() {
        let file = own().to_file().unwrap();
        type Change = fn(&mut Value);
        let refused: [(&str, Change); 8] = [
            ("another kind", |file| {
                file["kind"] = json!("imperator-theme")
            }),
            ("a newer version", |file| file["version"] = json!(2)),
            ("no name", |file| file["name"] = json!("\u{202e} ")),
            ("a low level", |file| file["level"] = json!(399)),
            ("a high level", |file| file["level"] = json!(3_001)),
            ("a bad style", |file| file["style"]["speed"] = json!(101)),
            ("a path", |file| file["picture"] = json!("/etc/passwd")),
            ("many openings", |file| {
                file["openings"] = json!(vec!["a"; 17])
            }),
        ];
        for (what, change) in refused {
            let mut file: Value = serde_json::from_slice(&file).unwrap();
            change(&mut file);
            let file = serde_json::to_vec(&file).unwrap();
            assert!(Opponent::from_file(&file).is_err(), "{what}");
        }
        assert!(Opponent { level: 0, ..own() }.to_file().is_err());
    }
}
