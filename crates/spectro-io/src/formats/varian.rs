//! Varian and Agilent folders: raw data `fid` with the parameters `procpar`.
//!
//! The layout of both files follows nmrglue (`nmrglue/fileio/varian.py`, BSD-3-Clause, Copyright (c) 2010-2015 Jonathan J.
//! Helmus). Axes, order of the increments and quadrature follow the vendor's parameters `rfl`/`rfp`/`reffrq`, `array` and
//! `f1coef`.
//!
//! What is read: 1D and 2D raw data, series of 1D spectra (arrayed parameters), DEPT series as single spectra. What is not:
//! 3D data and the processed data of an open experiment (`datdir/phasefile`), which are named in a remark or an error.

use crate::bytes::{Endian, check_points, f32s, file_name, i16s, i32s, join, parent, text};
use crate::classify::{Clues, classify, nucleus};
use crate::data::{Axis, Block, Dataset, Domain, Encoding2D, Unit};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use std::collections::HashMap;

const FILE_HEAD: usize = 32;
const BLOCK_HEAD: usize = 28;
/// Parameter files have some 30 kB; anything beyond this is not one.
const PROCPAR_MAX: usize = 1 << 24;
/// A longer series of DEPT spectra than this is something else.
const SINGLE_SPECTRA_MAX: usize = 16;

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds = Vec::new();
    for entry in source.entries() {
        let dir = parent(&entry.path);
        match file_name(&entry.path) {
            "fid" => {
                let has_parameters = source.exists(&join(dir, "procpar"));
                // Bruker calls its raw data `fid` as well.
                if !has_parameters && (source.exists(&join(dir, "acqus")) || source.exists(&join(dir, "acqu"))) {
                    continue;
                }
                let head = source.head(&entry.path, FILE_HEAD).ok().and_then(|b| Head::parse(&b));
                if !has_parameters && head.as_ref().is_none_or(|h| h.check(&entry.path).is_err()) {
                    continue;
                }
                finds.extend(scan_folder(source, dir));
            }
            "procpar" if !source.exists(&join(dir, "fid")) && !is_open_experiment(source, dir) => {
                let message = "only the parameters (procpar) are here, the file fid with the measured data is missing";
                finds.push(damaged(dir, Error::new(ErrorKind::NotAccessible, &entry.path, message)));
            }
            _ => {}
        }
    }
    finds
}

/// The folder of an experiment open in VnmrJ keeps its data in `acqfil` and `datdir`.
fn is_open_experiment(source: &dyn Source, dir: &str) -> bool {
    file_name(dir) == "acqfil" || source.exists(&join(dir, "acqfil/fid")) || source.exists(&join(dir, "curpar"))
}

fn damaged(dir: &str, error: Error) -> Find {
    Find {
        format: Format::Varian,
        path: dir.to_owned(),
        part: String::new(),
        group: dir.to_owned(),
        domain: Domain::Time,
        dimensions: 1,
        experiment: Experiment::unknown(),
        status: FindStatus::Damaged { error },
    }
}

