//! What is asked of an engine.
//!
//! Atoms are addressed by their position in [`Problem::atoms`]; engines that number from 1 add one.

use crate::formula::{group, hybrid_with, other_valences, valence};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub atoms: Vec<AtomSpec>,
    /// Hydrogens of the molecular formula; `None` if the formula is not known.
    pub hydrogens: Option<u32>,
    pub links: Vec<LinkSpec>,
    pub bonds: Vec<BondSpec>,
    pub rules: Vec<RuleSpec>,
    pub fragments: Vec<FragmentSpec>,
    /// Ring sizes no structure may contain.
    pub forbidden_rings: Vec<u8>,
    /// Refuse double bonds at bridgeheads.
    pub bredt: bool,
    /// How many links without a reach of their own may be longer than usual.
    pub long_range: u8,
    /// How long those may be, in bonds between the coupled nuclei.
    pub long_range_reach: u8,
    /// Lines for the LSD input, unchanged.
    pub extra_lsd: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtomSpec {
    pub element: String,
    /// For comments and messages: `C7`.
    pub label: String,
    pub shift: Option<f64>,
    /// Allowed numbers of attached hydrogens, at least one.
    pub hydrogens: Vec<u8>,
    /// Allowed hybridisations as 1 (sp), 2 (sp2), 3 (sp3), at least one.
    pub hybrid: Vec<u8>,
    pub charge: i8,
    /// Deviating valence: 4 or 6 for sulfur, 5 for nitrogen and phosphorus.
    #[serde(default)]
    pub valence: Option<u8>,
    /// Further numbers of bonds that are possible. Then `valence` is one of several answers, and `hydrogens` and `hybrid` speak
    /// about the usual number only: with 4, 5 or 6 bonds the atom belongs to a group whose double bonds are known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub or_valences: Vec<u8>,
    /// Atoms with the same number are equivalent by symmetry: they make the same choice among their alternatives and take
    /// each other's place in every structure.
    pub class: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    OneBond,
    Hmbc,
    Cosy,
}

impl LinkKind {
    /// Bonds between the coupled nuclei that count as usual.
    pub fn usual_reach(self) -> (u8, u8) {
        match self {
            Self::OneBond => (1, 1),
            Self::Hmbc => (2, 3),
            Self::Cosy => (3, 3),
        }
    }

    /// Bonds between the nuclei that are not between the two atoms carrying them.
    pub fn outside(self) -> u8 {
        if self == Self::Cosy { 2 } else { 1 }
    }
}

/// "One of `a` and a proton on one of `b` are `reach` bonds apart."
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkSpec {
    /// Id in the project, for messages and for the origin of an input line.
    pub id: String,
    pub kind: LinkKind,
    pub a: Vec<usize>,
    pub b: Vec<usize>,
    /// Imposed on the structures; otherwise only reported.
    pub used: bool,
    /// Deviating reach of this link alone.
    pub reach: Option<(u8, u8)>,
}

