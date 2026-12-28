//! NMRPipe files: a head of 512 numbers, followed by the data as 32-bit floating-point numbers.
//!
//! The positions in the head and the arrangement of the data follow nmrglue (`nmrglue/fileio/pipe.py`, BSD-3-Clause,
//! Copyright (c) 2010-2015 Jonathan J. Helmus).
//!
//! What is read: 1D and 2D data in one file, in the time or frequency domain or mixed, transposed or not. What is not: 3D
//! and 4D data, whether spread over many files (`test%03d.ft3`) or in one stream; they are listed with that explanation.
//!
//! The format stores neither the pulse sequence nor, in many files, the nucleus. The kind of experiment therefore often
//! stays open.

use crate::bytes::{Endian, check_points, f32s, file_name, parent, replace_invalid, text};
use crate::classify::{Clues, classify, nucleus, nucleus_at, proton_mhz};
use crate::data::{Axis, Block, Dataset, Domain, Encoding2D, Unit};
use crate::error::{Error, Result};
use crate::experiment::Experiment;
use crate::formats::quadrants::{IMAGINARY_ROWS_LEFT_OUT, Quadrants};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use std::collections::BTreeMap;

const HEAD_NUMBERS: usize = 512;
const HEAD_BYTES: usize = HEAD_NUMBERS * 4;
/// The third number of the head says in which byte order the file was written.
const BYTE_ORDER_MARK: f32 = 2.345;

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds = Vec::new();
    // Planes of one 3D or 4D spectrum: name with digits replaced, first file, number of files.
    let mut stacks: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for entry in source.entries().iter().filter(|e| e.bytes >= 12) {
        let Some(endian) = source.head(&entry.path, 12).ok().and_then(|b| byte_order(&b)) else { continue };
        let head = source.head(&entry.path, HEAD_BYTES).ok().and_then(|b| Head::parse(&b, endian));
        let Some(head) = head else {
            let error = Error::truncated(&entry.path, HEAD_BYTES as u64, entry.bytes);
            finds.push(find(&entry.path, 1, Domain::Frequency, Experiment::unknown(), FindStatus::Damaged { error }));
            continue;
        };
        let count = head.dimensions();
        if count > 2 {
            let pattern: String = entry.path.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
            if let Some((_, files)) = stacks.get_mut(&pattern) {
                *files += 1;
                continue;
            }
            stacks.insert(pattern, (finds.len(), 1));
        }
        finds.push(match Shape::new(&head, &entry.path, entry.bytes) {
            Ok(shape) => {
                let domain = if shape.any_time() { Domain::Time } else { Domain::Frequency };
                let dimensions = if shape.slow.is_some() { 2 } else { 1 };
                find(&entry.path, dimensions, domain, shape.experiment(&head), FindStatus::Readable)
            }
            Err(error) => {
                let domain = if head.axis(2).is_frequency { Domain::Frequency } else { Domain::Time };
                let dimensions = u8::try_from(count).unwrap_or(u8::MAX);
                find(&entry.path, dimensions, domain, Experiment::unknown(), FindStatus::Damaged { error })
            }
        });
    }
    for (first, files) in stacks.into_values().filter(|(_, files)| *files > 1) {
        if let Some(Find { status: FindStatus::Damaged { error }, .. }) = finds.get_mut(first) {
            error.message = format!("{}; this is the first of {files} files", error.message);
        }
    }
    finds
}

fn find(path: &str, dimensions: u8, domain: Domain, experiment: Experiment, status: FindStatus) -> Find {
    // `test.fid`, `test.ft1` and `test.ft2` are steps of one processing.
    let stem = file_name(path).rsplit_once('.').map_or(file_name(path), |(stem, _)| stem);
    Find {
        format: Format::NmrPipe,
        path: path.to_owned(),
        part: String::new(),
        group: crate::bytes::join(parent(path), stem),
        domain,
        dimensions,
        experiment,
        status,
    }
}

fn byte_order(bytes: &[u8]) -> Option<Endian> {
    [Endian::Little, Endian::Big].into_iter().find(|&endian| {
        let mut numbers = f32s(bytes, endian);
        // The first number is always zero.
        numbers.next().is_some_and(|n| n == 0.0) && numbers.nth(1).is_some_and(|n| (n - BYTE_ORDER_MARK).abs() < 1e-5)
    })
}

struct Head {
    endian: Endian,
    numbers: Vec<f32>,
    title: String,
}

/// What the head says about one dimension.
#[derive(Debug, Clone, PartialEq)]
struct AxisHead {
    label: String,
    width_hz: f64,
    /// Observe frequency in MHz.
    mhz: f64,
    /// Frequency of the last point in Hz.
    origin_hz: f64,
    carrier_ppm: f64,
    is_frequency: bool,
    is_complex: bool,
    /// How signs alternate from point to point.
    signs: i64,
}

