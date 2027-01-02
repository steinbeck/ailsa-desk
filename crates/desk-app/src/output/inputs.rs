//! What a search was given, and who decided it: the app by its proposals, a person, or an AI.
//!
//! Whoever reads a report has to be able to tell a choice of the app from a judgement of somebody. So everything that
//! [`desk_core::problem_of::pose`] hands to the engine appears here, either in a sentence about what the app chose or in a line of
//! its own with the one who decided and the reason. The record knows what the app had proposed, even after it was changed.

use super::report::{Assumption, Claim, correlation_name};
use super::signals::{Case, order, reach, usual_reach};
use desk_core::command::Command;
use desk_core::exec::rule_sentence;
use desk_core::journal::Entry;
use desk_core::model::{
    Atom, Bond, Choice, Entity, Fragment, FragmentUse, Hybrid, Id, Link, LinkKind, LinkStatus, NeighbourRule, Origin,
    Peak, PeakRole, SearchSettings, Spectrum, SpectrumKind,
};
use desk_core::problem_of::LONG_RANGE_REACH;
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use std::collections::{BTreeMap, BTreeSet};

/// What the record says about the entries beyond their present state.
#[derive(Default)]
pub struct History {
    /// Entries as the app or a file last proposed them.
    links: BTreeMap<Id, Link>,
    atoms: BTreeMap<Id, Atom>,
    hydrogens: BTreeMap<Id, Choice<u8>>,
    hybrids: BTreeMap<Id, Choice<Hybrid>>,
    /// Proposed correlations that somebody removed.
    removed: BTreeSet<Id>,
    /// Who last changed a setting of the search, and why.
    settings: BTreeMap<&'static str, (Origin, Text)>,
    /// The reasons for what was decided about lines of a spectrum and about the shifts of an atom. The entries themselves have no
    /// place for them.
    reasons: BTreeMap<Id, Text>,
}

impl History {
    pub fn of<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Self {
        let mut h = Self::default();
        for entry in entries {
            let by_command = matches!(
                entry.command.known(),
                Some(Command::LinksRemove { .. } | Command::AtomsRemove { .. } | Command::PeaksRemove { .. })
            );
            let why = entry.why.as_deref().map(str::trim).filter(|w| !w.is_empty()).map(Text::same).unwrap_or_default();
            for change in &entry.changes {
                match change.after.as_deref() {
                    Some(Entity::Link(l)) => {
                        h.removed.remove(&l.id);
                        if !l.origin.is_decision() {
                            h.links.insert(l.id.clone(), l.clone());
                        }
                    }
                    Some(Entity::Peak(p)) if p.origin.is_decision() => {
                        h.reasons.insert(p.id.clone(), why.clone());
                    }
                    Some(Entity::Atom(a)) => {
                        if !a.origin.is_decision() {
                            h.atoms.insert(a.id.clone(), a.clone());
                        } else if own_values_changed(change.before.as_deref(), a) {
                            h.reasons.insert(a.id.clone(), why.clone());
                        }
                        if !a.hydrogens.origin.is_decision() {
                            h.hydrogens.insert(a.id.clone(), a.hydrogens.clone());
                        }
                        if !a.hybrid.origin.is_decision() {
                            h.hybrids.insert(a.id.clone(), a.hybrid.clone());
                        }
                    }
                    Some(Entity::Search(now)) => {
                        let before = match change.before.as_deref() {
                            Some(Entity::Search(s)) => s.clone(),
                            _ => SearchSettings::default(),
                        };
                        for (name, changed) in [
                            ("bredt", now.bredt != before.bredt),
                            ("rings", now.forbidden_rings != before.forbidden_rings),
                            ("long", now.long_range != before.long_range),
                            ("lines", now.extra_lsd != before.extra_lsd),
                            ("input", now.manual_lsd != before.manual_lsd),
                        ] {
                            if changed {
                                h.settings.insert(name, (Origin::of(&entry.actor), why.clone()));
                            }
                        }
                    }
                    None if by_command && h.links.contains_key(&change.id) => {
                        h.removed.insert(change.id.clone());
                    }
                    _ => {}
                }
            }
        }
        h
    }

