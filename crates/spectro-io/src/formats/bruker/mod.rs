//! Bruker data: TopSpin, XWIN-NMR and converted UXNMR folders.
//!
//! A measurement is a folder (`EXPNO`) with parameters (`acqus`, `acqu2s`), raw data (`fid`, or `ser` for two dimensions)
//! and any number of processed versions in `pdata/1`, `pdata/2`, ... The source may be opened at every level: a folder with
//! many samples, a sample, a measurement, or `pdata/1` itself. Folder names carry no meaning; what counts is what a folder
//! contains.
//!
//! What the numbers mean:
//!
//! - Stored values are scaled by a power of two, `NC` for raw and `NC_proc` for processed data. The reader applies it, so
//!   that intensities of different measurements can be compared. (Checked with Parseval's theorem on data from ten
//!   spectrometers.) UXNMR wrote positive values of `NC` with another meaning; these are ignored.
//! - Processed spectra start at `OFFSET` ppm and span `SW_p` Hz, converted with the reference frequency `SF`.
//! - Of the four quadrants of a processed 2D spectrum, `2ir` is imaginary along the direct dimension; it is the one
//!   returned. Its sign is that of minus the Hilbert transform of `2rr` along increasing index. `2ri` and `2ii` belong to the
//!   indirect dimension and are not needed, because a Hilbert transform reproduces them.
//! - Every row of a `ser` file starts at a multiple of 1024 bytes, whatever `TD` says.
//! - With `AQ_mod` 0 or 2 the FID is a series of real numbers, `1 / (2 SW)` apart. With 2 (sequential quadrature, common on
//!   consoles without digital filter) it needs a real transform; the block then has no imaginary part.
//!
//! The layout follows nmrglue 0.12 (`nmrglue/fileio/bruker.py`, Copyright 2010-2015 Jonathan J. Helmus, BSD-3-Clause) and
//! was checked on data of the laboratories named in `tests/data`.

mod filter;
mod params;
mod processed;
mod raw;

use crate::bytes::{Endian, f64s, file_name, i32s, join, natural, parent, text};
use crate::classify::{Clues, Indirect, Verdict, classify, nucleus, nucleus_at, proton_mhz};
use crate::data::{Dataset, Domain, Encoding2D};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use params::Params;
pub(super) use params::array_element;
use std::collections::BTreeSet;

/// Parameter files are read up to this size; real ones have some ten kilobytes.
const PARAMETER_BYTES: usize = 1 << 22;

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds = Vec::new();
    for folder in measurements(source) {
        let measurement = Measurement::open(source, &folder);
        for part in measurement.parts() {
            finds.push(measurement.describe(&part));
        }
    }
    finds
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let measurement = Measurement::open(source, &find.path);
    match file_name(&find.part) {
        "fid" => raw::Plan::new(&measurement, false)?.load(),
        "ser" => raw::Plan::new(&measurement, true)?.load(),
        _ => processed::Plan::new(&measurement, &find.part)?.load(),
    }
}

/// How the vendor's software processed one dimension of a spectrum, under the names it uses itself. The numbers are passed
/// on as they are in the file; nothing is there that the file does not state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Processing {
    /// Points after the transform.
    pub si: Option<usize>,
    /// Points of the signal that were used, if not all.
    pub tdeff: Option<usize>,
    /// Kind of window: 0 none, 1 exponential, 2 Gaussian, 3 sine, 4 squared sine, 5 trapezoid, 6 user-defined, 7 sinc,
    /// 8 squared sinc, 9 and 10 TRAF.
    pub wdw: Option<i64>,
    /// Line broadening in Hz, negative for a Gaussian window. UXNMR data of 1994 with a Gaussian window and a positive value
    /// turned out to be weighted exponentially only.
    pub lb: Option<f64>,
    pub gb: Option<f64>,
    pub ssb: Option<f64>,
    /// Phase in degrees, constant and across the width, counted from the highest shift.
    pub phc0: Option<f64>,
    pub phc1: Option<f64>,
    /// Factor for the first point.
    pub fcor: Option<f64>,
    /// 0 no phase correction, 1 with `phc0` and `phc1`, 2 magnitude, 3 power.
    pub ph_mod: Option<i64>,
    /// How the indirect dimension was transformed: 0 magnitude data, 1 sequential, 2 TPPI, 3 States, 4 States-TPPI,
    /// 5 echo/antiecho.
    pub mc2: Option<i64>,
    /// Linear prediction, 0 for none.
    pub me_mod: Option<i64>,
}

