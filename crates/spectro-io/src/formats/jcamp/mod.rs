//! JCAMP-DX 4.24 to 6.0: NMR spectra and FIDs in one and two dimensions, IR, UV/Vis and mass spectra, peak tables.
//!
//! A file holds one block or, in link blocks, many; each block with data is a find of its own. Blocks with structures and
//! assignments are passed over.
//!
//! What the reader takes care of:
//!
//! - All ordinate forms, with verification of the check values that differences carry (`table.rs`).
//! - The abscissa from `FIRSTX` and `LASTX`, compared with the abscissae at the beginning of each table line.
//! - The different zero points of frequency axes (`axis.rs`).
//! - The private parameters of Bruker files (`$OFFSET`, `$SF`, `$GRPDLY`, ...), which come once per dimension, the direct
//!   one first.
//! - FIDs that turn the other way (`$REVERSE`), as Magritek and Oxford Instruments write them (`rotation.rs`).
//! - Files with a decimal comma.
//!
//! The assignment of private parameters to dimensions and the anchoring of the axes follow ailsa (`readers/jcamp.py`,
//! MIT licence), the decoding of numbers nmrglue 0.12 (BSD-3-Clause).

mod axis;
mod record;
mod table;

use crate::bytes::{check_points, file_name, join, parent, text};
use crate::classify::{Clues, Indirect, Verdict, classify, nucleus, nucleus_at, proton_mhz};
use crate::data::{Axis, Block as Values, Dataset, Domain, Encoding2D, Unit, Vertical};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::formats::bruker;
use crate::formats::rotation::{Reverse, reverse};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use axis::{Grid, Quantity, Reference};
use record::{Block, normalised, parse_number, split_list};
use table::{Line, Table, TooMany};

const EXTENSIONS: [&str; 5] = ["dx", "jdx", "jcamp", "jcm", "jcampdx"];

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds = Vec::new();
    for entry in source.entries() {
        if !is_jcamp(source, &entry.path) {
            continue;
        }
        match source.read(&entry.path) {
            Ok(bytes) => finds.extend(describe_all(&entry.path, &text(&bytes))),
            Err(error) => finds.push(damaged(&entry.path, error)),
        }
    }
    finds
}

pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let content = text(&source.read(&find.path)?);
    let number = find.part.strip_prefix("block ").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1);
    let spectrum = &number
        .checked_sub(1)
        .and_then(|n| spectra(&find.path, &content).nth(n))
        .ok_or_else(|| no_spectrum(&find.path, &content))?;
    let decimal_comma = spectrum.block.has_decimal_comma();
    Reader { source, path: &find.path, spectrum, decimal_comma, remarks: Vec::new() }.read()
}

/// Decides by the beginning of the file. Parameter files and audit trails of Bruker have the same syntax but no spectrum.
fn is_jcamp(source: &dyn Source, path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    let has_extension = name.rsplit_once('.').is_some_and(|(_, e)| EXTENSIONS.contains(&e));
    // Files of a Bruker measurement are known, and there may be many of them.
    let beside = |name: &str| source.exists(&join(parent(path), name));
    if !has_extension && (beside("acqus") || beside("procs")) {
        return false;
    }
    let Ok(head) = source.head(path, 2048) else { return has_extension };
    let head = text(&head);
    if head.contains('\0') || !head.contains("##") {
        return false;
    }
    // The labels of link blocks count as well, so the lines are looked at one by one.
    let records = head.lines().filter_map(|line| line.trim_start().strip_prefix("##")?.split_once('='));
    let mut kinds = records.filter(|(label, _)| normalised(label) == "DATATYPE").map(|(_, kind)| normalised(kind));
    if has_extension {
        return kinds.next().is_none_or(|kind| !kind.starts_with("PARAMETER"));
    }
    head.trim_start().starts_with("##")
        && kinds.next().is_some_and(|kind| ["SPECTRUM", "FID", "PEAK", "LINK"].iter().any(|k| kind.contains(k)))
}

/// One block with data, and what kind of data.
struct Spectrum<'a> {
    block: Block<'a>,
    form: Form,
    technique: Technique,
    dimensions: u8,
    is_fid: bool,
    /// The file says infrared, its name or title Raman.
    renamed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `XYDATA`: ordinates at even distances.
    Ordinates,
    /// `XYPOINTS`, `PEAK TABLE`, and `XYDATA` of the form `(XY..XY)`: pairs of numbers.
    Points,
    /// `NTUPLES`: several tables, for real and imaginary part or for the rows of a matrix.
    Pages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Technique {
    Nmr,
    Infrared,
    Raman,
    UvVis,
    Mass,
    Other,
}

fn spectra<'a>(path: &str, content: &'a str) -> impl Iterator<Item = Spectrum<'a>> {
    let named = says_raman(file_name(path));
    record::blocks(content).into_iter().filter_map(Spectrum::new).map(move |mut spectrum| {
        let titled = || spectrum.block.text("TITLE").is_some_and(|title| says_raman(&title));
        if spectrum.technique == Technique::Infrared && (named || titled()) {
            spectrum.technique = Technique::Raman;
            spectrum.renamed = true;
        }
        spectrum
    })
}

/// Programs for infrared spectrometers with a Raman module export both as infrared spectra; the person who saved the file
/// knew better.
fn says_raman(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let mut words = name.split(|c: char| !c.is_ascii_alphanumeric());
    words.clone().any(|w| w == "raman") && !words.any(|w| matches!(w, "ir" | "ftir" | "infrared" | "atr"))
}

