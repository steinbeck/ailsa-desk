//! Molecular formulas from an exact mass, and the isotope pattern a formula predicts.
//!
//! The list is exhaustive within the element ranges and the tolerance. What is left out is counted: formulas that no
//! closed-shell molecule can have ([`Found::impossible`]) and formulas beyond the wanted number ([`Found::total`]).
//! Unusual proportions of elements are only marked ([`Mark`]), never a reason to leave a formula out.

use crate::formula::{Formula, monoisotopic_mass, valence};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Mass of the electron in u (CODATA 2018).
pub const ELECTRON: f64 = 0.000_548_579_909_065;

/// Metals that occur as adducts but not in the molecules the app deals with (AME2020, u).
const METALS: &[(&str, f64)] = &[("Li", 7.016_003_434), ("Na", 22.989_769_282), ("K", 38.963_706_486)];

/// Short names for solvents and acids in ion notation.
const NAMES: &[(&str, &str)] = &[
    ("ACN", "C2H3N"),
    ("MeCN", "C2H3N"),
    ("MeOH", "CH4O"),
    ("EtOH", "C2H6O"),
    ("iPrOH", "C3H8O"),
    ("DMSO", "C2H6OS"),
    ("FA", "CH2O2"),
    ("HCOOH", "CH2O2"),
    ("HAc", "C2H4O2"),
    ("AcOH", "C2H4O2"),
    ("OAc", "C2H3O2"),
    ("TFA", "C2HF3O2"),
];

type Atoms = BTreeMap<&'static str, i64>;

/// How the measured ion is made from the molecule: `[M+H]+`, `[2M+Na]+`, `[M-H]-`, `[M+H-H2O]+`, `[M]+•`.
///
/// `[M]+•` is the molecule without an electron. `[M]+` without the dot is a molecule that carries the charge itself, such
/// as a quaternary ammonium ion; the formula is then the one of the cation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ion {
    text: String,
    molecules: u32,
    /// Atoms gained (positive) and lost (negative).
    change: Atoms,
    charge: i32,
    /// Charge of the molecule before ionisation.
    molecule_charge: i32,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MassError {
    #[error("“{0}” is not an ion this program understands; write it like [M+H]+, [2M+Na]+ or [M-H]-")]
    Ion(String),
    #[error("{0} is not a usable mass-to-charge ratio")]
    Mz(f64),
    #[error("{0} ppm is not a usable tolerance; it must be above 0 and at most 1000")]
    Tolerance(f64),
    #[error("the element {0} is not supported")]
    Element(String),
}

impl Ion {
    /// The ions offered for choice, the usual ones first. Any other can be typed.
    pub const COMMON: &[&str] = &[
        "[M+H]+",
        "[M+Na]+",
        "[M+NH4]+",
        "[M+K]+",
        "[M]+•",
        "[M]+",
        "[M+H-H2O]+",
        "[M+ACN+H]+",
        "[M+2H]2+",
        "[2M+H]+",
        "[2M+Na]+",
        "[2M+NH4]+",
        "[M-H]-",
        "[M+Cl]-",
        "[M+HCOO]-",
        "[M+OAc]-",
        "[M]-•",
        "[M-2H]2-",
        "[2M-H]-",
    ];

    pub fn parse(text: &str) -> Result<Self, MassError> {
        let bad = || MassError::Ion(text.to_owned());
        let plain: String =
            text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '−' { '-' } else { c }).collect();
        let (inside, outside) = plain.strip_prefix('[').and_then(|r| r.split_once(']')).ok_or_else(bad)?;
        let (number, rest) = inside.split_once('M').ok_or_else(bad)?;
        let molecules: u32 = if number.is_empty() { 1 } else { number.parse().map_err(|_| bad())? };
        if !(1..=9).contains(&molecules) {
            return Err(bad());
        }

        let mut change = Atoms::new();
        let mut rest = rest;
        while !rest.is_empty() {
            let sign = match rest.as_bytes().first() {
                Some(b'+') => 1,
                Some(b'-') => -1,
                _ => return Err(bad()),
            };
            rest = rest.get(1..).unwrap_or("");
            let end = rest.find(['+', '-']).unwrap_or(rest.len());
            let (group, tail) = rest.split_at(end);
            rest = tail;
            let digits = group.find(|c: char| !c.is_ascii_digit()).unwrap_or(group.len());
            let (count, group) = group.split_at(digits);
            let count: i64 = if count.is_empty() { 1 } else { count.parse().map_err(|_| bad())? };
            if !(1..=20).contains(&count) {
                return Err(bad());
            }
            for (element, n) in atoms(group).ok_or_else(bad)? {
                *change.entry(element).or_insert(0) += sign * count * n;
            }
        }
        change.retain(|_, n| *n != 0);

