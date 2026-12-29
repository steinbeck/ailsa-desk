//! Raw data: `fid` and `ser`.

use super::{FOUND, Measurement, Numbers, UNDECIDED, locate, lost_values, parameters};
use crate::bytes::{check_points, join, text};
use crate::classify::{Indirect, nucleus};
use crate::data::{Axis, Block, Dataset, Domain, Encoding2D, Sampling, Unit};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::Experiment;
use crate::formats::bruker::params::Params;
use crate::formats::rotation::{Reverse, reverse};

/// Every row of a two-dimensional file starts at a multiple of this.
const BLOCK_BYTES: usize = 1024;

/// Everything about the data except the numbers themselves, checked against the size of the file.
pub struct Plan<'a> {
    measurement: &'a Measurement<'a>,
    path: String,
    numbers: Numbers,
    /// Values per row, real and imaginary ones counted separately.
    values: usize,
    /// Bytes from the start of one row to the next.
    stride: usize,
    rows: usize,
    complex: bool,
    /// Indirect dimension first.
    axes: Vec<Axis>,
    /// The rows are single spectra, not increments that belong together.
    series: bool,
    experiment: Experiment,
    remarks: Vec<String>,
    /// How the vendor's software had to transform the data.
    reverse: Reverse,
}

impl<'a> Plan<'a> {
    pub fn new(measurement: &'a Measurement<'a>, two_dimensional: bool) -> Result<Self> {
        let m = measurement;
        let name = if two_dimensional { "ser" } else { "fid" };
        if m.acqus.is_empty() {
            return Err(m.malformed(
                "acqus",
                "the acquisition parameters are missing; without them the raw data cannot be read",
            ));
        }
        let Some(path) = (if two_dimensional { &m.ser } else { &m.fid }).clone() else {
            let message =
                "the folder holds the parameters of a measurement but no data (fid, ser or a processed spectrum)";
            return Err(Error::new(ErrorKind::NotAccessible, join(&m.folder, name), message));
        };
        if two_dimensional && m.dimensions() > 2 {
            return Err(Error::unsupported(
                path,
                format!("a measurement with {} dimensions; only one and two are supported", m.dimensions()),
            ));
        }
        let mut remarks = Vec::new();
        if m.unsaved {
            remarks.push(
                "the parameters saved with the measurement (acqus) are missing; those of the editor (acqu) were used"
                    .to_owned(),
            );
        }

        // Positive values are from UXNMR and mean something else.
        let exponent = m.acqus.integer("NC").filter(|nc| *nc < 0);
        let numbers = if m.unsaved {
            remarks.push(FOUND.to_owned());
            Numbers::from_values(&m.source.read(&path)?).ok_or_else(|| m.malformed("acqus", UNDECIDED))?
        } else {
            Numbers::new(&m.acqus, "BYTORDA", "DTYPA", exponent)
                .map_err(|what| Error::unsupported(&path, format!("the file contains {what}")))?
        };
        let width = numbers.width();
        let file_bytes = m.source.size(&path).and_then(|b| usize::try_from(b).ok()).unwrap_or(0);
        let available = file_bytes / width;
        if available == 0 {
            return Err(Error::truncated(
                &path,
                m.acqus.size("TD").unwrap_or(1).saturating_mul(width) as u64,
                file_bytes as u64,
            ));
        }
        let mut values = m.acqus.size("TD").unwrap_or_else(|| {
            remarks.push(
                "the parameters do not state the number of points (TD); it was taken from the size of the file"
                    .to_owned(),
            );
            available
        });
        let complex = matches!(m.acqus.integer("AQ_mod"), Some(1 | 3));

        let (mut rows, mut stride) = (1, 0);
        if two_dimensional {
            let stated = m.acqu2s.size("TD");
            stride = row_bytes(values, width, stated, file_bytes);
            // The last row may lack the filling up to the next block.
            rows = file_bytes / stride + usize::from(file_bytes % stride >= values.saturating_mul(width));
            if rows == 0 {
                return Err(Error::truncated(&path, values.saturating_mul(width) as u64, file_bytes as u64));
            }
            match stated {
                Some(stated) if stated < rows => {
                    remarks.push(format!(
                        "the file has room for {rows} increments, {stated} are stated as recorded; the rest was left out"
                    ));
                    rows = stated;
                }
                Some(stated) if stated > rows => {
                    remarks.push(format!(
                        "{rows} of {stated} increments are in the file: the measurement was stopped early or the file is incomplete"
                    ));
                }
                Some(_) => {}
                None => remarks.push(
                    "the parameters of the indirect dimension (acqu2s) do not state its size; it was taken from the size of the file"
                        .to_owned(),
                ),
            }
        } else if available < values {
            remarks.push(format!("the FID ends after {available} of {values} values: the measurement was stopped early or the file is incomplete"));
            values = available;
        }
        if complex {
            values -= values % 2;
        }
        check_points(m.source, &path, &[rows, values])?;

        let dimensions = if two_dimensional { 2 } else { 1 };
        let experiment = m.experiment(dimensions, "pdata/1", &Params::default());
        let series = two_dimensional && m.verdict(2, &Params::default()).indirect == Indirect::Series;
        let mut plan = Self {
            measurement,
            path,
            numbers,
            values,
            stride,
            rows,
            complex,
            axes: Vec::new(),
            series,
            experiment,
            remarks,
            reverse: Reverse::default(),
        };
        let direct = plan.direct_axis()?;
        if two_dimensional {
            let indirect = plan.indirect_axis();
            plan.axes.push(indirect);
        }
        plan.axes.push(direct);
        Ok(plan)
    }

