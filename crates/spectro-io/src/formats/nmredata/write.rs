//! From a [`Record`] to an SD file, after the description of version 1.1.
//!
//! Every line of a tag ends with a backslash, except in SMILES and InChI, where the backslash has a meaning of its own
//! and the format makes it optional. Shifts are written with four digits after the point and couplings with two.

use super::tags::UNKNOWN_SHIFT;
use super::{AtomRef, ListedSignal, PartnerCoupling, Position, Record, SignalList, structure};
use crate::experiment::ExperimentKind;
use std::collections::{HashMap, HashSet};
use std::fmt::{Display, Write};

/// Why a record cannot be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the NMReDATA record cannot be written: {0}")]
pub struct NotWritable(String);

/// The version of the format that is written.
const VERSION: &str = "1.1";

impl Record {
    /// The record as text of an `.nmredata.sdf` file, version 1.1.
    ///
    /// The model in space and the authors belong to version 2.0 and are left out. Whatever the version does not allow,
    /// such as a label that occurs twice or an atom that does not exist, is refused rather than written wrongly.
    pub fn to_sdf(&self) -> Result<String, NotWritable> {
        self.write().map_err(NotWritable)
    }

    fn write(&self) -> Result<String, String> {
        let mut out = String::new();
        structure::write(&self.structure, &mut out)?;
        let mut labels = HashSet::new();
        for signal in &self.assignment {
            if !labels.insert(signal.label.as_str()) {
                return Err(format!("the label “{}” occurs twice in the assignment", signal.label));
            }
        }
        let labels = Labels(labels);

        tag(&mut out, "VERSION", [VERSION]);
        tag(&mut out, "LEVEL", [self.level()]);
        if !self.ids.is_empty() {
            tag(&mut out, "ID", self.ids.iter().map(|(key, value)| format!("{}={}", word(key), plain(value))));
        }
        if let Some(solvent) = &self.solvent {
            tag(&mut out, "SOLVENT", [line(solvent)]);
        }
        if let Some(kelvin) = self.temperature_k {
            let text = decimal(kelvin, 2)?;
            tag(&mut out, "TEMPERATURE", [format!("{} K", text.strip_suffix('0').unwrap_or(&text))]);
        }
        if let Some(ph) = self.ph {
            tag(&mut out, "PH", [decimal(ph, 2)?]);
        }
        if let Some(concentration) = self.concentration_mm {
            tag(&mut out, "CONCENTRATION", [format!("{} mM", free(concentration)?)]);
        }
        if let Some(formula) = &self.formula {
            tag(&mut out, "FORMULA", [line(formula)]);
        }
        for (name, value) in [("SMILES", &self.smiles), ("INCHI", &self.inchi)] {
            if let Some(value) = value.as_ref().map(|v| v.trim()).filter(|v| !v.is_empty()) {
                if value.contains(|c: char| c.is_whitespace() || c.is_control()) || value.ends_with('\\') {
                    return Err(format!("the {name} contains a space or ends with a backslash"));
                }
                let _ = write!(out, ">  <NMREDATA_{name}>\n{value}\n\n");
            }
        }

        let mut lines = Vec::new();
        for signal in &self.assignment {
            let mut line =
                format!("{}, {}", labels.write(&signal.label)?, decimal(signal.shift.unwrap_or(UNKNOWN_SHIFT), 4)?);
            for atom in &signal.atoms {
                let (AtomRef::Atom(index) | AtomRef::HydrogensOf(index)) = *atom;
                if index >= self.structure.atoms.len() {
                    return Err(format!("the signal “{}” is assigned to an atom that does not exist", signal.label));
                }
                let mark = if matches!(atom, AtomRef::HydrogensOf(_)) { "H" } else { "" };
                let _ = write!(line, ", {mark}{}", index + 1);
            }
            lines.push(line);
        }
        for set in &self.interchangeable {
            let groups: Vec<String> = set.iter().map(|group| labels.group(group)).collect::<Result<_, _>>()?;
            if groups.len() < 2 {
                return Err("a set of exchangeable assignments has only one member".to_owned());
            }
            lines.push(format!("Interchangeable={}", groups.join(", ")));
        }
        for set in &self.equivalent {
            let set: Vec<String> = set.iter().map(|label| labels.write(label)).collect::<Result<_, _>>()?;
            lines.push(format!("Equivalent={}", set.join(", ")));
        }
        tag(&mut out, "ASSIGNMENT", lines);

        if !self.couplings.is_empty() {
            let mut lines = Vec::new();
            for coupling in &self.couplings {
                let (a, b) = (labels.write(&coupling.a)?, labels.write(&coupling.b)?);
                let bonds = coupling.bonds.map(|n| format!(", nb={n}")).unwrap_or_default();
                lines.push(format!("{a}, {b}, {}{bonds}", decimal(coupling.value, 2)?));
            }
            tag(&mut out, "J", lines);
        }

        let mut seen: HashMap<String, usize> = HashMap::new();
        for spectrum in &self.spectra {
            let name = spectrum.tag_name()?;
            let number = seen.entry(name.clone()).and_modify(|n| *n += 1).or_insert(1);
            let name = if *number > 1 { format!("{name}#{number}") } else { name };
            tag(&mut out, &name, spectrum.lines(&labels)?);
        }

        for (name, text) in &self.other {
            let named = name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !named {
                return Err(format!("“{name}” is not a possible name of a tag"));
            }
            let lines: Vec<&str> =
                text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with(['>', '$'])).collect();
            let _ = write!(out, ">  <{name}>\n{}\n\n", lines.join("\n"));
        }
        out.push_str("$$$$\n");
        Ok(out)
    }
}

