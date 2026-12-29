//! What kind of experiment a pulse sequence is.
//!
//! The answer rests on the name of the pulse sequence, on what the sequence says about itself, and on the nuclei. The title
//! is not consulted: people copy data sets as templates and forget to change it. Where name and nuclei contradict each
//! other, the kind stays open instead of being decided silently. The basis is written for people and always names the
//! sequence.
//!
//! The names follow the conventions of the Bruker, Varian/Agilent and JEOL sequence libraries as documented by the vendors.

use crate::experiment::ExperimentKind;

/// What a reader knows about a measurement.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clues<'a> {
    /// Name of the pulse sequence, with or without folder and extension.
    pub sequence: &'a str,
    /// What the sequence says about itself (comment lines of the program), consulted if the name is unknown.
    pub description: &'a str,
    /// Nucleus of the directly detected dimension, `1H`.
    pub direct: Option<&'a str>,
    /// Nucleus of the indirect dimension.
    pub indirect: Option<&'a str>,
    pub dimensions: u8,
    /// Flip angle of the editing pulse of a DEPT in degrees, if the parameters state it.
    pub dept_angle: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub kind: ExperimentKind,
    pub basis: String,
    pub edited: Option<bool>,
    pub indirect: Indirect,
}

/// What the second dimension of an experiment stands for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Indirect {
    /// A chemical shift.
    #[default]
    Shift,
    /// A coupling in Hz (J-resolved spectra).
    Coupling,
    /// Nothing with an evenly spaced axis: a list of delays, gradients or times. Rows are single spectra.
    Series,
}

pub fn classify(clues: &Clues) -> Verdict {
    let name = bare_name(clues.sequence);
    let shown = if name.is_empty() { "no pulse sequence stated".to_owned() } else { format!("pulse sequence {name}") };
    let key = name.to_ascii_lowercase();
    let description = clues.description.to_ascii_lowercase();
    if clues.dimensions >= 2 {
        two_dimensional(clues, &key, &description, &shown)
    } else {
        one_dimensional(clues, &key, &shown)
    }
}

/// `C:/x/hsqcetgp.2` and `proton.jxp` without folder and without the extensions pulse sequence files carry.
fn bare_name(sequence: &str) -> &str {
    let name = sequence.trim().rsplit(['/', '\\']).next().unwrap_or("").trim();
    for extension in [".jxp", ".ex2", ".ex3", ".jxs", ".c"] {
        if let Some(stem) = name.strip_suffix(extension) {
            return stem;
        }
    }
    name
}

fn has(key: &str, any: &[&str]) -> bool {
    any.iter().any(|s| key.contains(s))
}

fn starts(key: &str, any: &[&str]) -> bool {
    any.iter().any(|s| key.starts_with(s))
}

