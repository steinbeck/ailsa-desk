//! Tables and structures for other programs: CSV, SDF, SMILES.

use super::signals::{Case, ProtonSignal, positions};
use crate::candidates::Candidate;
use desk_core::model::Atom;
use desk_core::state::State;
use desk_core::text::ppm;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Text that a spreadsheet takes for text. Names come from files of other people, and what begins with one of these signs
/// is a formula to a spreadsheet, which can fetch things and start programs.
pub fn cell(text: &str) -> std::borrow::Cow<'_, str> {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']) && text.parse::<f64>().is_err();
    if formula { format!("'{text}").into() } else { text.into() }
}

/// One field of a CSV file (RFC 4180).
fn field(text: &str) -> String {
    let text = &*cell(text);
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_owned() }
}

fn number(value: Option<f64>, digits: usize) -> String {
    value.map(|v| format!("{v:.digits$}")).unwrap_or_default()
}

/// Names of the program in plain characters.
fn ascii(name: &str) -> String {
    name.replace('′', "'")
}

/// All positions with shifts, partners and deviations. Several values in a field are separated by semicolons; proton
/// shifts, multiplicities and couplings are in the same order, couplings of one proton separated by spaces.
pub fn shifts_csv(case: &Case) -> String {
    let mut out = String::from(
        "position,atom,element,hydrogens,shift_ppm,predicted_ppm,deviation_ppm,outside_range,proton_shifts_ppm,\
         multiplicities,couplings_hz,hmbc_to,hmbc_to_uncertain,cosy_to,cosy_to_uncertain\r\n",
    );
    let join = |list: &[String]| list.iter().map(|n| ascii(n)).collect::<Vec<_>>().join(";");
    for p in positions(case) {
        let protons = |of: &dyn Fn(&ProtonSignal) -> String| p.protons.iter().map(of).collect::<Vec<_>>().join(";");
        let ids = p.atoms.iter().map(ToString::to_string).collect::<Vec<_>>().join(";");
        let multiplicity = |h: &ProtonSignal| match (&h.pattern, h.overlapped) {
            (_, true) => "ovl".to_owned(),
            (Some(pattern), _) => pattern.clone(),
            _ => String::new(),
        };
        let row = [
            ascii(&p.name),
            ids,
            p.element.clone(),
            p.hydrogens.iter().map(u8::to_string).collect::<Vec<_>>().join(";"),
            number(p.shift, 2),
            number(p.predicted, 2),
            number(p.deviation, 2),
            if p.predicted.is_some() { p.outside.to_string() } else { String::new() },
            protons(&|h| format!("{:.3}", h.listed)),
            protons(&multiplicity),
            protons(&|h| h.couplings.iter().map(|j| format!("{j:.1}")).collect::<Vec<_>>().join(" ")),
            join(&p.hmbc),
            join(&p.hmbc_unsure),
            join(&p.cosy),
            join(&p.cosy_unsure),
        ];
        out += &row.iter().map(|f| field(f)).collect::<Vec<_>>().join(",");
        out += "\r\n";
    }
    out
}

/// Double bonds that could be cis or trans. Nothing in a search says which, but a drawing always looks like one of them, so
/// files have to state that it is not known. In rings of up to seven atoms there is only one way.
pub(super) fn cis_or_trans(c: &Candidate) -> Vec<bool> {
    let n = c.atoms.len();
    let mut near = vec![Vec::new(); n];
    for (k, b) in c.bonds.iter().enumerate() {
        let (x, y) = (b.a as usize, b.b as usize);
        if x < n && y < n {
            near[x].push((y, k));
            near[y].push((x, k));
        }
    }
    // Atoms of the smallest ring with this bond.
    let ring = |bond: usize, from: usize, to: usize| -> Option<usize> {
        let mut steps = vec![None; n];
        steps[from] = Some(0usize);
        let mut open = std::collections::VecDeque::from([from]);
        while let Some(i) = open.pop_front() {
            for (j, k) in &near[i] {
                if *k != bond && steps[*j].is_none() {
                    steps[*j] = steps[i].map(|s| s + 1);
                    open.push_back(*j);
                }
            }
        }
        steps[to].map(|s| s + 1)
    };
    let one = |(k, b): (usize, &crate::candidates::CandidateBond)| {
        let (x, y) = (b.a as usize, b.b as usize);
        b.order == 2
            && x < n
            && y < n
            && near[x].len() > 1
            && near[y].len() > 1
            && ring(k, x, y).is_none_or(|size| size > 7)
    };
    c.bonds.iter().enumerate().map(one).collect()
}