    fn direct_axis(&mut self) -> Result<Axis> {
        let m = self.measurement;
        let carrier = m.acqus.positive("SFO1").or_else(|| m.acqus.positive("BF1"));
        let width = m.acqus.positive("SW_h").or_else(|| Some(m.acqus.positive("SW")? * carrier?));
        let width = width.filter(|w| (1e-3..1e12).contains(w)).ok_or_else(|| {
            m.malformed("acqus", "the spectral width (SW_h) is missing or zero; without it the time axis is unknown")
        })?;
        let (size, step) = if self.complex { (self.values / 2, 1.0 / width) } else { (self.values, 0.5 / width) };
        let mut axis = Axis::new(size, Domain::Time, Unit::Seconds, 0.0, step);
        axis.nucleus = m.direct_nucleus();
        axis.width_hz = Some(width);
        let (procs, _) = parameters(m.source, &join(&m.folder, "pdata/1"), ["procs", "proc"]);
        self.reverse.direct = procs.is_yes("REVERSE");
        self.reference(&mut axis, carrier, [procs.positive("SF"), m.acqus.positive("BF1")]);
        axis.group_delay = self.group_delay();
        if !self.complex {
            // One detector alone cannot tell the sign of a frequency; two in turn can.
            let sequential = m.acqus.integer("AQ_mod") == Some(2);
            axis.encoding = Some(if sequential { Encoding2D::Qsec } else { Encoding2D::Qf });
        }
        Ok(axis)
    }

    /// Reference frequency and centre. Of the candidates the first plausible one counts; a frequency far from the carrier is
    /// left over from an earlier use of the data set.
    fn reference(&self, axis: &mut Axis, carrier: Option<f64>, candidates: [Option<f64>; 2]) {
        let Some(carrier) = carrier else { return };
        let reference =
            candidates.into_iter().flatten().find(|sf| (carrier / sf - 1.0).abs() < 2e-3).unwrap_or(carrier);
        axis.reference_mhz = Some(reference);
        axis.centre_ppm = Some((carrier - reference) / reference * 1e6);
    }

    fn group_delay(&mut self) -> Option<f64> {
        let acqus = &self.measurement.acqus;
        let (firmware, decimation) = (acqus.number("DSPFVS"), acqus.number("DECIM"));
        let delay = super::group_delay(acqus.number("GRPDLY"), firmware, decimation);
        let filtered = self.complex && firmware.is_some_and(|f| f > 0.0) && decimation.is_some_and(|d| d > 1.0);
        if delay.is_none() && filtered {
            self.remarks.push(
                "the delay of the digital filter is not stated and not in the table for older consoles; an own transform needs a large first-order phase correction"
                    .to_owned(),
            );
        }
        delay.filter(|_| self.complex)
    }