impl<'a> Spectrum<'a> {
    fn new(block: Block<'a>) -> Option<Self> {
        let form = if block.raw("NTUPLES").is_some() && block.raw("DATATABLE").is_some() {
            Form::Pages
        } else if block.first("XYDATA").is_some_and(|form| normalised(&form).starts_with("(XY..XY)")) {
            // Agilent ChemStation writes pairs under the label for ordinates.
            Form::Points
        } else if block.raw("XYDATA").is_some() {
            Form::Ordinates
        } else if block.raw("XYPOINTS").is_some() || block.raw("PEAKTABLE").is_some() {
            Form::Points
        } else {
            return None;
        };
        let kind = block.first("DATATYPE").or_else(|| block.first("NTUPLES")).unwrap_or_default().to_ascii_uppercase();
        let is_nmr = kind.contains("NMR") || block.raw(".OBSERVEFREQUENCY").is_some();
        let technique = match () {
            () if is_nmr => Technique::Nmr,
            () if kind.contains("RAMAN") => Technique::Raman,
            () if kind.contains("INFRARED") || kind.starts_with("IR ") || kind.contains("FTIR") => Technique::Infrared,
            () if kind.contains("UV") || kind.contains("ULTRAVIOLET") || kind.contains("VISIBLE") => Technique::UvVis,
            () if kind.contains("MASS") => Technique::Mass,
            () => Technique::Other,
        };
        let symbols = block.list("SYMBOL").iter().map(|s| normalised(s)).collect::<Vec<_>>();
        let stated = block.number("NUMDIM").filter(|n| (1.0..=9.0).contains(n));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let dimensions = match stated {
            Some(n) => n as u8,
            None if symbols.iter().any(|s| s == "F1" || s == "T1") => 2,
            None => 1,
        };
        let is_fid = kind.contains("FID");
        Some(Self { block, form, technique, dimensions, is_fid, renamed: false })
    }

    fn is_peak_list(&self) -> bool {
        self.form == Form::Points && ["XYPOINTS", "XYDATA"].iter().all(|label| self.block.raw(label).is_none())
    }

    fn nuclei(&self) -> (Option<String>, Option<String>) {
        let block = &self.block;
        let observed = block.first(".OBSERVENUCLEUS").or_else(|| block.first("$NUC1")).and_then(|n| nucleus(&n));
        if self.dimensions < 2 {
            return (observed, None);
        }
        // In the order of the symbols: indirect dimension first.
        let list = block.list(".NUCLEUS");
        let direct = list.get(1).and_then(|n| nucleus(n)).or(observed);
        let indirect = list.first().filter(|_| list.len() > 1).and_then(|n| nucleus(n));
        (direct, indirect.or_else(|| block.nth("$NUC1", 1).and_then(|n| nucleus(&n))))
    }

    /// Frequency of the transmitter in the direct dimension.
    fn carrier(&self) -> Option<f64> {
        let block = &self.block;
        [block.positive("$SFO1"), block.positive(".OBSERVEFREQUENCY"), block.positive("$BF1")]
            .into_iter()
            .flatten()
            .next()
    }

    fn magnet(&self) -> Option<f64> {
        proton_mhz(&self.nuclei().0?, self.carrier()?)
    }

    fn experiment(&self) -> Experiment {
        let block = &self.block;
        let mut experiment = Experiment::unknown();
        experiment.title = block.text("TITLE");
        experiment.instrument = block.first("SPECTROMETERDATASYSTEM");
        let date = block.first("LONGDATE").or_else(|| block.first("DATE"));
        experiment.date = match (date, block.first("LONGDATE"), block.first("TIME")) {
            (Some(date), None, Some(time)) => Some(format!("{date} {time}")),
            (date, ..) => date,
        };
        // `TEMPERATURE` is defined in degrees Celsius, the private parameter of Bruker is in kelvin.
        experiment.temperature_k =
            block.positive("$TE").or_else(|| block.number("TEMPERATURE").map(|celsius| celsius + 273.15));
        let kind = block.first("DATATYPE").unwrap_or_default();
        let by_type = |kind_of: ExperimentKind| (kind_of, format!("data type {kind}"));
        let (of, basis) = match self.technique {
            Technique::Nmr => {
                self.describe_nmr(&mut experiment);
                return experiment;
            }
            Technique::Infrared => by_type(ExperimentKind::Infrared),
            Technique::UvVis => by_type(ExperimentKind::UvVis),
            Technique::Mass => by_type(ExperimentKind::MassSpectrum),
            Technique::Raman if self.renamed => {
                (ExperimentKind::Raman, format!("name or title of the file, which itself says {kind}"))
            }
            Technique::Raman => by_type(ExperimentKind::Raman),
            Technique::Other => by_type(ExperimentKind::Unknown),
        };
        experiment.kind = of;
        experiment.basis = basis;
        experiment
    }

    fn sequence(&self) -> Option<String> {
        self.block.first(".PULSESEQUENCE").or_else(|| self.block.first("$PULPROG"))
    }

    fn verdict(&self) -> Verdict {
        let sequence = self.sequence();
        let (direct, indirect) = self.nuclei();
        let pulse = |n| self.block.raw("$P").and_then(|raw| bruker::array_element(raw, n)).filter(|p| *p > 0.0);
        classify(&Clues {
            sequence: sequence.as_deref().unwrap_or(""),
            description: "",
            direct: direct.as_deref(),
            indirect: indirect.as_deref(),
            dimensions: self.dimensions,
            dept_angle: pulse(0).zip(pulse(3)).map(|(p0, p3)| 90.0 * p0 / p3),
        })
    }

    fn describe_nmr(&self, experiment: &mut Experiment) {
        let block = &self.block;
        let sequence = self.sequence();
        let verdict = self.verdict();
        experiment.kind = verdict.kind;
        experiment.basis = verdict.basis;
        if self.is_peak_list() {
            experiment.basis = format!("list of peaks, not a spectrum; {}", experiment.basis);
        }
        experiment.edited = verdict.edited;
        experiment.non_uniform = self.dimensions > 1 && block.number("$FNTYPE") == Some(2.0);
        experiment.pulse_sequence = sequence;
        experiment.spectrometer_mhz = self.magnet();
        experiment.solvent = block.first(".SOLVENTNAME").or_else(|| block.first("$SOLVENT")).or_else(|| {
            // Magritek writes it into the description of the sample.
            block.first("SAMPLEDESCRIPTION")?.split_once("solvent=").map(|(_, s)| s.trim().to_owned())
        });
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let scans = block.positive(".AVERAGES").or_else(|| block.positive("$NS")).map(|n| n.min(4e9) as u32);
        experiment.scans = scans;
    }
}

