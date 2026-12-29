//! Writing LSD input files.

use crate::engine::{Input, Line, Unable};
use crate::formula::{group, is_known_element};
use crate::problem::{
    Assignment, AtomSet, AtomSpec, BondSpec, Count, FragmentAtom, FragmentSpec, LinkKind, LinkSpec, Problem,
};
use std::collections::BTreeMap;

/// Limits of LSD 3.5.3. The manual says 20 lists; the program takes 19 (`docs/dev/lsd-behaviour.md`).
const MOST_ATOMS: usize = 99;
const MOST_LINKS: usize = 100;
const MOST_LISTS: usize = 19;
pub(super) const MOST_COMMANDS: usize = 300;
/// Carbons whose shifts differ by more than this, in ppm, are not equivalent.
const SAME_SHIFT: f64 = 0.2;
/// More than any way through a molecule LSD can take.
const MAX_LENGTH: u8 = 100;
pub(super) const MOST_IN_SET: usize = 4;

struct Writer<'a> {
    problem: &'a Problem,
    hydrogens: &'a [u8],
    hybrid: &'a [u8],
    lines: Vec<Line>,
    files: BTreeMap<String, String>,
    weakened: Vec<String>,
    lists: Vec<(String, usize)>,
    /// Atoms that need a correlation that says nothing, see [`Writer::told_apart`].
    apart: Vec<usize>,
}

/// Writes the input for one combination of the open alternatives.
pub fn write(problem: &Problem, assignment: &Assignment, max_solutions: u32) -> Input {
    let mut w = Writer {
        problem,
        hydrogens: &assignment.hydrogens,
        hybrid: &assignment.hybrid,
        lines: Vec::new(),
        files: BTreeMap::new(),
        weakened: Vec::new(),
        lists: Vec::new(),
        apart: Vec::new(),
    };
    w.apart = w.told_apart();
    w.say("; written by Ailsa-Desk", "");
    for (i, atom) in problem.atoms.iter().enumerate() {
        let symbol = symbol(&atom.element, atom.valence);
        let charge = if atom.charge == 0 { String::new() } else { format!(" {}", atom.charge) };
        let shift = atom.shift.map(|s| format!(" {s:.2}")).unwrap_or_default();
        w.say(
            &format!(
                "MULT {} {symbol} {} {}{charge} ; {}{shift}",
                i + 1,
                assignment.hybrid.get(i).copied().unwrap_or(3),
                assignment.hydrogens.get(i).copied().unwrap_or(0),
                clean(&atom.label),
            ),
            &format!("atom:{i}"),
        );
    }
    // Every assignment of the signals is kept: the comparison with the shifts needs them, and so do the checks.
    w.say("DUPL 1", "");
    w.say(&format!("MAXS {max_solutions}"), "max_solutions");
    if !problem.bredt {
        w.say("BRUL 0", "bredt");
    }
    for i in 0..problem.atoms.len() {
        if w.carries(i) {
            w.say(&format!("HSQC {} {}", i + 1, i + 1), &format!("atom:{i}"));
        }
    }
    w.links();
    for (i, bond) in problem.bonds.iter().enumerate() {
        // LSD rejects a bond stated twice.
        let ends = |b: &BondSpec| (b.a.min(b.b), b.a.max(b.b));
        if problem.bonds[..i].iter().any(|b| ends(b) == ends(bond)) {
            continue;
        }
        w.say(&format!("BOND {} {}", bond.a + 1, bond.b + 1), &bond.id);
    }
    w.groups();
    w.rules();
    w.filters();
    for line in problem.extra_lsd.lines().filter(|l| !l.trim().is_empty()) {
        w.say(line.trim_end(), "extra");
    }
    w.say("EXIT", "");
    Input { lines: w.lines, files: w.files, weakened: w.weakened }
}

fn symbol(element: &str, valence: Option<u8>) -> String {
    format!("{element}{}", valence.map(|v| v.to_string()).unwrap_or_default())
}

