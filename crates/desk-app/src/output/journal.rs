//! Text for the supporting information, as journals print it.
//!
//! The patterns were taken from author guidelines and published articles, see `docs/dev/output.md`. Everything the app
//! calculated or guessed stays out of the text; what is missing or does not add up is said beside it.

use super::report::Claim;
use super::rich::{Document, Line, Table, plain, read};
use super::signals::{Case, Multiplet, Position, calculated_ion, multiplets, positions};
use case_engine::formula::Formula;
use desk_core::model::{Peak, Spectrum, SpectrumKind};
use desk_core::state::State;
use desk_core::text;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Journals of the American Chemical Society.
    Acs,
    /// Journals of the Royal Society of Chemistry.
    Rsc,
    /// European Journal of Organic Chemistry and others at Wiley.
    Wiley,
    /// Journal of Natural Products: a table.
    JNatProd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct JournalText {
    pub style: Style,
    pub document: Document,
    /// What does not add up or is missing. Not part of the text.
    pub notes: Vec<Claim>,
    /// The same as plain text and as HTML, for the clipboard.
    pub text: String,
    pub html: String,
}

/// `CDCl_{3}`, `DMSO-*d*_{6}`: names used by spectrometers in the spelling of journals.
fn solvent(name: &str) -> String {
    let key: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let known = match key.as_str() {
        "cdcl3" | "chloroform" | "chloroformd" => "CDCl_{3}",
        "dmso" | "dmsod6" => "DMSO-*d*_{6}",
        "meod" | "cd3od" | "methanol" | "methanold4" => "CD_{3}OD",
        "acetone" | "acetoned6" => "acetone-*d*_{6}",
        "c6d6" | "benzene" | "benzened6" => "C_{6}D_{6}",
        "d2o" => "D_{2}O",
        "cd3cn" | "acetonitrile" | "acetonitriled3" => "CD_{3}CN",
        "cd2cl2" | "dichloromethane" | "dichloromethaned2" => "CD_{2}Cl_{2}",
        "pyr" | "pyridine" | "pyridined5" => "pyridine-*d*_{5}",
        "thf" | "thfd8" => "THF-*d*_{8}",
        "tol" | "toluene" | "toluened8" => "toluene-*d*_{8}",
        _ => return plain(name),
    };
    known.to_owned()
}

/// `C_{14}H_{18}O_{2}`
fn formula(text: &str) -> String {
    let mut out = String::new();
    let mut low = false;
    for c in text.chars().filter(char::is_ascii_alphanumeric) {
        if c.is_ascii_digit() != low {
            out.push_str(if low { "}" } else { "_{" });
            low = !low;
        }
        out.push(c);
    }
    if low { out + "}" } else { out }
}

/// `[M+H]+` as `[M + H]^{+}`.
fn ion(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let (inside, outside) = text.split_once(']').unwrap_or((&text, ""));
    let mut spaced = String::new();
    for c in inside.chars() {
        match c {
            '+' => spaced.push_str(" + "),
            '-' | '−' | '–' => spaced.push_str(" − "),
            c => spaced.push_str(&plain(&c.to_string())),
        }
    }
    let outside = outside.replace('-', "−");
    if outside.is_empty() { spaced } else { format!("{spaced}]^{{{outside}}}") }
}

/// With the minus sign of print.
fn fixed(value: f64, digits: usize) -> String {
    desk_core::text::fixed(value, digits).replace('-', "−")
}

/// Shift of the peak itself where the atom only holds its rounded value, so that nothing is rounded twice.
fn exact(state: &State, p: &Position) -> Option<f64> {
    let shift = p.shift?;
    let peak = p.peak.as_ref().and_then(|id| state.get::<Peak>(id)).and_then(|p| p.at.first().copied());
    Some(peak.filter(|at| (at - shift).abs() < 0.0051).unwrap_or(shift))
}

fn frequency(state: &State, nucleus: &str, kinds: &[SpectrumKind]) -> Option<f64> {
    let of = |s: &Spectrum| s.axes.iter().find(|a| a.nucleus.as_deref() == Some(nucleus)).and_then(|a| a.mhz);
    kinds
        .iter()
        .find_map(|kind| state.all::<Spectrum>().find(|s| s.kind == *kind).and_then(of))
        .or_else(|| state.all::<Spectrum>().find_map(of))
}

/// Frequency and solvent in the order of the journal.
fn conditions(style: Style, mhz: Option<f64>, solvent: &str) -> String {
    let mhz = mhz.map(|f| format!("{f:.0} MHz"));
    let solvent = (!solvent.is_empty()).then(|| solvent.to_owned());
    let parts = match style {
        Style::Acs => [solvent, mhz],
        _ => [mhz, solvent],
    };
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) }
}