impl Head {
    fn parse(bytes: &[u8], endian: Endian) -> Option<Self> {
        let bytes = bytes.get(..HEAD_BYTES)?;
        let mut head = Self { endian, numbers: f32s(bytes, endian).collect(), title: String::new() };
        head.title = head.string(bytes, 297, 60);
        Some(head)
    }

    fn number(&self, position: usize) -> f64 {
        self.numbers.get(position).filter(|n| n.is_finite()).map_or(0.0, |&n| f64::from(n))
    }

    fn integer(&self, position: usize) -> i64 {
        self.number(position).round() as i64
    }

    fn size(&self, position: usize) -> usize {
        usize::try_from(self.integer(position)).unwrap_or(0)
    }

    /// Text is stored as bytes in the place of numbers, not affected by the byte order.
    fn string(&self, bytes: &[u8], position: usize, length: usize) -> String {
        let bytes = bytes.get(position * 4..position * 4 + length).unwrap_or(&[]);
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        text(bytes.get(..end).unwrap_or(&[])).trim().to_owned()
    }

    fn dimensions(&self) -> usize {
        self.size(9).max(1)
    }

    /// `FDF2` is the directly detected dimension, `FDF1` the indirect one, wherever they stand in the file.
    fn axis(&self, name: u8) -> AxisHead {
        let [label, width, mhz, origin, carrier, frequency, real, signs] = match name {
            1 => [18, 229, 218, 249, 67, 222, 55, 475],
            _ => [16, 100, 119, 101, 66, 220, 56, 64],
        };
        let label = self.numbers.get(label..label + 2).unwrap_or(&[]).iter().flat_map(|n| match self.endian {
            Endian::Little => n.to_le_bytes(),
            Endian::Big => n.to_be_bytes(),
        });
        let label: Vec<u8> = label.take_while(|&b| b != 0).collect();
        AxisHead {
            label: text(&label).trim().to_owned(),
            width_hz: self.number(width),
            mhz: self.number(mhz),
            origin_hz: self.number(origin),
            carrier_ppm: self.number(carrier),
            is_frequency: self.integer(frequency) != 0,
            is_complex: self.integer(real) != 1,
            signs: self.integer(signs),
        }
    }
}

/// One dimension as stored: how many points, and whether real and imaginary parts are both there.
struct Side {
    head: AxisHead,
    points: usize,
}

struct Shape {
    /// Dimension that varies fastest; its imaginary parts follow the real parts of each row.
    fast: Side,
    /// Dimension of the rows; with complex data real and imaginary rows alternate and `points` counts pairs.
    slow: Option<Side>,
    transposed: bool,
}

impl Shape {
    fn new(head: &Head, path: &str, file_bytes: u64) -> Result<Self> {
        let count = head.dimensions();
        if count > 2 {
            return Err(Error::unsupported(
                path,
                format!("{count}-dimensional NMRPipe data are not supported, only one- and two-dimensional ones"),
            ));
        }
        let transposed = count == 2 && head.integer(221) != 0;
        let (fast, slow) = if transposed { (head.axis(1), head.axis(2)) } else { (head.axis(2), head.axis(1)) };
        let points = head.size(99);
        let values = usize::try_from(file_bytes).unwrap_or(usize::MAX) / 4;
        let values = values.saturating_sub(HEAD_NUMBERS);
        let row = points.saturating_mul(if fast.is_complex { 2 } else { 1 });
        let stated = if count == 2 { head.size(219).max(1) } else { 1 };
        if row == 0 {
            return Err(Error::malformed(path, "the file states a size of zero points"));
        }
        let expected = row.saturating_mul(stated);
        if values < expected {
            let bytes = (expected as u64).saturating_mul(4).saturating_add(HEAD_BYTES as u64);
            return Err(Error::truncated(path, bytes, file_bytes));
        }
        let slow = if stated > 1 {
            let mut rows = stated;
            // Of data that are complex in this dimension only, some versions count the pairs.
            if slow.is_complex && !fast.is_complex && values / row == stated.saturating_mul(2) {
                rows = stated * 2;
            }
            let points = if slow.is_complex { rows / 2 } else { rows };
            Some(Side { head: slow, points })
        } else {
            None
        };
        Ok(Self { fast: Side { head: fast, points }, slow, transposed })
    }

    fn any_time(&self) -> bool {
        !self.fast.head.is_frequency || self.slow.as_ref().is_some_and(|s| !s.head.is_frequency)
    }