fn describe_all(path: &str, content: &str) -> Vec<Find> {
    let spectra: Vec<_> = spectra(path, content).collect();
    if spectra.is_empty() {
        // A file of its own kind that holds only structures or assignments is no spectrum and no error.
        let other =
            record::blocks(content).iter().any(|b| b.raw("JCAMPCS").is_some() || b.raw("PEAKASSIGNMENTS").is_some());
        return if other { Vec::new() } else { vec![damaged(path, no_spectrum(path, content))] };
    }
    let single = spectra.len() == 1;
    // FID and spectrum of the same measurement in one file belong together.
    // Lists of peaks name no pulse sequence.
    let key = |s: &Spectrum| (s.block.text("TITLE"), s.dimensions, s.nuclei());
    let keys: Vec<_> = spectra.iter().map(|s| (key(s), s.block.first(".PULSESEQUENCE"))).collect();
    let same = |a: &Option<String>, b: &Option<String>| a.is_none() || b.is_none() || a == b;
    let mut finds = Vec::new();
    for (n, (spectrum, own)) in spectra.iter().zip(&keys).enumerate() {
        let first = keys.iter().position(|k| k.0 == own.0 && same(&k.1, &own.1)).unwrap_or(n);
        let problem = spectrum.obstacle(path);
        finds.push(Find {
            format: Format::JcampDx,
            path: path.to_owned(),
            part: if single { String::new() } else { format!("block {}", n + 1) },
            group: if single { path.to_owned() } else { format!("{path}#{}", first + 1) },
            domain: if spectrum.is_fid { Domain::Time } else { Domain::Frequency },
            dimensions: spectrum.dimensions,
            experiment: spectrum.experiment(),
            status: problem.map_or(FindStatus::Readable, |error| FindStatus::Damaged { error }),
        });
    }
    finds
}

fn damaged(path: &str, error: Error) -> Find {
    Find {
        format: Format::JcampDx,
        path: path.to_owned(),
        part: String::new(),
        group: path.to_owned(),
        domain: Domain::Frequency,
        dimensions: 1,
        experiment: Experiment::unknown(),
        status: FindStatus::Damaged { error },
    }
}

fn no_spectrum(path: &str, content: &str) -> Error {
    let kinds: Vec<String> = record::blocks(content).iter().filter_map(|b| b.first("DATATYPE")).take(3).collect();
    let kinds = if kinds.is_empty() { String::new() } else { format!(" (data type {})", kinds.join(", ")) };
    Error::malformed(path, format!("the file contains no spectrum{kinds}"))
}

impl Spectrum<'_> {
    /// Variants this reader does not support.
    fn obstacle(&self, path: &str) -> Option<Error> {
        if self.dimensions > 2 {
            return Some(Error::unsupported(
                path,
                "a spectrum with three or more dimensions; only one and two are supported",
            ));
        }
        if self.form == Form::Pages && self.technique != Technique::Nmr {
            return Some(Error::unsupported(
                path,
                "several spectra in one table (NTUPLES), as in chromatographic runs; only NMR data of this form can be read",
            ));
        }
        None
    }
}

struct Reader<'a> {
    source: &'a dyn Source,
    path: &'a str,
    spectrum: &'a Spectrum<'a>,
    decimal_comma: bool,
    remarks: Vec<String>,
}

/// One table of an `NTUPLES` block.
struct Page<'a> {
    /// Value of the indirect dimension (`F1=3638.6`), or the number of the page.
    position: Option<f64>,
    table: &'a str,
    imaginary: bool,
    /// Factor for the ordinates if the page has its own.
    factor: Option<f64>,
}

impl<'a> Reader<'a> {
    fn read(mut self) -> Result<Dataset> {
        if let Some(error) = self.spectrum.obstacle(self.path) {
            return Err(error);
        }
        let mut data = match (self.spectrum.form, self.spectrum.dimensions) {
            (Form::Ordinates, _) => self.evenly_spaced()?,
            (Form::Points, _) => self.pairs()?,
            (Form::Pages, 1) => self.one_dimension()?,
            (Form::Pages, _) => self.two_dimensions()?,
        };
        self.describe_ordinate(&mut data);
        if self.spectrum.is_fid {
            // One entry per dimension like all parameters of Bruker, the direct one first.
            let is_yes = |n| self.block().nth("$REVERSE", n).is_some_and(|value| value.eq_ignore_ascii_case("yes"));
            let wanted = Reverse { direct: is_yes(0), indirect: is_yes(1) };
            self.remarks.extend(reverse(&mut data.block, &data.axes, wanted).map(str::to_owned));
        }
        data.remarks = self.remarks;
        Ok(data)
    }

    fn block(&self) -> &'a Block<'a> {
        &self.spectrum.block
    }

    fn limit(&self) -> usize {
        self.source.limits().points
    }

    fn too_large(&self) -> Error {
        Error::new(
            ErrorKind::TooLarge,
            self.path,
            format!("the file claims more than the {} points this program reads; it is probably damaged", self.limit()),
        )
    }

    fn missing(&self, what: &str) -> Error {
        Error::malformed(self.path, format!("the file does not state {what}"))
    }

    fn decode(&mut self, record: &str) -> Result<Table> {
        let table = table::ordinates(record, self.limit(), self.decimal_comma).map_err(|TooMany| self.too_large())?;
        if table.values.is_empty() {
            return Err(Error::new(ErrorKind::Truncated, self.path, "the data table is empty"));
        }
        Ok(table)
    }

    /// Remarks on what went wrong inside a table, or the sum over many.
    fn judge(&mut self, checks: usize, failed: usize, missing: usize, unreadable: usize) {
        if failed > 0 {
            self.remarks.push(format!(
                "{failed} of {checks} check values in the file do not match the data: the file was altered or damaged, and intensities may be wrong"
            ));
        }
        if missing > 0 {
            let what = if missing == 1 {
                "point is marked as missing and was"
            } else {
                "points are marked as missing and were"
            };
            self.remarks.push(format!("{missing} {what} set to zero"));
        }
        if unreadable > 0 {
            self.remarks
                .push(format!("characters or numbers in the data table not readable and skipped: {unreadable}"));
        }
    }

