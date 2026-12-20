//! The pictures of the pieces of one theme.
//!
//! The first position of a game shows each piece. Most pieces are on a light
//! and on a dark square, so the function can calculate how much of the square
//! each pixel shows. Then a template works on each color of a square, and
//! also on a highlight.

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use shakmaty::{Board, Color, Piece, Role, Square};

use crate::Grid;
use crate::patch::{Patch, Rgb, SIDE, SIZE, patches};

#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    #[error("cannot read or write {path}")]
    File {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
    #[error("cannot make the folder {path}")]
    Folder {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0} does not have {SIDE} x {SIDE} pixels")]
    Size(PathBuf),
    #[error("the picture does not show the first position of a game")]
    NotTheFirstPosition,
}

/// One piece without its square.
#[derive(Clone, Debug, PartialEq)]
struct Template {
    piece: Piece,
    /// The color of the piece, multiplied by its part of the pixel.
    own: Patch,
    /// The part of the square that each pixel shows, from 0 to 1.
    rest: [f32; SIZE],
}

/// The pieces of one theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Templates(Vec<Template>);

/// The largest difference that one pixel counts. A pixel under an arrow or a
/// label then has no large effect.
const CAP: f32 = 48.0;
/// A square with a larger mean difference is not a piece that the program
/// knows.
const LIMIT: f32 = 30.0;
/// The width of the edge of a square, where no piece is.
const EDGE: usize = 2;
/// A label is in a corner of a square. It has this size at most.
const CORNER: usize = 6;
/// The smallest difference between a piece and its square.
const VISIBLE: f32 = 6.0;

impl Templates {
    /// Cuts the pieces out of a picture of the first position. Returns them
    /// with the color at the bottom of the screen.
    pub fn cut(image: &RgbaImage, grid: &Grid) -> Result<(Templates, Color), TemplateError> {
        let seen = patches(image, grid, Color::White);
        let bright = |rank: usize| -> f32 {
            let all = &seen[rank * 8..rank * 8 + 8];
            all.as_flattened().as_flattened().iter().sum()
        };
        let bottom = Color::from_white(bright(0) + bright(1) > bright(6) + bright(7));
        let seen = patches(image, grid, bottom);
        // The squares c3 to f6 have no piece and no label.
        let empty = |light: bool| -> Patch {
            let squares: Vec<&Patch> = Square::ALL
                .iter()
                .filter(|s| (2..6).contains(&usize::from(s.file())))
                .filter(|s| (2..6).contains(&usize::from(s.rank())))
                .filter(|s| s.is_light() == light)
                .map(|s| &seen[usize::from(*s)])
                .collect();
            mean(&squares)
        };
        let (light, dark) = (empty(true), empty(false));
        let first = Board::default();
        let mut templates = Vec::new();
        for color in Color::ALL {
            for role in Role::ALL {
                let piece = Piece { color, role };
                let on = |light: bool| -> Option<Patch> {
                    let squares = first.by_piece(piece).into_iter();
                    let squares = squares.filter(|s| s.is_light() == light);
                    let found: Vec<&Patch> = squares.map(|s| &seen[usize::from(s)]).collect();
                    (!found.is_empty()).then(|| mean(&found))
                };
                templates.push(match (on(true), on(false)) {
                    (Some(a), Some(b)) => from_two(piece, &a, &light, &b, &dark),
                    (Some(a), None) => from_one(piece, &a, &light),
                    (None, Some(b)) => from_one(piece, &b, &dark),
                    (None, None) => return Err(TemplateError::NotTheFirstPosition),
                });
            }
        }
        let templates = Templates(templates);
        if templates.read(&seen).as_ref() != Ok(&first) {
            return Err(TemplateError::NotTheFirstPosition);
        }
        Ok((templates, bottom))
    }

    /// Reads all squares. The error is a square that shows something else.
    pub fn read(&self, patches: &[Patch]) -> Result<Board, Square> {
        let mut board = Board::empty();
        for (square, patch) in Square::ALL.into_iter().zip(patches) {
            if let Some(piece) = self.piece(patch).ok_or(square)? {
                board.set_piece_at(square, piece);
            }
        }
        Ok(board)
    }

    /// The piece on a square. The outer `None` is a square that shows
    /// something else.
    pub(crate) fn piece(&self, patch: &Patch) -> Option<Option<Piece>> {
        let ground = ground(patch);
        let mut best = (empty(patch, ground), None);
        for template in &self.0 {
            let loss = template.loss(patch, ground);
            if loss < best.0 {
                best = (loss, Some(template.piece));
            }
        }
        (best.0 <= LIMIT).then_some(best.1)
    }