impl LinkSpec {
    pub fn effective_reach(&self) -> (u8, u8) {
        self.reach.unwrap_or_else(|| self.kind.usual_reach())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondSpec {
    pub id: String,
    pub a: usize,
    pub b: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Count {
    Exactly,
    AtLeast,
    AtMost,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtomSet {
    Atoms(Vec<usize>),
    Element(String),
    Hybrid(u8),
    CarbonWithHydrogens(u8),
}

/// "Each of `atoms` has exactly / at least / at most `n` neighbours among `of`."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSpec {
    pub id: String,
    pub atoms: Vec<usize>,
    pub count: Count,
    pub n: u8,
    pub of: AtomSet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FragmentSpec {
    pub id: String,
    pub name: String,
    /// `true`: every structure must contain it; `false`: none may.
    pub required: bool,
    pub atoms: Vec<FragmentAtom>,
    /// Pairs of atom positions with the bond order, 0 for any, 4 for part of an aromatic ring. Where the double bonds of a
    /// structure stand is a matter of drawing; one drawing has to contain all of these bonds.
    pub bonds: Vec<(usize, usize, u8)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FragmentAtom {
    /// `None`: any element.
    pub element: Option<String>,
    /// Empty: any.
    pub hybrid: Vec<u8>,
    /// Empty: any.
    pub hydrogens: Vec<u8>,
    pub is: Option<usize>,
}

/// A single thing the problem says and could do without.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Statement {
    Link {
        id: String,
    },
    Bond {
        id: String,
    },
    Rule {
        id: String,
    },
    Fragment {
        id: String,
    },
    /// No ring of this size.
    Ring {
        size: u8,
    },
    Bredt,
    /// The atoms of this class are equivalent by symmetry.
    Equivalent {
        class: u32,
    },
    /// The input lines written by hand, all together.
    Extra,
    /// The number of hydrogens of an atom, if it is decided.
    Hydrogens {
        atom: usize,
    },
    /// The hybridisation of an atom, if it is decided.
    Hybridisation {
        atom: usize,
    },
    /// The number of bonds of the atoms of an element, where another one is common and would be possible.
    Valence {
        element: String,
    },
}

/// The id of a link, bond, rule or fragment; `ring:4`, `bredt`, `equivalent:1`, `extra`, `hydrogens:3`, `hybridisation:3` (atoms from 0),
/// `valence:S`.
impl std::fmt::Display for Statement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Link { id } | Self::Bond { id } | Self::Rule { id } | Self::Fragment { id } => f.write_str(id),
            Self::Ring { size } => write!(f, "ring:{size}"),
            Self::Bredt => f.write_str("bredt"),
            Self::Equivalent { class } => write!(f, "equivalent:{class}"),
            Self::Extra => f.write_str("extra"),
            Self::Hydrogens { atom } => write!(f, "hydrogens:{atom}"),
            Self::Hybridisation { atom } => write!(f, "hybridisation:{atom}"),
            Self::Valence { element } => write!(f, "valence:{element}"),
        }
    }
}

/// One decision for every open question: hydrogens and hybridisation of each atom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub hydrogens: Vec<u8>,
    pub hybrid: Vec<u8>,
}

/// All ways to answer the open questions that agree with formula and valences.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Combinations {
    pub list: Vec<Combination>,
    /// Possible ones beyond the limit; at least this many if `more` is set.
    pub skipped: u32,
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Combination {
    pub assignment: Assignment,
    /// Only the answers to questions that were open: `C5: CH2`, `S1: 6 bonds`.
    pub choices: Vec<String>,
    /// The number of bonds chosen for each atom, as in [`AtomSpec::valence`]. Empty if none was open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub valences: Vec<Option<u8>>,
}

impl AtomSpec {
    /// The number of bonds as [`AtomSpec::valence`] states it: `None` for the usual one.
    fn stated(&self, bonds: u8) -> Option<u8> {
        other_valences(&self.element).contains(&bonds).then_some(bonds)
    }

    /// Allows every common number of bonds. What the double bonds of a group said about the atom is given up with it.
    fn open_valence(&mut self) {
        if self.valence.take().is_some() {
            self.hybrid = vec![2, 3];
        }
        self.or_valences = other_valences(&self.element).to_vec();
    }
}

/// One answer to the open numbers of bonds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// For every atom, or empty if there was no question.
    pub valences: Vec<Option<u8>>,
    /// `S1: S(VI)`
    pub choices: Vec<String>,
}

/// More answers than this to the open numbers of bonds are not looked at.
const MOST_READINGS: usize = 1024;

/// Bonds an atom has left for other atoms after hydrogens and double bonds, or `None` if impossible.
///
/// A positive charge on N, P (ammonium) and O, S (oxonium) adds a bond, on C and B it removes one; a negative charge
/// removes one, except on B.
fn neighbours(element: &str, special: Option<u8>, charge: i8, hydrogens: u8, hybrid: u8) -> Option<u8> {
    let usual = special.map_or_else(|| valence(element), |v| Some(i32::from(v)))?;
    let charge = i32::from(charge);
    let total = match element {
        "N" | "P" | "O" | "S" | "F" | "Cl" | "Br" | "I" => usual + charge,
        "B" => usual - charge,
        _ => usual - charge.abs(),
    };
    let pi = i32::from(3u8.checked_sub(hybrid)?);
    // Each double bond takes one valence more than the neighbour it leads to.
    let left = total - i32::from(hydrogens) - pi;
    let needed = i32::from(pi > 0);
    (left >= needed).then(|| u8::try_from(left).ok()).flatten()
}