        let radical = outside.contains(['•', '.', '·', '∙']);
        let outside: String = outside.chars().filter(|c| !matches!(c, '•' | '.' | '·' | '∙')).collect();
        let sign = if outside.contains('-') { -1 } else { 1 };
        let size: String = outside.chars().filter(char::is_ascii_digit).collect();
        let signs = outside.chars().filter(|c| matches!(c, '+' | '-')).count();
        let uniform = outside.chars().all(|c| c.is_ascii_digit() || c == if sign < 0 { '-' } else { '+' });
        let size: i32 = match (size.as_str(), signs) {
            ("", 1..=9) => i32::try_from(signs).map_err(|_| bad())?,
            (digits, 1) => digits.parse().map_err(|_| bad())?,
            _ => return Err(bad()),
        };
        if !uniform || !(1..=9).contains(&size) {
            return Err(bad());
        }
        let charge = sign * size;
        let molecule_charge = if change.is_empty() && !radical && molecules == 1 { charge } else { 0 };
        Ok(Self { text: plain, molecules, change, charge, molecule_charge })
    }

    pub fn charge(&self) -> i32 {
        self.charge
    }

    /// Charge of the molecule itself: not zero only for `[M]+` and `[M]-`.
    pub fn molecule_charge(&self) -> i32 {
        self.molecule_charge
    }

    /// Mass-to-charge ratio of this ion of a molecule with the given (monoisotopic) mass.
    pub fn mz(&self, molecule: f64) -> f64 {
        let atoms: f64 = self.change.iter().map(|(e, n)| mass_of(e) * count(*n)).sum();
        (f64::from(self.molecules) * molecule + atoms - f64::from(self.charge) * ELECTRON)
            / f64::from(self.charge.abs())
    }

    /// Formula of the whole ion as journals print it: Hill order, the metal of an adduct last. None if the molecule lacks
    /// what the ion loses.
    pub fn formula(&self, molecule: &Formula) -> Option<String> {
        let mut atoms = self.composition(molecule)?;
        let metals: Vec<(String, u32)> = METALS.iter().filter_map(|(e, _)| atoms.remove_entry(*e)).collect();
        let first: Vec<(String, u32)> = ["C", "H"].iter().filter_map(|e| atoms.remove_entry(*e)).collect();
        let all = first.into_iter().chain(atoms).chain(metals).filter(|(_, n)| *n > 0);
        Some(all.map(|(e, n)| if n == 1 { e } else { format!("{e}{n}") }).collect())
    }

    /// The opposite of [`Self::mz`]: mass of the molecule that gives this ratio.
    pub fn molecule(&self, mz: f64) -> f64 {
        let atoms: f64 = self.change.iter().map(|(e, n)| mass_of(e) * count(*n)).sum();
        (mz * f64::from(self.charge.abs()) + f64::from(self.charge) * ELECTRON - atoms) / f64::from(self.molecules)
    }

    /// Fewest atoms of an element the molecule must have, because the ion loses them.
    fn needs(&self, element: &str) -> u32 {
        let lost = self.change.get(element).map_or(0, |n| (-n).max(0));
        u32::try_from(lost).unwrap_or(0).div_ceil(self.molecules)
    }

    /// Atoms of the whole ion; none if the molecule lacks what the ion loses.
    fn composition(&self, formula: &Formula) -> Option<BTreeMap<String, u32>> {
        let mut all: BTreeMap<String, u32> =
            formula.elements().map(|(e, n)| (e.to_owned(), n.saturating_mul(self.molecules))).collect();
        for (element, change) in &self.change {
            let slot = all.entry((*element).to_owned()).or_insert(0);
            *slot = u32::try_from(i64::from(*slot) + change).ok()?;
        }
        Some(all)
    }
}

impl fmt::Display for Ion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

fn mass_of(element: &str) -> f64 {
    monoisotopic_mass(element).or_else(|| METALS.iter().find(|m| m.0 == element).map(|m| m.1)).unwrap_or(0.0)
}

/// Small counts are exact as floating-point numbers.
fn count(n: i64) -> f64 {
    n as f64
}

