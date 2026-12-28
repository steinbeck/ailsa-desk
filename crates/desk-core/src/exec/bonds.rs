//! How many bonds an atom has, for the elements where more than one number is common.

use super::{Context, Refusal, Result};
use crate::model::{Atom, Choice, Hybrid, Origin};
use crate::text;
use crate::text::Text;
use case_engine::formula::{hybrid_with, other_valences, valence};

/// All numbers of bonds an element can have, the usual one first.
pub fn possible(element: &str) -> Vec<u8> {
    let usual = valence(element).and_then(|v| u8::try_from(v).ok());
    usual.into_iter().chain(other_valences(element).iter().copied()).collect()
}

/// `2, 4 or 6`; the same in both languages apart from the word.
pub fn named(list: &[u8]) -> Text {
    let words = |or: &str| match list {
        [first @ .., last] if !first.is_empty() => {
            format!("{} {or} {last}", first.iter().map(u8::to_string).collect::<Vec<_>>().join(", "))
        }
        _ => list.iter().map(u8::to_string).collect(),
    };
    Text::new(words("or"), words("oder"))
}

fn hybrids(numbers: &[u8]) -> Vec<Hybrid> {
    let one = |n: &u8| match n {
        1 => Hybrid::Sp,
        2 => Hybrid::Sp2,
        _ => Hybrid::Sp3,
    };
    numbers.iter().map(one).collect()
}

/// The number of bonds of an atom if it is settled and not the usual one.
pub fn unusual(atom: &Atom) -> Option<u8> {
    let decided = atom.valence.as_ref()?.decided()?;
    other_valences(&atom.element).contains(&decided).then_some(decided)
}

/// Sets the number of bonds. The double bonds of a group such as a sulfone are part of what it is, so the hybridisation follows
/// unless the same command states it.
pub fn set(atom: &mut Atom, cx: &Context<'_>, list: &[u8], hybrid_stated: bool) -> Result<()> {
    let possible = possible(&atom.element);
    let mut allowed = list.to_vec();
    allowed.sort_unstable();
    allowed.dedup();
    if allowed.is_empty() {
        return Err(Refusal::invalid(text!(
            "At least one number of bonds is needed.",
            "Mindestens eine Zahl von Bindungen muss angegeben sein."
        )));
    }
    if let Some(v) = allowed.iter().find(|v| !possible.contains(v)) {
        let named = named(&possible);
        return Err(Refusal::invalid(Text::new(
            format!(
                "{} cannot have {v} bonds, only {}. If it carries a charge, set the charge instead.",
                atom.element, named.en
            ),
            format!(
                "{} kann keine {v} Bindungen haben, nur {}. Trägt das Atom eine Ladung, setze stattdessen die Ladung.",
                atom.element, named.de
            ),
        )));
    }
    let before = unusual(atom);
    atom.valence = Some(Choice { allowed, basis: Text::same(cx.why.trim()), origin: cx.origin() });
    let now = unusual(atom);
    if !hybrid_stated && now != before {
        atom.hybrid = match now {
            Some(v) => Choice {
                allowed: hybrids(hybrid_with(&atom.element, v)),
                basis: text!("follows from {} bonds", "folgt aus {} Bindungen"; v),
                origin: Origin::computed("bonds", ""),
            },
            // What was said about a sulfone does not hold for a thioether.
            None => Choice {
                allowed: vec![Hybrid::Sp2, Hybrid::Sp3],
                basis: text!("not known", "nicht bekannt"),
                origin: Origin::computed("bonds", ""),
            },
        };
    }
    Ok(())
}

/// Refuses what the engine would refuse later, with words nobody understands.
pub fn check(atom: &Atom) -> Result<()> {
    if let Some(v) = unusual(atom) {
        if atom.charge != 0 {
            return Err(Refusal::invalid(text!(
                "{} can have either a charge or {} bonds. A nitro group is written with five bonds at nitrogen and no charges, or with a charge at N and at O.",
                "{} kann entweder eine Ladung haben oder {} Bindungen. Eine Nitrogruppe schreibt man mit fünf Bindungen am Stickstoff und ohne Ladungen oder mit je einer Ladung an N und O.";
                atom.label, v
            )));
        }
        // LSD: sulfur with six bonds is sp, nitrogen and phosphorus with five are not sp3.
        let fits = |h: &Hybrid| match (atom.element.as_str(), v) {
            ("S", 6) => *h == Hybrid::Sp,
            ("N" | "P", 5) => *h != Hybrid::Sp3,
            _ => true,
        };
        if !atom.hybrid.allowed.iter().all(fits) {
            let (en, de) = match (atom.element.as_str(), v) {
                ("S", 6) => ("two double bonds, which counts as sp", "zwei Doppelbindungen, was als sp zählt"),
                _ => (
                    "one or two double bonds, which counts as sp2 or sp",
                    "eine oder zwei Doppelbindungen, was als sp2 oder sp zählt",
                ),
            };
            return Err(Refusal::invalid(Text::new(
                format!("{} with {v} bonds has {en}.", atom.label),
                format!("{} mit {v} Bindungen hat {de}.", atom.label),
            )));
        }
    }
    Ok(())
}

/// Gives an atom one charge more. A cation of nitrogen has room for one more hydrogen, as in an ammonium ion; an anion has given
/// one away.
pub fn next_charge(atom: &mut Atom, by: i8, why: &Text) {
    atom.charge += by;
    atom.valence = None;
    let most = atom.hydrogens.allowed.iter().copied().max().unwrap_or(0);
    if by > 0 {
        if most > 0 {
            atom.hydrogens.allowed.push(most + 1);
        }
    } else {
        atom.hydrogens.allowed = vec![0];
        if atom.element == "O" {
            atom.hybrid.allowed = vec![Hybrid::Sp3];
        }
    }
    atom.hydrogens.basis = why.clone();
}
