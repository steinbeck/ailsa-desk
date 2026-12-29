//! The state of a case in words and lines for a model: short, with ids that can be used in commands.

use super::words;
use crate::candidates::{Candidate, CandidateList};
use crate::checks::Check;
use crate::compare::{Compared, Shared};
use crate::idea::{Idea, IdeaVerdict};
use crate::insight::name_of_link;
use crate::rounds::{Round, ShiftKind};
use crate::scale::{Scale, scale};
use crate::stability::Stability;
use desk_core::exec::in_order;
use desk_core::journal::Entry;
use desk_core::model::named::Named;
use desk_core::model::{
    Actor, Atom, Bond, Choice, Conclusion, Fragment, Hybrid, Id, Judgement, Link, LinkKind, LinkStatus, NeighbourRule,
    Note, Origin, Peak, Range, SearchOutcome, Spectrum, SpectrumKind,
};
use desk_core::state::State;
use desk_core::text::ppm;
use std::collections::BTreeMap;
use std::fmt::Write;

fn by(origin: &Origin) -> &'static str {
    match origin {
        Origin::Measured => "file",
        Origin::Computed { .. } => "app",
        Origin::Human => "USER",
        Origin::Ai { .. } => "ai",
        Origin::Imported { .. } => "imported",
    }
}

