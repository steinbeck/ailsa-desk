//! From the abscissa as written to an axis people use.
//!
//! JCAMP-DX leaves open where the zero of a frequency axis in Hz lies, and programs differ:
//!
//! - Bruker counts from the right edge of the spectrum, so the last point is 0 Hz. Where that edge lies follows from the
//!   shift of the first point (`$OFFSET`, `.SHIFT REFERENCE`).
//! - Mestrelab, SpinWorks and the indirect dimension of Bruker files count from 0 ppm.
//!
//! The reader decides by the position of the zero, not by the name of the program.
//!
//! Many files state only the frequency of the transmitter (`.OBSERVE FREQUENCY`), not that of 0 ppm. For 13C the two differ
//! by 100 ppm; dividing by the wrong one shifts a carbonyl by 0.02 ppm. The transmitter stands in the middle of the
//! spectrum, so the frequency of 0 ppm can be calculated. JEOL is the exception: there the frequency stated is already that
//! of 0 ppm (those of 1H and 13C have exactly the ratio of the unified scale), also in files that MestReNova made from JEOL
//! data.

use super::record::{Block, normalised};
use crate::data::{Axis, Domain, Unit};

/// What the abscissa measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Quantity {
    Hertz,
    Ppm,
    Time,
    Other(Unit),
}

/// Interprets a unit as written. The factor converts to the unit the quantity stands for.
pub fn quantity(text: &str) -> Option<(Quantity, f64)> {
    let unit: String = normalised(text).chars().filter(|c| !matches!(c, '^' | '*' | '(' | ')' | '.')).collect();
    Some(match unit.as_str() {
        "HZ" | "HERTZ" => (Quantity::Hertz, 1.0),
        "KHZ" => (Quantity::Hertz, 1e3),
        "MHZ" => (Quantity::Hertz, 1e6),
        "PPM" => (Quantity::Ppm, 1.0),
        "SECONDS" | "SECOND" | "SEC" | "S" => (Quantity::Time, 1.0),
        "MILLISECONDS" | "MSEC" | "MS" => (Quantity::Time, 1e-3),
        "MICROSECONDS" | "USEC" | "US" => (Quantity::Time, 1e-6),
        // Dashes and slashes are gone by now: `1/CM`, `CM-1`, `cm^-1`.
        "1CM" | "CM1" | "WAVENUMBERS" | "WAVENUMBER" | "WAVENUMBERCM1" | "WAVENUMBERSCM1" => {
            (Quantity::Other(Unit::PerCentimetre), 1.0)
        }
        "NANOMETERS" | "NANOMETRES" | "NANOMETER" | "NM" | "WAVELENGTHNM" => (Quantity::Other(Unit::Nanometre), 1.0),
        "MICROMETERS" | "MICROMETRES" | "MICROMETER" | "MICRONS" | "MICRON" | "UM" | "µM" => {
            (Quantity::Other(Unit::Nanometre), 1e3)
        }
        "ANGSTROMS" | "ANGSTROM" => (Quantity::Other(Unit::Nanometre), 0.1),
        "MZ" => (Quantity::Other(Unit::MassToCharge), 1.0),
        _ => return None,
    })
}

/// How a frequency axis of one dimension relates to chemical shift.
#[derive(Debug, Clone, Default)]
pub struct Reference {
    /// Frequency at 0 ppm in MHz, if stated.
    pub sf: Option<f64>,
    /// Frequency of the transmitter in MHz.
    pub carrier: Option<f64>,
    /// Shift of the point with the highest frequency.
    pub offset: Option<f64>,
    /// Point, counted from 1, and its shift.
    pub point: Option<(f64, f64)>,
    /// `point` names no substance.
    pub anonymous: bool,
    /// Position of 0 ppm on the axis as written, in Hz.
    pub zero: Option<f64>,
}

impl Reference {
    /// Reads the parameters of the n-th dimension: 0 is the direct one, which Bruker writes first.
    pub fn new(block: &Block, n: usize, carrier: Option<f64>) -> Self {
        let plausible = |sf: &f64| *sf > 0.0 && carrier.is_none_or(|c| (c / sf - 1.0).abs() < 2e-3);
        let candidates = [block.nth_number("$SF", n), block.nth_number("$BF1", n)];
        let is_jeol = block.first("ORIGIN").is_some_and(|o| o.to_ascii_uppercase().contains("JEOL"));
        let stated = block.first(".SHIFTREFERENCE").filter(|_| n == 0);
        let point = stated.as_deref().and_then(shift_reference);
        Self {
            sf: candidates.into_iter().flatten().find(plausible).or(carrier.filter(|_| is_jeol)),
            carrier,
            offset: block.nth_number("$OFFSET", n).filter(|o| o.abs() < 1e5),
            anonymous: point.is_some() && stated.is_some_and(|line| !names_a_standard(&line)),
            point,
            zero: if n == 0 { block.number("$REFERENCEPOINT") } else { None },
        }
    }
}