fn scan_folder(source: &dyn Source, dir: &str) -> Vec<Find> {
    let measurement = match Measurement::open(source, dir) {
        Ok(measurement) => measurement,
        Err(error) => return vec![damaged(dir, error)],
    };
    let find = |part: String, dimensions, experiment, status| Find {
        format: Format::Varian,
        path: dir.to_owned(),
        part,
        group: dir.to_owned(),
        domain: Domain::Time,
        dimensions,
        experiment,
        status,
    };
    match measurement.layout() {
        Err(error) => {
            let experiment = measurement.experiment(1, None);
            vec![find(String::new(), 1, experiment, FindStatus::Damaged { error })]
        }
        Ok(layout) => layout
            .parts()
            .into_iter()
            .map(|part| {
                let experiment = measurement.experiment(layout.dimensions(), layout.dept_angle(part));
                find(layout.part_name(part), layout.dimensions(), experiment, FindStatus::Readable)
            })
            .collect(),
    }
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let measurement = Measurement::open(source, &find.path)?;
    let layout = measurement.layout()?;
    let part = layout.parts().into_iter().find(|&p| layout.part_name(p) == find.part).ok_or_else(|| {
        Error::new(ErrorKind::NotAccessible, &measurement.fid_path, format!("there is no part {:?}", find.part))
    })?;
    let mut remarks = Vec::new();
    let rows = measurement.load(source, &layout.rows(part), layout.dimensions(), &mut remarks)?;

    let p = &measurement.parameters;
    let direct = Reference::direct(p);
    if direct.centre_ppm.is_none() {
        remarks.push("The file states no reference for the shift axis; the spectrum has to be referenced by hand.".into());
    }
    let mut axes = vec![direct.axis(rows.points, None)];
    let experiment = measurement.experiment(layout.dimensions(), layout.dept_angle(part));
    let (mut re, mut im) = (rows.re, rows.im);
    if layout.dimensions() == 2 {
        let mut count = rows.count;
        axes.insert(
            0,
            match &layout {
                Layout::Series { name, .. } => {
                    let what = if name.is_empty() { "repetitions" } else { name };
                    remarks.push(format!("A series of {count} one-dimensional spectra; what changes is {what}."));
                    series_axis(count)
                }
                _ => {
                    let (encoding, change) = measurement.encoding(&experiment, &mut remarks);
                    if per_increment(encoding) == 2 && count % 2 == 1 && count > 1 {
                        remarks.push("The last increment was only half recorded and is left out.".into());
                        count -= 1;
                        re.truncate(count * rows.points);
                        im.truncate(count * rows.points);
                    }
                    change.apply(&mut re, &mut im, rows.points);
                    Reference::indirect(p, &experiment).axis(count, Some(encoding))
                }
            },
        );
        if experiment.non_uniform {
            remarks.push(
                "Not every increment was recorded (non-uniform sampling); the rows are listed in the order of the file, \
                 the time axis does not apply to them."
                    .into(),
            );
        }
    }
    Ok(Dataset { axes, block: Block { re, im: Some(im) }, experiment, remarks, x: None })
}

fn per_increment(encoding: Encoding2D) -> usize {
    match encoding {
        Encoding2D::States | Encoding2D::StatesTppi | Encoding2D::EchoAntiecho => 2,
        Encoding2D::Qf | Encoding2D::Qsec | Encoding2D::Tppi => 1,
    }
}

fn series_axis(size: usize) -> Axis {
    Axis {
        size,
        domain: Domain::Time,
        unit: Unit::Points,
        first: 0.0,
        step: 1.0,
        nucleus: None,
        reference_mhz: None,
        width_hz: None,
        centre_ppm: None,
        group_delay: None,
        encoding: None,
    }
}

/// Head of the file `fid`, all big-endian.
#[derive(Debug, Clone, Copy)]
struct Head {
    blocks: i32,
    traces: i32,
    /// Numbers per trace, real and imaginary counted separately.
    numbers: i32,
    element_bytes: i32,
    trace_bytes: i32,
    block_bytes: i32,
    status: i16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Element {
    I16,
    I32,
    F32,
}

impl Head {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut longs = i32s(bytes.get(..24)?, Endian::Big);
        let mut next = || longs.next();
        let (blocks, traces, numbers) = (next()?, next()?, next()?);
        let (element_bytes, trace_bytes, block_bytes) = (next()?, next()?, next()?);
        let status = i16s(bytes.get(26..FILE_HEAD)?, Endian::Big).next()?;
        Some(Self { blocks, traces, numbers, element_bytes, trace_bytes, block_bytes, status })
    }

    /// Element type and number of block heads, if the numbers fit together.
    fn check(&self, path: &str) -> Result<(Element, usize)> {
        let bad = || Error::malformed(path, "this is not a raw data file of a Varian or Agilent spectrometer");
        let all = [self.blocks, self.traces, self.numbers, self.trace_bytes, self.block_bytes];
        if all.iter().any(|&n| n <= 0) || self.numbers < 2 {
            return Err(bad());
        }
        let element = match (self.element_bytes, self.status & 0x8 != 0) {
            (4, true) => Element::F32,
            (4, false) => Element::I32,
            (2, false) => Element::I16,
            _ => return Err(bad()),
        };
        let traces = i64::from(self.traces) * i64::from(self.trace_bytes);
        let heads = i64::from(self.block_bytes) - traces;
        if i64::from(self.trace_bytes) != i64::from(self.numbers) * i64::from(self.element_bytes)
            || heads < 0
            || heads % BLOCK_HEAD as i64 != 0
        {
            return Err(bad());
        }
        if self.status & 0x2 != 0 {
            return Err(Error::unsupported(path, "the file holds processed data; only raw data of VnmrJ can be read"));
        }
        Ok((element, usize::try_from(heads).map_err(|_| bad())? / BLOCK_HEAD))
    }
}

