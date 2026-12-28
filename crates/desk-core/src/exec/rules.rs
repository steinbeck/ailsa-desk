//! Bonds, neighbour rules and fragments.

use super::{Context, Done, Refusal, Result, find};
use crate::model::{
    Atom, AtomSet, Bond, Count, Fragment, FragmentAtom, FragmentBond, FragmentUse, Id, Kind, NeighbourRule,
};
use crate::state::Transaction;
use crate::text;
use crate::text::Text;

pub fn bond_add(tx: &mut Transaction<'_>, cx: &Context<'_>, a: &Id, b: &Id) -> Result {
    let (first, second) = (find::<Atom>(tx, a)?, find::<Atom>(tx, b)?);
    if a == b {
        return Err(Refusal::invalid(text!(
            "An atom cannot be bonded to itself.",
            "Ein Atom kann nicht an sich selbst gebunden sein."
        )));
    }
    let known = tx.all::<Bond>().into_iter().any(|x| (&x.a == a && &x.b == b) || (&x.a == b && &x.b == a));
    if known {
        return Err(Refusal::invalid(text!(
            "{} and {} are already bonded.", "{} und {} sind schon verbunden."; first.label, second.label
        )));
    }
    let id = tx.new_id(Kind::Bond);
    tx.put(Bond { id: id.clone(), a: a.clone(), b: b.clone(), basis: Text::same(cx.why.trim()), origin: cx.origin() });
    Ok(Done::with(text!("Bonded {} to {}", "{} mit {} verbunden"; first.label, second.label), vec![id]))
}

fn named(ids: &[Id], label: &dyn Fn(&Id) -> String) -> Text {
    super::list(&ids.iter().map(label).collect::<Vec<_>>())
}

/// A rule as a sentence without a full stop: `C7 has exactly one CH3 neighbour`.
pub fn rule_sentence(rule: &NeighbourRule, label: &dyn Fn(&Id) -> String) -> Text {
    let who = named(&rule.atoms, label);
    let (has, hat) = if rule.atoms.len() == 1 { ("has", "hat") } else { ("each have", "haben jeweils") };
    let none = rule.n == 0 && rule.count != Count::AtLeast;
    let (how, wie) = match rule.count {
        _ if none => ("", ""),
        Count::Exactly => ("exactly ", "genau "),
        Count::AtLeast => ("at least ", "mindestens "),
        Count::AtMost => ("at most ", "höchstens "),
    };
    let (many, viele) = match rule.n {
        0 if none => ("no".to_owned(), "keinen".to_owned()),
        1 => ("one".to_owned(), "einen".to_owned()),
        n => (n.to_string(), n.to_string()),
    };
    let kind = match &rule.of {
        AtomSet::Atoms { .. } => String::new(),
        AtomSet::Element { symbol } => symbol.clone(),
        AtomSet::Hybrid { value } => super::atoms::hybrid_name(*value).to_owned(),
        AtomSet::CarbonWithHydrogens { count: 0 } => "Cq".into(),
        AtomSet::CarbonWithHydrogens { count } => super::atoms::hydrogens_name("C", &[*count]),
    };
    let s = if rule.n == 1 { "" } else { "s" };
    let (en, de) = match &rule.of {
        AtomSet::Atoms { ids } => {
            let among = named(ids, label);
            (format!("neighbour{s} among {}", among.en), format!("Nachbarn unter {}", among.de))
        }
        _ => (format!("{kind} neighbour{s}"), format!("{kind}-Nachbarn")),
    };
    Text::new(format!("{} {has} {how}{many} {en}", who.en), format!("{} {hat} {wie}{viele} {de}", who.de))
}