    /// The correlation as the app or a file proposed it; none if somebody added it or the record does not tell.
    pub fn proposed(&self, link: &Id) -> Option<&Link> {
        self.links.get(link)
    }

    fn set_by(&self, setting: &str) -> (Origin, Text) {
        self.settings.get(setting).cloned().unwrap_or((Origin::Human, Text::default()))
    }

    fn reason(&self, id: &Id) -> Text {
        self.reasons.get(id).cloned().unwrap_or_default()
    }
}

/// Whether a change touches what an atom has beside hydrogens, hybridisation and bonds, which carry a reason of their own.
fn own_values_changed(before: Option<&Entity>, now: &Atom) -> bool {
    match before {
        Some(Entity::Atom(was)) => {
            (was.shift, was.charge) != (now.shift, now.charge) || was.proton_shifts != now.proton_shifts
        }
        _ => true,
    }
}

/// `C5 (107.20)`, `O1`.
fn called(state: &State, id: &Id) -> String {
    match state.get::<Atom>(id) {
        Some(a) => a.shift.map_or_else(|| a.label.clone(), |s| format!("{} ({})", a.label, ppm(s))),
        None => id.to_string(),
    }
}

/// `C1–C4, C7, O1`: runs of three and more are drawn together.
fn ranges(atoms: &[&Atom]) -> String {
    let mut names: Vec<(&str, Option<u32>, &str)> = atoms
        .iter()
        .map(|a| (a.element.as_str(), a.label.strip_prefix(a.element.as_str()).and_then(|n| n.parse().ok()), &*a.label))
        .collect();
    names.sort_by_key(|(e, n, label)| (order(if *e == "C" { "" } else { label }), n.unwrap_or(u32::MAX), *label));
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < names.len() {
        let mut end = i;
        while end + 1 < names.len()
            && names[end + 1].0 == names[i].0
            && names[end].1.zip(names[end + 1].1).is_some_and(|(a, b)| b == a + 1)
        {
            end += 1;
        }
        if end >= i + 2 {
            out.push(format!("{}–{}", names[i].2, names[end].2));
        } else {
            out.extend(names[i..=end].iter().map(|n| n.2.to_owned()));
        }
        i = end + 1;
    }
    out.join(", ")
}

fn hydrogens(allowed: &[u8]) -> (String, String) {
    let list = |and: &str| {
        let all: Vec<String> = allowed.iter().map(u8::to_string).collect();
        match all.as_slice() {
            [first @ .., last] if !first.is_empty() => format!("{} {and} {last}", first.join(", ")),
            _ => all.concat(),
        }
    };
    if allowed.last() == Some(&1) {
        (format!("{} hydrogen", list("or")), format!("{} Wasserstoff", list("oder")))
    } else if allowed == [0] {
        ("no hydrogen".into(), "keinen Wasserstoff".into())
    } else {
        (format!("{} hydrogens", list("or")), format!("{} Wasserstoffe", list("oder")))
    }
}

fn hybrids(allowed: &[Hybrid]) -> (String, String) {
    let mut all: Vec<&str> = allowed
        .iter()
        .map(|h| match h {
            Hybrid::Sp => "sp",
            Hybrid::Sp2 => "sp2",
            Hybrid::Sp3 => "sp3",
        })
        .collect();
    all.sort_unstable();
    (all.join(" or "), all.join(" oder "))
}

/// `all 16 atoms`, `14 of the 16 atoms`.
fn share(n: usize, of: usize) -> (String, String) {
    if n == of {
        (format!("all {of} atoms"), format!("allen {of} Atomen"))
    } else {
        (format!("{n} of the {of} atoms"), format!("{n} der {of} Atome"))
    }
}

fn status(s: LinkStatus) -> (&'static str, &'static str) {
    match s {
        LinkStatus::Used => ("used", "verwendet"),
        LinkStatus::Held => ("held back", "zurückgehalten"),
        LinkStatus::Rejected => ("rejected", "verworfen"),
    }
}

