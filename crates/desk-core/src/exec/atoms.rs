//! Atoms of the molecule.

use super::{Context, Done, Refusal, Result, bonds, find, labels, remove_with_dependants};
use crate::model::{Atom, Choice, Hybrid, Id, Kind, Link, Peak};
use crate::state::Transaction;
use crate::text;
use crate::text::{Text, ppm};
use case_engine::formula;

/// LSD takes atom numbers up to 99 (the manual says 100).
const MOST_ATOMS: usize = 99;

fn basis(cx: &Context<'_>) -> Text {
    Text::same(cx.why.trim())
}

fn sorted<T: Copy + Ord>(values: &[T]) -> Vec<T> {
    let mut values = values.to_vec();
    values.sort_unstable();
    values.dedup();
    values
}

fn check_hydrogens(element: &str, hydrogens: &[u8]) -> Result<()> {
    let most = match element {
        "C" | "Si" => 4,
        "N" | "P" | "B" => 3,
        "O" | "S" => 2,
        _ => 1,
    };
    if hydrogens.is_empty() {
        return Err(Refusal::invalid(text!(
            "At least one number of hydrogens is needed.",
            "Mindestens eine Wasserstoffzahl muss angegeben sein."
        )));
    }
    if let Some(h) = hydrogens.iter().find(|h| **h > most) {
        return Err(Refusal::invalid(text!(
            "{} cannot carry {} ⟨hydrogen|hydrogens⟩.", "Zu viel für {}: {} ⟨Wasserstoff|Wasserstoffe⟩."; element, h
        )));
    }
    Ok(())
}

fn check_shift(shift: f64) -> Result<()> {
    if shift.is_finite() && shift.abs() < 2000.0 {
        Ok(())
    } else {
        Err(Refusal::invalid(text!("This is not a usable shift.", "Das ist keine brauchbare Verschiebung.")))
    }
}