    /// Vertical unit of spectra where it is not self-evident.
    fn describe_ordinate(&mut self, data: &mut Dataset) {
        if matches!(
            self.spectrum.technique,
            Technique::Infrared | Technique::Raman | Technique::UvVis | Technique::Other
        ) && let Some(unit) = self.block().first("YUNITS")
        {
            self.remarks.push(format!("vertical axis: {}", unit.to_ascii_lowercase()));
            data.vertical = Some(Vertical::new(&unit));
        }
        let unit = self.block().first("XUNITS").unwrap_or_default();
        if data.axes.last().is_some_and(|a| a.unit == Unit::Nanometre)
            && let Some((_, factor)) = axis::quantity(&unit)
            && factor != 1.0
        {
            self.remarks.push(format!("horizontal axis converted from {} to nanometres", unit.to_ascii_lowercase()));
        }
    }

    /// `XYDATA` in the form `(X++(Y..Y))`.
    fn evenly_spaced(&mut self) -> Result<Dataset> {
        let block = self.block();
        let record = block.raw("XYDATA").unwrap_or("");
        if normalised(record.trim_start().split(['\n', '\r']).next().unwrap_or("")).starts_with("(XY..XY") {
            return self.points_of("XYDATA");
        }
        let table = self.decode(record)?;
        self.judge(table.checks, table.failed_checks, table.missing, table.unreadable);
        let mut values = table.values;
        let stated = block.number("NPOINTS").and_then(whole);
        let stated = self.fit(&mut values, stated);
        let x_factor = block.number("XFACTOR").filter(|f| *f != 0.0).unwrap_or(1.0);
        let grid = self.grid(
            values.len(),
            stated,
            (block.number("FIRSTX"), block.number("LASTX"), block.number("DELTAX")),
            x_factor,
            &table.lines,
        )?;
        let factor = block.number("YFACTOR").filter(|f| *f != 0.0).unwrap_or(1.0);
        values.iter_mut().for_each(|v| *v *= factor);
        let axis = self.axis(grid, block.first("XUNITS"), stated.unwrap_or(values.len()), false)?;
        Ok(Dataset::new(vec![axis], Values::real(values), self.spectrum.experiment()))
    }

    /// Compares the number of values with the one stated, which is returned if it makes sense.
    fn fit(&mut self, values: &mut Vec<f64>, stated: Option<usize>) -> Option<usize> {
        let stated = stated.filter(|n| *n > 0)?;
        if values.len() < stated {
            self.remarks
                .push(format!("the data table ends after {} of {stated} points: the file is incomplete", values.len()));
        } else if values.len() > stated {
            self.remarks.push(format!(
                "the data table holds {} points, {stated} are stated; the rest was left out",
                values.len()
            ));
            values.truncate(stated);
        }
        Some(stated)
    }

    /// The abscissa. The header states it in up to three ways, and each table line repeats it; the first statement that
    /// agrees with the lines counts.
    #[allow(clippy::cast_precision_loss)]
    fn grid(
        &mut self,
        size: usize,
        stated: Option<usize>,
        (first, last, delta): (Option<f64>, Option<f64>, Option<f64>),
        factor: f64,
        lines: &[Line],
    ) -> Result<Grid> {
        let intervals = stated.unwrap_or(size).saturating_sub(1).max(1) as f64;
        let mut candidates = Vec::new();
        if let (Some(first), Some(last)) = (first, last)
            && first != last
        {
            candidates.push(Grid { size, first, step: (last - first) / intervals });
        }
        if let (Some(first), Some(delta)) = (first, delta.filter(|d| *d != 0.0)) {
            candidates.push(Grid { size, first, step: delta });
        }
        if let (Some(first), Some(last)) = (first, last)
            && first != last
        {
            candidates.push(Grid { size, first: last, step: (first - last) / intervals });
        }
        let ends = lines.first().zip(lines.last()).filter(|(a, b)| b.index > a.index);
        // Oxford Instruments states a factor of 0.1 for a table that needs none. It would make the spectrum ten times as wide.
        let header = candidates.first().copied().filter(|_| first.is_some() && last.is_some() && factor != 1.0);
        let fits_header = |factor: f64| {
            header.zip(ends).is_some_and(|(grid, (a, b))| {
                let near = (0.01 * (grid.last() - grid.first).abs()).max(2.0 * grid.step.abs());
                [a, b].iter().all(|l| (l.x * factor - grid.at(l.index as f64)).abs() <= near)
            })
        };
        let needless = fits_header(1.0) && !fits_header(factor);
        if needless {
            self.remarks.push(format!(
                "the factor stated for the horizontal axis ({factor}) fits neither the header nor the table and was left out"
            ));
        }
        let factor = if needless { 1.0 } else { factor };
        // From the lines themselves, as a last resort.
        if let Some((a, b)) = ends {
            let step = (b.x - a.x) * factor / (b.index - a.index) as f64;
            candidates.push(Grid { size, first: a.x * factor - a.index as f64 * step, step });
        }
        candidates.retain(|g| g.first.is_finite() && g.step.is_finite() && g.step != 0.0 && g.last().is_finite());

        // Delta counts the lines from the right edge of the spectrum while the header gives frequencies.
        let from_edge = |grid: &Grid| {
            let low = grid.first.min(grid.first + intervals * grid.step);
            let relative = ends.is_some_and(|(a, b)| {
                [a, b].iter().all(|l| (l.x * factor + low - grid.at(l.index as f64)).abs() <= 2.0 * grid.step.abs())
            });
            if relative { low } else { 0.0 }
        };
        let distance =
            |grid: &Grid, line: &Line| (line.x * factor + from_edge(grid) - grid.at(line.index as f64)).abs();
        let off = |grid: &Grid| {
            let tolerance = |line: &Line| 1.5 * grid.step.abs() + 0.6 * (line.resolution * factor).abs();
            lines.iter().filter(|line| distance(grid, line) > tolerance(line)).count()
        };
        let agrees = |grid: &Grid| {
            let ends_fit = |(a, b)| distance(grid, a).max(distance(grid, b)) <= 2.0 * grid.step.abs();
            off(grid) * 2 < lines.len() || ends.is_none_or(ends_fit)
        };
        let chosen = candidates.iter().position(agrees).unwrap_or(0);
        let Some(grid) = candidates.get(chosen).copied() else {
            return Err(self.missing("the horizontal axis (FIRSTX, LASTX)"));
        };
        // Rounding alone is no contradiction.
        let alike = |stated: &Grid| {
            (stated.step / grid.step - 1.0).abs() < 1e-3 && (stated.first - grid.first).abs() <= 2.0 * grid.step.abs()
        };
        if chosen > 0 && first.is_some() && last.is_some() && !candidates.first().is_some_and(alike) {
            self.remarks.push(
                "the horizontal axis in the header contradicts the data table; the one in the table was used"
                    .to_owned(),
            );
        }
        // Rounded positions drift away from the header over a long table. That is no gap as long as they are even themselves.
        let even = ends.is_some_and(|(a, b)| {
            let step = (b.x - a.x) * factor / (b.index - a.index) as f64;
            let own = Grid { size, first: a.x * factor - a.index as f64 * step, step };
            (step / grid.step - 1.0).abs() < 1e-3
                && lines.iter().all(|l| (l.x * factor - own.at(l.index as f64)).abs() <= step.abs())
        });
        let off = if even { 0 } else { off(&grid) };
        if off > 0 {
            self.remarks.push(format!(
                "{off} of {} table lines not beginning where they should: lines are missing or were altered, and positions may be shifted",
                lines.len()
            ));
        }
        Ok(grid)
    }