/// The settings the structures of the report were searched with.
fn settings(case: &Case) -> SearchSettings {
    case.run.as_ref().map_or_else(|| case.state.search(), |r| r.settings.clone())
}

/// What the app chose or a file brought along. What only a search does is told once there was one.
pub fn given(case: &Case, history: &History) -> Vec<Claim> {
    let state = &case.state;
    let settings = settings(case);
    let mut out = Vec::new();
    if let Some(origin) = state.sample().formula_origin.filter(|_| !state.sample().formula.is_empty()) {
        let text = match &origin {
            Origin::Human if state.sample().formula_file.is_some() => text!(
                "The molecular formula comes from the file “{}”; a person accepted it.",
                "Die Summenformel stammt aus der Datei „{}“; ein Mensch hat sie übernommen.";
                state.sample().formula_file.unwrap_or_default()
            ),
            Origin::Measured if state.sample().formula_file.is_some() => text!(
                "The molecular formula comes from the file “{}” beside the measured data; the app took it from there.",
                "Die Summenformel stammt aus der Datei „{}“ bei den Messdaten; die App hat sie dort übernommen.";
                state.sample().formula_file.unwrap_or_default()
            ),
            Origin::Human => {
                text!("A person entered the molecular formula.", "Die Summenformel hat ein Mensch eingetragen.")
            }
            Origin::Ai { model, .. } => {
                text!("{} entered the molecular formula.", "Die Summenformel hat {} eingetragen."; model)
            }
            Origin::Computed { by, .. } | Origin::Imported { by } => {
                text!("The molecular formula comes from {}.", "Die Summenformel stammt aus: {}."; by)
            }
            Origin::Measured => {
                text!("The molecular formula comes from the data.", "Die Summenformel stammt aus den Daten.")
            }
        };
        out.push(Claim::new(text, Vec::new()));
    }
    if settings.manual_lsd.is_some() {
        out.push(Claim::new(
            text!(
                "The LSD input was written by hand. Only that text was searched; the atoms, correlations and conditions of the project had no say.",
                "Die LSD-Eingabe wurde von Hand geschrieben. Nur dieser Text wurde durchsucht; Atome, Korrelationen und Bedingungen des Projekts hatten keinen Einfluss."
            ),
            Vec::new(),
        ));
    }
    let atoms: Vec<&Atom> = state.all::<Atom>().collect();
    if !atoms.is_empty() {
        out.extend(about_atoms(&atoms));
    }
    out.extend(about_correlations(case, history, &settings));
    out.extend(left_out(state));
    if case.found.is_some() && settings.bredt && settings.manual_lsd.is_none() {
        out.push(Claim::new(
            text!(
                "Structures with a double bond at a bridgehead were left out (Bredt's rule), as the app does unless told otherwise.",
                "Strukturen mit einer Doppelbindung am Brückenkopf blieben weg (Bredtsche Regel); das macht die App, solange niemand es ändert."
            ),
            Vec::new(),
        ));
    }
    out
}