struct Measurement {
    fid_path: String,
    head: Head,
    element: Element,
    block_heads: usize,
    parameters: Parameters,
    /// First line of the file `text`, where people note what the sample is.
    note: Option<String>,
}

struct Rows {
    points: usize,
    count: usize,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl Measurement {
    fn open(source: &dyn Source, dir: &str) -> Result<Self> {
        let fid_path = join(dir, "fid");
        let head = Head::parse(&source.head(&fid_path, FILE_HEAD)?)
            .ok_or_else(|| Error::truncated(&fid_path, FILE_HEAD as u64, source.size(&fid_path).unwrap_or(0)))?;
        let (element, block_heads) = head.check(&fid_path)?;
        let procpar = join(dir, "procpar");
        if !source.exists(&procpar) {
            return Err(Error::new(
                ErrorKind::NotAccessible,
                &fid_path,
                "the file procpar with the parameters is missing; open the folder that contains both fid and procpar",
            ));
        }
        let parameters = Parameters::parse(&text(&source.head(&procpar, PROCPAR_MAX)?));
        if parameters.0.is_empty() {
            return Err(Error::malformed(&procpar, "the file contains no parameters"));
        }
        let note = source.head(&join(dir, "text"), 4096).ok().map(|b| text(&b));
        let note = note.and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned));
        Ok(Self { fid_path, head, element, block_heads, parameters, note })
    }

    fn layout(&self) -> Result<Layout> {
        let size = |n: i32| usize::try_from(n).unwrap_or(0);
        let rows = size(self.head.blocks).saturating_mul(size(self.head.traces));
        Layout::new(&self.parameters, rows, &self.fid_path)
    }

    fn experiment(&self, dimensions: u8, dept_angle: Option<f64>) -> Experiment {
        let p = &self.parameters;
        let sequence = p.text("seqfil").unwrap_or_default();
        let label = p.text("pslabel").unwrap_or_default();
        let description = format!("{label} {}", p.text("apptype").unwrap_or_default());
        let direct = p.text("tn").and_then(nucleus);
        // Without a statement about the reference the pulse sequence has to tell which channel the indirect dimension is.
        let mut clues = Clues {
            sequence,
            description: &description,
            direct: direct.as_deref(),
            indirect: None,
            dimensions,
            dept_angle: dept_angle.or_else(|| p.number("mult").map(|m| m * 90.0)),
        };
        let mut verdict = classify(&clues);
        if dimensions == 2 {
            let indirect = indirect_channel(p, verdict.kind).nucleus(p);
            clues.indirect = indirect.as_deref();
            verdict = classify(&clues);
        }
        let mut edited = verdict.edited;
        if matches!(verdict.kind, ExperimentKind::Hsqc | ExperimentKind::HsqcTocsy) {
            // The vendor's HSQC sequences edit if `mult` is 2: CH2 opposite to CH and CH3.
            edited = p.number("mult").map(|m| (m - 2.0).abs() < 0.25).or(edited);
        }
        let sampled = |name| p.text(name).is_some_and(|v| v.eq_ignore_ascii_case("sparse") || v.eq_ignore_ascii_case("y"));
        let clean = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
        Experiment {
            kind: verdict.kind,
            basis: verdict.basis,
            edited,
            non_uniform: dimensions == 2 && (sampled("sampling") || sampled("SPARSE")),
            title: self.note.clone().or_else(|| p.text("samplename").and_then(clean)),
            solvent: p.text("solvent").and_then(clean),
            temperature_k: p.number("temp").map(|t| t + 273.15).filter(|t| (1.0..2000.0).contains(t)),
            pulse_sequence: clean(sequence).or_else(|| clean(label)),
            spectrometer_mhz: p.number("h1freq").filter(|f| *f > 0.0),
            scans: p.number("ct").or_else(|| p.number("nt")).filter(|n| *n >= 1.0 && *n < 4e9).map(|n| n as u32),
            instrument: p.text("console").or_else(|| p.text("Console")).and_then(clean).map(|c| format!("Varian/Agilent {c}")),
            date: p.text("time_run").and_then(clean).or_else(|| p.text("date").and_then(clean)),
        }
    }

    /// How pairs of rows encode the indirect dimension, and what has to be done with the stored rows to bring them into the
    /// common form.
    ///
    /// `f1coef` says how the vendor's software combines the real and imaginary parts of the rows (R1, I1, R2, I2) into the
    /// real and imaginary part of the signal over the evolution time.
    fn encoding(&self, experiment: &Experiment, remarks: &mut Vec<String>) -> (Encoding2D, Change) {
        let phases = self.parameters.numbers("phase");
        if phases.len() < 2 || !self.parameters.arrayed("phase") {
            return match phases.first() {
                Some(p) if (*p - 3.0).abs() < 0.5 => {
                    remarks.push(
                        "Recorded with TPPI, which has not been tried with data of this vendor; check the shifts of the \
                         indirect dimension."
                            .into(),
                    );
                    (Encoding2D::Tppi, Change::None)
                }
                _ => {
                    // `1 0 0 1`: the echo, as with all other vendors. With the opposite sign the axis runs the other way.
                    if let [.., last] = self.coefficients()[..]
                        && last < 0.0
                    {
                        remarks.push("The indirect axis may be mirrored: the file states an unusual sense of rotation.".into());
                    }
                    (Encoding2D::Qf, Change::None)
                }
            };
        }
        if let [r1, i1, r2, i2, s1, j1, s2, j2] = self.coefficients()[..] {
            let zero = |any: &[f64]| any.iter().all(|c| c.abs() < 1e-6);
            if zero(&[r2, i2, s1, j1]) && !zero(&[r1, i1]) && !zero(&[s2, j2]) {
                // Each row stands for one of the two parts. The vendor's usual sign is -1 for the second one.
                return (Encoding2D::States, if s2 < 0.0 { Change::NegateSecond } else { Change::None });
            }
            if !zero(&[r1, i1]) && !zero(&[r2, i2]) && !zero(&[s1, j1]) && !zero(&[s2, j2]) {
                // The usual sign is -1 here as well; the first row is then the antiecho.
                return (Encoding2D::EchoAntiecho, if j1 < 0.0 { Change::SwapPairs } else { Change::None });
            }
        }
        let gradient = experiment.pulse_sequence.as_deref().is_some_and(|s| s.starts_with('g'));
        if gradient && matches!(experiment.kind, ExperimentKind::Hsqc | ExperimentKind::HsqcTocsy) {
            remarks.push(
                "The file does not say how the indirect dimension was recorded; echo/antiecho is assumed because the \
                 sequence selects by gradients."
                    .into(),
            );
            return (Encoding2D::EchoAntiecho, Change::SwapPairs);
        }
        (Encoding2D::States, Change::NegateSecond)
    }

    fn coefficients(&self) -> Vec<f64> {
        let text = self.parameters.text("f1coef").unwrap_or_default();
        text.split_whitespace().filter_map(|w| w.parse().ok()).collect()
    }

    /// Reads the given rows of the file, as far as they were recorded.
    fn load(&self, source: &dyn Source, wanted: &[usize], dimensions: u8, remarks: &mut Vec<String>) -> Result<Rows> {
        let size = |n: i32| usize::try_from(n).unwrap_or(0);
        let path = &self.fid_path;
        let (traces, numbers) = (size(self.head.traces), size(self.head.numbers));
        let (trace_bytes, block_bytes) = (size(self.head.trace_bytes), size(self.head.block_bytes));
        let points = numbers / 2;

        // Only what the file really holds is allocated.
        let length = usize::try_from(source.size(path).unwrap_or(0)).unwrap_or(usize::MAX);
        let blocks_present = length.saturating_sub(FILE_HEAD) / block_bytes.max(1);
        let present = wanted.iter().take_while(|&&row| row / traces.max(1) < blocks_present).count();
        if present == 0 {
            let expected = (FILE_HEAD + block_bytes.saturating_mul(wanted.first().map_or(1, |r| r / traces.max(1) + 1))) as u64;
            return Err(Error::truncated(path, expected, length as u64));
        }
        check_points(source, path, &[present, numbers])?;
        let bytes = source.read(path)?;
        let block = |index: usize| {
            let start = FILE_HEAD.checked_add(index.checked_mul(block_bytes)?)?;
            bytes.get(start..start.checked_add(block_bytes)?)
        };

        let mut rows = Rows { points, count: 0, re: Vec::new(), im: Vec::new() };
        let mut counts = Vec::new();
        for &row in wanted.iter().take(present) {
            let Some(data) = block(row / traces) else { break };
            let head = BlockHead::parse(data).filter(|_| self.block_heads > 0);
            // VnmrJ creates the whole file at the start; blocks without data are increments not reached yet.
            if head.is_some_and(|h| h.status & 0x1 == 0) {
                break;
            }
            let start = self.block_heads * BLOCK_HEAD + (row % traces) * trace_bytes;
            let Some(trace) = data.get(start..start + trace_bytes) else { break };
            let factor = head.map_or(1.0, |h| f64::from(i32::from(h.scale.clamp(0, 30))).exp2());
            match self.element {
                Element::I16 => push_row(&mut rows, i16s(trace, Endian::Big).map(f64::from), factor),
                Element::I32 => push_row(&mut rows, i32s(trace, Endian::Big).map(f64::from), factor),
                Element::F32 => push_row(&mut rows, f32s(trace, Endian::Big).map(f64::from), factor),
            }
            counts.push(head.map_or(0, |h| h.scans));
        }
        if rows.count == 0 {
            return Err(Error::new(ErrorKind::Truncated, path, "the file was created but contains no measured data yet"));
        }
        if rows.count < wanted.len() {
            remarks.push(format!(
                "Only {} of {} planned rows are in the file; the measurement was stopped early or the file was cut off.",
                rows.count,
                wanted.len()
            ));
        }
        if dimensions == 2 {
            same_scans(&mut rows, &counts, remarks);
        }
        if rows.re.iter().chain(&rows.im).any(|v| !v.is_finite()) {
            for v in rows.re.iter_mut().chain(&mut rows.im).filter(|v| !v.is_finite()) {
                *v = 0.0;
            }
            remarks.push("Some values in the file are not numbers and were set to zero.".into());
        }
        Ok(rows)
    }
}

