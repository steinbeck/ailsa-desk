//! From positions to places on the paper, and the numbers along an axis.

use spectro_io::{Axis, Unit};

/// A stretch of an axis laid over a length on the paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    /// Position at the start (left or top) and at the end.
    pub from: f64,
    pub to: f64,
    /// Place of the start and length on the paper.
    pub start: f64,
    pub length: f64,
}

impl Scale {
    pub fn place(&self, value: f64) -> f64 {
        self.start + (value - self.from) / (self.to - self.from) * self.length
    }

    pub fn contains(&self, value: f64) -> bool {
        let (low, high) = (self.from.min(self.to), self.from.max(self.to));
        value >= low && value <= high
    }
}

/// All of an axis, half a point beyond the first and the last one, in the direction in which people read it: shifts and
/// wavenumbers fall from left to right.
pub fn whole(axis: &Axis) -> [f64; 2] {
    let (a, b) = (axis.value(-0.5), axis.value(axis.size as f64 - 0.5));
    let falling = matches!(axis.unit, Unit::Ppm | Unit::PerCentimetre);
    if falling == (a > b) { [a, b] } else { [b, a] }
}

/// The part of `wish` that lies on the axis, in reading direction; all of it if nothing is left or nothing was asked for.
pub fn section(axis: &Axis, wish: Option<[f64; 2]>) -> [f64; 2] {
    let all = whole(axis);
    let (low, high) = (all[0].min(all[1]), all[0].max(all[1]));
    let Some([a, b]) = wish.filter(|w| w.iter().all(|v| v.is_finite())) else { return all };
    let (from, to) = (a.min(b).max(low), a.max(b).min(high));
    // Less than a few points is no picture.
    if to - from < 4.0 * axis.step.abs() {
        return all;
    }
    if all[0] > all[1] { [to, from] } else { [from, to] }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub value: f64,
    /// Number of a long tick; none for a short one.
    pub text: Option<String>,
}

/// Ticks at round numbers, long ones at least `room` apart.
pub fn ticks(scale: &Scale, room: f64) -> Vec<Tick> {
    let width = (scale.to - scale.from).abs();
    if width <= 0.0 || !width.is_finite() || scale.length < 10.0 {
        return Vec::new();
    }
    let rough = width * room / scale.length;
    let power = 10f64.powi(rough.log10().floor() as i32);
    let factor = [1.0, 2.0, 5.0].into_iter().find(|m| m * power >= rough).unwrap_or(10.0);
    let step = factor * power;
    let parts = if factor == 2.0 { 4.0 } else { 5.0 };
    let minor = step / parts;
    let digits = (-(step.log10() + 1e-9).floor()).max(0.0) as usize;
    let (low, high) = (scale.from.min(scale.to), scale.from.max(scale.to));
    let (first, last) = ((low / minor - 1e-9).ceil() as i64, (high / minor + 1e-9).floor() as i64);
    (first..=last)
        .map(|k| {
            let value = k as f64 * minor;
            let text = (k.rem_euclid(parts as i64) == 0).then(|| {
                let text = format!("{value:.digits$}");
                if text.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
                    text.trim_start_matches('-').to_owned()
                } else {
                    text.replace('-', "−")
                }
            });
            Tick { value, text }
        })
        .collect()
}

/// Moves places apart until none are closer than `gap`, keeping their order and staying near where they belong.
/// `places` must be sorted.
pub fn spread(places: &[f64], gap: f64, from: f64, to: f64) -> Vec<f64> {
    let mut groups: Vec<(f64, usize)> = Vec::new();
    let middle = |g: &(f64, usize)| g.0 / g.1 as f64;
    let half = |g: &(f64, usize)| (g.1 - 1) as f64 * gap / 2.0;
    for place in places {
        groups.push((*place, 1));
        while let [.., a, b] = groups.as_slice() {
            if (middle(b) - half(b)) - (middle(a) + half(a)) >= gap {
                break;
            }
            let joined = (a.0 + b.0, a.1 + b.1);
            groups.truncate(groups.len() - 2);
            groups.push(joined);
        }
    }
    let mut out: Vec<f64> = Vec::with_capacity(places.len());
    for g in &groups {
        let start = middle(g) - half(g);
        out.extend((0..g.1).map(|i| start + i as f64 * gap));
    }
    // Groups at the ends are pushed inwards; what they push into moves along.
    let mut least = from;
    for place in &mut out {
        *place = place.max(least);
        least = *place + gap;
    }
    let mut most = to;
    for place in out.iter_mut().rev() {
        *place = place.min(most);
        most = *place - gap;
    }
    out
}

