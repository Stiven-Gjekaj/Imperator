//! A picture with one byte for each pixel.

use image::RgbaImage;

/// The brightness of each pixel, from 0 to 255.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl From<&RgbaImage> for Gray {
    fn from(image: &RgbaImage) -> Gray {
        // The weights are the weights of Rec. 601, as parts of 256.
        let bright = |p: &[u8; 4]| {
            let sum = 77 * u32::from(p[0]) + 150 * u32::from(p[1]) + 29 * u32::from(p[2]);
            (sum >> 8) as u8
        };
        Gray {
            width: image.width() as usize,
            height: image.height() as usize,
            pixels: image.as_raw().as_chunks().0.iter().map(bright).collect(),
        }
    }
}

impl Gray {
    pub fn row(&self, y: usize) -> &[u8] {
        &self.pixels[y * self.width..(y + 1) * self.width]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn green_is_brighter_than_blue() {
        let mut image = RgbaImage::new(4, 1);
        for (x, color) in [[0, 0, 0], [255, 255, 255], [0, 255, 0], [0, 0, 255]]
            .iter()
            .enumerate()
        {
            image.get_pixel_mut(x as u32, 0).0[..3].copy_from_slice(color);
        }
        assert_eq!(Gray::from(&image).pixels, [0, 255, 149, 28]);
    }
}
