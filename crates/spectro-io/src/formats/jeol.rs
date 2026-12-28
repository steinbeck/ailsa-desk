//! JEOL Delta files (`.jdf`).
//!
//! A head of 1360 bytes (always big-endian), a list of parameters, lists of positions of irregular axes, the data in tiles,
//! and the text of the pulse program. The layout follows nmrglue (`nmrglue/fileio/jeol.py`, BSD-3-Clause, Copyright (c)
//! 2010-2015 Jonathan J. Helmus); axes, sense of rotation, delay of the digital filter and sampling lists were worked out
//! with files of several laboratories.
//!
//! What is read: 1D and 2D data, raw and processed, 32- and 64-bit numbers, non-uniformly sampled 2D data. What is not: more
//! than two dimensions.

use crate::bytes::{Endian, check_points, f32s, f64s, file_name, parent, replace_invalid, text};
use crate::classify::{Clues, Indirect, classify, nucleus, proton_mhz};
use crate::data::{Axis, Block, Dataset, Domain, Encoding2D, Sampling, Unit};
use crate::error::{Error, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::formats::pairs;
use crate::formats::quadrants::{IMAGINARY_ROWS_LEFT_OUT, Quadrants};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use std::collections::HashMap;

const MAGIC: &[u8; 8] = b"JEOL.NMR";
const HEAD_BYTES: usize = 1360;
const PARAMETER_BYTES: usize = 64;
/// More than any file has; keeps damaged ones from costing time.
const PARAMETERS_MAX: usize = 20_000;
const PROGRAM_MAX: usize = 1 << 20;
/// Seconds from 1970 to 1990, where the time of these files starts.
const EPOCH: i64 = 631_152_000;

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let candidates = source.entries().iter().filter(|entry| {
        let is_named = file_name(&entry.path).to_ascii_lowercase().ends_with(".jdf");
        (is_named || entry.bytes >= HEAD_BYTES as u64)
            && source.head(&entry.path, MAGIC.len()).is_ok_and(|b| b == MAGIC || (is_named && b.len() < MAGIC.len()))
    });
    let mut finds: Vec<Find> = candidates.map(|entry| scan_file(source, &entry.path)).collect();
    // Delta stores each step of the processing in a file of its own (`sample-1.jdf`, `sample-2.jdf`). They belong together if
    // they lie in one folder and were started in the same second with the same sequence.
    let mut first: HashMap<(String, String, Option<String>), String> = HashMap::new();
    for find in &mut finds {
        let experiment = &find.experiment;
        if let Some(date) = experiment.date.clone() {
            let key = (parent(&find.path).to_owned(), date, experiment.pulse_sequence.clone());
            find.group = first.entry(key).or_insert_with(|| find.path.clone()).clone();
        }
    }
    finds
}

