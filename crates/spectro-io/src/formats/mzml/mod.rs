//! Mass spectra in mzML (HUPO-PSI, version 1.1), plain, indexed or compressed with gzip.
//!
//! A run holds thousands of spectra and the file may be larger than the memory, so it is never loaded as a whole. In the
//! list of finds a file appears with two overviews: the sum of all survey spectra and the chromatogram of the base peak.
//! [`Run::open`] lists the spectra in one pass, [`Run::spectrum`] then reads single ones directly from their place.
//! Through [`crate::read`] a single spectrum is available as a find with the part `spectrum 17` ([`Run::part`]), counted from
//! 1 in the order of the file; scan numbers are no names, since some instruments use them more than once.

mod decode;
mod parse;

use crate::bytes::file_name;
use crate::data::{Axis, Block, Dataset, Domain, Unit};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use parse::{Element, Header, Parser};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Polarity {
    Positive,
    Negative,
}

/// What the file says about a spectrum besides its points.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpectrumInfo {
    /// Position in the file, from 0.
    pub index: usize,
    /// Name given by the software of the manufacturer: `controllerType=0 controllerNumber=1 scan=17`.
    pub id: String,
    /// Scan number, if the name contains one.
    pub scan: Option<u64>,
    /// 1 for a survey spectrum, 2 for fragments of a selected ion. None for spectra that are not mass spectra.
    pub ms_level: Option<u8>,
    pub polarity: Option<Polarity>,
    pub retention_s: Option<f64>,
    /// True if the points are peaks, false if they follow the shape of the signal.
    pub centroided: Option<bool>,
    /// Number of points as announced.
    pub points: usize,
    /// m/z and intensity of the strongest peak.
    pub base_peak: Option<(f64, f64)>,
    pub total_intensity: Option<f64>,
    /// The ions that were fragmented.
    pub precursors: Vec<Precursor>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Precursor {
    pub mz: f64,
    pub charge: Option<i32>,
    pub intensity: Option<f64>,
}

/// Points of one spectrum, sorted by m/z.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    pub info: SpectrumInfo,
    /// m/z, or wavelengths in nm if [`Self::unit`] says so.
    pub x: Vec<f64>,
    pub unit: Unit,
    pub intensity: Vec<f64>,
    pub remarks: Vec<String>,
}

/// The table of contents of a file.
#[derive(Debug, Clone)]
pub struct Run {
    pub path: String,
    pub spectra: Vec<SpectrumInfo>,
    pub instrument: Option<String>,
    pub date: Option<String>,
    pub remarks: Vec<String>,
    header: Header,
    /// Where the spectra stand in the file; empty if they can only be reached by reading from the start.
    places: Vec<(u64, u64)>,
}

/// Spectra a table of contents may hold.
const MOST_SPECTRA: usize = 5_000_000;
/// Bytes read at the beginning of a file to recognise it.
const HEAD: usize = 1 << 18;
/// Points of the sum closer together than this are put together.
const SUM_PPM: f64 = 10.0;
/// Range of m/z a sum covers.
const SUM_RANGE: (f64, f64) = (1.0, 100_000.0);

const SUM: &str = "sum spectrum";
const CHROMATOGRAM: &str = "base peak chromatogram";
const SINGLE: &str = "spectrum ";

impl Run {
    /// Reads the table of contents. The file is read once from start to end, but only the table is kept.
    pub fn open(source: &dyn Source, path: &str) -> Result<Self> {
        let mut spectra: Vec<SpectrumInfo> = Vec::new();
        let mut places = Vec::new();
        let mut parser = Parser::new(path, source.limits());
        let end = parse::stream(source, path, &mut parser, &mut |element| {
            if spectra.len() >= MOST_SPECTRA {
                let message = format!("the file holds more than {MOST_SPECTRA} spectra");
                return Err(Error::new(ErrorKind::TooLarge, path, message));
            }
            let mut info = element.info.clone();
            info.index = spectra.len();
            if info.base_peak.is_none() && info.points > 0 {
                // Not stated, so it has to be looked for. A damaged spectrum shows when it is opened.
                if let Ok(spectrum) = element.decode(path, source) {
                    info.base_peak = strongest(&spectrum);
                }
            }
            spectra.push(info);
            places.push(element.place);
            Ok(true)
        });
        let mut remarks = Vec::new();
        if let Err(error) = end {
            // What was read before the damage is still good.
            if spectra.is_empty() || error.kind == ErrorKind::TooLarge {
                return Err(error);
            }
            let announced = parser.header.announced.map_or_else(String::new, |n| format!(" of {n}"));
            remarks.push(format!(
                "The file is damaged ({}): {}{announced} spectra can be read.",
                error.message.trim_end_matches('.'),
                spectra.len()
            ));
        } else if parser.header.announced.is_some_and(|n| n != spectra.len()) {
            let announced = parser.header.announced.unwrap_or(0);
            remarks.push(format!("The file announces {announced} spectra, but holds {}.", spectra.len()));
        }
        if parse::is_gzip(source, path)? {
            places.clear();
        }
        let header = parser.header;
        let (instrument, date) = (header.instrument.clone(), header.date.clone());
        Ok(Self { path: path.to_owned(), spectra, instrument, date, remarks, header, places })
    }