/// Molfile (V2000). None for structures it cannot hold.
fn molfile(c: &Candidate, title: &str) -> Option<String> {
    if c.atoms.len() > 999 || c.bonds.len() > 999 {
        return None;
    }
    let mut out = format!(
        "{title}\n  AilsaDsk          2D\n\n{:3}{:3}  0  0  0  0  0  0  0  0999 V2000\n",
        c.atoms.len(),
        c.bonds.len()
    );
    for a in &c.atoms {
        let _ =
            writeln!(out, "{:10.4}{:10.4}{:10.4} {:<3} 0  0  0  0  0  0  0  0  0  0  0  0", a.x, a.y, 0.0, a.element);
    }
    for (b, unknown) in c.bonds.iter().zip(cis_or_trans(c)) {
        let _ = writeln!(out, "{:3}{:3}{:3}  {}", b.a + 1, b.b + 1, b.order, if unknown { 3 } else { 0 });
    }
    let charged: Vec<(usize, i8)> =
        c.atoms.iter().enumerate().filter(|(_, a)| a.charge != 0).map(|(i, a)| (i + 1, a.charge)).collect();
    for part in charged.chunks(8) {
        let _ = write!(out, "M  CHG{:3}", part.len());
        part.iter().for_each(|(i, charge)| {
            let _ = write!(out, "{i:4}{charge:4}");
        });
        out.push('\n');
    }
    out.push_str("M  END\n");
    Some(out)
}

fn names(state: &State) -> BTreeMap<String, String> {
    state.all::<Atom>().map(|a| (a.id.to_string(), ascii(&super::signals::position_name(state, a)))).collect()
}

/// The candidates with coordinates. `ASSIGNMENT` holds a line for each atom: number in the molfile, position, observed and
/// predicted shift, proton shifts; `-` where there is none.
pub fn structures_sdf(state: &State, candidates: &[Candidate]) -> String {
    let names = names(state);
    let mut out = String::new();
    for c in candidates {
        let Some(mol) = molfile(c, &c.key) else { continue };
        out += &mol;
        let mut tag = |name: &str, value: &str| {
            let _ = write!(out, "> <{name}>\n{value}\n\n");
        };
        tag("INCHIKEY", &c.key);
        tag("SMILES", &c.smiles);
        if c.rank > 0 {
            tag("RANK", &c.rank.to_string());
        }
        if let Some(mean) = c.mean {
            tag("MEAN_DEVIATION_PPM", &ppm(mean));
        }
        if let Some(largest) = c.largest {
            tag("LARGEST_DEVIATION_PPM", &ppm(largest));
        }
        let shift = |v: Option<f64>| v.map_or("-".to_owned(), ppm);
        let line = |(i, a): (usize, &crate::candidates::CandidateAtom)| {
            let atom = a.id.as_ref().and_then(|id| state.get::<Atom>(id));
            let name = a.id.as_ref().and_then(|id| names.get(id.as_str())).map_or("-", String::as_str);
            let observed = atom.and_then(|a| a.shift).or(a.observed);
            let protons = atom
                .map(|a| &a.proton_shifts)
                .filter(|p| !p.is_empty())
                .map_or("-".to_owned(), |p| p.iter().map(|s| ppm(*s)).collect::<Vec<_>>().join(";"));
            format!("{} {name} {} {} {protons}", i + 1, shift(observed), shift(a.predicted))
        };
        tag("ASSIGNMENT", &c.atoms.iter().enumerate().map(line).collect::<Vec<_>>().join("\n"));
        out += "$$$$\n";
    }
    out
}