fn scan_file(source: &dyn Source, path: &str) -> Find {
    // Everything but the data themselves is needed; the program stands behind them.
    let file = source.read(path).and_then(|bytes| File::parse(&bytes, path));
    let (domain, dimensions, experiment, status) = match file {
        Err(error) => (Domain::Time, 1, Experiment::unknown(), FindStatus::Damaged { error }),
        Ok(file) => {
            let domain = if file.dimensions.iter().any(Dimension::is_time) { Domain::Time } else { Domain::Frequency };
            let count = u8::try_from(file.dimensions.len()).unwrap_or(u8::MAX);
            let status = match file.layout(source, path) {
                Ok(_) => FindStatus::Readable,
                Err(error) => FindStatus::Damaged { error },
            };
            (domain, count, file.experiment(), status)
        }
    };
    Find {
        format: Format::Jeol,
        path: path.to_owned(),
        part: String::new(),
        group: path.to_owned(),
        domain,
        dimensions,
        experiment,
        status,
    }
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let path = &find.path;
    let bytes = source.read(path)?;
    let file = File::parse(&bytes, path)?;
    let layout = file.layout(source, path)?;
    let mut data = file.quadrants(&bytes, &layout);
    let mut remarks = Vec::new();

    let mut direct = file.dimensions.first();
    let mut indirect = file.dimensions.get(1);
    if let (Some(first), Some(second)) = (direct, indirect)
        && first.letter == 'y'
        && second.letter == 'x'
    {
        data = data.transpose();
        (direct, indirect) = (indirect, direct);
    }
    let direct = direct.ok_or_else(|| Error::malformed(path, "the file describes no dimension"))?;

    let experiment = file.experiment();
    let mut direct_axis = file.axis(direct, None, &mut remarks);
    if direct.is_time() {
        direct_axis.group_delay = file.group_delay(direct_axis.step, &mut remarks);
        // The software multiplies the imaginary part by -1 before it transforms.
        data.ri.iter_mut().chain(&mut data.ii).flatten().for_each(|v| *v = -*v);
    }
    let mut axes = vec![direct_axis];
    if let Some(indirect) = indirect {
        let axis = if file.is_series() {
            remarks.push(format!("a series of {} one-dimensional spectra", indirect.used()));
            data.ir = None;
            Axis::new(indirect.used(), Domain::Time, Unit::Points, 0.0, 1.0)
        } else if indirect.is_time() {
            let encoding = match indirect.kind {
                // Pairs of echo and antiecho; the software calls them N and P type and reverses the axis.
                Kind::Complex if indirect.reversed => Encoding2D::EchoAntiecho,
                // Otherwise the file does not say which kind of pairs these are.
                Kind::Complex => {
                    let found = pairs::recognise(&data, direct.is_time());
                    if found.is_none() {
                        remarks.push(
                            "the file does not state how the indirect dimension was recorded, and the data do not tell; if signals appear twice, mirrored about the middle of the axis, it was echo/antiecho"
                                .into(),
                        );
                    }
                    if found == Some(Encoding2D::EchoAntiecho) {
                        // Here the antiecho comes first.
                        data.exchange_rows_of_pairs();
                        Encoding2D::EchoAntiecho
                    } else {
                        data.negate_imaginary_rows();
                        Encoding2D::States
                    }
                }
                Kind::Tppi => Encoding2D::Tppi,
                Kind::Real | Kind::RealComplex | Kind::Envelope => Encoding2D::Qf,
            };
            if encoding == Encoding2D::Qf && !indirect.reversed {
                remarks.push("the indirect axis may be mirrored: the file states an unusual sense of rotation".into());
            }
            let mut axis = file.axis(indirect, Some(encoding), &mut remarks);
            if indirect.is_listed {
                axis.sampling = file.sampling(&bytes, indirect, &mut remarks);
            }
            axis
        } else {
            if data.ir.take().is_some() {
                remarks.push(IMAGINARY_ROWS_LEFT_OUT.into());
            }
            file.axis(indirect, None, &mut remarks)
        };
        axes.insert(0, axis);
    }
    drop(bytes);
    let (mut re, mut im) = data.into_rows();
    remarks.extend(replace_invalid(&mut re, im.as_deref_mut().unwrap_or(&mut [])));
    let mut result = Dataset::new(axes, Block { re, im }, experiment);
    result.remarks = remarks;
    Ok(result)
}

/// How the points of an axis are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Real,
    Tppi,
    Complex,
    /// Real in this dimension, while the data as a whole have one imaginary part.
    RealComplex,
    Envelope,
}

