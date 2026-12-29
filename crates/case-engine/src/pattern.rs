//! Fragments written as text: SMILES as people type it, with the part of SMARTS that a fragment can hold.
//!
//! What is not written stays open: `C` is a carbon with any number of hydrogens, `[CH3]` a methyl group.
//!
//! A fragment holds no charges. A nitro group written with them, `[N+](=O)[O-]`, is read as N(=O)=O, the way the search writes
//! it; the same holds for N-oxides, sulfoxides and their like. Any other charge is refused: left out in silence, it would change
//! what the fragment says, and `CC(=O)[O-]` would be in every ester.

use crate::formula::{group, is_known_element};
use crate::graph::AROMATIC;
use crate::problem::FragmentAtom;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub atoms: Vec<FragmentAtom>,
    /// Pairs of atom positions with the bond order, 0 for any, 4 for part of an aromatic ring.
    pub bonds: Vec<(usize, usize, u8)>,
    /// What the text says and a fragment does not hold.
    pub ignored: Vec<Ignored>,
    /// N⁺–O⁻ or its like became a double bond without charges.
    pub rewritten: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ignored {
    Stereo,
    Isotope,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    #[error("there is nothing to read")]
    Empty,
    /// `at` counts characters from 1.
    #[error("“{text}” at place {at} is not understood")]
    Unknown { text: String, at: usize },
    #[error("a bracket is not closed")]
    Open,
    #[error("ring closure {0} has no partner")]
    Ring(u32),
    #[error("it consists of separate pieces")]
    Pieces,
    /// A small letter outside a ring that is written in full.
    #[error("“{0}” stands for an atom of an aromatic ring, and the ring is missing")]
    NoRing(String),
    /// A charge that is not half of N⁺–O⁻ or its like.
    #[error("the charge in “{text}” at place {at} does not fit into a fragment")]
    Charge { text: String, at: usize },
}