fn about_atoms(atoms: &[&Atom]) -> Vec<Claim> {
    let mut out = Vec::new();
    let ids = |list: &[&Atom]| list.iter().map(|a| a.id.clone()).collect::<Vec<Id>>();
    let imported: Vec<&Atom> = atoms.iter().copied().filter(|a| matches!(a.origin, Origin::Imported { .. })).collect();
    if let Some(Origin::Imported { by }) = imported.first().map(|a| &a.origin) {
        let (n, all) = (imported.len(), atoms.len());
        out.push(Claim::new(
            text!(
                "Taken over from {by}, with hydrogens and hybridisation: {n} of {all} atoms.",
                "Aus {by} übernommen, mit Wasserstoffen und Hybridisierung: {n} von {all} Atomen."
            ),
            ids(&imported),
        ));
    }
    let by_app = |o: &Origin| matches!(o, Origin::Computed { .. } | Origin::Measured);
    let counted: Vec<&Atom> = atoms.iter().copied().filter(|a| by_app(&a.hydrogens.origin)).collect();
    if !counted.is_empty() {
        let (en, de) = share(counted.len(), atoms.len());
        let open: Vec<&Atom> = counted.iter().copied().filter(|a| a.hydrogens.is_open()).collect();
        let (more, mehr) = if open.is_empty() {
            (String::new(), String::new())
        } else {
            (format!("; it left them open at {}", ranges(&open)), format!("; offen ließ sie {}", ranges(&open)))
        };
        out.push(Claim::new(
            text!(
                "The app chose the number of hydrogens at {en} from the spectra and the formula{more}.",
                "Die Zahl der Wasserstoffe an {de} hat die App aus Spektren und Summenformel bestimmt{mehr}."
            ),
            ids(&counted),
        ));
    }
    let hybrid: Vec<&Atom> = atoms.iter().copied().filter(|a| by_app(&a.hybrid.origin)).collect();
    if !hybrid.is_empty() {
        let (en, de) = share(hybrid.len(), atoms.len());
        let mut kinds: BTreeMap<(usize, String, String), Vec<&Atom>> = BTreeMap::new();
        for atom in &hybrid {
            let (en, de) = hybrids(&atom.hybrid.allowed);
            kinds.entry((atom.hybrid.allowed.len(), en, de)).or_default().push(atom);
        }
        let list = |german: bool| {
            let kind = |((_, en, de), atoms): (&(usize, String, String), &Vec<&Atom>)| {
                format!("{}: {}", if german { de } else { en }, ranges(atoms))
            };
            kinds.iter().map(kind).collect::<Vec<_>>().join("; ")
        };
        let (kinds_en, kinds_de) = (list(false), list(true));
        out.push(Claim::new(
            text!(
                "The app chose the hybridisation of {en} from shifts and formula. {kinds_en}.",
                "Die Hybridisierung von {de} hat die App aus Verschiebungen und Summenformel bestimmt. {kinds_de}."
            ),
            ids(&hybrid),
        ));
    }
    out
}

fn about_correlations(case: &Case, history: &History, settings: &SearchSettings) -> Vec<Claim> {
    let state = &case.state;
    let all: Vec<&Link> = state.all::<Link>().filter(|l| l.kind != LinkKind::OneBond).collect();
    let mut out = Vec::new();
    let imported = all.iter().filter(|l| matches!(l.origin, Origin::Imported { .. })).count();
    if imported > 0 {
        out.push(Claim::new(
            text!(
                "{imported} ⟨correlation comes|correlations come⟩ from the imported record.",
                "{imported} ⟨Korrelation stammt|Korrelationen stammen⟩ aus dem eingelesenen Datensatz."
            ),
            Vec::new(),
        ));
    }
    let proposed: Vec<(&Link, &Link)> = all
        .iter()
        .filter_map(|l| Some((*l, history.proposed(&l.id)?)))
        .filter(|(_, p)| matches!(p.origin, Origin::Computed { .. } | Origin::Measured))
        .collect();
    if !proposed.is_empty() {
        let n = |s: LinkStatus| proposed.iter().filter(|(_, p)| p.status == s).count();
        let (used, held, rejected) = (n(LinkStatus::Used), n(LinkStatus::Held), n(LinkStatus::Rejected));
        let decided: Vec<&(&Link, &Link)> = proposed.iter().filter(|(now, _)| now.origin.is_decision()).collect();
        let confirmed = decided.iter().filter(|(now, was)| same(now, was)).count();
        let changed = decided.len() - confirmed;
        let total = proposed.len();
        let choice = text!(
            "The app read {total} HMBC and COSY correlations from the spectra and chose which to use: {used} used, {held} held back, {rejected} rejected.",
            "Die App hat {total} HMBC- und COSY-Korrelationen aus den Spektren gelesen und ausgewählt: {used} verwendet, {held} zurückgehalten, {rejected} verworfen."
        );
        let judged = if decided.is_empty() {
            text!(
                "Nobody confirmed or changed any of these choices.",
                "Niemand hat eine dieser Entscheidungen bestätigt oder geändert."
            )
        } else {
            text!(
                "Changed since: {changed}, confirmed: {confirmed}, as listed below; the other choices stand as the app made them.",
                "Seither geändert: {changed}, bestätigt: {confirmed}, siehe unten; die übrigen Entscheidungen stehen so, wie die App sie getroffen hat."
            )
        };
        let refs = proposed.iter().map(|(l, _)| l.id.clone()).collect();
        out.push(Claim::new(
            Text::new(format!("{} {}", choice.en, judged.en), format!("{} {}", choice.de, judged.de)),
            refs,
        ));
    }
    let gone = history.removed.iter().filter(|id| state.get::<Link>(id).is_none()).count();
    if gone > 0 {
        out.push(Claim::new(
            text!(
                "{gone} ⟨correlation|correlations⟩ proposed by the app: removed for good.",
                "{gone} ⟨Korrelation|Korrelationen⟩, von der App vorgeschlagen: endgültig entfernt."
            ),
            Vec::new(),
        ));
    }
    if case.found.is_some() && settings.manual_lsd.is_none() && !all.is_empty() {
        let used = |kind: LinkKind| all.iter().filter(|l| l.kind == kind && l.status == LinkStatus::Used).count();
        let (hmbc, cosy) = (used(LinkKind::Hmbc), used(LinkKind::Cosy));
        out.push(Claim::new(
            if settings.engine == "surge" {
                text!(
                    "The engine Surge knows only the formula and small rings; no correlation went into the search.",
                    "Die Engine Surge kennt nur Summenformel und kleine Ringe; keine Korrelation ging in die Suche ein."
                )
            } else {
                text!(
                    "Correlations that went into the search: {hmbc} HMBC and {cosy} COSY.",
                    "In die Suche eingegangene Korrelationen: {hmbc} HMBC und {cosy} COSY."
                )
            },
            Vec::new(),
        ));
    }
    out
}

