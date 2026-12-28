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
        let Some(mut atom) = elements.iter().find_map(free) else { return };
        add_charge(&mut atom, charge.signum());
        tx.put(atom);
    }
}

/// One charge more on an atom, with the hydrogens it may have then.
pub fn add_charge(atom: &mut Atom, by: i8) {
    let why = text!(
        "the substance has a charge, and {} carries it most often",
        "die Substanz hat eine Ladung, meist trägt sie {}"; atom.element
    );
    next_charge(atom, by, &why);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::put_others;
    use super::*;
    use desk_core::model::Sample;
    use desk_core::state::State;

    fn formula(text: &str) -> Formula {
        Formula::parse(text).unwrap()
    }

    fn allowed(element: &str, text: &str) -> Option<Vec<u8>> {
        bonds(element, &formula(text)).0.map(|c| c.allowed)
    }

    #[test]
    fn the_formula_says_which_numbers_of_bonds_are_open() {
        assert_eq!(allowed("S", "C4H8OS"), Some(vec![2, 4]));
        assert_eq!(allowed("S", "C4H8O2S"), Some(vec![2, 4, 6]));
        // A sulfonimidamide: two partners, one of them nitrogen.
        assert_eq!(allowed("S", "C4H9NOS"), Some(vec![2, 4, 6]));
        assert_eq!(allowed("S", "C4H8S"), None);
        assert_eq!(allowed("N", "C6H5NO2"), Some(vec![3, 5]));
        assert_eq!(allowed("N", "C5H5N"), None);
        // Caffeine: four times the question would be too much; the assumption is named instead.
        assert_eq!(allowed("N", "C8H10N4O2"), None);
        assert_eq!(allowed("P", "C6H15O4P"), Some(vec![3, 5]));
        assert_eq!(allowed("P", "C18H15P"), None);
        assert_eq!(allowed("P", "C10H16N5O13P3"), Some(vec![5]));
        assert_eq!(allowed("O", "C6H5NO2"), None);
    }

    /// The other atoms as they are proposed for a substance, after `change` once more.
    fn proposed(text: &str, charge: i8, change: impl Fn(&mut Atom)) -> Vec<Atom> {
        let mut state = State::default();
        for round in 0..2 {
            let mut tx = Transaction::new(&state);
            let mut sample: Sample = state.sample();
            sample.charge = charge;
            tx.put(sample);
            if round == 1 {
                for mut atom in tx.all::<Atom>().into_iter().cloned().collect::<Vec<_>>() {
                    change(&mut atom);
                    tx.put(atom);
                }
            }
            state = state.imagined(&tx.finish()).unwrap();
            let mut tx = Transaction::new(&state);
            put_others(&mut tx, &formula(text), Some(1), &mut Vec::new());
            state = state.imagined(&tx.finish()).unwrap();
        }
        state.all::<Atom>().cloned().collect()
    }

    #[test]
    fn a_cation_has_its_charge_on_nitrogen_and_an_anion_on_oxygen() {
        let of = |text: &str, charge: i8| -> Vec<(String, i8, Vec<u8>)> {
            let list = proposed(text, charge, |_| ());
            list.into_iter().map(|a| (a.label, a.charge, a.hydrogens.allowed)).collect()
        };
        assert_eq!(of("C5H14NO", 1), [("N1".into(), 1, vec![0, 1, 2]), ("O1".into(), 0, vec![0, 1])]);
        assert_eq!(of("C2H3O2", -1), [("O1".into(), -1, vec![0]), ("O2".into(), 0, vec![0, 1])]);
        assert_eq!(of("C2H7NO", 0).iter().map(|a| a.1).collect::<Vec<_>>(), [0, 0]);
    }

    #[test]
    fn proposing_again_keeps_what_a_person_said() {
        // The charge on the other nitrogen.
        let list = proposed("C5H13N2", 1, |a| a.charge = i8::from(a.label == "N2"));
        assert_eq!(list.iter().map(|a| a.charge).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(list[1].hydrogens.allowed, [0, 1, 2]);
        // The number of bonds of a sulfone; the other sulfur stays open.
        let known = |a: &mut Atom| {
            if a.label == "S1" {
                a.valence = Some(Choice::one(6, Text::default(), Origin::Human));
            }
        };
        let list = proposed("C5H12O2S2", 0, known);
        let of = |i: usize| list.iter().filter(|a| a.element == "S").nth(i).unwrap().valence.clone().unwrap().allowed;
        assert_eq!((of(0), of(1)), (vec![6], vec![2, 4, 6]));
    }
}