/// Atoms of a group in ion notation: a formula, a metal or a short name.
fn atoms(group: &str) -> Option<Atoms> {
    let group = NAMES.iter().find(|(name, _)| *name == group).map_or(group, |(_, formula)| formula);
    let mut found = Atoms::new();
    let mut rest = group;
    while !rest.is_empty() {
        let known = |len: usize| {
            let symbol = rest.get(..len)?;
            ELEMENTS.iter().chain(METALS.iter().map(|(e, _)| e)).find(|e| **e == symbol).copied()
        };
        let element = known(2).or_else(|| known(1))?;
        rest = rest.get(element.len()..)?;
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let (number, tail) = rest.split_at(digits);
        rest = tail;
        let n: i64 = if number.is_empty() { 1 } else { number.parse().ok()? };
        if !(1..=99).contains(&n) {
            return None;
        }
        *found.entry(element).or_insert(0) += n;
    }
    (!found.is_empty()).then_some(found)
}

/// The elements of [`crate::formula`] in the order in which formulas are enumerated: carbon and hydrogen last, because
/// they are found together, the others heaviest first.
const ELEMENTS: [&str; 12] = ["I", "Br", "Cl", "S", "P", "Si", "F", "O", "N", "B", "C", "H"];
const CARBON: usize = 10;
const HYDROGEN: usize = 11;

/// How many atoms of an element a formula may have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementRange {
    pub element: String,
    pub min: u32,
    /// None: as many as the mass allows.
    pub max: Option<u32>,
}

impl ElementRange {
    pub fn new(element: &str, min: u32, max: Option<u32>) -> Self {
        Self { element: element.to_owned(), min, max }
    }

    /// Start values for the dialog: C, H, N and O without a limit, some S and halogens.
    pub fn usual() -> Vec<Self> {
        let list = [("C", 1, None), ("H", 0, None), ("N", 0, None), ("O", 0, None)];
        let few = [("S", 0, Some(2)), ("Cl", 0, Some(3)), ("Br", 0, Some(2))];
        list.into_iter().chain(few).map(|(e, min, max)| Self::new(e, min, max)).collect()
    }
}

/// What to look for.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub mz: f64,
    pub ion: Ion,
    /// Largest deviation of the measured from the calculated ratio, relative to the calculated one.
    pub tolerance_ppm: f64,
    /// Elements that may occur; an element that is not listed does not.
    pub elements: Vec<ElementRange>,
    /// Leave out formulas no closed-shell molecule can have.
    pub closed_shell: bool,
    /// Longest list wanted; the formulas closest to the measured mass are kept.
    pub most: usize,
}

impl Query {
    pub fn new(mz: f64, ion: Ion, tolerance_ppm: f64) -> Self {
        Self { mz, ion, tolerance_ppm, elements: ElementRange::usual(), closed_shell: true, most: 1000 }
    }
}

/// Something about a formula that is rare, though not impossible.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mark")]
pub enum Mark {
    /// Ratio of an element to carbon outside the range that covers 99.7 % of a large collection of compounds.
    Ratio {
        element: String,
        value: f64,
        from: f64,
        to: f64,
    },
    NoCarbon,
}

/// Ranges of the ratios to carbon: Kind and Fiehn, BMC Bioinformatics 2007, 8, 105, table 2.
const RATIOS: &[(&str, f64, f64)] = &[
    ("H", 0.2, 3.1),
    ("F", 0.0, 1.5),
    ("Cl", 0.0, 0.8),
    ("Br", 0.0, 0.8),
    ("N", 0.0, 1.3),
    ("O", 0.0, 1.2),
    ("P", 0.0, 0.3),
    ("S", 0.0, 0.8),
    ("Si", 0.0, 0.5),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub formula: Formula,
    /// Calculated mass-to-charge ratio of the ion.
    pub mz: f64,
    /// Measured minus calculated, relative to calculated.
    pub deviation_ppm: f64,
    /// Rings plus double bonds, for the lowest valence of each element. Not whole for a radical.
    pub unsaturation: f64,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// Smallest deviation first.
    pub candidates: Vec<Candidate>,
    /// Number of formulas that fit, including those beyond [`Query::most`].
    pub total: usize,
    /// Formulas that fit the mass but were left out, because no closed-shell molecule can have them.
    pub impossible: usize,
    /// False if the search was given up because there are too many combinations.
    pub complete: bool,
}

/// Combinations of the elements other than carbon and hydrogen tried before the search is given up; a few seconds.
const MOST_COMBINATIONS: u64 = 100_000_000;
/// Formulas remembered before the search is given up.
const MOST_KEPT: usize = 2_000_000;

