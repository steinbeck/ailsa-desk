//! Spectra processed by the vendor's software: `1r`, `1i`, `2rr`, `2ir`.

use super::{FOUND, Measurement, Numbers, UNDECIDED, locate, lost_values, parameters};
use crate::bytes::{check_points, join};
use crate::classify::{Indirect, nucleus};
use crate::data::{Axis, Block, Dataset, Domain, Unit};
use crate::error::{Error, Result};
use crate::experiment::Experiment;
use crate::formats::bruker::params::Params;

/// Everything about the spectrum except the numbers themselves, checked against the size of the file.
pub struct Plan<'a> {
    measurement: &'a Measurement<'a>,
    real: String,
    imaginary: Option<String>,
    numbers: Numbers,
    /// Rows and columns; one row for a one-dimensional spectrum.
    shape: [usize; 2],
    /// The file stores a two-dimensional spectrum tile by tile, each of this many rows and columns.
    tile: [usize; 2],
    axes: Vec<Axis>,
    experiment: Experiment,
    remarks: Vec<String>,
}

/// Number of dimensions of the spectrum in a folder. A folder used for both kinds holds a file of each; the one that fits
/// the measurement counts.
pub fn dimensions(m: &Measurement, part: &str) -> Option<u8> {
    let folder = join(&m.folder, part);
    let there: Vec<u8> = [(1, "1r"), (2, "2rr"), (3, "3rrr")]
        .into_iter()
        .filter(|(_, name)| locate(m.source, &folder, name).is_some())
        .map(|(n, _)| n)
        .collect();
    there.iter().copied().find(|n| *n == m.dimensions()).or_else(|| there.first().copied())
}