fn couplings(style: Style, values: &[f64]) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    let list = values.iter().map(|j| fixed(*j, 1)).collect::<Vec<_>>().join(", ");
    Some(if style == Style::Wiley { format!("*J*={list} Hz") } else { format!("*J* = {list} Hz") })
}

/// Shift, or the limits of a multiplet that nobody can resolve.
fn place(m: &Multiplet) -> String {
    if m.is_wide() { format!("{}–{}", fixed(m.from, 2), fixed(m.to, 2)) } else { fixed(m.shift, 2) }
}

fn whole(protons: f64) -> u32 {
    protons.round().clamp(0.0, 9999.0) as u32
}

fn proton_line(style: Style, signals: &[Multiplet], conditions: &str, with_positions: bool) -> String {
    let entry = |m: &Multiplet| {
        let pattern = m.pattern.as_deref().map(plain);
        let protons = m.protons.map(|n| format!("{}H", whole(n)));
        let couplings = couplings(style, &m.couplings);
        let mut parts = match style {
            Style::Acs => vec![pattern, protons, couplings],
            _ => vec![pattern, couplings, protons],
        };
        if with_positions && !m.positions.is_empty() {
            let names = m.positions.iter().map(|p| format!("H-{}", plain(p))).collect::<Vec<_>>();
            parts.push(Some(names.join(", ")));
        }
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        if parts.is_empty() { place(m) } else { format!("{} ({})", place(m), parts.join(", ")) }
    };
    let list = signals.iter().map(entry).collect::<Vec<_>>().join(", ");
    match style {
        Style::Rsc => format!("^{{1}}H NMR{conditions} *δ* {list}."),
        Style::Wiley => format!("^{{1}}H NMR{conditions}: *δ*={list} ppm."),
        _ => format!("^{{1}}H NMR{conditions}: *δ* {list}."),
    }
}

/// One digit after the point, two where two signals would look the same.
fn carbon_numbers(state: &State, positions: &[Position]) -> Vec<(String, String, usize)> {
    let mut all: Vec<(f64, &Position)> =
        positions.iter().filter(|p| p.element == "C").filter_map(|p| Some((exact(state, p)?, p))).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.iter()
        .map(|(shift, p)| {
            let short = fixed(*shift, 1);
            let same = all.iter().filter(|(other, _)| fixed(*other, 1) == short).count() > 1;
            (if same { fixed(*shift, 2) } else { short }, p.name.clone(), p.atoms.len())
        })
        .collect()
}

fn carbon_line(style: Style, carbons: &[(String, String, usize)], conditions: &str, with_positions: bool) -> String {
    let entry = |(shift, name, n): &(String, String, usize)| {
        let mut parts = Vec::new();
        if *n > 1 {
            parts.push(format!("{n}C"));
        }
        if with_positions {
            parts.push(format!("C-{}", plain(name)));
        }
        if parts.is_empty() { shift.clone() } else { format!("{shift} ({})", parts.join(", ")) }
    };
    let list = carbons.iter().map(entry).collect::<Vec<_>>().join(", ");
    match style {
        Style::Acs => format!("^{{13}}C{{^{{1}}H}} NMR{conditions}: *δ* {list}."),
        Style::Rsc => format!("^{{13}}C NMR{conditions} *δ* {list}."),
        Style::Wiley => format!("^{{13}}C NMR{conditions}: *δ*={list} ppm."),
        Style::JNatProd => format!("^{{13}}C NMR{conditions}: *δ* {list}."),
    }
}

fn mass_line(style: Style, state: &State) -> Option<String> {
    let sample = state.sample();
    let measured = sample.exact_mass?;
    let (calculated, of) = calculated_ion(state)?;
    let calculated = fixed(calculated, 4);
    let (found, ion, of) = (fixed(measured.mz, 4), ion(&measured.ion), formula(&of));
    let charge = ion.split_once("]").map_or("", |(_, c)| c);
    Some(match style {
        Style::Acs => format!("HRMS *m/z*: {ion} Calcd for {of} {calculated}; Found {found}."),
        Style::Rsc => format!("HRMS *m/z*: {ion} calcd {of} {calculated}; found {found}."),
        Style::Wiley => format!("HRMS *m/z* calcd for {of}{charge} {ion}: {calculated}; found: {found}."),
        Style::JNatProd => format!("HRMS *m/z* {found} {ion} (calcd for {of}, {calculated})."),
    })
}

