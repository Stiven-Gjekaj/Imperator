//! Changes an ONNX model from fp16 to fp32 in memory.
//!
//! A CPU without fp16 instructions for each operation converts each number
//! again and again, so fp32 is two times faster there. The download stays
//! small, because the file is fp16. `scripts/make_fp32.py` does the same with
//! the package `onnx`.
//!
//! An ONNX file is one message of Protocol Buffers. This code reads only the
//! fields that can have a number type in them, and copies all others. The
//! numbers of the fields come from `onnx.proto`.

use std::fs::File;
use std::io::Read;
use std::ops::Deref;
use std::path::Path;

use memmap2::MmapMut;

const HALF: u64 = 10;
const FULL: u64 = 1;

/// Memory that comes directly from the system.
///
/// macOS keeps a large block for a program after the program frees it. With a
/// `Vec`, the application holds 440 MB more for its full life.
pub struct Buffer {
    map: MmapMut,
    len: usize,
}

impl Buffer {
    pub fn new(size: usize) -> Option<Buffer> {
        let map = MmapMut::map_anon(size.max(1)).ok()?;
        Some(Buffer { map, len: 0 })
    }

    pub fn read(path: &Path) -> Option<Buffer> {
        let mut file = File::open(path).ok()?;
        let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
        let mut buffer = Buffer::new(len)?;
        file.read_exact(&mut buffer.map[..len]).ok()?;
        buffer.len = len;
        Some(buffer)
    }

    fn add(&mut self, data: &[u8]) -> Option<()> {
        let end = self.len.checked_add(data.len())?;
        self.map.get_mut(self.len..end)?.copy_from_slice(data);
        self.len = end;
        Some(())
    }
}

impl Deref for Buffer {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.map[..self.len]
    }
}

enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    /// Four or eight bytes that this code does not read.
    Fixed(&'a [u8]),
}

/// The fp32 form of a model, or `None` if the file has a form that this code
/// does not know. The caller then uses the file as it is.
pub fn widen(model: &[u8]) -> Option<Buffer> {
    let mut out = Buffer::new(model.len() * 2 + (1 << 20))?;
    each(model, &mut out, |field, value, out| match (field, value) {
        (7, Value::Bytes(data)) => inside(field, out, |out| graph(data, out)),
        // The nodes of a function.
        (25, Value::Bytes(data)) => inside(field, out, |out| {
            each(data, out, |field, value, out| match (field, value) {
                (7, Value::Bytes(data)) => inside(field, out, |out| node(data, out)),
                (_, value) => copy(field, &value, out),
            })
        }),
        (_, value) => copy(field, &value, out),
    })?;
    Some(out)
}

fn graph(data: &[u8], out: &mut Buffer) -> Option<()> {
    each(data, out, |field, value, out| match (field, value) {
        (1, Value::Bytes(data)) => inside(field, out, |out| node(data, out)),
        (5, Value::Bytes(data)) => inside(field, out, |out| tensor(data, out)),
        (11..=13, Value::Bytes(data)) => inside(field, out, |out| information(data, out)),
        (_, value) => copy(field, &value, out),
    })
}

fn node(data: &[u8], out: &mut Buffer) -> Option<()> {
    each(data, out, |field, value, out| match (field, value) {
        (5, Value::Bytes(data)) => inside(field, out, |out| attribute(data, out)),
        (_, value) => copy(field, &value, out),
    })
}

fn attribute(data: &[u8], out: &mut Buffer) -> Option<()> {
    let is_type = matches!(find(data, 1)?, Some(Value::Bytes(b"to" | b"dtype")));
    each(data, out, |field, value, out| match (field, value) {
        (3, Value::Number(HALF)) if is_type => copy(field, &Value::Number(FULL), out),
        (5 | 10, Value::Bytes(data)) => inside(field, out, |out| tensor(data, out)),
        (6 | 11, Value::Bytes(data)) => inside(field, out, |out| graph(data, out)),
        (_, value) => copy(field, &value, out),
    })
}