fn tag<T: Display>(out: &mut String, name: &str, lines: impl IntoIterator<Item = T>) {
    let _ = writeln!(out, ">  <NMREDATA_{name}>");
    for line in lines {
        let _ = writeln!(out, "{line}\\");
    }
    out.push('\n');
}

/// Free text without the characters that end a line or begin a comment.
fn plain(text: &str) -> String {
    let clean = text.chars().map(|c| match c {
        '\\' => '/',
        ';' => ',',
        c if c.is_control() => ' ',
        c => c,
    });
    clean.collect::<String>().trim().to_owned()
}

/// Free text that fills a line of its own, where `>` would begin a tag and `$$$$` end the record.
fn line(text: &str) -> String {
    plain(text).trim_start_matches(['>', '$', ' ']).to_owned()
}

/// The left side of `key=value`.
fn word(text: &str) -> String {
    let clean: String = text.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if clean.is_empty() { "Comment".to_owned() } else { clean }
}

fn decimal(value: f64, digits: usize) -> Result<String, String> {
    if !value.is_finite() || value.abs() > 1e6 {
        return Err(format!("{value} is not a usable number"));
    }
    let text = format!("{value:.digits$}");
    // No "-0.0000".
    Ok(if text.trim_start_matches(['-', '0', '.']).is_empty() { text.trim_start_matches('-').to_owned() } else { text })
}

/// A number in units of the file, as short as possible without losing anything.
fn free(value: f64) -> Result<String, String> {
    if !value.is_finite() {
        return Err(format!("{value} is not a usable number"));
    }
    let plain = value == 0.0 || (1e-4..1e9).contains(&value.abs());
    Ok(if plain { format!("{value}") } else { format!("{value:e}") })
}

struct Labels<'a>(HashSet<&'a str>);

impl Labels<'_> {
    /// The label, in `<"...">` if it has characters with a meaning; refused if it is not in the assignment.
    fn write(&self, label: &str) -> Result<String, String> {
        if !self.0.contains(label) {
            return Err(format!("the label “{label}” is missing in the assignment"));
        }
        if label.trim() != label || label.is_empty() || label.contains("\">") || label.chars().any(char::is_control) {
            return Err(format!("“{label}” cannot be used as a label"));
        }
        let keyword = ["Interchangeable", "Equivalent"].iter().any(|k| label.starts_with(k));
        let special =
            |c: char| matches!(c, ',' | '/' | '\\' | '|' | '(' | ')' | '&' | ';' | '=' | '<' | '>' | '"' | ' ');
        Ok(if keyword || label.contains(special) { format!("<\"{label}\">") } else { label.to_owned() })
    }

    /// `a` or `(a, CA)`.
    fn group(&self, group: &[String]) -> Result<String, String> {
        let labels: Vec<String> = group.iter().map(|label| self.write(label)).collect::<Result<_, _>>()?;
        match labels.as_slice() {
            [] => Err("an empty group of labels".to_owned()),
            [one] => Ok(one.clone()),
            more => Ok(format!("({})", more.join(", "))),
        }
    }
}