fn one_dimensional(clues: &Clues, key: &str, shown: &str) -> Verdict {
    use ExperimentKind::*;
    let verdict = |kind, why: &str| Verdict {
        kind,
        basis: if why.is_empty() { shown.to_owned() } else { format!("{shown}: {why}") },
        edited: None,
        indirect: Indirect::Shift,
    };
    let other = |why: &str| verdict(Other1d, why);
    let nucleus = clues.direct.unwrap_or("");

    if has(key, &["dept"]) {
        // DEPTQ shows quaternary carbons as well; C and CH2 point the other way than CH and CH3, exactly as in an APT.
        if has(key, &["deptq"]) {
            return verdict(Apt, "DEPTQ, quaternary carbons included, signs as in an APT");
        }
        let named = [("135", Dept135), ("90", Dept90), ("45", Dept45)].into_iter().find(|(a, _)| key.contains(a));
        let kind = named.map(|(_, kind)| kind).or(match clues.dept_angle {
            Some(a) if (a - 135.0).abs() < 12.0 => Some(Dept135),
            Some(a) if (a - 90.0).abs() < 12.0 => Some(Dept90),
            Some(a) if (a - 45.0).abs() < 12.0 => Some(Dept45),
            _ => None,
        });
        return match (kind, named, clues.dept_angle) {
            (Some(kind), None, Some(angle)) => verdict(kind, &format!("DEPT with an editing pulse of {angle:.0}°")),
            (Some(kind), ..) => verdict(kind, ""),
            (None, ..) => other("DEPT, but the file does not say with which angle"),
        };
    }
    if starts(key, &["apt", "gapt", "attapt", "jmod", "pendant", "attached_proton"]) {
        return verdict(Apt, "");
    }
    // Water suppression by a NOESY sequence gives an ordinary proton spectrum: `noesygppr1d`, `noesyigld1d`, `tnnoesy`.
    // Agilent's `NOESY1D` in contrast is selective.
    let suppression = starts(key, &["tnnoesy", "metnoesy", "wetnoesy"])
        || (key.starts_with("noesy") && key.contains("1d") && !key.starts_with("noesy1d"));
    if nucleus == "1H" && suppression {
        return verdict(Proton, "proton spectrum with water suppression");
    }
    if has(key, &["seldigp", "selml", "selditp", "tocsy", "mlev", "dipsi"]) {
        return other("selective TOCSY, shows one spin system only");
    }
    if has(key, &["selno", "noedif", "noemul", "noesy", "dpfgse", "selnoe"]) || (key.contains("noe") && nucleus == "1H")
    {
        return other("NOE measurement, not a complete proton spectrum");
    }
    if has(key, &["selro", "roesy"]) {
        return other("selective ROESY, not a complete proton spectrum");
    }
    if has(key, &["selco", "cosy"]) {
        return other("selective COSY, not a complete proton spectrum");
    }
    if has(key, &["zghd", "homodec", "homo_dec"]) {
        return other("homonuclear decoupling, multiplets are altered");
    }
    if has(key, &["psyche", "pureshift", "pure_shift", "push", "_ps1d", "zspure"]) {
        return other("pure-shift spectrum, multiplets are collapsed");
    }
    if has(key, &["inept"]) {
        return other("INEPT, quaternary carbons are missing");
    }
    if has(key, &["hsqc", "hmqc", "hmbc", "inad"]) {
        return other("one-dimensional version of a correlation experiment");
    }
    if has(key, &["t1ir", "t1rho", "invrec", "cpmg", "satrec", "inversion"]) {
        return other("relaxation measurement or filter, intensities are altered");
    }
    if has(key, &["ledbp", "stebp", "dosy", "diff", "bppste", "gcste", "oneshot", "pgste"]) {
        return other("diffusion measurement, intensities are altered");
    }
    if has(key, &["pulsecal", "popt"]) {
        return other("calibration of the pulse length");
    }
    if nucleus != "1H" && (starts(key, &["cp", "mas"]) || key.ends_with("_cp") || has(key, &["hpdec"])) {
        return other("solid-state measurement");
    }
    // `zg` alone does not decouple, `zggd` only between the scans.
    let bruker = key.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if nucleus == "13C" && matches!(bruker, "zg" | "zggd") {
        return other("carbon spectrum without proton decoupling, the lines are split");
    }
    if starts(key, &["sel", "gse", "gradshape"]) {
        return other("selective excitation, not a complete spectrum");
    }

    let plain = starts(
        key,
        &[
            "zg", "s2pul", "single", "proton", "carbon", "presat", "wet", "udeft", "1pul", "pulse", "h1", "c13", "1d",
            "water", "p3919", "lc1", "ft1d", "quant", "std1h", "std13c",
        ],
    );
    let kind = match nucleus {
        "1H" => Proton,
        "13C" => Carbon,
        "" => {
            return verdict(Unknown, "the file does not name the nucleus");
        }
        _ => Other1d,
    };
    if key.is_empty() {
        let basis = format!("no pulse sequence stated, taken as a simple {nucleus} spectrum because of the nucleus");
        Verdict { basis, ..verdict(kind, "") }
    } else if plain {
        verdict(kind, &format!("simple {nucleus} spectrum"))
    } else {
        verdict(kind, &format!("sequence not known, taken as a simple {nucleus} spectrum because of the nucleus"))
    }
}