/// The name of an enum value as used in commands.
fn word(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// `1 C, 2 C is a1, 3 O, 4 C H3; 1-2, 2=3, 2-4`: atoms counted from 1, then bonds (`~` any, `:` aromatic).
fn drawn(state: &State, f: &Fragment) -> String {
    let atoms = f.atoms.iter().enumerate().map(|(i, a)| {
        let mut text = format!("{} {}", i + 1, a.element);
        if !a.hydrogens.is_empty() {
            text += &format!(" {}", a.hydrogens.iter().map(|h| format!("H{h}")).collect::<Vec<_>>().join("|"));
        }
        if !a.hybrid.is_empty() {
            text += &format!(" {}", a.hybrid.iter().map(word).collect::<Vec<_>>().join("|"));
        }
        if let Some(atom) = a.is.as_ref().and_then(|id| state.get::<Atom>(id)) {
            text += &format!(" is {} ({})", atom.id, atom.label);
        }
        text
    });
    let sign = |order: u8| ["~", "-", "=", "#", ":"].get(usize::from(order)).copied().unwrap_or("~");
    let bonds = f.bonds.iter().map(|b| format!("{}{}{}", b.a + 1, sign(b.order), b.b + 1));
    format!("{}; {}", atoms.collect::<Vec<_>>().join(", "), bonds.collect::<Vec<_>>().join(", "))
}

fn hydrogens(c: &Choice<u8>) -> String {
    c.allowed.iter().map(|h| format!("H{h}")).collect::<Vec<_>>().join("|")
}

fn hybrid(c: &Choice<Hybrid>) -> String {
    c.allowed.iter().map(word).collect::<Vec<_>>().join("|")
}

/// A position with the digits of its axes.
fn position(scales: &[Scale], at: &[f64]) -> String {
    let number = |(d, v): (usize, &f64)| scales.get(d).copied().unwrap_or_else(|| scale("", None)).number(*v);
    at.iter().enumerate().map(number).collect::<Vec<_>>().join(", ")
}

fn shifts(list: &[f64]) -> String {
    list.iter().map(|s| ppm(*s)).collect::<Vec<_>>().join(", ")
}

/// Formula, spectra and how far the case is.
/// `waiting`: a file beside the measured data states a formula nobody has answered to. What it states is not told.
pub fn overview(state: &State, waiting: bool) -> String {
    let mut out = String::new();
    let sample = state.sample();
    let formula = if sample.formula.is_empty() { "unknown" } else { &sample.formula };
    let _ = write!(out, "Formula {formula}");
    if let Some(origin) = &sample.formula_origin {
        // Not the name of the file: it may be that of the compound.
        let file =
            if sample.formula_file.is_some() { ", who took it from a file beside the measured data" } else { "" };
        let _ = write!(out, " (set by {}{file})", by(origin));
    }
    if sample.charge != 0 {
        let _ = write!(out, ", charge {}", sample.charge);
    }
    if let Ok(f) = case_engine::formula::Formula::parse(&sample.formula) {
        let _ =
            write!(out, ", double bond equivalents {}", f64::from(f.unsaturation_doubled(sample.charge.into())) / 2.0);
    }
    let _ = writeln!(out, ". Solvent {}.", words::solvent(sample.solvent.as_deref()));
    if waiting {
        let which = if sample.formula.is_empty() { "a molecular formula" } else { "another molecular formula" };
        let _ = writeln!(
            out,
            "A file beside the measured data states {which}. The user has not answered yet whether it is right: ask them to accept \
             or decline it below the field for the formula."
        );
    }
    if let Some(mass) = &sample.exact_mass {
        let _ = writeln!(out, "Exact mass {} m/z {:.4} (tolerance {} ppm).", mass.ion, mass.mz, mass.tolerance_ppm);
    }
    let _ = writeln!(
        out,
        "\nSpectra (id, kind, range of each axis with the slowest dimension first, version, peaks picked):"
    );
    for s in state.all::<Spectrum>() {
        let axes: Vec<String> = s
            .axes
            .iter()
            .map(|a| {
                let stretch = scale(&a.unit, a.nucleus.as_deref()).stretch(a.first, a.last);
                match words::nucleus(a.nucleus.as_deref()) {
                    Some(nucleus) => format!("{nucleus} {stretch}"),
                    None if a.unit == "ppm" => format!("? {stretch}"),
                    None => stretch,
                }
            })
            .collect();
        let peaks = state.all::<Peak>().filter(|p| p.spectrum == s.id).count();
        let part = s.versions.get(s.shown as usize).map_or("", |v| words::part(&v.part));
        let raw = if s.versions.iter().any(|v| v.raw) { ", raw data present" } else { "" };
        let _ = write!(out, "{}  {}  {}", s.id, word(&s.kind), axes.join(" x "));
        if s.edited == Some(true) {
            let _ = write!(out, ", edited (CH2 opposite to CH and CH3)");
        } else if s.kind == SpectrumKind::Hsqc {
            let known = if s.edited.is_some() { "not edited" } else { "not known whether edited" };
            let _ = write!(out, ", {known}: the sign says nothing about CH2");
        }
        if s.non_uniform {
            let _ = write!(out, ", non-uniformly sampled");
        }
        let version = if part.is_empty() { String::new() } else { format!(", version {part}") };
        let _ = writeln!(out, "{version}{raw}, {peaks} peaks");
        if let Some(doubt) = s.versions.get(s.shown as usize).and_then(|v| v.doubt.as_ref()) {
            let _ = writeln!(out, "    {}", doubt.en);
        }
    }
    let links = |status: LinkStatus| state.all::<Link>().filter(|l| l.status == status).count();
    let _ = writeln!(
        out,
        "\nAtoms {}, correlations used {}, held back {}, rejected {}, fixed bonds {}, rules {}, fragments {}.",
        state.all::<Atom>().count(),
        links(LinkStatus::Used),
        links(LinkStatus::Held),
        links(LinkStatus::Rejected),
        state.all::<Bond>().count(),
        state.all::<NeighbourRule>().count(),
        state.all::<Fragment>().count(),
    );
    let settings = state.search();
    let _ = writeln!(
        out,
        "Search: at most {} s, {} solutions, {} combinations; {} long-range correlations allowed; forbidden rings {:?}.",
        settings.time_limit_s,
        settings.max_solutions,
        settings.max_combinations,
        settings.long_range,
        settings.forbidden_rings
    );
    for note in state.all::<Note>() {
        let about = note.about.as_ref().map(|a| format!(" on {a}")).unwrap_or_default();
        let _ = writeln!(out, "Note {}{about} by {}: {:?}", note.id, by(&note.origin), note.text);
    }
    if let Some(c) = state.all::<Conclusion>().filter(|c| !c.withdrawn).last() {
        let _ = writeln!(out, "Present conclusion {}: {} {}", c.id, word(&c.kind), c.structure().unwrap_or_default());
    }
    for j in state.all::<Judgement>() {
        let _ = writeln!(out, "Candidate {} {} by {}: {}", j.name(), word(&j.verdict), by(&j.origin), j.reason);
    }
    out
}

pub fn atoms(state: &State) -> String {
    let mut out = String::from(
        "id  name  shift  hydrogens  hybridisation  1H shifts of its protons  who decided (hydrogens/hybridisation): why\n",
    );
    for a in in_order(state.all::<Atom>().collect()) {
        let shift = a.shift.map_or_else(|| "-".into(), ppm);
        let _ = write!(
            out,
            "{}  {}  {shift}  {}  {}  {}",
            a.id,
            a.label,
            hydrogens(&a.hydrogens),
            hybrid(&a.hybrid),
            if a.proton_shifts.is_empty() { "-".into() } else { shifts(&a.proton_shifts) }
        );
        if a.charge != 0 {
            let _ = write!(out, "  charge {}", a.charge);
        }
        if let Some(v) = &a.valence {
            let _ = write!(
                out,
                "  bonds {} ({}: {})",
                desk_core::exec::bonds_named(&v.allowed).en,
                by(&v.origin),
                v.basis.en
            );
        }
        if let Some(e) = &a.equivalent {
            let _ = write!(out, "  equivalent group {e}");
        }
        let _ = writeln!(
            out,
            "  {}/{}: {}; {}",
            by(&a.hydrogens.origin),
            by(&a.hybrid.origin),
            a.hydrogens.basis.en,
            a.hybrid.basis.en
        );
    }
    for b in state.all::<Bond>() {
        let name = |id| state.get::<Atom>(id).map_or_else(String::new, |a| a.label.clone());
        let _ = writeln!(out, "{}  bond {}-{} by {}: {}", b.id, name(&b.a), name(&b.b), by(&b.origin), b.basis.en);
    }
    for r in state.all::<NeighbourRule>() {
        let _ = writeln!(
            out,
            "{}  rule {:?} {} {} among {} by {}: {}",
            r.id,
            r.atoms.iter().map(ToString::to_string).collect::<Vec<_>>(),
            word(&r.count),
            r.n,
            serde_json::to_string(&r.of).unwrap_or_default(),
            by(&r.origin),
            r.basis.en
        );
    }
    for f in state.all::<Fragment>() {
        let _ = writeln!(out, "{}  fragment {:?} {} by {}: {}", f.id, f.name, word(&f.mode), by(&f.origin), f.basis.en);
        let _ = writeln!(out, "  {}", drawn(state, f));
    }
    out
}

pub fn links(state: &State, of: Option<&desk_core::model::Id>, status: Option<LinkStatus>) -> String {
    let mut out = String::from("id  status  correlation (1H/13C)  reach in bonds  peak  peak/noise  by: why\n");
    let mut n = 0;
    for l in state.all::<Link>() {
        if status.is_some_and(|s| s != l.status) || of.is_some_and(|id| !l.a.contains(id) && !l.b.contains(id)) {
            continue;
        }
        n += 1;
        let reach = l.reach.map_or_else(|| "usual".into(), |[a, b]| format!("{a}-{b}"));
        let peak = l.peak.as_ref().and_then(|p| state.get::<Peak>(p));
        let snr = peak.and_then(|p| p.snr).map_or_else(|| "-".into(), |s| format!("{s:.0}"));
        let hint = peak.and_then(|p| p.hint.as_ref()).map(|h| format!(" [{}]", h.en)).unwrap_or_default();
        let _ = writeln!(
            out,
            "{}  {}  {}  {reach}  {}  {snr}{hint}  {}: {}{}",
            l.id,
            word(&l.status),
            name_of_link(state, l),
            l.peak.as_ref().map_or("-", |p| p.as_str()),
            by(&l.origin),
            l.basis.en,
            if l.measured.is_empty() { String::new() } else { format!(" (measured: {})", l.measured.en) }
        );
    }
    let _ = write!(out, "{n} correlations. Several atoms joined by / mean: one of these.");
    out
}

pub fn peaks(state: &State, spectrum: &Spectrum, region: Option<&[[f64; 2]]>, min_snr: f64) -> String {
    let inside = |p: &Peak| {
        region.is_none_or(|r| r.iter().zip(&p.at).all(|([a, b], x)| *x >= a.min(*b) && *x <= a.max(*b)))
            && p.snr.is_none_or(|s| s >= min_snr)
    };
    let scales: Vec<Scale> = spectrum.axes.iter().map(|a| scale(&a.unit, a.nucleus.as_deref())).collect();
    let unit = scales.first().map(|s| s.unit).filter(|u| !u.is_empty()).unwrap_or("an unknown unit");
    // What a person reads beside these peaks.
    let fits: BTreeMap<Id, String> =
        crate::hints::in_spectrum(state, spectrum).into_iter().filter_map(|h| Some((h.peak, h.fits?.en))).collect();
    let more = if matches!(spectrum.kind, SpectrumKind::MassSpectrum | SpectrumKind::Infrared) {
        "  [what the position fits: a possibility, the search does not use it]"
    } else {
        ""
    };
    let mut out = format!(
        "Peaks of {} ({}): id  position in {unit}  height/noise  role{more}\n",
        spectrum.id,
        word(&spectrum.kind)
    );
    let mut list: Vec<&Peak> = state.all::<Peak>().filter(|p| p.spectrum == spectrum.id && inside(p)).collect();
    list.sort_by(|a, b| b.at.first().partial_cmp(&a.at.first()).unwrap_or(std::cmp::Ordering::Equal));
    for p in &list {
        let snr = p.snr.map_or_else(|| "-".into(), |s| format!("{s:.0}"));
        let sign = if p.height < 0.0 { " negative" } else { "" };
        let _ = write!(out, "{}  {}  {snr}{sign}  {}", p.id, position(&scales, &p.at), word(&p.role));
        if let Some(hint) = p.hint.as_ref().map(|h| &h.en).or_else(|| fits.get(&p.id)) {
            let _ = write!(out, "  [{hint}]");
        }
        out.push('\n');
    }
    for r in state.all::<Range>().filter(|r| r.spectrum == spectrum.id) {
        let protons = r.protons.map_or_else(|| "?".into(), |n| format!("{n:.1}"));
        let _ = write!(out, "{}  integral {} to {}: {protons} H", r.id, ppm(r.from), ppm(r.to));
        if let Some(m) = &r.multiplet {
            let j = m.couplings.iter().map(|j| format!("{j:.1}")).collect::<Vec<_>>().join(", ");
            let _ = write!(out, ", {} {}", m.pattern, if j.is_empty() { String::new() } else { format!("J = {j} Hz") });
            if let Some(distance) = m.spacing {
                let _ = write!(out, "lines {distance:.1} Hz apart");
            }
            if let Some(note) = &m.note {
                let _ = write!(out, " [{}]", note.en);
            }
        }
        if r.line.is_some() {
            out.push_str(
                " [on a sloping baseline, a straight line was taken off: the number of protons is less certain]",
            );
        }
        if !r.atoms.is_empty() {
            let _ = write!(out, ", atoms {}", r.atoms.iter().map(|a| a.as_str()).collect::<Vec<_>>().join(", "));
        }
        out.push('\n');
    }
    let _ = write!(out, "{} peaks.", list.len());
    out
}

fn says(outcome: SearchOutcome) -> &'static str {
    match outcome {
        SearchOutcome::Solutions => "complete: these are all structures that satisfy the entries",
        SearchOutcome::NoSolution => "complete: no structure satisfies the entries",
        SearchOutcome::TimeLimit => "INCOMPLETE: stopped by the clock, there may be more",
        SearchOutcome::SolutionLimit => "INCOMPLETE: stopped at the largest number of solutions, there may be more",
        SearchOutcome::CombinationLimit => "INCOMPLETE: not every open alternative was searched",
        SearchOutcome::Cancelled => "INCOMPLETE: cancelled",
        SearchOutcome::Refused => "the search could not begin; what has to be said about the result gives the reason",
        SearchOutcome::NotRun => "not started",
        SearchOutcome::Failed => "failed",
    }
}