impl Problem {
    /// Everything imposed on the structures beyond the atoms themselves: rules of the house first, correlations last.
    pub fn statements(&self) -> Vec<Statement> {
        let mut list = Vec::new();
        if self.bredt {
            list.push(Statement::Bredt);
        }
        list.extend(self.forbidden_rings.iter().map(|size| Statement::Ring { size: *size }));
        list.extend(self.classes().into_iter().map(|(class, _)| Statement::Equivalent { class }));
        let assumed = ["N", "P", "S"].into_iter().filter(|e| !self.unquestioned(e).is_empty());
        list.extend(assumed.map(|e| Statement::Valence { element: e.to_owned() }));
        list.extend(self.fragments.iter().map(|f| Statement::Fragment { id: f.id.clone() }));
        list.extend(self.rules.iter().map(|r| Statement::Rule { id: r.id.clone() }));
        list.extend(self.bonds.iter().map(|b| Statement::Bond { id: b.id.clone() }));
        if !self.extra_lsd.trim().is_empty() {
            list.push(Statement::Extra);
        }
        let links = self.links.iter().filter(|l| l.used && l.kind != LinkKind::OneBond);
        list.extend(links.map(|l| Statement::Link { id: l.id.clone() }));
        list
    }

    /// Decided hydrogen counts and hybridisations.
    pub fn decisions(&self) -> Vec<Statement> {
        let mut list = Vec::new();
        for (atom, spec) in self.atoms.iter().enumerate() {
            if spec.hydrogens.len() == 1 {
                list.push(Statement::Hydrogens { atom });
            }
            if spec.hybrid.len() == 1 {
                list.push(Statement::Hybridisation { atom });
            }
        }
        list
    }

    /// The same problem with one statement taken back. A link stays as one that is not used; a decided atom gets every
    /// alternative its valence allows.
    pub fn without(&self, statement: &Statement) -> Self {
        let mut p = self.clone();
        match statement {
            Statement::Link { id } => p.links.iter_mut().filter(|l| l.id == *id).for_each(|l| l.used = false),
            Statement::Bond { id } => p.bonds.retain(|b| b.id != *id),
            Statement::Rule { id } => p.rules.retain(|r| r.id != *id),
            Statement::Fragment { id } => p.fragments.retain(|f| f.id != *id),
            Statement::Ring { size } => p.forbidden_rings.retain(|r| r != size),
            Statement::Bredt => p.bredt = false,
            Statement::Equivalent { class } => {
                p.atoms.iter_mut().filter(|a| a.class == Some(*class)).for_each(|a| a.class = None);
            }
            Statement::Extra => p.extra_lsd.clear(),
            Statement::Hydrogens { atom } => {
                if let Some(a) = p.atoms.get_mut(*atom) {
                    a.hydrogens = (0..=4).collect();
                }
            }
            Statement::Hybridisation { atom } => {
                if let Some(a) = p.atoms.get_mut(*atom) {
                    a.hybrid = vec![1, 2, 3];
                }
            }
            Statement::Valence { element } => {
                for i in self.unquestioned(element) {
                    if let Some(a) = p.atoms.get_mut(i) {
                        a.open_valence();
                    }
                }
            }
        }
        p
    }

    /// Atoms of an element whose number of bonds is settled although another common one would be possible: it takes an oxygen,
    /// or for sulfur and phosphorus a nitrogen, that is not yet spoken for.
    fn unquestioned(&self, element: &str) -> Vec<usize> {
        let partners: &[&str] = match element {
            "N" => &["O"],
            "S" => &["O", "N"],
            "P" => &["O", "S", "N"],
            _ => return Vec::new(),
        };
        if !self.atoms.iter().any(|a| partners.contains(&a.element.as_str())) {
            return Vec::new();
        }
        let settled = |a: &AtomSpec| a.element == element && a.charge == 0 && a.or_valences.is_empty();
        (0..self.atoms.len()).filter(|i| settled(&self.atoms[*i])).collect()
    }

