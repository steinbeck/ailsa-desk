//! The few pieces of linear algebra needed here.

/// Solves `a x = b` for a small dense system (row-major) with pivoting; `b` becomes `x`. False if it is singular.
pub(crate) fn solve(a: &mut [f64], b: &mut [f64]) -> bool {
    let n = b.len();
    for c in 0..n {
        let Some(p) = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs())) else { return false };
        let pivot = a[p * n + c];
        if !pivot.is_finite() || pivot.abs() < 1e-300 {
            return false;
        }
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
            }
            b.swap(c, p);
        }
        for i in c + 1..n {
            let f = a[i * n + c] / pivot;
            if f != 0.0 {
                for k in c..n {
                    a[i * n + k] -= f * a[c * n + k];
                }
                b[i] -= f * b[c];
            }
        }
    }
    for c in (0..n).rev() {
        let sum: f64 = (c + 1..n).map(|k| a[c * n + k] * b[k]).sum();
        b[c] = (b[c] - sum) / a[c * n + c];
    }
    b.iter().all(|v| v.is_finite())
}

/// Weighted least squares: rows of the design matrix come from `row(i, &mut out)`, targets and weights from `target(i)`.
pub(crate) fn least_squares(
    count: usize,
    unknowns: usize,
    row: impl Fn(usize, &mut [f64]),
    target: impl Fn(usize) -> (f64, f64),
) -> Option<Vec<f64>> {
    let mut a = vec![0.0; unknowns * unknowns];
    let mut b = vec![0.0; unknowns];
    let mut x = vec![0.0; unknowns];
    for i in 0..count {
        let (y, w) = target(i);
        if w == 0.0 {
            continue;
        }
        row(i, &mut x);
        for p in 0..unknowns {
            let f = w * x[p];
            b[p] += f * y;
            for q in p..unknowns {
                a[p * unknowns + q] += f * x[q];
            }
        }
    }
    for p in 0..unknowns {
        for q in 0..p {
            a[p * unknowns + q] = a[q * unknowns + p];
        }
        // keeps an undetermined direction at zero instead of failing
        a[p * unknowns + p] *= 1.0 + 1e-12;
    }
    solve(&mut a, &mut b).then_some(b)
}

/// Solves `(W + stiffness D'D) z = W y`, D being second differences, and writes `z`. Linear in the number of points.
pub(crate) fn smooth(y: &[f64], w: &[f64], stiffness: f64, z: &mut Vec<f64>) -> bool {
    let n = y.len();
    z.clear();
    if n < 3 {
        z.extend_from_slice(y);
        return true;
    }
    // banded LDL' factorisation with two sub-diagonals
    let (mut d, mut e, mut f) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let l = stiffness;
    for i in 0..n {
        let edge = i.min(n - 1 - i);
        let diagonal = match edge {
            0 => 1.0,
            1 => 5.0,
            _ => 6.0,
        };
        let diagonal = if n == 3 && i == 1 {
            4.0
        } else if n == 4 && edge == 1 {
            5.0
        } else {
            diagonal
        };
        let mut di = w[i] + l * diagonal + 1e-12 * l.max(1.0);
        if i >= 1 {
            di -= e[i - 1] * e[i - 1] * d[i - 1];
        }
        if i >= 2 {
            di -= f[i - 2] * f[i - 2] * d[i - 2];
        }
        if !di.is_finite() || di <= 0.0 {
            return false;
        }
        d[i] = di;
        if i + 1 < n {
            let next = if i == 0 || i + 2 == n { -2.0 } else { -4.0 };
            let mut ei = l * next;
            if i >= 1 {
                ei -= e[i - 1] * d[i - 1] * f[i - 1];
            }
            e[i] = ei / di;
        }
        if i + 2 < n {
            f[i] = l / di;
        }
    }
    for i in 0..n {
        let mut v = w[i] * y[i];
        if i >= 1 {
            v -= e[i - 1] * z[i - 1];
        }
        if i >= 2 {
            v -= f[i - 2] * z[i - 2];
        }
        z.push(v);
    }
    for i in 0..n {
        z[i] /= d[i];
    }
    for i in (0..n).rev() {
        if i + 1 < n {
            z[i] -= e[i] * z[i + 1];
        }
        if i + 2 < n {
            z[i] -= f[i] * z[i + 2];
        }
    }
    z.iter().all(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_system() {
        let mut a = [0.0, 2.0, 1.0, 1.0, 1.0, 0.0, 3.0, 0.0, 1.0];
        let mut b = [5.0, 3.0, 6.0];
        assert!(solve(&mut a, &mut b));
        let (x, y, z) = (b[0], b[1], b[2]);
        assert!((2.0 * y + z - 5.0).abs() < 1e-12 && (x + y - 3.0).abs() < 1e-12 && (3.0 * x + z - 6.0).abs() < 1e-12);
        assert!(!solve(&mut [1.0, 2.0, 2.0, 4.0], &mut [1.0, 1.0]));
    }

    #[test]
    fn smoother_solves_its_equations() {
        for n in [3, 4, 5, 6, 40] {
            let y: Vec<f64> = (0..n).map(|i| ((i * 7919) % 13) as f64).collect();
            let w: Vec<f64> = (0..n).map(|i| 0.1 + ((i * 31) % 5) as f64).collect();
            let l = 12.5;
            let mut z = Vec::new();
            assert!(smooth(&y, &w, l, &mut z));
            // residual of the normal equations, with D applied explicitly
            let second: Vec<f64> = (0..n - 2).map(|i| z[i] - 2.0 * z[i + 1] + z[i + 2]).collect();
            for i in 0..n {
                let mut r = w[i] * (z[i] - y[i]);
                for (k, c) in [(0usize, 1.0), (1, -2.0), (2, 1.0)] {
                    if i >= k && i - k < n - 2 {
                        r += l * c * second[i - k];
                    }
                }
                assert!(r.abs() < 1e-6, "n {n} row {i}: {r}");
            }
        }
    }
}