fn two_dimensional(clues: &Clues, key: &str, description: &str, shown: &str) -> Verdict {
    use ExperimentKind::*;
    let (kind, why) = correlation(key).unwrap_or_else(|| described(description));
    let edited = matches!(kind, Hsqc | HsqcTocsy).then(|| edited(key, description)).flatten();

    // Homonuclear and heteronuclear experiments differ in their nuclei; if these say otherwise, something is not as it seems.
    if let (Some(direct), Some(indirect)) = (clues.direct, clues.indirect) {
        let homonuclear = match kind {
            Cosy | Tocsy | Noesy | Roesy => Some(true),
            Hsqc | Hmqc | Hmbc | HsqcTocsy => Some(false),
            _ => None,
        };
        if homonuclear.is_some_and(|h| h != (direct == indirect)) {
            return Verdict {
                kind: Other2d,
                basis: format!("{shown}: does not fit the nuclei {direct} and {indirect} stated in the file"),
                edited: None,
                indirect: Indirect::Shift,
            };
        }
    }
    let indirect = match why {
        J_RESOLVED => Indirect::Coupling,
        DIFFUSION | SERIES => Indirect::Series,
        _ => Indirect::Shift,
    };
    let mut basis = shown.to_owned();
    if !why.is_empty() {
        basis = format!("{basis}: {why}");
    }
    if edited == Some(true) {
        basis.push_str(", with multiplicity editing");
    }
    Verdict { kind, basis, edited, indirect }
}

const J_RESOLVED: &str = "J-resolved spectrum, the indirect dimension shows couplings";
const DIFFUSION: &str = "diffusion measurement";
const SERIES: &str = "series of one-dimensional spectra";

/// Recognises the name of a two-dimensional sequence. The order matters: combined experiments contain the names of their
/// parts.
fn correlation(key: &str) -> Option<(ExperimentKind, &'static str)> {
    use ExperimentKind::*;
    let is = |any: &[&str]| has(key, any);
    let heteronuclear = is(&["hsqc", "hmqc"]) || starts(key, &["inv"]);

    if is(&["noesyhsqc", "hsqcnoesy", "hsqcetgpno", "hsqcgpno", "noesyhmqc", "hmqcnoesy"]) {
        return Some((Other2d, "HSQC combined with NOESY"));
    }
    if (heteronuclear && is(&["tocsy", "toxy", "mlev", "dipsi", "gpml", "phml", "mlph", "mltp"]))
        || is(&["hsqcdi", "hsqcedi", "hmqcdi", "hsqctoxy"])
    {
        return Some((HsqcTocsy, ""));
    }
    if is(&["lrhsqmbc", "lr_hsqmbc"]) {
        return Some((Other2d, "LR-HSQMBC, correlations over up to six bonds"));
    }
    if is(&["hsqmbc", "hsqcetgplr", "hsqclr"]) {
        return Some((Hmbc, "HSQMBC, long-range correlations"));
    }
    if is(&["h2bc"]) {
        return Some((Other2d, "H2BC, correlations over two bonds only"));
    }
    if is(&["hmbc", "cigar"]) {
        return Some((Hmbc, ""));
    }
    if starts(key, &["inv"]) {
        // XWIN-NMR names: `lr` long range, `invi` double INEPT, otherwise multiple quantum.
        return Some(match key {
            k if k.contains("lr") => (Hmbc, "long-range version of an inverse correlation"),
            k if k.starts_with("invi") => (Hsqc, "inverse correlation by double INEPT"),
            _ => (Hmqc, "inverse correlation by multiple quantum coherence"),
        });
    }
    if is(&["hsqc", "trosy"]) {
        return Some((Hsqc, ""));
    }
    if is(&["hmqc"]) {
        return Some((Hmqc, ""));
    }
    // Before ADEQUATE, whose name it contains.
    if is(&["inad"]) {
        return Some((Inadequate, ""));
    }
    if is(&["adeq"]) {
        return Some((Other2d, "ADEQUATE, carbon-carbon correlations seen from protons"));
    }
    if is(&["jres", "j_res", "homo2dj", "homo_2dj", "hetero2dj", "hetero_2dj", "hom2dj", "het2dj", "jspectrum"]) {
        return Some((Other2d, J_RESOLVED));
    }
    if is(&["dosy", "ledbp", "stebp", "diffusion", "bppste", "bpp_", "gcste", "oneshot", "pgste"]) {
        return Some((Other2d, DIFFUSION));
    }
    if is(&["hoesy"]) {
        return Some((Other2d, "HOESY, heteronuclear NOE"));
    }
    if starts(key, &["hxco", "coloc", "hxdept", "hxinep"]) || is(&["hetcor"]) {
        return Some((Other2d, "carbon-detected correlation"));
    }
    if is(&["roesy", "rosy"]) {
        return Some((Roesy, ""));
    }
    if is(&["noesy", "nosy"]) {
        return Some((Noesy, ""));
    }
    if is(&["tocsy", "mlev", "dipsi", "hohaha"]) {
        return Some((Tocsy, ""));
    }
    if is(&["cosylr", "lrcosy"]) {
        return Some((Cosy, "optimised for small couplings, correlations over four and more bonds are likely"));
    }
    if is(&["cosy"]) {
        return Some((Cosy, ""));
    }
    if is(&["push", "psyche", "pureshift"]) {
        return Some((Other2d, "pure-shift spectrum recorded in pieces"));
    }
    // Benchtop spectrometers call them so and no more.
    if matches!(key, "t1" | "t2") || is(&["t1ir", "invrec", "cpmg", "satrec", "t1rho", "kinetic", "zg2d"]) {
        return Some((Other2d, SERIES));
    }
    None
}