/// Appends a row of alternating real and imaginary numbers. The receiver of these spectrometers counts the sense of rotation
/// the other way round than [`Block`] defines it, hence the sign.
fn push_row(rows: &mut Rows, mut values: impl Iterator<Item = f64>, factor: f64) {
    for _ in 0..rows.points {
        let (Some(re), Some(im)) = (values.next(), values.next()) else { break };
        rows.re.push(re * factor);
        rows.im.push(-im * factor);
    }
    rows.count += 1;
}

/// The file holds sums over the scans. If a measurement was stopped, the last rows have fewer of them.
fn same_scans(rows: &mut Rows, counts: &[i32], remarks: &mut Vec<String>) {
    let most = counts.iter().copied().max().unwrap_or(0);
    if most <= 0 || counts.iter().all(|&c| c == most || c <= 0) {
        return;
    }
    for (row, &count) in counts.iter().enumerate().filter(|(_, c)| **c > 0 && **c != most) {
        let factor = f64::from(most) / f64::from(count);
        let range = row * rows.points..(row + 1) * rows.points;
        for part in [&mut rows.re, &mut rows.im] {
            part.get_mut(range.clone()).into_iter().flatten().for_each(|v| *v *= factor);
        }
    }
    remarks.push(format!("Rows with fewer than {most} scans were scaled up to match the others."));
}