/// `¹³C (ppm)`
pub fn axis_name(axis: &Axis) -> String {
    let unit = match axis.unit {
        Unit::Ppm => "ppm",
        Unit::Hertz => "Hz",
        Unit::Seconds => "s",
        Unit::PerCentimetre => "cm⁻¹",
        Unit::Nanometre => "nm",
        Unit::MassToCharge => return "m/z".to_owned(),
        Unit::Points => return String::new(),
        // The same in both languages; pictures without a window have no others.
        Unit::Rows => return "#".to_owned(),
    };
    match &axis.nucleus {
        Some(nucleus) => format!("{} ({unit})", nucleus_name(nucleus)),
        None => unit.to_owned(),
    }
}

/// `13C` as `¹³C`.
pub fn nucleus_name(nucleus: &str) -> String {
    const HIGH: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut leading = true;
    nucleus
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(d) if leading => HIGH[d as usize],
            _ => {
                leading = false;
                c
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectro_io::Domain;

    fn axis() -> Axis {
        Axis::new(1001, Domain::Frequency, Unit::Ppm, 10.0, -0.01)
    }

    #[test]
    fn a_section_is_cut_to_the_axis_and_turned_to_reading_direction() {
        let near = |a: [f64; 2], b: [f64; 2]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(section(&axis(), None), [10.005, -0.005]));
        assert!(near(section(&axis(), Some([2.0, 5.0])), [5.0, 2.0]));
        assert!(near(section(&axis(), Some([20.0, 5.0])), [10.005, 5.0]));
        assert!(near(section(&axis(), Some([30.0, 20.0])), [10.005, -0.005]));
        assert!(near(section(&axis(), Some([f64::NAN, 5.0])), [10.005, -0.005]));
    }

    #[test]
    fn ticks_are_round_and_apart() {
        let scale = Scale { from: 8.0, to: 0.0, start: 0.0, length: 800.0 };
        let long: Vec<Tick> = ticks(&scale, 60.0).into_iter().filter(|t| t.text.is_some()).collect();
        assert_eq!(
            long.iter().filter_map(|t| t.text.as_deref()).collect::<Vec<_>>(),
            ["0", "1", "2", "3", "4", "5", "6", "7", "8"]
        );
        let scale = Scale { from: 0.35, to: -0.12, start: 0.0, length: 400.0 };
        let long: Vec<String> = ticks(&scale, 60.0).into_iter().filter_map(|t| t.text).collect();
        assert_eq!(long, ["−0.1", "0.0", "0.1", "0.2", "0.3"]);
    }

    #[test]
    fn labels_never_overlap_and_stay_inside() {
        let places = [1.0, 2.0, 3.0, 50.0, 51.0, 98.0, 99.0];
        let out = spread(&places, 10.0, 0.0, 100.0);
        assert!(out.windows(2).all(|w| w[1] - w[0] >= 10.0 - 1e-9), "{out:?}");
        assert!(out[0] >= 0.0 && out[6] <= 100.0);
        assert_eq!(spread(&[5.0, 40.0], 10.0, 0.0, 100.0), [5.0, 40.0]);
    }

    #[test]
    fn nuclei_read_like_in_print() {
        assert_eq!(nucleus_name("13C"), "¹³C");
        assert_eq!(nucleus_name("1H"), "¹H");
    }
}
