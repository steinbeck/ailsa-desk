//! What a formula leaves open about atoms other than carbon: how many bonds they have, and which of them carries the charge of an
//! ion. No NMR spectrum of 1H or 13C shows either, so it is left open or said, never decided in silence.

use case_engine::formula::{Formula, group, other_valences};
use desk_core::exec::next_charge;
use desk_core::model::{Atom, Choice, Hybrid, Origin};
use desk_core::state::Transaction;
use desk_core::text;
use desk_core::text::Text;

/// With more atoms of an element than this the question stays closed: each of them multiplies the search. The assumption is
/// named beside the result, and a person can open it.
const MOST_OPEN: u32 = 2;

/// Common numbers of bonds of an element, apart from the usual one, for which the formula has the oxygens and nitrogens.
pub fn others(element: &str, formula: &Formula) -> Vec<u8> {
    let possible = |v: &u8| {
        group(element, *v).is_some_and(|(partners, least)| {
            let there: u32 = partners.iter().filter(|p| **p != element).map(|p| formula.count(p)).sum();
            there >= u32::from(least)
        })
    };
    other_valences(element).iter().copied().filter(possible).collect()
}

/// Number of bonds and hybridisation of an element nothing is known about. `None`: the usual number of bonds, unsaid.
pub fn bonds(element: &str, formula: &Formula) -> (Option<Choice<u8>>, Vec<Hybrid>) {
    let origin = Origin::computed("proposal", "formula");
    let others = others(element, formula);
    let few = formula.count(element) <= MOST_OPEN;
    let open = |usual: u8, basis: Text| {
        let allowed = std::iter::once(usual).chain(others.iter().copied()).collect();
        Some(Choice { allowed, basis, origin: origin.clone() })
    };
    match element {
        "S" | "N" if !others.is_empty() && few => {
            let basis = if element == "N" {
                text!(
                    "with oxygen in the formula it can be in a nitro group or an N-oxide",
                    "mit Sauerstoff in der Formel kann es zu einer Nitrogruppe oder einem N-Oxid gehören"
                )
            } else if others.contains(&6) {
                text!(
                    "with these heteroatoms in the formula it can be in a sulfoxide, a sulfone or a sulfonamide",
                    "mit diesen Heteroatomen in der Formel kann es zu einem Sulfoxid, Sulfon oder Sulfonamid gehören"
                )
            } else {
                text!(
                    "with oxygen in the formula it can be in a sulfoxide",
                    "mit Sauerstoff in der Formel kann es zu einem Sulfoxid gehören"
                )
            };
            (open(if element == "N" { 3 } else { 2 }, basis), vec![Hybrid::Sp2, Hybrid::Sp3])
        }
        // Nearly all phosphorus compounds with oxygen that people take NMR spectra of have five bonds.
        "P" if !others.is_empty() => {
            let basis = text!(
                "with oxygen in the formula it can be in a phosphate or a phosphine oxide, or have three bonds",
                "mit Sauerstoff in der Formel kann es zu einem Phosphat oder Phosphanoxid gehören oder drei Bindungen haben"
            );
            if few {
                (open(3, basis), vec![Hybrid::Sp3])
            } else {
                (Some(Choice::one(5, basis, origin)), vec![Hybrid::Sp2])
            }
        }
        "S" | "N" | "O" => (None, vec![Hybrid::Sp2, Hybrid::Sp3]),
        _ => (None, vec![Hybrid::Sp3]),
    }
}

/// Gives the charge of the substance to the atoms that carry it most often, if nobody has given any: nitrogen in cations,
/// oxygen in anions. As nothing else is known about these atoms, it does not matter which of several it is.
pub fn put_charge(tx: &mut Transaction<'_>, charge: i8) {
    let have: i32 = tx.all::<Atom>().iter().map(|a| i32::from(a.charge)).sum();
    if have != 0 || charge == 0 {
        return;
    }
    let elements: &[&str] = if charge > 0 { &["N", "P", "S", "O"] } else { &["O", "S", "N"] };
    for _ in 0..charge.unsigned_abs() {
        let free = |e: &&str| tx.all::<Atom>().into_iter().find(|a| a.element == **e && a.charge == 0).cloned();
        let Some(mut atom) = elements.iter().find_map(|e| free(e)) else { return };
        let why = text!(
            "the substance has a charge, and {} carries it most often",
            "die Substanz hat eine Ladung, meist trägt sie {}"; atom.element
        );
        next_charge(&mut atom, charge.signum(), &why);
        tx.put(atom);
    }
}