type Counts = [u16; ELEMENTS.len()];

struct Enumeration<'a> {
    query: &'a Query,
    /// Mass, twice the contribution to rings plus double bonds, fewest and most atoms; in the order of [`ELEMENTS`].
    elements: [(f64, i32, u32, u32); ELEMENTS.len()],
    /// Bounds for the mass of the molecule.
    low: f64,
    high: f64,
    counts: Counts,
    /// Deviation and calculated ratio of what fits.
    kept: Vec<(f64, f64, Counts)>,
    impossible: usize,
    combinations: u64,
    complete: bool,
}

/// All formulas for a measured mass-to-charge ratio.
pub fn formulas(query: &Query) -> Result<Found, MassError> {
    if !(query.mz.is_finite() && query.mz > 0.0 && query.mz <= 20_000.0) {
        return Err(MassError::Mz(query.mz));
    }
    if !(query.tolerance_ppm > 0.0 && query.tolerance_ppm <= 1000.0) {
        return Err(MassError::Tolerance(query.tolerance_ppm));
    }
    // A little wider than asked for; the exact decision is made with the finished formula.
    let tolerance = query.tolerance_ppm * 1e-6;
    let low = query.ion.molecule(query.mz / (1.0 + tolerance)) - 1e-8;
    let high = query.ion.molecule(query.mz / (1.0 - tolerance)) + 1e-8;

    let mut elements = [(0.0, 0, 0, 0); ELEMENTS.len()];
    for (slot, element) in elements.iter_mut().zip(ELEMENTS) {
        let mass = mass_of(element);
        *slot = (mass, valence(element).unwrap_or(2) - 2, query.ion.needs(element), 0);
    }
    for range in &query.elements {
        let Some(at) = ELEMENTS.iter().position(|e| *e == range.element) else {
            return Err(MassError::Element(range.element.clone()));
        };
        let fits = if high > 0.0 { (high / elements[at].0) as u32 } else { 0 };
        elements[at].2 = elements[at].2.max(range.min);
        elements[at].3 = range.max.unwrap_or(u32::MAX).min(fits);
    }

    let mut run = Enumeration {
        query,
        elements,
        low,
        high,
        counts: [0; ELEMENTS.len()],
        kept: Vec::new(),
        impossible: 0,
        combinations: 0,
        complete: true,
    };
    if elements.iter().all(|(_, _, min, max)| min <= max) {
        run.next(0, 0.0, 0);
    }
    run.kept.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()).then_with(|| b.2.cmp(&a.2)));
    let candidates = run
        .kept
        .iter()
        .take(query.most)
        .map(|&(deviation_ppm, mz, counts)| {
            let formula = Formula::from_counts(ELEMENTS.into_iter().zip(counts.map(u32::from)));
            let unsaturation = f64::from(formula.unsaturation_doubled(query.ion.molecule_charge)) / 2.0;
            let marks = marks(&formula);
            Candidate { formula, mz, deviation_ppm, unsaturation, marks }
        })
        .collect();
    Ok(Found { candidates, total: run.kept.len(), impossible: run.impossible, complete: run.complete })
}