    /// Turns the abscissa into an axis of the direct dimension. `total` is the stated number of points.
    fn axis(&mut self, grid: Grid, unit: Option<String>, total: usize, complex: bool) -> Result<Axis> {
        let quantity = unit.as_deref().and_then(axis::quantity);
        let nmr = self.spectrum.technique == Technique::Nmr;
        let Some((quantity, factor)) = quantity.or_else(|| {
            let guess = match (nmr, self.spectrum.is_fid) {
                (true, true) => Quantity::Time,
                (true, false) => Quantity::Hertz,
                _ => return None,
            };
            Some((guess, 1.0))
        }) else {
            let unit = unit.unwrap_or_else(|| "not stated".to_owned());
            self.remarks.push(format!("unit of the horizontal axis: {unit}; the numbers are shown as they are"));
            return Ok(Axis::new(grid.size, Domain::Frequency, Unit::Points, grid.first, grid.step));
        };
        let grid = Grid { first: grid.first * factor, step: grid.step * factor, ..grid };
        let carrier = self.spectrum.carrier();
        let reference = Reference::new(self.block(), 0, carrier);
        let mut axis = match quantity {
            Quantity::Time => {
                if grid.step <= 0.0 {
                    return Err(Error::malformed(self.path, "the time axis runs backwards"));
                }
                let by_carrier = reference.sf.zip(carrier).is_some_and(|(sf, carrier)| (sf - carrier).abs() > 1e-9);
                if nmr && reference.anonymous && !by_carrier {
                    self.remarks.push(
                        "the file states where a known shift lies, but names no standard; compare with the solvent and set the reference if it does not fit"
                            .to_owned(),
                    );
                }
                let mut axis = Axis::new(grid.size, Domain::Time, Unit::Seconds, grid.first, grid.step);
                if nmr && complex {
                    let width = 1.0 / grid.step;
                    axis.width_hz = Some(width);
                    (axis.reference_mhz, axis.centre_ppm) = axis::centre_of_fid(total, width, &reference);
                    axis.group_delay = self.group_delay();
                } else if nmr {
                    // Without imaginary part the file has to say that two detectors were read in turn; it is not guessed.
                    let mode = normalised(&self.block().first(".ACQUISITIONMODE").unwrap_or_default());
                    let sequential = mode.starts_with("SEQUENTIAL");
                    axis.encoding = Some(if sequential { Encoding2D::Qsec } else { Encoding2D::Qf });
                    // Points of both channels at once are one over the width apart, single ones half of that.
                    let width = if mode.starts_with("SIMULTANEOUS") { 1.0 } else { 0.5 } / grid.step;
                    axis.width_hz = Some(width);
                    (axis.reference_mhz, axis.centre_ppm) = axis::centre_of_fid(total, width, &reference);
                    if !sequential {
                        self.remarks.push(
                            "the file holds only the real part of the signal; the two sides of the centre cannot be told apart, and an own transform is not possible"
                                .to_owned(),
                        );
                    }
                }
                axis
            }
            Quantity::Hertz if nmr => {
                // The zero is where the complete spectrum has it, also in a file that ends early.
                let edges = (grid.first, Grid { size: total, ..grid }.last());
                axis::shift_axis(grid, edges, &reference, &mut self.remarks)
            }
            Quantity::Hertz => Axis::new(grid.size, Domain::Frequency, Unit::Hertz, grid.first, grid.step),
            Quantity::Ppm => {
                let mut axis = Axis::new(grid.size, Domain::Frequency, Unit::Ppm, grid.first, grid.step);
                #[allow(clippy::cast_precision_loss)]
                let size = grid.size as f64;
                let centre = axis.value(size / 2.0);
                axis.centre_ppm = Some(centre);
                axis.reference_mhz = reference.for_centre(centre);
                axis.width_hz = axis.reference_mhz.map(|sf| (grid.step * size * sf).abs());
                axis
            }
            Quantity::Other(unit) => Axis::new(grid.size, Domain::Frequency, unit, grid.first, grid.step),
        };
        if nmr {
            axis.nucleus = self.spectrum.nuclei().0;
        }
        Ok(axis)
    }