/// What to say about an axis if the parameters saved with the spectrum are missing: derived from the measurement, or taken from
/// the editor because there is nothing else.
type Unsaved = [&'static str; 2];
const DIRECT: Unsaved = [DERIVED, EDITOR];
const INDIRECT: Unsaved = [DERIVED2, EDITOR2];
const DERIVED2: &str = "the parameters saved for the indirect dimension (proc2s) are missing; its axis was derived from the frequency of the transmitter and may be shifted; compare with known signals";
const EDITOR2: &str = "the parameters saved for the indirect dimension (proc2s) are missing; its axis comes from the settings of the editor (proc2), which may belong to another spectrum; compare with known signals";
const DERIVED: &str = "the parameters saved with the spectrum (procs) are missing; the axis was derived from the frequency of the transmitter and may be shifted; compare with the solvent";
const EDITOR: &str = "the parameters saved with the spectrum (procs) are missing; the axis comes from the settings of the editor (proc), which may belong to another spectrum; compare with the solvent";

impl<'a> Plan<'a> {
    pub fn new(measurement: &'a Measurement<'a>, part: &str) -> Result<Self> {
        let m = measurement;
        let folder = join(&m.folder, part);
        let dimensions = dimensions(m, part)
            .ok_or_else(|| m.malformed(part, "the folder holds no processed spectrum (1r or 2rr)"))?;
        if dimensions > 2 {
            return Err(Error::unsupported(folder, "a spectrum with three dimensions; only one and two are supported"));
        }
        let mut remarks = Vec::new();
        let (procs, unsaved) = parameters(m.source, &folder, ["procs", "proc"]);
        if procs.is_empty() {
            return Err(m.malformed(
                &join(part, "procs"),
                "the processing parameters are missing; without them the spectrum cannot be read",
            ));
        }
        if m.acqus.is_empty() {
            remarks.push(
                "the parameters of the measurement (acqus) are not there; solvent, pulse sequence and kind of experiment are unknown. Open the folder of the whole measurement if you have it"
                    .to_owned(),
            );
        }
        let (proc2s, unsaved2) = if dimensions == 2 {
            parameters(m.source, &folder, ["proc2s", "proc2"])
        } else {
            (Params::default(), false)
        };
        let unsaved2 = unsaved2 || (dimensions == 2 && proc2s.is_empty());

        let name = if dimensions == 2 { "2rr" } else { "1r" };
        let real = locate(m.source, &folder, name).unwrap_or_else(|| join(&folder, name));
        let numbers = if unsaved {
            remarks.push(FOUND.to_owned());
            Numbers::from_values(&m.source.read(&real)?).ok_or_else(|| m.malformed(&join(part, "procs"), UNDECIDED))?
        } else {
            Numbers::new(&procs, "BYTORDP", "DTYPP", procs.integer("NC_proc"))
                .map_err(|what| Error::unsupported(&real, format!("the file contains {what}")))?
        };
        let file_bytes = m.source.size(&real).unwrap_or(0);
        let values = usize::try_from(file_bytes).unwrap_or(usize::MAX) / numbers.width();
        let shape = shape(&procs, &proc2s, dimensions, values).ok_or_else(|| {
            m.malformed(&join(part, "procs"), "the parameters do not state the number of points (SI)")
        })?;
        let points = check_points(m.source, &real, &shape)?;
        if values < points {
            return Err(Error::truncated(&real, points.saturating_mul(numbers.width()) as u64, file_bytes));
        }
        if values > points {
            remarks
                .push(format!("the file holds {values} values, the parameters state {points}; the rest was left out"));
        }
        let shape_of_tiles = tile(&procs, &proc2s, shape);
        if dimensions == 2 && (unsaved || unsaved2) {
            // The editor says nothing about the tiles of this file, and read with wrong ones it is a mosaic. A matrix that is not
            // divided along the columns lies row after row, whatever is said about the rows; and none of 117 real ones is divided
            // along the columns only.
            let whole = match (unsaved, unsaved2) {
                (false, true) => shape_of_tiles.is_some_and(|t| t[1] == shape[1]),
                (true, false) => shape_of_tiles.is_some_and(|t| t[0] == shape[0]),
                _ => false,
            };
            if !whole {
                let missing = if unsaved { "procs" } else { "proc2s" };
                return Err(m.malformed(
                    &join(part, missing),
                    "the parameters saved with the spectrum are missing, and without them the order of the values in the matrix is not known",
                ));
            }
        }
        let tile = if unsaved || unsaved2 { Some(shape) } else { shape_of_tiles }.ok_or_else(|| {
            m.malformed(
                &join(part, "procs"),
                "the size of the stored tiles (XDIM) does not divide the size of the spectrum (SI)",
            )
        })?;

        let experiment = m.experiment(dimensions, part, &procs);
        // The file of the imaginary part is optional, and useless if it does not match.
        let imaginary = locate(m.source, &folder, if dimensions == 2 { "2ir" } else { "1i" })
            .filter(|path| m.source.size(path) == Some(file_bytes));
        let mut plan =
            Self { measurement, real, imaginary, numbers, shape, tile, axes: Vec::new(), experiment, remarks };
        let [rows, columns] = shape;
        if dimensions == 2 {
            let axis = plan.indirect_axis(rows, &proc2s, unsaved2);
            plan.axes.push(axis);
        }
        let mut direct = plan.shift_axis(columns, &procs, &m.acqus, unsaved.then_some(DIRECT));
        direct.nucleus = m.direct_nucleus().or_else(|| procs.text("AXNUC").and_then(nucleus));
        plan.axes.push(direct);
        Ok(plan)
    }

    pub fn dimensions(&self) -> u8 {
        if self.axes.len() > 1 { 2 } else { 1 }
    }

    pub fn experiment(&self) -> &Experiment {
        &self.experiment
    }

    fn indirect_axis(&mut self, rows: usize, proc2s: &Params, unsaved: bool) -> Axis {
        let m = self.measurement;
        let kind = m.verdict(2, &Params::default()).indirect;
        if kind == Indirect::Series {
            self.remarks.push(format!("a series of {rows} one-dimensional spectra"));
            return Axis::rows(rows);
        }
        // The editor says "not transformed" until somebody sets something else.
        if !unsaved && proc2s.integer("FT_mod") == Some(0) {
            self.remarks.push(
                "only the direct dimension is transformed; the rows are increments, not a second frequency".to_owned(),
            );
            return Axis::rows(rows);
        }
        let mut axis = self.shift_axis(rows, proc2s, &m.acqu2s, unsaved.then_some(INDIRECT));
        axis.nucleus = m.indirect_nucleus().or_else(|| proc2s.text("AXNUC").and_then(nucleus));
        if let (Indirect::Coupling, Unit::Ppm, Some(sf)) = (kind, axis.unit, axis.reference_mhz) {
            axis.unit = Unit::Hertz;
            axis.first *= sf;
            axis.step *= sf;
            axis.centre_ppm = None;
        }
        axis
    }

    /// Axis from the processing parameters. The first point lies at `OFFSET`; what is missing or absurd is taken from the
    /// measurement. `unsaved`: the parameters are those of the editor, set last for whatever spectrum. In 31 of 76 folders with
    /// both files their offset is another one, by up to 100 ppm; the frequency of the transmitter is off by 0.04 ppm in the
    /// middle, but by 10 to 90 on some old consoles.
    fn shift_axis(&mut self, size: usize, procs: &Params, acqus: &Params, unsaved: Option<Unsaved>) -> Axis {
        let carrier = acqus.positive("SFO1").or_else(|| acqus.positive("BF1"));
        // The width in ppm is what the user set; the one in Hz is not always kept up to date, see the reader of raw data.
        let measured = acqus.positive("SW").zip(carrier).map(|(ppm, mhz)| ppm * mhz).or(acqus.positive("SW_h"));
        let nothing = Params::default();
        let derived = unsaved.is_some() && carrier.is_some() && measured.is_some();
        if let Some([from_measurement, from_editor]) = unsaved.filter(|_| derived || !procs.is_empty()) {
            self.remarks.push(if derived { from_measurement } else { from_editor }.to_owned());
        }
        let procs = if derived { &nothing } else { procs };
        let plausible = |sf: &f64| carrier.is_none_or(|c| (c / sf - 1.0).abs() < 2e-3);
        let stated = procs.positive("SF");
        let reference = stated.filter(plausible).or_else(|| acqus.positive("BF1").filter(plausible)).or(carrier);
        let width = procs.positive("SW_p").or(measured);
        let (Some(sf), Some(width)) = (reference, width) else {
            self.remarks.push(
                "reference frequency or spectral width are not stated; the axis counts points instead of ppm"
                    .to_owned(),
            );
            return Axis::new(size, Domain::Frequency, Unit::Points, 0.0, 1.0);
        };
        let ppm = width / sf;
        #[allow(clippy::cast_precision_loss)]
        let step = -ppm / size as f64;
        if !(1e-12..1e9).contains(&-step) {
            self.remarks.push(
                "the spectral width in the parameters is absurd; the axis counts points instead of ppm".to_owned(),
            );
            return Axis::new(size, Domain::Frequency, Unit::Points, 0.0, 1.0);
        }
        // An offset belongs to its reference frequency; if that one is wrong, for example taken from the settings of
        // another spectrometer, so is the other.
        let offset = procs.number("OFFSET").filter(|o| o.abs() < 1e6 && reference == stated);
        let first = offset.unwrap_or_else(|| {
            if derived {
                return carrier.map_or(0.0, |c| (c - sf) / sf * 1e6) + ppm / 2.0;
            }
            self.remarks.push("the position of the first point (OFFSET) is missing or belongs to a wrong reference frequency; the axis was derived from the frequency of the transmitter".to_owned());
            carrier.map_or(0.0, |c| (c - sf) / sf * 1e6) + ppm / 2.0
        });
        let mut axis = Axis::new(size, Domain::Frequency, Unit::Ppm, first, step);
        axis.reference_mhz = Some(sf);
        axis.width_hz = Some(width);
        axis.centre_ppm = Some(first - ppm / 2.0);
        axis
    }

    pub fn load(mut self) -> Result<Dataset> {
        let re = self.matrix(&self.real.clone())?;
        let block = match self.imaginary.clone() {
            Some(path) => Block::complex(re, self.matrix(&path)?),
            None => Block::real(re),
        };
        let mut data = Dataset::new(self.axes, block, self.experiment);
        data.remarks = self.remarks;
        Ok(data)
    }

    /// One file as rows, put together from its tiles.
    fn matrix(&mut self, path: &str) -> Result<Vec<f64>> {
        let bytes = self.measurement.source.read(path)?;
        let [rows, columns] = self.shape;
        let [tile_rows, tile_columns] = self.tile;
        let width = self.numbers.width();
        let points = rows.saturating_mul(columns);
        let mut pieces = bytes.get(..points.saturating_mul(width)).unwrap_or(&[]).chunks_exact(tile_columns * width);
        let mut values = vec![0.0; points];
        let mut lost = 0;
        for top in (0..rows).step_by(tile_rows) {
            for left in (0..columns).step_by(tile_columns) {
                for row in top..top + tile_rows {
                    let start = row * columns + left;
                    let (Some(piece), Some(target)) = (pieces.next(), values.get_mut(start..start + tile_columns))
                    else {
                        return Err(Error::truncated(path, points.saturating_mul(width) as u64, bytes.len() as u64));
                    };
                    let mut target = target.iter_mut();
                    lost += self.numbers.decode(piece, |value| {
                        if let Some(slot) = target.next() {
                            *slot = value;
                        }
                    });
                }
            }
        }
        if lost > 0 {
            self.remarks.push(lost_values(lost));
        }
        Ok(values)
    }
}

/// Rows and columns as stated by `SI`, or by `STSI` if only a strip of the spectrum was stored.
fn shape(procs: &Params, proc2s: &Params, dimensions: u8, values: usize) -> Option<[usize; 2]> {
    let size = |name: &str| {
        let columns = procs.size(name)?;
        let rows = match dimensions {
            // Without any parameters of the rows the file says how many there are.
            2 if proc2s.is_empty() => {
                values.checked_div(columns).filter(|rows| rows.checked_mul(columns) == Some(values))?
            }
            2 => proc2s.size(name)?,
            _ => 1,
        };
        Some([rows, columns])
    };
    let full = size("SI")?;
    let count = |s: [usize; 2]| s[0].saturating_mul(s[1]);
    let strip = size("STSI").filter(|s| count(*s) == values && count(full) != values);
    Some(strip.unwrap_or(full))
}

/// Rows and columns of a tile, if they fit into the spectrum.
fn tile(procs: &Params, proc2s: &Params, shape: [usize; 2]) -> Option<[usize; 2]> {
    let [rows, columns] = shape;
    // For one-dimensional spectra the parameter has no meaning.
    if rows == 1 {
        return Some(shape);
    }
    let along = |params: &Params, size: usize| params.size("XDIM").filter(|x| *x < size).unwrap_or(size);
    let (tile_rows, tile_columns) = (along(proc2s, rows), along(procs, columns));
    (rows % tile_rows == 0 && columns % tile_columns == 0).then_some([tile_rows, tile_columns])
}