#[derive(Debug, Clone, Copy)]
struct BlockHead {
    scale: i16,
    status: i16,
    scans: i32,
}

impl BlockHead {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut shorts = i16s(bytes.get(..8)?, Endian::Big);
        let (scale, status) = (shorts.next()?, shorts.next()?);
        Some(Self { scale, status, scans: i32s(bytes.get(8..12)?, Endian::Big).next()? })
    }
}

/// What turns the stored pairs of rows into those the common form expects.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    None,
    NegateSecond,
    SwapPairs,
}

impl Change {
    fn apply(self, re: &mut [f64], im: &mut [f64], points: usize) {
        for part in [re, im] {
            for pair in part.chunks_exact_mut(points.max(1).saturating_mul(2)) {
                let (first, second) = pair.split_at_mut(points);
                match self {
                    Self::None => return,
                    Self::NegateSecond => second.iter_mut().for_each(|v| *v = -*v),
                    Self::SwapPairs => first.swap_with_slice(second),
                }
            }
        }
    }
}

/// How the rows of the file belong together.
#[derive(Debug, Clone, PartialEq)]
enum Layout {
    Single,
    /// One spectrum per value of an arrayed parameter.
    Series { rows: usize, name: String, dept: Option<Vec<f64>> },
    /// `increments * inner` rows. If further parameters are arrayed, `variants` many 2D spectra are interleaved.
    TwoD { increments: usize, phases: usize, variants: usize, phase_first: bool },
}

