//! Finds the 64 squares in a picture of the screen.
//!
//! Where four squares meet, the top left and the bottom right one have the
//! same color, and the other two have the other color. A board has 49 of
//! these points at equal distances. Nothing else on a screen looks like this.

use std::collections::HashMap;

use image::RgbaImage;
use shakmaty::{Color, Square};

use crate::gray::Gray;

/// The place of the board in a picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub left: f32,
    pub top: f32,
    /// The width and the height of one square.
    pub width: f32,
    pub height: f32,
}

/// The distance of the four measured pixels from a point.
const REACH: usize = 3;
/// The smallest difference between a light and a dark square.
const CONTRAST: i32 = 12;
/// The size of one point where four squares meet, in pixels.
const AREA: std::ops::RangeInclusive<usize> = 9..=60;
/// The points of a board, and how many of them the function needs. Pieces,
/// highlights, and arrows cover some of them.
const INSIDE: usize = 7;
const ENOUGH: usize = 26;
const SMALLEST: f32 = 12.0;
/// A picture with more lines than this is not only a board, so the function
/// keeps the lines with the most points.
const LINES: usize = 80;

/// A point where four squares meet.
#[derive(Clone, Copy, Debug)]
struct Meeting {
    x: f32,
    y: f32,
    /// The square at the top left of the point is light.
    light: bool,
}

impl Grid {
    /// Finds the board with the most visible points.
    pub fn find(image: &RgbaImage) -> Option<Grid> {
        let points = meetings(&Gray::from(image));
        let mut near: HashMap<(i32, i32), Meeting> = HashMap::new();
        for p in &points {
            near.insert((p.x.round() as i32, p.y.round() as i32), *p);
        }
        let find = |x: f32, y: f32, light: bool| {
            let (x, y) = (x.round() as i32, y.round() as i32);
            (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
                .filter_map(|at| near.get(&at))
                .find(|p| p.light == light)
                .copied()
        };
        let columns = lines(points.iter().map(|p| p.x).collect());
        let rows = lines(points.iter().map(|p| p.y).collect());
        let mut best: Option<(f32, Vec<_>)> = None;
        for (index, &left) in columns.iter().enumerate() {
            for &right in &columns[index + 1..] {
                let size = (right - left) / (INSIDE - 1) as f32;
                if size < SMALLEST {
                    continue;
                }
                for &top in &rows {
                    let found: Vec<_> = (0..INSIDE * INSIDE)
                        .filter_map(|i| {
                            let (column, row) = (i % INSIDE, i / INSIDE);
                            let x = left + column as f32 * size;
                            let y = top + row as f32 * size;
                            // The top left square of a board is light for
                            // each of the two players.
                            find(x, y, (column + row) % 2 == 0).map(|p| (column, row, p))
                        })
                        .collect();
                    let better = |(best, points): &(f32, Vec<_>)| {
                        (found.len(), size) > (points.len(), *best)
                    };
                    if found.len() >= ENOUGH && best.as_ref().is_none_or(better) {
                        best = Some((size, found));
                    }
                }
            }
        }
        let (_, found) = best?;
        let (left, width) = fit(found.iter().map(|(column, _, p)| (*column, p.x)))?;
        let (top, height) = fit(found.iter().map(|(_, row, p)| (*row, p.y)))?;
        let grid = Grid {
            left: left - width,
            top: top - height,
            width,
            height,
        };
        grid.is_inside(image).then_some(grid)
    }

    fn is_inside(&self, image: &RgbaImage) -> bool {
        let (right, bottom) = (self.left + 8.0 * self.width, self.top + 8.0 * self.height);
        self.left > -1.0
            && self.top > -1.0
            && right < image.width() as f32 + 1.0
            && bottom < image.height() as f32 + 1.0
    }

    /// The same board in a picture that starts at some pixel of this one.
    pub fn relative(&self, left: f32, top: f32) -> Grid {
        Grid {
            left: self.left - left,
            top: self.top - top,
            ..*self
        }
    }

    /// The pixel in the middle of a square, if `bottom` has the near side.
    pub fn center(&self, square: Square, bottom: Color) -> (f32, f32) {
        let (column, row) = cell(square, bottom);
        (
            self.left + (column as f32 + 0.5) * self.width,
            self.top + (row as f32 + 0.5) * self.height,
        )
    }
}

/// The column and the row of a square on the screen, from the top left.
pub fn cell(square: Square, bottom: Color) -> (usize, usize) {
    let (file, rank) = (usize::from(square.file()), usize::from(square.rank()));
    bottom.fold_wb((file, 7 - rank), (7 - file, rank))
}

/// The points of the picture where four squares meet.
fn meetings(image: &Gray) -> Vec<Meeting> {
    let (width, height) = (image.width, image.height);
    if width <= 2 * REACH || height <= 2 * REACH {
        return Vec::new();
    }
    // 1 and -1 are the two colors of the top left square.
    let mut marks = vec![0_i8; width * height];
    for y in REACH..height - REACH {
        let (above, below) = (image.row(y - REACH), image.row(y + REACH));
        let marks = &mut marks[y * width + REACH..(y + 1) * width - REACH];
        for (x, mark) in marks.iter_mut().enumerate() {
            let [a, b, c, d] = [
                above[x],
                above[x + 2 * REACH],
                below[x],
                below[x + 2 * REACH],
            ]
            .map(i32::from);
            let cross = a + d - b - c;
            if cross.abs() / 2 - (a - d).abs() - (b - c).abs() >= CONTRAST {
                *mark = cross.signum() as i8;
            }
        }
    }
    let mut points = Vec::new();
    let mut open = Vec::new();
    for start in 0..marks.len() {
        let color = marks[start];
        if color == 0 {
            continue;
        }
        marks[start] = 0;
        open.push(start);
        let (mut area, mut x, mut y) = (0, 0, 0);
        while let Some(at) = open.pop() {
            area += 1;
            x += at % width;
            y += at / width;
            // A mark is never at the edge of the picture.
            for next in [at - 1, at + 1, at - width, at + width] {
                if marks[next] == color {
                    marks[next] = 0;
                    open.push(next);
                }
            }
        }
        if AREA.contains(&area) {
            // The middle of a pixel is half a pixel after its start.
            points.push(Meeting {
                x: x as f32 / area as f32 + 0.5,
                y: y as f32 / area as f32 + 0.5,
                light: color > 0,
            });
        }
    }
    points
}

/// The coordinates that two or more points share.
fn lines(mut values: Vec<f32>) -> Vec<f32> {
    values.sort_by(f32::total_cmp);
    let mut groups: Vec<(usize, f32)> = values
        .chunk_by(|a, b| b - a < 0.6)
        .filter(|group| group.len() >= 2)
        .map(|group| (group.len(), group.iter().sum::<f32>() / group.len() as f32))
        .collect();
    groups.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    groups.truncate(LINES);
    let mut lines: Vec<f32> = groups.into_iter().map(|(_, value)| value).collect();
    lines.sort_by(f32::total_cmp);
    lines
}

/// The line `start + index * step` that is nearest to the points.
fn fit(points: impl Iterator<Item = (usize, f32)>) -> Option<(f32, f32)> {
    let points: Vec<(f32, f32)> = points.map(|(index, value)| (index as f32, value)).collect();
    let count = points.len() as f32;
    let index = points.iter().map(|p| p.0).sum::<f32>() / count;
    let value = points.iter().map(|p| p.1).sum::<f32>() / count;
    let up: f32 = points.iter().map(|p| (p.0 - index) * (p.1 - value)).sum();
    let down: f32 = points.iter().map(|p| (p.0 - index).powi(2)).sum();
    (down > 0.0).then_some((value - up / down * index, up / down))
}

#[cfg(test)]
pub mod tests {
    use image::Rgba;

