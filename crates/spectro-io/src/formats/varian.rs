//! Varian and Agilent folders: raw data `fid` with the parameters `procpar`.
//!
//! The layout of both files follows nmrglue (`nmrglue/fileio/varian.py`, BSD-3-Clause, Copyright (c) 2010-2015 Jonathan J.
//! Helmus). Axes, order of the increments and quadrature follow the vendor's parameters `rfl`/`rfp`/`reffrq`, `array` and
//! `f1coef`.
//!
//! What is read: 1D and 2D raw data, series of 1D spectra (arrayed parameters), DEPT series as single spectra. What is not:
//! 3D data and the processed data of an open experiment (`datdir/phasefile`), which are named in a remark or an error.

use crate::bytes::{Endian, check_points, f32s, file_name, i16s, i32s, join, parent, replace_invalid, text};
use crate::classify::{Clues, Indirect, classify, nucleus, proton_mhz};
use crate::data::{Axis, Block, Dataset, Domain, Encoding2D, Sampling, Unit};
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
            // Processed data exist only inside an experiment open in VnmrJ; the raw data usually lie beside them.
            "phasefile" if file_name(dir) == "datdir" => {
                let experiment = parent(dir);
                if !source.exists(&join(experiment, "acqfil/fid")) && !source.exists(&join(experiment, "fid")) {
                    finds.push(Find {
                        domain: Domain::Frequency,
                        status: FindStatus::Recognised { product: "VnmrJ".into() },
                        ..damaged(experiment, Error::unsupported(&entry.path, PROCESSED))
                    });
                }
            }
            // TopSpin keeps the parameters of converted data beside the processed spectrum.
            "procpar" if source.exists(&join(dir, "procs")) || source.exists(&join(dir, "proc")) => {}
            "procpar" if !source.exists(&join(dir, "fid")) && !is_open_experiment(source, dir) => {
                let message = "only the parameters (procpar) are here, the file fid with the measured data is missing";
                finds.push(damaged(dir, Error::new(ErrorKind::NotAccessible, &entry.path, message)));
            }
            _ => {}
        }
    }
    finds
}

const PROCESSED: &str = "these are processed data in the internal format of VnmrJ, which cannot be read; save the measurement in VnmrJ \
                         (File, Save as) and open the folder whose name ends in .fid";

/// The folder of an experiment open in VnmrJ keeps its data in `acqfil` and `datdir`.
fn is_open_experiment(source: &dyn Source, dir: &str) -> bool {
    file_name(dir) == "acqfil" || source.exists(&join(dir, "datdir/phasefile")) || source.exists(&join(dir, "curpar"))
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
            let experiment = measurement.experiment(&Layout::Single, 0);
            vec![find(String::new(), 1, experiment, FindStatus::Damaged { error })]
        }
        Ok(layout) => layout
            .parts()
            .into_iter()
            .map(|part| {
                let experiment = measurement.experiment(&layout, part);
                find(layout.part_name(part), layout.dimensions(), experiment, FindStatus::Readable)
            })
            .collect(),
    }
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    if matches!(find.status, FindStatus::Recognised { .. }) {
        return Err(Error::unsupported(&find.path, PROCESSED));
    }
    let measurement = Measurement::open(source, &find.path)?;
    let layout = measurement.layout()?;
    let part = layout.parts().into_iter().find(|&p| layout.part_name(p) == find.part).ok_or_else(|| {
        Error::new(ErrorKind::NotAccessible, &measurement.fid_path, format!("there is no part {:?}", find.part))
    })?;
    let mut remarks = Vec::new();
    let mut rows = measurement.load(source, &layout, part, &mut remarks)?;
    remarks.extend(replace_invalid(&mut rows.re, &mut rows.im));

    let p = &measurement.parameters;
    let direct = Reference::direct(p);
    if direct.centre_ppm.is_none() {
        remarks
            .push("the file states no reference for the shift axis; the spectrum has to be referenced by hand".into());
    }
    let mut axes = vec![direct.axis(rows.points, None)];
    let experiment = measurement.experiment(&layout, part);
    if let Layout::Series { name, .. } = &layout
        && layout.dimensions() == 2
    {
        let changes = if name.is_empty() { String::new() } else { format!(", {name} changes from one to the next") };
        remarks.push(format!("a series of {} one-dimensional spectra{changes}", rows.count));
        axes.insert(0, Axis::new(rows.count, Domain::Time, Unit::Points, 0.0, 1.0));
    } else if layout.dimensions() == 2 {
        let (encoding, change) = measurement.encoding(&experiment, &mut remarks);
        let per_increment = per_increment(encoding);
        if rows.count % per_increment != 0 && rows.count > per_increment {
            remarks.push("the last increment consists of one row instead of two and was left out".into());
            rows.truncate(rows.count - rows.count % per_increment);
        }
        change.apply(&mut rows);
        let mut reference = if measurement.shows_couplings() {
            // Couplings in Hz around zero; a reference for shifts does not apply.
            Reference { centre_ppm: None, ..Reference::new(p, ["sw1", "reffrq1", "rfl1", "rfp1"], Channel::Observe) }
        } else {
            Reference::indirect(p, experiment.kind, &mut remarks)
        };
        if encoding == Encoding2D::Tppi {
            // Half of the stated width is the mirror image.
            reference.width_hz /= 2.0;
        }
        let mut axis = reference.axis(rows.count, Some(encoding));
        if experiment.non_uniform {
            axis.sampling = measurement.sampling(source, rows.count / per_increment, &mut remarks);
        }
        axes.insert(0, axis);
    }
    let mut data = Dataset::new(axes, Block::complex(rows.re, rows.im), experiment);
    data.remarks = remarks;
    Ok(data)
}