/// The vendor's processing of each dimension, indirect dimension first like the axes. For raw data that of `pdata/1`. Empty
/// if there are no processing parameters.
pub fn processing(source: &dyn Source, find: &Find) -> Vec<Processing> {
    let part = if matches!(file_name(&find.part), "fid" | "ser") { "pdata/1" } else { &find.part };
    let folder = join(&find.path, part);
    let names: &[[&str; 2]] =
        if find.dimensions > 1 { &[["proc2s", "proc2"], ["procs", "proc"]] } else { &[["procs", "proc"]] };
    let all: Vec<Params> = names.iter().map(|names| parameters(source, &folder, *names).0).collect();
    if all.iter().any(Params::is_empty) {
        return Vec::new();
    }
    let of = |p: &Params| Processing {
        si: p.size("SI"),
        tdeff: p.size("TDeff"),
        wdw: p.integer("WDW"),
        lb: p.number("LB"),
        gb: p.number("GB"),
        ssb: p.number("SSB"),
        phc0: p.number("PHC0"),
        phc1: p.number("PHC1"),
        fcor: p.number("FCOR"),
        ph_mod: p.integer("PH_mod"),
        mc2: p.integer("MC2"),
        me_mod: p.integer("ME_mod"),
    };
    all.iter().map(of).collect()
}

/// Folders that hold a measurement, or a processed spectrum without its measurement.
fn measurements(source: &dyn Source) -> BTreeSet<String> {
    let mut folders = BTreeSet::new();
    for entry in source.entries() {
        let folder = parent(&entry.path);
        match file_name(&entry.path).to_ascii_lowercase().as_str() {
            "acqus" | "acqu" => {
                folders.insert(folder.to_owned());
            }
            "1r" | "2rr" | "3rrr" => {
                let measurement = match split_pdata(folder) {
                    Some((measurement, _)) => measurement,
                    // Taken out of its measurement; only the processing parameters tell what it is.
                    None if locate(source, folder, "procs").is_some() => folder,
                    None => continue,
                };
                folders.insert(measurement.to_owned());
            }
            // Varian uses the same name for its raw data.
            "fid" | "ser" if locate(source, folder, "procpar").is_none() => {
                let processed = ["pdata/1/procs", "pdata/1/proc", "pulseprogram", "acqu2s"];
                if processed.iter().any(|name| source.exists(&join(folder, name))) {
                    folders.insert(folder.to_owned());
                }
            }
            _ => {}
        }
    }
    folders
}

/// `a/10/pdata/1` into `a/10` and `pdata/1`.
fn split_pdata(folder: &str) -> Option<(&str, &str)> {
    let number = file_name(folder);
    let pdata = parent(folder);
    if number.is_empty() || !file_name(pdata).eq_ignore_ascii_case("pdata") {
        return None;
    }
    let measurement = parent(pdata);
    let part = folder.get(measurement.len()..)?.trim_start_matches('/');
    Some((measurement, part))
}

/// Path of a file in a folder, whatever the case of its letters: archives written on old systems have capitals.
fn locate(source: &dyn Source, folder: &str, name: &str) -> Option<String> {
    let path = join(folder, name);
    if source.exists(&path) {
        return Some(path);
    }
    let upper = join(folder, &name.to_ascii_uppercase());
    source.exists(&upper).then_some(upper)
}