/// Why LSD cannot take the atoms of a problem, or `None` if it can.
pub(super) fn unknown_atom(problem: &Problem) -> Option<Unable> {
    const SPECIAL: [(&str, u8); 4] = [("N", 5), ("P", 5), ("S", 4), ("S", 6)];
    if problem.atoms.len() > MOST_ATOMS {
        return Some(Unable::TooManyAtoms { most: MOST_ATOMS, has: problem.atoms.len() });
    }
    let known = |a: &&AtomSpec| match a.valence {
        Some(v) => SPECIAL.contains(&(a.element.as_str(), v)),
        None => is_known_element(&a.element) && a.element != "H",
    };
    let odd = problem.atoms.iter().find(|a| !known(a))?;
    Some(Unable::UnknownElement { element: odd.element.clone(), bonds: odd.valence, label: odd.label.clone() })
}

/// An atom with more bonds than LSD has places for neighbours: four. It takes N and P with five bonds only with a double bond
/// (error 215), S with six only with two of them (error 216).
pub(super) fn impossible_atom(problem: &Problem, assignment: &Assignment) -> Option<Unable> {
    let mut atoms = problem.atoms.iter().zip(&assignment.hybrid);
    let (odd, _) = atoms.find(|(a, y)| match a.valence {
        Some(5) => **y == 3,
        Some(6) => **y > 1,
        _ => false,
    })?;
    let (element, label) = (odd.element.clone(), odd.label.clone());
    Some(Unable::WithoutDoubleBonds { element, bonds: odd.valence?, label })
}

/// Why the entries cannot be told without losing structures, or `None` if they can.
pub(super) fn cannot_tell_apart(problem: &Problem, assignment: &Assignment) -> Option<Unable> {
    let w = Writer {
        problem,
        hydrogens: &assignment.hydrogens,
        hybrid: &assignment.hybrid,
        lines: Vec::new(),
        files: BTreeMap::new(),
        weakened: Vec::new(),
        lists: Vec::new(),
        apart: Vec::new(),
    };
    if assignment.hydrogens.is_empty() {
        // Nothing is decided: there is no combination of the alternatives, and that is the better thing to say.
        return None;
    }
    let lost = w.told_apart().into_iter().find(|i| w.partner(*i).is_none())?;
    Some(Unable::EqualAtoms { label: problem.atoms[lost].label.clone() })
}

/// The longest reach of a link if LSD needs an exception for it. It takes a COSY link of up to four bonds as it stands.
pub(super) fn beyond(link: &LinkSpec) -> Option<u8> {
    let plain = if link.kind == LinkKind::Cosy { 4 } else { link.kind.usual_reach().1 };
    link.reach.map(|(_, to)| to).filter(|to| *to > plain)
}

/// Whether a link that says "a proton on one of these" says it of each of them: they are all the atoms of one class, and what
/// takes one of them to the place of another leaves the atoms on the other side among themselves. In propane-1,3-diol the
/// symmetry that exchanges the oxygens exchanges their carbons, too: a proton on O1 or O2 two bonds from C1 is not one on each.
///
/// The other atoms of that kind may be equivalent without anybody having said so. Only a shift of its own tells that an atom is not.
pub(super) fn holds_for_each(problem: &Problem, hydrogens: &[u8], hybrid: &[u8], link: &LinkSpec) -> bool {
    let atoms = &problem.atoms;
    let class = link.b.first().and_then(|i| atoms.get(*i)).and_then(|a| a.class);
    let whole = class.is_some() && atoms.iter().enumerate().all(|(i, a)| (a.class == class) == link.b.contains(&i));
    let same_kind = |i: usize, j: usize| {
        let (a, b) = (&atoms[i], &atoms[j]);
        (&a.element, a.valence, a.charge, hydrogens.get(i), hybrid.get(i))
            == (&b.element, b.valence, b.charge, hydrogens.get(j), hybrid.get(j))
    };
    let apart = |i: usize, j: usize| {
        let far = |(a, b): (f64, f64)| (a - b).abs() > SAME_SHIFT;
        (atoms[i].class.is_none() || atoms[i].class != atoms[j].class)
            && atoms[i].shift.zip(atoms[j].shift).is_some_and(far)
    };
    let outside = || (0..atoms.len()).filter(|j| !link.a.contains(j));
    whole && link.a.iter().filter(|i| **i < atoms.len()).all(|i| outside().all(|j| !same_kind(*i, j) || apart(*i, j)))
}