impl Enumeration<'_> {
    /// Chooses the number of atoms of element `at` and goes on to the next one. `twice` is twice the number of rings plus
    /// double bonds gathered so far, without the 2 every molecule starts with.
    fn next(&mut self, at: usize, mass: f64, twice: i32) {
        if at == CARBON {
            self.combinations += 1;
            self.carbon_and_hydrogen(mass, twice);
            return;
        }
        let (each, bonds, min, max) = self.elements[at];
        // `mass` never exceeds `high`, so this is not negative.
        let most = max.min(((self.high - mass) / each) as u32);
        for n in min..=most {
            if self.combinations > MOST_COMBINATIONS || self.kept.len() > MOST_KEPT {
                self.complete = false;
                break;
            }
            self.counts[at] = n as u16;
            self.next(at + 1, mass + f64::from(n) * each, twice + bonds * n as i32);
        }
        self.counts[at] = 0;
    }

    /// All ways to fill the rest of the mass with carbon and hydrogen.
    ///
    /// Carbon weighs exactly 12, so what the rest exceeds a whole number by comes from hydrogen alone (0.0078 each).
    /// Only few numbers of hydrogens agree with it, which saves trying every number of carbons.
    fn carbon_and_hydrogen(&mut self, mass: f64, twice: i32) {
        let (low, high) = (self.low - mass, self.high - mass);
        let (_, carbon_bonds, carbon_min, carbon_max) = self.elements[CARBON];
        let (hydrogen, hydrogen_bonds, hydrogen_min, hydrogen_max) = self.elements[HYDROGEN];
        let excess = hydrogen - 1.0;
        let mut nucleons = high.floor();
        while nucleons >= 0.0 {
            let least = ((low - nucleons) / excess).ceil().max(f64::from(hydrogen_min));
            let most = ((high - nucleons) / excess).floor().min(f64::from(hydrogen_max)).min(nucleons);
            // With fewer nucleons even more hydrogens would be needed.
            if least > f64::from(hydrogen_max).min(nucleons) {
                break;
            }
            for h in (least as u32)..=(most as u32) {
                let rest = nucleons as u32 - h;
                let c = rest / 12;
                if rest % 12 == 0 && f64::from(h) <= most && (carbon_min..=carbon_max).contains(&c) {
                    self.counts[CARBON] = c as u16;
                    self.counts[HYDROGEN] = h as u16;
                    self.finish(twice + carbon_bonds * c as i32 + hydrogen_bonds * h as i32);
                }
            }
            nucleons -= 1.0;
        }
        self.counts[CARBON] = 0;
        self.counts[HYDROGEN] = 0;
    }

    /// Decides about a complete formula.
    fn finish(&mut self, twice: i32) {
        let mass = self.elements.iter().zip(self.counts).map(|(e, n)| e.0 * f64::from(n)).sum();
        let mz = self.query.ion.mz(mass);
        let deviation = (self.query.mz - mz) / mz * 1e6;
        if deviation.abs() > self.query.tolerance_ppm {
            return;
        }
        let twice = twice + 2 + self.query.ion.molecule_charge;
        if self.query.closed_shell && (twice < 0 || twice % 2 != 0) {
            self.impossible += 1;
        } else {
            self.kept.push((deviation, mz, self.counts));
        }
    }
}

fn marks(formula: &Formula) -> Vec<Mark> {
    let carbon = formula.count("C");
    if carbon == 0 {
        return vec![Mark::NoCarbon];
    }
    let mut marks = Vec::new();
    for &(element, from, to) in RATIOS {
        let value = f64::from(formula.count(element)) / f64::from(carbon);
        if value < from || value > to {
            marks.push(Mark::Ratio { element: element.to_owned(), value, from, to });
        }
    }
    marks
}

/// Mass number, mass in u, abundance.
type Isotope = (u32, f64, f64);

/// Stable isotopes, lightest first (NIST Atomic Weights and Isotopic Compositions, version 4.1).
const ISOTOPES: &[(&str, &[Isotope])] = &[
    ("H", &[(1, 1.007_825_032, 0.999_885), (2, 2.014_101_778, 0.000_115)]),
    ("Li", &[(6, 6.015_122_887, 0.0759), (7, 7.016_003_437, 0.9241)]),
    ("B", &[(10, 10.012_936_95, 0.199), (11, 11.009_305_36, 0.801)]),
    ("C", &[(12, 12.0, 0.9893), (13, 13.003_354_835, 0.0107)]),
    ("N", &[(14, 14.003_074_004, 0.996_36), (15, 15.000_108_899, 0.003_64)]),
    ("O", &[(16, 15.994_914_620, 0.997_57), (17, 16.999_131_757, 0.000_38), (18, 17.999_159_613, 0.002_05)]),
    ("F", &[(19, 18.998_403_163, 1.0)]),
    ("Na", &[(23, 22.989_769_282, 1.0)]),
    ("Si", &[(28, 27.976_926_535, 0.922_23), (29, 28.976_494_665, 0.046_85), (30, 29.973_770_136, 0.030_92)]),
    ("P", &[(31, 30.973_761_998, 1.0)]),
    (
        "S",
        &[
            (32, 31.972_071_174, 0.9499),
            (33, 32.971_458_910, 0.0075),
            (34, 33.967_867_004, 0.0425),
            (36, 35.967_080_71, 0.0001),
        ],
    ),
    ("Cl", &[(35, 34.968_852_68, 0.7576), (37, 36.965_902_60, 0.2424)]),
    ("K", &[(39, 38.963_706_486, 0.932_581), (40, 39.963_998_17, 0.000_117), (41, 40.961_825_258, 0.067_302)]),
    ("Br", &[(79, 78.918_337_6, 0.5069), (81, 80.916_289_7, 0.4931)]),
    ("I", &[(127, 126.904_471_9, 1.0)]),
];

