//! Single traces of an unphased matrix. To phase a 2D spectrum by hand one looks at a few rows or columns with strong
//! signals far apart; turning only those takes microseconds instead of the tenth of a second a matrix needs.

use crate::error::{Error, Result};
use crate::process::{Parts, Unphased, combine, turn_both};
use crate::recipe::Recipe;
use crate::slices::nearest;
use crate::transform::{C64, rotation};
use rustfft::num_complex::Complex;
use spectro_io::{Block, Dataset};

impl Unphased {
    /// One line of the matrix with the phases of the recipe, without baseline correction. `along` is the dimension the
    /// trace runs along: 1 gives the row at a position of the indirect dimension, 0 the column at one of the direct dimension.
    pub fn trace(&self, recipe: &Recipe, along: usize, at: f64) -> Result<Dataset> {
        let Parts::Two { points, single } = &self.parts else { return Err(Error::Dimensions(1)) };
        let (axis, across) = match along {
            0 => (&self.axes()[0], &self.axes()[1]),
            1 => (&self.axes()[1], &self.axes()[0]),
            n => return Err(Error::Setting(format!("a matrix has no axis {n}"))),
        };
        let [d1, d2] = recipe.dims.as_slice() else {
            return Err(Error::Setting("settings do not match the number of dimensions".into()));
        };
        recipe.dims.iter().try_for_each(crate::recipe::DimRecipe::check)?;
        let fixed = nearest(across, at).ok_or(Error::OutOfRange)?;
        let n1 = self.axes()[0].size;
        let t1 = rotation(n1, d1.phase0, d1.phase1, d1.pivot, 0.0);
        let t2 = rotation(self.axes()[1].size, d2.phase0, d2.phase1, d2.pivot, 0.0);
        let wide = |z: Complex<f32>| C64::new(f64::from(z.re), f64::from(z.im));
        let re = (0..axis.size)
            .map(|k| {
                let (i, j) = if along == 1 { (fixed, k) } else { (k, fixed) };
                let [r, q] = points[j * n1 + i];
                let (r, q) = turn_both(wide(r), wide(q), t1[i], t2[j], *single);
                combine(r, q, d1.magnitude, d2.magnitude, *single)
            })
            .collect();
        Ok(Dataset {
            axes: vec![axis.clone()],
            block: Block { re, im: None },
            experiment: self.experiment().clone(),
            remarks: Vec::new(),
            x: None,
            vertical: None,
        })
    }

    /// Strongest points of the spectrum whatever its phase, as fractions of the axes (0 at the high-ppm edge), slowest
    /// dimension first. The first one is the strongest of all; each further one lies as far as possible along `along`
    /// from those before, among points with at least a tenth of the largest height. In 1D there is only the first.
    pub fn landmarks(&self, along: usize, most: usize) -> Vec<Vec<f64>> {
        let sizes: Vec<usize> = self.axes().iter().map(|a| a.size).collect();
        let fraction = |i: usize, d: usize| i as f64 / sizes[d] as f64;
        match &self.parts {
            Parts::One(line) => {
                let top = (0..line.len()).max_by(|a, b| line[*a].norm_sqr().total_cmp(&line[*b].norm_sqr()));
                top.map(|i| vec![fraction(i, 0)]).into_iter().collect()
            }
            Parts::Two { points, .. } => {
                let n1 = sizes[0];
                // the largest value of each line across `along`
                let mut best = vec![(0.0f32, 0usize); sizes[along.min(1)]];
                for (n, [r, q]) in points.iter().enumerate() {
                    let (i, j) = (n % n1, n / n1);
                    let (here, other) = if along == 1 { (j, i) } else { (i, j) };
                    let size = r.norm_sqr() + q.norm_sqr();
                    if size > best[here].0 {
                        best[here] = (size, other);
                    }
                }
                let highest = best.iter().map(|b| b.0).fold(0.0, f32::max);
                let mut chosen: Vec<usize> = Vec::new();
                while chosen.len() < most.max(1) {
                    let next = if chosen.is_empty() {
                        (0..best.len()).max_by(|a, b| best[*a].0.total_cmp(&best[*b].0))
                    } else {
                        let far = |k: usize| chosen.iter().map(|c| c.abs_diff(k)).min().unwrap_or(0);
                        // only the top of a signal counts, not its slope
                        let top = |k: usize| {
                            best[k.saturating_sub(3)..(k + 4).min(best.len())].iter().all(|b| b.0 <= best[k].0)
                        };
                        (0..best.len())
                            .filter(|k| best[*k].0 >= 0.01 * highest && top(*k) && far(*k) > best.len() / 20)
                            .max_by_key(|k| far(*k))
                    };
                    let Some(next) = next.filter(|k| best[*k].0 > 0.0) else { break };
                    chosen.push(next);
                }
                chosen
                    .into_iter()
                    .map(|k| {
                        let (i, j) = if along == 1 { (best[k].1, k) } else { (k, best[k].1) };
                        vec![fraction(i, 0), fraction(j, 1)]
                    })
                    .collect()
            }
        }
    }
}