/// Comments must not contain characters LSD or outlsd react to.
fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_graphic() && !matches!(c, '#' | ';' | '"') { c } else { '_' }).collect()
}

impl Writer<'_> {
    fn say(&mut self, text: &str, from: &str) {
        self.lines.push(Line { text: text.to_owned(), from: from.to_owned() });
    }

    /// A comment for whoever reads the input: what LSD is not told exactly and the app checks on the finished structures.
    fn note(&mut self, id: &str, words: &str) {
        self.say(&format!("; {}: {words}", clean(id)), id);
    }

    fn carries(&self, atom: usize) -> bool {
        self.hydrogens.get(atom).is_some_and(|h| *h > 0)
    }

    /// The reach LSD is told for a COSY link under the general tolerance. ELIM does not cover COSY: LSD turns such a link
    /// into a bond while reading. So each of them gets the longer reach, and the check counts how many use it.
    fn loosened(&self, link: &LinkSpec) -> Option<(u8, u8)> {
        let (from, to) = link.kind.usual_reach();
        let longer = self.problem.long_range > 0 && self.problem.long_range_reach > to;
        (link.kind == LinkKind::Cosy && link.reach.is_none() && longer).then_some((from, self.problem.long_range_reach))
    }

    /// The reach LSD is told for an HMBC link while others have a longer one. A stated range is never exceeded, so the
    /// exceptions stay with the links they are meant for.
    fn stated(&self, link: &LinkSpec) -> Option<(u8, u8)> {
        let longer = !self.apart.is_empty() || self.problem.links.iter().any(|l| l.used && beyond(l).is_some());
        let others = self.problem.long_range == 0 && longer;
        (link.kind == LinkKind::Hmbc && others).then(|| link.kind.usual_reach())
    }

    /// Lines for one link, or `None` if LSD has no words for it.
    fn link(&self, link: &LinkSpec) -> Option<Vec<String>> {
        let command = match link.kind {
            LinkKind::OneBond => return Some(Vec::new()), // follows from MULT and HSQC
            LinkKind::Hmbc => "HMBC",
            LinkKind::Cosy => "COSY",
        };
        let a: Vec<usize> =
            link.a.iter().copied().filter(|i| link.kind != LinkKind::Cosy || self.carries(*i)).collect();
        let b: Vec<usize> = link.b.iter().copied().filter(|i| self.carries(*i)).collect();
        let mut reach = link.reach.or_else(|| self.loosened(link)).or_else(|| self.stated(link));
        if let (LinkKind::Cosy, Some((from, to))) = (link.kind, reach) {
            // Protons on two atoms are three bonds apart at least, and LSD refuses to hear of two.
            if to < 3 {
                return None;
            }
            reach = Some((from.max(3), to));
        }
        let reach = reach.map(|(from, to)| format!(" {from} {to}")).unwrap_or_default();
        let set = |side: &[usize]| match side {
            [one] => (one + 1).to_string(),
            many => format!("({})", many.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(" ")),
        };
        let fits = |side: &[usize]| !side.is_empty() && side.len() <= MOST_IN_SET;
        // LSD refuses an atom that correlates with itself; as one of several possible partners it is none.
        let a: Vec<usize> = if let [b] = b[..] { a.into_iter().filter(|a| *a != b).collect() } else { a };
        let b: Vec<usize> = if let [a] = a[..] { b.into_iter().filter(|b| *b != a).collect() } else { b };
        if b.len() == 1 && fits(&a) {
            return Some(vec![format!("{command} {} {}{reach}", set(&a), b[0] + 1)]);
        }
        // The second place takes one proton only. For COSY the two sides can be exchanged.
        if link.kind == LinkKind::Cosy && a.len() == 1 && fits(&b) {
            return Some(vec![format!("{command} {} {}{reach}", set(&b), a[0] + 1)]);
        }
        if fits(&a) && holds_for_each(self.problem, self.hydrogens, self.hybrid, link) {
            let lines = b.iter().map(|b| {
                let others: Vec<usize> = a.iter().copied().filter(|a| a != b).collect();
                (!others.is_empty()).then(|| format!("{command} {} {}{reach}", set(&others), b + 1))
            });
            return lines.collect();
        }
        None
    }

    /// More bonds than there can be between a proton and an atom.
    fn farthest(&self) -> u8 {
        u8::try_from(self.problem.atoms.len() + 1).unwrap_or(MAX_LENGTH).clamp(4, MAX_LENGTH)
    }

    /// An atom with a proton, other than this one.
    fn partner(&self, atom: usize) -> Option<usize> {
        (0..self.problem.atoms.len()).find(|i| *i != atom && self.carries(*i))
    }

    /// Equal atoms that an entry tells apart. Two ether oxygens without correlations are the same to LSD, and of the ways to
    /// exchange them it lists one. If a rule then names one of them, structures are missing: "C1 has O5 as its neighbour"
    /// gives nothing where "C1 has O4" gives three. An atom with a correlation is no longer taken for another one.
    /// Carbons are always told apart (`CCLA 0`, the default).
    fn told_apart(&self) -> Vec<usize> {
        let atoms = &self.problem.atoms;
        // What LSD goes by.
        let kind = |i: usize| {
            (&atoms[i].element, atoms[i].valence, atoms[i].charge, self.hydrogens.get(i), self.hybrid.get(i))
        };
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in (0..atoms.len()).filter(|i| atoms[*i].element != "C") {
            match groups.iter_mut().find(|g| kind(g[0]) == kind(i)) {
                Some(group) => group.push(i),
                None => groups.push(vec![i]),
            }
        }
        groups.retain(|g| g.len() > 1);
        if groups.is_empty() {
            return Vec::new();
        }
        let sides = self.sides();
        let mut apart = Vec::new();
        for group in groups {
            // Atoms that every entry treats alike may stay together.
            let mut alike: Vec<Vec<usize>> = Vec::new();
            for i in group {
                let same = |j: usize| sides.iter().all(|side| side.contains(&i) == side.contains(&j));
                match alike.iter_mut().find(|a| same(a[0])) {
                    Some(list) => list.push(i),
                    None => alike.push(vec![i]),
                }
            }
            // One lot needs no mark: it is what is left.
            let largest = (0..alike.len()).rev().max_by_key(|k| alike[*k].len());
            apart.extend(alike.into_iter().enumerate().filter(|(k, _)| Some(*k) != largest).flat_map(|(_, list)| list));
        }
        apart.sort_unstable();
        apart
    }

    /// The lists of atoms in entries that do not make LSD tell its atoms apart by themselves, as bonds and correlations do.
    fn sides(&self) -> Vec<Vec<usize>> {
        let mut sides: Vec<Vec<usize>> = Vec::new();
        for rule in &self.problem.rules {
            sides.push(rule.atoms.clone());
            if let AtomSet::Atoms(of) = &rule.of {
                sides.push(of.clone());
            }
        }
        // Two of three equal oxygens are equivalent by symmetry: which two, is the question.
        sides.extend(self.problem.classes().into_iter().map(|(_, atoms)| atoms));
        let parts = self.problem.fragments.iter().flat_map(|f| &f.atoms);
        sides.extend(parts.filter_map(|a| a.is).map(|i| vec![i]));
        // A correlation LSD cannot be told is only looked at afterwards.
        for link in self.problem.links.iter().filter(|l| l.used && self.link(l).is_none()) {
            sides.extend([link.a.clone(), link.b.clone()]);
        }
        // Numbers in lines written by hand may be atoms.
        let words = self.problem.extra_lsd.split(|c: char| !c.is_ascii_alphanumeric());
        sides.extend(words.filter_map(|w| w.parse::<usize>().ok()?.checked_sub(1)).map(|i| vec![i]));
        sides
    }

    fn links(&mut self) {
        let used: Vec<&LinkSpec> = self.problem.links.iter().filter(|l| l.used).collect();
        let tolerance = u32::from(self.problem.long_range);
        let mut written = 0;
        let mut longest = if tolerance > 0 { self.problem.long_range_reach.max(4) } else { 0 };
        let mut exceptions = 0;
        for atom in self.apart.clone() {
            let Some(partner) = self.partner(atom) else { continue };
            let to = self.farthest();
            let id = format!("atom:{atom}");
            self.say(&format!("HMBC {} {} 2 {to}", atom + 1, partner + 1), &id);
            self.note(&id, "says nothing; LSD would take this atom for another one of its kind");
            written += 1;
            exceptions += 1;
            longest = longest.max(to);
        }
        // Equivalent protons get a line each, and each line needs an exception of its own.
        let mut most_lines = 1;
        for link in used {
            let lines = self.link(link);
            match lines {
                Some(lines) if written + lines.len() <= MOST_LINKS => {
                    written += lines.len();
                    let mut remark = None;
                    let count = u32::try_from(lines.len()).unwrap_or(1);
                    if let Some(to) = beyond(link) {
                        // Without ELIM a longer reach is cut without a message, and each link beyond the usual one uses
                        // up one exception. ELIM counts bonds as in an HMBC correlation, COSY gets one more.
                        exceptions += count;
                        longest = longest.max(if link.kind == LinkKind::Cosy { to.saturating_sub(1) } else { to });
                        if tolerance > 0 {
                            // LSD may spend the exception on another link.
                            self.weakened.push(link.id.clone());
                            remark = Some("LSD may spend this exception on another correlation; checked afterwards");
                        }
                    } else if self.loosened(link).is_some() {
                        self.weakened.push(link.id.clone());
                        remark = Some("longer than usual only if the general tolerance allows it; checked afterwards");
                    } else if link.reach.is_none() && link.kind == LinkKind::Hmbc {
                        most_lines = most_lines.max(count);
                    }
                    for line in lines {
                        self.say(&line, &link.id);
                    }
                    if let Some(remark) = remark {
                        self.note(&link.id, remark);
                    }
                }
                _ => {
                    self.note(&link.id, "cannot be expressed here; checked afterwards");
                    self.weakened.push(link.id.clone());
                }
            }
        }
        exceptions += tolerance * most_lines;
        if exceptions > 0 {
            self.say(&format!("ELIM {exceptions} {longest}"), "long_range");
        }
        self.weakened.extend(self.problem.classes().into_iter().map(|(class, _)| format!("equivalent:{class}")));
    }

    /// Number of a list with this definition (`ELEM * O`), creating it if necessary.
    fn list(&mut self, definition: &str, from: &str) -> Option<usize> {
        if let Some((_, n)) = self.lists.iter().find(|(d, _)| d == definition) {
            return Some(*n);
        }
        if self.lists.len() >= MOST_LISTS {
            return None;
        }
        let n = self.lists.len() + 1;
        self.lists.push((definition.to_owned(), n));
        self.say(&definition.replace('*', &format!("L{n}")), from);
        Some(n)
    }

    /// An unusual number of bonds stands for a group with double bonds to certain elements. LSD can be told that there are such
    /// neighbours, not that the double bonds lead there; the check sees to that.
    fn groups(&mut self) {
        for (i, atom) in self.problem.atoms.iter().enumerate() {
            let Some((partners, least)) = atom.valence.and_then(|v| group(&atom.element, v)) else { continue };
            let all: Vec<String> = (0..self.problem.atoms.len())
                .filter(|j| *j != i && partners.contains(&self.problem.atoms[*j].element.as_str()))
                .map(|j| (j + 1).to_string())
                .collect();
            let from = format!("atom:{i}");
            if all.is_empty() {
                self.note(&from, "nothing here the double bonds of this atom could lead to; checked afterwards");
            } else if let Some(l) = self.list(&format!("LIST * {}", all.join(" ")), &from) {
                self.say(&format!("PROP {} {least} L{l} +", i + 1), &from);
            }
        }
    }

    fn rules(&mut self) {
        for rule in &self.problem.rules {
            let numbers = |list: &[usize]| list.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(" ");
            let of = match &rule.of {
                AtomSet::Atoms(list) => format!("LIST * {}", numbers(list)),
                AtomSet::Element(e) => format!("ELEM * {e}"),
                AtomSet::Hybrid(1) => "SP   *".into(),
                AtomSet::Hybrid(h) => format!("SP{h}  *"),
                AtomSet::CarbonWithHydrogens(0) => "QUAT *".into(),
                AtomSet::CarbonWithHydrogens(1) => "CH   *".into(),
                AtomSet::CarbonWithHydrogens(n) => format!("CH{n}  *"),
            };
            // An element symbol covers only atoms of usual valence; name the atoms instead.
            let of = match &rule.of {
                AtomSet::Element(e) if self.problem.atoms.iter().any(|a| a.element == *e && a.valence.is_some()) => {
                    let all: Vec<usize> =
                        (0..self.problem.atoms.len()).filter(|i| self.problem.atoms[*i].element == *e).collect();
                    format!("LIST * {}", numbers(&all))
                }
                _ => of,
            };
            let (n, sign) = match (rule.count, rule.n) {
                (Count::AtLeast, 0) => continue,
                (Count::AtLeast, n) => (n, " +"),
                (Count::AtMost, n) => (n, " -"),
                // A plain 0 means "all" to LSD.
                (Count::Exactly, 0) => (0, " -"),
                (Count::Exactly, n) => (n, ""),
            };
            // LSD refuses an empty list. Of nothing there are always at most n and never at least one.
            if !self.has_member(&rule.of) {
                if n > 0 && rule.count != Count::AtMost {
                    self.weakened.push(rule.id.clone());
                    self.note(&rule.id, "no atom of this kind here, which LSD cannot be told; checked afterwards");
                }
                continue;
            }
            let Some(l) = self.list(&of, &rule.id) else {
                self.weakened.push(rule.id.clone());
                self.note(&rule.id, "LSD has no list left for this rule; checked afterwards");
                continue;
            };
            for atom in &rule.atoms {
                self.say(&format!("PROP {} {n} L{l}{sign}", atom + 1), &rule.id);
            }
        }
    }

    fn has_member(&self, set: &AtomSet) -> bool {
        (0..self.problem.atoms.len()).any(|i| match set {
            AtomSet::Atoms(list) => list.contains(&i),
            AtomSet::Element(e) => self.problem.atoms[i].element == *e,
            AtomSet::Hybrid(h) => self.hybrid.get(i) == Some(h),
            AtomSet::CarbonWithHydrogens(n) => self.problem.atoms[i].element == "C" && self.hydrogens.get(i) == Some(n),
        })
    }

    /// Whether an atom of the problem has what a part of a fragment asks for.
    fn can_be(&self, part: &FragmentAtom, atom: usize) -> bool {
        let fits = |wanted: &[u8], has: &[u8]| wanted.is_empty() || has.get(atom).is_some_and(|h| wanted.contains(h));
        let element = self.problem.atoms.get(atom).map(|a| &a.element);
        part.element.as_ref().is_none_or(|e| Some(e) == element)
            && fits(&part.hydrogens, self.hydrogens)
            && (self.depends_on_drawing(part) || fits(&part.hybrid, self.hybrid))
    }

    /// Whether the hybridisation a part of a fragment asks for depends on how the structure is written: the nitrogen of a nitro
    /// group is sp2 with charges and sp without. LSD knows one of the two.
    fn depends_on_drawing(&self, part: &FragmentAtom) -> bool {
        let both_ways = |a: &AtomSpec| a.charge != 0 || (a.element == "N" && a.valence == Some(5));
        !part.hybrid.is_empty()
            && part.element.as_ref().is_none_or(|e| matches!(e.as_str(), "N" | "O" | "P" | "S"))
            && self.problem.atoms.iter().any(both_ways)
    }

    /// LSD's symbol for all atoms of an element: `P5` if that is their valence, `None` if they differ in it.
    fn symbol(&self, element: &str) -> Option<String> {
        let mut found = self.problem.atoms.iter().filter(|a| a.element == element).map(|a| a.valence);
        let first = found.next().flatten();
        found.all(|v| v == first).then(|| symbol(element, first))
    }

    fn filters(&mut self) {
        let mut terms = Vec::new();
        let mut number = 1;
        for size in &self.problem.forbidden_rings {
            let name = format!("ring{size}");
            self.files.insert(name.clone(), ring_file(*size));
            self.say(&format!("DEFF F{number} \"{name}\""), &format!("ring:{size}"));
            terms.push(format!("NOT F{number}"));
            number += 1;
        }
        for fragment in &self.problem.fragments {
            // LSD knows neither bond orders nor resonance in a fragment. For a required fragment that is a weaker
            // statement and fine; for a forbidden one it would forbid too much.
            let orders = fragment.bonds.iter().any(|b| b.2 != 0);
            // A single sub-atom matches every structure, whatever its element.
            let single = fragment.bonds.is_empty();
            // An element with atoms of different valence has no common symbol; "any atom" is the weaker statement then.
            let symbols: Vec<Option<String>> =
                fragment.atoms.iter().map(|a| a.element.as_ref().and_then(|e| self.symbol(e))).collect();
            let mut told = fragment.clone();
            for part in told.atoms.iter_mut().filter(|a| self.depends_on_drawing(a)) {
                part.hybrid.clear();
            }
            let vague = told != *fragment
                || fragment.atoms.iter().zip(&symbols).any(|(a, s)| a.element.is_some() && s.is_none());
            // Told which atom a part of the fragment is, LSD does not ask any more whether it can be, nor whether another
            // part is that atom already.
            let named: Vec<usize> = fragment.atoms.iter().filter_map(|a| a.is).collect();
            let twice = named.iter().enumerate().any(|(k, i)| named[..k].contains(i));
            let impossible = twice || fragment.atoms.iter().any(|a| a.is.is_some_and(|i| !self.can_be(a, i)));
            if impossible && !fragment.required {
                self.note(&fragment.id, "cannot occur with these atoms");
                continue;
            }
            if orders || single || vague || impossible {
                self.weakened.push(fragment.id.clone());
                if !fragment.required || single {
                    self.note(&fragment.id, "a fragment LSD would misunderstand; checked afterwards");
                    continue;
                }
                let what = match (orders, vague) {
                    (true, _) => "bond orders",
                    (_, true) => "what each of its atoms is",
                    _ => "that its atoms cannot be these",
                };
                self.note(&fragment.id, &format!("LSD is not told {what}; checked afterwards"));
            }
            let name = format!("fragment_{}", clean(&fragment.id));
            self.files.insert(name.clone(), fragment_file(&told, &symbols));
            self.say(&format!("DEFF F{number} \"{name}\""), &fragment.id);
            terms.push(format!("{}F{number}", if fragment.required { "" } else { "NOT " }));
            number += 1;
        }
        if !terms.is_empty() {
            self.say(&format!("FEXP \"{}\"", terms.join(" AND ")), "");
        }
    }
}