    fn indirect_axis(&mut self) -> Axis {
        let m = self.measurement;
        if self.series {
            self.remarks.push(format!("a series of {} one-dimensional spectra", self.rows));
            return Axis::rows(self.rows);
        }
        let carrier = m.acqu2s.positive("SFO1").or_else(|| m.acqu2s.positive("BF1"));
        // The width in ppm is what the user set. The one in Hz is not kept up to date by some versions of TopSpin (often
        // 2000 whatever was measured), as a comparison with the processed spectra of 3500 measurements showed.
        let width = m.acqu2s.positive("SW").zip(carrier).map(|(ppm, mhz)| ppm * mhz).or(m.acqu2s.positive("SW_h"));
        let Some(width) = width.filter(|w| (1e-3..1e12).contains(w)) else {
            self.remarks
                .push("the spectral width of the indirect dimension is unknown; its axis counts increments".to_owned());
            return Axis::new(self.rows, Domain::Time, Unit::Points, 0.0, 1.0);
        };
        let (proc2s, _) = parameters(m.source, &join(&m.folder, "pdata/1"), ["proc2s", "proc2"]);
        let encoding = self.encoding(&proc2s);
        let hypercomplex = is_hypercomplex(encoding);
        if hypercomplex && self.rows % 2 == 1 && self.rows > 1 {
            self.rows -= 1;
            self.remarks.push("the last increment consists of one row instead of two and was left out".to_owned());
        }
        // One row per evolution time without quadrature, otherwise two.
        let step = if matches!(encoding, None | Some(Encoding2D::Qf)) { 1.0 / width } else { 0.5 / width };
        let mut axis = Axis::new(self.rows, Domain::Time, Unit::Seconds, 0.0, step);
        axis.nucleus = m.indirect_nucleus().or_else(|| proc2s.text("AXNUC").and_then(nucleus));
        axis.width_hz = Some(width);
        self.reverse.indirect = proc2s.is_yes("REVERSE");
        self.reference(&mut axis, carrier, [proc2s.positive("SF"), m.acqu2s.positive("BF1")]);
        axis.encoding = encoding;
        if m.is_non_uniform() {
            axis.sampling = self.sampling(if hypercomplex { 2 } else { 1 });
        }
        axis
    }

    /// `FnMODE` belongs to the measurement. Where it is missing or undefined, the way the vendor's software transformed the
    /// data (`MC2`) tells the same.
    fn encoding(&mut self, proc2s: &Params) -> Option<Encoding2D> {
        let stated = self.measurement.acqu2s.number("FnMODE").and_then(super::encoding);
        if stated.is_some() {
            return stated;
        }
        // The same list without the first entry "undefined".
        let found = proc2s.number("MC2").and_then(|n| super::encoding(n + 1.0));
        self.remarks.push(match found {
            Some(_) => "how the indirect dimension was recorded (FnMODE) is not stated; it was concluded from the processing parameters (MC2)",
            None => "how the indirect dimension was recorded (FnMODE) is not stated; an own transform needs this information",
        }.to_owned());
        found
    }

    /// The list of recorded increments. Without it the data can be shown but not transformed.
    fn sampling(&mut self, rows_per_increment: usize) -> Option<Sampling> {
        let m = self.measurement;
        let recorded = self.rows / rows_per_increment;
        let list = locate(m.source, &m.folder, "nuslist").and_then(|path| m.source.head(&path, 1 << 22).ok());
        let Some(list) = list else {
            self.remarks.push(
                "non-uniform sampling: the list of recorded increments (nuslist) is missing, so the raw data cannot be transformed; use the processed spectrum"
                    .to_owned(),
            );
            return None;
        };
        let words = text(&list);
        let mut positions: Vec<usize> = words.split_whitespace().map_while(|w| w.parse().ok()).take(1 << 20).collect();
        let listed = positions.len();
        positions.truncate(recorded);
        // The size of the complete grid; TD states what was recorded, in some versions the grid.
        let sizes = [m.acqu2s.size("NusTD"), m.acqu2s.size("TD")];
        let grid = sizes.into_iter().flatten().max().unwrap_or(0) / rows_per_increment;
        let needed = positions.iter().max().map_or(0, |last| last.saturating_add(1));
        if positions.len() < recorded || needed > grid.max(recorded).saturating_mul(64) {
            self.remarks.push(format!(
                "non-uniform sampling: the list of increments (nuslist) has {listed} entries for {recorded} recorded increments, so the raw data cannot be transformed; use the processed spectrum"
            ));
            return None;
        }
        self.remarks.push(format!("non-uniform sampling: {recorded} of {} increments were recorded", grid.max(needed)));
        Some(Sampling { grid: grid.max(needed), positions })
    }