impl Kind {
    fn new(code: u8) -> Option<Self> {
        Some(match code {
            1 => Self::Real,
            2 => Self::Tppi,
            3 => Self::Complex,
            4 => Self::RealComplex,
            5 => Self::Envelope,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quantity {
    Seconds,
    Hertz,
    Ppm,
    Other,
}

/// A unit with prefix: the quantity and the factor that turns a number into it.
#[derive(Debug, Clone, Copy)]
struct Scale {
    quantity: Quantity,
    factor: f64,
}

impl Scale {
    /// Two bytes: prefix and power in the halves of the first, the unit in the second.
    fn new(prefix_and_power: u8, unit: u8) -> Self {
        // The prefix counts in steps of a thousand; positive numbers make smaller.
        let prefix = i32::from(prefix_and_power.cast_signed() >> 4);
        let quantity = match unit {
            13 => Quantity::Hertz,
            26 => Quantity::Ppm,
            28 => Quantity::Seconds,
            _ => Quantity::Other,
        };
        Self { quantity, factor: 10f64.powi(-3 * prefix) }
    }
}

#[derive(Debug, Clone)]
struct Dimension {
    /// Name of the dimension in the parameters: `x` for the directly detected one.
    letter: char,
    kind: Kind,
    scale: Scale,
    /// Points stored, filled up to whole tiles or a power of two.
    stored: usize,
    /// First and last of the points that count.
    start: usize,
    stop: usize,
    /// Axis values at these two.
    first: f64,
    last: f64,
    title: String,
    /// Frequency at 0 ppm in MHz.
    base_mhz: f64,
    reversed: bool,
    /// The positions stand in a list instead of being evenly spaced.
    is_listed: bool,
    list: (usize, usize),
}

impl Dimension {
    fn is_time(&self) -> bool {
        self.scale.quantity == Quantity::Seconds
    }

    fn used(&self) -> usize {
        self.stop.saturating_sub(self.start).saturating_add(1)
    }
}

enum Value {
    Text(String),
    /// In the basic unit (Hz, s, ppm, ...).
    Number(f64),
}

struct File {
    endian: Endian,
    is_64_bit: bool,
    format: u8,
    dimensions: Vec<Dimension>,
    title: String,
    site: String,
    data_start: usize,
    parameters: HashMap<String, Value>,
    /// Text of the pulse program with the values used.
    program: String,
    file_bytes: usize,
}

struct Layout {
    tile: usize,
    /// Real, or real and imaginary in one or both dimensions.
    sections: usize,
    values_per_section: usize,
}

/// Reads numbers at fixed places; outside of the file they count as zero.
struct Bytes<'a>(&'a [u8], Endian);

impl Bytes<'_> {
    fn array<const N: usize>(&self, at: usize) -> [u8; N] {
        let found = self.0.get(at..).and_then(|b| b.first_chunk::<N>()).copied().unwrap_or([0; N]);
        match self.1 {
            Endian::Little => found,
            Endian::Big => {
                let mut turned = found;
                turned.reverse();
                turned
            }
        }
    }
    fn u8(&self, at: usize) -> u8 {
        self.0.get(at).copied().unwrap_or(0)
    }
    fn i16(&self, at: usize) -> i16 {
        i16::from_le_bytes(self.array(at))
    }
    fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.array(at))
    }
    fn u32(&self, at: usize) -> usize {
        usize::try_from(u32::from_le_bytes(self.array(at))).unwrap_or(usize::MAX)
    }
    fn u64(&self, at: usize) -> usize {
        usize::try_from(u64::from_le_bytes(self.array(at))).unwrap_or(usize::MAX)
    }
    fn f64(&self, at: usize) -> f64 {
        f64::from_le_bytes(self.array(at))
    }
    fn text(&self, at: usize, length: usize) -> String {
        let bytes = self.0.get(at..at.saturating_add(length)).unwrap_or(&[]);
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        text(bytes.get(..end).unwrap_or(&[])).trim().to_owned()
    }
}