    fn direct(&self) -> &AxisHead {
        match &self.slow {
            Some(slow) if self.transposed => &slow.head,
            _ => &self.fast.head,
        }
    }

    fn indirect(&self) -> Option<&AxisHead> {
        self.slow.as_ref().map(|slow| if self.transposed { &self.fast.head } else { &slow.head })
    }

    /// Nuclei of the direct and the indirect dimension, from the labels and the ratio of the frequencies.
    fn nuclei(&self) -> (Option<String>, Option<String>) {
        let direct = self.direct();
        let by_label = |axis: &AxisHead| nucleus(&axis.label).or_else(|| by_atom_name(&axis.label));
        let Some(indirect) = self.indirect() else { return (by_label(direct), None) };
        let (a, b) = (by_label(direct), by_label(indirect));
        let proton = |known: &Option<String>, axis: &AxisHead| proton_mhz(known.as_deref()?, axis.mhz);
        let fits = |known: &Option<String>, axis: &AxisHead, magnet: f64| {
            known.as_deref().and_then(|n| proton_mhz(n, axis.mhz)).is_some_and(|m| (m / magnet - 1.0).abs() < 1e-3)
        };
        // Labels are typed by hand. They count if they agree with the frequencies; if one is missing, these supply it.
        let magnets = [proton(&a, direct), proton(&b, indirect), Some(direct.mhz)];
        for magnet in magnets.into_iter().flatten().filter(|m| *m > 0.0) {
            let other = |known: &Option<String>, axis: &AxisHead| {
                if fits(known, axis, magnet) { known.clone() } else { nucleus_at(axis.mhz, magnet).map(str::to_owned) }
            };
            if let (Some(a), Some(b)) = (other(&a, direct), other(&b, indirect)) {
                return (Some(a), Some(b));
            }
        }
        (a, b)
    }

    fn experiment(&self, head: &Head) -> Experiment {
        let (direct, indirect) = self.nuclei();
        let verdict = classify(&Clues {
            direct: direct.as_deref(),
            indirect: indirect.as_deref(),
            dimensions: if self.slow.is_some() { 2 } else { 1 },
            ..Clues::default()
        });
        let mut experiment = Experiment::unknown();
        experiment.kind = verdict.kind;
        experiment.basis = verdict.basis;
        experiment.edited = verdict.edited;
        experiment.title = (!head.title.is_empty()).then(|| head.title.clone());
        experiment.spectrometer_mhz = direct.and_then(|nucleus| proton_mhz(&nucleus, self.direct().mhz));
        experiment.temperature_k = Some(head.number(157)).filter(|t| (100.0..1000.0).contains(t));
        experiment.date = date(head);
        experiment
    }
}

/// Labels in protein spectra name atoms: `HN`, `HA`, `CA`, `CO`.
fn by_atom_name(label: &str) -> Option<String> {
    if label.is_empty() || label.len() > 3 || !label.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    match label.to_ascii_uppercase().chars().next()? {
        'H' => Some("1H".to_owned()),
        'C' => Some("13C".to_owned()),
        'N' => Some("15N".to_owned()),
        _ => None,
    }
}

