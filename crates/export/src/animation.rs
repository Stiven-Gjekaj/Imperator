//! A film as a GIF file.

use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

use gif::{DisposalMethod, Encoder, EncodingError, Repeat};
use resvg::tiny_skia::Pixmap;

use crate::film::{Film, Frame};
use crate::{ExportError, Theme};

/// The place of the color for a point that does not change.
const SAME: u8 = 255;
/// The colors of the pictures. One place stays free for [`SAME`].
const COLORS: usize = 255;

type Rgb = [u8; 3];

impl Film<'_> {
    /// Writes the film as a GIF file that plays again and again.
    ///
    /// `progress` gets the number of complete positions and the number of all
    /// positions. The work stops when it answers `false`.
    pub fn write_gif(
        &self,
        out: impl Write,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<(), ExportError> {
        let (width, height) = self.dimensions();
        let mut colors = self.palette()?;
        let table: Vec<u8> = colors.list.iter().flatten().copied().collect();
        let (gif_width, gif_height) = (width as u16, height as u16);
        let mut encoder = Encoder::new(out, gif_width, gif_height, &table).map_err(written)?;
        encoder.set_repeat(Repeat::Infinite).map_err(written)?;
        let mut before: Option<Vec<u8>> = None;
        // A GIF counts in steps of 10 ms. The rest goes to the next picture.
        let mut rest = Duration::ZERO;
        self.frames(false, &mut progress, &mut |frame: Frame| {
            let pixels = colors.places(&frame.pixmap);
            rest += frame.time;
            let delay = (rest.as_millis() / 10) as u16;
            rest -= Duration::from_millis(u64::from(delay) * 10);
            let mut part = difference(before.as_deref(), &pixels, width as usize);
            part.delay = delay;
            part.dispose = DisposalMethod::Keep;
            encoder.write_frame(&part).map_err(written)?;
            before = Some(pixels);
            Ok(())
        })?;
        // This writes the last byte and gives the error of it.
        encoder.into_inner().map_err(written)?.flush()?;
        Ok(())
    }

    /// One list of colors for all pictures, so that no square changes its
    /// color. Some positions of the film are enough to find it.
    fn palette(&self) -> Result<Palette, ExportError> {
        let (start, end) = (*self.moves.start(), *self.moves.end());
        let end = end.min(self.record.game.moves().len());
        let mut film = self.clone();
        let mut counts: HashMap<Rgb, u32> = HashMap::new();
        let middle = start.saturating_add(end) / 2;
        for moves in [start, middle, end] {
            film.moves = moves..=moves;
            film.frames(false, &mut |_, _| true, &mut |frame| {
                for pixel in frame.pixmap.pixels() {
                    let color = [pixel.red(), pixel.green(), pixel.blue()];
                    *counts.entry(color).or_default() += 1;
                }
                Ok(())
            })?;
        }
        Ok(Palette::new(counts, self.theme))
    }
}

fn written(error: EncodingError) -> ExportError {
    match error {
        EncodingError::Io(error) => ExportError::Write(error),
        other => ExportError::Value(format!("cannot make the GIF file: {other}")),
    }
}

struct Palette {
    list: Vec<Rgb>,
    /// The place of each color that a picture had until now.
    known: HashMap<Rgb, u8>,
}

impl Palette {
    /// Takes the usual colors first. A color that is almost the same as
    /// another one gets no place while there are others.
    fn new(counts: HashMap<Rgb, u32>, theme: &Theme) -> Palette {
        let mut all: Vec<(Rgb, u32)> = counts.into_iter().collect();
        // The order must not come from the map, so that a file is always the
        // same.
        all.sort_unstable_by_key(|(color, count)| (std::cmp::Reverse(*count), *color));
        // The two colors of the squares are always there.
        let squares = [theme.colors.light, theme.colors.dark];
        let mut list: Vec<Rgb> = Vec::with_capacity(COLORS);
        let squares = squares.map(|color| ([color.red, color.green, color.blue], 0));
        all.splice(0..0, squares);
        for near in [1_200, 300, 60, 0] {
            for (color, _) in &all {
                if list.len() == COLORS {
                    break;
                }
                if list.iter().all(|other| distance(*color, *other) > near) {
                    list.push(*color);
                }
            }
        }
        Palette {
            list,
            known: HashMap::new(),
        }
    }

