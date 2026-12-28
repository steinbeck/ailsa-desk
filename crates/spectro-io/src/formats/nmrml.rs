//! nmrML files: XML with the FID and, in some files, processed spectra as base64 text, mostly compressed.
//!
//! Written from the published schema (nmrml.org, version 1.0) and from files of several converters. These do not agree with
//! the schema, nor with each other: the stated number format is often wrong, units of frequencies are mixed up, some files
//! hold big-endian numbers, and FIDs of Varian spectrometers keep the vendor's sense of rotation. What is known about that is
//! repaired here and mentioned in the remarks where it is a guess.
//!
//! The XML reader neither loads external files nor expands entities of its own; every array is bounded before it is unpacked.

use crate::bytes::{Endian, check_points, f32s, f64s, file_name, i32s, replace_invalid, text};
use crate::classify::{Clues, Indirect, Verdict, classify, nucleus, proton_mhz};
use crate::data::{Axis, Block, Dataset, Domain, Encoding2D, Unit};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::Experiment;
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use quick_xml::events::{BytesStart, Event};
use std::io::Read;

/// The root element has to appear within this many bytes.
const HEAD_BYTES: usize = 4096;
const SPECTRA_MAX: usize = 1000;
const HERTZ_PER_TESLA: f64 = 42.577_478_5e6;

pub fn scan(source: &dyn Source) -> Vec<Find> {
    source.entries().iter().filter(|e| is_nmrml(source, &e.path)).flat_map(|e| scan_file(source, &e.path)).collect()
}

fn is_nmrml(source: &dyn Source, path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    if !name.ends_with(".nmrml") && !name.ends_with(".xml") {
        return false;
    }
    let head = source.head(path, HEAD_BYTES).map(|b| text(&b)).unwrap_or_default();
    head.contains("<nmrML")
        || head.contains(":nmrML")
        || (name.ends_with(".nmrml") && head.trim_start().starts_with('<'))
}

fn scan_file(source: &dyn Source, path: &str) -> Vec<Find> {
    let find = |part: String, domain, dimensions, experiment, status| Find {
        format: Format::NmrMl,
        path: path.to_owned(),
        part,
        group: path.to_owned(),
        domain,
        dimensions,
        experiment,
        status,
    };
    let document = source.read(path).and_then(|bytes| Document::parse(&text(&bytes), path, None));
    let document = match document {
        Ok(document) => document,
        Err(error) => {
            let status = FindStatus::Damaged { error };
            return vec![find(String::new(), Domain::Time, 1, Experiment::unknown(), status)];
        }
    };
    let experiment = document.experiment();
    let dimensions = document.dimensions();
    let mut finds = Vec::new();
    if document.fid.is_some() {
        finds.push(find("fid".into(), Domain::Time, dimensions, experiment.clone(), FindStatus::Readable));
    }
    for (index, spectrum) in document.spectra.iter().enumerate() {
        let status =
            if spectrum.multidimensional { FindStatus::Damaged { error: no_axes(path) } } else { FindStatus::Readable };
        let dimensions = if spectrum.multidimensional { 2 } else { 1 };
        finds.push(find(format!("spectrum {}", index + 1), Domain::Frequency, dimensions, experiment.clone(), status));
    }
    finds
}