impl SignalList {
    /// `2D_13C_NJ_1H`.
    fn tag_name(&self) -> Result<String, String> {
        let known =
            |t: &String| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '(' | ')'));
        let (nuclei, mixing) = (&self.nuclei, &self.mixing);
        let fits = match (self.dimensions, nuclei.len()) {
            (1 | 2, 1) => mixing.is_empty(),
            (1 | 2, 2) => mixing.len() == 1,
            _ => false,
        };
        if !fits || !nuclei.iter().chain(mixing).all(known) {
            return Err("a list of signals does not say which nuclei it belongs to".to_owned());
        }
        let mut name = format!("{}D_{}", self.dimensions, nuclei.first().map_or("", String::as_str));
        if let (Some(mixing), Some(direct)) = (mixing.first(), nuclei.get(1)) {
            let _ = write!(name, "_{mixing}_{direct}");
        }
        Ok(name)
    }

    fn lines(&self, labels: &Labels) -> Result<Vec<String>, String> {
        let mut lines = Vec::new();
        // The format demands both; "none" is what its own examples write if there is no spectrum.
        let Some(larmor) = self.larmor_mhz.filter(|v| *v > 0.0) else {
            return Err("the frequency of the detected nucleus is missing".to_owned());
        };
        lines.push(format!("Larmor={}", free(larmor)?));
        lines.push(format!("Spectrum_Location={}", self.location.as_deref().map_or_else(|| "none".to_owned(), plain)));
        if let Some(sequence) = &self.pulse_sequence {
            lines.push(format!("Pulseprogram={}", plain(sequence)));
        }
        for (key, value) in &self.properties {
            lines.push(format!("{}={}", word(key), plain(value)));
        }
        let pairs = self.dimensions == 2 && self.nuclei.len() == 2;
        for signal in &self.signals {
            lines.push(if pairs { signal.cross_peak(labels)? } else { signal.multiplet(labels)? });
        }
        Ok(lines)
    }

    /// A list for a spectrum of the given kind, with tag and `CorType` or `Sequence` as the format wants them. `direct` is
    /// the detected nucleus, `indirect` the other one of a 2D spectrum. None if the format has no name for this kind.
    pub fn new(kind: ExperimentKind, indirect: Option<&str>, direct: &str, larmor_mhz: f64) -> Option<Self> {
        use ExperimentKind::*;
        let (mixing, property) = match kind {
            Proton | Carbon | Other1d => (None, None),
            Dept45 => (None, Some(("Sequence", "DEPT45"))),
            Dept90 => (None, Some(("Sequence", "DEPT90"))),
            Dept135 => (None, Some(("Sequence", "DEPT135"))),
            Apt => (None, Some(("Sequence", "APT"))),
            Cosy => (Some("NJ"), Some(("CorType", "COSY"))),
            Tocsy => (Some("TJ"), Some(("CorType", "TOCSY"))),
            Noesy => (Some("D"), Some(("CorType", "NOESY"))),
            Roesy => (Some("D"), Some(("CorType", "ROESY"))),
            Hsqc => (Some("1J"), Some(("CorType", "HSQC"))),
            Hmqc => (Some("1J"), Some(("CorType", "HMQC"))),
            Hmbc => (Some("NJ"), Some(("CorType", "HMBC"))),
            HsqcTocsy => (Some("1J(1H_TJ)"), Some(("CorType", "HSQC-TOCSY"))),
            Inadequate => (Some("1J"), Some(("CorType", "INADEQUATE"))),
            Other2d | MassSpectrum | Infrared | Raman | UvVis | Unknown => return None,
        };
        let nuclei = match (mixing, indirect) {
            (None, _) => vec![direct.to_owned()],
            (Some(_), Some(indirect)) if kind == Inadequate => vec![format!("{indirect}{indirect}"), direct.to_owned()],
            (Some(_), Some(indirect)) => vec![indirect.to_owned(), direct.to_owned()],
            (Some(_), None) => return None,
        };
        Some(Self {
            kind,
            dimensions: if mixing.is_some() { 2 } else { 1 },
            nuclei,
            mixing: mixing.into_iter().map(str::to_owned).collect(),
            larmor_mhz: Some(larmor_mhz),
            location: None,
            pulse_sequence: None,
            properties: property.into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect(),
            signals: Vec::new(),
        })
    }
}