/// The outcome of a search with its best candidates.
pub fn result(state: &State, outcome: SearchOutcome, list: &CandidateList, most: usize) -> String {
    let mut out = format!("{} structures, {}.\n", list.total, says(outcome));
    if let Some(why) = &list.unranked {
        let _ = writeln!(out, "Not ranked: {}", why.en);
    }
    if let Some(usual) = list.usual_mean {
        let outside = list.usual_outside.unwrap_or(0);
        let _ = writeln!(
            out,
            "95 % of right structures of this size deviate by less than {usual:.1} ppm on average and have at most {outside} carbons outside their usual range. Staying below that confirms nothing."
        );
    }
    if !list.items.is_empty() {
        let _ = writeln!(
            out,
            "rank  key  mean deviation  largest (at)  outside  separated from the first by shifts  SMILES"
        );
    }
    let shared = |c: &Candidate| list.items.iter().filter(|other| other.key == c.key).count() > 1;
    if list.items.iter().take(most).any(shared) {
        let _ = writeln!(
            out,
            "Tautomers share an InChIKey here. Name one of them by both: the key, a space, the SMILES. Only the SMILES tells them apart."
        );
    }
    for c in list.items.iter().take(most) {
        let at = c.largest_at.as_ref().and_then(|id| state.get::<Atom>(id)).map_or("?", |a| a.label.as_str());
        let number = |x: Option<f64>| x.map_or_else(|| "-".into(), |x| format!("{x:.1}"));
        let _ = writeln!(
            out,
            "{}  {}  {}  {} ({at})  {}/{}  {}  {}",
            c.rank,
            c.key,
            number(c.mean),
            number(c.largest),
            c.outside,
            c.compared,
            if c.rank <= 1 {
                "-"
            } else if c.tied {
                "NO"
            } else {
                "yes"
            },
            c.smiles
        );
    }
    out
}

