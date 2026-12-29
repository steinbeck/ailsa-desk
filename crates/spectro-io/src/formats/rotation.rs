//! Raw data that turn the other way than the console of the vendor records them.
//!
//! TopSpin has a switch for them, `REVERSE`, per dimension: "yes" mirrors the spectrum after the transform. It sets the
//! switch itself when it converts data of Varian, Magritek and Oxford Instruments write it into their JCAMP-DX files. Whoever
//! ignores it gets a mirrored spectrum that looks perfectly plausible.
//!
//! The readers do not pass the switch on but change the numbers, so that the conventions at [`Block`] and [`Encoding2D`]
//! hold for these data as well.

use crate::data::{Axis, Block, Encoding2D};

/// What the file demands: mirror the direct dimension, mirror the indirect one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reverse {
    pub direct: bool,
    pub indirect: bool,
}

pub const TURNED: &str =
    "the file says that the spectrum has to be turned round (REVERSE= yes); this was taken into account";
pub const NOT_TURNED: &str = "the file says that the indirect axis has to be turned round (REVERSE= yes), which is not possible with raw data of this kind; after an own transform it is mirrored";

/// Changes the sense of rotation of raw data. `axes` are those of the data, indirect dimension first. Returns a remark if
/// something was done or could not be done.
pub fn reverse(block: &mut Block, axes: &[Axis], wanted: Reverse) -> Option<&'static str> {
    let (indirect, direct) = match axes {
        [direct] => (None, direct),
        [indirect, direct] => (Some(indirect), direct),
        _ => return None,
    };
    let columns = direct.size.max(1);
    // One detector alone does not tell the two sides apart; its spectrum is its own mirror image.
    let turn_direct = wanted.direct && direct.encoding != Some(Encoding2D::Qf);
    if turn_direct {
        match &mut block.im {
            Some(im) => negate(im.iter_mut()),
            // Cosine and sine in turn.
            None => block.re.chunks_mut(columns).for_each(|row| negate(row.iter_mut().skip(1).step_by(2))),
        }
    }
    // Rows whose evolution time turns the phase of the whole signal were turned round with it.
    let Some((axis, encoding)) = indirect.and_then(|axis| Some((axis, axis.encoding?))) else {
        return turn_direct.then_some(TURNED);
    };
    let coupled = turn_direct && matches!(encoding, Encoding2D::EchoAntiecho | Encoding2D::Qf);
    if wanted.indirect == coupled {
        return (turn_direct || wanted.indirect).then_some(TURNED);
    }
    let parts = std::iter::once(&mut block.re).chain(&mut block.im);
    match encoding {
        Encoding2D::EchoAntiecho => {
            for part in parts {
                for pair in part.chunks_exact_mut(2 * columns) {
                    let (echo, antiecho) = pair.split_at_mut(columns);
                    echo.swap_with_slice(antiecho);
                }
            }
        }
        // The second row of each pair holds the sine.
        Encoding2D::States | Encoding2D::StatesTppi => {
            parts.for_each(|part| part.chunks_mut(columns).skip(1).step_by(2).for_each(|row| negate(row.iter_mut())));
        }
        // Every other half increment, wherever it was recorded.
        Encoding2D::Tppi | Encoding2D::Qsec => {
            let is_odd =
                |row: usize| axis.sampling.as_ref().and_then(|s| s.positions.get(row)).copied().unwrap_or(row) % 2 == 1;
            for part in parts {
                let rows = part.chunks_mut(columns).enumerate().filter(|(row, _)| is_odd(*row));
                rows.for_each(|(_, row)| negate(row.iter_mut()));
            }
        }
        Encoding2D::Qf => return Some(NOT_TURNED),
    }
    Some(TURNED)
}

fn negate<'a>(values: impl Iterator<Item = &'a mut f64>) {
    values.for_each(|v| *v = -*v);
}

