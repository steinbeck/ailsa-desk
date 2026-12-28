//! From the text of a `binary` element to numbers: base64, zlib and MS-Numpress.
//!
//! MS-Numpress (Teleman et al., Mol. Cell. Proteomics 2014, 13, 1537) is decoded after the description and the reference
//! implementation of its authors (<https://github.com/ms-numpress/ms-numpress>, Apache-2.0 and BSD-3-Clause).

use super::Spectrum;
use super::parse::Element;
use crate::bytes::{Endian, f32s, f64s};
use crate::data::Unit;
use crate::error::{Error, ErrorKind, Result};
use crate::source::Source;
use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use flate2::read::ZlibDecoder;
use std::io::Read;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Holds {
    Unknown,
    MassToCharge,
    Wavelength,
    Intensity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Number {
    F64,
    F32,
    I64,
    I32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Compression {
    None,
    Zlib,
    /// MS-Numpress for m/z: differences from a straight line.
    Linear {
        zlib: bool,
    },
    /// MS-Numpress for counts: rounded to whole numbers.
    Positive {
        zlib: bool,
    },
    /// MS-Numpress for intensities: logarithms.
    Slof {
        zlib: bool,
    },
    /// Named in the file, not known here.
    Unknown(String),
}

#[derive(Debug, Clone)]
pub(super) struct Encoded {
    pub holds: Holds,
    pub number: Option<Number>,
    pub compression: Compression,
    /// Number of values as announced.
    pub length: usize,
    pub text: String,
}

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

impl Element {
    /// The points of the spectrum, sorted by m/z.
    pub fn decode(&self, path: &str, source: &dyn Source) -> Result<Spectrum> {
        let name = if self.info.id.is_empty() { format!("number {}", self.info.index) } else { self.info.id.clone() };
        let bad = |what: &str| Error::malformed(path, format!("the spectrum “{name}” {what}"));
        let limit = source.limits().points;
        let find = |kind: Holds| self.arrays.iter().find(|a| a.holds == kind);
        let (unit, x) = match (find(Holds::MassToCharge), find(Holds::Wavelength)) {
            (Some(x), _) => (Unit::MassToCharge, x),
            (None, Some(x)) => (Unit::Nanometre, x),
            _ if self.info.points == 0 => return Err(bad("has no points")),
            _ => return Err(bad("has no m/z values")),
        };
        let Some(y) = find(Holds::Intensity) else { return Err(bad("has no intensities")) };
        let announced = x.length;
        let mut x = x.values(path, limit)?;
        let mut intensity = y.values(path, limit)?;
        let mut remarks = Vec::new();
        if x.len() != intensity.len() {
            return Err(bad(&format!("has {} m/z values but {} intensities", x.len(), intensity.len())));
        }
        if x.is_empty() {
            return Err(bad("has no points"));
        }
        if x.len() != announced {
            remarks.push(format!("The file announces {announced} points, but holds {}.", x.len()));
        }
        if x.iter().chain(&intensity).any(|v| !v.is_finite()) {
            let good: Vec<(f64, f64)> =
                x.into_iter().zip(intensity).filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
            (x, intensity) = good.into_iter().unzip();
            remarks.push("Some points are not numbers and were left out.".to_owned());
            if x.is_empty() {
                return Err(bad("has no usable points"));
            }
        }
        if !x.is_sorted() {
            let mut points: Vec<(f64, f64)> = x.into_iter().zip(intensity).collect();
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            (x, intensity) = points.into_iter().unzip();
        }
        Ok(Spectrum { info: self.info.clone(), x, unit, intensity, remarks })
    }
}

impl Encoded {
    fn values(&self, path: &str, limit: usize) -> Result<Vec<f64>> {
        let bad = |what: String| Error::malformed(path, what);
        let too_large = || Error::new(ErrorKind::TooLarge, path, format!("a spectrum has more than {limit} points"));
        let zlib = match &self.compression {
            Compression::None => false,
            Compression::Zlib => true,
            Compression::Linear { zlib } | Compression::Positive { zlib } | Compression::Slof { zlib } => *zlib,
            Compression::Unknown(name) => {
                let message = format!("the points are packed with a method this program does not know ({name})");
                return Err(Error::unsupported(path, message));
            }
        };
        let mut text = self.text.clone().into_bytes();
        text.retain(|b| !b.is_ascii_whitespace());
        let mut bytes = BASE64.decode(&text).map_err(|e| bad(format!("the points are not valid base64: {e}")))?;
        let most = limit.saturating_mul(8);
        if zlib && !bytes.is_empty() {
            let mut out = Vec::new();
            ZlibDecoder::new(bytes.as_slice())
                .take(most as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| bad(format!("the points cannot be unpacked: {e}")))?;
            bytes = out;
        }
        if bytes.len() > most {
            return Err(too_large());
        }
        let little = Endian::Little;
        let values: Vec<f64> = match self.compression {
            Compression::Linear { .. } => linear(&bytes).ok_or_else(|| bad(NUMPRESS.to_owned()))?,
            Compression::Positive { .. } => positive(&bytes).ok_or_else(|| bad(NUMPRESS.to_owned()))?,
            Compression::Slof { .. } => slof(&bytes).ok_or_else(|| bad(NUMPRESS.to_owned()))?,
            _ => match self.number {
                Some(Number::F64) => f64s(&bytes, little).collect(),
                Some(Number::F32) => f32s(&bytes, little).map(f64::from).collect(),
                Some(Number::I64) => bytes.as_chunks::<8>().0.iter().map(|c| i64::from_le_bytes(*c) as f64).collect(),
                Some(Number::I32) => crate::bytes::i32s(&bytes, little).map(f64::from).collect(),
                None => return Err(bad("the file does not say how the points are stored".to_owned())),
            },
        };
        if values.len() > limit {
            return Err(too_large());
        }
        Ok(values)
    }
}

const NUMPRESS: &str = "the points packed with MS-Numpress are damaged";

/// The scaling factor at the beginning, big-endian.
fn scale(bytes: &[u8]) -> Option<(f64, &[u8])> {
    let (head, rest) = bytes.split_first_chunk::<8>()?;
    Some((f64::from_be_bytes(*head), rest))
}

/// Whole numbers in half bytes: a head with the number of leading halves that are zero (0 to 8) or all ones (9 to 15), then
/// the other halves, lowest first.
struct Halves<'a> {
    bytes: &'a [u8],
    /// Next half byte.
    at: usize,
}

impl Halves<'_> {
    fn half(&mut self) -> Option<u32> {
        let byte = *self.bytes.get(self.at / 2)?;
        let half = if self.at.is_multiple_of(2) { byte >> 4 } else { byte & 0xf };
        self.at += 1;
        Some(u32::from(half))
    }

    /// True if only the filler of the last byte is left, or nothing.
    fn is_done(&self) -> bool {
        let left = (self.bytes.len() * 2).saturating_sub(self.at);
        // A single half can only be a number of its own if it stands for zero (8).
        left == 0 || (left == 1 && self.bytes.last().is_some_and(|b| b & 0xf != 8))
    }

    fn number(&mut self) -> Option<u32> {
        let head = self.half()?;
        let (leading, mut value) = match head {
            0..=8 => (head, 0),
            _ => (head - 8, !(u32::MAX >> (4 * (head - 8)))),
        };
        for i in 0..8 - leading {
            value |= self.half()? << (4 * i);
        }
        Some(value)
    }
}