fn date(head: &Head) -> Option<String> {
    let [year, month, day] = [296, 294, 295].map(|position| head.integer(position));
    ((1970..2200).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

fn quadrants(shape: &Shape, bytes: &[u8], endian: Endian) -> Quadrants {
    let columns = shape.fast.points;
    let (rows, pairs) = shape.slow.as_ref().map_or((1, false), |s| (s.points, s.head.is_complex));
    let complex = shape.fast.head.is_complex;
    let size = rows.saturating_mul(columns);
    let part = |present: bool| present.then(|| Vec::with_capacity(size));
    let mut all =
        Quadrants { rows, columns, rr: Vec::new(), ri: part(complex), ir: part(pairs), ii: part(pairs && complex) };
    all.rr.reserve_exact(size);
    let row_bytes = columns.saturating_mul(4).max(1);
    let mut pieces = bytes.chunks_exact(row_bytes).map(|piece| f32s(piece, endian).map(f64::from));
    for _ in 0..rows {
        for target in [Some(&mut all.rr), all.ri.as_mut(), all.ir.as_mut(), all.ii.as_mut()].into_iter().flatten() {
            target.extend(pieces.next().into_iter().flatten());
        }
    }
    all
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let path = &find.path;
    let start = source.head(path, HEAD_BYTES)?;
    let endian = byte_order(&start).ok_or_else(|| Error::malformed(path, "this is not an NMRPipe file"))?;
    let head =
        Head::parse(&start, endian).ok_or_else(|| Error::truncated(path, HEAD_BYTES as u64, start.len() as u64))?;
    let shape = Shape::new(&head, path, source.size(path).unwrap_or(0))?;
    let rows = shape.slow.as_ref().map_or(1, |s| s.points * if s.head.is_complex { 2 } else { 1 });
    let parts = if shape.fast.head.is_complex { 2 } else { 1 };
    check_points(source, path, &[rows, shape.fast.points, parts])?;

    let bytes = source.read(path)?;
    let mut data = quadrants(&shape, bytes.get(HEAD_BYTES..).unwrap_or(&[]), endian);
    drop(bytes);
    if shape.transposed && shape.slow.is_some() {
        data = data.transpose();
    }

    let mut remarks = Vec::new();
    if shape.direct().is_frequency {
        // The transform of this program leaves the opposite sign of what `Block` asks for.
        data.ri.iter_mut().chain(&mut data.ii).flatten().for_each(|v| *v = -*v);
    }
    let (direct_nucleus, indirect_nucleus) = shape.nuclei();
    let mut direct = axis(shape.direct(), data.columns, None, &mut remarks);
    if direct_nucleus.is_none() {
        remarks.push("the file does not name the nucleus".into());
    }
    direct.nucleus = direct_nucleus;
    // Filter delay of data converted from Bruker, still to be corrected.
    let delay = head.number(40);
    if direct.domain == Domain::Time && (0.0..1e4).contains(&delay) && delay > 0.0 && head.integer(41) >= 0 {
        direct.group_delay = Some(delay);
    }

    let mut axes = vec![direct];
    if let Some(indirect) = shape.indirect() {
        let encoding = (!indirect.is_frequency).then(|| encoding_of(&head, indirect, data.ir.is_some()));
        if encoding.is_none() && data.ir.take().is_some() {
            remarks.push(IMAGINARY_ROWS_LEFT_OUT.into());
        }
        if indirect.signs & 16 != 0 {
            data.negate_imaginary_rows();
        } else if matches!(encoding, Some(Encoding2D::States | Encoding2D::StatesTppi)) {
            remarks.push(
                "the format does not state the sense of rotation in the indirect dimension; after a transform its axis may be mirrored"
                    .into(),
            );
        }
        let rows = if data.ir.is_some() { data.rows * 2 } else { data.rows };
        let mut axis = axis(indirect, rows, encoding, &mut remarks);
        axis.nucleus = indirect_nucleus;
        axes.insert(0, axis);
    }
    let (mut re, mut im) = data.into_rows();
    remarks.extend(replace_invalid(&mut re, im.as_deref_mut().unwrap_or(&mut [])));
    let mut result = Dataset::new(axes, Block { re, im }, shape.experiment(&head));
    result.remarks = remarks;
    Ok(result)
}

/// How the rows of an indirect dimension in the time domain encode it.
fn encoding_of(head: &Head, axis: &AxisHead, pairs: bool) -> Encoding2D {
    match (pairs, head.integer(256)) {
        (true, _) if matches!(axis.signs & 15, 1 | 2) => Encoding2D::StatesTppi,
        (true, _) => Encoding2D::States,
        (false, 1) => Encoding2D::Tppi,
        (false, _) => Encoding2D::Qf,
    }
}

fn axis(head: &AxisHead, size: usize, encoding: Option<Encoding2D>, remarks: &mut Vec<String>) -> Axis {
    let width = Some(head.width_hz).filter(|w| *w > 0.0);
    let mhz = Some(head.mhz).filter(|f| *f > 0.0);
    let points = size.max(1) as f64;
    let mut axis = match (head.is_frequency, width, mhz) {
        (true, Some(width), Some(mhz)) => {
            let step = width / points;
            let first = head.origin_hz + step * (points - 1.0);
            Axis::new(size, Domain::Frequency, Unit::Ppm, first / mhz, -step / mhz)
        }
        (true, Some(width), None) => {
            let step = width / points;
            Axis::new(size, Domain::Frequency, Unit::Hertz, head.origin_hz + step * (points - 1.0), -step)
        }
        (false, Some(width), _) => {
            // Rows per increment of one over the width.
            let rows = if matches!(encoding, None | Some(Encoding2D::Qf)) { 1.0 } else { 2.0 };
            Axis::new(size, Domain::Time, Unit::Seconds, 0.0, 1.0 / (width * rows))
        }
        (is_frequency, None, _) => {
            remarks.push("the file does not state the spectral width; the axis counts points".into());
            let domain = if is_frequency { Domain::Frequency } else { Domain::Time };
            Axis::new(size, domain, Unit::Points, 0.0, 1.0)
        }
    };
    axis.width_hz = width;
    axis.reference_mhz = mhz;
    axis.centre_ppm = mhz.map(|_| head.carrier_ppm);
    axis.encoding = encoding;
    axis
}