fn no_axes(path: &str) -> Error {
    Error::unsupported(
        path,
        "the format does not describe the axes of processed multidimensional spectra; only the raw data can be read",
    )
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let path = &find.path;
    let missing = || Error::new(ErrorKind::NotAccessible, path, format!("there is no part {:?}", find.part));
    let wanted = match find.part.as_str() {
        "fid" => Wanted::Fid,
        // A file `scan` could not read; say again why.
        "" => return Err(Document::parse(&text(&source.read(path)?), path, None).err().unwrap_or_else(missing)),
        part => {
            let number = part.strip_prefix("spectrum ").and_then(|n| n.parse::<usize>().ok()).ok_or_else(missing)?;
            Wanted::Spectrum(number.checked_sub(1).ok_or_else(missing)?)
        }
    };
    let bytes = source.read(path)?;
    let document = Document::parse(&text(&bytes), path, Some(wanted))?;
    drop(bytes);
    let mut remarks = Vec::new();
    let mut data = match wanted {
        Wanted::Fid => document.read_fid(source, path, &mut remarks),
        Wanted::Spectrum(index) => {
            let spectrum = document.spectra.get(index).ok_or_else(missing)?;
            if spectrum.multidimensional {
                return Err(no_axes(path));
            }
            document.read_spectrum(source, path, spectrum, &mut remarks)
        }
    }?;
    data.remarks = remarks;
    Ok(data)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wanted {
    Fid,
    Spectrum(usize),
}

/// One array as written in the file. The text is kept only for the part that is wanted.
#[derive(Debug, Default)]
struct Array {
    format: String,
    compressed: bool,
    text: String,
}

/// Parameters of one dimension of the measurement.
#[derive(Debug, Default, Clone)]
struct Dimension {
    points: Option<usize>,
    nucleus: Option<String>,
    width_hz: Option<f64>,
    /// Frequency at 0 ppm in MHz, if the writer understood the field that way.
    field_mhz: Option<f64>,
    field_tesla: Option<f64>,
    carrier_mhz: Option<f64>,
    encoding: Option<Encoding2D>,
}

#[derive(Debug, Default)]
struct Spectrum {
    array: Array,
    /// First and last value of the axis and whether they are in ppm.
    range: Option<(f64, f64, bool)>,
    points: Option<usize>,
    multidimensional: bool,
}

#[derive(Debug, Default)]
struct Document {
    is_varian: bool,
    instrument: Option<String>,
    solvent: Option<String>,
    sequence: Option<String>,
    temperature_k: Option<f64>,
    scans: Option<u32>,
    group_delay: Option<f64>,
    multidimensional: bool,
    direct: Dimension,
    indirect: Vec<Dimension>,
    fid: Option<Array>,
    spectra: Vec<Spectrum>,
}

impl Document {
    fn parse(content: &str, path: &str, wanted: Option<Wanted>) -> Result<Self> {
        let mut reader = quick_xml::Reader::from_str(content);
        // Files written by hand or by early converters are not always well-formed.
        let config = reader.config_mut();
        config.check_end_names = false;
        config.allow_unmatched_ends = true;
        config.expand_empty_elements = false;

        let mut document = Self::default();
        let mut in_indirect = false;
        let mut in_sequence = false;
        // The array whose text comes next: none, or the FID, or the last spectrum.
        let mut open: Option<Wanted> = None;
        let mut found_root = false;
        loop {
            let event = reader.read_event().map_err(|e| {
                Error::malformed(path, format!("the XML is damaged at byte {}: {e}", reader.error_position()))
            })?;
            let (element, is_empty) = match event {
                Event::Start(element) => (element, false),
                Event::Empty(element) => (element, true),
                Event::Text(piece) => {
                    if let Some(array) = document.collecting(open, wanted) {
                        array.text.push_str(&piece);
                    }
                    continue;
                }
                Event::CData(piece) => {
                    if let Some(array) = document.collecting(open, wanted) {
                        array.text.push_str(&piece);
                    }
                    continue;
                }
                Event::End(element) => {
                    match element.local_name().as_ref() {
                        "fidData" | "spectrumDataArray" => open = None,
                        "pulseSequence" => in_sequence = false,
                        "DirectDimensionParameterSet"
                        | "IndirectDimensionParameterSet"
                        | "indirectDimensionParameterSet" => in_indirect = false,
                        _ => {}
                    }
                    continue;
                }
                Event::Eof => break,
                _ => continue,
            };
            let name = element.local_name();
            let value = |wanted: &str| attribute(&element, wanted);
            match name.as_ref() {
                "nmrML" => found_root = true,
                "sourceFile" => document.is_varian |= value("name").is_some_and(|n| n.eq_ignore_ascii_case("procpar")),
                "cvParam" | "cvTerm" | "software" => {
                    let term = value("name").unwrap_or_default();
                    if term.to_ascii_lowercase().contains("varian vnmr") || term == "VnmrJ software" {
                        document.is_varian = true;
                    }
                    if term.ends_with("NMR instrument") || term.ends_with("NMR spectrometer") {
                        document.instrument = Some(term);
                    } else if in_sequence && document.sequence.is_none() && !term.trim().is_empty() && term != "??" {
                        document.sequence = Some(term);
                    }
                }
                "pulseSequence" => in_sequence = !is_empty,
                "userParam" => {
                    if value("name").is_some_and(|n| n.eq_ignore_ascii_case("pulse program")) {
                        document.sequence = value("value").or(document.sequence.take());
                    }
                }
                "fieldFrequencyLock" => document.solvent = value("fieldFrequencyLockName"),
                "acquisitionParameterSet" => {
                    document.scans = value("numberOfScans").and_then(|n| n.trim().parse().ok()).filter(|n| *n > 0);
                }
                "acquisitionMultiD" => document.multidimensional = true,
                "sampleAcquisitionTemperature" => {
                    let celsius = value("unitName").is_some_and(|u| u.to_ascii_lowercase().contains("celsius"));
                    let kelvin = number(&element, "value").map(|t| if celsius { t + 273.15 } else { t });
                    document.temperature_k = kelvin.filter(|t| (1.0..2000.0).contains(t));
                }
                "groupDelay" => document.group_delay = number(&element, "value").filter(|d| *d > 0.0 && *d < 1e4),
                "DirectDimensionParameterSet" => {
                    document.direct.points = size(&element, "numberOfDataPoints");
                    in_indirect = false;
                }
                "IndirectDimensionParameterSet" | "indirectDimensionParameterSet" if document.indirect.len() < 8 => {
                    let points = size(&element, "numberOfDataPoints");
                    document.indirect.push(Dimension { points, ..Dimension::default() });
                    in_indirect = !is_empty;
                }
                "fidData" if document.fid.is_none() => {
                    document.fid = Some(Array::new(&element));
                    open = (!is_empty).then_some(Wanted::Fid);
                }
                "spectrum1D" | "spectrumMultiD" if document.spectra.len() < SPECTRA_MAX => {
                    document.spectra.push(Spectrum {
                        points: size(&element, "numberOfDataPoints"),
                        multidimensional: name.as_ref() == "spectrumMultiD",
                        ..Spectrum::default()
                    });
                }
                "spectrumDataArray" => {
                    let index = document.spectra.len().checked_sub(1);
                    if let Some(spectrum) = document.spectra.last_mut() {
                        spectrum.array = Array::new(&element);
                        open = index.filter(|_| !is_empty).map(Wanted::Spectrum);
                    }
                }
                "xAxis" => {
                    let range = number(&element, "startValue").zip(number(&element, "endValue"));
                    let unit = value("unitName").unwrap_or_default().to_ascii_lowercase();
                    let is_ppm = !unit.contains("hertz");
                    if let Some(spectrum) = document.spectra.last_mut() {
                        spectrum.range = range.filter(|(a, b)| a != b).map(|(a, b)| (a, b, is_ppm));
                    }
                }
                other => {
                    let dimension = if in_indirect { document.indirect.last_mut() } else { Some(&mut document.direct) };
                    if let Some(dimension) = dimension {
                        dimension.take(other, &element);
                    }
                }
            }
        }
        if !found_root {
            return Err(Error::malformed(path, "this is not an nmrML file"));
        }
        document.spectra.retain(|s| !s.array.format.is_empty() || s.multidimensional);
        if document.fid.is_none() && document.spectra.is_empty() {
            return Err(Error::malformed(path, "the file contains neither an FID nor a spectrum"));
        }
        Ok(document)
    }

    /// The array that takes the text just read, if it is the wanted one.
    fn collecting(&mut self, open: Option<Wanted>, wanted: Option<Wanted>) -> Option<&mut Array> {
        match open.filter(|o| Some(*o) == wanted)? {
            Wanted::Fid => self.fid.as_mut(),
            Wanted::Spectrum(_) => self.spectra.last_mut().map(|s| &mut s.array),
        }
    }

    fn dimensions(&self) -> u8 {
        if self.multidimensional { u8::try_from(self.indirect.len().max(1) + 1).unwrap_or(u8::MAX) } else { 1 }
    }

    fn verdict(&self) -> Verdict {
        classify(&Clues {
            sequence: self.sequence.as_deref().unwrap_or_default(),
            direct: self.direct.nucleus.as_deref(),
            indirect: self.indirect.first().and_then(|d| d.nucleus.as_deref()),
            dimensions: self.dimensions(),
            ..Clues::default()
        })
    }

    fn experiment(&self) -> Experiment {
        let verdict = self.verdict();
        let mut experiment = Experiment::unknown();
        experiment.kind = verdict.kind;
        experiment.basis = verdict.basis;
        experiment.edited = verdict.edited;
        experiment.solvent = self.solvent.clone().filter(|s| !s.trim().is_empty());
        experiment.temperature_k = self.temperature_k;
        experiment.pulse_sequence = self.sequence.clone();
        experiment.spectrometer_mhz = self
            .direct
            .nucleus
            .as_deref()
            .zip(self.direct.carrier_mhz.or(self.direct.field_mhz))
            .and_then(|(nucleus, mhz)| proton_mhz(nucleus, mhz))
            .or_else(|| self.direct.field_tesla.map(|t| t * HERTZ_PER_TESLA / 1e6));
        experiment.scans = self.scans;
        experiment.instrument = self.instrument.clone();
        experiment
    }

    fn read_fid(&self, source: &dyn Source, path: &str, remarks: &mut Vec<String>) -> Result<Dataset> {
        if self.dimensions() > 2 {
            return Err(Error::unsupported(path, "raw data with more than two dimensions are not supported"));
        }
        let array = self.fid.as_ref().ok_or_else(|| Error::malformed(path, "the file contains no FID"))?;
        let increments = self.indirect.first().and_then(|d| d.points).filter(|_| self.multidimensional).unwrap_or(1);
        let stated = self.direct.points.and_then(|n| n.checked_mul(increments));
        let values = array.numbers(source, path, stated, remarks)?;
        let total = values.len() / 2;

        let mut rows = if self.multidimensional { increments } else { 1 };
        let mut points = total / rows.max(1);
        if self.multidimensional
            && let Some(direct) = self.direct.points.map(|n| n / 2).filter(|n| *n > 0 && total % n == 0)
        {
            // Rows may be counted as increments or as pairs; the length of a row is stated without doubt.
            points = direct;
            rows = total / direct;
        }
        if points == 0 || rows == 0 {
            return Err(Error::malformed(path, "the FID is empty"));
        }
        let used = points.saturating_mul(rows);
        let (mut re, mut im) = (Vec::with_capacity(used), Vec::with_capacity(used));
        // The converters copy the numbers of the vendor's file. Varian counts the sense of rotation the other way round.
        let sign = if self.is_varian { -1.0 } else { 1.0 };
        for &[a, b] in values.as_chunks().0.iter().take(used) {
            re.push(a);
            im.push(b * sign);
        }
        drop(values);
        remarks.extend(replace_invalid(&mut re, &mut im));

        let mut axes = vec![self.direct_axis(points, remarks)];
        if self.multidimensional {
            let parameters = self.indirect.first().cloned().unwrap_or_default();
            if parameters.encoding.is_none() {
                remarks.push(
                    "how the indirect dimension was recorded is not stated; an own transform needs this information"
                        .into(),
                );
            }
            let encoding = parameters.encoding;
            let per_width = if matches!(encoding, None | Some(Encoding2D::Qf)) { 1.0 } else { 2.0 };
            let mut axis = time_axis(rows, parameters.width_hz, per_width);
            parameters.reference(&mut axis);
            if self.verdict().indirect == Indirect::Coupling {
                // Couplings in Hz around zero, not shifts.
                axis.centre_ppm = None;
            }
            axis.encoding = encoding;
            axes.insert(0, axis);
        }
        Ok(Dataset::new(axes, Block::complex(re, im), self.experiment()))
    }

    fn direct_axis(&self, points: usize, remarks: &mut Vec<String>) -> Axis {
        let mut axis = time_axis(points, self.direct.width_hz, 1.0);
        self.direct.reference(&mut axis);
        axis.group_delay = self.group_delay;
        if self.direct.width_hz.is_none() {
            // No referencing could give it a scale in ppm.
            remarks.push("the file does not state the spectral width; the axis counts points".into());
            return axis;
        }
        // A processed spectrum in the same file knows better where the axis lies.
        let same = |s: &&Spectrum| s.range.is_some_and(|(_, _, is_ppm)| is_ppm) && !s.multidimensional;
        if let (Some((first, last, _)), Some(width)) =
            (self.spectra.iter().find(same).and_then(|s| s.range), self.direct.width_hz)
        {
            let mhz = width / (first - last).abs();
            // Only if it covers the same width.
            if axis.reference_mhz.is_some_and(|reference| (mhz / reference - 1.0).abs() < 1e-3) {
                axis.centre_ppm = Some((first + last) / 2.0);
                return axis;
            }
        }
        let remark = if axis.centre_ppm.is_some() {
            "the shift axis was calculated from the frequencies in the file; it is only as good as their reference"
        } else {
            "the file states no reference for the shift axis; the spectrum has to be referenced by hand"
        };
        remarks.push(remark.into());
        axis
    }

    fn read_spectrum(
        &self,
        source: &dyn Source,
        path: &str,
        spectrum: &Spectrum,
        remarks: &mut Vec<String>,
    ) -> Result<Dataset> {
        let format = spectrum.array.format.to_ascii_lowercase();
        let is_pairs = format.starts_with("complex");
        let stated = spectrum.points.and_then(|n| n.checked_mul(if is_pairs { 2 } else { 1 }));
        let values = spectrum.array.numbers(source, path, stated, remarks)?;
        let (mut first_part, mut second_part) = (values, Vec::new());
        if is_pairs {
            second_part = first_part.iter().skip(1).step_by(2).copied().collect();
            first_part = first_part.iter().step_by(2).copied().take(second_part.len()).collect();
        }
        if first_part.is_empty() {
            return Err(Error::malformed(path, "the spectrum is empty"));
        }
        let size = first_part.len();
        let finish = |mut axis: Axis, mut re: Vec<f64>, mut im: Option<Vec<f64>>, remarks: &mut Vec<String>| {
            remarks.extend(replace_invalid(&mut re, im.as_deref_mut().unwrap_or(&mut [])));
            axis.nucleus = self.direct.nucleus.clone();
            axis.reference_mhz = self.direct.field_mhz.or(self.direct.carrier_mhz);
            axis.width_hz = self.direct.width_hz;
            Dataset::new(vec![axis], Block { re, im }, self.experiment())
        };
        if let Some((first, last, is_ppm)) = spectrum.range {
            // The writers state the edges of the spectral width, not the position of the last point.
            let unit = if is_ppm { Unit::Ppm } else { Unit::Hertz };
            let mut axis = Axis::new(size, Domain::Frequency, unit, first, (last - first) / size as f64);
            axis.centre_ppm = is_ppm.then_some((first + last) / 2.0);
            return Ok(finish(axis, first_part, is_pairs.then_some(second_part), remarks));
        }
        if is_pairs {
            // Without an axis the pairs are position and intensity.
            let (first, last) = (first_part.first().copied().unwrap_or(0.0), first_part.last().copied().unwrap_or(0.0));
            let step = if size > 1 { (last - first) / (size - 1) as f64 } else { 1.0 };
            let even =
                first_part.iter().enumerate().all(|(i, x)| (x - (first + i as f64 * step)).abs() <= step.abs() * 0.01);
            if !even || step == 0.0 || !step.is_finite() {
                return Err(Error::unsupported(
                    path,
                    "the positions of the points of this spectrum are not evenly spaced",
                ));
            }
            let axis = Axis::new(size, Domain::Frequency, Unit::Ppm, first, step);
            return Ok(finish(axis, second_part, None, remarks));
        }
        remarks.push("the file does not describe the axis of the spectrum; it counts points".into());
        let axis = Axis::new(size, Domain::Frequency, Unit::Points, 0.0, 1.0);
        Ok(finish(axis, first_part, None, remarks))
    }
}

fn time_axis(points: usize, width_hz: Option<f64>, per_width: f64) -> Axis {
    let mut axis = match width_hz {
        Some(width) => Axis::new(points, Domain::Time, Unit::Seconds, 0.0, 1.0 / (width * per_width)),
        None => Axis::new(points, Domain::Time, Unit::Points, 0.0, 1.0),
    };
    axis.width_hz = width_hz;
    axis
}

impl Dimension {
    fn take(&mut self, name: &str, element: &BytesStart) {
        match name {
            "acquisitionNucleus" => {
                // `hydrogen atom`, `carbon-13 atom`, `1H`; the identifier decides if the name is no help.
                let name = attribute(element, "name").unwrap_or_default().to_ascii_lowercase();
                let name = name.replace("atom", "").replace("hydrogen", "proton");
                self.nucleus = nucleus(name.trim()).or_else(|| {
                    let number = attribute(element, "accession")?;
                    match number.rsplit(['_', ':']).next()? {
                        "49637" | "29236" => Some("1H".to_owned()),
                        "36928" => Some("13C".to_owned()),
                        _ => None,
                    }
                });
            }
            "sweepWidth" => self.width_hz = number(element, "value").filter(|w| *w > 0.0 && *w < 1e9),
            "effectiveExcitationField" => {
                if attribute(element, "unitName").is_some_and(|u| u.eq_ignore_ascii_case("tesla")) {
                    self.field_tesla = number(element, "value").filter(|t| *t > 0.0 && *t < 100.0);
                } else {
                    self.field_mhz = frequency(element);
                }
            }
            "irradiationFrequency" => self.carrier_mhz = frequency(element),
            "encodingMethod" => {
                let name = attribute(element, "name").unwrap_or_default().to_ascii_lowercase();
                let has = |any: &str| name.contains(any);
                self.encoding = if has("echo") {
                    Some(Encoding2D::EchoAntiecho)
                } else if has("states") && has("tppi") {
                    Some(Encoding2D::StatesTppi)
                } else if has("states") {
                    Some(Encoding2D::States)
                } else if has("tppi") {
                    Some(Encoding2D::Tppi)
                } else if has("magnitude") || has("absolute") {
                    Some(Encoding2D::Qf)
                } else {
                    None
                };
            }
            _ => {}
        }
    }

    /// Two frequencies place the axis: the one of the pulses and the one at 0 ppm. Some writers give the same number twice,
    /// which says nothing.
    fn reference(&self, axis: &mut Axis) {
        axis.nucleus = self.nucleus.clone();
        axis.reference_mhz = self.field_mhz.or(self.carrier_mhz);
        let (Some(carrier), Some(zero)) = (self.carrier_mhz, self.field_mhz) else { return };
        if (carrier / zero - 1.0).abs() < 1e-3 {
            axis.centre_ppm = (carrier != zero).then_some((carrier - zero) / zero * 1e6);
        } else {
            axis.reference_mhz = Some(carrier);
        }
    }
}

/// Text of an attribute, whatever its namespace prefix.
fn attribute(element: &BytesStart, name: &str) -> Option<String> {
    let mut attributes = element.attributes();
    let found = attributes.with_checks(false).flatten().find(|a| a.key.local_name().as_ref() == name)?;
    let raw = found.value.into_owned();
    Some(quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or(raw))
}

fn number(element: &BytesStart, name: &str) -> Option<f64> {
    attribute(element, name)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

fn size(element: &BytesStart, name: &str) -> Option<usize> {
    attribute(element, name)?.trim().parse().ok().filter(|n| *n > 0)
}

/// A frequency in MHz. The stated unit is wrong too often to be used; the size of the number leaves no doubt.
fn frequency(element: &BytesStart) -> Option<f64> {
    let value = number(element, "value").filter(|v| *v > 0.0)?;
    let mhz = if value > 1e5 { value / 1e6 } else { value };
    (mhz < 5e3).then_some(mhz)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Element {
    F64,
    F32,
    I32,
}

impl Array {
    fn new(element: &BytesStart) -> Self {
        Self {
            format: attribute(element, "byteFormat").unwrap_or_else(|| "complex128".into()),
            compressed: attribute(element, "compressed")
                .is_some_and(|c| matches!(c.trim(), "true" | "TRUE" | "True" | "1")),
            text: String::new(),
        }
    }

    /// All numbers in the order of the file. `stated` is how many there should be, real and imaginary counted separately.
    fn numbers(
        &self,
        source: &dyn Source,
        path: &str,
        stated: Option<usize>,
        remarks: &mut Vec<String>,
    ) -> Result<Vec<f64>> {
        let bytes = self.unpack(source, path)?;
        let format = self.format.to_ascii_lowercase();
        let (mut element, mut endian) = match format.trim() {
            "complex128" | "float64" | "double" => (Element::F64, Endian::Little),
            "complex64" | "float32" | "float" => (Element::F32, Endian::Little),
            f if f.starts_with("class java.lang") => (Element::I32, Endian::Big),
            f if f.contains("int") => (Element::I32, Endian::Little),
            other => {
                return Err(Error::unsupported(path, format!("the number format {other:?} is not known")));
            }
        };
        // Early converters wrote 32-bit numbers and called them 64-bit ones; the count gives them away.
        let near = |count: usize| stated.is_some_and(|s| count.abs_diff(s) <= s / 50);
        if element == Element::F64 && near(bytes.len() / 4) && !near(bytes.len() / 8) {
            (element, endian) = (Element::F32, Endian::Little);
            remarks.push(format!(
                "the file calls its numbers {}, but holds 32-bit numbers; they were read as such",
                self.format
            ));
        }
        let width = if element == Element::F64 { 8 } else { 4 };
        check_points(source, path, &[bytes.len() / width])?;
        Ok(match element {
            Element::F64 => f64s(&bytes, endian).collect(),
            Element::F32 => f32s(&bytes, endian).map(f64::from).collect(),
            Element::I32 => i32s(&bytes, endian).map(f64::from).collect(),
        })
    }

    fn unpack(&self, source: &dyn Source, path: &str) -> Result<Vec<u8>> {
        let engine = GeneralPurpose::new(
            &STANDARD,
            GeneralPurposeConfig::new()
                .with_decode_padding_mode(DecodePaddingMode::Indifferent)
                .with_decode_allow_trailing_bits(true),
        );
        let letters: Vec<u8> = self.text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        let packed = engine
            .decode(&letters)
            .map_err(|e| Error::malformed(path, format!("the encoded data are damaged: {e}")))?;
        drop(letters);
        if !self.compressed {
            return Ok(packed);
        }
        let limit = (source.limits().points as u64).saturating_mul(8);
        let mut bytes = Vec::new();
        flate2::read::ZlibDecoder::new(packed.as_slice())
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| Error::malformed(path, format!("the compressed data are damaged: {e}")))?;
        if bytes.len() as u64 > limit {
            return Err(Error::new(
                ErrorKind::TooLarge,
                path,
                "unpacked, the data would be larger than this program reads",
            ));
        }
        Ok(bytes)
    }
}