fn tensor(data: &[u8], out: &mut Buffer) -> Option<()> {
    if !matches!(find(data, 2)?, Some(Value::Number(HALF))) {
        return out.add(data);
    }
    each(data, out, |field, value, out| match (field, value) {
        (2, _) => copy(field, &Value::Number(FULL), out),
        (9, Value::Bytes(data)) => inside(field, out, |out| {
            let (numbers, rest) = data.as_chunks::<2>();
            for half in numbers {
                out.add(&full(u16::from_le_bytes(*half)).to_le_bytes())?;
            }
            rest.is_empty().then_some(())
        }),
        // The values are in a different field, or in a different file.
        (5 | 13 | 14, _) => None,
        (_, value) => copy(field, &value, out),
    })
}

/// The name and the type of an input, an output, or a value between.
fn information(data: &[u8], out: &mut Buffer) -> Option<()> {
    each(data, out, |field, value, out| match (field, value) {
        (2, Value::Bytes(data)) => inside(field, out, |out| {
            each(data, out, |field, value, out| match (field, value) {
                (1, Value::Bytes(data)) => inside(field, out, |out| {
                    each(data, out, |field, value, out| match (field, value) {
                        (1, Value::Number(HALF)) => copy(field, &Value::Number(FULL), out),
                        (_, value) => copy(field, &value, out),
                    })
                }),
                (_, value) => copy(field, &value, out),
            })
        }),
        (_, value) => copy(field, &value, out),
    })
}

fn full(half: u16) -> f32 {
    let sign = if half >> 15 == 1 { -1.0 } else { 1.0 };
    let fraction = f32::from(half & 0x3ff) / 1024.0;
    sign * match half >> 10 & 0x1f {
        0 => fraction * 2f32.powi(-14),
        31 if fraction == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        power => (1.0 + fraction) * 2f32.powi(i32::from(power) - 15),
    }
}

fn each(
    mut data: &[u8],
    out: &mut Buffer,
    mut read: impl FnMut(u64, Value, &mut Buffer) -> Option<()>,
) -> Option<()> {
    while !data.is_empty() {
        let (field, value) = next(&mut data)?;
        read(field, value, out)?;
    }
    Some(())
}

/// The first value of a field.
fn find(mut data: &[u8], wanted: u64) -> Option<Option<Value<'_>>> {
    while !data.is_empty() {
        let (field, value) = next(&mut data)?;
        if field == wanted {
            return Some(Some(value));
        }
    }
    Some(None)
}

fn next<'a>(data: &mut &'a [u8]) -> Option<(u64, Value<'a>)> {
    let key = number(data)?;
    let value = match key & 7 {
        0 => Value::Number(number(data)?),
        1 => Value::Fixed(data.split_off(..8)?),
        2 => {
            let length = usize::try_from(number(data)?).ok()?;
            Value::Bytes(data.split_off(..length)?)
        }
        5 => Value::Fixed(data.split_off(..4)?),
        _ => return None,
    };
    Some((key >> 3, value))
}

fn number(data: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let byte = *data.split_off_first()?;
        number |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(number);
        }
    }
    None
}

fn put(mut number: u64, out: &mut Buffer) -> Option<()> {
    while number >= 0x80 {
        out.add(&[number as u8 | 0x80])?;
        number >>= 7;
    }
    out.add(&[number as u8])
}

fn copy(field: u64, value: &Value, out: &mut Buffer) -> Option<()> {
    match value {
        Value::Number(number) => {
            put(field << 3, out)?;
            put(*number, out)
        }
        Value::Bytes(data) => {
            put(field << 3 | 2, out)?;
            put(data.len() as u64, out)?;
            out.add(data)
        }
        Value::Fixed(data) => {
            put(field << 3 | if data.len() == 8 { 1 } else { 5 }, out)?;
            out.add(data)
        }
    }
}