impl File {
    fn parse(bytes: &[u8], path: &str) -> Result<Self> {
        if !bytes.starts_with(MAGIC) {
            return Err(Error::malformed(path, "this is not a JEOL Delta file"));
        }
        if bytes.len() < HEAD_BYTES {
            return Err(Error::truncated(path, HEAD_BYTES as u64, bytes.len() as u64));
        }
        let head = Bytes(bytes, Endian::Big);
        let endian = match head.u8(8) {
            0 => Endian::Big,
            1 => Endian::Little,
            _ => return Err(Error::malformed(path, "the byte order stated in the file is not valid")),
        };
        let is_64_bit = match head.u8(14) >> 6 {
            0 => true,
            1 => false,
            _ => return Err(Error::unsupported(path, "the file contains numbers of an unknown type")),
        };
        let count = usize::from(head.u8(12)).clamp(1, 8);
        let dimensions = (0..count).map(|i| dimension(&head, i, path)).collect::<Result<Vec<_>>>()?;
        let (parameters_start, program_start) = (head.u32(1212), head.u64(1296));
        let program_end = program_start.saturating_add(head.u32(1304).min(PROGRAM_MAX)).min(bytes.len());
        Ok(Self {
            endian,
            is_64_bit,
            format: head.u8(14) & 0x3f,
            dimensions,
            title: head.text(48, 124),
            site: head.text(424, 128),
            data_start: head.u32(1284),
            parameters: parameters(&Bytes(bytes, endian), parameters_start),
            program: text(bytes.get(program_start..program_end).unwrap_or(&[])),
            file_bytes: bytes.len(),
        })
    }

    fn layout(&self, source: &dyn Source, path: &str) -> Result<Layout> {
        let kinds: Vec<Kind> = self.dimensions.iter().map(|d| d.kind).collect();
        let (tile, sections) = match (self.format, &kinds[..]) {
            (1, [Kind::Real | Kind::Tppi]) => (8, 1),
            (1, [Kind::Complex | Kind::RealComplex]) => (8, 2),
            (2 | 12, [x, y]) => {
                let tile = if self.format == 2 { 32 } else { 4 };
                let sections = match (x, y) {
                    (Kind::Envelope, _) | (_, Kind::Envelope) => {
                        return Err(Error::unsupported(path, "data stored as an envelope are not supported"));
                    }
                    (Kind::RealComplex, _) | (_, Kind::RealComplex) => 2,
                    (Kind::Complex, Kind::Complex) => 4,
                    (Kind::Complex, _) | (_, Kind::Complex) => 2,
                    _ => 1,
                };
                (tile, sections)
            }
            (3..=8 | 13 | 14, _) => {
                return Err(Error::unsupported(path, "data with more than two dimensions are not supported"));
            }
            _ => return Err(Error::unsupported(path, "the data are arranged in an unknown way")),
        };
        let sizes: Vec<usize> = self.dimensions.iter().map(|d| d.stored).collect();
        let values = check_points(source, path, &[&sizes[..], &[sections]].concat())?;
        // In two dimensions whole tiles are stored.
        if self.dimensions.len() == 2 && sizes.iter().any(|n| n % tile != 0) {
            return Err(Error::malformed(path, "the size stated in the file does not fit the arrangement of the data"));
        }
        let width = if self.is_64_bit { 8 } else { 4 };
        let end = self.data_start.saturating_add(values.saturating_mul(width));
        if self.data_start < HEAD_BYTES || end > self.file_bytes {
            return Err(Error::truncated(path, end as u64, self.file_bytes as u64));
        }
        Ok(Layout { tile, sections, values_per_section: values / sections })
    }

    fn quadrants(&self, bytes: &[u8], layout: &Layout) -> Quadrants {
        let mut sections = (0..layout.sections).map(|i| self.section(bytes, layout, i));
        let x_is_complex = self.dimensions.iter().any(|d| d.kind == Kind::RealComplex)
            || self.dimensions.first().is_some_and(|d| d.kind == Kind::Complex);
        let rr = sections.next().unwrap_or_default();
        let ri = if x_is_complex { sections.next() } else { None };
        let ir = sections.next();
        let ii = sections.next();
        Quadrants {
            rows: self.dimensions.get(1).map_or(1, Dimension::used),
            columns: self.dimensions.first().map_or(0, Dimension::used),
            rr,
            ri,
            ir,
            ii,
        }
    }