/// SMILES in which the atom maps are the numbers of the positions: `[CH3:14]`. Atoms without a number have no map.
fn assigned_smiles(c: &Candidate, names: &BTreeMap<String, String>) -> String {
    let n = c.atoms.len();
    let mut near: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
    for b in &c.bonds {
        let (x, y) = (b.a as usize, b.b as usize);
        if x < n && y < n {
            near[x].push((y, b.order));
            near[y].push((x, b.order));
        }
    }
    // First the rings: bonds that lead back to an atom already seen.
    let mut state =
        Walk { near: &near, seen: vec![false; n], used: Default::default(), rings: vec![Vec::new(); n], next: 1 };
    let starts: Vec<usize> = (0..n).filter(|i| state.look(*i)).collect();
    let mut written = vec![false; n];
    let parts: Vec<String> = starts
        .iter()
        .map(|start| {
            let mut out = String::new();
            write_from(c, names, &near, &state.rings, *start, &mut written, &mut out);
            out
        })
        .collect();
    parts.join(".")
}

struct Walk<'a> {
    near: &'a [Vec<(usize, u8)>],
    seen: Vec<bool>,
    used: std::collections::BTreeSet<(usize, usize)>,
    /// Ring closures at each atom: number and bond order.
    rings: Vec<Vec<(u32, u8, usize)>>,
    next: u32,
}

impl Walk<'_> {
    /// Visits everything that hangs together with an atom; false if it was seen before.
    fn look(&mut self, start: usize) -> bool {
        if self.seen[start] {
            return false;
        }
        self.seen[start] = true;
        for (other, order) in &self.near[start] {
            if !self.used.insert((start.min(*other), start.max(*other))) {
                continue;
            }
            if self.seen[*other] {
                self.rings[start].push((self.next, *order, *other));
                self.rings[*other].push((self.next, *order, start));
                self.next += 1;
            } else {
                self.look(*other);
            }
        }
        true
    }
}

fn bond_sign(order: u8) -> &'static str {
    match order {
        2 => "=",
        3 => "#",
        _ => "",
    }
}

fn write_from(
    c: &Candidate,
    names: &BTreeMap<String, String>,
    near: &[Vec<(usize, u8)>],
    rings: &[Vec<(u32, u8, usize)>],
    i: usize,
    written: &mut [bool],
    out: &mut String,
) {
    written[i] = true;
    let atom = &c.atoms[i];
    let hydrogens = match atom.h {
        0 => String::new(),
        1 => "H".to_owned(),
        n => format!("H{n}"),
    };
    let charge = if atom.charge == 0 { String::new() } else { format!("{:+}", atom.charge) };
    let map = atom
        .id
        .as_ref()
        .and_then(|id| names.get(id.as_str()))
        .and_then(|n| n.trim_end_matches('\'').parse::<u32>().ok());
    let map = map.map(|m| format!(":{m}")).unwrap_or_default();
    let _ = write!(out, "[{}{hydrogens}{charge}{map}]", atom.element);
    for (number, order, _) in &rings[i] {
        let _ = write!(
            out,
            "{}{}",
            bond_sign(*order),
            if *number > 9 { format!("%{number:02}") } else { number.to_string() }
        );
    }
    let closed = |j: usize| rings[i].iter().any(|r| r.2 == j);
    let next: Vec<(usize, u8)> = near[i].iter().copied().filter(|(j, _)| !written[*j] && !closed(*j)).collect();
    for (k, (j, order)) in next.iter().enumerate() {
        if written[*j] {
            continue;
        }
        let branch = k + 1 < next.len();
        out.push_str(if branch { "(" } else { "" });
        out.push_str(bond_sign(*order));
        write_from(c, names, near, rings, *j, written, out);
        out.push_str(if branch { ")" } else { "" });
    }
}

/// One candidate per line, separated by tabs, with a line of names on top.
pub fn structures_smiles(state: &State, candidates: &[Candidate]) -> String {
    let names = names(state);
    let mut out = String::from("smiles\tinchikey\tmean_deviation_ppm\tassigned_smiles\n");
    for c in candidates {
        let _ = writeln!(out, "{}\t{}\t{}\t{}", c.smiles, c.key, number(c.mean, 2), assigned_smiles(c, &names));
    }
    out
}
