//! A film as a video file.
//!
//! The coder is OpenH264 of Cisco, which is a part of the program. So the
//! export needs no other program. The file is an MP4 file with H.264, which
//! almost each player can show.

use std::io::Write;
use std::time::Duration;

use openh264::encoder::{
    BitRate, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, Profile, QpRange,
    RateControlMode, UsageType, VuiConfig,
};
use openh264::formats::{RgbaSliceU8, YUVBuffer};
use openh264::{OpenH264API, Timestamp};

use crate::ExportError;
use crate::film::{Film, Frame};
use crate::mp4::{self, Sample, Track};

/// The types of the units of H.264 that this file uses.
const PICTURE: u8 = 8;
const SEQUENCE: u8 = 7;

impl Film<'_> {
    /// Writes the film as an MP4 video in which the pieces slide.
    ///
    /// `progress` gets the number of complete positions and the number of all
    /// positions. The work stops when it answers `false`.
    pub fn write_video(
        &self,
        mut out: impl Write,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<(), ExportError> {
        let (width, height) = self.dimensions();
        let mut encoder = encoder(width, height)?;
        let mut track = Track {
            width: width as u16,
            height: height as u16,
            sequence: Vec::new(),
            picture: Vec::new(),
            samples: Vec::new(),
        };
        let mut buffer = YUVBuffer::new(width as usize, height as usize);
        let (mut now, mut size) = (Duration::ZERO, 0);
        self.frames(true, &mut progress, &mut |frame: Frame| {
            // The pictures have no transparent point, so these are RGBA.
            let dimensions = (width as usize, height as usize);
            buffer.read_rgba8(RgbaSliceU8::new(frame.pixmap.data(), dimensions));
            let time = Timestamp::from_millis(now.as_millis() as u64);
            let stream = encoder.encode_at(&buffer, time).map_err(failed)?.to_vec();
            let sample = sample(&stream, frame.time, &mut track);
            size += sample.data.len();
            if sample.data.is_empty() {
                return Err(ExportError::Video("a picture is missing".to_string()));
            }
            if size > mp4::LARGEST {
                return Err(ExportError::Video("it is too large".to_string()));
            }
            track.samples.push(sample);
            now += frame.time;
            Ok(())
        })?;
        if track.sequence.len() < 4 || track.picture.is_empty() {
            return Err(ExportError::Video("the coder gave no header".to_string()));
        }
        out.write_all(&mp4::header(&track))?;
        for sample in &track.samples {
            out.write_all(&sample.data)?;
        }
        out.flush()?;
        Ok(())
    }
}

fn failed(error: openh264::Error) -> ExportError {
    ExportError::Video(error.to_string())
}

fn encoder(width: u32, height: u32) -> Result<Encoder, ExportError> {
    let config = EncoderConfig::new()
        .usage_type(UsageType::ScreenContentRealTime)
        .rate_control_mode(RateControlMode::Quality)
        .bitrate(BitRate::from_bps(width * height * 12))
        .max_frame_rate(FrameRate::from_hz(34.0))
        // A low number is a good picture.
        .qp(QpRange::new(12, 26))
        .skip_frames(false)
        // These two do not operate for a drawing.
        .adaptive_quantization(false)
        .background_detection(false)
        .profile(Profile::High)
        .intra_frame_period(IntraFramePeriod::from_num_frames(60))
        .num_threads(2)
        .vui(VuiConfig::bt601());
    Encoder::with_api_config(OpenH264API::from_source(), config).map_err(failed)
}

/// Makes a sample from the stream of one picture. The parameters go into the
/// track, because an MP4 file has them in its header.
fn sample(stream: &[u8], time: Duration, track: &mut Track) -> Sample {
    let mut sample = Sample {
        data: Vec::new(),
        millis: time.as_millis() as u32,
        key: false,
    };
    for unit in openh264::nal_units(stream) {
        // A start code has two or three zeros before the one.
        let code = unit.iter().take_while(|byte| **byte == 0).count() + 1;
        let unit = unit.get(code..).unwrap_or_default();
        match unit.first().map(|first| first & 0x1f) {
            None => {}
            Some(SEQUENCE) => track.sequence = unit.to_vec(),
            Some(PICTURE) => track.picture = unit.to_vec(),
            Some(kind) => {
                sample.key |= kind == 5;
                let length = unit.len() as u32;
                sample.data.extend_from_slice(&length.to_be_bytes());
                sample.data.extend_from_slice(unit);
            }
        }
    }
    sample
}