    /// Writes one PNG file for each piece.
    pub fn save(&self, folder: &Path) -> Result<(), TemplateError> {
        std::fs::create_dir_all(folder).map_err(|source| TemplateError::Folder {
            path: folder.into(),
            source,
        })?;
        for template in &self.0 {
            let mut image = RgbaImage::new(SIDE as u32, SIDE as u32);
            for (i, pixel) in image.pixels_mut().enumerate() {
                let part = 1.0 - template.rest[i];
                let [r, g, b] = template.own[i].map(|own| own / part.max(0.001));
                *pixel = Rgba([r, g, b, part * 255.0].map(|v| v.round().clamp(0.0, 255.0) as u8));
            }
            let path = file(folder, template.piece);
            image
                .save(&path)
                .map_err(|source| TemplateError::File { path, source })?;
        }
        Ok(())
    }

    pub fn load(folder: &Path) -> Result<Templates, TemplateError> {
        let mut templates = Vec::new();
        for color in Color::ALL {
            for role in Role::ALL {
                let piece = Piece { color, role };
                let path = file(folder, piece);
                let image = match image::open(&path) {
                    Ok(image) => image.into_rgba8(),
                    Err(source) => return Err(TemplateError::File { path, source }),
                };
                if image.dimensions() != (SIDE as u32, SIDE as u32) {
                    return Err(TemplateError::Size(path));
                }
                let pixels = image.as_raw().as_chunks::<4>().0;
                let part = |i: usize| f32::from(pixels[i][3]) / 255.0;
                templates.push(Template {
                    piece,
                    own: std::array::from_fn(|i| {
                        std::array::from_fn(|c| f32::from(pixels[i][c]) * part(i))
                    }),
                    rest: std::array::from_fn(|i| 1.0 - part(i)),
                });
            }
        }
        Ok(Templates(templates))
    }
}

fn file(folder: &Path, piece: Piece) -> PathBuf {
    let color = piece.color.fold_wb("white", "black");
    let role = format!("{:?}", piece.role).to_lowercase();
    folder.join(format!("{color}-{role}.png"))
}

fn mean(patches: &[&Patch]) -> Patch {
    let count = patches.len() as f32;
    std::array::from_fn(|i| {
        std::array::from_fn(|c| patches.iter().map(|p| p[i][c]).sum::<f32>() / count)
    })
}