    /// All answers to the open numbers of bonds for which there are enough partners for the double bonds; one without content if
    /// there is no question. `false` if there were too many.
    pub fn readings(&self) -> (Vec<Reading>, bool) {
        if self.atoms.iter().all(|a| a.or_valences.is_empty()) {
            return (vec![Reading { valences: Vec::new(), choices: Vec::new() }], true);
        }
        let twin = |i: usize| (0..i).rev().find(|&j| self.is_interchangeable(i, j));
        let class = |i: usize| self.atoms[i].class.and_then(|c| (0..i).find(|&j| self.atoms[j].class == Some(c)));
        let mut list: Vec<Vec<Option<u8>>> = vec![Vec::new()];
        for (i, atom) in self.atoms.iter().enumerate() {
            let also = atom.or_valences.iter().map(|v| atom.stated(*v));
            let mut answers: Vec<Option<u8>> = std::iter::once(atom.valence).chain(also).collect();
            answers.sort_unstable();
            answers.dedup();
            let (twin, class) = (twin(i), class(i));
            let fits = |before: &[Option<u8>], v: &Option<u8>| {
                class.is_none_or(|j| before[j] == *v) && twin.is_none_or(|j| before[j] <= *v)
            };
            list = list
                .iter()
                .flat_map(|before| {
                    answers
                        .iter()
                        .filter(|v| fits(before, v))
                        .map(|v| [&before[..], &[*v]].concat())
                        .collect::<Vec<_>>()
                })
                .filter(|valences| {
                    let known = |i: usize| valences.get(i).copied().flatten();
                    self.has_partners(known, |i| self.atoms[i].hydrogens.contains(&0))
                })
                .collect();
            if list.len() > MOST_READINGS {
                return (Vec::new(), false);
            }
        }
        let roman = |a: &AtomSpec, v: Option<u8>| {
            let n = v.map_or_else(|| valence(&a.element).unwrap_or(0), i32::from);
            ["", "I", "II", "III", "IV", "V", "VI"].get(usize::try_from(n).unwrap_or(0)).copied().unwrap_or("")
        };
        let choices = |valences: &[Option<u8>]| {
            let open = self.atoms.iter().zip(valences).filter(|(a, _)| !a.or_valences.is_empty());
            open.map(|(a, v)| format!("{}: {}({})", a.label, a.element, roman(a, *v))).collect()
        };
        (list.into_iter().map(|valences| Reading { choices: choices(&valences), valences }).collect(), true)
    }

    /// Are there as many atoms for the double bonds of the groups as they need? `valence` may be unknown for the last atoms;
    /// `takes` says whether an atom without an unusual number of bonds can have a double bond.
    fn has_partners(&self, valence: impl Fn(usize) -> Option<u8>, takes: impl Fn(usize) -> bool) -> bool {
        let groups = || self.atoms.iter().enumerate().filter_map(|(i, a)| group(&a.element, valence(i)?));
        // Whoever takes nitrogen takes oxygen as well, and whoever takes sulfur takes both.
        let mut needed = 0;
        (1..=3).all(|n| {
            let these = groups().filter(|(partners, _)| partners.len() == n);
            needed += these.map(|(_, least)| usize::from(least)).sum::<usize>();
            let free = |(i, a): &(usize, &AtomSpec)| {
                ["O", "N", "S"][..n].contains(&a.element.as_str()) && valence(*i).is_none() && takes(*i)
            };
            needed == 0 || needed <= self.atoms.iter().enumerate().filter(free).count()
        })
    }

