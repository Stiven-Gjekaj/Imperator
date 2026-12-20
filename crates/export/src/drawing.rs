//! Reads SVG text in a safe way and paints it.

use std::sync::{Arc, OnceLock};

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use resvg::usvg::{self, ImageHrefResolver, Options, Tree, WriteOptions, fontdb};

use crate::ExportError;

/// The largest SVG file that a person can give.
pub const LIMIT: usize = 512 << 10;
/// The largest side of a PNG file in pixels.
pub const LARGEST: u32 = 8_192;
/// The elements that can be inside each other.
const DEPTH: usize = 64;

pub const FONT: &str = "DejaVu Sans";
static FONT_FILE: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans.ttf");

/// The font of the application. A text in another script, for example in
/// Chinese, also gets the fonts of the system.
fn fonts(text: &str) -> Arc<fontdb::Database> {
    static OWN: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    static ALL: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    let load = |system: bool| {
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(FONT_FILE.to_vec());
        if system {
            fonts.load_system_fonts();
        }
        Arc::new(fonts)
    };
    // The font has Latin, Greek, Cyrillic, Armenian, Hebrew, and Arabic, and
    // the signs before the Chinese characters.
    let known = |c: char| matches!(c, '\0'..='\u{6ff}' | '\u{1e00}'..='\u{2bff}');
    if text.chars().all(known) {
        OWN.get_or_init(|| load(false)).clone()
    } else {
        ALL.get_or_init(|| load(true)).clone()
    }
}

/// Reads SVG text. It never opens another file, and a picture in the SVG does
/// not show.
pub fn parse(svg: &str) -> Result<Tree, ExportError> {
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        font_family: FONT.to_string(),
        fontdb: fonts(svg),
        ..Options::default()
    };
    Tree::from_str(svg, &options).map_err(|error| ExportError::Svg(error.to_string()))
}

/// Makes a new SVG file from the file of a person. The new file has only
/// shapes: no script, no link, no other file, and no text.
pub fn clean(svg: &[u8]) -> Result<String, ExportError> {
    let bad = |problem: &str| ExportError::Svg(problem.to_string());
    ExportError::limit("the SVG file", svg.len(), LIMIT)?;
    let svg = std::str::from_utf8(svg).map_err(|_| bad("it is not text"))?;
    if svg.contains("<!ENTITY") {
        return Err(bad("it has an entity"));
    }
    // The reader calls itself for each level, so the levels need a limit.
    let mut depth = 0usize;
    for tag in svg.split('<').skip(1) {
        let closes = tag.split('>').next().is_some_and(|tag| tag.ends_with('/'));
        if tag.starts_with('/') {
            depth = depth.saturating_sub(1);
        } else if !closes && !tag.starts_with(['!', '?']) {
            depth += 1;
        }
        if depth > DEPTH {
            return Err(bad("it has too many levels"));
        }
        // An element that uses other elements can make millions of them.
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .next();
        let name = name.unwrap_or_default().rsplit(':').next();
        if matches!(name, Some("use" | "filter" | "pattern" | "foreignObject")) {
            let name = name.unwrap_or_default();
            return Err(bad(&format!("the element \"{name}\" is not possible here")));
        }
    }
    let tree = parse(svg)?;
    if !tree.root().has_children() {
        return Err(bad("it has no shape"));
    }
    let clean = tree.to_string(&WriteOptions {
        coordinates_precision: 4,
        indent: usvg::Indent::None,
        ..WriteOptions::default()
    });
    ExportError::limit("the SVG file", clean.len(), LIMIT * 2)?;
    Ok(clean)
}

/// Paints a tree into a square, in its middle and with its own shape.
pub fn paint(tree: &Tree, target: &mut Pixmap, x: f32, y: f32, side: f32) {
    let size = tree.size();
    let scale = side / size.width().max(size.height());
    let x = x + (side - size.width() * scale) / 2.0;
    let y = y + (side - size.height() * scale) / 2.0;
    let place = Transform::from_row(scale, 0.0, 0.0, scale, x, y);
    resvg::render(tree, place, &mut target.as_mut());
}

pub fn pixmap(width: u32, height: u32) -> Result<Pixmap, ExportError> {
    if width.max(height) > LARGEST {
        let problem = format!("a picture cannot have more than {LARGEST} pixels on a side");
        return Err(ExportError::Value(problem));
    }
    let none = || ExportError::Value("a picture needs one pixel or more".to_string());
    Pixmap::new(width, height).ok_or_else(none)
}