fn unknown<T>(text: &str, at: usize) -> Result<T, PatternError> {
    Err(PatternError::Unknown { text: text.to_owned(), at: at + 1 })
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    pattern: Pattern,
    aromatic: Vec<bool>,
    charges: Vec<i32>,
    /// The bracket of each atom with a charge and where it stands.
    charged: Vec<(usize, String, usize)>,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let there = self.peek() == Some(c);
        self.at += usize::from(there);
        there
    }

    fn number(&mut self, most: usize) -> Option<u32> {
        let digits: String = self.chars[self.at..].iter().take(most).take_while(|c| c.is_ascii_digit()).collect();
        self.at += digits.len();
        digits.parse().ok()
    }

    fn ignore(&mut self, what: Ignored) {
        if !self.pattern.ignored.contains(&what) {
            self.pattern.ignored.push(what);
        }
    }

    /// `Cl`, `C`, `c`, `*`: the element and whether it is aromatic. In brackets every known element is allowed.
    fn element(&mut self, bracket: bool) -> Option<(Option<String>, bool)> {
        let c = self.peek()?;
        if c == '*' {
            self.at += 1;
            return Some((None, false));
        }
        let pair: String = self.chars[self.at..].iter().take(2).collect();
        let two = pair.chars().count() == 2 && pair.chars().nth(1).is_some_and(|c| c.is_ascii_lowercase());
        if two && is_known_element(&pair) && (bracket || matches!(pair.as_str(), "Cl" | "Br")) {
            self.at += 2;
            return Some((Some(pair), false));
        }
        let aromatic = matches!(c, 'b' | 'c' | 'n' | 'o' | 'p' | 's');
        let name = c.to_ascii_uppercase().to_string();
        if (aromatic || c.is_ascii_uppercase()) && name != "H" && is_known_element(&name) {
            self.at += 1;
            return Some((Some(name), aromatic));
        }
        None
    }

    fn put(&mut self, element: Option<String>, aromatic: bool, hydrogens: Vec<u8>, hybrid: Vec<u8>) -> usize {
        // The oxygen of a furan or the NH of a pyrrole have no double bond; only for carbon does aromatic mean sp2.
        let flat = aromatic && element.as_deref() == Some("C") && hybrid.is_empty();
        let hybrid = if flat { vec![2] } else { hybrid };
        self.pattern.atoms.push(FragmentAtom { element, hybrid, hydrogens, is: None });
        self.aromatic.push(aromatic);
        self.charges.push(0);
        self.pattern.atoms.len() - 1
    }

    fn atom(&mut self) -> Result<usize, PatternError> {
        let start = self.at;
        if !self.eat('[') {
            let Some((element, aromatic)) = self.element(false) else {
                let text: String = self.chars[start..].iter().take(1).collect();
                return unknown(&text, start);
            };
            return Ok(self.put(element, aromatic, vec![], vec![]));
        }
        if self.number(3).is_some() {
            self.ignore(Ignored::Isotope);
        }
        let (element, aromatic) = if self.eat('#') {
            let symbol = match self.number(3) {
                Some(5) => "B",
                Some(6) => "C",
                Some(7) => "N",
                Some(8) => "O",
                Some(9) => "F",
                Some(14) => "Si",
                Some(15) => "P",
                Some(16) => "S",
                Some(17) => "Cl",
                Some(35) => "Br",
                Some(53) => "I",
                _ => return self.odd(start),
            };
            (Some(symbol.to_owned()), false)
        } else {
            match self.element(true) {
                Some(found) => found,
                None => return self.odd(start),
            }
        };
        let (mut hydrogens, mut hybrid, mut charge) = (Vec::new(), Vec::new(), 0i32);
        loop {
            match self.peek() {
                None => return Err(PatternError::Open),
                Some(']') => break,
                Some(';' | '&' | ',') => self.at += 1,
                Some('@') => {
                    self.at += 1;
                    self.ignore(Ignored::Stereo);
                }
                // `+2` and `++` are the same.
                Some(sign @ ('+' | '-')) => {
                    self.at += 1;
                    let size = self.number(1).and_then(|n| i32::try_from(n).ok()).unwrap_or(1);
                    charge += if sign == '+' { size } else { -size };
                }
                Some('H') => {
                    self.at += 1;
                    let n = self.number(1).unwrap_or(1);
                    hydrogens.push(u8::try_from(n).ok().filter(|n| *n <= 4).unwrap_or(4));
                }
                // RDKit's extension for the hybridisation.
                Some('^') => {
                    self.at += 1;
                    match self.number(1) {
                        Some(n @ 1..=3) => hybrid.push(u8::try_from(n).unwrap_or(3)),
                        _ => return self.odd(start),
                    }
                }
                // Number of an atom in a reaction.
                Some(':') => {
                    self.at += 1;
                    self.number(3);
                }
                Some(_) => return self.odd(start),
            }
        }
        self.at += 1;
        for list in [&mut hydrogens, &mut hybrid] {
            list.sort_unstable();
            list.dedup();
        }
        let atom = self.put(element, aromatic, hydrogens, hybrid);
        if charge != 0 {
            self.charges[atom] = charge;
            self.charged.push((atom, self.chars[start..self.at].iter().collect(), start + 1));
        }
        Ok(atom)
    }

    /// Turns N⁺–O⁻ and its like into double bonds. A charge that is left has no place in a fragment.
    fn settle_charges(&mut self) -> Result<(), PatternError> {
        // Which hybridisation an atom has depends on the way to write it, so one that was stated cannot be carried over.
        let plain = |atoms: &[FragmentAtom], i: usize| atoms[i].hybrid.is_empty();
        for bond in self.pattern.bonds.iter_mut().filter(|b| b.2 == 1) {
            let (plus, minus) = if self.charges[bond.0] > 0 { (bond.0, bond.1) } else { (bond.1, bond.0) };
            let element = |i: usize| self.pattern.atoms[i].element.as_deref().unwrap_or("*");
            let partners = group(element(plus), if element(plus) == "S" { 4 } else { 5 }).map_or(&[][..], |g| g.0);
            let suits = plain(&self.pattern.atoms, plus) && plain(&self.pattern.atoms, minus);
            if suits && self.charges[plus] > 0 && self.charges[minus] == -1 && partners.contains(&element(minus)) {
                self.charges[plus] -= 1;
                self.charges[minus] = 0;
                bond.2 = 2;
                self.pattern.rewritten = true;
            }
        }
        let left = self.charged.iter().find(|(atom, _, _)| self.charges[*atom] != 0);
        left.map_or(Ok(()), |(_, text, at)| Err(PatternError::Charge { text: text.clone(), at: *at }))
    }

    /// Names the whole bracket: a single character would tell nobody anything.
    fn odd<T>(&self, start: usize) -> Result<T, PatternError> {
        let rest = &self.chars[start..];
        let Some(end) = rest.iter().position(|c| *c == ']') else { return Err(PatternError::Open) };
        unknown(&rest[..=end].iter().collect::<String>(), start)
    }

    /// Order of a written bond; `None` if none is written.
    fn bond(&mut self) -> Option<u8> {
        let order = match self.peek()? {
            '-' => 1,
            '=' => 2,
            '#' => 3,
            ':' => AROMATIC,
            '~' => 0,
            '/' | '\\' => {
                self.ignore(Ignored::Stereo);
                1
            }
            _ => return None,
        };
        self.at += 1;
        Some(order)
    }

    fn join(&mut self, a: usize, b: usize, order: Option<u8>) {
        let usual = if self.aromatic[a] && self.aromatic[b] { AROMATIC } else { 1 };
        self.pattern.bonds.push((a.min(b), a.max(b), order.unwrap_or(usual)));
    }
}