    /// The problem with these numbers of bonds and no question about them left. An atom that belongs to a group has the double
    /// bonds of the group and, unless it is phosphorus, no hydrogen.
    pub fn with_valences(&self, valences: &[Option<u8>]) -> Cow<'_, Self> {
        if valences.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut p = self.clone();
        for (atom, v) in p.atoms.iter_mut().zip(valences) {
            if std::mem::take(&mut atom.or_valences).is_empty() {
                continue;
            }
            atom.valence = *v;
            if let Some(v) = v {
                atom.hybrid = hybrid_with(&atom.element, *v).to_vec();
                if atom.element != "P" {
                    atom.hydrogens.retain(|h| *h == 0);
                }
            }
        }
        Cow::Owned(p)
    }

    /// Classes of equivalent atoms with more than one member.
    pub fn classes(&self) -> Vec<(u32, Vec<usize>)> {
        let mut classes: std::collections::BTreeMap<u32, Vec<usize>> = std::collections::BTreeMap::new();
        for (i, atom) in self.atoms.iter().enumerate() {
            if let Some(class) = atom.class {
                classes.entry(class).or_default().push(i);
            }
        }
        classes.into_iter().filter(|(_, atoms)| atoms.len() > 1).collect()
    }

    /// For each atom the first one that cannot be told from it: same element and alternatives, no shift, mentioned
    /// nowhere. Their numbers in a structure mean nothing.
    pub fn interchangeable(&self) -> Vec<usize> {
        (0..self.atoms.len()).map(|i| (0..i).find(|&j| self.is_interchangeable(i, j)).unwrap_or(i)).collect()
    }

    /// Bonds to other atoms than hydrogen the atom has for one of its alternatives; `None` if that is impossible.
    pub(crate) fn room(&self, atom: usize, hydrogens: u8, hybrid: u8) -> Option<u8> {
        let a = self.atoms.get(atom)?;
        neighbours(&a.element, a.valence, a.charge, hydrogens, hybrid)
    }

    /// Lists every combination of the open alternatives that is possible, up to `limit`.
    ///
    /// Combinations are dropped if the hydrogens do not add up to the formula, if the number of sp2 atoms is odd, if an
    /// atom would exceed its valence, if a sulfone and its like lack atoms for their double bonds, or if a used link needs a
    /// proton on an atom that has none. Interchangeable atoms
    /// (same element and alternatives, no shift, mentioned nowhere) are not permuted.
    pub fn combinations(&self, limit: usize) -> Combinations {
        let mut found = Combinations::default();
        let mut budget = 2_000_000u32;
        let (readings, all) = self.readings();
        for reading in readings {
            let before = found.list.len();
            self.with_valences(&reading.valences).combine(limit, &mut found, &mut budget);
            for combination in &mut found.list[before..] {
                combination.valences.clone_from(&reading.valences);
                combination.choices.splice(0..0, reading.choices.iter().cloned());
            }
        }
        found.more = budget == 0 || !all;
        found
    }

    /// The combinations of hydrogens and hybridisations for settled numbers of bonds.
    fn combine(&self, limit: usize, found: &mut Combinations, budget: &mut u32) {
        let options: Vec<Vec<(u8, u8)>> = self
            .atoms
            .iter()
            .map(|a| {
                let mut list = Vec::new();
                for &h in &a.hydrogens {
                    for &y in &a.hybrid {
                        let alone = self.atoms.len() == 1;
                        if neighbours(&a.element, a.valence, a.charge, h, y).is_some_and(|n| n > 0 || alone) {
                            list.push((h, y));
                        }
                    }
                }
                list
            })
            .collect();
        // For each atom an earlier one that has to make the same choice (symmetry) or not a smaller one (interchangeable).
        let same: Vec<Option<usize>> = (0..self.atoms.len())
            .map(|i| self.atoms[i].class.and_then(|c| (0..i).find(|&j| self.atoms[j].class == Some(c))))
            .collect();
        let after: Vec<Option<usize>> =
            (0..self.atoms.len()).map(|i| (0..i).rev().find(|&j| self.is_interchangeable(i, j))).collect();
        let count = |f: fn(&(u8, u8)) -> u32, pick: fn(u32, u32) -> u32| -> Vec<u32> {
            let mut rest = vec![0u32; options.len() + 1];
            for i in (0..options.len()).rev() {
                let best = options[i].iter().map(f).reduce(pick).unwrap_or(0);
                rest[i] = rest[i + 1] + best;
            }
            rest
        };
        let search = Search {
            problem: self,
            options: &options,
            same: &same,
            after: &after,
            least_h: count(|o| u32::from(o.0), u32::min),
            most_h: count(|o| u32::from(o.0), u32::max),
            sp2: {
                // Whether the atoms from here on can have an even or an odd number of sp2 atoms among them.
                let mut rest = vec![[true, false]; options.len() + 1];
                for i in (0..options.len()).rev() {
                    let [even, odd] = rest[i + 1];
                    let with = options[i].iter().any(|o| o.1 == 2);
                    let without = options[i].iter().any(|o| o.1 != 2);
                    rest[i] = [(without && even) || (with && odd), (without && odd) || (with && even)];
                }
                rest
            },
            due: {
                let mut due = vec![Vec::new(); options.len() + 1];
                for link in self.links.iter().filter(|l| l.used) {
                    let sides: &[&Vec<usize>] =
                        if link.kind == LinkKind::Cosy { &[&link.a, &link.b] } else { &[&link.b] };
                    for side in sides {
                        if let Some(list) = side.iter().max().and_then(|last| due.get_mut(last + 1)) {
                            list.push(side.as_slice());
                        }
                    }
                }
                due
            },
            limit,
        };
        search.descend(&mut Vec::with_capacity(self.atoms.len()), 0, found, budget);
    }

    fn is_interchangeable(&self, i: usize, j: usize) -> bool {
        let (a, b) = (&self.atoms[i], &self.atoms[j]);
        a.element == b.element
            && a.shift.is_none()
            && b.shift.is_none()
            && a.hydrogens == b.hydrogens
            && a.hybrid == b.hybrid
            && a.charge == b.charge
            && a.valence == b.valence
            && a.or_valences == b.or_valences
            && a.class.is_none()
            && b.class.is_none()
            && !self.mentions(i)
            && !self.mentions(j)
    }

    fn mentions(&self, atom: usize) -> bool {
        self.links.iter().any(|l| l.a.contains(&atom) || l.b.contains(&atom))
            || self.bonds.iter().any(|b| b.a == atom || b.b == atom)
            || self
                .rules
                .iter()
                .any(|r| r.atoms.contains(&atom) || matches!(&r.of, AtomSet::Atoms(list) if list.contains(&atom)))
            || self.fragments.iter().any(|f| f.atoms.iter().any(|a| a.is == Some(atom)))
            || !self.extra_lsd.trim().is_empty()
    }

    fn has_carrier_for_every_link(&self, picked: &[(u8, u8)]) -> bool {
        self.links.iter().filter(|l| l.used).all(|l| {
            let carries = |side: &[usize]| side.iter().any(|&i| picked.get(i).is_some_and(|p| p.0 > 0));
            carries(&l.b) && (l.kind != LinkKind::Cosy || carries(&l.a))
        })
    }
}