pub fn png(pixmap: &Pixmap) -> Result<Vec<u8>, ExportError> {
    let problem = |error| ExportError::Value(format!("cannot make the PNG file: {error}"));
    pixmap.encode_png().map_err(problem)
}

/// Reads a PNG file of a person. The size is in the first part of the file, so
/// a small file with very many pixels needs no memory.
pub fn read_png(file: &[u8], largest: u32) -> Result<Pixmap, ExportError> {
    let bad = |problem: &str| ExportError::Png(problem.to_string());
    let side = |at: usize| {
        let bytes = file.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    let (Some(width), Some(height)) = (side(16), side(20)) else {
        return Err(bad("it is too short"));
    };
    if width.max(height) > largest {
        return Err(bad(&format!("it has more than {largest} pixels on a side")));
    }
    Pixmap::decode_png(file).map_err(|error| bad(&error.to_string()))
}

/// Draws a picture with another scale.
pub fn draw(source: &Pixmap, target: &mut Pixmap, x: f32, y: f32, scale: f32) {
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

/// A picture with another number of pixels on each side.
pub fn resize(source: &Pixmap, size: u32) -> Result<Pixmap, ExportError> {
    let mut target = pixmap(size, size)?;
    draw(
        source,
        &mut target,
        0.0,
        0.0,
        size as f32 / source.width() as f32,
    );
    Ok(target)
}

/// Paints an SVG text as a PNG file with a square box, for example a piece, a
/// portrait, or the icon.
pub fn svg_to_png(svg: &str, size: u32) -> Result<Vec<u8>, ExportError> {
    let mut target = pixmap(size, size)?;
    paint(&parse(svg)?, &mut target, 0.0, 0.0, size as f32);
    png(&target)
}

/// Text inside an element or an attribute of SVG and HTML.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(content: &str) -> Vec<u8> {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" \
             xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 10 10\">{content}</svg>"
        )
        .into_bytes()
    }

    #[test]
    fn a_clean_file_has_only_shapes() {
        let clean_file = clean(&svg(
            "<script>alert(1)</script><style>@import url(http://a.b/c.css);\
             rect{fill:url(http://a.b/d)}</style>\
             <image href=\"/etc/passwd\" width=\"5\" height=\"5\"/>\
             <image href=\"data:image/png;base64,AAAA\" width=\"5\" height=\"5\"/>\
             <a href=\"http://a.b\"><circle r=\"5\" onclick=\"alert(1)\" fill=\"red\"/></a>\
             <text>secret</text>",
        ))
        .unwrap();
        for word in [
            "script", "http://a", "passwd", "image", "onclick", "alert", "secret",
        ] {
            assert!(!clean_file.contains(word), "{word}: {clean_file}");
        }
        assert!(clean_file.contains("#ff0000"), "{clean_file}");
        assert!(clean(clean_file.as_bytes()).is_ok());
    }

    #[test]
    fn refuses_files_that_can_stop_the_program() {
        let deep = "<g>".repeat(50_000);
        let many: String = (1..60)
            .map(|n| {
                format!(
                    "<g id=\"a{n}\"><use href=\"#a{0}\"/><use href=\"#a{0}\"/></g>",
                    n - 1
                )
            })
            .collect();
        let many = format!("<g id=\"a0\"><path d=\"M0 0h9\"/></g>{many}");
        let refused = [
            svg(&deep),
            svg(&many),
            svg("<svg:use/>"),
            svg(""),
            b"<!DOCTYPE svg [<!ENTITY a \"b\">]><svg/>".to_vec(),
            b"not a picture".to_vec(),
            vec![0xff, 0xfe],
            vec![b' '; LIMIT + 1],
        ];
        for (index, file) in refused.iter().enumerate() {
            assert!(clean(file).is_err(), "{index}");
        }
    }

    #[test]
    fn paints_a_text_in_each_script() {
        let text = |text: &str| {
            let text = format!("<text y=\"8\" font-size=\"8\">{text}</text>");
            String::from_utf8(svg(&text)).unwrap()
        };
        let empty = svg_to_png(&text(""), 40).unwrap();
        assert_ne!(svg_to_png(&text("Ж"), 40).unwrap(), empty);
    }

    #[test]
    fn a_png_has_size_limits() {
        let shape = String::from_utf8(svg("<path d=\"M0 0h9v9\"/>")).unwrap();
        assert!(svg_to_png(&shape, 0).is_err());
        assert!(svg_to_png(&shape, LARGEST + 1).is_err());
        assert!(svg_to_png(&shape, 16).unwrap().starts_with(b"\x89PNG"));
    }
}