fn linear(bytes: &[u8]) -> Option<Vec<f64>> {
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let (scale, rest) = scale(bytes)?;
    let mut values = Vec::new();
    let mut last = [0i64; 2];
    let mut rest = rest;
    for slot in &mut last {
        if rest.is_empty() {
            return Some(values);
        }
        let (first, tail) = rest.split_first_chunk::<4>()?;
        *slot = i64::from(u32::from_le_bytes(*first));
        values.push(*slot as f64 / scale);
        rest = tail;
    }
    let mut halves = Halves { bytes: rest, at: 0 };
    while !halves.is_done() {
        let difference = i64::from(halves.number()?.cast_signed());
        let next = last[1].checked_mul(2)?.checked_sub(last[0])?.checked_add(difference)?;
        values.push(next as f64 / scale);
        last = [last[1], next];
    }
    Some(values)
}

fn positive(bytes: &[u8]) -> Option<Vec<f64>> {
    let mut halves = Halves { bytes, at: 0 };
    let mut values = Vec::new();
    while !halves.is_done() {
        values.push(f64::from(halves.number()?));
    }
    Some(values)
}

fn slof(bytes: &[u8]) -> Option<Vec<f64>> {
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let (scale, rest) = scale(bytes)?;
    let (pairs, []) = rest.as_chunks::<2>() else { return None };
    Some(pairs.iter().map(|c| (f64::from(u16::from_le_bytes(*c)) / scale).exp() - 1.0).collect())
}