/// Lines of the 13C spectrum that count as something else than the substance.
fn left_out(state: &State) -> Option<Claim> {
    let carbon = state.all::<Spectrum>().find(|s| s.kind == SpectrumKind::Carbon)?;
    let mut groups: Vec<(&str, &str, Vec<&Peak>)> = Vec::new();
    for (role, en, de) in [
        (PeakRole::Solvent, "solvent", "Lösungsmittel"),
        (PeakRole::Impurity, "impurity", "Verunreinigung"),
        (PeakRole::Artefact, "artefact", "Artefakt"),
        (PeakRole::Unsure, "unsure", "unsicher"),
    ] {
        let mut list: Vec<&Peak> = state.all::<Peak>().filter(|p| p.spectrum == carbon.id && p.role == role).collect();
        list.sort_by(|a, b| b.at.first().partial_cmp(&a.at.first()).unwrap_or(std::cmp::Ordering::Equal));
        if !list.is_empty() {
            groups.push((en, de, list));
        }
    }
    if groups.is_empty() {
        return None;
    }
    let words = |german: bool| {
        let one = |(en, de, list): &(&str, &str, Vec<&Peak>)| {
            let shifts: Vec<String> = list.iter().filter_map(|p| p.at.first()).map(|v| ppm(*v)).collect();
            format!("{} ({})", shifts.join(", "), if german { de } else { en })
        };
        groups.iter().map(one).collect::<Vec<_>>().join("; ")
    };
    let (en, de) = (words(false), words(true));
    Some(Claim::new(
        text!(
            "Lines of the 13C spectrum not counted as carbons of the substance: {en}.",
            "Linien des 13C-Spektrums, die nicht als Kohlenstoffe der Substanz zählen: {de}."
        ),
        groups.iter().flat_map(|g| g.2.iter().map(|p| p.id.clone())).collect(),
    ))
}

fn same(now: &Link, was: &Link) -> bool {
    let sides = |l: &Link| {
        let (mut a, mut b) = (l.a.clone(), l.b.clone());
        a.sort();
        b.sort();
        (a, b)
    };
    now.status == was.status && reach(now) == reach(was) && sides(now) == sides(was)
}