/// `INTERNAL, CDCl3, 1, 225.0244`, with or without parentheses.
fn shift_reference(line: &str) -> Option<(f64, f64)> {
    let line = line.trim().trim_start_matches('(').trim_end_matches(')');
    let mut entries = line.rsplit(',').map(|e| e.trim().parse::<f64>().ok());
    let shift = entries.next()??;
    let point = entries.next()??;
    (point >= 1.0 && shift.abs() < 1e5).then_some((point, shift))
}

/// The substance stands before the point and its shift: `INTERNAL, TMS, 1, 12.5`.
fn names_a_standard(line: &str) -> bool {
    let line = line.trim().trim_start_matches('(').trim_end_matches(')');
    line.rsplit(',').nth(2).is_some_and(|name| !name.trim().is_empty())
}

/// An evenly spaced abscissa in the units of the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub size: usize,
    pub first: f64,
    pub step: f64,
}

impl Grid {
    pub fn at(&self, index: f64) -> f64 {
        self.first + index * self.step
    }

    #[allow(clippy::cast_precision_loss)]
    pub fn last(&self) -> f64 {
        self.at(self.size.saturating_sub(1) as f64)
    }
}

impl Reference {
    /// Frequency at 0 ppm. If only the transmitter is known, `middle` says where it stands on the axis: its distance in Hz
    /// from a place with known shift, and that shift.
    fn at_zero(&self, middle: Option<(f64, f64)>) -> Option<f64> {
        self.sf.or_else(|| {
            let (distance, shift) = middle.unwrap_or((0.0, 0.0));
            let sf = (self.carrier? - distance * 1e-6) / (1.0 + shift * 1e-6);
            (sf > 0.0).then_some(sf)
        })
    }

    /// Frequency at 0 ppm for an axis already in ppm.
    pub fn for_centre(&self, ppm: f64) -> Option<f64> {
        self.at_zero(Some((0.0, ppm)))
    }
}

/// Frequency axis of an NMR spectrum in ppm, or in Hz if the frequency of the spectrometer is unknown. `edges` are the
/// first and last frequency of the complete spectrum, which decide where its zero lies.
pub fn shift_axis(grid: Grid, edges: (f64, f64), reference: &Reference, remarks: &mut Vec<String>) -> Axis {
    let (high, low) = (edges.0.max(edges.1), edges.0.min(edges.1));
    let middle = f64::midpoint(edges.0, edges.1) + grid.step / 2.0;
    let tolerance = 1.01 * grid.step.abs();
    // Exactly zero, or near it: then other statements in the file decide.
    let counts_from_edge = low.abs() <= 0.01 * grid.step.abs();
    let may_count_from_edge = low.abs() <= tolerance;
    // A place on the axis whose shift is known: position in Hz and shift in ppm.
    let known = |approximate: f64| {
        let fits =
            |o: &f64| may_count_from_edge || (high / approximate - o).abs() < 0.02 + 2.0 * tolerance / approximate;
        // The standard record first: some versions of TopSpin write the shift of the last point into `$OFFSET`.
        match (reference.point, reference.offset.filter(fits), reference.zero) {
            (Some((point, shift)), ..) if may_count_from_edge => Some((edges.0 + (point - 1.0) * grid.step, shift)),
            (_, Some(offset), _) => Some((high, offset)),
            (_, _, Some(zero)) if may_count_from_edge => Some((zero, 0.0)),
            _ if counts_from_edge => None,
            _ => Some((0.0, 0.0)),
        }
    };
    let Some(approximate) = reference.at_zero(None) else {
        remarks.push("the frequency of the spectrometer is not stated; the axis is in Hz instead of ppm".to_owned());
        return Axis::new(grid.size, Domain::Frequency, Unit::Hertz, grid.first, grid.step);
    };
    let place = known(approximate);
    if place.is_none() {
        remarks.push(
            "the file does not say where 0 ppm lies; the axis starts at the right edge of the spectrum and has to be referenced"
                .to_owned(),
        );
    }
    let sf = reference.at_zero(place.map(|(hz, shift)| (middle - hz, shift))).unwrap_or(approximate);
    // Frequency on the scale of the file that corresponds to 0 ppm.
    let zero = place.map_or(0.0, |(hz, shift)| hz - shift * sf);
    let mut axis = Axis::new(grid.size, Domain::Frequency, Unit::Ppm, (grid.first - zero) / sf, grid.step / sf);
    #[allow(clippy::cast_precision_loss)]
    let half = grid.size as f64 / 2.0;
    axis.reference_mhz = Some(sf);
    axis.width_hz = Some((grid.step * 2.0 * half).abs());
    axis.centre_ppm = Some(axis.value(half));
    axis
}

