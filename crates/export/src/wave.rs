//! Checks a WAV file from a person.

use crate::ExportError;

pub const LIMIT: usize = 2 << 20;
const SECONDS: usize = 5;

/// The same sound with only the parts that a player needs. The sound has one
/// or two channels and not more than five seconds.
pub fn clean(file: &[u8]) -> Result<Vec<u8>, ExportError> {
    ExportError::limit("the sound", file.len(), LIMIT)?;
    let bad = ExportError::Sound;
    let rest = file
        .strip_prefix(b"RIFF")
        .and_then(|rest| rest.get(4..)?.strip_prefix(b"WAVE"))
        .ok_or(bad("it has no WAV header"))?;
    let format = chunk(rest, b"fmt ")
        .filter(|format| format.len() >= 16)
        .ok_or(bad("it has no format"))?;
    let data = chunk(rest, b"data").ok_or(bad("it has no samples"))?;

    let two = |at: usize| u16::from_le_bytes([format[at], format[at + 1]]);
    let mut code = two(0);
    if code == 0xfffe && format.len() >= 26 {
        // The long form of the header has the code at another place.
        code = two(24);
    }
    let channels = two(2);
    let rate = u32::from_le_bytes([format[4], format[5], format[6], format[7]]);
    let bits = two(14);
    if !matches!((code, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
        return Err(bad("only PCM samples are possible"));
    }
    if !(1..=2).contains(&channels) || !(8_000..=96_000).contains(&rate) {
        return Err(bad("the channels or the sample rate are not usual"));
    }
    let frame = channels * bits / 8;
    let second = rate * u32::from(frame);
    let data = &data[..data.len() - data.len() % usize::from(frame)];
    if data.is_empty() {
        return Err(bad("it has no samples"));
    }
    if data.len() > second as usize * SECONDS {
        return Err(bad("it is longer than five seconds"));
    }

    let size = data.len() as u32;
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + size).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    for value in [code, channels] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&second.to_le_bytes());
    for value in [frame, bits] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(data);
    Ok(out)
}

/// The content of a part of the file.
fn chunk<'a>(mut rest: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    while rest.len() >= 8 {
        let size = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let content = &rest[8..];
        if &rest[..4] == name {
            // Some programs write a size that is too large in the last part.
            return Some(&content[..size.min(content.len())]);
        }
        rest = content.get(size.checked_add(size % 2)?..)?;
    }
    None
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A file with some samples and a part that is not necessary.
    pub fn file(rate: u32, samples: usize) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0\x01\0\x01\0".to_vec();
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(b"\x02\0\x10\0data");
        out.extend_from_slice(&(samples as u32 * 2).to_le_bytes());
        out.extend(std::iter::repeat_n([1, 2], samples).flatten());
        out
    }

    #[test]
    fn keeps_the_samples_only() {
        let clean_file = clean(&file(8_000, 10)).unwrap();
        assert_eq!(clean_file.len(), 44 + 20);
        assert!(!clean_file.windows(4).any(|part| part == b"LIST"));
        assert_eq!(clean(&clean_file).unwrap(), clean_file);
    }

    #[test]
    fn refuses_files_that_are_not_correct() {
        assert!(clean(b"").is_err());
        assert!(clean(b"RIFF").is_err());
        assert!(clean(&file(8_000, 0)).is_err());
        assert!(clean(&file(8_000, 8_000 * 6)).is_err());
        assert!(clean(&file(4_000_000, 10)).is_err());
        assert!(clean(&vec![0; LIMIT + 1]).is_err());
        let good = file(8_000, 10);
        for length in 0..good.len() {
            let _ = clean(&good[..length]);
        }
    }
}