impl Layout {
    fn new(p: &Parameters, rows: usize, path: &str) -> Result<Self> {
        if ["ni2", "ni3"].iter().any(|n| p.number(n).is_some_and(|v| v > 1.0)) {
            return Err(Error::unsupported(path, "three- and higher-dimensional measurements are not supported"));
        }
        let increments = p.number("ni").filter(|n| *n > 1.0 && *n < 1e9).map(|n| n as usize);
        let groups = p.array_groups();
        let Some(increments) = increments else {
            if rows <= 1 {
                return Ok(Self::Single);
            }
            let name = groups.iter().flatten().cloned().collect::<Vec<_>>().join(", ");
            let is_dept = p.text("seqfil").is_some_and(|s| s.to_ascii_lowercase().contains("dept"));
            let dept = (is_dept && groups.len() == 1 && p.arrayed("mult"))
                .then(|| p.numbers("mult").iter().map(|m| m * 90.0).collect::<Vec<_>>())
                .filter(|angles| angles.len() == rows && rows <= SINGLE_SPECTRA_MAX);
            return Ok(Self::Series { rows, name, dept });
        };
        let mut phases = 1;
        let mut variants = 1usize;
        let mut phase_first = false;
        for group in &groups {
            let length = group.first().map_or(1, |name| p.count(name)).max(1);
            if group.iter().any(|name| name == "phase") {
                phases = length;
                phase_first = variants == 1;
            } else if group.iter().any(|name| name == "d2") {
                // The evolution time itself; it is counted by `ni`.
            } else {
                variants = variants.saturating_mul(length);
            }
        }
        if phases > 2 {
            let message = format!("{phases} phases per increment; one or two are supported");
            return Err(Error::unsupported(path, message));
        }
        // The parameter file may promise more than was measured, but not less.
        if variants > 1 && increments.saturating_mul(phases).saturating_mul(variants) != rows {
            variants = 1;
        }
        Ok(Self::TwoD { increments: increments.min(rows.div_ceil(phases)).max(1), phases, variants, phase_first })
    }

    fn dimensions(&self) -> u8 {
        match self {
            Self::Single | Self::Series { dept: Some(_), .. } => 1,
            Self::Series { .. } | Self::TwoD { .. } => 2,
        }
    }

    fn parts(&self) -> Vec<usize> {
        match self {
            Self::Series { rows, dept: Some(_), .. } => (0..*rows).collect(),
            Self::TwoD { variants, .. } => (0..(*variants).min(SINGLE_SPECTRA_MAX)).collect(),
            _ => vec![0],
        }
    }

    fn part_name(&self, part: usize) -> String {
        match self {
            Self::Series { dept: Some(_), .. } => format!("spectrum {}", part + 1),
            Self::TwoD { variants, .. } if *variants > 1 => format!("array element {}", part + 1),
            _ => String::new(),
        }
    }

    fn dept_angle(&self, part: usize) -> Option<f64> {
        match self {
            Self::Series { dept: Some(angles), .. } => angles.get(part).copied(),
            _ => None,
        }
    }