fn per_increment(encoding: Encoding2D) -> usize {
    match encoding {
        Encoding2D::States | Encoding2D::StatesTppi | Encoding2D::EchoAntiecho => 2,
        Encoding2D::Qf | Encoding2D::Qsec | Encoding2D::Tppi => 1,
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

impl Rows {
    fn truncate(&mut self, count: usize) {
        self.count = count;
        self.re.truncate(count.saturating_mul(self.points));
        self.im.truncate(count.saturating_mul(self.points));
    }

    /// Appends a row of alternating real and imaginary numbers. The receiver of these spectrometers counts the sense of
    /// rotation the other way round than all others, hence the sign.
    fn push(&mut self, mut values: impl Iterator<Item = f64>, factor: f64) {
        for _ in 0..self.points {
            let (Some(re), Some(im)) = (values.next(), values.next()) else { break };
            self.re.push(re * factor);
            self.im.push(-im * factor);
        }
        self.count += 1;
    }

    /// The file holds sums over the scans. If a measurement was stopped, the last rows have fewer of them.
    fn same_scans(&mut self, counts: &[i32], remarks: &mut Vec<String>) {
        let most = counts.iter().copied().max().unwrap_or(0);
        if counts.iter().all(|&c| c == most || c <= 0) {
            return;
        }
        for (row, &count) in counts.iter().enumerate().filter(|(_, c)| **c > 0 && **c != most) {
            let factor = f64::from(most) / f64::from(count);
            let range = row * self.points..(row + 1) * self.points;
            for part in [&mut self.re, &mut self.im] {
                part.get_mut(range.clone()).into_iter().flatten().for_each(|v| *v *= factor);
            }
        }
        remarks.push(format!("rows with fewer than {most} scans were scaled up to match the others"));
    }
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

    fn experiment(&self, layout: &Layout, part: usize) -> Experiment {
        let p = &self.parameters;
        let dimensions = layout.dimensions();
        let sequence = p.text("seqfil").unwrap_or_default();
        let label = p.text("pslabel").unwrap_or_default();
        let description = format!("{label} {}", p.text("apptype").unwrap_or_default());
        let direct = p.text("tn").and_then(nucleus);
        let mut clues = Clues {
            sequence,
            description: &description,
            direct: direct.as_deref(),
            indirect: None,
            dimensions,
            dept_angle: layout.dept_angle(part).or_else(|| p.number("mult").map(|m| m * 90.0)),
        };
        let mut verdict = classify(&clues);
        if matches!(layout, Layout::Series { .. }) && dimensions == 2 {
            if verdict.indirect != Indirect::Series {
                verdict.kind = ExperimentKind::Other2d;
                verdict.basis = format!("pulse sequence {sequence}: series of one-dimensional spectra");
            }
        } else if dimensions == 2 {
            // The kind of experiment tells which channel the indirect dimension is, if the parameters do not.
            let indirect = indirect_channel(p, verdict.kind).nucleus(p);
            clues.indirect = indirect.as_deref();
            verdict = classify(&clues);
        }
        let mut experiment = Experiment::unknown();
        experiment.kind = verdict.kind;
        experiment.basis = verdict.basis;
        experiment.edited = verdict.edited;
        if matches!(verdict.kind, ExperimentKind::Hsqc | ExperimentKind::HsqcTocsy) {
            // The vendor's HSQC sequences edit if `mult` is 2: CH2 opposite to CH and CH3.
            experiment.edited = p.number("mult").map(|m| (m - 2.0).abs() < 0.25).or(verdict.edited);
        }
        let clean = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
        let sparse =
            |name| p.text(name).is_some_and(|v| v.eq_ignore_ascii_case("sparse") || v.eq_ignore_ascii_case("y"));
        experiment.non_uniform = matches!(layout, Layout::TwoD { .. }) && (sparse("sampling") || sparse("SPARSE"));
        experiment.title = self.note.clone().or_else(|| p.text("samplename").and_then(clean));
        experiment.solvent = p.text("solvent").and_then(clean);
        experiment.temperature_k = p.number("temp").map(|t| t + 273.15).filter(|t| (1.0..2000.0).contains(t));
        experiment.pulse_sequence = clean(sequence).or_else(|| clean(label));
        experiment.spectrometer_mhz = direct
            .as_deref()
            .zip(Channel::Observe.mhz(p))
            .and_then(|(nucleus, mhz)| proton_mhz(nucleus, mhz))
            .or_else(|| p.number("h1freq").filter(|f| *f > 0.0));
        let scans = p.number("ct").filter(|n| *n >= 1.0).or_else(|| p.number("nt"));
        experiment.scans = scans.filter(|n| *n >= 1.0 && *n < 4e9).map(|n| n as u32);
        let console = p.text("console").or_else(|| p.text("Console")).and_then(clean);
        experiment.instrument = Some(console.map_or("Varian/Agilent".to_owned(), |c| format!("Varian/Agilent {c}")));
        experiment.date = p.text("time_run").and_then(iso_date).or_else(|| p.text("date").and_then(clean));
        experiment
    }

    fn shows_couplings(&self) -> bool {
        let sequence = self.parameters.text("seqfil").unwrap_or_default();
        classify(&Clues { sequence, dimensions: 2, ..Clues::default() }).indirect == Indirect::Coupling
    }

    /// The recorded increments, listed in the file `sampling.sch`, one per line.
    fn sampling(&self, source: &dyn Source, recorded: usize, remarks: &mut Vec<String>) -> Option<Sampling> {
        let list =
            source.head(&join(parent(&self.fid_path), "sampling.sch"), 1 << 22).map(|b| text(&b)).unwrap_or_default();
        let first = |line: &str| line.split_whitespace().next()?.parse::<usize>().ok();
        let mut positions: Vec<usize> = list.lines().map_while(first).take(recorded).collect();
        // The first increment is always recorded; a list without zero counts from one.
        let start = positions.iter().copied().min().unwrap_or(0).min(1);
        positions.iter_mut().for_each(|p| *p -= start);
        let needed = positions.iter().max().map_or(0, |last| last.saturating_add(1));
        let planned = self.parameters.number("ni").filter(|n| (1.0..1e7).contains(n)).map_or(0, |n| n as usize);
        let grid = planned.max(needed);
        if positions.len() < recorded || needed > planned.max(recorded).saturating_mul(64) {
            remarks.push(
                "non-uniform sampling: the list of recorded increments (sampling.sch) is missing or too short, so the raw data cannot be transformed"
                    .into(),
            );
            return None;
        }
        remarks.push(format!("non-uniform sampling: {recorded} of {grid} increments were recorded"));
        Some(Sampling { grid, positions })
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
                        "recorded with TPPI, which has not been tried with data of this vendor; check the shifts of the indirect dimension"
                            .into(),
                    );
                    (Encoding2D::Tppi, Change::None)
                }
                _ => {
                    // `1 0 0 1`: the echo, as with all other vendors. With the opposite sign the axis runs the other way.
                    if let [.., last] = self.coefficients()[..]
                        && last < 0.0
                    {
                        remarks.push(
                            "the indirect axis may be mirrored: the file states an unusual sense of rotation".into(),
                        );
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
                "the file does not say how the indirect dimension was recorded; echo/antiecho is assumed because the sequence selects by gradients"
                    .into(),
            );
            return (Encoding2D::EchoAntiecho, Change::SwapPairs);
        }
        (Encoding2D::States, Change::NegateSecond)
    }

    fn load_beginning(&self, source: &dyn Source, remarks: &mut Vec<String>) -> Result<Rows> {
        let path = &self.fid_path;
        let bytes = source.read(path)?;
        let data = bytes.get(FILE_HEAD + self.block_heads.saturating_mul(BLOCK_HEAD)..).unwrap_or(&[]);
        let width = usize::try_from(self.head.element_bytes).unwrap_or(4);
        let promised = usize::try_from(self.head.numbers).unwrap_or(0) / 2;
        let points = (data.len() / width.max(1) / 2).min(promised);
        if points < 16 {
            return Err(Error::truncated(
                path,
                (FILE_HEAD as u64).saturating_add(self.head.block_bytes as u64),
                bytes.len() as u64,
            ));
        }
        check_points(source, path, &[points, 2])?;
        remarks.push(format!(
            "the FID ends after {points} of {promised} points: the measurement was stopped early or the file is incomplete"
        ));
        let mut rows = Rows { points, count: 0, re: Vec::new(), im: Vec::new() };
        self.decode(data, 1.0, &mut rows);
        Ok(rows)
    }

    fn decode(&self, trace: &[u8], factor: f64, rows: &mut Rows) {
        match self.element {
            Element::I16 => rows.push(i16s(trace, Endian::Big).map(f64::from), factor),
            Element::I32 => rows.push(i32s(trace, Endian::Big).map(f64::from), factor),
            Element::F32 => rows.push(f32s(trace, Endian::Big).map(f64::from), factor),
        }
    }

    fn coefficients(&self) -> Vec<f64> {
        let text = self.parameters.text("f1coef").unwrap_or_default();
        text.split_whitespace().filter_map(|w| w.parse().ok()).collect()
    }

    /// Reads the rows of one part, as far as they were recorded.
    fn load(&self, source: &dyn Source, layout: &Layout, part: usize, remarks: &mut Vec<String>) -> Result<Rows> {
        let size = |n: i32| usize::try_from(n).unwrap_or(0);
        let path = &self.fid_path;
        let (traces, numbers) = (size(self.head.traces).max(1), size(self.head.numbers));
        let (trace_bytes, block_bytes) = (size(self.head.trace_bytes), size(self.head.block_bytes));
        let points = numbers / 2;

        // The head can promise any number of rows; only what the file really holds counts.
        let length = usize::try_from(source.size(path).unwrap_or(0)).unwrap_or(usize::MAX);
        let blocks_present = length.saturating_sub(FILE_HEAD) / block_bytes.max(1);
        let planned = layout.planned();
        let present = (0..planned).take_while(|&row| layout.place(part, row) / traces < blocks_present).count();
        // A single FID that breaks off is still worth looking at.
        if matches!(layout, Layout::Single) && present == 0 {
            return self.load_beginning(source, remarks);
        }
        if present == 0 {
            let blocks = layout.place(part, 0) / traces + 1;
            let expected = FILE_HEAD.saturating_add(block_bytes.saturating_mul(blocks));
            return Err(Error::truncated(path, expected as u64, length as u64));
        }
        check_points(source, path, &[present, numbers])?;
        let bytes = source.read(path)?;
        let block = |index: usize| {
            let start = FILE_HEAD.checked_add(index.checked_mul(block_bytes)?)?;
            bytes.get(start..start.checked_add(block_bytes)?)
        };

        let mut rows = Rows { points, count: 0, re: Vec::new(), im: Vec::new() };
        let mut counts = Vec::new();
        for row in (0..present).map(|row| layout.place(part, row)) {
            let Some(data) = block(row / traces) else { break };
            let head = BlockHead::parse(data).filter(|_| self.block_heads > 0);
            let start = self.block_heads * BLOCK_HEAD + (row % traces) * trace_bytes;
            let Some(trace) = data.get(start..start + trace_bytes) else { break };
            // VnmrJ creates the whole file at the start; blocks without data are increments not reached yet.
            if head.is_some_and(|h| h.status & 0x1 == 0) && trace.iter().all(|b| *b == 0) {
                break;
            }
            let factor = head.map_or(1.0, |h| f64::from(i32::from(h.scale.clamp(0, 30))).exp2());
            self.decode(trace, factor, &mut rows);
            counts.push(head.map_or(0, |h| h.scans));
        }
        if rows.count == 0 {
            return Err(Error::new(
                ErrorKind::Truncated,
                path,
                "the file was created but contains no measured data yet",
            ));
        }
        if rows.count < planned {
            remarks.push(format!(
                "{} of {} planned rows are in the file: the measurement was stopped early or the file is incomplete",
                rows.count, planned
            ));
        }
        if layout.dimensions() == 2 {
            rows.same_scans(&counts, remarks);
        }
        Ok(rows)
    }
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
    fn apply(self, rows: &mut Rows) {
        for part in [&mut rows.re, &mut rows.im] {
            for pair in part.chunks_exact_mut(rows.points.max(1).saturating_mul(2)) {
                let (first, second) = pair.split_at_mut(rows.points);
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
    Series {
        rows: usize,
        name: String,
        dept: Option<Vec<f64>>,
    },
    /// `increments * inner` rows. If further parameters are arrayed, `variants` many 2D spectra are interleaved.
    TwoD {
        increments: usize,
        phases: usize,
        variants: usize,
        phase_first: bool,
    },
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

    /// How many rows one part has if the measurement was completed.
    fn planned(&self) -> usize {
        match *self {
            Self::Single | Self::Series { dept: Some(_), .. } => 1,
            Self::Series { rows, .. } => rows,
            Self::TwoD { increments, phases, .. } => increments.saturating_mul(phases),
        }
    }

    /// Place in the file of the row with this number in the common form. The places increase with the number.
    fn place(&self, part: usize, row: usize) -> usize {
        match *self {
            Self::Single => 0,
            Self::Series { dept: Some(_), .. } => part,
            Self::Series { .. } => row,
            Self::TwoD { phases, variants, phase_first, .. } => {
                let (t, q) = (row / phases, row % phases);
                let inner = if phase_first { q * variants + part } else { part * phases + q };
                t.saturating_mul(phases * variants).saturating_add(inner)
            }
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
///
/// `axis` has a letter for each dimension: `p` observe channel, `d` or `1` first decoupler, `2` second one. It may also hold
/// other units. `refsource1` names the channel directly, but keeps its default in home-made experiments.
fn indirect_channel(p: &Parameters, kind: ExperimentKind) -> Channel {
    let by_axis = match p.text("axis").and_then(|a| a.chars().nth(1)) {
        Some('p') => Some(Channel::Observe),
        Some('d' | '1') => Some(Channel::Decoupler),
        Some('2') => Some(Channel::Decoupler2),
        _ => None,
    };
    let by_source = match p.text("refsource1") {
        Some("sfrq") => Some(Channel::Observe),
        Some("dfrq") => Some(Channel::Decoupler),
        Some("dfrq2") => Some(Channel::Decoupler2),
        _ => None,
    };
    if let Some(channel) = by_axis.or(by_source).filter(|c| c.nucleus(p).is_some()) {
        return channel;
    }
    // Older software: the reference of the axis lies close to the frequency of its channel.
    let near = |channel: Channel| {
        let (Some(a), Some(b)) = (p.number("reffrq1"), channel.mhz(p)) else { return false };
        (a / b - 1.0).abs() < 1e-3
    };
    let kinds = [ExperimentKind::Hsqc, ExperimentKind::Hmqc, ExperimentKind::Hmbc, ExperimentKind::HsqcTocsy];
    if kinds.contains(&kind) {
        return if near(Channel::Decoupler2) && !near(Channel::Decoupler) {
            Channel::Decoupler2
        } else {
            Channel::Decoupler
        };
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

    fn indirect(p: &Parameters, kind: ExperimentKind, remarks: &mut Vec<String>) -> Self {
        let channel = indirect_channel(p, kind);
        let mut found = Self::new(p, ["sw1", "reffrq1", "rfl1", "rfp1"], channel);
        if found.centre_ppm.is_none()
            && let (Some(zero), Some(mhz)) = (Self::zero_from_direct(p, channel), channel.mhz(p))
        {
            let scale = if found.nucleus.as_deref() == Some("15N") { ", on the scale of liquid ammonia" } else { "" };
            remarks.push(format!(
                "the file states no valid reference for the indirect axis; it was calculated from the direct one{scale}"
            ));
            found.mhz = Some(zero);
            found.centre_ppm = Some((mhz - zero) / zero * 1e6);
        }
        found
    }

    /// The frequency at 0 ppm on another channel, from that of the direct dimension and the ratio of the nuclei.
    fn zero_from_direct(p: &Parameters, channel: Channel) -> Option<f64> {
        const AMMONIA: f64 = 0.101_329_118;
        let direct = Self::direct(p);
        let proton = proton_mhz(direct.nucleus.as_deref()?, direct.mhz.filter(|_| direct.centre_ppm.is_some())?)?;
        let nucleus = channel.nucleus(p)?;
        if nucleus == "15N" { Some(proton * AMMONIA) } else { Some(proton / proton_mhz(&nucleus, 1.0)?) }
    }

    /// `rfl` is the distance of a reference line from the right edge of the spectrum in Hz, `rfp` its position on the scale.
    /// `reffrq` is the frequency at 0 ppm; older software lacks it and divides by the frequency of the channel. A reference
    /// far from the frequency of the channel is left over from another experiment.
    fn new(p: &Parameters, [width, frequency, line, position]: [&str; 4], channel: Channel) -> Self {
        let width_hz = p.number(width).filter(|w| *w > 0.0 && *w < 1e9).unwrap_or(0.0);
        let stated = p.number(frequency).filter(|f| *f > 0.0);
        let measured = channel.mhz(p);
        let is_stale = stated.zip(measured).is_some_and(|(a, b)| (a / b - 1.0).abs() > 2e-3);
        let mhz = stated.filter(|_| !is_stale).or(measured);
        let line = p.number(line).filter(|_| !is_stale);
        let centre_hz = line.map(|line| width_hz / 2.0 - line + p.number(position).unwrap_or(0.0));
        let centre_ppm = centre_hz.zip(mhz).map(|(hz, mhz)| hz / mhz).filter(|c| c.is_finite() && width_hz > 0.0);
        Self { nucleus: channel.nucleus(p), width_hz, mhz, centre_ppm }
    }

    fn axis(self, size: usize, encoding: Option<Encoding2D>) -> Axis {
        // Rows per increment of one over the width.
        let rows = if matches!(encoding, None | Some(Encoding2D::Qf)) { 1.0 } else { 2.0 };
        let mut axis = if self.width_hz > 0.0 {
            Axis::new(size, Domain::Time, Unit::Seconds, 0.0, 1.0 / (self.width_hz * rows))
        } else {
            Axis::new(size, Domain::Time, Unit::Points, 0.0, 1.0)
        };
        axis.width_hz = (self.width_hz > 0.0).then_some(self.width_hz);
        axis.nucleus = self.nucleus;
        axis.reference_mhz = self.mhz;
        axis.centre_ppm = self.centre_ppm;
        axis.encoding = encoding;
        axis
    }
}

/// `20180330T102352` as ISO 8601.
fn iso_date(compact: &str) -> Option<String> {
    let (date, time) = compact.trim().split_once('T')?;
    let digits = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(date, 8) || !digits(time, 6) {
        return None;
    }
    let part = |s: &str, from, to| s.get(from..to).map(str::to_owned);
    Some(format!(
        "{}-{}-{}T{}:{}:{}",
        part(date, 0, 4)?,
        part(date, 4, 6)?,
        part(date, 6, 8)?,
        part(time, 0, 2)?,
        part(time, 2, 4)?,
        part(time, 4, 6)?
    ))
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