    /// One part of the data in rows, limited to the points that count.
    fn section(&self, bytes: &[u8], layout: &Layout, index: usize) -> Vec<f64> {
        let width = if self.is_64_bit { 8 } else { 4 };
        let start =
            self.data_start.saturating_add(index.saturating_mul(layout.values_per_section).saturating_mul(width));
        let end = start.saturating_add(layout.values_per_section.saturating_mul(width));
        let bytes = bytes.get(start..end).unwrap_or(&[]);
        let (Some(x), y) = (self.dimensions.first(), self.dimensions.get(1)) else { return Vec::new() };
        let columns = x.start..x.stop.saturating_add(1);
        let Some(y) = y else { return self.numbers(bytes.get(columns.start * width..columns.end * width)).collect() };

        let tile = layout.tile;
        let tiles_per_row = x.stored / tile;
        let mut values = Vec::with_capacity(x.used().saturating_mul(y.used()));
        for row in y.start..=y.stop {
            for tile_column in columns.start / tile..=x.stop / tile {
                let number = row / tile * tiles_per_row + tile_column;
                let line = (number * tile + row % tile) * tile;
                let from = columns.start.max(tile_column * tile) - tile_column * tile;
                let to = columns.end.min((tile_column + 1) * tile) - tile_column * tile;
                values.extend(self.numbers(bytes.get((line + from) * width..(line + to) * width)));
            }
        }
        values
    }