    /// The rows of the file that make up one part, in the order of the common form.
    fn rows(&self, part: usize) -> Vec<usize> {
        match *self {
            Self::Single => vec![0],
            Self::Series { dept: Some(_), .. } => vec![part],
            Self::Series { rows, .. } => (0..rows).collect(),
            Self::TwoD { increments, phases, variants, phase_first } => (0..increments)
                .flat_map(|t| (0..phases).map(move |q| (t, q)))
                .map(|(t, q)| {
                    let inner = if phase_first { q * variants + part } else { part * phases + q };
                    t * phases * variants + inner
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Channel {
    Observe,
    Decoupler,
    Decoupler2,
}

impl Channel {
    fn nucleus(self, p: &Parameters) -> Option<String> {
        let name = match self {
            Self::Observe => "tn",
            Self::Decoupler => "dn",
            Self::Decoupler2 => "dn2",
        };
        p.text(name).and_then(nucleus)
    }

    fn mhz(self, p: &Parameters) -> Option<f64> {
        let name = match self {
            Self::Observe => "sfrq",
            Self::Decoupler => "dfrq",
            Self::Decoupler2 => "dfrq2",
        };
        p.number(name).filter(|f| *f > 0.0)
    }
}

/// Which channel the indirect dimension of a 2D measurement was recorded on.
fn indirect_channel(p: &Parameters, kind: ExperimentKind) -> Channel {
    match p.text("refsource1") {
        Some("sfrq") => return Channel::Observe,
        Some("dfrq") => return Channel::Decoupler,
        Some("dfrq2") => return Channel::Decoupler2,
        _ => {}
    }
    // Older software: the reference of the axis lies close to the frequency of its channel.
    let near = |channel: Channel| {
        let (Some(a), Some(b)) = (p.number("reffrq1"), channel.mhz(p)) else { return false };
        (a / b - 1.0).abs() < 1e-3
    };
    let kinds = [ExperimentKind::Hsqc, ExperimentKind::Hmqc, ExperimentKind::Hmbc, ExperimentKind::HsqcTocsy];
    if kinds.contains(&kind) {
        return if near(Channel::Decoupler2) && !near(Channel::Decoupler) { Channel::Decoupler2 } else { Channel::Decoupler };
    }
    let homonuclear = [ExperimentKind::Cosy, ExperimentKind::Tocsy, ExperimentKind::Noesy, ExperimentKind::Roesy];
    if homonuclear.contains(&kind) || !near(Channel::Decoupler) { Channel::Observe } else { Channel::Decoupler }
}

/// Position of an axis on the shift scale.
struct Reference {
    nucleus: Option<String>,
    width_hz: f64,
    mhz: Option<f64>,
    centre_ppm: Option<f64>,
}

impl Reference {
    fn direct(p: &Parameters) -> Self {
        Self::new(p, ["sw", "reffrq", "rfl", "rfp"], Channel::Observe)
    }

    fn indirect(p: &Parameters, experiment: &Experiment) -> Self {
        Self::new(p, ["sw1", "reffrq1", "rfl1", "rfp1"], indirect_channel(p, experiment.kind))
    }

    /// `rfl` is the distance of a reference line from the right edge of the spectrum in Hz, `rfp` its position on the scale.
    /// `reffrq` is the frequency at 0 ppm; older software lacks it and divides by the frequency of the channel.
    fn new(p: &Parameters, [width, frequency, line, position]: [&str; 4], channel: Channel) -> Self {
        let width_hz = p.number(width).filter(|w| *w > 0.0 && *w < 1e9).unwrap_or(0.0);
        let mhz = p.number(frequency).filter(|f| *f > 0.0).or_else(|| channel.mhz(p));
        let centre_hz = p.number(line).map(|line| width_hz / 2.0 - line + p.number(position).unwrap_or(0.0));
        let centre_ppm = centre_hz.zip(mhz).map(|(hz, mhz)| hz / mhz).filter(|c| c.is_finite() && width_hz > 0.0);
        Self { nucleus: channel.nucleus(p), width_hz, mhz, centre_ppm }
    }

    fn axis(self, size: usize, encoding: Option<Encoding2D>) -> Axis {
        let known = self.width_hz > 0.0;
        let rows = encoding.map_or(1, per_increment) as f64;
        Axis {
            size,
            domain: Domain::Time,
            unit: if known { Unit::Seconds } else { Unit::Points },
            first: 0.0,
            step: if known { 1.0 / (self.width_hz * rows) } else { 1.0 },
            nucleus: self.nucleus,
            reference_mhz: self.mhz,
            width_hz: known.then_some(self.width_hz),
            centre_ppm: self.centre_ppm,
            group_delay: None,
            encoding,
        }
    }
}

/// One entry of `procpar`: numbers or strings, one or many.
#[derive(Debug, Clone, Default)]
struct Parameter {
    active: bool,
    numbers: Vec<f64>,
    strings: Vec<String>,
}

#[derive(Debug, Default)]
struct Parameters(HashMap<String, Parameter>);

impl Parameters {
    /// Every parameter has a line with its name and ten attributes, a line with the number of values and the values, and a
    /// line with the allowed values. Strings stand in quotation marks and may span lines.
    fn parse(content: &str) -> Self {
        let mut all = HashMap::new();
        let mut rest = content;
        while let Some((line, after)) = split_line(rest) {
            rest = after;
            let mut words = line.split_ascii_whitespace();
            let (Some(name), Some(_subtype), Some(kind)) = (words.next(), words.next(), words.next()) else { continue };
            // name, subtype, type, max, min, step, two groups, protection, active, internal
            let attributes: Vec<&str> = words.collect();
            let starts_well = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
            if !starts_well || attributes.len() < 7 || !matches!(kind, "1" | "2") {
                continue;
            }
            let active = attributes.get(6).is_none_or(|a| *a != "0");
            let mut parameter = Parameter { active, ..Parameter::default() };
            if let Some((values, after)) = values(rest, kind == "2") {
                rest = after;
                if kind == "2" {
                    parameter.strings = values.into_iter().map(str::to_owned).collect();
                } else {
                    parameter.numbers = values.iter().map_while(|v| v.parse().ok()).collect();
                }
                // The allowed values.
                if let Some((_, after)) = self::values(rest, kind == "2") {
                    rest = after;
                }
            }
            all.insert(name.to_owned(), parameter);
        }
        Self(all)
    }

    fn numbers(&self, name: &str) -> &[f64] {
        self.0.get(name).map_or(&[], |p| &p.numbers)
    }

    /// The first value, if the parameter is switched on.
    fn number(&self, name: &str) -> Option<f64> {
        self.0.get(name).filter(|p| p.active)?.numbers.first().copied().filter(|v| v.is_finite())
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.strings.first().map(String::as_str)
    }

    /// Number of values.
    fn count(&self, name: &str) -> usize {
        self.0.get(name).map_or(0, |p| p.numbers.len().max(p.strings.len()))
    }

    /// Parses `array`: `phase`, `mult,phase` or `(d1,nt),phase`. Parameters in brackets change together, the last group
    /// changes fastest.
    fn array_groups(&self) -> Vec<Vec<String>> {
        let mut groups = Vec::new();
        let mut open: Option<Vec<String>> = None;
        for piece in self.text("array").unwrap_or_default().split(',') {
            let starts = piece.contains('(');
            let ends = piece.contains(')');
            let name = piece.trim().trim_matches(['(', ')']).trim().to_owned();
            if starts {
                open = Some(Vec::new());
            }
            if !name.is_empty() {
                match open.as_mut() {
                    Some(group) => group.push(name),
                    None => groups.push(vec![name]),
                }
            }
            if ends && let Some(group) = open.take() {
                groups.push(group);
            }
        }
        groups.extend(open);
        groups.retain(|g: &Vec<String>| !g.is_empty());
        groups
    }

    fn arrayed(&self, name: &str) -> bool {
        self.array_groups().iter().flatten().any(|n| n == name)
    }
}

fn split_line(content: &str) -> Option<(&str, &str)> {
    (!content.is_empty()).then(|| content.split_once('\n').unwrap_or((content, "")))
}

/// A count followed by that many numbers or quoted strings; returns them and the text after the end of the line.
fn values(content: &str, quoted: bool) -> Option<(Vec<&str>, &str)> {
    let content = content.trim_start_matches([' ', '\t', '\r']);
    let end = content.find(|c: char| !c.is_ascii_digit()).unwrap_or(content.len());
    let (count, mut rest) = content.split_at(end);
    let count: usize = count.parse().ok()?;
    let mut found = Vec::new();
    for _ in 0..count {
        rest = rest.trim_start();
        if quoted {
            let inner = rest.strip_prefix('"')?;
            let mut escaped = false;
            let end = inner.find(|c: char| {
                let ends = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                ends
            })?;
            let (value, after) = inner.split_at(end);
            found.push(value);
            rest = after.strip_prefix('"').unwrap_or(after);
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            if end == 0 {
                break;
            }
            let (value, after) = rest.split_at(end);
            found.push(value);
            rest = after;
        }
    }
    Some((found, split_line(rest).map_or("", |(_, after)| after)))
}