fn parameters(source: &dyn Source, folder: &str, names: [&str; 2]) -> (Params, bool) {
    for (i, name) in names.iter().enumerate() {
        if let Some(path) = locate(source, folder, name)
            && let Ok(bytes) = source.head(&path, PARAMETER_BYTES)
        {
            let params = Params::parse(&bytes);
            if !params.is_empty() {
                return (params, i > 0);
            }
        }
    }
    (Params::default(), false)
}

/// One folder with its acquisition parameters.
struct Measurement<'a> {
    source: &'a dyn Source,
    folder: String,
    /// Direct and indirect dimension.
    acqus: Params,
    acqu2s: Params,
    /// Only the editable parameters (`acqu`) are there, not the ones saved with the measurement.
    unsaved: bool,
    fid: Option<String>,
    ser: Option<String>,
}

impl<'a> Measurement<'a> {
    fn open(source: &'a dyn Source, folder: &str) -> Self {
        let (acqus, unsaved) = parameters(source, folder, ["acqus", "acqu"]);
        let (acqu2s, _) = parameters(source, folder, ["acqu2s", "acqu2"]);
        Self {
            source,
            folder: folder.to_owned(),
            acqus,
            acqu2s,
            unsaved,
            fid: locate(source, folder, "fid"),
            ser: locate(source, folder, "ser"),
        }
    }

    /// Everything that can be shown, the vendor's spectra first.
    fn parts(&self) -> Vec<String> {
        let mut processed = BTreeSet::new();
        let prefix = if self.folder.is_empty() { String::new() } else { format!("{}/", self.folder) };
        let start = self.source.entries().partition_point(|e| e.path.as_str() < prefix.as_str());
        let own = self.source.entries().iter().skip(start).take_while(|e| e.path.starts_with(&prefix));
        for entry in own {
            let folder = parent(&entry.path);
            if matches!(file_name(&entry.path).to_ascii_lowercase().as_str(), "1r" | "2rr" | "3rrr") {
                match split_pdata(folder) {
                    Some((measurement, part)) if measurement == self.folder => {
                        processed.insert(part.to_owned());
                    }
                    None if folder == self.folder => {
                        processed.insert(String::new());
                    }
                    _ => {}
                }
            }
        }
        let mut parts: Vec<String> = processed.into_iter().collect();
        parts.sort_by(|a, b| natural(a, b));
        parts.extend(self.fid.as_ref().map(|_| "fid".to_owned()));
        parts.extend(self.ser.as_ref().map(|_| "ser".to_owned()));
        if parts.is_empty() {
            // Parameters without data: say so instead of ignoring the folder.
            parts.push(if self.dimensions() > 1 { "ser" } else { "fid" }.to_owned());
        }
        parts
    }

    fn describe(&self, part: &str) -> Find {
        let (domain, dimensions, experiment, problem) = match file_name(part) {
            name @ ("fid" | "ser") => {
                let plan = raw::Plan::new(self, name == "ser");
                let dimensions = if name == "ser" { self.dimensions().max(2) } else { 1 };
                (Domain::Time, dimensions, self.experiment(dimensions, "pdata/1", &Params::default()), plan.err())
            }
            _ => match processed::Plan::new(self, part) {
                Ok(plan) => (Domain::Frequency, plan.dimensions(), plan.experiment().clone(), None),
                Err(error) => {
                    let dimensions = processed::dimensions(self, part).unwrap_or(1);
                    (Domain::Frequency, dimensions, self.experiment(dimensions, part, &Params::default()), Some(error))
                }
            },
        };
        Find {
            format: Format::Bruker,
            path: self.folder.clone(),
            part: part.to_owned(),
            group: self.folder.clone(),
            domain,
            dimensions,
            experiment,
            status: problem.map_or(FindStatus::Readable, |error| FindStatus::Damaged { error }),
        }
    }

    /// Number of dimensions as set for the measurement.
    fn dimensions(&self) -> u8 {
        match self.acqus.integer("PARMODE") {
            Some(n @ 0..=6) => u8::try_from(n + 1).unwrap_or(1),
            _ if self.ser.is_some() && !self.acqu2s.is_empty() => 2,
            _ => 1,
        }
    }