/// What a person or an AI decided, one line each.
pub fn decisions(case: &Case, history: &History) -> Vec<Assumption> {
    let state = &case.state;
    let name = |id: &Id| called(state, id);
    let mut out = Vec::new();
    let mut push = |id: &Id, text: Text, basis: &Text, by: &Origin| {
        out.push(Assumption { id: id.clone(), text, basis: basis.clone(), by: by.clone() });
    };
    let settings = settings(case);
    let search = &settings.id;
    if let Some(input) = &settings.manual_lsd {
        let lines = one_line(input);
        push(
            search,
            text!("LSD input written by hand: {}", "LSD-Eingabe von Hand: {}"; lines),
            &history.set_by("input").1,
            &history.set_by("input").0,
        );
    }
    if !settings.extra_lsd.trim().is_empty() {
        let lines = one_line(&settings.extra_lsd);
        let legend = legend(state, &settings.extra_lsd);
        push(
            search,
            Text::new(
                format!("Lines added to the LSD input by hand: {lines}{}", legend.en),
                format!("Von Hand ergänzte Zeilen der LSD-Eingabe: {lines}{}", legend.de),
            ),
            &history.set_by("lines").1,
            &history.set_by("lines").0,
        );
    }
    if !settings.forbidden_rings.is_empty() {
        let sizes = settings.forbidden_rings.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        push(
            search,
            text!("No rings of size {}", "Keine Ringe der Größe {}"; sizes),
            &history.set_by("rings").1,
            &history.set_by("rings").0,
        );
    }
    if !settings.bredt {
        push(
            search,
            text!(
                "Double bonds at bridgeheads allowed, against Bredt's rule",
                "Doppelbindungen am Brückenkopf erlaubt, entgegen der Bredtschen Regel"
            ),
            &history.set_by("bredt").1,
            &history.set_by("bredt").0,
        );
    }
    if settings.long_range > 0 {
        let n = settings.long_range;
        let text = if n == 1 {
            text!(
                "One of the correlations used, whichever it is, may span {LONG_RANGE_REACH} bonds",
                "Eine der verwendeten Korrelationen, gleich welche, darf über {LONG_RANGE_REACH} Bindungen gehen"
            )
        } else {
            text!(
                "{n} of the correlations used, whichever they are, may span {LONG_RANGE_REACH} bonds",
                "{n} der verwendeten Korrelationen, gleich welche, dürfen über {LONG_RANGE_REACH} Bindungen gehen"
            )
        };
        // It can also be allowed for one search alone.
        let once = case.run.as_ref().filter(|_| !history.settings.contains_key("long"));
        let (by, why) = once.map_or_else(|| history.set_by("long"), |r| (r.origin.clone(), Text::default()));
        push(search, text, &why, &by);
    }
    for bond in state.all::<Bond>() {
        let text = text!("Bond between {} and {}", "Bindung zwischen {} und {}"; name(&bond.a), name(&bond.b));
        push(&bond.id, text, &bond.basis, &bond.origin);
    }
    for rule in state.all::<NeighbourRule>() {
        push(&rule.id, rule_sentence(rule, &name), &rule.basis, &rule.origin);
    }
    for fragment in state.all::<Fragment>().filter(|f| f.mode != FragmentUse::Off) {
        let text = match fragment.mode {
            FragmentUse::Forbidden => text!("Fragment “{}” excluded", "Fragment „{}“ ausgeschlossen"; fragment.name),
            _ => text!("Fragment “{}” required", "Fragment „{}“ verlangt"; fragment.name),
        };
        push(&fragment.id, text, &fragment.basis, &fragment.origin);
    }
    for atom in state.all::<Atom>() {
        of_atom(state, history, atom, &mut push);
    }
    of_correlations(case, history, &mut push);
    // Which lines do not belong to the substance is a decision like any other.
    for spectrum in state.all::<Spectrum>().filter(|s| s.kind == SpectrumKind::Carbon) {
        for peak in state.all::<Peak>().filter(|p| p.spectrum == spectrum.id && p.origin.is_decision()) {
            let Some(at) = peak.at.first().map(|v| ppm(*v)) else { continue };
            let text = match peak.role {
                PeakRole::Signal => text!("{at} ppm counts as a signal", "{at} ppm zählt als Signal"),
                PeakRole::Solvent => text!("{at} ppm counts as solvent", "{at} ppm zählt als Lösungsmittel"),
                PeakRole::Impurity => text!("{at} ppm counts as an impurity", "{at} ppm zählt als Verunreinigung"),
                PeakRole::Artefact => text!("{at} ppm counts as an artefact", "{at} ppm zählt als Artefakt"),
                PeakRole::Unsure => text!("{at} ppm is left open", "{at} ppm bleibt offen"),
            };
            push(&peak.id, text, &history.reason(&peak.id), &peak.origin);
        }
    }
    out
}