fn table(state: &State, positions: &[Position], conditions: &str) -> Table {
    let mut unsure = false;
    let mut partners = |sure: &[String], open: &[String]| {
        let mut list: Vec<String> = sure.iter().map(|n| plain(n)).collect();
        unsure |= !open.is_empty();
        list.extend(open.iter().map(|n| format!("{}^{{b}}", plain(n))));
        list.join(", ")
    };
    let cosy = positions.iter().any(|p| !p.cosy.is_empty() || !p.cosy_unsure.is_empty());
    let mut rows = Vec::new();
    for p in positions.iter().filter(|p| p.shift.is_some() || !p.protons.is_empty()) {
        let kind = p
            .hydrogens
            .iter()
            .map(|h| match h {
                0 => plain(&p.element),
                1 => format!("{}H", plain(&p.element)),
                n => format!("{}H_{{{n}}}", plain(&p.element)),
            })
            .collect::<Vec<_>>()
            .join("/");
        let carbon = match exact(state, p) {
            Some(shift) => format!("{}, {kind}", fixed(shift, 1)),
            None => kind,
        };
        let protons: Vec<String> = p
            .protons
            .iter()
            .map(|h| {
                let mut text = fixed(h.shift, 2);
                if h.overlapped {
                    text.push_str(", ovl");
                } else if let Some(pattern) = &h.pattern {
                    text = format!("{text}, {}", plain(pattern));
                    if !h.couplings.is_empty() {
                        let list = h.couplings.iter().map(|j| fixed(*j, 1)).collect::<Vec<_>>();
                        text = format!("{text} ({})", list.join(", "));
                    }
                }
                text
            })
            .collect();
        let (hmbc, cosy_list) = (partners(&p.hmbc, &p.hmbc_unsure), partners(&p.cosy, &p.cosy_unsure));
        for k in 0..protons.len().max(1) {
            let first = |text: &str| read(if k == 0 { text } else { "" });
            let mut row = vec![first(&plain(&p.name)), first(&carbon), read(protons.get(k).map_or("", String::as_str))];
            if cosy {
                row.push(first(&cosy_list));
            }
            row.push(first(&hmbc));
            rows.push(row);
        }
    }
    let mut head = vec![read("position"), read("*δ*_{C}, type"), read("*δ*_{H}, mult (*J* in Hz)")];
    if cosy {
        head.push(read("COSY"));
    }
    head.push(read("HMBC^{a}"));
    let mut notes = vec![read("^{a}HMBC correlations are from the stated proton(s) to the indicated carbon.")];
    if unsure {
        notes.push(read("^{b}Assigned to one of several overlapping protons."));
    }
    Table { title: read(&format!("NMR Spectroscopic Data{conditions} for Compound **1**")), head, rows, notes }
}

