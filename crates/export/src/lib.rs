//! Writes positions, games, and reviews to files.
//!
//! - [`Theme`] has the colors, the pieces, and the sounds. It is one file that
//!   a person can share.
//! - [`Picture`] writes a position as SVG or PNG.
//! - [`Film`] writes a game as GIF or as a video.
//! - [`ReviewPage`] writes the review of a game as one HTML file.
//! - [`Opponent`] has a name, a picture, a level, and a style. It is a file to
//!   share too.
//!
//! Data from a file is never a path, and each part has a size limit.

mod animation;
mod drawing;
mod error;
mod film;
mod mp4;
mod opponent;
mod page;
mod picture;
mod texture;
mod theme;
mod video;
mod wave;

pub use drawing::svg_to_png;
pub use error::ExportError;
pub use film::Film;
pub use opponent::{Opponent, Portrait, Style};
pub use page::ReviewPage;
pub use picture::Picture;
pub use texture::BoardPicture;
pub use theme::{Board, Color, Colors, PieceSet, Sound, SoundSet, Theme};

/// Text from a file for one line: no control signs, no signs that turn the
/// direction of the text, and not too long.
fn clean_line(text: &str, limit: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    clean(&words.join(" "), limit)
}

/// Text from a file. It can have more than one line.
fn clean(text: &str, limit: usize) -> String {
    let bad = |c: &char| {
        (c.is_control() && *c != '\n')
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let text: String = text.chars().filter(|c| !bad(c)).take(limit).collect();
    text.trim().to_string()
}