fn one_line(text: &str) -> String {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ")
}

/// LSD counts the atoms; whoever reads the line does not know its numbers. Only for lines whose numbers are all atoms.
fn legend(state: &State, lines: &str) -> Text {
    let atoms = desk_core::exec::in_order(state.all::<Atom>().collect());
    let mut named: BTreeMap<usize, String> = BTreeMap::new();
    for line in lines.lines() {
        let mut words = line.split(';').next().unwrap_or_default().split_whitespace();
        if !matches!(words.next(), Some("BOND" | "HMBC" | "HMQC" | "HSQC" | "COSY")) {
            continue;
        }
        for n in words.take(2).filter_map(|w| w.parse::<usize>().ok()) {
            if let Some(atom) = n.checked_sub(1).and_then(|i| atoms.get(i)) {
                named.insert(n, called(state, &atom.id));
            }
        }
    }
    if named.is_empty() {
        return Text::default();
    }
    let list = |is: &str| named.iter().map(|(n, name)| format!("{n} {is} {name}")).collect::<Vec<_>>().join(", ");
    Text::new(format!(" (atom {})", list("is")), format!(" (Atom {})", list("ist")))
}

fn of_atom(state: &State, history: &History, atom: &Atom, push: &mut impl FnMut(&Id, Text, &Text, &Origin)) {
    let name = called(state, &atom.id);
    let was = history.atoms.get(&atom.id);
    if atom.origin.is_decision() {
        let mut said: Vec<Text> = Vec::new();
        match was {
            None => said.push(text!("added to the list of atoms", "zur Atomliste hinzugefügt")),
            Some(was) => {
                if atom.shift != was.shift {
                    let old = was.shift.map_or_else(|| "–".to_owned(), ppm);
                    said.push(text!("shift changed, was {old}", "Verschiebung geändert, war {old}"));
                }
                if atom.proton_shifts != was.proton_shifts {
                    let list = atom.proton_shifts.iter().map(|s| ppm(*s)).collect::<Vec<_>>().join(", ");
                    said.push(if list.is_empty() {
                        text!("proton shifts removed", "Protonenverschiebungen entfernt")
                    } else {
                        text!("proton shifts set to {list}", "Protonenverschiebungen gesetzt auf {list}")
                    });
                }
            }
        }
        if !said.is_empty() {
            let join = |f: fn(&Text) -> &str| said.iter().map(f).collect::<Vec<_>>().join(", ");
            let text = Text::new(format!("{name}: {}", join(|t| &t.en)), format!("{name}: {}", join(|t| &t.de)));
            push(&atom.id, text, &history.reason(&atom.id), &atom.origin);
        }
    }
    if atom.charge != 0 {
        let text = text!("{name} carries the charge {:+}", "{name} trägt die Ladung {:+}"; atom.charge);
        push(&atom.id, text, &history.reason(&atom.id), &atom.origin);
    }
    // The usual number that nobody has stated is among what speaks against the result.
    if let Some(bonds) = atom.valence.as_ref().filter(|v| v.origin.is_decision()) {
        let n = desk_core::exec::bonds_named(&bonds.allowed);
        let text = Text::new(format!("{name} has {} bonds", n.en), format!("{name} hat {} Bindungen", n.de));
        push(&atom.id, text, &bonds.basis, &bonds.origin);
    }
    // What the app had said, or that it had said the same.
    let compared = |new: (String, String), old: Option<(String, String)>| -> (String, String) {
        match old {
            Some(old) if old == new => {
                ("; the app had chosen the same".into(), "; die App hatte dasselbe gewählt".into())
            }
            Some((en, de)) => (format!("; the app had chosen {en}"), format!("; die App hatte {de} gewählt")),
            None => (String::new(), String::new()),
        }
    };
    if atom.hydrogens.origin.is_decision() {
        let new = hydrogens(&atom.hydrogens.allowed);
        let old = history.hydrogens.get(&atom.id).map(|h| hydrogens(&h.allowed));
        let more = compared(new.clone(), old);
        push(
            &atom.id,
            Text::new(format!("{name} carries {}{}", new.0, more.0), format!("{name} trägt {}{}", new.1, more.1)),
            &atom.hydrogens.basis,
            &atom.hydrogens.origin,
        );
    }
    if atom.hybrid.origin.is_decision() {
        let new = hybrids(&atom.hybrid.allowed);
        let more = compared(new.clone(), history.hybrids.get(&atom.id).map(|h| hybrids(&h.allowed)));
        push(
            &atom.id,
            Text::new(format!("{name} is {}{}", new.0, more.0), format!("{name} ist {}{}", new.1, more.1)),
            &atom.hybrid.basis,
            &atom.hybrid.origin,
        );
    }
}