    use super::*;

    /// A picture with an empty board on a dark page.
    pub fn board(width: u32, height: u32, grid: Grid) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            let x = (x as f32 + 0.5 - grid.left) / grid.width;
            let y = (y as f32 + 0.5 - grid.top) / grid.height;
            let inside = (0.0..8.0).contains(&x) && (0.0..8.0).contains(&y);
            let value = match (x as usize + y as usize) % 2 {
                _ if !inside => 30,
                0 => 220,
                _ => 140,
            };
            Rgba([value, value, value, 255])
        })
    }

    fn check(grid: Grid) {
        let found = Grid::find(&board(900, 700, grid)).expect("there is a board");
        for (a, b) in [
            (found.left, grid.left),
            (found.top, grid.top),
            (found.left + 8.0 * found.width, grid.left + 8.0 * grid.width),
            (found.top + 8.0 * found.height, grid.top + 8.0 * grid.height),
        ] {
            assert!((a - b).abs() < 1.0, "{found:?} is not {grid:?}");
        }
    }

    #[test]
    fn finds_boards_of_many_sizes() {
        for size in [20.0, 33.0, 48.5, 61.25, 80.0] {
            check(Grid {
                left: 37.0,
                top: 21.0,
                width: size,
                height: size,
            });
        }
    }

    #[test]
    fn an_empty_screen_has_no_board() {
        assert_eq!(Grid::find(&RgbaImage::new(600, 600)), None);
        assert_eq!(Grid::find(&RgbaImage::new(3, 3)), None);
    }

    #[test]
    fn the_first_square_is_near_its_player() {
        assert_eq!(cell(Square::A1, Color::White), (0, 7));
        assert_eq!(cell(Square::A1, Color::Black), (7, 0));
        assert_eq!(cell(Square::H3, Color::White), (7, 5));
    }
}