pub(super) fn ring_file(size: u8) -> String {
    let mut text = format!("; a ring of {size} atoms\n");
    for i in 1..=size {
        text.push_str(&format!("SSTR S{i} A (1 2 3) (0 1 2 3)\n"));
    }
    for i in 1..=size {
        text.push_str(&format!("LINK S{i} S{}\n", i % size + 1));
    }
    text
}

fn fragment_file(fragment: &FragmentSpec, symbols: &[Option<String>]) -> String {
    let set = |values: &[u8], all: &str| match values {
        [] => all.to_owned(),
        [one] => one.to_string(),
        many => format!("({})", many.iter().map(u8::to_string).collect::<Vec<_>>().join(" ")),
    };
    let mut text = String::new();
    for (i, (atom, symbol)) in fragment.atoms.iter().zip(symbols).enumerate() {
        text.push_str(&format!(
            "SSTR S{} {} {} {}\n",
            i + 1,
            symbol.as_deref().unwrap_or("A"),
            set(&atom.hybrid, "(1 2 3)"),
            set(&atom.hydrogens, "(0 1 2 3)")
        ));
    }
    for (a, b, _) in &fragment.bonds {
        text.push_str(&format!("LINK S{} S{}\n", a + 1, b + 1));
    }
    for (i, atom) in fragment.atoms.iter().enumerate() {
        if let Some(is) = atom.is {
            text.push_str(&format!("ASGN S{} {}\n", i + 1, is + 1));
        }
    }
    text
}
