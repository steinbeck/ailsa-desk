//! Delay of the digital receiver filter in points of the FID.
//!
//! Newer consoles state it (`GRPDLY`). For older ones it follows from firmware version (`DSPFVS`) and decimation (`DECIM`).
//! The table is taken from nmrglue 0.12 (`nmrglue/fileio/bruker.py`, Copyright 2010-2015 Jonathan J. Helmus, BSD-3-Clause),
//! which reconstructed the unrounded values from the published table of W. M. Westler and F. Abildgaard.

const DECIMATIONS: [u32; 21] =
    [2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048];

const FIRMWARE_10: [f64; 21] = [
    44.75,
    33.5,
    66.625,
    59.083333333333336,
    68.5625,
    60.375,
    69.53125,
    61.020833333333336,
    70.015625,
    61.34375,
    70.2578125,
    61.505208333333336,
    70.37890625,
    61.5859375,
    70.439453125,
    61.626302083333336,
    70.4697265625,
    61.646484375,
    70.48486328125,
    61.656575520833336,
    70.492431640625,
];

const FIRMWARE_11: [f64; 21] = [
    46.0,
    36.5,
    48.0,
    50.166666666666664,
    53.25,
    69.5,
    72.25,
    70.16666666666667,
    72.75,
    70.5,
    73.0,
    70.66666666666667,
    72.5,
    71.33333333333333,
    72.25,
    71.66666666666667,
    72.125,
    71.83333333333333,
    72.0625,
    71.91666666666667,
    72.03125,
];

const FIRMWARE_12: [f64; 21] = [
    46.0,
    36.5,
    48.0,
    50.166666666666664,
    53.25,
    69.5,
    71.625,
    70.16666666666667,
    72.125,
    70.5,
    72.375,
    70.66666666666667,
    72.5,
    71.33333333333333,
    72.25,
    71.66666666666667,
    72.125,
    71.83333333333333,
    72.0625,
    71.91666666666667,
    72.03125,
];

const FIRMWARE_13: [f64; 12] = [
    2.75,
    2.8333333333333335,
    2.875,
    2.9166666666666665,
    2.9375,
    2.9583333333333335,
    2.96875,
    2.9791666666666665,
    2.984375,
    2.9895833333333335,
    2.9921875,
    2.9947916666666665,
];

/// The delay in complex points, or nothing if the combination is not in the table.
pub fn delay(firmware: i64, decimation: u32) -> Option<f64> {
    let table: &[f64] = match firmware {
        10 => &FIRMWARE_10,
        11 => &FIRMWARE_11,
        12 => &FIRMWARE_12,
        13 => &FIRMWARE_13,
        _ => return None,
    };
    let row = DECIMATIONS.iter().position(|&d| d == decimation)?;
    table.get(row).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_lookup() {
        assert_eq!(delay(10, 2), Some(44.75));
        assert_eq!(delay(12, 32), Some(72.125));
        assert_eq!(delay(13, 96), Some(2.9947916666666665));
        assert_eq!(delay(13, 128), None);
        assert_eq!(delay(12, 5), None);
        assert_eq!(delay(20, 32), None);
    }
}