    fn numbers<'a>(&self, bytes: Option<&'a [u8]>) -> impl Iterator<Item = f64> + 'a {
        let bytes = bytes.unwrap_or(&[]);
        let (wide, narrow) = if self.is_64_bit { (bytes, &[][..]) } else { (&[][..], bytes) };
        f64s(wide, self.endian).chain(f32s(narrow, self.endian).map(f64::from))
    }

    fn number(&self, name: &str) -> Option<f64> {
        match self.parameters.get(name)? {
            Value::Number(n) => Some(*n),
            Value::Text(_) => None,
        }
    }

    fn text(&self, name: &str) -> Option<&str> {
        match self.parameters.get(name)? {
            Value::Text(t) => Some(t.as_str()).filter(|t| !t.is_empty()),
            Value::Number(_) => None,
        }
    }

    /// A setting in the text of the pulse program: `selection_angle => 135[deg], 45[deg]->135[deg], help "..."`.
    fn setting(&self, name: &str) -> Option<&str> {
        self.program.lines().find_map(|line| {
            let rest = line.trim_start().strip_prefix(name)?.trim_start();
            let value =
                rest.strip_prefix("=>").or_else(|| rest.strip_prefix("=?")).or_else(|| rest.strip_prefix('='))?;
            let value = value.trim_start();
            Some(match value.strip_prefix('"') {
                Some(quoted) => quoted.split('"').next().unwrap_or(quoted),
                None => value.split([',', ';']).next().unwrap_or(value).trim(),
            })
        })
    }

    /// True if the second dimension is a list of delays or the like.
    fn is_series(&self) -> bool {
        let indirect = self.verdict().indirect;
        self.dimensions.get(1).is_some_and(|y| {
            if indirect == Indirect::Coupling {
                return false;
            }
            let is_shift = y.scale.quantity == Quantity::Ppm || self.nucleus_of(y).is_some() || y.kind == Kind::Complex;
            !is_shift || (indirect == Indirect::Series && y.kind == Kind::Real)
        })
    }

    fn nucleus_of(&self, dimension: &Dimension) -> Option<String> {
        self.text(&format!("{}_domain", dimension.letter)).and_then(nucleus).or_else(|| nucleus(&dimension.title))
    }

    fn sequence(&self) -> Option<&str> {
        // The parameter holds 16 letters only.
        self.setting("experiment").filter(|s| !s.is_empty()).or_else(|| self.text("experiment"))
    }

    fn verdict(&self) -> crate::classify::Verdict {
        let nuclei: Vec<Option<String>> = self.dimensions.iter().map(|d| self.nucleus_of(d)).collect();
        let angle = self.number("selection_angle").or_else(|| {
            let setting = self.setting("selection_angle")?;
            setting.split('[').next()?.trim().parse().ok()
        });
        classify(&Clues {
            sequence: self.sequence().unwrap_or_default(),
            direct: nuclei.first().and_then(|n| n.as_deref()),
            indirect: nuclei.get(1).and_then(|n| n.as_deref()),
            dimensions: u8::try_from(self.dimensions.len()).unwrap_or(u8::MAX),
            dept_angle: angle,
            ..Clues::default()
        })
    }

    fn experiment(&self) -> Experiment {
        let verdict = self.verdict();
        let mut experiment = Experiment::unknown();
        experiment.edited = verdict.edited;
        if matches!(verdict.kind, ExperimentKind::Hsqc | ExperimentKind::HsqcTocsy) {
            let stated = self.text("multiplicity_edit").or_else(|| self.setting("multiplicity_edit"));
            experiment.edited = match stated {
                Some(s) if s.eq_ignore_ascii_case("true") => Some(true),
                Some(s) if s.eq_ignore_ascii_case("false") => Some(false),
                _ => verdict.edited,
            };
        }
        experiment.kind = verdict.kind;
        experiment.basis = verdict.basis;
        experiment.non_uniform =
            !self.is_series() && self.dimensions.get(1).is_some_and(|y| y.is_time() && y.is_listed);
        experiment.title = Some(&self.title).filter(|t| !t.is_empty()).cloned();
        experiment.solvent = self.text("solvent").map(str::to_owned);
        // Zero stands for a temperature that was not measured.
        experiment.temperature_k =
            self.number("temp_get").filter(|t| *t != 0.0).map(|t| t + 273.15).filter(|t| (1.0..2000.0).contains(t));
        experiment.pulse_sequence = self.sequence().map(str::to_owned);
        experiment.spectrometer_mhz = self
            .dimensions
            .first()
            .and_then(|d| proton_mhz(&self.nucleus_of(d)?, d.base_mhz))
            .or_else(|| self.number("field_strength").map(|tesla| tesla * 42.577_478_5));
        experiment.scans = self.number("scans").filter(|n| *n >= 1.0 && *n < 4e9).map(|n| n as u32);
        experiment.instrument = self
            .text("inst_model_number")
            .map(str::to_owned)
            .or_else(|| Some(&self.site).filter(|s| !s.is_empty()).map(|s| format!("JEOL {s}")));
        experiment.date = self.number("actual_start_time").filter(|t| *t > 0.0 && *t < 1e10).and_then(date);
        experiment
    }

    fn axis(&self, dimension: &Dimension, encoding: Option<Encoding2D>, remarks: &mut Vec<String>) -> Axis {
        let size = dimension.used();
        let parameter = |name: &str| self.number(&format!("{}_{name}", dimension.letter));
        let mhz = Some(dimension.base_mhz)
            .filter(|f| *f > 0.0 && f.is_finite())
            .or_else(|| parameter("freq").filter(|f| *f > 0.0).map(|f| f / 1e6));
        let spacing =
            (dimension.last - dimension.first) * dimension.scale.factor / size.saturating_sub(1).max(1) as f64;
        let sweep = parameter("sweep").filter(|w| *w > 0.0 && w.is_finite());
        let mut axis = match dimension.scale.quantity {
            Quantity::Seconds => {
                // With a list the last value says nothing about the spacing.
                let from_axis = Some(1.0 / spacing).filter(|w| w.is_finite() && *w > 0.0 && !dimension.is_listed);
                let from_axis = from_axis.map(|w| if encoding == Some(Encoding2D::Tppi) { w / 2.0 } else { w });
                let pairs = matches!(encoding, Some(Encoding2D::States | Encoding2D::EchoAntiecho));
                let rows = if pairs { size.saturating_mul(2) } else { size };
                let per_width = if matches!(encoding, None | Some(Encoding2D::Qf)) { 1.0 } else { 2.0 };
                match from_axis.or(sweep) {
                    Some(width) => {
                        let mut axis = Axis::new(rows, Domain::Time, Unit::Seconds, 0.0, 1.0 / (width * per_width));
                        axis.width_hz = Some(width);
                        axis
                    }
                    None => {
                        remarks.push("the file does not state the spectral width; the axis counts points".into());
                        Axis::new(rows, Domain::Time, Unit::Points, 0.0, 1.0)
                    }
                }
            }
            Quantity::Ppm | Quantity::Hertz if spacing != 0.0 && spacing.is_finite() => {
                let first = dimension.first * dimension.scale.factor;
                let width = (spacing * size as f64).abs();
                let (mut axis, width) = match (dimension.scale.quantity, mhz) {
                    (Quantity::Ppm, mhz) => {
                        (Axis::new(size, Domain::Frequency, Unit::Ppm, first, spacing), mhz.map(|f| width * f))
                    }
                    (_, Some(mhz)) => {
                        (Axis::new(size, Domain::Frequency, Unit::Ppm, first / mhz, spacing / mhz), Some(width))
                    }
                    (_, None) => (Axis::new(size, Domain::Frequency, Unit::Hertz, first, spacing), Some(width)),
                };
                axis.width_hz = width;
                axis
            }
            _ => {
                remarks.push("the unit of an axis is not known; it counts points".into());
                Axis::new(size, Domain::Frequency, Unit::Points, 0.0, 1.0)
            }
        };
        axis.nucleus = self.nucleus_of(dimension);
        axis.reference_mhz = mhz;
        axis.centre_ppm = parameter("offset").filter(|c| c.is_finite() && c.abs() < 1e5);
        axis.encoding = encoding;
        if dimension.letter != 'x' && self.verdict().indirect == Indirect::Coupling {
            // Couplings in Hz around zero, not shifts.
            axis.centre_ppm = None;
            if let (Unit::Ppm, Some(mhz)) = (axis.unit, mhz) {
                axis.unit = Unit::Hertz;
                axis.first *= mhz;
                axis.step *= mhz;
            }
        }
        axis
    }

    /// Points by which the receiver filter delays the signal. The filter works in stages; `orders` gives their number and
    /// lengths, `factors` by how much each of them thins out the points. A stage of length n delays by (n - 1) / 2 of its
    /// input points. The pause between pulse and first point (`acq_delay`) acts the other way; in carbon spectra it may last
    /// several points.
    fn group_delay(&self, dwell: f64, remarks: &mut Vec<String>) -> Option<f64> {
        if !self.text("digital_filter").is_some_and(|t| t.eq_ignore_ascii_case("true")) {
            return None;
        }
        let list = |name: &str| -> Vec<f64> {
            self.text(name).unwrap_or_default().split_whitespace().map_while(|w| w.parse().ok()).collect()
        };
        let (orders, factors) = (list("orders"), list("factors"));
        let delay = orders.split_first().and_then(|(stages, orders)| {
            if orders.is_empty() || orders.len() as f64 != *stages || factors.len() != orders.len() {
                return None;
            }
            let mut thinning = 1.0;
            let mut delay = 0.0;
            for (order, factor) in orders.iter().zip(&factors).rev() {
                thinning *= factor;
                delay += (order - 1.0) / 2.0 / thinning;
            }
            let pause = self.number("acq_delay").filter(|t| *t > 0.0 && *t < 0.1).unwrap_or(0.0) / dwell;
            Some(delay - pause).filter(|d| *d > 0.0 && *d < 1e4)
        });
        if delay.is_none() {
            remarks.push(
                "the delay of the digital filter is not stated; an own transform needs a first-order phase correction"
                    .into(),
            );
        }
        delay
    }

    /// The evolution times of a non-uniformly sampled dimension as positions on the regular grid.
    fn sampling(&self, bytes: &[u8], dimension: &Dimension, remarks: &mut Vec<String>) -> Option<Sampling> {
        let (start, length) = dimension.list;
        let recorded = dimension.used();
        let list = bytes.get(start..start.saturating_add(length)).unwrap_or(&[]);
        let width = self.number(&format!("{}_sweep", dimension.letter)).filter(|w| *w > 0.0);
        let positions: Option<Vec<usize>> = width.and_then(|width| {
            // The lists are big-endian even where data and parameters are not.
            f64s(list, Endian::Big)
                .take(recorded)
                .map(|time| {
                    let position = time * dimension.scale.factor * width;
                    let whole = position.round();
                    ((0.0..1e7).contains(&whole) && (position - whole).abs() < 0.1).then_some(whole as usize)
                })
                .collect()
        });
        let Some(positions) = positions.filter(|p| p.len() == recorded && recorded > 0) else {
            remarks.push(
                "non-uniform sampling: the list of recorded increments is missing or damaged, so the raw data cannot be transformed"
                    .into(),
            );
            return None;
        };
        let needed = positions.iter().max().map_or(0, |last| last + 1);
        let planned = self.number(&format!("{}_orig_points", dimension.letter)).filter(|n| (1.0..1e7).contains(n));
        let grid = planned.map_or(0, |n| n as usize).max(needed);
        remarks.push(format!("non-uniform sampling: {recorded} of {grid} increments were recorded"));
        Some(Sampling { grid, positions })
    }
}

