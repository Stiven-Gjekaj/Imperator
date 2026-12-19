//! One square of the board as a small picture.

use image::RgbaImage;
use shakmaty::Color;

use crate::grid::{Grid, cell};

/// The width and the height of a patch.
pub const SIDE: usize = 32;
pub const SIZE: usize = SIDE * SIDE;

/// The red, green, and blue part of a color, from 0 to 255.
pub type Rgb = [f32; 3];

/// The colors of a square.
///
/// The brightness is not enough. A dark king and the red square of a check
/// have the same brightness.
pub type Patch = [Rgb; SIZE];

/// Makes the 64 patches of a board. The index is the index of the square.
pub fn patches(image: &RgbaImage, grid: &Grid, bottom: Color) -> Vec<Patch> {
    shakmaty::Square::ALL
        .iter()
        .map(|&square| {
            let (column, row) = cell(square, bottom);
            patch(
                image,
                grid.left + column as f32 * grid.width,
                grid.top + row as f32 * grid.height,
                grid,
            )
        })
        .collect()
}

/// Each pixel of a patch is the mean of the part of the picture that it
/// covers. The function also counts the parts of a pixel, because a square of
/// 44 pixels has no exact pixel for each of the 32 steps.
fn patch(image: &RgbaImage, left: f32, top: f32, grid: &Grid) -> Patch {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let pixels = image.as_raw().as_chunks::<4>().0;
    let step = (grid.width / SIDE as f32, grid.height / SIDE as f32);
    let first = (left.max(0.0) as usize).min(width - 1);
    let end = ((left + grid.width).ceil().max(0.0) as usize).clamp(first + 1, width);
    // The start and the end of each step, as an index and a part.
    let edges: [(usize, f32); SIDE + 1] = std::array::from_fn(|i| {
        let at = left + i as f32 * step.0 - first as f32;
        let at = at.clamp(0.0, (end - first) as f32);
        let index = (at as usize).min(end - first - 1);
        (index, at - index as f32)
    });
    let mut patch = [[0.0; 3]; SIZE];
    for (index, line) in patch.as_chunks_mut::<SIDE>().0.iter_mut().enumerate() {
        let start = top + index as f32 * step.1;
        let stop = start + step.1;
        let rows = start.max(0.0) as usize..(stop.ceil().max(0.0) as usize).min(height);
        let mut total = 0.0;
        for y in rows {
            let weight = stop.min(y as f32 + 1.0) - start.max(y as f32);
            if weight <= 0.0 {
                continue;
            }
            total += weight;
            let row = &pixels[y * width + first..y * width + end];
            let (mut at, mut sum) = (0, [0_u32; 3]);
            // The sum of the pixels before each edge.
            let mut before = [0.0; 3];
            for (i, &(index, part)) in edges.iter().enumerate() {
                for pixel in &row[at..index] {
                    for (sum, &value) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(value);
                    }
                }
                at = index;
                let here = std::array::from_fn(|c| sum[c] as f32 + part * f32::from(row[index][c]));
                if i > 0 {
                    for c in 0..3 {
                        line[i - 1][c] += weight * (here[c] - before[c]);
                    }
                }
                before = here;
            }
        }
        let scale = 1.0 / (total * step.0).max(f32::EPSILON);
        line.as_flattened_mut()
            .iter_mut()
            .for_each(|value| *value *= scale);
    }
    patch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::tests::board;

    #[test]
    fn a_patch_shows_its_own_square_only() {
        let grid = Grid {
            left: 10.0,
            top: 20.0,
            width: 45.0,
            height: 45.0,
        };
        let image = board(400, 400, grid);
        let patches = patches(&image, &grid, Color::White);
        // The square a1 is dark, and the square b1 is light.
        assert!(
            patches[0]
                .as_flattened()
                .iter()
                .all(|&p| (p - 140.0).abs() < 0.01)
        );
        assert!(
            patches[1]
                .as_flattened()
                .iter()
                .all(|&p| (p - 220.0).abs() < 0.01)
        );
    }
}