/// What does not add up, and what adds up.
fn notes(state: &State, signals: &[Multiplet], left_out: &[Multiplet], positions: &[Position]) -> Vec<Claim> {
    let mut out = Vec::new();
    let refs = |m: &Multiplet| m.ranges.clone();
    let formula = Formula::parse(&state.sample().formula).ok();
    let integrated = signals.iter().any(|m| !m.ranges.is_empty());
    let sum: u32 = signals.iter().filter_map(|m| m.protons.map(whole)).sum();
    match &formula {
        None => out.push(Claim::new(
            text!(
                "Without a molecular formula the number of protons cannot be checked.",
                "Ohne Summenformel lässt sich die Zahl der Protonen nicht prüfen."
            ),
            vec![],
        )),
        Some(f) if f.count("H") == sum => out.push(Claim::new(
            text!("The signals add up to {} H, as in the formula.", "Die Signale ergeben {} H wie in der Formel."; sum),
            vec![],
        )),
        Some(f) => out.push(Claim::new(
            text!(
                "The signals add up to {} H, the formula has {}. Protons on O or N may be missing, or an integral is wrong.",
                "Die Signale ergeben {} H, die Formel hat {}. Es können Protonen an O oder N fehlen, oder ein Integral stimmt nicht.";
                sum, f.count("H")
            ),
            vec![],
        )),
    }
    if !integrated && !signals.is_empty() {
        out.push(Claim::new(
            text!(
                "The ¹H spectrum has not been integrated. The numbers of protons come from the atom list, multiplicities are missing.",
                "Das ¹H-Spektrum ist nicht integriert. Die Protonenzahlen stammen aus der Atomliste, Multiplizitäten fehlen."
            ),
            vec![],
        ));
    }
    if integrated {
        let missing: Vec<&Multiplet> = signals.iter().filter(|m| m.ranges.is_empty()).collect();
        if !missing.is_empty() {
            let list = missing.iter().map(|m| place(m)).collect::<Vec<_>>().join(", ");
            out.push(Claim::new(
                text!(
                    "Not integrated: {} ppm. Shift and number of protons come from the atom list.",
                    "Nicht integriert: {} ppm. Verschiebung und Protonenzahl stammen aus der Atomliste."; list
                ),
                vec![],
            ));
        }
    }
    for m in signals.iter().filter(|m| !m.ranges.is_empty()) {
        if !m.overlapped.is_empty() {
            let mut inside = m.overlapped.clone();
            inside.sort_by(|a, b| b.total_cmp(a));
            let list = inside.iter().map(|s| fixed(*s, 2)).collect::<Vec<_>>().join(", ");
            out.push(Claim::new(
                text!(
                    "{} ppm holds several signals ({}). If they can be told apart in the spectrum, integrate each by itself.",
                    "{} ppm enthält mehrere Signale ({}). Sind sie im Spektrum zu trennen, integriere jedes für sich.";
                    place(m), list
                ),
                refs(m),
            ));
        } else if m.positions.is_empty() && !positions.is_empty() {
            out.push(Claim::new(
                text!(
                    "{} ppm: no proton of the atom list lies here.",
                    "{} ppm: Hier liegt kein Proton der Atomliste."; place(m)
                ),
                refs(m),
            ));
        }
        let n = m.protons.unwrap_or(0.0);
        if m.protons.is_none() {
            out.push(Claim::new(
                text!("{} ppm has no number of protons.", "{} ppm hat keine Protonenzahl."; place(m)),
                refs(m),
            ));
        } else if (n - n.round()).abs() > 0.2 {
            out.push(Claim::new(
                text!(
                    "{} ppm stands for {:.2} H, which is written as {}H. Part of the signal may lie in a neighbouring stretch.",
                    "{} ppm steht für {:.2} H, geschrieben wird {}H. Ein Teil des Signals kann im Nachbarbereich liegen.";
                    place(m), n, whole(n)
                ),
                refs(m),
            ));
        }
        if m.pattern.is_none() {
            out.push(Claim::new(
                text!("{} ppm has no multiplicity yet.", "{} ppm hat noch keine Multiplizität."; place(m)),
                refs(m),
            ));
        }
    }
    if !left_out.is_empty() {
        let list = left_out.iter().map(place).collect::<Vec<_>>().join(", ");
        out.push(Claim::new(
            text!(
                "Left out because they stand for less than half a proton: {} ppm.",
                "Weggelassen, weil sie für weniger als ein halbes Proton stehen: {} ppm."; list
            ),
            left_out.iter().flat_map(refs).collect(),
        ));
    }
    if let Some(f) = &formula {
        let carbons: usize =
            positions.iter().filter(|p| p.element == "C" && p.shift.is_some()).map(|p| p.atoms.len()).sum();
        if carbons != f.count("C") as usize {
            out.push(Claim::new(
                text!(
                    "{} carbons have a shift, the formula has {}.",
                    "{} Kohlenstoffe haben eine Verschiebung, die Formel hat {}."; carbons, f.count("C")
                ),
                vec![],
            ));
        }
    }
    match &state.sample().exact_mass {
        None => {}
        Some(m) if calculated_ion(state).is_none() => out
            .push(Claim::new(text!("The ion {} is not understood.", "Das Ion {} ist unverständlich."; m.ion), vec![])),
        Some(_) => out.push(Claim::new(
            text!(
                "Add ionisation and analyser to the HRMS line, such as ESI/Q-TOF.",
                "In der HRMS-Zeile fehlen Ionisation und Analysator, etwa ESI/Q-TOF."
            ),
            vec![],
        )),
    }
    out
}