/// One candidate atom by atom.
pub fn candidate(state: &State, c: &Candidate) -> String {
    let name = |i: u32| {
        let atom = c.atoms.get(i as usize);
        let known = atom.and_then(|a| a.id.as_ref()).and_then(|id| state.get::<Atom>(id));
        known.map_or_else(|| format!("#{}", i + 1), |a| a.label.clone())
    };
    let mut out = format!("Candidate {} {}\nBonds: ", c.key, c.smiles);
    let bonds: Vec<String> = c
        .bonds
        .iter()
        .map(|b| {
            format!(
                "{}{}{}",
                name(b.a),
                if b.aromatic { ":" } else { ["-", "-", "=", "#"][usize::from(b.order.min(3))] },
                name(b.b)
            )
        })
        .collect();
    let _ = writeln!(out, "{}", bonds.join(" "));
    let _ = writeln!(out, "atom  measured  predicted  difference");
    for (i, a) in (0u32..).zip(&c.atoms) {
        let (Some(seen), Some(expected), Some(off)) = (a.observed, a.predicted, a.deviation) else { continue };
        let mark = if a.outside { "  OUTSIDE the usual range" } else { "" };
        let unknown = if a.uncertain { "  no similar surroundings known" } else { "" };
        let _ = writeln!(out, "{}  {seen:.1}  {expected:.1}  {off:+.1}{mark}{unknown}", name(i));
    }
    out
}

