//! Bonds, neighbour rules and fragments.

use super::{Context, Done, Refusal, Result, find, labels};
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

pub fn rule_add(tx: &mut Transaction<'_>, cx: &Context<'_>, atoms: &[Id], count: Count, n: u8, of: &AtomSet) -> Result {
    if atoms.is_empty() {
        return Err(Refusal::invalid(text!("The rule names no atom.", "Die Regel nennt kein Atom.")));
    }
    for id in atoms {
        find::<Atom>(tx, id)?;
    }
    let of_name = match of {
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
            labels(tx, ids)
        }
        AtomSet::Element { symbol } => {
            if !tx.all::<Atom>().iter().any(|a| &a.element == symbol) {
                return Err(Refusal::invalid(text!(
                    "There is no {} atom in the list.", "In der Atomliste gibt es kein {}."; symbol
                )));
            }
            Text::new(symbol, symbol)
        }
        AtomSet::Hybrid { value } => {
            let name = super::atoms::hybrid_name(*value);
            text!("{} atoms", "{}-Atomen"; name)
        }
        AtomSet::CarbonWithHydrogens { count } => {
            let name = super::atoms::hydrogens_name("C", &[*count]);
            Text::new(name.clone(), name)
        }
    };
    if n > 4 {
        return Err(Refusal::invalid(text!(
            "More than 4 neighbours are not possible.",
            "Mehr als 4 Nachbarn sind nicht möglich."
        )));
    }
    let id = tx.new_id(Kind::Rule);
    let who = labels(tx, atoms);
    tx.put(NeighbourRule {
        id: id.clone(),
        atoms: atoms.to_vec(),
        count,
        n,
        of: of.clone(),
        basis: Text::same(cx.why.trim()),
        origin: cx.origin(),
    });
    let how = match count {
        Count::Exactly => text!("exactly", "genau"),
        Count::AtLeast => text!("at least", "mindestens"),
        Count::AtMost => text!("at most", "höchstens"),
    };
    Ok(Done::with(
        Text::new(
            format!("Rule: {} with {} {n} neighbour(s) among {}", who.en, how.en, of_name.en),
            format!("Regel: {} mit {} {n} Nachbarn unter {}", who.de, how.de, of_name.de),
        ),
        vec![id],
    ))
}

fn check_fragment(tx: &Transaction<'_>, atoms: &[FragmentAtom], bonds: &[FragmentBond]) -> Result<()> {
    if atoms.is_empty() || atoms.len() > 60 || bonds.len() > 60 {
        return Err(Refusal::invalid(text!(
            "A fragment has 1 to 60 atoms and at most 60 bonds.",
            "Ein Fragment hat 1 bis 60 Atome und höchstens 60 Bindungen."
        )));
    }
    for atom in atoms {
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
        if a == b || a >= count || b >= count || bond.order > 3 || seen.contains(&pair) {
            return Err(Refusal::invalid(text!(
                "The bonds of the fragment do not fit its atoms.",
                "Die Bindungen des Fragments passen nicht zu seinen Atomen."
            )));
        }
        seen.push(pair);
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
    fragment.basis = Text::same(cx.why.trim());
    fragment.origin = cx.origin();
    let how = mode_name(fragment.mode);
    let text = Text::new(
        format!("Fragment “{}”: {}", fragment.name, how.en),
        format!("Fragment „{}“: {}", fragment.name, how.de),
    );
    tx.put(fragment);
    Ok(Done::new(text))
}
