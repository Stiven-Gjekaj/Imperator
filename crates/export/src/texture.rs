//! A picture of an empty board, for example of wood.

use std::fmt;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use resvg::tiny_skia::{IntSize, Pixmap};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::theme::own_name;
use crate::{ExportError, drawing};

/// The bytes of a picture that a person gives.
const LIMIT: usize = 8 << 20;
/// The pixels on a side of a picture that a person gives, and of the picture
/// that the theme keeps.
const LARGEST: u32 = 4_096;
const KEPT: u32 = 1_024;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";

/// The picture of the 64 squares. It is the same from each side of the board.
#[derive(Clone, PartialEq, Eq)]
pub struct BoardPicture {
    name: String,
    /// The name of a picture of the application.
    id: Option<&'static str>,
    file: Arc<[u8]>,
}

impl fmt::Debug for BoardPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BoardPicture({}, {} bytes)", self.name, self.file.len())
    }
}

macro_rules! pictures {
    ($($id:literal)*) => {
        &[$(($id, include_bytes!(concat!("../../../assets/boards/", $id)))),*]
    };
}

static PICTURES: &[(&str, &[u8])] = pictures![
    "blue-marble.jpg" "blue2.jpg" "blue3.jpg" "canvas2.jpg" "green-plastic.png"
    "grey.jpg" "horsey.jpg" "leather.jpg" "maple.jpg" "maple2.jpg" "marble.jpg"
    "metal.jpg" "newspaper.png" "olive.jpg" "pink-pyramid.png" "purple-diag.png"
    "wood.jpg" "wood2.jpg" "wood3.jpg" "wood4.jpg"
];

impl BoardPicture {
    /// A picture of the application by the name in `boards.json`.
    pub fn find(id: &str) -> Option<BoardPicture> {
        let (id, file) = PICTURES.iter().find(|(other, _)| *other == id)?;
        Some(BoardPicture {
            name: id.to_string(),
            id: Some(id),
            file: Arc::from(*file),
        })
    }

    /// A picture from a PNG, JPEG, or SVG file of a person. It becomes a new
    /// PNG file with the shape of a square.
    pub fn own(name: &str, file: &[u8]) -> Result<BoardPicture, ExportError> {
        ExportError::limit("the picture of the board", file.len(), LIMIT)?;
        let source = if file.starts_with(PNG) || file.starts_with(JPEG) {
            decode(file)?
        } else {
            let svg = drawing::clean(file)?;
            drawing::read_png(&drawing::svg_to_png(&svg, KEPT)?, KEPT)?
        };
        if source.width() != source.height() {
            let problem = "the picture of a board must have the same width and height";
            return Err(ExportError::Value(problem.to_string()));
        }
        let size = source.width().min(KEPT);
        Ok(BoardPicture {
            name: own_name(name)?,
            id: None,
            file: drawing::png(&drawing::resize(&source, size)?)?.into(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The id of a picture of the application, or `None` for an own picture.
    pub fn id(&self) -> Option<&'static str> {
        self.id
    }

    /// The bytes of the PNG or JPEG file.
    pub fn file(&self) -> &[u8] {
        &self.file
    }

    /// The number of pixels on a side, and the pixels as RGBA. The colors are
    /// multiplied with the opacity.
    pub fn to_rgba(&self) -> Result<(u32, Vec<u8>), ExportError> {
        let pixmap = decode(&self.file)?;
        Ok((pixmap.width(), pixmap.take()))
    }

    pub(crate) fn paint(&self, size: u32) -> Result<Pixmap, ExportError> {
        drawing::resize(&decode(&self.file)?, size)
    }

    /// The picture as a link that has its own content.
    pub(crate) fn link(&self) -> String {
        let jpeg = self.file.starts_with(JPEG);
        let kind = if jpeg { "jpeg" } else { "png" };
        let file = BASE64_STANDARD.encode(&self.file);
        format!("data:image/{kind};base64,{file}")
    }
}

fn decode(file: &[u8]) -> Result<Pixmap, ExportError> {
    if file.starts_with(PNG) {
        return drawing::read_png(file, LARGEST);
    }
    let bad = |problem: String| ExportError::Jpeg(problem);
    let options = DecoderOptions::default()
        .set_max_width(LARGEST as usize)
        .set_max_height(LARGEST as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
    let pixels = decoder.decode().map_err(|error| bad(error.to_string()))?;
    let size = decoder.info().and_then(|info| {
        let (width, height) = (u32::from(info.width), u32::from(info.height));
        IntSize::from_wh(width, height)
    });
    let pixmap = size.and_then(|size| Pixmap::from_vec(pixels, size));
    pixmap.ok_or_else(|| bad("its colors are not usable".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Board;

    #[test]
    fn each_board_of_the_application_finds_its_picture() {
        let boards = Board::all();
        let named: Vec<_> = boards
            .iter()
            .filter_map(|board| board.picture.as_deref())
            .collect();
        assert_eq!(named.len(), PICTURES.len());
        for id in named {
            let picture = BoardPicture::find(id).expect(id);
            let (size, pixels) = picture.to_rgba().unwrap();
            assert_eq!(pixels.len() as u32, size * size * 4, "{id}");
            assert!(size >= 800, "{id}");
        }
        assert_eq!(BoardPicture::find("../logo.svg"), None);
    }

    #[test]
    fn the_first_square_of_each_board_is_light() {
        for board in Board::all() {
            let Some(picture) = board.picture.as_deref().and_then(BoardPicture::find) else {
                continue;
            };
            let small = picture.paint(8).unwrap();
            let light = |x, y| {
                let pixel = small.pixel(x, y).unwrap();
                u32::from(pixel.red()) + u32::from(pixel.green()) + u32::from(pixel.blue())
            };
            assert!(
                light(0, 0) + light(7, 7) > light(0, 7) + light(7, 0),
                "{}",
                board.id
            );
        }
    }

    #[test]
    fn an_own_picture_becomes_a_new_png_file() {
        let jpeg = BoardPicture::find("maple.jpg").unwrap();
        for file in [
            jpeg.file(),
            jpeg.paint(1_500).unwrap().encode_png().unwrap().as_slice(),
        ] {
            let own = BoardPicture::own(" Mine ", file).unwrap();
            assert_eq!((own.name(), own.id()), ("Mine", None));
            assert!(own.file().starts_with(PNG));
            assert!(own.to_rgba().unwrap().0 <= KEPT);
        }
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><path d=\"M0 0h1v1H0z\"/></svg>";
        assert_eq!(
            BoardPicture::own("Mine", svg).unwrap().to_rgba().unwrap().0,
            KEPT
        );
    }

    #[test]
    fn refuses_a_picture_that_is_not_correct() {
        let jpeg = BoardPicture::find("maple.jpg").unwrap();
        let wide = Pixmap::new(20, 10).unwrap().encode_png().unwrap();
        let mut large = jpeg.file().to_vec();
        // The size of a JPEG file is after the sign of its first frame.
        let frame = large
            .windows(2)
            .position(|sign| sign == [0xff, 0xc0])
            .unwrap();
        large[frame + 5..frame + 9].copy_from_slice(&[0xff; 4]);
        for file in [
            &wide,
            &large,
            &JPEG.to_vec(),
            &vec![0; LIMIT + 1],
            &b"GIF89a".to_vec(),
        ] {
            assert!(BoardPicture::own("Mine", file).is_err());
        }
        assert!(BoardPicture::own(" ", jpeg.file()).is_err());
    }
}