/// Frequency at 0 ppm and shift at the centre of the spectral width of an FID.
pub fn centre_of_fid(size: usize, width: f64, reference: &Reference) -> (Option<f64>, Option<f64>) {
    // The transmitter frequency says it directly, unless the file repeats it as the reference.
    if let (Some(sf), Some(carrier)) = (reference.sf, reference.carrier)
        && (sf - carrier).abs() > 1e-9
    {
        return (Some(sf), Some((carrier - sf) / sf * 1e6));
    }
    let Some((point, shift)) = reference.point else { return (reference.at_zero(None), None) };
    #[allow(clippy::cast_precision_loss)]
    let distance = ((point - 1.0) / size as f64 - 0.5) * width;
    let sf = Reference { sf: None, ..reference.clone() }.at_zero(Some((distance, shift))).or(reference.sf);
    (sf, sf.map(|sf| shift + distance / sf))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn units_in_all_spellings() {
        for unit in ["1/CM", "cm-1", "CM^-1", "Wavenumbers", "Wavenumber (cm-1)"] {
            assert_eq!(quantity(unit), Some((Quantity::Other(Unit::PerCentimetre), 1.0)), "{unit}");
        }
        assert_eq!(quantity("MICROMETERS"), Some((Quantity::Other(Unit::Nanometre), 1e3)));
        assert_eq!(quantity("Hz"), Some((Quantity::Hertz, 1.0)));
        assert_eq!(quantity("M/Z"), Some((Quantity::Other(Unit::MassToCharge), 1.0)));
        assert_eq!(quantity("furlongs"), None);
    }

    #[test]
    fn zero_at_the_right_edge_or_at_zero_ppm() {
        let grid = Grid { size: 5, first: 4000.0, step: -1000.0 };
        let mut remarks = Vec::new();
        let at_edge = Reference { sf: Some(400.0), offset: Some(12.0), ..Reference::default() };
        let axis = shift_axis(grid, (4000.0, 0.0), &at_edge, &mut remarks);
        assert!(close(axis.first, 12.0) && close(axis.value(4.0), 2.0));

        // The offset does not fit frequencies that count from 0 ppm.
        let grid = Grid { size: 5, first: 4000.0, step: -500.0 };
        let wrong = Reference { sf: Some(400.0), offset: Some(0.0), ..Reference::default() };
        let axis = shift_axis(grid, (4000.0, 2000.0), &wrong, &mut remarks);
        assert!(close(axis.first, 10.0));

        let grid = Grid { size: 5, first: 4000.0, step: -1000.0 };
        let point = Reference { sf: Some(400.0), point: Some((3.0, 7.0)), ..Reference::default() };
        let axis = shift_axis(grid, (4000.0, 0.0), &point, &mut remarks);
        assert!(close(axis.value(2.0), 7.0));
        assert!(remarks.is_empty());

        let unknown = Reference { sf: Some(400.0), ..Reference::default() };
        shift_axis(grid, (4000.0, 0.0), &unknown, &mut remarks);
        assert_eq!(remarks.len(), 1);
    }

    #[test]
    fn shift_references() {
        assert_eq!(shift_reference("INTERNAL, CDCl3, 1, 225.0244"), Some((1.0, 225.0244)));
        assert_eq!(shift_reference("(INTERNAL, Methanol, 16384, 4.74)"), Some((16384.0, 4.74)));
        assert_eq!(shift_reference("INTERNAL, TMS"), None);
        assert!(names_a_standard("(INTERNAL, Methanol, 16384, 4.74)"));
        assert!(!names_a_standard("INTERNAL,  ,20000.5  ,0"));
    }

    #[test]
    fn centre_of_an_fid() {
        let point = Some((1.0, 12.0));
        let by_carrier = Reference { sf: Some(80.0), carrier: Some(80.0004), point, ..Reference::default() };
        assert!(close(centre_of_fid(100, 800.0, &by_carrier).1.unwrap(), 5.0));
        // The left edge lies at 12 ppm, 5 ppm from the centre at 80 MHz.
        let by_point = Reference { carrier: Some(80.000_56), point, ..Reference::default() };
        let (sf, centre) = centre_of_fid(100, 800.0, &by_point);
        assert!(close(sf.unwrap(), 80.0) && close(centre.unwrap(), 7.0));
    }

    #[test]
    fn the_transmitter_is_not_the_reference() {
        // Carbon spectrum from 205 to 5 ppm at 100 MHz, transmitter in the middle.
        let grid = Grid { size: 201, first: 20_500.0, step: -100.0 };
        let reference = Reference { carrier: Some(100.010_45), ..Reference::default() };
        let axis = shift_axis(grid, (20_500.0, 500.0), &reference, &mut Vec::new());
        assert!((axis.first - 205.0).abs() < 1e-3, "{}", axis.first);
        assert!((axis.reference_mhz.unwrap() - 100.0).abs() < 1e-5);
        // The same with the zero at the right edge and one point with a known shift.
        let reference = Reference { point: Some((1.0, 200.0)), ..reference };
        let axis = shift_axis(Grid { first: 20_000.0, ..grid }, (20_000.0, 0.0), &reference, &mut Vec::new());
        assert!(close(axis.first, 200.0) && (axis.reference_mhz.unwrap() - 100.0).abs() < 1e-3);
    }
}