    /// Reads one spectrum; `index` counts from 0.
    pub fn spectrum(&self, source: &dyn Source, index: usize) -> Result<Spectrum> {
        let Some(info) = self.spectra.get(index) else { return Err(missing(&self.path, index)) };
        let element = match self.places.get(index) {
            Some(&(start, len)) => parse::at(source, &self.path, &self.header, start, len)?,
            None => None,
        };
        let element = match element.filter(|e| e.info.id == info.id) {
            Some(element) => element,
            None => nth(source, &self.path, index)?,
        };
        let mut spectrum = element.decode(&self.path, source)?;
        spectrum.info.index = index;
        Ok(spectrum)
    }

    /// The find for a single spectrum, for [`crate::read`].
    pub fn part(index: usize) -> String {
        format!("{SINGLE}{}", index + 1)
    }
}

fn missing(path: &str, index: usize) -> Error {
    Error::new(ErrorKind::NotAccessible, path, format!("the file has no spectrum {}", index.saturating_add(1)))
}

/// Finds a spectrum without a table of contents: by the index at the end of the file if there is a usable one, otherwise by
/// reading from the start.
fn nth(source: &dyn Source, path: &str, index: usize) -> Result<Element> {
    let mut parser = Parser::new(path, source.limits());
    if let Some((start, len)) = parse::indexed_place(source, path, index) {
        parser.only_header = true;
        parse::stream(source, path, &mut parser, &mut |_| Ok(false))?;
        if let Ok(Some(element)) = parse::at(source, path, &parser.header, start, len)
            && element.info.index == index
        {
            return Ok(element);
        }
        parser = Parser::new(path, source.limits());
    }
    let mut count = 0;
    let mut found = None;
    parse::stream(source, path, &mut parser, &mut |element| {
        if count == index {
            found = Some(element.clone());
        }
        count += 1;
        Ok(found.is_none())
    })?;
    found.ok_or_else(|| missing(path, index))
}

fn strongest(spectrum: &Spectrum) -> Option<(f64, f64)> {
    let pairs = spectrum.x.iter().copied().zip(spectrum.intensity.iter().copied());
    pairs.max_by(|a, b| a.1.total_cmp(&b.1))
}

fn is_candidate(path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    [".mzml", ".mzml.gz", ".xml"].iter().any(|end| name.ends_with(end))
}

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds = Vec::new();
    for entry in source.entries().iter().filter(|e| is_candidate(&e.path)) {
        let path = &entry.path;
        let named = !path.to_ascii_lowercase().ends_with(".xml");
        let head = parse::head(source, path, HEAD);
        let mut find = Find {
            format: Format::MzMl,
            path: path.clone(),
            part: String::new(),
            group: path.clone(),
            domain: Domain::Frequency,
            dimensions: 1,
            experiment: Experiment { kind: ExperimentKind::MassSpectrum, ..Experiment::unknown() },
            status: FindStatus::Readable,
        };
        let head = match head {
            Ok(head) if head.windows(5).any(|w| w == b"<mzML") => head,
            // Another kind of XML is none of our business; a file that calls itself mzML is.
            Ok(_) if !named => continue,
            Ok(_) => {
                let error = Error::malformed(path, "the file is named like an mzML file, but does not contain one");
                find.status = FindStatus::Damaged { error };
                finds.push(find);
                continue;
            }
            Err(error) => {
                find.status = FindStatus::Damaged { error };
                finds.push(find);
                continue;
            }
        };
        // Files with chromatograms only have no list of spectra at all.
        let list = head.windows(13).any(|w| w == b"<spectrumList");
        let none = !list && (head.len() < HEAD || head.windows(17).any(|w| w == b"<chromatogramList"));
        let count = if none { Some(0) } else { announced(&head) };
        // The start of the file tells whether it can be read at all.
        let mut parser = Parser::new(path, source.limits());
        parser.only_header = true;
        let start = parser.run(&mut head.as_slice(), &mut |_| Ok(false));
        if let Err(error) =
            start.or_else(|e| if e.kind == ErrorKind::Malformed && head.len() >= HEAD { Ok(()) } else { Err(e) })
        {
            find.status = FindStatus::Damaged { error };
            finds.push(find);
            continue;
        }
        let number = count.map_or_else(|| "mzML file".to_owned(), |n| format!("mzML file with {n} spectra"));
        if count == Some(0) {
            let error = Error::unsupported(path, "the file contains no spectra, only chromatograms or nothing at all");
            find.status = FindStatus::Damaged { error };
            find.experiment.basis = number;
            finds.push(find);
            continue;
        }
        if count == Some(1) {
            find.part = Run::part(0);
            find.experiment.basis = number;
            finds.push(find);
            continue;
        }
        let chromatogram = Find {
            part: CHROMATOGRAM.to_owned(),
            // Another view of the run, not another version of the sum. Its domain stays `Frequency`, because `Time` means a
            // signal that has to be transformed; the unit of the axis says what it shows.
            group: format!("{path} {CHROMATOGRAM}"),
            experiment: Experiment { basis: format!("{CHROMATOGRAM}, {number}"), ..Experiment::unknown() },
            ..find.clone()
        };
        find.part = SUM.to_owned();
        find.experiment.basis = format!("{SUM}, {number}");
        finds.extend([find, chromatogram]);
    }
    finds
}