impl ListedSignal {
    /// `4.1823, S=dd, J=9.30(b), 4.80(c), N=1, L=a, E=1.02`, attributes in the order the format prescribes.
    fn multiplet(&self, labels: &Labels) -> Result<String, String> {
        let [at] = self.at.as_slice() else { return Err("a 1D signal needs exactly one position".to_owned()) };
        let Some(shift) = at.shift else { return Err("a 1D signal has no shift".to_owned()) };
        let mut line = decimal(shift, 4)?;
        if let Some(until) = at.until {
            let _ = write!(line, "-{}", decimal(until, 4)?);
        }
        if let Some(multiplicity) = &self.multiplicity {
            let multiplicity = plain(multiplicity);
            if multiplicity.contains([',', '=']) {
                return Err(format!("“{multiplicity}” is not a multiplicity"));
            }
            let _ = write!(line, ", S={multiplicity}");
        }
        couplings(&mut line, "J", &self.couplings, labels)?;
        value(&mut line, "N", self.nuclei)?;
        if !at.labels.is_empty() {
            let written = if at.ambiguous {
                labels.group(&at.labels)?
            } else {
                let list: Vec<String> = at.labels.iter().map(|l| labels.write(l)).collect::<Result<_, _>>()?;
                list.join(", ")
            };
            let _ = write!(line, ", L={written}");
        }
        value(&mut line, "E", self.integral)?;
        value(&mut line, "I", self.intensity)?;
        value(&mut line, "W", self.width_hz)?;
        value(&mut line, "T1", self.t1_s)?;
        value(&mut line, "T2", self.t2_s)?;
        value(&mut line, "Diff", self.diffusion)?;
        Ok(line)
    }

    /// `C1/(a, b), I=1.2`, attributes in the order the format prescribes.
    fn cross_peak(&self, labels: &Labels) -> Result<String, String> {
        let [a, b] = self.at.as_slice() else { return Err("a cross-peak needs two positions".to_owned()) };
        let mut line = format!("{}/{}", side(a, labels)?, side(b, labels)?);
        value(&mut line, "I", self.intensity)?;
        value(&mut line, "E", self.integral)?;
        if let Some(active) = self.active_coupling {
            let _ = write!(line, ", Ja={}", decimal(active, 2)?);
        }
        couplings(&mut line, "J1", &self.couplings_indirect, labels)?;
        couplings(&mut line, "J2", &self.couplings, labels)?;
        value(&mut line, "W1", self.width_indirect_hz)?;
        value(&mut line, "W2", self.width_hz)?;
        Ok(line)
    }
}

fn side(position: &Position, labels: &Labels) -> Result<String, String> {
    match (position.labels.as_slice(), position.shift) {
        ([], Some(shift)) => {
            let text = decimal(shift, 4)?;
            // A label that looks like a shift would be taken for the signal of that name.
            if labels.0.contains(text.as_str()) {
                Err(format!("“{text}” is a shift and a label"))
            } else {
                Ok(text)
            }
        }
        ([], None) => Err("a cross-peak has neither label nor shift".to_owned()),
        (group, _) if group.len() > 1 && !position.ambiguous => {
            Err("a cross-peak belongs to one pair of signals; others have to be marked as alternatives".to_owned())
        }
        (group, _) => labels.group(group),
    }
}

fn value(line: &mut String, key: &str, value: Option<f64>) -> Result<(), String> {
    if let Some(value) = value {
        let _ = write!(line, ", {key}={}", free(value)?);
    }
    Ok(())
}

fn couplings(line: &mut String, key: &str, list: &[PartnerCoupling], labels: &Labels) -> Result<(), String> {
    for (i, coupling) in list.iter().enumerate() {
        let start = if i == 0 { format!("{key}=") } else { String::new() };
        let _ = write!(line, ", {start}{}", decimal(coupling.value, 2)?);
        if let Some(with) = &coupling.with {
            let _ = write!(line, "({})", labels.write(with)?);
        }
    }
    Ok(())
}