/// Falls back on the comment lines at the top of a pulse program, such as `2D H-1/X correlation via double inept transfer`.
fn described(description: &str) -> (ExperimentKind, &'static str) {
    use ExperimentKind::*;
    let own_name = description.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).find_map(correlation);
    if let Some((kind, _)) = own_name {
        return (kind, "name not known, recognised by the comments in the pulse program");
    }
    if description.contains("double inept transfer") {
        return (Hsqc, "name not known, the pulse program describes a correlation by double INEPT");
    }
    if description.contains("long range") || description.contains("long-range") {
        return (Hmbc, "name not known, the pulse program describes long-range correlations");
    }
    if description.contains("zero and double quantum coherence") {
        return (Hmqc, "name not known, the pulse program describes a multiple quantum correlation");
    }
    if description.contains("homonuclear shift correlation") {
        return (Cosy, "name not known, the pulse program describes a homonuclear shift correlation");
    }
    (Other2d, "sequence not known")
}

/// Bruker names say `ed` where the CH2 signals are inverted; the comments say it in words.
fn edited(key: &str, description: &str) -> Option<bool> {
    let letters = key.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    if letters.contains("edit")
        || letters.contains("hsqc_dept")
        || description.contains("multiplicity edit")
        || description.contains("multiplicity-edit")
    {
        return Some(true);
    }
    // Names built from the library's syllables say for certain; anything else stays open.
    let rest = letters.split_once("hsqc").map(|(_, rest)| rest).or_else(|| letters.strip_prefix("invi"))?;
    let rest = rest.strip_prefix("di").unwrap_or(rest);
    if rest.starts_with("ed") {
        return Some(true);
    }
    ["et", "gp", "ph", "ct", "qf", "si", "ea"].iter().any(|s| rest.starts_with(s)).then_some(false)
}