#[cfg(test)]
#[allow(clippy::cast_precision_loss, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::data::{Domain, Sampling, Unit};
    use std::f64::consts::{PI, TAU};

    const WIDTH: f64 = 1000.0;

    /// One signal at the given distances from the centres in Hz, recorded as `Block` and `Encoding2D` describe it.
    fn signal(
        nu1: f64,
        nu2: f64,
        encoding: Encoding2D,
        sequential: bool,
        list: Option<&[usize]>,
    ) -> (Block, Vec<Axis>) {
        let (rows, columns) = (8, 6);
        let mut indirect = Axis::new(rows, Domain::Time, Unit::Seconds, 0.0, 1.0);
        indirect.encoding = Some(encoding);
        indirect.sampling = list.map(|list| Sampling { grid: 64, positions: list.to_vec() });
        let mut direct = Axis::new(columns, Domain::Time, Unit::Seconds, 0.0, 1.0);
        direct.encoding = sequential.then_some(Encoding2D::Qsec);
        let at = |k: usize| list.map_or(k, |list| list[k]) as f64;
        let (mut re, mut im) = (Vec::new(), Vec::new());
        for row in 0..rows {
            let pair = TAU * nu1 * at(row / 2) / WIDTH;
            let half = TAU * at(row) / (2.0 * WIDTH);
            let sine = row % 2 == 1;
            let (amplitude, turn) = match encoding {
                Encoding2D::Qf => (1.0, -TAU * nu1 * at(row) / WIDTH),
                Encoding2D::EchoAntiecho => (1.0, if sine { pair } else { -pair }),
                Encoding2D::States => (if sine { pair.sin() } else { pair.cos() }, 0.0),
                Encoding2D::StatesTppi => {
                    let sign = (PI * at(row / 2)).cos();
                    (sign * if sine { pair.sin() } else { pair.cos() }, 0.0)
                }
                Encoding2D::Tppi => ((half * (WIDTH / 2.0 - nu1)).cos(), 0.0),
                Encoding2D::Qsec => {
                    (if (at(row) as usize) % 2 == 1 { (half * nu1).sin() } else { (half * nu1).cos() }, 0.0)
                }
            };
            for column in 0..columns {
                let angle = TAU * nu2 * column as f64 / WIDTH + turn;
                if sequential {
                    re.push(amplitude * if column % 2 == 0 { angle.cos() } else { angle.sin() });
                } else {
                    re.push(amplitude * angle.cos());
                    im.push(amplitude * angle.sin());
                }
            }
        }
        (if sequential { Block::real(re) } else { Block::complex(re, im) }, vec![indirect, direct])
    }

    fn same(a: &Block, b: &Block) -> bool {
        let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        near(&a.re, &b.re)
            && match (&a.im, &b.im) {
                (Some(a), Some(b)) => near(a, b),
                (None, None) => true,
                _ => false,
            }
    }

    #[test]
    fn a_turned_signal_is_the_signal_on_the_other_side_of_the_centre() {
        use Encoding2D::*;
        let list = [0, 7, 3, 12, 40, 5, 6, 21];
        let (nu1, nu2) = (170.0, 310.0);
        for encoding in [Qf, Qsec, Tppi, States, StatesTppi, EchoAntiecho] {
            for (sequential, sampled) in [(false, false), (true, false), (false, true)] {
                for (turn1, turn2) in [(false, false), (false, true), (true, false), (true, true)] {
                    let list = sampled.then_some(&list[..]);
                    let (mut block, axes) = signal(nu1, nu2, encoding, sequential, list);
                    let said = reverse(&mut block, &axes, Reverse { direct: turn2, indirect: turn1 });
                    let sign = |turn| if turn { -1.0 } else { 1.0 };
                    let (expected, _) = signal(sign(turn1) * nu1, sign(turn2) * nu2, encoding, sequential, list);
                    let what = format!("{encoding:?}, sequential {sequential}, sampled {sampled}, {turn1} {turn2}");
                    // Without quadrature both dimensions turn together or not at all.
                    let possible = encoding != Qf || turn1 == turn2;
                    assert_eq!(same(&block, &expected), possible, "{what}");
                    let words = if !(turn1 || turn2) { None } else { Some(if possible { TURNED } else { NOT_TURNED }) };
                    assert_eq!(said, words, "{what}");
                }
            }
        }
    }

    #[test]
    fn a_single_detector_has_no_sides() {
        let mut direct = Axis::new(4, Domain::Time, Unit::Seconds, 0.0, 1.0);
        direct.encoding = Some(Encoding2D::Qf);
        let mut block = Block::real(vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(reverse(&mut block, &[direct], Reverse { direct: true, indirect: false }), None);
        assert_eq!(block.re, [1.0, 2.0, 3.0, 4.0]);
    }
}