/// The number of spectra, if the list begins within the head of the file.
fn announced(head: &[u8]) -> Option<usize> {
    let text = String::from_utf8_lossy(head);
    let (_, list) = text.split_once("<spectrumList")?;
    let (list, _) = list.split_once('>')?;
    let (_, count) = list.split_once("count=")?;
    let digits: String = count.chars().skip(1).take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    match find.part.as_str() {
        SUM | "" => sum(source, &find.path),
        CHROMATOGRAM => chromatogram(source, &find.path),
        part => {
            let number = part.strip_prefix(SINGLE).and_then(|n| n.parse::<usize>().ok());
            let Some(index) = number.and_then(|n| n.checked_sub(1)) else {
                return Err(Error::new(ErrorKind::NotAccessible, &find.path, format!("there is no part “{part}”")));
            };
            let element = nth(source, &find.path, index)?;
            single(&find.path, element.decode(&find.path, source)?)
        }
    }
}

fn single(path: &str, spectrum: Spectrum) -> Result<Dataset> {
    let info = &spectrum.info;
    let mut words = vec!["mzML".to_owned()];
    words.extend(info.scan.map(|n| format!("scan {n}")));
    words.extend(info.ms_level.map(|n| format!("MS level {n}")));
    words.extend(info.precursors.iter().map(|p| format!("fragments of m/z {:.4}", p.mz)));
    words.extend(
        info.polarity.map(|p| if p == Polarity::Positive { "positive ions" } else { "negative ions" }.to_owned()),
    );
    words.extend(info.retention_s.map(|t| format!("{:.2} min", t / 60.0)));
    let kind = if spectrum.unit == Unit::Nanometre { ExperimentKind::UvVis } else { ExperimentKind::MassSpectrum };
    let experiment = Experiment { kind, basis: words.join(", "), ..Experiment::unknown() };
    dataset(path, usize::MAX, spectrum.unit, spectrum.x, spectrum.intensity, experiment, spectrum.remarks)
}

/// Irregular points as a dataset.
fn dataset(
    path: &str,
    limit: usize,
    unit: Unit,
    x: Vec<f64>,
    y: Vec<f64>,
    experiment: Experiment,
    remarks: Vec<String>,
) -> Result<Dataset> {
    let (Some(&first), Some(&last)) = (x.first(), x.last()) else {
        return Err(Error::malformed(path, "the spectrum has no points"));
    };
    if x.len() > limit {
        return Err(Error::new(ErrorKind::TooLarge, path, format!("the overview has more than {limit} points")));
    }
    let mean = (last - first) / (x.len().max(2) - 1) as f64;
    // Only for orientation: the true positions are in `x`.
    let axis = Axis::new(x.len(), Domain::Frequency, unit, first, if mean > 0.0 { mean } else { 1.0 });
    Ok(Dataset { remarks, x: Some(x), ..Dataset::new(vec![axis], Block::real(y), experiment) })
}

