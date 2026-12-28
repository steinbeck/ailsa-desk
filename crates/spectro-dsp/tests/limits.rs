//! The limits of `docs/dev/tolerances.md` for the automatic phase and the baseline, on real spectra with the usual settings.
//!
//! What misses a limit is named below one by one, with the reason and how far it is off. A new miss is an error, and so is an entry
//! that is no longer needed: whoever improves the phase takes it out.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod real;

use spectro_io::Dataset;
use spectro_io::source::Source;

/// Spectra whose stored phase belongs to them; with raw data and the spectrum of the vendor.
const PHASED: &[(&str, &[&str])] = &[
    ("porella-07", &["1", "2", "3", "5"]),
    ("bruker-sucrose-neo", &["1"]),
    ("bruker-caffeine-drx700", &["1", "2", "3", "4", "6"]),
    ("bruker-ibuprofen-xwinnmr", &["1", "2", "3", "4"]),
    ("bruker-quinoxaline", &["70"]),
    ("bruker-spirocyclobutane", &["1H", "13C{1H}"]),
    ("nmredata-eugenol", &["1", "2"]),
    ("exercise-anethole", &["1", "2", "4", "5"]),
    ("exercise-galanthamine", &["1", "2", "3", "4", "5"]),
    ("bruker-chromene-amx500", &["1", "2", "5"]),
    ("bruker-nus-isoflavone", &["70", "71"]),
];

/// `NAME= value` of a parameter file, read here and not by the readers of this project.
fn parameters(source: &dyn Source, path: &str) -> Option<impl Fn(&str) -> f64 + use<>> {
    let text = String::from_utf8_lossy(&source.read(path).ok()?).into_owned();
    Some(move |name: &str| {
        let start = format!("##${name}=");
        text.lines().find_map(|l| l.strip_prefix(&start)?.trim().parse().ok()).unwrap_or(0.0)
    })
}

/// Phases of the vendor, slowest dimension first. None for magnitudes.
fn vendors_phases(id: &str, experiment: &str, dimensions: usize) -> Option<Vec<[f64; 2]>> {
    let (source, path) = real::open(id, experiment)?;
    let names: &[&str] = if dimensions == 2 { &["proc2s", "procs"] } else { &["procs"] };
    let all = names.iter().map(|name| {
        let p = parameters(source.as_ref(), &format!("{path}/pdata/1/{name}"))?;
        (p("PH_mod") != 2.0).then(|| [p("PHC0"), p("PHC1")])
    });
    all.collect()
}

/// Strongest separate points, as fractions of the axes.
fn strongest(d: &Dataset, count: usize) -> Vec<Vec<f64>> {
    let shape = d.shape();
    let (rows, columns) = if shape.len() == 2 { (shape[0], shape[1]) } else { (1, shape[0]) };
    let gap = |n: usize| (n / 200).max(3);
    let mut v: Vec<f64> = d.block.re.iter().map(|v| v.abs()).collect();
    let highest = v.iter().copied().fold(0.0, f64::max);
    let mut found = Vec::new();
    while found.len() < count {
        let (i, top) = v.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        if top < 0.02 * highest {
            break;
        }
        let (r, c) = (i / columns, i % columns);
        let (x, y) = (c as f64 / columns as f64, r as f64 / rows as f64);
        found.push(if shape.len() == 2 { vec![y, x] } else { vec![x] });
        for row in r.saturating_sub(if rows > 1 { gap(rows) } else { 0 })..=(r + gap(rows)).min(rows - 1) {
            for column in c.saturating_sub(gap(columns))..=(c + gap(columns)).min(columns - 1) {
                v[row * columns + column] = 0.0;
            }
        }
    }
    found
}