/// What separates candidates, correlation by correlation.
pub fn compared(candidates: &[&Candidate], compared: &Compared) -> String {
    let mut out = String::new();
    for (i, c) in candidates.iter().enumerate() {
        let mean = c.mean.map(|m| format!(", mean deviation {m:.2} ppm")).unwrap_or_default();
        let _ = writeln!(out, "{}: {}{mean}", i + 1, c.smiles);
    }
    if compared.links.is_empty() {
        out.push_str("No correlation of the project, used or held, spans a different number of bonds in them.\n");
        return out;
    }
    out.push_str("Bonds spanned in 1 / 2 / ...; ! marks one out of reach:\n");
    for row in &compared.links {
        let cells: Vec<String> = row
            .cells
            .iter()
            .map(|c| {
                let bonds = c.bonds.map_or_else(|| "no proton".to_owned(), |b| b.to_string());
                match (c.within, c.otherwise) {
                    (true, _) => bonds,
                    (false, Some(b)) => format!("{bonds}! ({b} with another assignment)"),
                    (false, None) => format!("{bonds}!"),
                }
            })
            .collect();
        let status = if row.status == LinkStatus::Used { "used" } else { "held" };
        let weight = if row.separates { "SEPARATES " } else { "" };
        let _ = writeln!(out, "{weight}{} {} ({status}): {}", row.id, row.text, cells.join(" / "));
    }
    let _ = writeln!(out, "{} more correlations are alike in all of them.", compared.alike);
    out
}