pub fn rule_add(tx: &mut Transaction<'_>, cx: &Context<'_>, atoms: &[Id], count: Count, n: u8, of: &AtomSet) -> Result {
    if atoms.is_empty() {
        return Err(Refusal::invalid(text!("The rule names no atom.", "Die Regel nennt kein Atom.")));
    }
    for id in atoms {
        find::<Atom>(tx, id)?;
    }
    match of {
        AtomSet::Atoms { ids } => {
            if ids.is_empty() {
                return Err(Refusal::invalid(text!(
                    "The rule names no neighbour.",
                    "Die Regel nennt keinen Nachbarn."
                )));
            }
            for id in ids {
                find::<Atom>(tx, id)?;
            }
        }
        AtomSet::Element { symbol } => {
            if !tx.all::<Atom>().iter().any(|a| &a.element == symbol) {
                return Err(Refusal::invalid(text!(
                    "There is no {} atom in the list.", "In der Atomliste gibt es kein {}."; symbol
                )));
            }
        }
        AtomSet::Hybrid { .. } | AtomSet::CarbonWithHydrogens { .. } => {}
    }
    if n > 4 {
        return Err(Refusal::invalid(text!(
            "More than 4 neighbours are not possible.",
            "Mehr als 4 Nachbarn sind nicht möglich."
        )));
    }
    let id = tx.new_id(Kind::Rule);
    let rule = NeighbourRule {
        id: id.clone(),
        atoms: atoms.to_vec(),
        count,
        n,
        of: of.clone(),
        basis: Text::same(cx.why.trim()),
        origin: cx.origin(),
    };
    let said = rule_sentence(&rule, &|id| tx.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone()));
    tx.put(rule);
    Ok(Done::with(Text::new(format!("Rule: {}", said.en), format!("Regel: {}", said.de)), vec![id]))
}

fn check_fragment(tx: &Transaction<'_>, atoms: &[FragmentAtom], bonds: &[FragmentBond]) -> Result<()> {
    if atoms.is_empty() || atoms.len() > 60 || bonds.len() > 60 {
        return Err(Refusal::invalid(text!(
            "A fragment has 1 to 60 atoms and at most 60 bonds.",
            "Ein Fragment hat 1 bis 60 Atome und höchstens 60 Bindungen."
        )));
    }
    for (i, atom) in atoms.iter().enumerate() {
        if let Some(id) = atom.is.as_ref().filter(|_| atoms[..i].iter().any(|a| a.is == atom.is)) {
            let label = &find::<Atom>(tx, id)?.label;
            return Err(Refusal::invalid(text!(
                "{} cannot be two atoms of the fragment.", "{} kann nicht zwei Atome des Fragments sein."; label
            )));
        }
        if atom.element != "*" && (atom.element == "H" || !case_engine::formula::is_known_element(&atom.element)) {
            return Err(Refusal::invalid(text!(
                "“{}” is not possible in a fragment.", "„{}“ ist in einem Fragment nicht möglich."; atom.element
            )));
        }
        if let Some(id) = &atom.is {
            let known = find::<Atom>(tx, id)?;
            if atom.element != "*" && known.element != atom.element {
                return Err(Refusal::invalid(text!(
                    "{} is not a {}.", "{} ist kein {}."; known.label, atom.element
                )));
            }
        }
    }
    let count = atoms.len();
    let mut seen = Vec::new();
    for bond in bonds {
        let (a, b) = (bond.a as usize, bond.b as usize);
        let pair = (a.min(b), a.max(b));
        if a == b || a >= count || b >= count || bond.order > 4 || seen.contains(&pair) {
            return Err(Refusal::invalid(text!(
                "The bonds of the fragment do not fit its atoms.",
                "Die Bindungen des Fragments passen nicht zu seinen Atomen."
            )));
        }
        seen.push(pair);
    }
    // No engine places more than four neighbours, and a carbon has no room for more than four bonds.
    for (i, atom) in atoms.iter().enumerate() {
        let own = bonds.iter().filter(|b| b.a as usize == i || b.b as usize == i);
        let (neighbours, orders) =
            own.fold((0, 0), |(n, sum), b| (n + 1, sum + if b.order == 4 { 1 } else { b.order.max(1) }));
        if neighbours > 4 || (atom.element == "C" && orders > 4) {
            return Err(Refusal::invalid(text!(
                "Atom {} ({}) of the fragment has too many bonds.",
                "Atom {} ({}) des Fragments hat zu viele Bindungen."; i + 1, atom.element
            )));
        }
    }
    let mut reached = vec![0usize];
    let mut next = 0;
    while let Some(&at) = reached.get(next) {
        next += 1;
        for (a, b) in &seen {
            for (from, to) in [(*a, *b), (*b, *a)] {
                if from == at && !reached.contains(&to) {
                    reached.push(to);
                }
            }
        }
    }
    if reached.len() != count {
        return Err(Refusal::invalid(text!(
            "The fragment consists of separate pieces; add them one by one.",
            "Das Fragment besteht aus getrennten Teilen; bitte einzeln hinzufügen."
        )));
    }
    Ok(())
}

fn mode_name(mode: FragmentUse) -> Text {
    match mode {
        FragmentUse::Required => text!("required", "vorgeschrieben"),
        FragmentUse::Forbidden => text!("forbidden", "verboten"),
        FragmentUse::Off => text!("not used", "nicht verwendet"),
    }
}