    fn places(&mut self, pixmap: &Pixmap) -> Vec<u8> {
        let place = |color: Rgb| {
            let all = self.list.iter().enumerate();
            let best = all.min_by_key(|(_, other)| distance(color, **other));
            best.map_or(0, |(index, _)| index as u8)
        };
        let pixels = pixmap.pixels().iter().map(|pixel| {
            let color = [pixel.red(), pixel.green(), pixel.blue()];
            *self.known.entry(color).or_insert_with(|| place(color))
        });
        pixels.collect()
    }
}

fn distance(one: Rgb, other: Rgb) -> u32 {
    // The eye sees green best and blue least.
    let part = |index: usize, weight: u32| {
        let difference = u32::from(one[index].abs_diff(other[index]));
        weight * difference * difference
    };
    part(0, 2) + part(1, 4) + part(2, 1)
}

/// The smallest rectangle with all changes. In it, the points with no change
/// are transparent.
fn difference(before: Option<&[u8]>, now: &[u8], width: usize) -> gif::Frame<'static> {
    let height = now.len() / width;
    let changed = |index: usize| before.is_none_or(|before| before[index] != now[index]);
    let (mut left, mut right, mut top, mut bottom) = (width, 0, height, 0);
    for index in (0..now.len()).filter(|index| changed(*index)) {
        let (x, y) = (index % width, index / width);
        (left, right) = (left.min(x), right.max(x));
        (top, bottom) = (top.min(y), bottom.max(y));
    }
    if left > right {
        // Two pictures are the same. A frame needs one point or more.
        (left, right, top, bottom) = (0, 0, 0, 0);
    }
    let mut pixels = Vec::with_capacity((right - left + 1) * (bottom - top + 1));
    for y in top..=bottom {
        let row = y * width + left..=y * width + right;
        pixels.extend(row.map(|index| if changed(index) { now[index] } else { SAME }));
    }
    gif::Frame {
        left: left as u16,
        top: top as u16,
        width: (right - left + 1) as u16,
        height: (bottom - top + 1) as u16,
        transparent: before.map(|_| SAME),
        buffer: pixels.into(),
        ..gif::Frame::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::tests::record;

    /// The full pictures of a GIF file and their times.
    fn read(file: &[u8]) -> Vec<(Vec<Rgb>, u16)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(file).unwrap();
        let width = usize::from(decoder.width());
        let mut screen = vec![[0; 3]; width * usize::from(decoder.height())];
        let mut pictures = Vec::new();
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            for (index, pixel) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
                if pixel[3] > 0 {
                    let x = usize::from(frame.left) + index % usize::from(frame.width);
                    let y = usize::from(frame.top) + index / usize::from(frame.width);
                    screen[y * width + x] = [pixel[0], pixel[1], pixel[2]];
                }
            }
            pictures.push((screen.clone(), frame.delay));
        }
        pictures
    }

    #[test]
    fn a_gif_shows_the_pictures_of_the_film() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 240;
        film.speed = Duration::from_millis(505);
        let mut file = Vec::new();
        film.write_gif(&mut file, |_, _| true).unwrap();
        let pictures = read(&file);
        let total: u32 = pictures.iter().map(|(_, delay)| u32::from(*delay)).sum();
        assert_eq!(total, 353 + 300);

        let mut wanted = Vec::new();
        film.frames(false, &mut |_, _| true, &mut |frame| {
            wanted.push(frame.pixmap);
            Ok(())
        })
        .unwrap();
        assert_eq!(pictures.len(), wanted.len());
        for ((picture, _), wanted) in pictures.iter().zip(&wanted) {
            let pixels = wanted.pixels().iter();
            let far = pixels.zip(picture).filter(|(pixel, color)| {
                distance([pixel.red(), pixel.green(), pixel.blue()], **color) > 2_400
            });
            assert!(far.count() < picture.len() / 200);
        }
        assert!(file.len() < 60_000, "{}", file.len());
    }

    #[test]
    fn the_same_film_gives_the_same_file() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 160;
        let [first, second] = [(); 2].map(|()| {
            let mut file = Vec::new();
            film.write_gif(&mut file, |_, _| true).unwrap();
            file
        });
        assert!(first == second);
    }

    #[test]
    fn an_error_of_the_output_comes_back() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 160;
        let result = film.write_gif(Full, |_, _| true);
        assert!(matches!(result, Err(ExportError::Write(_))));
        let stopped = film.write_gif(Vec::new(), |done, _| done < 2);
        assert!(matches!(stopped, Err(ExportError::Stopped)));
    }
}