fn dimension(head: &Bytes, index: usize, path: &str) -> Result<Dimension> {
    let bad = |what: &str| Error::malformed(path, format!("the {what} of dimension {} is not valid", index + 1));
    let letter = usize::from(head.u8(16 + index)).checked_sub(1).and_then(|n| "xyzabcde".chars().nth(n));
    let (stored, start, stop) = (head.u32(176 + 4 * index), head.u32(208 + 4 * index), head.u32(240 + 4 * index));
    if stored == 0 || start > stop || stop >= stored {
        return Err(bad("size"));
    }
    let ranged = head.u8(172 + index / 2);
    let ranged = if index.is_multiple_of(2) { ranged >> 4 } else { ranged & 0x0f };
    Ok(Dimension {
        letter: letter.unwrap_or_else(|| "xyzabcde".chars().nth(index).unwrap_or('x')),
        kind: Kind::new(head.u8(24 + index)).ok_or_else(|| bad("type"))?,
        scale: Scale::new(head.u8(32 + 2 * index), head.u8(33 + 2 * index)),
        stored,
        start,
        stop,
        first: Some(head.f64(272 + 8 * index)).filter(|v| v.is_finite()).ok_or_else(|| bad("axis"))?,
        last: Some(head.f64(336 + 8 * index)).filter(|v| v.is_finite()).ok_or_else(|| bad("axis"))?,
        title: head.text(808 + 32 * index, 32),
        base_mhz: head.f64(1064 + 8 * index),
        reversed: head.u8(1192 + index) != 0,
        is_listed: ranged != 0,
        list: (head.u32(1220 + 4 * index), head.u32(1252 + 4 * index)),
    })
}