    fn group_delay(&self) -> Option<f64> {
        let block = self.block();
        bruker::group_delay(block.number("$GRPDLY"), block.number("$DSPFVS"), block.number("$DECIM"))
    }

    fn pairs(&mut self) -> Result<Dataset> {
        let there = |label: &&str| self.block().raw(label).is_some();
        self.points_of(["XYPOINTS", "XYDATA"].into_iter().find(there).unwrap_or("PEAKTABLE"))
    }

    /// Pairs of numbers. Evenly spaced ones become an ordinary spectrum; otherwise the positions are kept.
    #[allow(clippy::cast_precision_loss)]
    fn points_of(&mut self, label: &str) -> Result<Dataset> {
        let block = self.block();
        let (points, incomplete) = table::points(block.raw(label).unwrap_or(""), self.limit(), self.decimal_comma)
            .map_err(|TooMany| self.too_large())?;
        if points.is_empty() {
            return Err(Error::new(ErrorKind::Truncated, self.path, "the data table is empty"));
        }
        if incomplete > 0 {
            self.remarks.push(format!("lines of the data table without complete groups of numbers: {incomplete}"));
        }
        if let Some(stated) = block.number("NPOINTS").and_then(whole).filter(|n| *n != points.len()) {
            self.remarks.push(format!("the data table holds {} points, {stated} are stated", points.len()));
        }
        let factor = |label: &str| block.number(label).filter(|f| *f != 0.0).unwrap_or(1.0);
        let (x_factor, y_factor) = (factor("XFACTOR"), factor("YFACTOR"));
        let x: Vec<f64> = points.iter().map(|(x, _)| x * x_factor).collect();
        let y: Vec<f64> = points.iter().map(|(_, y)| y * y_factor).collect();
        let (first, last) = (x.first().copied().unwrap_or(0.0), x.last().copied().unwrap_or(0.0));
        let step = (last - first) / (x.len().saturating_sub(1).max(1)) as f64;
        // Shifts are often written with few digits, and what works on NMR spectra needs even distances. Other spectra were drawn
        // point by point or read from a printed curve: each keeps its place.
        let tolerance = if self.spectrum.technique == Technique::Nmr { 0.5 } else { 0.01 };
        let even = label != "PEAKTABLE"
            && x.len() > 2
            && step != 0.0
            && x.iter().enumerate().all(|(i, x)| (x - first - i as f64 * step).abs() <= tolerance * step.abs());
        let step = if step == 0.0 || !step.is_finite() { -1.0 } else { step };
        let grid = Grid { size: x.len(), first, step };
        let axis = self.axis(grid, block.first("XUNITS"), x.len(), false)?;
        let positions: Vec<f64> = if even {
            Vec::new()
        } else {
            // The axis may have changed the unit, and with it the scale.
            x.iter().map(|x| axis.first + (x - first) / step * axis.step).collect()
        };
        let mut data = Dataset::new(vec![axis], Values::real(y), self.spectrum.experiment());
        if !even {
            data.x = Some(positions);
        }
        Ok(data)
    }