/// Writes a nucleus the usual way: `13C` for `<13C>`, `C13`, `13c`, `Carbon13`, `^13C`. Returns nothing for `off` and the
/// like.
pub fn nucleus(raw: &str) -> Option<String> {
    let clean: String = raw.chars().filter(char::is_ascii_alphanumeric).collect();
    let digits: String = clean.chars().filter(char::is_ascii_digit).collect();
    let letters: String = clean.chars().filter(char::is_ascii_alphabetic).collect::<String>().to_ascii_lowercase();
    if digits.is_empty() {
        return match letters.as_str() {
            "h" | "proton" => Some("1H".to_owned()),
            "d" | "deuterium" | "lock" => Some("2H".to_owned()),
            "c" | "carbon" => Some("13C".to_owned()),
            _ => None,
        };
    }
    let element = match letters.as_str() {
        "proton" | "hydrogen" => "H".to_owned(),
        "deuterium" => "H".to_owned(),
        "carbon" => "C".to_owned(),
        "nitrogen" => "N".to_owned(),
        "oxygen" => "O".to_owned(),
        "fluorine" => "F".to_owned(),
        "phosphorus" => "P".to_owned(),
        "silicon" => "Si".to_owned(),
        l if (1..=2).contains(&l.len()) => {
            let mut chars = l.chars();
            chars.next().map(|c| c.to_ascii_uppercase()).into_iter().chain(chars).collect()
        }
        _ => return None,
    };
    let mass = digits.trim_start_matches('0');
    (!mass.is_empty() && mass.len() <= 3).then(|| format!("{mass}{element}"))
}

/// Resonance frequencies relative to protons in percent (IUPAC recommendations 2001 and 2008).
const FREQUENCY_RATIOS: &[(&str, f64)] = &[
    ("1H", 100.0),
    ("2H", 15.350_609),
    ("6Li", 14.716_086),
    ("7Li", 38.863_797),
    ("10B", 10.743_658),
    ("11B", 32.083_974),
    ("13C", 25.145_020),
    ("14N", 7.226_317),
    ("15N", 10.136_767),
    ("17O", 13.556_457),
    ("19F", 94.094_011),
    ("23Na", 26.451_900),
    ("27Al", 26.056_859),
    ("29Si", 19.867_187),
    ("31P", 40.480_742),
    ("77Se", 19.071_513),
    ("119Sn", 37.290_632),
    ("195Pt", 21.496_784),
];

/// Proton frequency of a magnet in which `nucleus` resonates at `mhz`.
pub fn proton_mhz(nucleus: &str, mhz: f64) -> Option<f64> {
    let (_, ratio) = FREQUENCY_RATIOS.iter().find(|(name, _)| *name == nucleus)?;
    let proton = mhz / ratio * 100.0;
    (proton.is_finite() && proton > 0.0).then_some(proton)
}