/// What all candidates share and what would divide them.
pub fn shared(state: &State, shared: Option<&Shared>) -> String {
    let Some(s) = shared else {
        return "There are fewer than two candidates that know which atom is which signal.".into();
    };
    let label = |id: &Id| state.get::<Atom>(id).map_or_else(|| id.to_string(), |a| format!("{id} {}", a.label));
    let found = if s.complete { "" } else { " found so far; there may be more" };
    let mut out = format!("{} candidates{found}. {} bonds are in all of them.\n", s.candidates, s.settled);
    let rings: Vec<String> = s.rings.iter().map(|r| format!("{}: {}", r.size, r.candidates)).collect();
    let _ = writeln!(out, "Candidates with a ring of this size: {}", rings.join(", "));
    let open: Vec<String> = s.open.iter().map(|o| format!("{} ({})", label(&o.id), o.surroundings)).collect();
    let _ = writeln!(out, "Atoms with open neighbours (number of possibilities): {}", open.join(", "));
    out.push_str("Correlations that would divide them, best first:\n");
    for n in &s.next {
        let kind = if n.kind == LinkKind::Cosy { "COSY" } else { "HMBC" };
        let _ = write!(out, "{kind} H on {} - {}: {} drop out if it is there", label(&n.b), label(&n.a), n.against);
        if n.depends > 0 {
            let _ = write!(out, ", {} allow it in some assignments", n.depends);
        }
        if !n.held.is_empty() {
            let held: Vec<&str> = n.held.iter().map(Id::as_str).collect();
            let _ = write!(out, "; already measured but held: {}", held.join(", "));
        }
        out.push('\n');
    }
    out
}

/// The result with none, one and two long correlations.
pub fn stability(all: &Stability) -> String {
    if let Some(why) = &all.refused {
        return why.en.clone();
    }
    let mut out = String::new();
    for o in &all.own {
        let _ = writeln!(
            out,
            "{} {} keeps to {} to {} bonds, as entered, and is not among the long ones.",
            o.id, o.text.en, o.reach[0], o.reach[1]
        );
    }
    for s in &all.stages {
        let _ = write!(out, "{} long correlation(s) allowed: ", s.allowed);
        let Some(outcome) = s.outcome else {
            let _ = writeln!(out, "not searched yet");
            continue;
        };
        let least = if s.complete { "" } else { "at least " };
        let _ = write!(out, "{least}{} structures, {}", s.structures, says(outcome));
        if let Some(first) = &s.first {
            let mean = first.mean.map(|m| format!(", mean deviation {m:.2} ppm")).unwrap_or_default();
            let _ = write!(out, "; first: {}{mean}", first.smiles);
        }
        match (s.stays, s.place) {
            (Some(true), _) => out.push_str("; the first candidate stays first"),
            (Some(false), Some(n)) => {
                let _ = write!(out, "; ANOTHER candidate is first, the present first one is on place {n}");
            }
            (Some(false), None) => out.push_str("; ANOTHER candidate is first"),
            (None, _) => {}
        }
        if s.allowed > 0 && !s.long.is_empty() {
            let names: Vec<String> = s.long.iter().map(|l| format!("{} {}", l.id, l.text.en)).collect();
            let _ = write!(out, "; it needs these to be long: {}", names.join(", "));
        }
        out.push('\n');
    }
    out
}

/// The searches one after another, newest last.
pub fn rounds(list: &[Round]) -> String {
    if list.is_empty() {
        return "No search was started yet.".into();
    }
    let mut out = String::new();
    for r in list {
        let long = match r.long_range {
            0 => String::new(),
            n => format!(", {n} long-range coupling(s) allowed"),
        };
        let now = if r.current { ", same entries as now" } else { "" };
        let _ = writeln!(
            out,
            "{} (after step {}): {} structures, {}{long}{now}",
            r.run,
            r.step,
            r.structures,
            says(r.outcome)
        );
        for c in &r.changes {
            let how = match c.how {
                ShiftKind::Added => "+",
                ShiftKind::Removed => "-",
                ShiftKind::Changed => "~",
            };
            let _ = writeln!(out, "  {how} {}", c.text.en);
        }
        if let (Some(gone), Some(new)) = (r.gone, r.new) {
            let first = match r.first_stays {
                Some(true) => "; the first candidate is the same",
                Some(false) => "; another candidate is first",
                None => "",
            };
            let _ = writeln!(out, "  effect: {gone} structures dropped out, {new} are new{first}");
        }
    }
    out
}