/// One group of isotopologues with the same number of nucleons, as an instrument of moderate resolution sees it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IsotopePeak {
    /// Distance from the peak the exact mass belongs to, in nucleons: 1 for M+1; -1 occurs with boron and lithium.
    pub offset: i32,
    /// Mean mass-to-charge ratio of the group.
    pub mz: f64,
    /// Height relative to the peak at offset 0, which is 1.
    pub relative: f64,
}

/// Groups followed beyond the lightest isotopologue.
const MOST_OFFSETS: usize = 40;

/// Probability and probability times mass per number of additional nucleons.
type Distribution = Vec<(f64, f64)>;

/// Isotope pattern of an ion, down to a thousandth of the strongest peak. Empty if the molecule lacks what the ion loses.
///
/// Chlorine shows as an M+2 peak of a third, bromine as one of the same height, sulfur as about 4.5 % beside what carbon
/// and oxygen give.
pub fn isotope_pattern(formula: &Formula, ion: &Ion) -> Vec<IsotopePeak> {
    let Some(atoms) = ion.composition(formula) else { return Vec::new() };
    let mut all: Distribution = vec![(1.0, 0.0)];
    // Nucleons between the lightest isotopologue and the one made of the most common isotopes.
    let mut usual = 0u32;
    for (element, n) in &atoms {
        let Some((_, isotopes)) = ISOTOPES.iter().find(|(e, _)| e == element) else { continue };
        let Some(lightest) = isotopes.first().map(|i| i.0) else { continue };
        let common = isotopes.iter().max_by(|a, b| a.2.total_cmp(&b.2)).map_or(lightest, |i| i.0);
        usual += (common - lightest) * n;
        let mut one: Distribution = Vec::new();
        for (number, mass, share) in *isotopes {
            one.resize((number - lightest) as usize, (0.0, 0.0));
            one.push((*share, share * mass));
        }
        all = convolve(&all, &power(one, *n));
    }
    let charge = f64::from(ion.charge.abs());
    let electrons = f64::from(ion.charge) * ELECTRON;
    let reference = all.get(usual as usize).map_or(0.0, |p| p.0);
    let strongest = all.iter().map(|p| p.0).fold(0.0, f64::max);
    if reference <= 0.0 {
        return Vec::new();
    }
    let peaks = all.iter().zip(0u32..).filter(|(p, _)| p.0 >= strongest * 1e-3);
    peaks
        .map(|(p, i)| IsotopePeak {
            offset: i as i32 - usual as i32,
            mz: (p.1 / p.0 - electrons) / charge,
            relative: p.0 / reference,
        })
        .collect()
}

fn convolve(a: &Distribution, b: &Distribution) -> Distribution {
    let mut out = vec![(0.0, 0.0); (a.len() + b.len()).saturating_sub(1).min(MOST_OFFSETS)];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            if let Some(slot) = out.get_mut(i + j) {
                slot.0 += x.0 * y.0;
                slot.1 += x.1 * y.0 + x.0 * y.1;
            }
        }
    }
    out
}