    fn direct_nucleus(&self) -> Option<String> {
        self.acqus.text("NUC1").or_else(|| self.acqus.text("NUCLEUS")).and_then(nucleus)
    }

    /// Proton frequency of the magnet.
    fn magnet(&self) -> Option<f64> {
        let mhz = self.acqus.positive("BF1").or_else(|| self.acqus.positive("SFO1"))?;
        proton_mhz(&self.direct_nucleus()?, mhz)
    }

    /// Nucleus of the indirect dimension. The frequency decides if the parameters name none, or one that cannot be at this
    /// frequency (left over from an earlier use of the data set).
    fn indirect_nucleus(&self) -> Option<String> {
        let named = self.acqu2s.text("NUC1").or_else(|| self.acqu2s.text("NUCLEUS")).and_then(nucleus);
        let measured =
            self.acqu2s.positive("SFO1").zip(self.magnet()).and_then(|(mhz, magnet)| nucleus_at(mhz, magnet));
        measured.map(str::to_owned).or(named)
    }

    /// Kind and description of the measurement, as far as the acquisition parameters tell.
    fn experiment(&self, dimensions: u8, part: &str, procs: &Params) -> Experiment {
        let mut experiment = Experiment::unknown();
        let verdict = self.verdict(dimensions, procs);
        experiment.kind = verdict.kind;
        experiment.basis = verdict.basis;
        experiment.edited = verdict.edited;
        experiment.non_uniform = dimensions > 1 && self.is_non_uniform();
        experiment.title = self.title(part);
        experiment.solvent = self.acqus.text("SOLVENT").map(str::to_owned);
        experiment.temperature_k = self.acqus.positive("TE");
        experiment.pulse_sequence = self.acqus.text("PULPROG").map(str::to_owned);
        experiment.spectrometer_mhz = self.magnet().or_else(|| {
            let nucleus = procs.text("AXNUC").and_then(nucleus)?;
            proton_mhz(&nucleus, procs.positive("SF")?)
        });
        experiment.scans = self.acqus.size("NS").and_then(|n| u32::try_from(n).ok());
        experiment.instrument = self.acqus.text("INSTRUM").map(str::to_owned);
        experiment.date = self.acqus.integer("DATE").filter(|t| *t > 0).and_then(iso_date);
        experiment
    }

    fn verdict(&self, dimensions: u8, procs: &Params) -> Verdict {
        let description = locate(self.source, &self.folder, "pulseprogram")
            .and_then(|path| self.source.head(&path, 1 << 14).ok())
            .map(|bytes| description(&text(&bytes)))
            .unwrap_or_default();
        // In the DEPT programs P0 is the editing pulse and P3 the 90° pulse of the same channel.
        let dept_angle = self
            .acqus
            .element("P", 0)
            .zip(self.acqus.element("P", 3))
            .filter(|(_, p3)| *p3 > 0.0)
            .map(|(p0, p3)| 90.0 * p0 / p3);
        let direct = self.direct_nucleus().or_else(|| procs.text("AXNUC").and_then(nucleus));
        let indirect = self.indirect_nucleus();
        let clues = Clues {
            sequence: self.acqus.text("PULPROG").unwrap_or(""),
            description: &description,
            direct: direct.as_deref(),
            indirect: indirect.as_deref(),
            dimensions,
            dept_angle,
        };
        if dimensions == 1 && self.ser.is_some() && self.fid.is_none() {
            let of = classify(&Clues { dimensions: 2, ..clues }).basis;
            return Verdict {
                kind: ExperimentKind::Other1d,
                basis: format!("slice or projection of a two-dimensional measurement ({of})"),
                edited: None,
                indirect: Indirect::Shift,
            };
        }
        classify(&clues)
    }

    fn is_non_uniform(&self) -> bool {
        match self.acqus.integer("FnTYPE") {
            Some(kind) => kind == 2,
            // Before this parameter existed, only the list tells.
            None => locate(self.source, &self.folder, "nuslist").is_some(),
        }
    }