/// Compares what was measured with a limit and the list of known misses, and reports everything that does not agree at once.
fn judge(measured: &[(String, f64)], limit: f64, known: &[(&str, f64, &str)]) {
    let mut wrong = Vec::new();
    for (name, value) in measured {
        match known.iter().find(|k| k.0 == name) {
            None if value.abs() > limit => wrong.push(format!("{name}: {value:.2} is more than {limit}")),
            Some((_, most, _)) if value.abs() > *most => {
                wrong.push(format!("{name}: {value:.2} is worse than the known {most}"));
            }
            Some(_) if value.abs() <= limit => {
                wrong.push(format!("{name}: {value:.2} keeps the limit, take it off the list of misses"));
            }
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Largest deviation in degrees, and why. Everything else stays within 5 degrees at each of the strongest five lines.
const PHASE_MISSES: &[(&str, f64, &str)] = &[
    ("porella-07/3", 7.5, "DEPT-135: 7.0 with the usual 1 Hz of broadening, 4.0 with the 2 Hz the vendor used"),
    ("bruker-nus-isoflavone/71", 8.5, "13C: one line of five, 5.5 with 2 Hz of broadening; the others are within 5"),
    (
        "bruker-chromene-amx500/2",
        11.0,
        "13C of 1994, phased by hand then; the lines of the vendor differ among themselves",
    ),
    ("bruker-chromene-amx500/5", 5.5, "HMQC of 1994, phased by hand then"),
    (
        "bruker-caffeine-drx700/4",
        15.0,
        "HSQC of a small molecule, five lines in all; phased by hand without a first-order term",
    ),
    ("bruker-caffeine-drx700/6", 9.5, "HMQC with 15N, three lines in all; phased by hand without a first-order term"),
    (
        "exercise-anethole/5",
        43.0,
        "HSQC: a real error in the indirect dimension, the methyl group is visibly dispersive",
    ),
    (
        "exercise-galanthamine/3",
        53.0,
        "COSY with a double quantum filter: antiphase lines have no common phase; called doubtful",
    ),
    ("exercise-galanthamine/4", 17.0, "NOESY: weak cross-peaks beside a strong diagonal; 4 at the strongest lines"),
];

#[test]
fn automatic_phase() {
    let mut measured = Vec::new();
    for (id, experiments) in PHASED {
        for experiment in *experiments {
            let Some((raw, vendor)) = real::both(id, experiment) else { continue };
            let Some(theirs) = vendors_phases(id, experiment, raw.dimensions()) else { continue };
            let Some((_, ours)) = real::usual(&raw) else { panic!("{id}/{experiment}: no signal to go by") };
            let errors = strongest(&vendor, 5).into_iter().map(|at| {
                let all = ours.dims.iter().zip(&theirs).zip(at);
                let sum: f64 = all.map(|((o, t), x)| o.phase0 + o.phase1 * x - t[0] - t[1] * x).sum();
                (sum + 90.0).rem_euclid(180.0) - 90.0
            });
            let worst = errors.fold(0.0, |worst: f64, e| if e.abs() > worst.abs() { e } else { worst });
            eprintln!("{id}/{experiment}: {worst:+.1}° at the worst of the five strongest lines");
            measured.push((format!("{id}/{experiment}"), worst));
        }
    }
    judge(&measured, 5.0, PHASE_MISSES);
}

/// 1D measurements of several laboratories and three kinds of instrument. Not among them: sucrose in water, where the foot of the
/// solvent leaves no point without signal, and no line of the 13C spectrum stands out.
const FLAT: &[(&str, &[&str])] = &[
    ("porella-07", &["1", "2", "3"]),
    ("bruker-caffeine-drx700", &["1", "2"]),
    ("bruker-ibuprofen-xwinnmr", &["1", "2", "3", "4"]),
    ("bruker-quinoxaline", &["70"]),
    ("bruker-spirocyclobutane", &["1H", "13C{1H}"]),
    ("nmredata-eugenol", &["1", "2"]),
    ("exercise-anethole", &["1", "2"]),
    ("exercise-galanthamine", &["1", "2"]),
    ("varian-ephedrine-400", &["Ephedrine-400 MHz", "Pseudoephedrine-400 MHz"]),
    (
        "varian-hygrophorone",
        &["10b_HEE311_20140219_08.1H.fid", "10b_HEE311_20140219_08.13C.fid", "10b_HEE311_20140219_08.dept.fid"],
    ),
    ("varian-abienol", &["1", "2"]),
    ("jeol-ephedrine-500", &["Ephedrine-500 HMz.jdf", "Pseudoephedrine-500 MHz.jdf"]),
    ("jeol-dept-samara", &["1H_3b-1.jdf", "DEPT135_3b-1.jdf"]),
    ("varian-coprisamide-2d", &["CARBON_01.fid", "PROTON_01.fid"]),
    ("bruker-chromene-amx500", &["1", "2"]),
    ("bruker-nus-isoflavone", &["70", "71"]),
];

/// Points without signal and the noise, by other means than in the crate: every line keeps the points away from it at which a
/// Lorentzian foot of its width is above 0.3 standard deviations. The outermost 3 % on each side, bent by the filter of the
/// receiver, are left out. The same as `free` in `tests/judge/flat.py`.
fn signal_free(y: &[f64]) -> (Vec<bool>, f64) {
    let n = y.len();
    let middle = |mut v: Vec<f64>| -> f64 {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    // a running median follows everything slow; every eighth of its width is close enough
    let half = (n / 400).max(2);
    let every = (half / 4).max(1);
    let slow: Vec<f64> =
        (0..n).step_by(every).map(|i| middle(y[i.saturating_sub(half)..(i + half + 1).min(n)].to_vec())).collect();
    let fast: Vec<f64> = y
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let (k, part) = (i / every, (i % every) as f64 / every as f64);
            let next = slow[(k + 1).min(slow.len() - 1)];
            v - slow[k] * (1.0 - part) - next * part
        })
        .collect();
    let mut spreads: Vec<f64> = fast
        .chunks(n.div_ceil(64))
        .map(|p| {
            let m = middle(p.to_vec());
            1.4826 * middle(p.iter().map(|v| (v - m).abs()).collect())
        })
        .collect();
    spreads.sort_by(f64::total_cmp);
    let sigma = spreads[spreads.len() / 4];
    let edge = n * 3 / 100;
    let mut free: Vec<bool> = (0..n).map(|i| i >= edge && i < n - edge).collect();
    let a: Vec<f64> = fast.iter().map(|v| v.abs()).collect();
    for i in 1..n - 1 {
        if a[i] <= 6.0 * sigma || a[i] < a[i - 1] || a[i] < a[i + 1] {
            continue;
        }
        let left = (1..400).find(|d| i < *d || a[i - d] < a[i] / 2.0).unwrap_or(400);
        let right = (1..400).find(|d| i + d >= n || a[i + d] < a[i] / 2.0).unwrap_or(400);
        let reach = (left.min(right) as f64 * (a[i] / (0.3 * sigma)).sqrt()).ceil() as usize;
        free[i.saturating_sub(reach)..(i + reach + 1).min(n)].fill(false);
    }
    (free, sigma)
}

/// Mean of the signal-free regions in standard deviations of the noise, and why. Everything else stays below 0.5.
///
/// In all but the last the polynomial of fifth order leaves 4 to 8 standard deviations between the strong lines of the aliphatic
/// protons, and next to nothing elsewhere; the smooth curve leaves about 1 there and keeps the limit.
const BASELINE_MISSES: &[(&str, f64, &str)] = &[
    ("nmredata-eugenol/1", 0.75, "1H, feet of the strong lines below 4 ppm"),
    ("exercise-anethole/1", 0.56, "1H, feet of the two methyl groups"),
    ("exercise-galanthamine/1", 0.95, "1H, feet of the strong lines between 1.5 and 4 ppm"),
    ("bruker-nus-isoflavone/70", 0.56, "1H, feet of the strong lines; here the smooth curve is no better"),
    (
        "varian-coprisamide-2d/PROTON_01.fid",
        4.5,
        "1H of a peptide: hardly a gap between its lines, no method is below 1.6",
    ),
];

#[test]
fn baseline() {
    let mut measured = Vec::new();
    for (id, experiments) in FLAT {
        for experiment in *experiments {
            let Some(raw) = real::read(id, experiment, spectro_io::Domain::Time) else { continue };
            let Some((own, _)) = real::usual(&raw) else { panic!("{id}/{experiment}: no signal to go by") };
            let y = &own.block.re;
            let (free, sigma) = signal_free(y);
            let quiet: Vec<f64> = y.iter().zip(&free).filter(|(_, f)| **f).map(|(v, _)| *v).collect();
            assert!(quiet.len() > y.len() / 10, "{id}/{experiment}: too few points without signal to say anything");
            let mean = quiet.iter().sum::<f64>() / quiet.len() as f64 / sigma;
            eprintln!(
                "{id}/{experiment}: {mean:+.2} σ in {:.0} % of the points",
                100.0 * quiet.len() as f64 / y.len() as f64
            );
            measured.push((format!("{id}/{experiment}"), mean));
        }
    }
    judge(&measured, 0.5, BASELINE_MISSES);
}