    pub fn load(mut self) -> Result<Dataset> {
        let bytes = self.measurement.source.read(&self.path)?;
        let total = self.rows.saturating_mul(self.values);
        let per_part = if self.complex { total / 2 } else { total };
        let mut re = Vec::with_capacity(per_part);
        let mut im = Vec::with_capacity(if self.complex { per_part } else { 0 });
        let row_bytes = self.values.saturating_mul(self.numbers.width());
        let (mut lost, mut last_with_signal) = (0, 0);
        for row in 0..self.rows {
            let start = row.saturating_mul(self.stride);
            let piece = bytes.get(start..start.saturating_add(row_bytes)).ok_or_else(|| {
                Error::truncated(&self.path, start.saturating_add(row_bytes) as u64, bytes.len() as u64)
            })?;
            if piece.iter().any(|b| *b != 0) {
                last_with_signal = row + 1;
            }
            let mut imaginary = false;
            lost += self.numbers.decode(piece, |value| {
                if self.complex && imaginary {
                    im.push(value)
                } else {
                    re.push(value)
                }
                imaginary = !imaginary;
            });
        }
        if lost > 0 {
            self.remarks.push(lost_values(lost));
        }
        if last_with_signal == 0 {
            self.remarks.push("the file contains nothing but zeros".to_owned());
        } else if last_with_signal < self.rows {
            self.drop_empty_rows(last_with_signal, &mut re, &mut im);
        }
        let mut block = if self.complex { Block::complex(re, im) } else { Block::real(re) };
        self.remarks.extend(reverse(&mut block, &self.axes, self.reverse).map(str::to_owned));
        let mut data = Dataset::new(self.axes, block, self.experiment);
        data.remarks = self.remarks;
        Ok(data)
    }

    /// The file is created in full length when the measurement starts; after an abort the rest stays empty.
    fn drop_empty_rows(&mut self, with_signal: usize, re: &mut Vec<f64>, im: &mut Vec<f64>) {
        let Some(axis) = self.axes.first_mut().filter(|_| self.stride > 0) else { return };
        let per_increment = if is_hypercomplex(axis.encoding) { 2 } else { 1 };
        let kept = with_signal.next_multiple_of(per_increment).min(self.rows);
        if kept == self.rows {
            return;
        }
        self.remarks.push(format!(
            "only {kept} of {} increments contain data: the measurement was stopped early; the empty rest was left out",
            self.rows
        ));
        let row = re.len() / self.rows;
        re.truncate(kept.saturating_mul(row));
        im.truncate(kept.saturating_mul(row));
        axis.size = kept;
        if let Some(sampling) = &mut axis.sampling {
            sampling.positions.truncate(kept / per_increment);
        }
        self.rows = kept;
    }
}

fn is_hypercomplex(encoding: Option<Encoding2D>) -> bool {
    matches!(encoding, Some(Encoding2D::States | Encoding2D::StatesTppi | Encoding2D::EchoAntiecho))
}

/// Distance between rows. Files written by other programs sometimes lack the filling; they are recognised by their size.
fn row_bytes(values: usize, width: usize, rows: Option<usize>, file_bytes: usize) -> usize {
    let dense = values.saturating_mul(width).max(1);
    let filled = dense.checked_next_multiple_of(BLOCK_BYTES).unwrap_or(dense);
    let is_dense = rows.is_some_and(|rows| rows > 1 && dense.saturating_mul(rows) == file_bytes);
    if is_dense { dense } else { filled }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_start_at_block_boundaries_unless_the_file_size_says_otherwise() {
        assert_eq!(row_bytes(1024, 4, Some(8), 8 * 4096), 4096);
        assert_eq!(row_bytes(1000, 4, Some(8), 8 * 4096), 4096);
        assert_eq!(row_bytes(1000, 4, Some(8), 8 * 4000), 4000);
        assert_eq!(row_bytes(7692, 8, Some(10), 624_640), 62_464);
        assert_eq!(row_bytes(usize::MAX, 8, None, 100), usize::MAX);
    }
}