    /// The title belongs to the processed data; raw data borrow it from the first version.
    fn title(&self, part: &str) -> Option<String> {
        let path = locate(self.source, &join(&self.folder, part), "title")?;
        let title = text(&self.source.head(&path, 4096).ok()?);
        let title =
            title.trim_matches(|c: char| c.is_whitespace() || c == '\0').replace("\r\n", "\n").replace('\r', "\n");
        (!title.is_empty()).then_some(title)
    }

    fn malformed(&self, file: &str, message: impl Into<String>) -> Error {
        Error::new(ErrorKind::Malformed, join(&self.folder, file), message)
    }
}

/// Comment lines at the top of a pulse program, without the settings further down.
fn description(program: &str) -> String {
    program
        .lines()
        .filter(|line| line.starts_with(';'))
        .take_while(|line| !line.starts_with(";$"))
        .take(12)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Seconds since 1970 as date and time in UTC.
fn iso_date(seconds: i64) -> Option<String> {
    // Civil date from a day number, after Howard Hinnant's public domain `chrono`-compatible algorithms.
    let days = seconds.div_euclid(86_400);
    if days > 3_000_000 {
        return None;
    }
    let time = seconds.rem_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", time / 3600, time / 60 % 60, time % 60))
}

/// Delay of the digital filter from the parameters `GRPDLY`, `DSPFVS` and `DECIM`; nothing if there was no filter or the
/// combination is unknown.
pub(super) fn group_delay(stated: Option<f64>, firmware: Option<f64>, decimation: Option<f64>) -> Option<f64> {
    if let Some(delay) = stated.filter(|d| *d > 0.0) {
        return (delay < 1e4).then_some(delay);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    filter::delay(firmware? as i64, decimation? as u32)
}

/// Meaning of `FnMODE`.
pub(super) fn encoding(mode: f64) -> Option<Encoding2D> {
    Some(match mode {
        1.0 => Encoding2D::Qf,
        2.0 => Encoding2D::Qsec,
        3.0 => Encoding2D::Tppi,
        4.0 => Encoding2D::States,
        5.0 => Encoding2D::StatesTppi,
        6.0 => Encoding2D::EchoAntiecho,
        _ => return None,
    })
}

/// How numbers are stored in a binary file.
#[derive(Debug, Clone, Copy)]
struct Numbers {
    endian: Endian,
    double: bool,
    scale: f64,
}

impl Numbers {
    /// From byte order, type and exponent, which have different names for raw and processed data.
    fn new(params: &Params, order: &str, kind: &str, exponent: Option<i64>) -> Result<Self, String> {
        let endian = match params.integer(order) {
            Some(1) => Endian::Big,
            _ => Endian::Little,
        };
        let double = match params.integer(kind) {
            None | Some(0) => false,
            Some(2) => true,
            Some(other) => return Err(format!("numbers of the unknown type {other} ({kind})")),
        };
        // Beyond this no real spectrum lies, and the result stays finite.
        let exponent = exponent.and_then(|e| i32::try_from(e).ok()).filter(|e| (-200..=200).contains(e)).unwrap_or(0);
        Ok(Self { endian, double, scale: 2f64.powi(exponent) })
    }

    /// Decides by the values themselves, for files whose order and type were not saved; the editor has another order in 15 of 50
    /// folders. None if they do not tell.
    ///
    /// Read in the wrong order, the noisiest byte of a number becomes its first one, and nearly all values are huge. In 257 real
    /// spectra the middle value was then larger by 4 to 30 bits. The size of the factor is unknown and left out.
    fn from_values(bytes: &[u8]) -> Option<Self> {
        const PIECES: usize = 1 << 16;
        if bytes.len() < 4 {
            // That the file is empty or cut short is said elsewhere.
            return Some(Self { endian: Endian::Little, double: false, scale: 1.0 });
        }
        // Pieces of eight bytes are whole numbers of either type.
        let step = (bytes.len() / 8).div_ceil(PIECES).max(1);
        let sample: Vec<u8> = bytes.as_chunks::<8>().0.iter().step_by(step).flatten().copied().collect();
        let sample = if sample.is_empty() { bytes } else { &sample };
        let as_double = |endian| {
            let real = |v: &f64| *v != 0.0;
            let usual = |v: &f64| (2f64.powi(-60)..2f64.powi(90)).contains(&v.abs());
            let all = f64s(sample, endian).filter(real).count();
            all > 0 && f64s(sample, endian).filter(real).filter(usual).count() * 100 >= all * 99
        };
        let found = |endian, double| Some(Self { endian, double, scale: 1.0 });
        match (as_double(Endian::Little), as_double(Endian::Big)) {
            (true, false) => return found(Endian::Little, true),
            (false, true) => return found(Endian::Big, true),
            (true, true) => return None,
            (false, false) => {}
        }
        let middle = |endian| {
            let mut sizes: Vec<u32> = i32s(sample, endian).map(i32::unsigned_abs).filter(|v| *v > 0).collect();
            let half = sizes.len() / 2;
            (!sizes.is_empty()).then(|| f64::from(*sizes.select_nth_unstable(half).1).log2())
        };
        let (little, big) = (middle(Endian::Little)?, middle(Endian::Big)?);
        // Less than a factor of four is no difference.
        match little - big {
            d if d <= -2.0 => found(Endian::Little, false),
            d if d >= 2.0 => found(Endian::Big, false),
            _ => None,
        }
    }

    fn width(self) -> usize {
        if self.double { 8 } else { 4 }
    }

    /// Hands every number in the bytes to `take`. Values that are not finite count as zero; their number is returned.
    fn decode(self, bytes: &[u8], mut take: impl FnMut(f64)) -> usize {
        if self.double {
            let mut lost = 0;
            for value in f64s(bytes, self.endian) {
                let value = value * self.scale;
                lost += usize::from(!value.is_finite());
                take(if value.is_finite() { value } else { 0.0 });
            }
            return lost;
        }
        i32s(bytes, self.endian).for_each(|value| take(f64::from(value) * self.scale));
        0
    }
}

/// What to say about numbers read by [`Numbers::from_values`].
const FOUND: &str = "how the numbers are stored was not saved with them; it was found from the values themselves, and their common factor is unknown, so the intensities cannot be compared with those of other spectra";
const UNDECIDED: &str = "how the numbers are stored was not saved with them, and the values do not tell";

fn lost_values(count: usize) -> String {
    format!("{count} values in the file are not numbers and were set to zero")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(iso_date(0).as_deref(), Some("1970-01-01T00:00:00Z"));
        assert_eq!(iso_date(1_218_658_833).as_deref(), Some("2008-08-13T20:20:33Z"));
        assert_eq!(iso_date(951_782_400).as_deref(), Some("2000-02-29T00:00:00Z"));
        assert_eq!(iso_date(i64::MAX), None);
    }

    #[test]
    fn absurd_exponents_are_ignored() {
        for exponent in [i64::from(i32::MIN), i64::MIN, 201, i64::MAX] {
            let numbers = Numbers::new(&Params::default(), "BYTORDA", "DTYPA", Some(exponent)).unwrap();
            assert!((numbers.scale - 1.0).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn processed_folders_are_split_at_any_depth() {
        assert_eq!(split_pdata("a/10/pdata/1"), Some(("a/10", "pdata/1")));
        assert_eq!(split_pdata("pdata/999"), Some(("", "pdata/999")));
        assert_eq!(split_pdata("a/10"), None);
        assert_eq!(split_pdata("1"), None);
        assert_eq!(split_pdata(""), None);
    }

    #[test]
    fn program_comments_end_before_the_settings() {
        let program =
            "# 1 \"C:/x/cosygpmfqf\"\n;cosygpmfqf\n;2D homonuclear shift correlation\n;$CLASS=HighRes\n;p1 : hmbc\n";
        assert_eq!(description(program), ";cosygpmfqf\n;2D homonuclear shift correlation");
    }
}