pub fn fragment_add(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    name: &str,
    mode: FragmentUse,
    atoms: &[FragmentAtom],
    bonds: &[FragmentBond],
) -> Result {
    check_fragment(tx, atoms, bonds)?;
    let id = tx.new_id(Kind::Fragment);
    let name = if name.trim().is_empty() { id.to_string() } else { name.trim().to_owned() };
    let how = mode_name(mode);
    let text = Text::new(format!("Fragment “{name}”: {}", how.en), format!("Fragment „{name}“: {}", how.de));
    tx.put(Fragment {
        id: id.clone(),
        name,
        mode,
        atoms: atoms.to_vec(),
        bonds: bonds.to_vec(),
        basis: Text::same(cx.why.trim()),
        origin: cx.origin(),
    });
    Ok(Done::with(text, vec![id]))
}

pub fn fragment_set(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    id: &Id,
    name: &Option<String>,
    mode: Option<FragmentUse>,
    atoms: &Option<Vec<FragmentAtom>>,
    bonds: &Option<Vec<FragmentBond>>,
) -> Result {
    let mut fragment = find::<Fragment>(tx, id)?;
    if let Some(name) = name {
        name.trim().clone_into(&mut fragment.name);
    }
    // Switching off and on again needs no new reason. What was a reason to require it is none to forbid it.
    let opposite = matches!(
        (fragment.mode, mode),
        (FragmentUse::Required, Some(FragmentUse::Forbidden)) | (FragmentUse::Forbidden, Some(FragmentUse::Required))
    );
    if opposite || !cx.why.trim().is_empty() {
        fragment.basis = Text::same(cx.why.trim());
    }
    if let Some(mode) = mode {
        fragment.mode = mode;
    }
    if let Some(atoms) = atoms {
        fragment.atoms.clone_from(atoms);
    }
    if let Some(bonds) = bonds {
        fragment.bonds.clone_from(bonds);
    }
    check_fragment(tx, &fragment.atoms, &fragment.bonds)?;
    fragment.origin = cx.origin();
    let how = mode_name(fragment.mode);
    let text = Text::new(
        format!("Fragment “{}”: {}", fragment.name, how.en),
        format!("Fragment „{}“: {}", fragment.name, how.de),
    );
    tx.put(fragment);
    Ok(Done::new(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Hybrid, Origin};

    fn said(atoms: &[&str], count: Count, n: u8, of: AtomSet) -> (String, String) {
        let rule = NeighbourRule {
            id: "n1".into(),
            atoms: atoms.iter().map(|a| Id::from(*a)).collect(),
            count,
            n,
            of,
            basis: Text::default(),
            origin: Origin::Human,
        };
        let text = rule_sentence(&rule, &|id| id.as_str().to_uppercase());
        (text.en, text.de)
    }

    #[test]
    fn rules_read_like_sentences() {
        let methyl = AtomSet::CarbonWithHydrogens { count: 3 };
        let (en, de) = said(&["c7"], Count::Exactly, 1, methyl);
        assert_eq!((en.as_str(), de.as_str()), ("C7 has exactly one CH3 neighbour", "C7 hat genau einen CH3-Nachbarn"));
        let (en, de) = said(&["c7", "c9"], Count::AtLeast, 2, AtomSet::Hybrid { value: Hybrid::Sp2 });
        assert_eq!(en, "C7 and C9 each have at least 2 sp2 neighbours");
        assert_eq!(de, "C7 und C9 haben jeweils mindestens 2 sp2-Nachbarn");
        // "At most none" is none.
        for count in [Count::Exactly, Count::AtMost] {
            let (en, de) = said(&["c1"], count, 0, AtomSet::Element { symbol: "O".into() });
            assert_eq!((en.as_str(), de.as_str()), ("C1 has no O neighbours", "C1 hat keinen O-Nachbarn"));
        }
        let among = AtomSet::Atoms { ids: vec!["c2".into(), "c3".into()] };
        let (en, de) = said(&["c1"], Count::AtMost, 1, among);
        assert_eq!(en, "C1 has at most one neighbour among C2 and C3");
        assert_eq!(de, "C1 hat höchstens einen Nachbarn unter C2 und C3");
        assert_eq!(
            said(&["c1"], Count::Exactly, 1, AtomSet::CarbonWithHydrogens { count: 0 }).0,
            "C1 has exactly one Cq neighbour"
        );
    }
}