/// Writes a message in a message. Its length is not known before, so the
/// length always has five bytes, which the format permits.
fn inside(
    field: u64,
    out: &mut Buffer,
    write: impl FnOnce(&mut Buffer) -> Option<()>,
) -> Option<()> {
    put(field << 3 | 2, out)?;
    let start = out.len + 5;
    out.add(&[0; 5])?;
    write(out)?;
    let length = u32::try_from(out.len - start).ok()?;
    for (i, byte) in out.map[start - 5..start].iter_mut().enumerate() {
        let more = if i < 4 { 0x80 } else { 0 };
        *byte = (length >> (7 * i)) as u8 & 0x7f | more;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(field: u64, data: &[u8]) -> Vec<u8> {
        let mut out = Buffer::new(1 << 10).unwrap();
        copy(field, &Value::Bytes(data), &mut out).unwrap();
        out.to_vec()
    }

    fn value(field: u64, number: u64) -> Vec<u8> {
        let mut out = Buffer::new(1 << 10).unwrap();
        copy(field, &Value::Number(number), &mut out).unwrap();
        out.to_vec()
    }

    /// Goes to a field in a field.
    fn at<'a>(mut data: &'a [u8], path: &[u64]) -> Value<'a> {
        for field in &path[..path.len() - 1] {
            let Some(Some(Value::Bytes(inner))) = find(data, *field) else {
                panic!("no message {field}")
            };
            data = inner;
        }
        find(data, path[path.len() - 1]).unwrap().unwrap()
    }

    #[test]
    fn each_number_has_the_same_value() {
        for (half, expected) in [
            (0x0000, 0.0),
            (0x3c00, 1.0),
            (0xc000, -2.0),
            (0x3555, 0.333_251_95),
            (0x7bff, 65504.0),
            (0x0001, 5.960_464_5e-8),
            (0x03ff, 6.097_555e-5),
            (0x7c00, f32::INFINITY),
            (0xfc00, f32::NEG_INFINITY),
        ] {
            assert_eq!(full(half), expected, "{half:#x}");
        }
        assert!(full(0x7e00).is_nan());
    }

    #[test]
    fn changes_the_tensors_the_casts_and_the_types() {
        let tensor = [
            value(1, 2),
            value(2, HALF),
            bytes(8, b"w"),
            bytes(9, &[0x00, 0x3c, 0x00, 0xc0]),
        ];
        let to = [bytes(1, b"to"), value(3, HALF)].concat();
        let axis = [bytes(1, b"axis"), value(3, HALF)].concat();
        let kind = bytes(2, &bytes(1, &value(1, HALF)));
        let cast = bytes(5, &to);
        let split = bytes(5, &axis);
        let graph = [
            bytes(1, &cast),
            bytes(5, &tensor.concat()),
            bytes(11, &kind),
            bytes(12, &split),
        ]
        .concat();
        let model = [value(1, 8), bytes(7, &graph)].concat();
        let wide = widen(&model).unwrap();
        assert!(matches!(at(&wide, &[1]), Value::Number(8)));
        assert!(matches!(at(&wide, &[7, 1, 5, 3]), Value::Number(FULL)));
        assert!(matches!(at(&wide, &[7, 5, 2]), Value::Number(FULL)));
        assert!(matches!(at(&wide, &[7, 11, 2, 1, 1]), Value::Number(FULL)));
        let Value::Bytes(raw) = at(&wide, &[7, 5, 9]) else {
            panic!("no values")
        };
        assert_eq!(raw, [1f32.to_le_bytes(), (-2f32).to_le_bytes()].concat());
        // The number 10 is not a type in each attribute.
        let graph = bytes(1, &split);
        let wide = widen(&bytes(7, &graph)).unwrap();
        assert!(matches!(at(&wide, &[7, 1, 5, 3]), Value::Number(HALF)));
    }

    #[test]
    fn a_buffer_holds_a_file_and_refuses_more_than_its_size() {
        let path = std::env::temp_dir().join(format!("imperator-widen-{}", std::process::id()));
        std::fs::write(&path, b"model").unwrap();
        let mut buffer = Buffer::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(&*buffer, b"model");
        assert!(buffer.add(&[0; 1 << 20]).is_none());
        assert_eq!(&*buffer, b"model");
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        let other = [value(2, HALF), bytes(5, &[1])].concat();
        assert!(widen(&bytes(7, &bytes(5, &other))).is_none());
        assert!(widen(&[0x3a, 0x7f, 1]).is_none());
        assert!(widen(&[0xff; 30]).is_none());
    }
}