fn power(mut base: Distribution, mut n: u32) -> Distribution {
    let mut out: Distribution = vec![(1.0, 0.0)];
    while n > 0 {
        if n & 1 == 1 {
            out = convolve(&out, &base);
        }
        base = convolve(&base, &base);
        n >>= 1;
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ion(text: &str) -> Ion {
        Ion::parse(text).unwrap()
    }

    fn mz(formula: &str, text: &str) -> f64 {
        ion(text).mz(Formula::parse(formula).unwrap().mass())
    }

    #[test]
    fn ions_have_the_published_masses() {
        // Caffeine and glucose, values as listed by PubChem and the usual adduct tables.
        for (formula, ion, expected) in [
            ("C8H10N4O2", "[M+H]+", 195.0877),
            ("C8H10N4O2", "[M+Na]+", 217.0696),
            ("C8H10N4O2", "[M+NH4]+", 212.1142),
            ("C8H10N4O2", "[M+K]+", 233.0435),
            ("C8H10N4O2", "[2M+Na]+", 411.1500),
            ("C8H10N4O2", "[M+2H]2+", 98.0475),
            ("C8H10N4O2", "[M]+•", 194.0798),
            ("C6H12O6", "[M-H]-", 179.0561),
            ("C6H12O6", "[M+HCOO]-", 225.0616),
            ("C6H12O6", "[M+Cl]-", 215.0328),
            ("C6H12O6", "[M+H-H2O]+", 163.0601),
            // Choline is a cation without any ionisation.
            ("C5H14NO", "[M]+", 104.1070),
        ] {
            let got = mz(formula, ion);
            assert!((got - expected).abs() < 1e-4, "{formula} {ion}: {got}");
        }
    }

    #[test]
    fn ion_notation() {
        for text in Ion::COMMON {
            assert_eq!(ion(text).to_string(), *text);
        }
        assert_eq!(ion("[M+2H]2+").charge(), 2);
        assert_eq!(ion("[M + 2H]++").charge(), 2);
        assert_eq!(ion("[M+2H]+2").charge(), 2);
        assert_eq!(ion("[M−H]−").charge(), -1);
        assert_eq!(ion("[M]+").molecule_charge(), 1);
        assert_eq!(ion("[M]+.").molecule_charge(), 0);
        assert_eq!(ion("[M].+").molecule_charge(), 0);
        assert!((ion("[M+FA-H]-").mz(100.0) - ion("[M+HCOO]-").mz(100.0)).abs() < 1e-12);
        for bad in
            ["", "M+H", "[M+H]", "[M+Xx]+", "[M+]+", "[0M+H]+", "[M+H]+-", "[M+H]0+", "[MH]+", "[M+H]33+", "[M+H]2++"]
        {
            assert!(Ion::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn mass_and_ratio_are_inverse() {
        for text in Ion::COMMON {
            let ion = ion(text);
            assert!((ion.molecule(ion.mz(321.123_4)) - 321.123_4).abs() < 1e-9, "{text}");
        }
    }

    #[test]
    fn finds_caffeine_first_among_few() {
        let query = Query::new(195.0877, ion("[M+H]+"), 5.0);
        let found = formulas(&query).unwrap();
        assert!(found.complete);
        assert!(found.impossible > 0);
        assert_eq!(found.total, found.candidates.len());
        let caffeine = found.candidates.iter().find(|c| c.formula.to_string() == "C8H10N4O2").unwrap();
        assert!(caffeine.deviation_ppm.abs() < 1.0);
        assert!((caffeine.unsaturation - 6.0).abs() < 1e-9);
        assert!(caffeine.marks.is_empty());
        assert!(found.candidates.windows(2).all(|w| w[0].deviation_ppm.abs() <= w[1].deviation_ppm.abs()));
    }

    #[test]
    fn a_radical_is_listed_only_on_request() {
        // TEMPO, C9H18NO, m/z of its molecular ion.
        let tempo = mz("C9H18NO", "[M]+•");
        let mut query = Query::new(tempo, ion("[M]+•"), 2.0);
        let has = |q: &Query| formulas(q).unwrap().candidates.iter().any(|c| c.formula.to_string() == "C9H18NO");
        assert!(!has(&query));
        query.closed_shell = false;
        assert!(has(&query));
        // The same mass as a cation: now the formula is possible, because the nitrogen carries the charge.
        assert!(has(&Query::new(tempo, ion("[M]+"), 2.0)));
    }

    #[test]
    fn the_molecule_has_what_the_ion_loses() {
        let mut query = Query::new(mz("C6H6", "[M+H]+") - 18.010_565, ion("[M+H-H2O]+"), 20.0);
        query.elements = vec![ElementRange::new("C", 0, None), ElementRange::new("H", 0, None)];
        assert!(formulas(&query).unwrap().candidates.is_empty());
        query.elements.push(ElementRange::new("O", 0, None));
        assert!(formulas(&query).unwrap().candidates.iter().all(|c| c.formula.count("O") > 0));
    }

    #[test]
    fn unusual_formulas_are_marked_not_dropped() {
        let marks = marks(&Formula::parse("C2H2O8").unwrap());
        assert!(matches!(marks.as_slice(), [Mark::Ratio { element, .. }] if element == "O"));
        assert_eq!(super::marks(&Formula::parse("H2O4S").unwrap()), [Mark::NoCarbon]);
    }

    #[test]
    fn nothing_is_missed() {
        // Plain loops over all numbers of atoms, for many masses.
        let elements = ["C", "H", "N", "O", "S", "Cl"];
        let ranges = elements.map(|e| ElementRange::new(e, 0, if e == "Cl" { Some(2) } else { None })).to_vec();
        let mass = elements.map(mass_of);
        for step in 0..24 {
            let target = 40.0 + 4.7 * f64::from(step) + 0.013 * f64::from(step % 9);
            let query = Query { elements: ranges.clone(), ..Query::new(target, ion("[M-H]-"), 150.0) };
            let mut plain = Vec::new();
            let most = |i: usize, used: f64| ((target + 2.0 - used) / mass[i]).max(0.0) as u32;
            for cl in 0..=2u32 {
                for s in 0..=most(4, f64::from(cl) * mass[5]) {
                    for o in 0..=most(3, f64::from(s) * mass[4]) {
                        for n in 0..=most(2, f64::from(o) * mass[3]) {
                            for c in 0..=most(0, f64::from(o) * mass[3] + f64::from(n) * mass[2]) {
                                for h in 1..=2 * c + n + 4 {
                                    let formula = Formula::from_counts(elements.into_iter().zip([c, h, n, o, s, cl]));
                                    let mz = query.ion.mz(formula.mass());
                                    let twice = formula.unsaturation_doubled(0);
                                    if ((target - mz) / mz).abs() <= 150e-6 && twice >= 0 && twice % 2 == 0 {
                                        plain.push(formula.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let mut found: Vec<_> =
                formulas(&query).unwrap().candidates.iter().map(|c| c.formula.to_string()).collect();
            plain.sort();
            found.sort();
            assert_eq!(found, plain, "{target}");
        }
    }

    #[test]
    fn nonsense_is_refused() {
        let good = Query::new(100.0, ion("[M+H]+"), 5.0);
        for mz in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e9] {
            assert!(formulas(&Query { mz, ..good.clone() }).is_err(), "{mz}");
        }
        for tolerance_ppm in [0.0, -1.0, f64::NAN, 1e6] {
            assert!(formulas(&Query { tolerance_ppm, ..good.clone() }).is_err(), "{tolerance_ppm}");
        }
        assert!(formulas(&Query { elements: vec![ElementRange::new("Fe", 0, None)], ..good.clone() }).is_err());
        assert!(formulas(&Query { elements: vec![], ..good.clone() }).unwrap().candidates.is_empty());
        // Lighter than its own adduct.
        assert!(formulas(&Query { mz: 10.0, ion: ion("[M+Na]+"), ..good }).unwrap().candidates.is_empty());
    }

    #[test]
    fn halogens_and_sulfur_show_in_the_pattern() {
        let m2 = |formula: &str| {
            let pattern = isotope_pattern(&Formula::parse(formula).unwrap(), &ion("[M]+•"));
            pattern.iter().find(|p| p.offset == 2).map_or(0.0, |p| p.relative)
        };
        assert!((m2("C6H5Cl") - 0.322).abs() < 0.003);
        assert!((m2("C6H5Br") - 0.975).abs() < 0.003);
        assert!((m2("C4H4S") - 0.046).abs() < 0.002);
        assert!(m2("C6H6") < 0.003);
        // The adduct counts as well.
        let pattern = isotope_pattern(&Formula::parse("C6H12O6").unwrap(), &ion("[M+Cl]-"));
        assert!(pattern.iter().any(|p| p.offset == 2 && p.relative > 0.3));
        // Boron: the exact mass belongs to 11B, 10B lies below.
        let pattern = isotope_pattern(&Formula::parse("C6H7BO2").unwrap(), &ion("[M-H]-"));
        assert_eq!(pattern.first().map(|p| p.offset), Some(-1));
        assert!((pattern[1].mz - mz("C6H7BO2", "[M-H]-")).abs() < 1e-3);
    }

    /// Values and formulas printed in author guidelines and articles (`docs/dev/output.md`).
    #[test]
    fn printed_examples_come_out() {
        for (molecule, ion, printed, formula) in [
            ("C13H17NO3", "[M + Na]+", 258.1101, "C13H17NO3Na"),
            ("C11H14O2", "[M+H]+", 179.1067, "C11H15O2"),
            ("C18H25NSi", "[M]+•", 283.1751, "C18H25NSi"),
        ] {
            let (ion, molecule) = (Ion::parse(ion).unwrap(), Formula::parse(molecule).unwrap());
            assert!((ion.mz(molecule.mass()) - printed).abs() < 0.000_06, "{molecule}");
            assert_eq!(ion.formula(&molecule).unwrap(), formula);
        }
        assert!(Ion::parse("[M+H-H2O]+").unwrap().formula(&Formula::parse("CH4").unwrap()).is_none());
    }
}