/// The difference of two colors, from 0 to `CAP`.
fn loss(a: Rgb, b: Rgb) -> f32 {
    let sum = (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs();
    (sum / 3.0).min(CAP)
}

impl Template {
    /// The mean difference between a square and this piece on a square of one
    /// color.
    fn loss(&self, patch: &Patch, ground: Rgb) -> f32 {
        let pixels = patch.iter().zip(&self.own).zip(&self.rest);
        let losses = pixels
            .map(|((p, own), rest)| loss(*p, std::array::from_fn(|c| own[c] + rest * ground[c])));
        losses.sum::<f32>() / SIZE as f32
    }
}

/// The mean difference between a square and an empty square.
fn empty(patch: &Patch, ground: Rgb) -> f32 {
    patch.iter().map(|p| loss(*p, ground)).sum::<f32>() / SIZE as f32
}

/// The color of the square behind a piece: the middle value of its edge.
fn ground(patch: &Patch) -> Rgb {
    std::array::from_fn(|c| {
        let edge = (0..SIZE).filter(|&i| is_edge(i));
        let mut edge: Vec<f32> = edge.map(|i| patch[i][c]).collect();
        let middle = edge.len() / 2;
        *edge.select_nth_unstable_by(middle, f32::total_cmp).1
    })
}

/// The outermost pixels can show the next square, because a browser moves each
/// square to a full pixel. So the edge starts at the second pixel.
fn is_edge(i: usize) -> bool {
    let (x, y) = (i % SIDE, i / SIDE);
    let distance = x.min(y).min(SIDE - 1 - x).min(SIDE - 1 - y);
    (1..=EDGE).contains(&distance)
}

fn is_corner(i: usize) -> bool {
    let outside = |v: usize| !(CORNER..SIDE - CORNER).contains(&v);
    outside(i % SIDE) && outside(i / SIDE)
}

/// The template of a piece that is on a light and on a dark square.
fn from_two(piece: Piece, a: &Patch, light: &Patch, b: &Patch, dark: &Patch) -> Template {
    let rest: [f32; SIZE] = std::array::from_fn(|i| {
        let sum = |a: &Patch, b: &Patch| (0..3).map(|c| a[i][c] - b[i][c]).sum::<f32>();
        let part = (sum(a, b) / sum(light, dark).max(1.0)).clamp(0.0, 1.0);
        if is_corner(i) || part > 0.95 {
            1.0
        } else {
            part
        }
    });
    let own = std::array::from_fn(|i| {
        std::array::from_fn(|c| {
            let squares = rest[i] * (light[i][c] + dark[i][c]);
            let own = (a[i][c] + b[i][c] - squares) / 2.0;
            if rest[i] == 1.0 { 0.0 } else { own.max(0.0) }
        })
    });
    Template { piece, own, rest }
}

/// The template of a king or a queen, which is on one square only. A pixel
/// with the color of the square is not a part of the piece.
fn from_one(piece: Piece, seen: &Patch, square: &Patch) -> Template {
    let same = |i: usize| (0..3).all(|c| (seen[i][c] - square[i][c]).abs() < VISIBLE);
    let mut rest: [f32; SIZE] =
        std::array::from_fn(|i| f32::from(u8::from(is_corner(i) || same(i))));
    let near = |i: usize| {
        let (x, y) = ((i % SIDE) as isize, (i / SIDE) as isize);
        (-1..=1)
            .flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
            .filter(|(x, y)| (0..SIDE as isize).contains(x) && (0..SIDE as isize).contains(y))
            .map(|(x, y)| y as usize * SIDE + x as usize)
    };
    let piece_only: [bool; SIZE] = std::array::from_fn(|i| near(i).all(|n| rest[n] == 0.0));
    let mut colors: Vec<Rgb> = (0..SIZE)
        .filter(|&i| rest[i] == 0.0)
        .map(|i| seen[i])
        .collect();
    colors.sort_by(|a, b| a.iter().sum::<f32>().total_cmp(&b.iter().sum()));
    let mut own = *seen;
    for i in 0..SIZE {
        if rest[i] == 1.0 {
            own[i] = [0.0; 3];
            continue;
        }
        if piece_only[i] {
            continue;
        }
        // A pixel at the edge of the piece shows a part of the square. The
        // color of the piece is the color of the full pixels near it. A thin
        // line has no full pixel, and an outline has a different color than
        // the full pixels near it. Its color is then the darkest or the
        // brightest one of the piece.
        let full: Vec<&Rgb> = near(i)
            .filter(|&n| piece_only[n])
            .map(|n| &seen[n])
            .collect();
        let full = (!full.is_empty()).then(|| average(&full));
        let choices = full.iter().chain(colors.first()).chain(colors.last());
        let (error, part) = choices
            .map(|color| part(seen[i], square[i], *color))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 1.0));
        // No mix gives this pixel, so it shows the piece only.
        let part = if error < VISIBLE { part } else { 1.0 };
        rest[i] = 1.0 - part;
        own[i] = std::array::from_fn(|c| (seen[i][c] - rest[i] * square[i][c]).max(0.0));
    }
    Template { piece, own, rest }
}

fn average(colors: &[&Rgb]) -> Rgb {
    let count = colors.len() as f32;
    std::array::from_fn(|c| colors.iter().map(|p| p[c]).sum::<f32>() / count)
}

/// How much of `color` is in a pixel on a square, from 0 to 1. The first
/// number is the error of the answer.
fn part(seen: Rgb, square: Rgb, color: Rgb) -> (f32, f32) {
    let (mut up, mut down) = (0.0, 0.0);
    for c in 0..3 {
        up += (seen[c] - square[c]) * (color[c] - square[c]);
        down += (color[c] - square[c]).powi(2);
    }
    let part = (up / down.max(1.0)).clamp(0.0, 1.0);
    let mix = std::array::from_fn(|c| part * color[c] + (1.0 - part) * square[c]);
    (loss(seen, mix), part)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bright piece with a dark outline keeps its outline, also where the
    /// outline touches the full pixels.
    #[test]
    fn a_piece_on_one_square_shows_its_own_square_again() {
        let square = [[180.0, 139.0, 168.0]; SIZE];
        let seen: Patch = std::array::from_fn(|i| {
            let (x, y) = ((i % SIDE) as f32 - 15.5, (i / SIDE) as f32 - 15.5);
            match (x * x + y * y).sqrt() {
                far if far > 10.0 => square[i],
                far if far > 9.0 => [96.0, 91.0, 92.0],
                _ => [235.0, 232.0, 228.0],
            }
        });
        let piece = Color::White.king();
        let template = from_one(piece, &seen, &square);
        assert!(template.loss(&seen, square[0]) < 1.0);
    }
}