    /// The tables of an `NTUPLES` block in the order of the file.
    fn pages(&self) -> Vec<Page<'a>> {
        let mut pages = Vec::new();
        let mut position = None;
        let mut factor = None;
        for (label, value) in self.block().records() {
            match label {
                "PAGE" => {
                    let line = value.split(['\n', '\r']).next().unwrap_or("");
                    let number = line.split_once('=').map_or(line, |(_, n)| n);
                    position = number.split_whitespace().next().and_then(parse_number);
                    factor = None;
                }
                // The first one belongs to the whole block and comes before any page.
                "FACTOR" if position.is_some() => {
                    factor =
                        split_list(value.split(['\n', '\r']).next().unwrap_or("")).last().and_then(|f| parse_number(f));
                }
                "DATATABLE" => {
                    let form = normalised(value.split(['\n', '\r']).next().unwrap_or(""));
                    pages.push(Page { position, table: value, imaginary: form.contains("(I..I)"), factor });
                }
                _ => {}
            }
        }
        pages
    }

    /// Entry of a list in the header of the block that belongs to one of the given symbols.
    fn entry(&self, label: &str, symbols: &[&str]) -> Option<String> {
        let names = self.block().list("SYMBOL");
        let at = names.iter().position(|name| symbols.contains(&normalised(name).as_str()))?;
        self.block().list(label).get(at).filter(|e| !e.is_empty()).cloned()
    }

    fn entry_number(&self, label: &str, symbols: &[&str]) -> Option<f64> {
        self.entry(label, symbols).and_then(|e| parse_number(&e))
    }

    fn ordinate_factor(&self, page: &Page) -> f64 {
        let symbols: &[&str] = if page.imaginary { &["I"] } else { &["R", "Y"] };
        page.factor.or_else(|| self.entry_number("FACTOR", symbols)).filter(|f| *f != 0.0).unwrap_or(1.0)
    }

    /// Real and imaginary part on two pages.
    fn one_dimension(&mut self) -> Result<Dataset> {
        let pages = self.pages();
        let real = pages.iter().find(|p| !p.imaginary).ok_or_else(|| self.missing("a table with real values"))?;
        let table = self.decode(real.table)?;
        self.judge(table.checks, table.failed_checks, table.missing, table.unreadable);
        let mut re = table.values;
        let stated = self.fit(&mut re, self.entry_number("VARDIM", &["R", "Y"]).and_then(whole));
        let factor = self.ordinate_factor(real);
        re.iter_mut().for_each(|v| *v *= factor);

        let mut im = None;
        if let Some(page) = pages.iter().find(|p| p.imaginary) {
            let table = self.decode(page.table)?;
            self.judge(table.checks, table.failed_checks, table.missing, table.unreadable);
            let mut values = table.values;
            let factor = self.ordinate_factor(page);
            values.iter_mut().for_each(|v| *v *= factor);
            if values.len() == re.len() {
                im = Some(values);
            } else if self.spectrum.is_fid {
                let size = values.len().min(re.len());
                self.remarks
                    .push(format!("real and imaginary part have different lengths; the first {size} points were used"));
                values.truncate(size);
                re.truncate(size);
                im = Some(values);
            } else {
                self.remarks.push("the imaginary part is incomplete and was left out".to_owned());
            }
        }

        let symbols = ["X", "T", "F", "T2", "F2"];
        let grid = self.grid(
            re.len(),
            stated,
            (self.entry_number("FIRST", &symbols), self.entry_number("LAST", &symbols), None),
            self.entry_number("FACTOR", &symbols).unwrap_or(1.0),
            &table.lines,
        )?;
        let axis = self.axis(grid, self.entry("UNITS", &symbols), stated.unwrap_or(re.len()), im.is_some())?;
        Ok(Dataset::new(vec![axis], Values { re, im }, self.spectrum.experiment()))
    }

    /// One page for each row, or two if it has an imaginary part.
    fn two_dimensions(&mut self) -> Result<Dataset> {
        let pages = self.pages();
        let direct = ["F2", "T2"];
        let indirect = ["F1", "T1"];
        let stated = self.entry_number("VARDIM", &direct).and_then(whole);
        let rows_real = pages.iter().filter(|p| !p.imaginary).count();
        let has_imaginary = pages.iter().any(|p| p.imaginary);
        let mut columns = stated;
        let (mut re, mut im) = (Vec::new(), Vec::new());
        let (mut checks, mut failed, mut missing, mut unreadable, mut uneven) = (0, 0, 0, 0, 0);
        let mut lines = Vec::new();
        for page in &pages {
            let table = self.decode(page.table)?;
            let mut values = table.values;
            let width = *columns.get_or_insert(values.len());
            check_points(self.source, self.path, &[rows_real, width])?;
            checks += table.checks;
            failed += table.failed_checks;
            missing += table.missing;
            unreadable += table.unreadable;
            uneven += usize::from(values.len() != width);
            values.resize(width, 0.0);
            let factor = self.ordinate_factor(page);
            let target = if page.imaginary { &mut im } else { &mut re };
            target.extend(values.into_iter().map(|v| v * factor));
            if lines.is_empty() {
                lines = table.lines;
            }
        }
        self.judge(checks, failed, missing, unreadable);
        if uneven > 0 {
            self.remarks
                .push(format!("rows with fewer or more points than stated, filled up with zeros or cut: {uneven}"));
        }
        let columns = columns.unwrap_or(0);
        let rows = re.len().checked_div(columns).unwrap_or(0);
        check_points(self.source, self.path, &[rows, columns])?;
        if let Some(expected) = self.entry_number("VARDIM", &indirect).and_then(whole).filter(|n| *n != rows) {
            self.remarks.push(format!("{rows} of {expected} rows are in the file"));
        }
        let im = if !has_imaginary {
            None
        } else if im.len() == re.len() {
            Some(im)
        } else {
            self.remarks.push("the imaginary part is incomplete and was left out".to_owned());
            None
        };

        let grid = self.grid(
            columns,
            stated,
            (self.entry_number("FIRST", &direct), self.entry_number("LAST", &direct), None),
            self.entry_number("FACTOR", &direct).unwrap_or(1.0),
            &lines,
        )?;
        let axis = self.axis(grid, self.entry("UNITS", &direct), columns, im.is_some())?;
        let positions: Vec<f64> = pages.iter().filter(|p| !p.imaginary).filter_map(|p| p.position).collect();
        let unit = self.entry("UNITS", &indirect);
        let other = if self.is_series(&positions, unit.as_deref()) {
            self.series_axis(rows, &positions, unit.as_deref())
        } else {
            self.indirect_axis(rows, &positions, unit)?
        };
        Ok(Dataset::new(vec![other, axis], Values { re, im }, self.spectrum.experiment()))
    }

    /// Whether the rows are single spectra after different delays or with different gradients: the sequence says so, or it says
    /// nothing and the delays do not grow evenly, which no transform can use.
    fn is_series(&self, positions: &[f64], unit: Option<&str>) -> bool {
        let verdict = self.spectrum.verdict();
        if verdict.indirect == Indirect::Series {
            return true;
        }
        let is_time = matches!(unit.and_then(axis::quantity), Some((Quantity::Time, _)));
        let (Some(first), Some(last)) = (positions.first(), positions.last()) else { return false };
        #[allow(clippy::cast_precision_loss)]
        let step = (last - first) / positions.len().saturating_sub(1).max(1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let even = |(i, p): (usize, &f64)| (p - (first + i as f64 * step)).abs() <= 0.25 * step.abs();
        is_time
            && verdict.kind == ExperimentKind::Other2d
            && !self.spectrum.experiment().non_uniform
            && !positions.iter().enumerate().all(even)
    }

    fn series_axis(&mut self, rows: usize, positions: &[f64], unit: Option<&str>) -> Axis {
        let least = positions.iter().copied().fold(f64::INFINITY, f64::min);
        let most = positions.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        self.remarks.push(match unit.and_then(axis::quantity) {
            Some((Quantity::Time, factor)) if positions.len() == rows && least < most => {
                let (least, most) = (least * factor, most * factor);
                format!("a series of {rows} one-dimensional spectra with delays from {least} to {most} s")
            }
            _ => format!("a series of {rows} one-dimensional spectra"),
        });
        Axis::rows(rows)
    }

    #[allow(clippy::cast_precision_loss)]
    fn indirect_axis(&mut self, rows: usize, positions: &[f64], unit: Option<String>) -> Result<Axis> {
        let symbols = ["F1", "T1"];
        let (first, last) = (self.entry_number("FIRST", &symbols), self.entry_number("LAST", &symbols));
        let ends = positions.first().zip(positions.last()).filter(|(a, b)| a != b && positions.len() == rows);
        let complete = self.entry_number("VARDIM", &symbols).and_then(whole).filter(|n| *n > 1);
        // The header is right where it contradicts the pages: some versions of MestReNova label the rows of
        // phase-sensitive spectra with twice the distance. (Seen in data of three laboratories; the carbon spectra of the
        // same samples decide.) The pages say where the rows lie only in a file cut down to a part of them.
        let grid = match (first.zip(last).filter(|(a, b)| a != b), complete, ends) {
            (Some((a, b)), Some(n), ends) => {
                let step = (b - a) / (n - 1) as f64;
                let by_pages = ends.map_or(step, |(a, b)| (b - a) / (rows - 1).max(1) as f64);
                if (by_pages / step - 1.0).abs() > 0.01 {
                    self.remarks.push(
                        "the positions written at the rows contradict the header of the file; those of the header were used".to_owned(),
                    );
                }
                let start = ends.filter(|_| rows != n).map_or(a, |(first_row, _)| *first_row);
                Grid { size: rows, first: start, step }
            }
            (_, _, Some((a, b))) => Grid { size: rows, first: *a, step: (b - a) / (rows - 1).max(1) as f64 },
            (Some((a, b)), None, None) => Grid { size: rows, first: a, step: (b - a) / (rows - 1).max(1) as f64 },
            _ => {
                self.remarks.push("the axis of the indirect dimension is not stated; it counts rows".to_owned());
                let domain = if self.spectrum.is_fid { Domain::Time } else { Domain::Frequency };
                return Ok(Axis::new(rows, domain, Unit::Points, 0.0, 1.0));
            }
        };
        let (_, nucleus) = self.spectrum.nuclei();
        let carrier = self.block().nth_number("$SFO1", 1).filter(|f| *f > 0.0);
        let mut reference = Reference::new(self.block(), 1, carrier);
        if reference.sf.is_none() && carrier.is_none() {
            // Mestrelab does not state this frequency. On the unified scale it follows from that of protons at 0 ppm, and
            // that of the direct dimension is close enough to it.
            let magnet = self.spectrum.magnet();
            reference.sf =
                magnet.zip(nucleus.as_deref().and_then(|n| proton_mhz(n, 1.0))).map(|(m, per_mhz)| m / per_mhz);
        }
        let quantity = unit.as_deref().and_then(axis::quantity);
        let mut axis = match quantity {
            Some((Quantity::Time, factor)) => {
                return self.indirect_time_axis(
                    Grid { first: 0.0, step: grid.step * factor, ..grid },
                    carrier,
                    &reference,
                    nucleus,
                );
            }
            Some((Quantity::Ppm, _)) => {
                let mut axis = Axis::new(rows, Domain::Frequency, Unit::Ppm, grid.first, grid.step);
                let centre = axis.value(rows as f64 / 2.0);
                axis.centre_ppm = Some(centre);
                axis.reference_mhz = reference.for_centre(centre);
                axis
            }
            Some((Quantity::Hertz, factor)) => {
                let grid = Grid { first: grid.first * factor, step: grid.step * factor, ..grid };
                let edges = (first.unwrap_or(grid.first), last.unwrap_or_else(|| grid.last()));
                axis::shift_axis(grid, edges, &reference, &mut self.remarks)
            }
            _ => Axis::new(rows, Domain::Frequency, Unit::Points, grid.first, grid.step),
        };
        axis.nucleus = nucleus.or_else(|| nucleus_at(carrier?, self.spectrum.magnet()?).map(str::to_owned));
        Ok(axis)
    }

    fn indirect_time_axis(
        &mut self,
        grid: Grid,
        carrier: Option<f64>,
        reference: &Reference,
        nucleus: Option<String>,
    ) -> Result<Axis> {
        let block = self.block();
        let encoding = self.encoding();
        // The width in Hz is not reliable, see the reader for Bruker folders.
        let by_ppm = block.nth_number("$SW", 1).zip(carrier).map(|(ppm, mhz)| ppm * mhz);
        let width = by_ppm.or_else(|| block.nth_number("$SWH", 1)).filter(|w| *w > 0.0);
        let single = matches!(encoding, None | Some(Encoding2D::Qf));
        let step = width.map_or(grid.step, |w| if single { 1.0 / w } else { 0.5 / w });
        if !step.is_finite() || step <= 0.0 {
            return Err(Error::malformed(self.path, "the time axis of the indirect dimension runs backwards"));
        }
        let mut axis = Axis::new(grid.size, Domain::Time, Unit::Seconds, 0.0, step);
        axis.encoding = encoding;
        axis.nucleus = nucleus;
        axis.width_hz = Some(if single { 1.0 / step } else { 0.5 / step });
        axis.reference_mhz = reference.sf;
        axis.centre_ppm = carrier.zip(reference.sf).map(|(c, sf)| (c - sf) / sf * 1e6);
        if self.spectrum.experiment().non_uniform {
            self.remarks.push("non-uniform sampling: JCAMP-DX does not carry the list of recorded increments, so the raw data cannot be transformed".to_owned());
        }
        Ok(axis)
    }

    fn encoding(&mut self) -> Option<Encoding2D> {
        let by_number = self.block().nth_number("$FNMODE", 1).and_then(bruker::encoding);
        let scheme = normalised(&self.block().first(".ACQUISITIONSCHEME").unwrap_or_default());
        let by_name = match scheme.as_str() {
            "NOTPHASESENSITIVE" | "QF" => Some(Encoding2D::Qf),
            "TPPI" => Some(Encoding2D::Tppi),
            "STATES" => Some(Encoding2D::States),
            "STATESTPPI" => Some(Encoding2D::StatesTppi),
            "ECHOANTIECHO" => Some(Encoding2D::EchoAntiecho),
            _ => None,
        };
        let found = by_number.or(by_name);
        if found.is_none() {
            self.remarks.push(
                "how the indirect dimension was recorded is not stated; an own transform needs this information"
                    .to_owned(),
            );
        }
        found
    }
}

/// A number of points.
fn whole(value: f64) -> Option<usize> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    ((1.0..=1e12).contains(&value) && value.fract() == 0.0).then_some(value as usize)
}
