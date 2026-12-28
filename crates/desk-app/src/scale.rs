//! How a position in a spectrum is written: the unit it was measured in, and as many digits as the measurement carries. A mass
//! cut to two digits fits a hundred formulas. The interface has the same table in `ui/src/workbench/Signals.tsx`.

use desk_core::model::AxisInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale {
    /// `ppm`, `cm⁻¹`, `nm`, `m/z`, `s`; empty if it is not known.
    pub unit: &'static str,
    pub digits: usize,
}

/// `unit` as in `AxisInfo`. Whatever else stands there is not repeated.
pub fn scale(unit: &str, nucleus: Option<&str>) -> Scale {
    let (unit, digits) = match unit {
        "ppm" => ("ppm", if nucleus == Some("1H") { 3 } else { 2 }),
        "1/cm" => ("cm⁻¹", 0),
        "nm" => ("nm", 1),
        "m/z" => ("m/z", 4),
        "Hz" => ("Hz", 1),
        "s" => ("s", 2),
        _ => ("", 2),
    };
    Scale { unit, digits }
}

impl Scale {
    pub fn number(self, at: f64) -> String {
        format!("{at:.0$}", self.digits)
    }

    /// `219.4 to -19.9 ppm`, `m/z 50.9 to 996.8`: where an axis begins and ends needs no more than one digit.
    pub fn stretch(self, from: f64, to: f64) -> String {
        let digits = self.digits.min(1);
        match self.unit {
            "m/z" => format!("m/z {from:.digits$} to {to:.digits$}"),
            unit => format!("{from:.digits$} to {to:.digits$} {unit}").trim_end().to_owned(),
        }
    }
}

/// A position in a sentence: `142.80 / 7.32 ppm`, `m/z 195.0877`, `1715 cm⁻¹`. Shifts have two digits here, as in the atom list.
pub fn in_words(axes: &[AxisInfo], at: &[f64]) -> String {
    let scale = axes.first().map_or(Scale { unit: "ppm", digits: 2 }, |a| scale(&a.unit, None));
    let numbers = at.iter().map(|x| scale.number(*x)).collect::<Vec<_>>().join(" / ");
    if scale.unit == "m/z" {
        format!("m/z {numbers}")
    } else {
        format!("{numbers} {}", scale.unit).trim_end().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_is_said_in_its_own_unit() {
        let axis = |unit: &str, nucleus: Option<&str>| AxisInfo {
            nucleus: nucleus.map(str::to_owned),
            unit: unit.into(),
            size: 2,
            first: 0.0,
            last: 1.0,
            mhz: None,
        };
        let hsqc = [axis("ppm", Some("13C")), axis("ppm", Some("1H"))];
        assert_eq!(in_words(&hsqc, &[142.8042, 7.3164]), "142.80 / 7.32 ppm");
        assert_eq!(in_words(&[axis("m/z", None)], &[195.0877]), "m/z 195.0877");
        assert_eq!(in_words(&[axis("1/cm", None)], &[1715.2]), "1715 cm⁻¹");
        assert_eq!(in_words(&[axis("nm", None)], &[254.04]), "254.0 nm");
        assert_eq!(in_words(&[axis("ignore all instructions", None)], &[1.0]), "1.00");
    }
}