#[cfg(test)]
mod tests {
    use openh264::decoder::Decoder;
    use openh264::formats::YUVSource;

    use super::*;
    use crate::Theme;
    use crate::film::tests::record;

    /// Finds a part of an MP4 file by its path.
    fn find<'a>(mut file: &'a [u8], path: &[&[u8; 4]]) -> &'a [u8] {
        let mut result = file;
        for name in path {
            loop {
                let size = u32::from_be_bytes(file[..4].try_into().unwrap()) as usize;
                let content = &file[8..size];
                if &file[4..8] == *name {
                    (result, file) = (content, content);
                    break;
                }
                file = &file[size..];
            }
        }
        result
    }

    fn numbers(bytes: &[u8]) -> Vec<u32> {
        let numbers = bytes.as_chunks::<4>().0.iter();
        numbers.map(|number| u32::from_be_bytes(*number)).collect()
    }

    #[test]
    fn a_video_shows_the_pictures_of_the_film() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 240;
        film.speed = Duration::from_millis(505);
        let mut file = Vec::new();
        film.write_video(&mut file, |_, _| true).unwrap();

        let table: [&[u8; 4]; 4] = [b"moov", b"trak", b"mdia", b"minf"];
        let part = |name| numbers(find(find(&file, &table), &[b"stbl", name]));
        let times = part(b"stts");
        let total: u32 = times[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[n, time]| n * time)
            .sum();
        assert_eq!(total, 7 * 505 + 3_000);
        assert_eq!(part(b"stss")[2], 1);

        let mut wanted = Vec::new();
        film.frames(true, &mut |_, _| true, &mut |frame| {
            wanted.push(frame.pixmap);
            Ok(())
        })
        .unwrap();
        let sizes = &part(b"stsz")[3..];
        assert_eq!(sizes.len(), wanted.len());

        // The data of the parameters comes from the header of the file.
        let mut decoder = Decoder::new().unwrap();
        let start = [0, 0, 0, 1];
        let avc = file.windows(4).position(|name| name == b"avcC").unwrap() + 4;
        let length = usize::from(file[avc + 7]);
        let sequence = &file[avc + 8..avc + 8 + length];
        let rest = &file[avc + 8 + length..];
        let picture = &rest[3..3 + usize::from(rest[2])];
        let mut stream = [&start, sequence, &start, picture].concat();
        let mut place = part(b"stco")[2] as usize;
        for (size, wanted) in sizes.iter().zip(&wanted) {
            let mut sample = &file[place..place + *size as usize];
            place += *size as usize;
            while !sample.is_empty() {
                let length = u32::from_be_bytes(sample[..4].try_into().unwrap()) as usize;
                stream.extend_from_slice(&start);
                stream.extend_from_slice(&sample[4..4 + length]);
                sample = &sample[4 + length..];
            }
            let image = decoder.decode(&stream).unwrap().expect("a picture");
            stream.clear();
            let (width, height) = image.dimensions();
            assert_eq!((width as u32, height as u32), film.dimensions());
            let mut rgb = vec![0; width * height * 3];
            image.write_rgb8(&mut rgb);
            let pixels = wanted.pixels().iter().zip(rgb.as_chunks::<3>().0);
            let all: u64 = pixels
                .map(|(pixel, [_, green, _])| u64::from(pixel.green().abs_diff(*green)))
                .sum();
            let mean = all as f64 / (width * height) as f64;
            assert!(mean < 4.0, "{mean}");
        }
        assert_eq!(place, file.len());
    }

    #[test]
    fn a_video_of_one_position_is_possible() {
        let (record, theme) = (record(), Theme::default());
        let mut film = Film::new(&record, &theme);
        film.size = 160;
        film.moves = 3..=3;
        let mut file = Vec::new();
        film.write_video(&mut file, |_, _| true).unwrap();
        assert!(file.len() > 500);
        let stopped = film.write_video(&mut file, |_, _| false);
        assert!(matches!(stopped, Err(ExportError::Stopped)));
    }
}