/// What came of testing a structure.
pub fn idea(state: &State, idea: &Idea) -> String {
    let s = &idea.structure;
    let mut out = match idea.verdict {
        IdeaVerdict::Among if s.rank > 0 => {
            format!("It satisfies all entries and stands on place {} of {} candidates.\n", s.rank, idea.total)
        }
        IdeaVerdict::Among => format!("It satisfies all entries and is one of {} candidates.\n", idea.total),
        IdeaVerdict::Fits => {
            "It satisfies all entries. There is no complete list of candidates to look it up in.\n".into()
        }
        IdeaVerdict::Excluded => "The entries exclude it.\n".into(),
        IdeaVerdict::OtherAtoms => "It is made of other atoms than the entries say.\n".into(),
        IdeaVerdict::Unknown => "The time was not enough to try every assignment of its atoms.\n".into(),
    };
    for difference in &idea.differences {
        out.push_str(&format!("- {}\n", difference.en));
    }
    for (i, group) in idea.against.iter().enumerate() {
        out.push_str(if i == 0 {
            "In the assignment that fits best it violates:\n"
        } else {
            "Or, assigned in another way:\n"
        });
        for a in group {
            let id = a.id.as_ref().map_or("", |i| i.as_str());
            let how = match (a.bonds, a.reach) {
                (Some(n), Some([from, to])) => format!(": spans {n} bonds, allowed are {from} to {to}"),
                (None, Some(_)) => ": no atom there carries the proton".into(),
                _ => String::new(),
            };
            out.push_str(&format!("- {id} {}{how}\n", a.text.en));
        }
    }
    if idea.verdict == IdeaVerdict::Excluded && !idea.complete {
        out.push_str(&format!(
            "At least {} entries stand against it; the list above may not be the shortest.\n",
            idea.at_least
        ));
    }
    if let Some(mean) = s.mean {
        let usual = idea
            .usual_mean
            .map_or_else(String::new, |u| format!(" (right structures of this size usually below {u:.1})"));
        let first = idea.first_mean.map_or_else(String::new, |f| format!("; the first candidate has {f:.1}"));
        out.push_str(&format!("Mean deviation from the 13C shifts {mean:.1} ppm{usual}{first}.\n"));
        for a in s.atoms.iter().filter(|a| a.outside) {
            let label = a.id.as_ref().and_then(|id| state.get::<Atom>(id)).map_or("?", |a| a.label.as_str());
            if let (Some(seen), Some(expected)) = (a.observed, a.predicted) {
                out.push_str(&format!("- {label}: measured {seen:.1}, predicted {expected:.1}\n"));
            }
        }
    }
    out
}

pub fn checks(list: &[Check]) -> String {
    let mut out = String::from("What has to be said about this result:\n");
    for c in list {
        let refs = c.refs.iter().map(|r| r.as_str()).collect::<Vec<_>>().join(", ");
        let _ = write!(out, "- {} ({}): {}", word(&c.weight).to_uppercase(), word(&c.kind), c.text.en);
        if let Some(next) = &c.next {
            let _ = write!(out, " {}", next.en);
        }
        if !refs.is_empty() {
            let _ = write!(out, " [{refs}]");
        }
        out.push('\n');
    }
    out
}

/// Steps of the record, oldest first.
pub fn steps<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> String {
    let mut out = String::new();
    for e in entries {
        let who = match &e.actor {
            Actor::Human => "user",
            Actor::Ai { .. } => "ai",
            Actor::App => "app",
        };
        let text = words::step(e);
        let _ = write!(out, "{} {who}: {text}", e.step);
        if let Some(why) = &e.why {
            let _ = write!(out, " Reason: {why}");
        }
        if !e.changes.is_empty() {
            let mut ids: Vec<&str> = e.changes.iter().take(12).map(|c| c.id.as_str()).collect();
            if e.changes.len() > 12 {
                ids.push("...");
            }
            let _ = write!(out, " [{}]", ids.join(", "));
        }
        out.push('\n');
    }
    out
}