/// The nucleus that resonates at `mhz` in a magnet with the given proton frequency, if there is one within 0.1 %.
pub fn nucleus_at(mhz: f64, proton_mhz: f64) -> Option<&'static str> {
    let percent = mhz / proton_mhz * 100.0;
    let close = |ratio: f64| (percent / ratio - 1.0).abs() < 1e-3;
    FREQUENCY_RATIOS.iter().find(|(_, ratio)| close(*ratio)).map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ExperimentKind::*;

    fn kind(sequence: &str, nuclei: (&str, &str), dimensions: u8) -> (ExperimentKind, Option<bool>) {
        let v = classify(&Clues {
            sequence,
            direct: (!nuclei.0.is_empty()).then_some(nuclei.0),
            indirect: (!nuclei.1.is_empty()).then_some(nuclei.1),
            dimensions,
            ..Clues::default()
        });
        assert!(!v.basis.is_empty());
        (v.kind, v.edited)
    }

    #[test]
    fn one_dimensional_sequences() {
        for (name, nucleus, expected) in [
            ("zg30", "1H", Proton),
            ("zg", "19F", Other1d),
            ("noesygppr1d", "1H", Proton),
            ("noesyigld1d", "1H", Proton),
            ("NOESY1D", "1H", Other1d),
            ("push1dzs", "1H", Other1d),
            ("pulsecal.2", "1H", Other1d),
            ("zgpg30", "13C", Carbon),
            ("zg0pg", "13C", Carbon),
            ("zg30", "13C", Other1d),
            ("zggd", "13C", Other1d),
            ("NEA_CP", "13C", Other1d),
            ("C90.hpdec", "13C", Other1d),
            ("zgdc30", "13C", Carbon),
            ("udeft", "13C", Carbon),
            ("dept135", "13C", Dept135),
            ("deptsp90", "13C", Dept90),
            ("dept45", "13C", Dept45),
            ("dept", "13C", Other1d),
            ("deptqgpsp", "13C", Apt),
            ("jmod", "13C", Apt),
            ("APT", "13C", Apt),
            ("selnogp", "1H", Other1d),
            ("noedif.2", "1H", Other1d),
            ("seldigpzs", "1H", Other1d),
            ("selmlgp", "1H", Other1d),
            ("zghd.2", "1H", Other1d),
            ("cpmgpr1d", "1H", Other1d),
            ("s2pul", "13C", Carbon),
            ("proton.jxp", "1H", Proton),
            ("inad1d", "13C", Other1d),
            ("my_own", "1H", Proton),
            ("metnoesy", "1H", Proton),
            ("ATTAPT", "13C", Apt),
            ("NOESY1D", "1H", Other1d),
            ("Doneshot", "1H", Other1d),
            ("single_pulse_dec.jxp", "13C", Carbon),
            ("carbon_auto.jxp", "13C", Carbon),
            ("dept135_auto.jxp", "13C", Dept135),
            ("zg", "", Unknown),
        ] {
            assert_eq!(kind(name, (nucleus, ""), 1).0, expected, "{name} {nucleus}");
        }
    }

    #[test]
    fn a_dept_without_angle_in_its_name_uses_the_parameters() {
        let v = classify(&Clues {
            sequence: "dept",
            direct: Some("13C"),
            dimensions: 1,
            dept_angle: Some(134.8),
            ..Clues::default()
        });
        assert_eq!(v.kind, Dept135);
        assert!(v.basis.contains("135°"), "{}", v.basis);
    }

    #[test]
    fn two_dimensional_sequences() {
        let hc = ("1H", "13C");
        let hh = ("1H", "1H");
        for (name, nuclei, expected, edited) in [
            ("cosygpqf", hh, Cosy, None),
            ("cosygpmfphpp", hh, Cosy, None),
            ("cosylrqf", hh, Cosy, None),
            ("mlevphpp", hh, Tocsy, None),
            ("dipsi2etgpsi", hh, Tocsy, None),
            ("zTOCSY", hh, Tocsy, None),
            ("noesygpphpp", hh, Noesy, None),
            ("roesyphpp.2", hh, Roesy, None),
            ("troesyph", hh, Roesy, None),
            ("hsqcetgp", hc, Hsqc, Some(false)),
            ("hsqcetgpsisp2.2", hc, Hsqc, Some(false)),
            ("hsqcphpr", hc, Hsqc, Some(false)),
            ("hsqcedetgp", hc, Hsqc, Some(true)),
            ("hsqcedetgpsisp2.3", hc, Hsqc, Some(true)),
            ("hsqcedgpph", hc, Hsqc, Some(true)),
            ("gHSQCAD", hc, Hsqc, None),
            ("hsqcetf3gp", hc, Hsqc, Some(false)),
            ("asap_hsqc_dept_600", hc, Hsqc, Some(true)),
            ("impact-hmbc.ms", hc, Hmbc, None),
            ("clipcosy", hh, Cosy, None),
            ("inviedgpphsm", hc, Hsqc, Some(true)),
            ("invieagssi", hc, Hsqc, Some(false)),
            ("hmqcgpqf", hc, Hmqc, None),
            ("inv4gstp", hc, Hmqc, None),
            ("inv4gslplrnd", hc, Hmbc, None),
            ("hmbcgplpndqf", hc, Hmbc, None),
            ("hmbcetgpl3nd", hc, Hmbc, None),
            ("shmbcctetgpl2nd", hc, Hmbc, None),
            ("gHMBCAD", hc, Hmbc, None),
            ("h2bcetgpl3", hc, Other2d, None),
            ("hsqcdietgpsisp.2", hc, HsqcTocsy, Some(false)),
            ("hsqcdiedetgpsisp.1", hc, HsqcTocsy, Some(true)),
            ("hsqcetgpml", hc, HsqcTocsy, Some(false)),
            ("inadqf", ("13C", "13C"), Inadequate, None),
            ("jresgpprqf", hh, Other2d, None),
            ("ledbpgp2s", hh, Other2d, None),
            ("cosygpqf", hc, Other2d, None),
            ("hsqcetgp", hh, Other2d, None),
            ("something", hh, Other2d, None),
            // Varian and Agilent
            ("gDQCOSY", hh, Cosy, None),
            ("ROESYAD", hh, Roesy, None),
            ("bsgHSQCAD", hc, Hsqc, None),
            ("gc2h_hsqcse", hc, Hsqc, None),
            ("gHMBC", hc, Hmbc, None),
            ("CIGARAD", hc, Hmbc, None),
            ("HMQCTOXY", hc, HsqcTocsy, None),
            ("gHSQCTOXY", hc, HsqcTocsy, None),
            ("HETCOR", ("13C", "1H"), Other2d, None),
            ("HOMO2DJ", hh, Other2d, None),
            ("Dbppste", hh, Other2d, None),
            // JEOL
            ("cosy_pfg.jxp", hh, Cosy, None),
            ("dqf_cosy_phase.ex2", hh, Cosy, None),
            ("t_roesy_phase.ex2", hh, Roesy, None),
            ("mlev_phase.ex2", hh, Tocsy, None),
            ("hsqcad_auto.jxp", hc, Hsqc, None),
            ("edited_hsqc_pn.ex2", hc, Hsqc, Some(true)),
            ("hmqc_pfg_pn.ex2", hc, Hmqc, None),
            ("ghmbcad_auto.jxp", hc, Hmbc, None),
            ("inadequate_2d_pfg.ex2", ("13C", "13C"), Inadequate, None),
            ("adeq11etgp", hc, Other2d, None),
        ] {
            assert_eq!(kind(name, nuclei, 2), (expected, edited), "{name} {nuclei:?}");
        }
    }

    #[test]
    fn an_unknown_name_is_explained_by_the_program_text() {
        let v = classify(&Clues {
            sequence: "HSQ_mine",
            description: ";2D H-1/X correlation via double inept transfer\n;with multiplicity editing during selection step",
            direct: Some("1H"),
            indirect: Some("13C"),
            dimensions: 2,
            dept_angle: None,
        });
        assert_eq!((v.kind, v.edited), (Hsqc, Some(true)));
        assert!(v.basis.contains("HSQ_mine"));
    }

    #[test]
    fn nuclei_and_frequencies() {
        assert_eq!(proton_mhz("13C", 100.61).map(f64::round), Some(400.0));
        assert_eq!(nucleus_at(125.77, 500.13), Some("13C"));
        assert_eq!(nucleus_at(60.82, 600.13), Some("15N"));
        assert_eq!(nucleus_at(300.0, 500.13), None);
        assert_eq!(nucleus_at(100.0, 0.0), None);
    }

    #[test]
    fn nuclei_in_all_spellings() {
        for (raw, expected) in [
            ("<13C>", Some("13C")),
            ("^13C", Some("13C")),
            ("C13", Some("13C")),
            ("Carbon13", Some("13C")),
            ("Proton", Some("1H")),
            ("H1", Some("1H")),
            ("29si", Some("29Si")),
            ("<off>", None),
            ("", None),
            ("Fluorine19", Some("19F")),
        ] {
            assert_eq!(nucleus(raw).as_deref(), expected, "{raw}");
        }
    }
}
