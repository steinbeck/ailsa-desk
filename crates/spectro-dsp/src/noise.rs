//! How strong the noise is, overall and where t1 noise makes it stronger.

use crate::error::{Error, Result};
use crate::stats::centre_and_spread;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spectro_io::Dataset;

/// Noise of a spectrum in units of its data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Noise {
    /// Standard deviation.
    pub sigma: f64,
    /// Middle of the noise: near 0 in phased spectra, clearly positive in magnitude spectra.
    pub offset: f64,
}

impl Noise {
    /// Height above the noise in standard deviations, without sign. 0 if there is no noise to compare with.
    pub fn ratio(&self, height: f64) -> f64 {
        if self.sigma > 0.0 { ((height - self.offset) / self.sigma).abs() } else { 0.0 }
    }

    /// The value that lies `times` standard deviations above (or, if negative, below) the noise.
    pub fn level(&self, times: f64) -> f64 {
        self.offset + times * self.sigma
    }
}

/// Noise of a series of values, measured where the least is going on.
///
/// The series is cut into pieces; each piece gives a median and a spread that single lines do not disturb. Pieces close
/// to the quietest quarter count.
pub fn series(values: &[f64]) -> Noise {
    let pieces = (values.len() / 128).clamp(1, 64);
    let length = values.len().div_ceil(pieces).max(1);
    let mut scratch = Vec::with_capacity(length);
    let measured = values.chunks(length).map(|c| {
        let (offset, sigma) = centre_and_spread(c.iter().copied(), &mut scratch);
        Noise { sigma, offset }
    });
    typical(measured.collect())
}

/// Common value of the quietest pieces.
fn typical(mut pieces: Vec<Noise>) -> Noise {
    // regions set to zero by a program say nothing about the noise
    pieces.retain(|p| p.sigma > 0.0);
    if pieces.is_empty() {
        return Noise::default();
    }
    pieces.sort_by(|a, b| a.sigma.total_cmp(&b.sigma));
    let quarter = pieces[pieces.len() / 4].sigma;
    let end = pieces.partition_point(|p| p.sigma <= 1.3 * quarter);
    let quiet = &pieces[..end];
    let sigma = quiet[quiet.len() / 2].sigma;
    let mut offsets: Vec<f64> = quiet.iter().map(|p| p.offset).collect();
    Noise { sigma, offset: crate::stats::median(&mut offsets) }
}

/// Noise of a matrix. Strong signals leave streaks along the indirect dimension (t1 noise); there the noise of the column
/// is far above that of the whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Noise2d {
    pub overall: Noise,
    /// One per row (value of the indirect dimension).
    pub rows: Vec<Noise>,
    /// One per column (value of the direct dimension).
    pub columns: Vec<Noise>,
}

impl Noise2d {
    /// The noise that counts for a point: the largest of overall, row and column.
    pub fn at(&self, row: usize, column: usize) -> Noise {
        let mut worst = self.overall;
        for other in [self.rows.get(row), self.columns.get(column)].into_iter().flatten() {
            if other.sigma > worst.sigma {
                worst = *other;
            }
        }
        worst
    }
}

/// Noise of a 1D spectrum or of a whole matrix.
pub fn overall(data: &Dataset) -> Result<Noise> {
    match data.axes.len() {
        1 => Ok(series(&data.block.re)),
        2 => Ok(matrix(data)?.overall),
        n => Err(Error::Dimensions(n)),
    }
}

/// Noise of a 2D spectrum, also per row and column.
pub fn matrix(data: &Dataset) -> Result<Noise2d> {
    let [f1, f2] = data.axes.as_slice() else { return Err(Error::Dimensions(data.axes.len())) };
    let (n1, n2) = (f1.size, f2.size);
    let values = &data.block.re;
    if values.is_empty() {
        return Err(Error::Empty);
    }
    if values.len() != n1 * n2 {
        return Err(Error::Inconsistent);
    }
    let piece = |(offset, sigma): (f64, f64)| Noise { sigma, offset };
    // a sample of about a thousand values is enough for a median
    let (every1, every2) = ((n1 / 1024).max(1), (n2 / 1024).max(1));
    let rows: Vec<Noise> = values
        .par_chunks(n2)
        .map_init(Vec::new, |scratch, row| piece(centre_and_spread(row.iter().step_by(every2).copied(), scratch)))
        .collect();
    const BLOCK: usize = 16;
    let columns: Vec<Noise> = (0..n2.div_ceil(BLOCK))
        .into_par_iter()
        .flat_map_iter(|block| {
            let (first, last) = (block * BLOCK, ((block + 1) * BLOCK).min(n2));
            let width = last - first;
            let mut gathered = Vec::with_capacity(width * n1.div_ceil(every1));
            for row in values.chunks_exact(n2).step_by(every1) {
                gathered.extend_from_slice(&row[first..last]);
            }
            let mut scratch = Vec::new();
            (0..width)
                .map(|j| piece(centre_and_spread(gathered[j..].iter().step_by(width).copied(), &mut scratch)))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut overall = typical(rows.clone());
    let by_columns = typical(columns.clone());
    if by_columns.sigma > 0.0 && (overall.sigma == 0.0 || by_columns.sigma < overall.sigma) {
        overall = by_columns;
    }
    Ok(Noise2d { overall, rows, columns })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Reproducible normally distributed numbers.
    pub(crate) fn gauss(n: usize, sigma: f64, seed: u64) -> Vec<f64> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut uniform = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..n)
            .map(|_| {
                let (u, v) = (uniform().max(1e-300), uniform());
                sigma * (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
            })
            .collect()
    }

    #[test]
    fn lines_and_a_zeroed_region_do_not_matter() {
        let mut v = gauss(32768, 3.0, 7);
        for k in (1000..20000).step_by(37) {
            v[k] += 5000.0;
        }
        v[30000..].fill(0.0);
        let n = series(&v);
        assert!((n.sigma - 3.0).abs() < 0.2, "{n:?}");
        assert!(n.offset.abs() < 0.3);
    }

    #[test]
    fn a_crowded_half_does_not_count() {
        // overlapping signals everywhere in the first half
        let mut v = gauss(32768, 1.0, 8);
        for (k, v) in v[..16384].iter_mut().enumerate() {
            *v += 6.0 * (k as f64 * 0.05).sin();
        }
        let n = series(&v);
        assert!((n.sigma - 1.0).abs() < 0.1, "{n:?}");
    }

    #[test]
    fn magnitude_noise_has_an_offset() {
        let (a, b) = (gauss(16384, 1.0, 1), gauss(16384, 1.0, 2));
        let v: Vec<f64> = a.iter().zip(&b).map(|(a, b)| a.hypot(*b)).collect();
        let n = series(&v);
        // Rayleigh distribution: median 1.177, standard deviation 0.655
        assert!((n.offset - 1.177).abs() < 0.05 && (n.sigma - 0.655).abs() < 0.05, "{n:?}");
    }
}