/// Reads `[CH3]C(=O)O`, `c1ccccc1`, `[#6]~[CH2]`.
pub fn read(text: &str) -> Result<Pattern, PatternError> {
    let chars = text.trim().chars().collect();
    let mut r = Reader {
        chars,
        at: 0,
        pattern: Pattern::default(),
        aromatic: Vec::new(),
        charges: Vec::new(),
        charged: Vec::new(),
    };
    let mut last: Option<usize> = None;
    let mut branches: Vec<Option<usize>> = Vec::new();
    let mut rings: Vec<(u32, usize, Option<u8>)> = Vec::new();
    while let Some(c) = r.peek() {
        let start = r.at;
        match c {
            '(' if last.is_some() => {
                r.at += 1;
                branches.push(last);
                continue;
            }
            ')' => {
                r.at += 1;
                match branches.pop() {
                    Some(before) => last = before,
                    None => return unknown(")", start),
                }
                continue;
            }
            '.' => return Err(PatternError::Pieces),
            _ => {}
        }
        let order = r.bond();
        let digit = r.peek().is_some_and(|c| c.is_ascii_digit() || c == '%');
        if let (true, Some(here)) = (digit, last) {
            let number = if r.eat('%') { r.number(2) } else { r.number(1) };
            let Some(number) = number else { return unknown("%", start) };
            match rings.iter().position(|(n, _, _)| *n == number) {
                Some(i) => {
                    let (_, there, before) = rings.remove(i);
                    if there == here {
                        return unknown(&number.to_string(), start);
                    }
                    r.join(there, here, order.or(before));
                }
                None => rings.push((number, here, order)),
            }
            continue;
        }
        if order.is_some() && (last.is_none() || r.peek().is_none()) {
            return unknown(&c.to_string(), start);
        }
        let atom = r.atom()?;
        if let Some(before) = last {
            r.join(before, atom, order);
        }
        last = Some(atom);
    }
    if !branches.is_empty() {
        return Err(PatternError::Open);
    }
    if let Some((number, _, _)) = rings.first() {
        return Err(PatternError::Ring(*number));
    }
    if r.pattern.atoms.is_empty() {
        return Err(PatternError::Empty);
    }
    // Between two aromatic rings, as in biphenyl, lies a single bond.
    let bonds = r.pattern.bonds.clone();
    for (k, bond) in r.pattern.bonds.iter_mut().enumerate().filter(|(_, b)| b.2 == AROMATIC) {
        if !is_in_ring(&bonds, k) {
            bond.2 = 1;
        }
    }
    let in_ring = |i: usize| r.pattern.bonds.iter().any(|b| b.2 == AROMATIC && (b.0 == i || b.1 == i));
    if let Some(alone) = (0..r.aromatic.len()).find(|i| r.aromatic[*i] && !in_ring(*i)) {
        let element = r.pattern.atoms[alone].element.clone().unwrap_or_default();
        return Err(PatternError::NoRing(element.to_lowercase()));
    }
    r.settle_charges()?;
    Ok(r.pattern)
}