struct Search<'a> {
    problem: &'a Problem,
    options: &'a [Vec<(u8, u8)>],
    same: &'a [Option<usize>],
    after: &'a [Option<usize>],
    least_h: Vec<u32>,
    most_h: Vec<u32>,
    sp2: Vec<[bool; 2]>,
    /// Sides of links that need a proton, by the number of atoms after which that can be told.
    due: Vec<Vec<&'a [usize]>>,
    limit: usize,
}

impl Search<'_> {
    fn descend(&self, picked: &mut Vec<(u8, u8)>, hydrogens: u32, found: &mut Combinations, budget: &mut u32) {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let i = picked.len();
        if let Some(total) = self.problem.hydrogens
            && (hydrogens + self.least_h[i] > total || hydrogens + self.most_h[i] < total)
        {
            return;
        }
        let sp2 = picked.iter().filter(|p| p.1 == 2).count();
        if !self.sp2[i][sp2 % 2] || self.due[i].iter().any(|side| side.iter().all(|&k| picked[k].0 == 0)) {
            // Nothing that follows can mend it. Whole branches go this way, or the steps run out in one that leads nowhere.
            return;
        }
        let Some(options) = self.options.get(i) else {
            let doubles = |i: usize| picked.get(i).is_some_and(|p| p.1 < 3);
            if sp2.is_multiple_of(2)
                && self.problem.has_carrier_for_every_link(picked)
                && self.problem.has_partners(|i| self.problem.atoms[i].valence, doubles)
            {
                if found.list.len() < self.limit {
                    found.list.push(self.describe(picked));
                } else {
                    found.skipped += 1;
                }
            }
            return;
        };
        for &option in options {
            if self.same[i].is_some_and(|j| picked[j] != option) || self.after[i].is_some_and(|j| option < picked[j]) {
                continue;
            }
            picked.push(option);
            self.descend(picked, hydrogens + u32::from(option.0), found, budget);
            picked.pop();
        }
    }

    fn describe(&self, picked: &[(u8, u8)]) -> Combination {
        let mut choices = Vec::new();
        for (atom, &(h, y)) in self.problem.atoms.iter().zip(picked) {
            let mut said = Vec::new();
            if atom.hydrogens.len() > 1 {
                said.push(match h {
                    0 => atom.element.clone(),
                    1 => format!("{}H", atom.element),
                    n => format!("{}H{n}", atom.element),
                });
            }
            if atom.hybrid.len() > 1 {
                said.push(["sp", "sp2", "sp3"][usize::from(y.clamp(1, 3)) - 1].to_owned());
            }
            if !said.is_empty() {
                choices.push(format!("{}: {}", atom.label, said.join(" ")));
            }
        }
        Combination {
            assignment: Assignment {
                hydrogens: picked.iter().map(|p| p.0).collect(),
                hybrid: picked.iter().map(|p| p.1).collect(),
            },
            choices,
            valences: Vec::new(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    pub fn atom(element: &str, hydrogens: &[u8], hybrid: &[u8]) -> AtomSpec {
        AtomSpec {
            element: element.into(),
            label: element.into(),
            shift: None,
            hydrogens: hydrogens.to_vec(),
            hybrid: hybrid.to_vec(),
            charge: 0,
            valence: None,
            or_valences: Vec::new(),
            class: None,
        }
    }

    #[test]
    fn decided_problem_has_one_combination_without_choices() {
        let problem = Problem {
            atoms: vec![atom("C", &[3], &[3]), atom("C", &[1], &[2]), atom("O", &[0], &[2])],
            hydrogens: Some(4),
            ..Problem::default()
        };
        let found = problem.combinations(10);
        assert_eq!(found.list.len(), 1);
        assert!(found.list[0].choices.is_empty());
    }

    #[test]
    fn formula_and_parity_prune() {
        // C2H4O2 with one carbon open between CH2 and CH3, oxygens open: acetic acid pattern, methyl formate pattern ...
        let problem = Problem {
            atoms: vec![
                atom("C", &[2, 3], &[3]),
                atom("C", &[0, 1], &[2]),
                atom("O", &[0, 1], &[2, 3]),
                atom("O", &[0, 1], &[2, 3]),
            ],
            hydrogens: Some(4),
            ..Problem::default()
        };
        let found = problem.combinations(100);
        // CH3 + C + OH + O=, CH3 + CH + O + O=, CH2 + CH + OH + O=. The two oxygens are interchangeable.
        assert_eq!(found.list.len(), 3, "{:#?}", found.list);
        for c in &found.list {
            assert_eq!(c.assignment.hydrogens.iter().map(|h| u32::from(*h)).sum::<u32>(), 4);
        }
    }

    #[test]
    fn limit_counts_what_it_skips() {
        let problem = Problem { atoms: vec![atom("C", &[1, 2, 3], &[3]); 6], ..Problem::default() };
        let mut distinct = problem.clone();
        for (i, a) in distinct.atoms.iter_mut().enumerate() {
            a.shift = Some(f64::from(u8::try_from(i).unwrap()));
        }
        // 3^6 with distinguishable atoms, multisets C(8,2) = 28 with interchangeable ones.
        let all = distinct.combinations(100);
        assert_eq!(all.list.len() + all.skipped as usize, 729);
        assert_eq!(problem.combinations(100).list.len(), 28);
    }

    #[test]
    fn equivalent_atoms_choose_together() {
        let mut a = atom("C", &[1, 2], &[2, 3]);
        a.class = Some(1);
        let problem = Problem { atoms: vec![a.clone(), a], ..Problem::default() };
        assert_eq!(problem.combinations(100).list.len(), 4);
    }

    #[test]
    fn valences_with_charge() {
        assert_eq!(neighbours("N", None, 1, 3, 3), Some(1)); // R-NH3+
        assert_eq!(neighbours("O", None, -1, 0, 3), Some(1)); // R-O-
        assert_eq!(neighbours("O", None, 0, 1, 2), None); // no =O-H
        assert_eq!(neighbours("O", None, 0, 0, 2), Some(1)); // C=O
        assert_eq!(neighbours("C", None, 0, 0, 1), Some(2)); // alkyne or allene carbon
        assert_eq!(neighbours("N", None, 1, 0, 2), Some(3)); // nitro N
        assert_eq!(neighbours("S", Some(6), 0, 0, 1), Some(4)); // sulfone
    }
}