/// The parameters: 16 bytes about the list, then 64 bytes each with class, unit, value, type and name.
fn parameters(bytes: &Bytes, start: usize) -> HashMap<String, Value> {
    let count = bytes.u32(start.saturating_add(8)).min(PARAMETERS_MAX);
    let mut found = HashMap::new();
    for index in 0..=count {
        let at = start.saturating_add(16).saturating_add(index * PARAMETER_BYTES);
        if at.saturating_add(PARAMETER_BYTES) > bytes.0.len() {
            break;
        }
        let name = bytes.text(at + 36, 28).to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let value = match bytes.i32(at + 32) {
            0 => Value::Text(bytes.text(at + 16, 16)),
            kind @ (1 | 2) => {
                let number = if kind == 1 { f64::from(bytes.i32(at + 16)) } else { bytes.f64(at + 16) };
                let scaler = 10f64.powi(i32::from(bytes.i16(at + 4)));
                let unit = Scale::new(bytes.u8(at + 6), bytes.u8(at + 7));
                Value::Number(number * scaler * unit.factor)
            }
            _ => continue,
        };
        found.insert(name, value);
    }
    found
}

/// Seconds since 1990 in universal time as ISO 8601.
fn date(seconds: f64) -> Option<String> {
    let total = EPOCH.checked_add(seconds as i64)?;
    let (days, rest) = (total.div_euclid(86_400), total.rem_euclid(86_400));
    // Civil date from the number of days, with years that start in March.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60))
}