/// Whether the ends of a bond are connected without it.
fn is_in_ring(bonds: &[(usize, usize, u8)], bond: usize) -> bool {
    let (start, end, _) = bonds[bond];
    let mut reached = vec![start];
    let mut next = 0;
    while let Some(&at) = reached.get(next) {
        next += 1;
        for (_, &(a, b, _)) in bonds.iter().enumerate().filter(|(k, _)| *k != bond) {
            for (from, to) in [(a, b), (b, a)] {
                if from == at && !reached.contains(&to) {
                    reached.push(to);
                }
            }
        }
    }
    reached.contains(&end)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn short(text: &str) -> String {
        let p = read(text).unwrap();
        let atoms: Vec<String> = p
            .atoms
            .iter()
            .map(|a| format!("{}{:?}{:?}", a.element.as_deref().unwrap_or("*"), a.hybrid, a.hydrogens))
            .collect();
        format!("{} {:?}", atoms.join(" "), p.bonds).replace("[]", "")
    }

    #[test]
    fn what_is_not_written_stays_open() {
        assert_eq!(short("CC(=O)O"), "C C O O [(0, 1, 1), (1, 2, 2), (1, 3, 1)]");
        assert_eq!(short("[CH3][C;H1,H2]~*"), "C[3] C[1, 2] * [(0, 1, 1), (1, 2, 0)]");
        assert_eq!(short("[#6^2]#[Cl]"), "C[2] Cl [(0, 1, 3)]");
    }

    #[test]
    fn rings_and_aromatic_atoms() {
        assert_eq!(short("C1CC1"), "C C C [(0, 1, 1), (1, 2, 1), (0, 2, 1)]");
        let benzene = read("c1ccccc1").unwrap();
        assert!(benzene.atoms.iter().all(|a| a.hybrid == [2]) && benzene.bonds.iter().all(|b| b.2 == AROMATIC));
        assert_eq!(benzene.bonds.len(), 6);
        // The oxygen of furan has no double bond, and the substituent hangs on a single one.
        assert_eq!(
            short("Cc1cocc1"),
            "C C[2] C[2] O C[2] C[2] [(0, 1, 1), (1, 2, 4), (2, 3, 4), (3, 4, 4), (4, 5, 4), (1, 5, 4)]"
        );
        // Biphenyl: the bond between the rings is a single one.
        assert_eq!(read("c1ccccc1c1ccccc1").unwrap().bonds.iter().filter(|b| b.2 == 1).count(), 1);
        assert_eq!(read("C%12CCC=%12").unwrap().bonds.last(), Some(&(0, 3, 2)));
    }

    #[test]
    fn what_a_fragment_does_not_hold_is_named() {
        assert_eq!(read("C/C=C/[C@@H](O)[13CH3]").unwrap().ignored, [Ignored::Stereo, Ignored::Isotope]);
    }

    #[test]
    fn charges_become_double_bonds_or_are_refused() {
        let same = |charged: &str, plain: &str| {
            let (a, b) = (read(charged).unwrap(), read(plain).unwrap());
            assert!((&a.atoms, &a.bonds) == (&b.atoms, &b.bonds) && a.ignored.is_empty(), "{charged}: {a:?}");
            assert!(a.rewritten && !b.rewritten, "{charged}");
        };
        same("C[N+](=O)[O-]", "CN(=O)=O");
        same("C[N+]([O-])=O", "CN(=O)=O");
        same("[O-][N+](C)(C)C", "O=N(C)(C)C");
        same("C[S+]([O-])C", "CS(=O)C");
        same("C[S+2]([O-])([O-])C", "CS(=O)(=O)C");
        same("C[S++]([O-])([O-])C", "CS(=O)(=O)C");
        same("C[S+]([NH-])C", "CS(=[NH])C");
        same("C[P+](C)(C)[O-]", "CP(C)(C)=O");
        same("c1cc[n+]([O-])cc1", "c1ccn(=O)cc1");
        let refused = |text: &str, bracket: &str, at: usize| {
            assert_eq!(read(text).unwrap_err(), PatternError::Charge { text: bracket.into(), at }, "{text}");
        };
        refused("CC(=O)[O-]", "[O-]", 7);
        refused("C[N+](C)(C)C", "[N+]", 2);
        refused("CN=[N+]=[N-]", "[N+]", 4);
        refused("C[N+](=O)O", "[N+]", 2);
        refused("[CH2-][P+](C)(C)C", "[CH2-]", 1);
        refused("C[S+2]([O-])C", "[S+2]", 2);
        refused("C[N^2+](=O)[O-]", "[N^2+]", 2);
    }

    #[test]
    fn nonsense_is_refused_with_its_place() {
        let bad = |text: &str| read(text).unwrap_err();
        assert_eq!(bad("  "), PatternError::Empty);
        assert_eq!(bad("CC(C"), PatternError::Open);
        assert_eq!(bad("C[CH2"), PatternError::Open);
        assert_eq!(bad("C1CC"), PatternError::Ring(1));
        assert_eq!(bad("CC.O"), PatternError::Pieces);
        assert_eq!(bad("cC=O"), PatternError::NoRing("c".into()));
        assert_eq!(bad("Ccc"), PatternError::NoRing("c".into()));
        assert_eq!(bad("CX"), PatternError::Unknown { text: "X".into(), at: 2 });
        assert_eq!(bad("C[$(CO)]"), PatternError::Unknown { text: "[$(CO)]".into(), at: 2 });
        assert_eq!(bad("CC)"), PatternError::Unknown { text: ")".into(), at: 3 });
        for text in ["=C", "C=", "C11", "[C", "(C)", "1CC1", "C[R2]", "[Xe]", "é", "[H]"] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