/// The text in the style of a journal. `with_positions` adds the assignment to the lists.
pub fn journal_text(case: &Case, style: Style, with_positions: bool) -> JournalText {
    let state = &case.state;
    let positions = positions(case);
    let (signals, left_out): (Vec<Multiplet>, Vec<Multiplet>) = multiplets(state, &positions)
        .into_iter()
        .partition(|m| !m.positions.is_empty() || m.protons.is_none_or(|n| whole(n) > 0));
    let solvent = state.sample().solvent.as_deref().map(solvent).unwrap_or_default();
    let proton = conditions(style, frequency(state, "1H", &[SpectrumKind::Proton]), &solvent);
    let carbon = conditions(style, frequency(state, "13C", &[SpectrumKind::Carbon]), &solvent);
    let carbons = carbon_numbers(state, &positions);
    let mut lines: Vec<Line> = Vec::new();
    if style != Style::JNatProd {
        if !signals.is_empty() {
            lines.push(read(&proton_line(style, &signals, &proton, with_positions)));
        }
        if !carbons.is_empty() {
            lines.push(read(&carbon_line(style, &carbons, &carbon, with_positions)));
        }
    }
    lines.extend(mass_line(style, state).map(|l| read(&l)));
    let above = conditions(Style::JNatProd, frequency(state, "1H", &[SpectrumKind::Proton]), &solvent);
    let table = (!positions.is_empty()).then(|| table(state, &positions, &above));
    let document = Document { lines, table };
    let mut notes = notes(state, &signals, &left_out, &positions);
    notes.splice(0..0, case.later().map(|text| Claim::new(text, vec![])));
    JournalText { style, notes, text: document.to_text(), html: document.to_html(), document }
}

#[cfg(test)]
mod tests {
    use super::super::rich::to_text;
    use super::*;

    fn said(marked: &str) -> String {
        to_text(&read(marked))
    }

    fn signal(shift: f64, pattern: &str, couplings: &[f64], protons: f64) -> Multiplet {
        Multiplet {
            shift,
            from: shift + 0.05,
            to: shift - 0.05,
            pattern: Some(pattern.into()),
            couplings: couplings.to_vec(),
            protons: Some(protons),
            positions: vec!["5".into()],
            ranges: Vec::new(),
            overlapped: Vec::new(),
        }
    }

    /// The beginnings of the published lines the patterns were taken from.
    #[test]
    fn lines_read_like_the_published_ones() {
        let s = [signal(6.0, "t", &[4.0], 1.0), signal(1.73, "s", &[], 15.0)];
        let line = proton_line(Style::Acs, &s, &conditions(Style::Acs, Some(400.13), &solvent("C6D6")), false);
        assert_eq!(said(&line), "1H NMR (C6D6, 400 MHz): δ 6.00 (t, 1H, J = 4.0 Hz), 1.73 (s, 15H).");
        let s = [signal(7.54, "dd", &[1.7, 0.8], 1.0)];
        let line = proton_line(Style::Rsc, &s, &conditions(Style::Rsc, Some(400.13), &solvent("CDCl3")), false);
        assert_eq!(said(&line), "1H NMR (400 MHz, CDCl3) δ 7.54 (dd, J = 1.7, 0.8 Hz, 1H).");
        let s = [signal(8.73, "s", &[], 1.0), signal(8.56, "d", &[4.2], 1.0)];
        let line = proton_line(Style::Wiley, &s, &conditions(Style::Wiley, Some(300.13), &solvent("CDCl3")), false);
        assert_eq!(said(&line), "1H NMR (300 MHz, CDCl3): δ=8.73 (s, 1H), 8.56 (d, J=4.2 Hz, 1H) ppm.");
        let c = [("88.7".to_owned(), "1".to_owned(), 1), ("81.0".to_owned(), "2".to_owned(), 2)];
        let line = carbon_line(Style::Acs, &c, &conditions(Style::Acs, Some(125.0), &solvent("C6D6")), false);
        assert_eq!(said(&line), "13C{1H} NMR (C6D6, 125 MHz): δ 88.7, 81.0 (2C).");
        let line = carbon_line(Style::Wiley, &c, "", true);
        assert_eq!(said(&line), "13C NMR: δ=88.7 (C-1), 81.0 (2C, C-2) ppm.");
    }

    #[test]
    fn small_things() {
        assert_eq!(
            said(&proton_line(Style::Rsc, &[signal(1.8, "m", &[], 2.0)], "", true)),
            "1H NMR δ 1.85–1.75 (m, 2H, H-5)."
        );
        assert_eq!(fixed(7.265, 2), "7.27");
        assert_eq!(fixed(-0.05, 1), "−0.1");
        assert_eq!(said(&ion("[M+H]+")), "[M + H]+");
        assert_eq!(said(&ion("[M-H]-")), "[M − H]−");
        assert_eq!(said(&formula("C14H18O2")), "C14H18O2");
        assert_eq!(formula("C14H18O2"), "C_{14}H_{18}O_{2}");
        assert_eq!(solvent("DMSO"), "DMSO-*d*_{6}");
        // A solvent nobody knows is taken over without being read as a mark.
        assert_eq!(said(&solvent("my*mix_{1}")), "my*mix_{1}");
    }
}
