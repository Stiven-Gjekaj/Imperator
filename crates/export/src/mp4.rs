//! Puts H.264 pictures into an MP4 file.
//!
//! The file has one track with video and no sound. All information is before
//! the pictures, so a player can start before it has the full file.

/// The parts of one second in the file.
const SCALE: u32 = 1_000;

/// One coded picture.
pub struct Sample {
    /// The units of H.264, each one with its length before it.
    pub data: Vec<u8>,
    pub millis: u32,
    /// A player can start here.
    pub key: bool,
}

pub struct Track {
    pub width: u16,
    pub height: u16,
    /// The sequence parameters, which the decoder needs first.
    pub sequence: Vec<u8>,
    /// The picture parameters.
    pub picture: Vec<u8>,
    pub samples: Vec<Sample>,
}

/// The start of the file. The data of the samples comes directly after it.
pub fn header(track: &Track) -> Vec<u8> {
    let kind = part(b"ftyp", &[b"isom", &be(0x200), b"isomiso2avc1mp41"]);
    // The place of the pictures is in the part before them. Its size does not
    // change with the value.
    let place = kind.len() + movie(track, 0).len() + 8;
    let size: usize = track.samples.iter().map(|sample| sample.data.len()).sum();
    let mut out = kind;
    out.extend_from_slice(&movie(track, place as u32));
    out.extend_from_slice(&be(size as u32 + 8));
    out.extend_from_slice(b"mdat");
    out
}

/// The number of bytes that a file with this track can have at most.
pub const LARGEST: usize = u32::MAX as usize / 2;

fn be(value: u32) -> [u8; 4] {
    value.to_be_bytes()
}

fn part(name: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
    let size = 8 + content.iter().map(|content| content.len()).sum::<usize>();
    let mut out = be(size as u32).to_vec();
    out.extend_from_slice(name);
    content
        .iter()
        .for_each(|content| out.extend_from_slice(content));
    out
}

/// A table: the number of rows, then the numbers of each row.
fn table(name: &[u8; 4], first: &[u32], rows: &[u32]) -> Vec<u8> {
    let numbers = first.iter().chain(rows);
    let bytes: Vec<u8> = numbers.flat_map(|number| be(*number)).collect();
    part(name, &[&bytes])
}

fn movie(track: &Track, place: u32) -> Vec<u8> {
    let length: u32 = track.samples.iter().map(|sample| sample.millis).sum();
    let matrix: Vec<u8> = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]
        .into_iter()
        .flat_map(be)
        .collect();
    let header = part(
        b"mvhd",
        &[
            &[0; 12],
            &be(SCALE),
            &be(length),
            &be(0x1_0000),
            &[1, 0],
            &[0; 10],
            &matrix,
            &[0; 24],
            &be(2),
        ],
    );
    let track_header = part(
        b"tkhd",
        &[
            &be(3),
            &[0; 8],
            &be(1),
            &[0; 4],
            &be(length),
            &[0; 16],
            &matrix,
            &be(u32::from(track.width) << 16),
            &be(u32::from(track.height) << 16),
        ],
    );
    // The language is "und", which means that there is none.
    let media_header = part(
        b"mdhd",
        &[&[0; 12], &be(SCALE), &be(length), &[0x55, 0xc4, 0, 0]],
    );
    let handler = part(b"hdlr", &[&[0; 8], b"vide", &[0; 12], b"VideoHandler\0"]);
    let link = part(b"url ", &[&be(1)]);
    let data = part(b"dinf", &[&part(b"dref", &[&be(0), &be(1), &link])]);
    let information = part(
        b"minf",
        &[
            &part(b"vmhd", &[&be(1), &[0; 8]]),
            &data,
            &samples(track, place),
        ],
    );
    let media = part(b"mdia", &[&media_header, &handler, &information]);
    part(
        b"moov",
        &[&header, &part(b"trak", &[&track_header, &media])],
    )
}

fn samples(track: &Track, place: u32) -> Vec<u8> {
    let count = track.samples.len() as u32;
    let size = [track.width.to_be_bytes(), track.height.to_be_bytes()].concat();
    let mut name = [0; 32];
    name[..10].copy_from_slice(b"\x09Imperator");
    let sequence = &track.sequence;
    let avc = part(
        b"avcC",
        &[
            &[1, sequence[1], sequence[2], sequence[3], 0xff, 0xe1],
            &(sequence.len() as u16).to_be_bytes(),
            sequence,
            &[1],
            &(track.picture.len() as u16).to_be_bytes(),
            &track.picture,
        ],
    );
    // The colors are those of BT.601 with the short range.
    let color = part(b"colr", &[b"nclx", &[0, 6, 0, 6, 0, 6, 0]]);
    let entry = part(
        b"avc1",
        &[
            &[0, 0, 0, 0, 0, 0, 0, 1],
            &[0; 16],
            &size,
            &be(72 << 16),
            &be(72 << 16),
            &[0; 4],
            &[0, 1],
            &name,
            &[0, 24, 0xff, 0xff],
            &avc,
            &color,
        ],
    );
    let mut times: Vec<u32> = Vec::new();
    for sample in &track.samples {
        let same = times.len().checked_sub(2);
        match same.filter(|last| times[last + 1] == sample.millis) {
            Some(last) => times[last] += 1,
            None => times.extend([1, sample.millis]),
        }
    }
    let numbers = 1..=count;
    let keys: Vec<u32> = numbers
        .zip(&track.samples)
        .filter_map(|(number, sample)| sample.key.then_some(number))
        .collect();
    let sizes = track.samples.iter().map(|sample| sample.data.len() as u32);
    let sizes: Vec<u32> = sizes.collect();
    part(
        b"stbl",
        &[
            &part(b"stsd", &[&be(0), &be(1), &entry]),
            &table(b"stts", &[0, times.len() as u32 / 2], &times),
            &table(b"stss", &[0, keys.len() as u32], &keys),
            &table(b"stsc", &[0, 1], &[1, count, 1]),
            &table(b"stsz", &[0, 0, count], &sizes),
            &table(b"stco", &[0, 1], &[place]),
        ],
    )
}
