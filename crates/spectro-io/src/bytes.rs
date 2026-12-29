//! Small tools shared by the readers: numbers from bytes, text of unknown encoding, checked sizes.

use crate::error::{Error, ErrorKind, Result};
use crate::source::Source;
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Little,
    Big,
}

/// Decodes consecutive 32-bit integers; an incomplete rest is ignored.
pub fn i32s(bytes: &[u8], endian: Endian) -> impl ExactSizeIterator<Item = i32> + '_ {
    bytes.as_chunks::<4>().0.iter().map(move |c| match endian {
        Endian::Little => i32::from_le_bytes(*c),
        Endian::Big => i32::from_be_bytes(*c),
    })
}

/// Decodes consecutive 16-bit integers; an incomplete rest is ignored.
pub fn i16s(bytes: &[u8], endian: Endian) -> impl ExactSizeIterator<Item = i16> + '_ {
    bytes.as_chunks::<2>().0.iter().map(move |c| match endian {
        Endian::Little => i16::from_le_bytes(*c),
        Endian::Big => i16::from_be_bytes(*c),
    })
}

/// Decodes consecutive 32-bit floating-point numbers; an incomplete rest is ignored.
pub fn f32s(bytes: &[u8], endian: Endian) -> impl ExactSizeIterator<Item = f32> + '_ {
    bytes.as_chunks::<4>().0.iter().map(move |c| match endian {
        Endian::Little => f32::from_le_bytes(*c),
        Endian::Big => f32::from_be_bytes(*c),
    })
}

/// Decodes consecutive 64-bit floating-point numbers; an incomplete rest is ignored.
pub fn f64s(bytes: &[u8], endian: Endian) -> impl ExactSizeIterator<Item = f64> + '_ {
    bytes.as_chunks::<8>().0.iter().map(move |c| match endian {
        Endian::Little => f64::from_le_bytes(*c),
        Endian::Big => f64::from_be_bytes(*c),
    })
}

/// Text of unknown encoding: UTF-16 if it begins with the mark of it, UTF-8 if it is valid UTF-8, otherwise Windows-1252, which
/// contains Latin-1.
pub fn text(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => return utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => return utf16(rest, u16::from_be_bytes),
        _ => {}
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => HIGH.get(usize::from(byte - 0x80)).copied().unwrap_or(char::REPLACEMENT_CHARACTER),
        _ => char::from(byte),
    }
}

/// The product of the given sizes, refused if it is zero or beyond what the source allows. Call it with every size a
/// header claims before allocating memory for it.
pub fn check_points(source: &dyn Source, path: &str, sizes: &[usize]) -> Result<usize> {
    let limit = source.limits().points;
    let product = sizes.iter().try_fold(1usize, |acc, &n| acc.checked_mul(n)).unwrap_or(usize::MAX);
    if product == 0 {
        return Err(Error::malformed(path, "the file states a size of zero points"));
    }
    if product > limit {
        let sizes = sizes.iter().map(usize::to_string).collect::<Vec<_>>().join(" × ");
        return Err(Error::new(
            ErrorKind::TooLarge,
            path,
            format!("the file claims {sizes} points, more than the {limit} this program reads; it is probably damaged"),
        ));
    }
    Ok(product)
}

/// Sets values that are not finite to zero and returns the remark that says so.
pub fn replace_invalid(re: &mut [f64], im: &mut [f64]) -> Option<String> {
    let mut lost = 0usize;
    for value in re.iter_mut().chain(im).filter(|v| !v.is_finite()) {
        *value = 0.0;
        lost += 1;
    }
    (lost > 0).then(|| format!("{lost} values in the file are not numbers and were set to zero"))
}

/// Folder part of a path inside a source; empty for the root.
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Last component of a path inside a source.
pub fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Joins two parts of a path; either may be empty.
pub fn join(dir: &str, name: &str) -> String {
    match (dir.is_empty(), name.is_empty()) {
        (true, _) => name.to_owned(),
        (_, true) => dir.to_owned(),
        _ => format!("{dir}/{name}"),
    }
}

/// Compares names the way people number things: `2` before `10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) else { return a.len().cmp(&b.len()) };
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (na, rest_a) = digits(a);
            let (nb, rest_b) = digits(b);
            let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if order != Ordering::Equal {
                return order;
            }
            (a, b) = (rest_a, rest_b);
        } else {
            if x != y {
                return x.cmp(&y);
            }
            (a, b) = (a.get(x.len_utf8()..).unwrap_or(""), b.get(y.len_utf8()..).unwrap_or(""));
        }
    }
}

/// Leading digits without leading zeros, and the rest.
fn digits(s: &str) -> (&str, &str) {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (number, rest) = s.split_at(end);
    (number.trim_start_matches('0'), rest)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::source::{Limits, MemorySource};

    #[test]
    fn numbers_in_both_byte_orders() {
        assert_eq!(i32s(&[1, 0, 0, 0, 9], Endian::Little).collect::<Vec<_>>(), [1]);
        assert_eq!(i32s(&[0, 0, 0, 1], Endian::Big).collect::<Vec<_>>(), [1]);
        assert_eq!(i16s(&[0xff, 0xfe], Endian::Big).collect::<Vec<_>>(), [-2]);
        assert_eq!(f64s(&1.5f64.to_be_bytes(), Endian::Big).collect::<Vec<_>>(), [1.5]);
        assert_eq!(f32s(&1.5f32.to_le_bytes(), Endian::Little).collect::<Vec<_>>(), [1.5]);
    }

    #[test]
    fn text_is_decoded_as_utf8_or_windows_1252() {
        assert_eq!(text("Jürgen µ".as_bytes()), "Jürgen µ");
        assert_eq!(text(b"J\xfcrgen \x80"), "Jürgen €");
        assert_eq!(text(b"\xEF\xBB\xBFx"), "x");
        // With the mark of the byte order, also if the last character is cut in half.
        assert_eq!(text(b"\xFF\xFE#\0\xB5\0x"), "#µ");
        assert_eq!(text(b"\xFE\xFF\0#\0\xB5"), "#µ");
    }

    #[test]
    fn sizes_are_bounded() {
        let source = MemorySource::new("m", []).with_limits(Limits { points: 100, ..Limits::default() });
        assert_eq!(check_points(&source, "f", &[10, 10]).unwrap(), 100);
        assert_eq!(check_points(&source, "f", &[10, 11]).unwrap_err().kind, ErrorKind::TooLarge);
        assert_eq!(check_points(&source, "f", &[usize::MAX, 2]).unwrap_err().kind, ErrorKind::TooLarge);
        assert_eq!(check_points(&source, "f", &[0, 5]).unwrap_err().kind, ErrorKind::Malformed);
    }

    #[test]
    fn natural_order() {
        let mut names = vec!["10/pdata/1", "2/fid", "1", "a10", "a9", "10/pdata/12", "10/pdata/2"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["1", "2/fid", "10/pdata/1", "10/pdata/2", "10/pdata/12", "a9", "a10"]);
    }
}