/// Decisions about correlations; those that say the same about several share a line.
fn of_correlations(case: &Case, history: &History, push: &mut impl FnMut(&Id, Text, &Text, &Origin)) {
    let state = &case.state;
    let mut lines: Vec<(Text, Text, Origin, Vec<&Link>)> = Vec::new();
    for link in state.all::<Link>().filter(|l| l.origin.is_decision()) {
        let (en, de) = status(link.status);
        let was = history.proposed(&link.id);
        let mut words = match was {
            Some(was) if same(link, was) => {
                text!("{en}, as the app had chosen", "{de}, wie die App es gewählt hatte")
            }
            Some(was) if was.status != link.status => {
                let (en_was, de_was) = status(was.status);
                text!("{en}; the app had it {en_was}", "{de}; die App hatte sie {de_was}")
            }
            Some(_) => text!("{en}", "{de}"),
            // One with a peak was read from a spectrum, even if the record does not say by whom.
            None if link.peak.is_some() => text!("{en}", "{de}"),
            None => text!("added without a cross-peak, {en}", "ohne Kreuzsignal hinzugefügt, {de}"),
        };
        let limits = reach(link);
        if limits != usual_reach(link.kind) {
            let ([from, to], usual) = (limits, usual_reach(link.kind)[1]);
            let more = if from == to {
                text!("; spans {to} bonds (usual: up to {usual})", "; geht über {to} Bindungen (üblich: bis {usual})")
            } else {
                text!(
                    "; may span up to {to} bonds (usual: {usual})",
                    "; darf über bis zu {to} Bindungen gehen (üblich: {usual})"
                )
            };
            words = Text::new(words.en + &more.en, words.de + &more.de);
        }
        if was.is_some_and(|w| w.a != link.a || w.b != link.b) {
            words.en += "; assigned to other atoms than the app had";
            words.de += "; anderen Atomen zugeordnet als von der App";
        }
        // The measurement stands in the table; here only what somebody gave as a reason.
        let basis = if link.basis.is_written() { link.basis.clone() } else { Text::default() };
        match lines.iter_mut().find(|l| l.0 == words && l.1 == basis && l.2 == link.origin) {
            Some(line) => line.3.push(link),
            None => lines.push((words, basis, link.origin.clone(), vec![link])),
        }
    }
    for (words, basis, by, links) in lines {
        let names: Vec<String> = links.iter().map(|l| correlation_name(state, l)).collect();
        let names = names.join(", ");
        push(&links[0].id, Text::new(format!("{names}: {}", words.en), format!("{names}: {}", words.de)), &basis, &by);
    }
}