/// `C7`: the element and the next free number for it.
pub fn next_label(tx: &Transaction<'_>, element: &str) -> String {
    let highest = tx
        .all::<Atom>()
        .into_iter()
        .filter(|a| a.element == element)
        .filter_map(|a| a.label.strip_prefix(element)?.trim_end_matches('\'').parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{element}{}", highest + 1)
}

#[allow(clippy::too_many_arguments)]
pub fn add(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    element: &str,
    shift: Option<f64>,
    hydrogens: &[u8],
    hybrid: &[Hybrid],
    proton_shifts: &[f64],
    peak: &Option<Id>,
) -> Result {
    if element == "H" || !formula::is_known_element(element) {
        return Err(Refusal::invalid(text!(
            "“{}” cannot be added as an atom.", "„{}“ lässt sich nicht als Atom hinzufügen."; element
        )));
    }
    if tx.all::<Atom>().len() >= MOST_ATOMS {
        return Err(Refusal::invalid(text!(
            "LSD handles at most {} atoms.", "LSD verarbeitet höchstens {} Atome."; MOST_ATOMS
        )));
    }
    check_hydrogens(element, hydrogens)?;
    if hybrid.is_empty() {
        return Err(Refusal::invalid(text!(
            "At least one hybridisation is needed.",
            "Mindestens eine Hybridisierung muss angegeben sein."
        )));
    }
    if let Some(id) = peak {
        find::<Peak>(tx, id)?;
    }
    for s in shift.iter().chain(proton_shifts) {
        check_shift(*s)?;
    }
    let origin = cx.origin();
    let atom = Atom {
        id: tx.new_id(Kind::Atom),
        element: element.to_owned(),
        label: next_label(tx, element),
        shift,
        peak: peak.clone(),
        proton_shifts: proton_shifts.to_vec(),
        hydrogens: Choice { allowed: sorted(hydrogens), basis: basis(cx), origin: origin.clone() },
        hybrid: Choice { allowed: sorted(hybrid), basis: basis(cx), origin: origin.clone() },
        charge: 0,
        valence: None,
        equivalent: None,
        named: false,
        origin,
    };
    let id = atom.id.clone();
    let text = text!("Added {}", "{} hinzugefügt"; describe(&atom).en);
    tx.put(atom);
    Ok(Done::with(text, vec![id]))
}

/// `C7 (128.4 ppm, CH, sp2)`; the same in both languages.
pub fn describe(atom: &Atom) -> Text {
    let mut parts = Vec::new();
    if let Some(shift) = atom.shift {
        parts.push(format!("{} ppm", ppm(shift)));
    }
    parts.push(hydrogens_name(&atom.element, &atom.hydrogens.allowed));
    parts.push(atom.hybrid.allowed.iter().map(|h| hybrid_name(*h)).collect::<Vec<_>>().join("/"));
    let line = format!("{} ({})", atom.label, parts.join(", "));
    Text::new(line.clone(), line)
}

pub fn hydrogens_name(element: &str, hydrogens: &[u8]) -> String {
    hydrogens
        .iter()
        .map(|h| match h {
            0 => element.to_owned(),
            1 => format!("{element}H"),
            n => format!("{element}H{n}"),
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub fn hybrid_name(h: Hybrid) -> &'static str {
    match h {
        Hybrid::Sp => "sp",
        Hybrid::Sp2 => "sp2",
        Hybrid::Sp3 => "sp3",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn set(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    id: &Id,
    shift: Option<f64>,
    hydrogens: &Option<Vec<u8>>,
    hybrid: &Option<Vec<Hybrid>>,
    charge: Option<i8>,
    valence: &Option<Vec<u8>>,
    proton_shifts: &Option<Vec<f64>>,
) -> Result {
    let first = find::<Atom>(tx, id)?;
    let mut said: Vec<Text> = Vec::new();
    // Equivalent atoms share everything measured, so a change applies to all of them.
    let group: Vec<Atom> = match &first.equivalent {
        Some(name) => tx.all::<Atom>().into_iter().filter(|a| a.equivalent.as_ref() == Some(name)).cloned().collect(),
        None => vec![first.clone()],
    };
    for mut atom in group {
        said.clear();
        if let Some(shift) = shift {
            check_shift(shift)?;
            atom.shift = Some(shift);
            said.push(Text::same(format!("{} ppm", ppm(shift))));
        }
        if let Some(list) = hydrogens {
            check_hydrogens(&atom.element, list)?;
            atom.hydrogens = Choice { allowed: sorted(list), basis: basis(cx), origin: cx.origin() };
            said.push(Text::same(hydrogens_name(&atom.element, &atom.hydrogens.allowed)));
            if atom.hydrogens.allowed == [0] {
                atom.proton_shifts.clear();
            }
        }
        if let Some(list) = hybrid {
            if list.is_empty() {
                return Err(Refusal::invalid(text!(
                    "At least one hybridisation is needed.",
                    "Mindestens eine Hybridisierung muss angegeben sein."
                )));
            }
            atom.hybrid = Choice { allowed: sorted(list), basis: basis(cx), origin: cx.origin() };
            said.push(Text::same(atom.hybrid.allowed.iter().map(|h| hybrid_name(*h)).collect::<Vec<_>>().join("/")));
        }
        if let Some(charge) = charge {
            if !(-1..=2).contains(&charge) {
                return Err(Refusal::invalid(text!(
                    "LSD handles charges from -1 to +2.",
                    "LSD verarbeitet Ladungen von -1 bis +2."
                )));
            }
            atom.charge = charge;
            said.push(if charge == 0 {
                text!("no charge", "keine Ladung")
            } else {
                text!("charge {}", "Ladung {}"; format!("{charge:+}"))
            });
        }
        if let Some(list) = valence {
            bonds::set(&mut atom, cx, list, hybrid.is_some())?;
            let list = bonds::named(list);
            said.push(Text::new(format!("{} bonds", list.en), format!("{} Bindungen", list.de)));
        }
        bonds::check(&atom)?;
        if let Some(list) = proton_shifts {
            for s in list {
                check_shift(*s)?;
            }
            atom.proton_shifts.clone_from(list);
            said.push(Text::same(format!("H {}", list.iter().map(|s| ppm(*s)).collect::<Vec<_>>().join(", "))));
        }
        atom.origin = cx.origin();
        tx.put(atom);
    }
    let list = |side: fn(&Text) -> &String| said.iter().map(|t| side(t).as_str()).collect::<Vec<_>>().join(", ");
    Ok(Done::new(Text::new(
        format!("Set {} to {}", first.label, list(|t| &t.en)),
        format!("{} gesetzt: {}", first.label, list(|t| &t.de)),
    )))
}

/// True for an atom about which nothing is known but its element: it could be the equivalent of `picked`.
fn is_blank(tx: &Transaction<'_>, atom: &Atom, picked: &Atom) -> bool {
    atom.id != picked.id
        && atom.element == picked.element
        && (atom.shift, &atom.peak, &atom.equivalent) == (None, &None, &None)
        && atom.proton_shifts.is_empty()
        && !atom.named
        && ![&atom.origin, &atom.hydrogens.origin, &atom.hybrid.origin].iter().any(|o| o.is_decision())
        && picked.hydrogens.allowed.iter().all(|h| atom.hydrogens.allowed.contains(h))
        && picked.hybrid.allowed.iter().all(|h| atom.hybrid.allowed.contains(h))
        && !super::is_mentioned(tx, &atom.id)
}

/// True for an atom that has been given the same line and can be the same kind of atom.
fn has_same_line(atom: &Atom, picked: &Atom) -> bool {
    let may_be = |a: &Atom, b: &Atom| {
        b.hydrogens.allowed.iter().all(|h| a.hydrogens.allowed.contains(h))
            && b.hybrid.allowed.iter().all(|h| a.hybrid.allowed.contains(h))
    };
    // Without a line the shifts as they were typed.
    let together = match (&atom.peak, &picked.peak) {
        (None, None) => picked.shift.is_some() && atom.shift == picked.shift,
        (a, b) => a == b,
    };
    atom.id != picked.id
        && atom.element == picked.element
        && atom.equivalent.is_none()
        && together
        && (may_be(atom, picked) || may_be(picked, atom))
}

/// `C7'`, `C7''`: the next one nobody has.
fn free_name(tx: &Transaction<'_>, group: &[Atom], name: &str, from: usize) -> String {
    let taken =
        |label: &String| tx.all::<Atom>().iter().any(|a| a.label == *label) || group.iter().any(|a| a.label == *label);
    (from..).map(|n| format!("{name}{}", "'".repeat(n))).find(|l| !taken(l)).unwrap_or_default()
}

/// Leaves atoms without a shift. The signal stays in the spectrum and belongs to no atom then.
pub fn clear_shift(tx: &mut Transaction<'_>, cx: &Context<'_>, ids: &[Id]) -> Result {
    let mut names = Vec::new();
    for id in ids {
        let picked = find::<Atom>(tx, id)?;
        let same = |a: &Atom| a.id == picked.id || (picked.equivalent.is_some() && a.equivalent == picked.equivalent);
        for mut atom in tx.all::<Atom>().into_iter().filter(|a| same(a)).cloned().collect::<Vec<_>>() {
            if atom.shift.is_none() && atom.peak.is_none() {
                continue;
            }
            names.push(atom.label.clone());
            (atom.shift, atom.peak) = (None, None);
            atom.origin = cx.origin();
            tx.put(atom);
        }
    }
    if names.is_empty() {
        return Err(Refusal::invalid(text!(
            "There is no shift to remove.",
            "Es gibt keine Verschiebung zu entfernen."
        )));
    }
    let names = super::list(&names);
    Ok(Done::new(Text::new(
        format!("Took the shift from {}", names.en),
        format!("Verschiebung entfernt: {}", names.de),
    )))
}

pub fn set_equivalents(tx: &mut Transaction<'_>, cx: &Context<'_>, id: &Id, count: u8) -> Result {
    let picked = find::<Atom>(tx, id)?;
    if !(1..=12).contains(&count) {
        return Err(Refusal::invalid(text!(
            "Between 1 and 12 equivalent atoms are possible.",
            "Möglich sind 1 bis 12 gleichwertige Atome."
        )));
    }
    let name = picked.equivalent.clone().unwrap_or_else(|| picked.label.trim_end_matches('\'').to_owned());
    let mut group: Vec<Atom> = tx
        .all::<Atom>()
        .into_iter()
        .filter(|a| a.id == picked.id || a.equivalent.as_deref() == Some(name.as_str()))
        .cloned()
        .collect();
    let want = usize::from(count);
    // Two atoms on one line are what was meant, with the names they have.
    let same: Vec<Atom> = tx.all::<Atom>().into_iter().filter(|a| has_same_line(a, &picked)).cloned().collect();
    let mut joined = Vec::new();
    for other in same.into_iter().take(want.saturating_sub(group.len())) {
        joined.push(other.label.clone());
        group.push(Atom {
            id: other.id,
            label: other.label,
            named: other.named,
            origin: cx.origin(),
            ..picked.clone()
        });
    }
    // An atom of the formula without a signal of its own is most likely one of these; a copy would be one atom too many.
    let blank: Vec<Atom> = tx.all::<Atom>().into_iter().filter(|a| is_blank(tx, a, &picked)).cloned().collect();
    let mut taken = Vec::new();
    for spare in blank.into_iter().take(want.saturating_sub(group.len())) {
        let label = free_name(tx, &group, &name, 1);
        taken.push(spare.label);
        group.push(Atom { id: spare.id, label, named: false, origin: cx.origin(), ..picked.clone() });
    }
    // The atom somebody chose stays when some have to go.
    group.sort_by_key(|a| a.id != picked.id);
    let have = group.len();
    let mut created = Vec::new();
    if want > have {
        if tx.all::<Atom>().len() + want - have > MOST_ATOMS {
            return Err(Refusal::invalid(text!(
                "LSD handles at most {} atoms.", "LSD verarbeitet höchstens {} Atome."; MOST_ATOMS
            )));
        }
        for n in have..want {
            let mut copy = picked.clone();
            copy.id = tx.new_id(Kind::Atom);
            copy.label = free_name(tx, &group, &name, n);
            copy.named = false;
            copy.origin = cx.origin();
            created.push(copy.id.clone());
            group.push(copy);
        }
    }
    let surplus: Vec<Id> = group.iter().skip(want).map(|a| a.id.clone()).collect();
    group.truncate(want);
    // Links of one of them belong to "one of these": the spectra cannot tell equivalent atoms apart.
    let members: Vec<Id> = group.iter().map(|a| a.id.clone()).collect();
    for mut link in tx.all::<Link>().into_iter().cloned().collect::<Vec<_>>() {
        let mut touched = false;
        for side in [&mut link.a, &mut link.b] {
            if side.iter().any(|i| members.contains(i) || surplus.contains(i)) {
                side.retain(|i| !surplus.contains(i));
                for member in &members {
                    if !side.contains(member) {
                        side.push(member.clone());
                    }
                }
                side.sort();
                touched = true;
            }
        }
        if touched {
            tx.put(link);
        }
    }
    for mut atom in group {
        atom.equivalent = (want > 1).then(|| name.clone());
        tx.put(atom);
    }
    if !surplus.is_empty() {
        let base = tx.base();
        remove_with_dependants(tx, base, &surplus);
    }
    let mut text =
        text!("{} stands for {} ⟨atom|equivalent atoms⟩", "{} steht für {} ⟨Atom|gleichwertige Atome⟩"; name, count);
    if !joined.is_empty() {
        let names = super::list(&joined);
        text.en.push_str(&format!("; {} with the same line is meant", names.en));
        text.de.push_str(&format!("; {} mit derselben Linie ist gemeint", names.de));
    }
    if !taken.is_empty() {
        let names = super::list(&taken);
        text.en.push_str(&format!("; {} without a signal of its own became part of them", names.en));
        text.de.push_str(&format!("; {} ohne eigenes Signal gehört jetzt dazu", names.de));
    }
    Ok(Done::with(text, created))
}

/// Order of the atoms in lists and engine files: carbons by falling shift, then the other elements.
pub fn in_order(atoms: Vec<&Atom>) -> Vec<&Atom> {
    let mut atoms = atoms;
    let rank = |a: &Atom| (a.element != "C", if a.element == "C" { String::new() } else { a.element.clone() });
    atoms.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.shift.unwrap_or(f64::MIN).total_cmp(&a.shift.unwrap_or(f64::MIN)))
            .then_with(|| a.id.cmp(&b.id))
    });
    atoms
}

/// Longest name of an atom: `C-12a\''` and the like.
const LONGEST_NAME: usize = 12;

pub fn name(tx: &mut Transaction<'_>, id: &Id, label: &str) -> Result {
    let mut atom = find::<Atom>(tx, id)?;
    let label = label.trim();
    if label.is_empty() || label.chars().count() > LONGEST_NAME || label.chars().any(char::is_control) {
        return Err(Refusal::invalid(text!(
            "A name has 1 to {} characters.", "Ein Name hat 1 bis {} Zeichen."; LONGEST_NAME
        )));
    }
    if tx.all::<Atom>().iter().any(|a| a.id != *id && a.label == label) {
        return Err(Refusal::invalid(text!(
            "Another atom is already called {}.", "So heißt schon ein anderes Atom: {}."; label
        )));
    }
    let before = std::mem::replace(&mut atom.label, label.to_owned());
    atom.named = true;
    tx.put(atom);
    Ok(Done::new(text!("Renamed {} to {}", "{} heißt jetzt {}"; before, label)))
}

pub fn renumber(tx: &mut Transaction<'_>) -> Result {
    let atoms: Vec<Atom> = in_order(tx.all::<Atom>()).into_iter().cloned().collect();
    let mut next: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    let mut groups: std::collections::BTreeMap<String, (String, usize)> = std::collections::BTreeMap::new();
    let taken: std::collections::BTreeSet<String> = atoms.iter().filter(|a| a.named).map(|a| a.label.clone()).collect();
    for mut atom in atoms {
        if atom.named {
            continue;
        }
        let fresh = |next: &mut std::collections::BTreeMap<String, u32>, element: &str| {
            let n = next.entry(element.to_owned()).or_default();
            loop {
                *n += 1;
                let name = format!("{element}{n}");
                if !taken.contains(&name) {
                    return name;
                }
            }
        };
        if let Some(old) = &atom.equivalent {
            let group = groups.entry(old.clone()).or_insert_with(|| (fresh(&mut next, &atom.element), 0));
            atom.label = format!("{}{}", group.0, "'".repeat(group.1));
            group.1 += 1;
            atom.equivalent = Some(group.0.clone());
        } else {
            atom.label = fresh(&mut next, &atom.element);
        }
        tx.put(atom);
    }
    Ok(Done::new(text!("Numbered the atoms anew", "Atome neu nummeriert")))
}

pub fn remove(tx: &mut Transaction<'_>, ids: &[Id]) -> Result {
    for id in ids {
        find::<Atom>(tx, id)?;
    }
    let names = labels(tx, ids);
    let base = tx.base();
    let others = remove_with_dependants(tx, base, ids).saturating_sub(ids.len());
    let mut text = Text::new(format!("Removed {}", names.en), format!("{} entfernt", names.de));
    if others > 0 {
        let en = super::counted(others, "correlation or rule", "correlations or rules");
        let de = super::counted(
            others,
            "davon abhängige Korrelation oder Regel",
            "davon abhängige Korrelationen oder Regeln",
        );
        text.en.push_str(&format!(" and {en} that depended on it"));
        text.de.push_str(&format!(", dazu {de}"));
    }
    Ok(Done::new(text))
}