/// Sum of all survey spectra. Instruments do not measure at the same m/z each time, so points within [`SUM_PPM`] are put
/// together at their centre of gravity.
fn sum(source: &dyn Source, path: &str) -> Result<Dataset> {
    let width = SUM_PPM.mul_add(1e-6, 1.0).ln();
    let bin = |mz: f64| ((mz / SUM_RANGE.0).ln() / width) as usize;
    // Intensity and intensity times m/z.
    let mut bins: Vec<(f64, f64)> = Vec::new();
    let mut remarks = Vec::new();
    let mut parser = Parser::new(path, source.limits());
    let (mut level, mut used, mut damaged, mut outside) = (u8::MAX, 0usize, 0usize, false);
    let mut polarities = Vec::new();
    let end = parse::stream(source, path, &mut parser, &mut |element| {
        let Some(own) = element.info.ms_level.filter(|own| *own <= level) else { return Ok(true) };
        let Ok(spectrum) = element.decode(path, source) else {
            damaged += 1;
            return Ok(true);
        };
        if spectrum.unit != Unit::MassToCharge {
            return Ok(true);
        }
        // Spectra of a lower level replace those of a higher one.
        if own < level {
            level = own;
            used = 0;
            bins.clear();
            polarities.clear();
        }
        used += 1;
        if !polarities.contains(&spectrum.info.polarity) {
            polarities.push(spectrum.info.polarity);
        }
        for (mz, intensity) in spectrum.x.into_iter().zip(spectrum.intensity) {
            if !(SUM_RANGE.0..=SUM_RANGE.1).contains(&mz) {
                outside = true;
                continue;
            }
            let at = bin(mz);
            if at >= bins.len() {
                bins.resize(at + 1, (0.0, 0.0));
            }
            if let Some(slot) = bins.get_mut(at).filter(|_| intensity > 0.0) {
                slot.0 += intensity;
                slot.1 += intensity * mz;
            }
        }
        Ok(true)
    });
    if let Err(error) = end {
        if used == 0 {
            return Err(error);
        }
        let why = error.message.trim_end_matches('.');
        remarks.push(format!("The file is damaged ({why}); the sum covers what can be read."));
    }
    if used == 0 {
        return Err(Error::malformed(path, "the file contains no mass spectrum that can be read"));
    }
    remarks.push(format!("Sum of {used} spectra of MS level {level}; points within {SUM_PPM} ppm were put together."));
    if level > 1 {
        remarks.push("The file contains no survey spectra, so fragments of different ions were added up.".to_owned());
    }
    if damaged > 0 {
        remarks.push(format!("Missing in the sum because they cannot be read: {damaged} of the spectra."));
    }
    if outside {
        remarks.push("Points outside of m/z 1 to 100000 were left out.".to_owned());
    }
    if polarities.len() > 1 {
        remarks.push("The sum mixes spectra of positive and negative ions.".to_owned());
    }
    let (x, y): (Vec<f64>, Vec<f64>) =
        bins.into_iter().filter(|b| b.0 > 0.0).map(|(sum, moment)| (moment / sum, sum)).unzip();
    let experiment = Experiment {
        kind: ExperimentKind::MassSpectrum,
        basis: format!("{SUM}, mzML file"),
        instrument: parser.header.instrument,
        date: parser.header.date,
        ..Experiment::unknown()
    };
    dataset(path, source.limits().points, Unit::MassToCharge, x, y, experiment, remarks)
}

/// Height of the strongest peak of each survey spectrum over time.
fn chromatogram(source: &dyn Source, path: &str) -> Result<Dataset> {
    let run = Run::open(source, path)?;
    let level = run.spectra.iter().filter_map(|s| s.ms_level).min();
    let Some(level) = level else {
        return Err(Error::malformed(path, "the file contains no mass spectrum"));
    };
    let of_level = || run.spectra.iter().filter(|s| s.ms_level == Some(level));
    let mut points: Vec<(f64, f64)> =
        of_level().filter_map(|s| Some((s.retention_s?, s.base_peak.map_or(0.0, |p| p.1)))).collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    if points.is_empty() {
        return Err(Error::malformed(path, "the spectra carry no times, so there is no chromatogram"));
    }
    let mut remarks = run.remarks.clone();
    if level > 1 {
        remarks.push(format!("The file contains no survey spectra; these are fragment spectra of MS level {level}."));
    }
    let without = of_level().count() - points.len();
    if without > 0 {
        remarks.push(format!("Left out because they carry no time: {without} of the spectra."));
    }
    let experiment = Experiment {
        basis: format!("{CHROMATOGRAM}, mzML file"),
        instrument: run.instrument,
        date: run.date,
        ..Experiment::unknown()
    };
    let (x, y) = points.into_iter().unzip();
    dataset(path, source.limits().points, Unit::Seconds, x, y, experiment, remarks)
}
