//! Everything that can be done to a project.
//!
//! The documentation of each variant is what the AI, the MCP client and the command reference show. Interface, AI,
//! command line and tests use exactly these commands; there is no other way to change a project.

use crate::model::{
    AtomSet, ConclusionKind, Count, DataKind, ExactMass, FragmentAtom, FragmentBond, FragmentUse, Hybrid, Id, LinkKind,
    LinkStatus, Multiplet, PeakRole, Recipe, ReviewVerdict, SpectrumKind, Statement, Verdict,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A stretch in each dimension, slowest first, in axis units: 1D `[[200, 160]]`, HMBC `[[13C from, to], [1H from, to]]`.
pub type Region = Vec<[f64; 2]>;

/// `5` as well as `[3, 5]`.
fn one_or_more<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Vec<u8>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        One(u8),
        More(Vec<u8>),
    }
    Ok(Option::<Either>::deserialize(from)?.map(|either| match either {
        Either::One(n) => vec![n],
        Either::More(list) => list,
    }))
}

macro_rules! commands {
    ($( $(#[doc = $doc:literal])+ $name:literal $variant:ident $args:tt $flags:tt ),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
        #[serde(tag = "cmd", content = "args")]
        pub enum Command {
            $( $(#[doc = $doc])+ #[serde(rename = $name)] $variant $args ),+
        }

        impl Command {
            pub fn name(&self) -> &'static str {
                match self { $( Self::$variant { .. } => $name ),+ }
            }

            pub fn spec(&self) -> Spec {
                match self { $( Self::$variant { .. } => commands!(@flags $flags) ),+ }
            }

            /// Name, description and properties of every command.
            pub const ALL: &[(&'static str, &'static str, Spec)] =
                &[ $( ($name, concat!($($doc, "\n"),+), commands!(@flags $flags)) ),+ ];
        }
    };
    (@flags [decision]) => { Spec { undoable: true, ai: true, why: true } };
    (@flags [step]) => { Spec { undoable: true, ai: true, why: false } };
    (@flags [fact]) => { Spec { undoable: false, ai: true, why: false } };
    (@flags [human]) => { Spec { undoable: true, ai: false, why: false } };
    (@flags [human_fact]) => { Spec { undoable: false, ai: false, why: false } };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    /// Undo takes it back. Facts (a search that ran, data that were sent) stay.
    pub undoable: bool,
    /// Offered to AI runs and MCP clients.
    pub ai: bool,
    /// An AI has to give a reason.
    pub why: bool,
}

commands! {
    /// Sets the title or the remarks of the project.
    "project.set" ProjectSet { title: Option<String>, remarks: Option<String> } [human],
    /// Sets what is known about the substance: molecular formula in Hill order, charge, solvent, exact mass. For a salt give the
    /// formula of the ion alone, with its charge: `C5H14NO+` for choline.
    /// Fields left out stay as they are.
    "sample.set" SampleSet {
        formula: Option<String>, charge: Option<i8>, solvent: Option<String>, exact_mass: Option<ExactMass>
    } [decision],
    /// Takes the molecular formula that a file beside the measured data states. `offer` is its number in the report of the import.
    /// The other formulas that files state are turned down with it.
    "sample.formula_from_file" FormulaFromFile { source: Id, offer: u32 } [human],
    /// Turns down the molecular formulas that files beside the measured data state. The one entered stays.
    "sample.decline_formulas" FormulasDecline {} [human],

    /// Takes files or folders into the project. The originals stay untouched.
    "data.import" DataImport { paths: Vec<String> } [human],
    /// Removes an imported source with its spectra, peaks and links.
    "data.remove" DataRemove { source: Id } [human],

    /// Corrects what kind of experiment a spectrum is.
    "spectrum.set_kind" SpectrumSetKind { spectrum: Id, kind: SpectrumKind } [decision],
    /// Chooses which version of a spectrum is shown and used: raw, one of the vendor's, or `own`.
    "spectrum.show_version" SpectrumShowVersion { spectrum: Id, part: String } [step],
    /// Processes the raw data of a spectrum with the given steps; the result becomes its version `own`.
    "spectrum.process" SpectrumProcess { spectrum: Id, recipe: Recipe } [decision],
    /// Finds the phase automatically and stores it in the recipe of the version `own`.
    "spectrum.auto_phase" SpectrumAutoPhase { spectrum: Id } [step],
    /// Shifts an axis so that the position `from` becomes `to` (ppm). `dimension` 0 is the slowest one.
    /// With `linked`, all spectra with this nucleus measured on the same sample follow.
    "spectrum.reference" SpectrumReference { spectrum: Id, dimension: u8, from: f64, to: f64, linked: bool } [decision],

    /// Picks peaks above a multiple of the noise, in the whole spectrum or a region. Peaks set or judged by a person
    /// or an AI stay. The threshold is relative to the noise, not to the strongest peak.
    "peaks.pick" PeaksPick { spectrum: Id, min_snr: f64, region: Option<Region> } [decision],
    /// Adds a peak. With `snap` it moves to the top of the nearest signal, at most `reach` away: a distance for each dimension,
    /// slowest first, in the unit of its axis; left out, some points of the spectrum. Where nothing stands out from the noise
    /// this is refused. Without `snap` the peak is set exactly there, and carries a note if there is only noise.
    "peaks.add" PeaksAdd {
        spectrum: Id, at: Vec<f64>, snap: bool,
        #[serde(default)]
        reach: Option<Vec<f64>>
    } [decision],
    /// Moves a peak to another position, in the unit of its axis: ppm, outside NMR cm⁻¹, nm or m/z.
    "peaks.move" PeaksMove { peak: Id, at: Vec<f64> } [decision],
    /// Says what peaks are taken for: signal, solvent, impurity, artefact, unsure.
    "peaks.set_role" PeaksSetRole { peaks: Vec<Id>, role: PeakRole } [decision],
    /// Removes peaks and the links taken from them.
    "peaks.remove" PeaksRemove { peaks: Vec<Id> } [decision],

    /// Integrates a stretch of a 1D spectrum. `protons` states how many protons it stands for. A signal is integrated once: a
    /// stretch that is covered already is refused, one that overlaps a little ends where the other one begins.
    "ranges.add" RangesAdd { spectrum: Id, from: f64, to: f64, protons: Option<f64> } [decision],
    /// Finds stretches with signals in a 1H spectrum and integrates them.
    "ranges.detect" RangesDetect { spectrum: Id, min_snr: f64 } [step],
    /// Changes a stretch: limits, number of protons, multiplet, atoms. Fields left out stay as they are; with new limits the number
    /// of protons follows the area.
    "ranges.set" RangesSet {
        range: Id, from: Option<f64>, to: Option<f64>, protons: Option<f64>, multiplet: Option<Multiplet>,
        atoms: Option<Vec<Id>>
    } [decision],
    /// Determines pattern and coupling constants of a stretch. A pattern that is not certain is called `m`, with the reason and, if
    /// the lines are evenly spaced, their distance.
    "ranges.analyse" RangesAnalyse { range: Id } [step],
    /// Sets the scale of the integrals of a spectrum: `range` stands for so many protons, all others follow by their area.
    "ranges.calibrate" RangesCalibrate { range: Id, protons: f64 } [decision],
    /// Removes stretches.
    "ranges.remove" RangesRemove { ranges: Vec<Id> } [decision],

    /// Says which atoms a signal of a 1D spectrum belongs to. `signal` is a peak or a stretch. A 13C peak gives the atom its
    /// shift, a 1H signal the shift of one of its protons. Without atoms the signal is released.
    "signals.assign" SignalsAssign { signal: Id, atoms: Vec<Id> } [decision],

    /// Proposes an atom list from the formula, the 13C peaks, DEPT/APT and HSQC. Each proposal is marked as computed
    /// and keeps the alternatives the spectra do not exclude. Atoms already set by a person or an AI stay.
    "atoms.propose" AtomsPropose {} [step],
    /// Adds an atom. More than one value for `hydrogens` or `hybrid` leaves the question open; every combination that
    /// agrees with the formula is then searched.
    "atoms.add" AtomsAdd {
        element: String, shift: Option<f64>, hydrogens: Vec<u8>, hybrid: Vec<Hybrid>, proton_shifts: Vec<f64>,
        peak: Option<Id>
    } [decision],
    /// Changes an atom. Fields left out stay as they are; more than one value leaves a question open, and every
    /// combination is searched.
    /// `valence` is the number of bonds, where more than one is common: 2, 4 (sulfoxide) or 6 (sulfone, sulfonamide) for
    /// sulfur, 3 or 5 (nitro group, N-oxide; both written with N=O and without charges) for nitrogen, 3 or 5 (phosphate,
    /// phosphine oxide) for phosphorus. If nobody says anything, the usual number is assumed. `hybrid` speaks about the usual
    /// number; with 4, 5 or 6 bonds the double bonds follow from the group. `charge` is that of this atom; those of all atoms
    /// must add up to the charge of the substance. A nitrogen with a charge of +1 has four bonds, an oxygen with -1 has one.
    "atoms.set" AtomsSet {
        atom: Id, shift: Option<f64>, hydrogens: Option<Vec<u8>>, hybrid: Option<Vec<Hybrid>>, charge: Option<i8>,
        #[serde(default, deserialize_with = "one_or_more")] valence: Option<Vec<u8>>, proton_shifts: Option<Vec<f64>>
    } [decision],
    /// Takes the shift from atoms, and with it the signal it came from. The atoms stay, with everything else known about them.
    "atoms.clear_shift" AtomsClearShift { atoms: Vec<Id> } [decision],
    /// Says how many equivalent atoms share the signal of an atom (2 for the CH pairs of a para-substituted ring).
    /// Atoms with the same line are taken for it first, then atoms of the same element about which nothing is known yet, then
    /// copies are created. With a smaller number the surplus is removed. All of them share the links.
    "atoms.set_equivalents" AtomsSetEquivalents { atom: Id, count: u8 } [decision],
    /// Gives an atom another name, such as its position number in the literature (`C-4a`). Changes nothing else.
    "atoms.name" AtomsName { atom: Id, label: String } [step],
    /// Numbers the atoms anew: carbons by falling shift, then the other elements. Names given by
    /// somebody stay.
    "atoms.renumber" AtomsRenumber {} [step],
    /// Removes atoms and everything that refers to them.
    "atoms.remove" AtomsRemove { atoms: Vec<Id> } [decision],

    /// Turns the cross-peaks of a 2D spectrum into links by comparing them with the shifts of the atoms, within the
    /// given tolerances in ppm. Cross-peaks that fit several atoms keep all of them. New links are held, not used,
    /// if they could be something else (one-bond leak, more than three bonds).
    /// Strong cross-peaks of an HMBC at a known proton but no known carbon become signals without a link: a carbon may
    /// be missing there.
    "links.propose" LinksPropose { spectrum: Id, tolerance_indirect: f64, tolerance_proton: f64 } [step],
    /// Adds a link. For HMBC and one-bond links `a` is the observed atom, `b` the atom carrying the proton; several
    /// atoms on a side mean "one of these".
    "links.add" LinksAdd { kind: LinkKind, a: Vec<Id>, b: Vec<Id>, status: LinkStatus, reach: Option<[u8; 2]> } [decision],
    /// Changes links: use, hold or reject them, change the atoms or the number of bonds they may span. The usual numbers, 2 to 3
    /// for HMBC and 3 for COSY, make it an ordinary correlation again, which a search with long-range couplings may stretch.
    /// Any other numbers hold as they are in every search.
    "links.set" LinksSet {
        links: Vec<Id>, status: Option<LinkStatus>, a: Option<Vec<Id>>, b: Option<Vec<Id>>, reach: Option<[u8; 2]>
    } [decision],
    /// Removes links for good; `links.set` with the status `rejected` keeps them visible.
    "links.remove" LinksRemove { links: Vec<Id> } [decision],

    /// Fixes a bond between two atoms.
    "bonds.add" BondsAdd { a: Id, b: Id } [decision],
    /// Removes fixed bonds.
    "bonds.remove" BondsRemove { bonds: Vec<Id> } [decision],
    /// Adds a rule: each of `atoms` has exactly, at least or at most `n` neighbours among `of`.
    "rules.add" RulesAdd { atoms: Vec<Id>, count: Count, n: u8, of: AtomSet } [decision],
    /// Removes rules about neighbours.
    "rules.remove" RulesRemove { rules: Vec<Id> } [decision],
    /// Adds a fragment that every candidate must or must not contain. It holds no charges: a nitro group is N with two double
    /// bonds to O, an N-oxide has N=O, a sulfoxide S=O.
    "fragments.add" FragmentsAdd {
        name: String, mode: FragmentUse, atoms: Vec<FragmentAtom>, bonds: Vec<FragmentBond>
    } [decision],
    /// Changes a fragment. Fields left out stay as they are.
    "fragments.set" FragmentsSet {
        fragment: Id, name: Option<String>, mode: Option<FragmentUse>, atoms: Option<Vec<FragmentAtom>>,
        bonds: Option<Vec<FragmentBond>>
    } [decision],
    /// Removes fragments.
    "fragments.remove" FragmentsRemove { fragments: Vec<Id> } [decision],

    /// Changes how the next search works. `long_range` is the number of used links that may span more bonds than
    /// usual. `forbidden_rings` lists ring sizes no candidate may contain. Fields left out stay as they are.
    "search.set" SearchSet {
        engine: Option<String>, time_limit_s: Option<u32>, max_solutions: Option<u32>, long_range: Option<u8>,
        forbidden_rings: Option<Vec<u8>>, bredt: Option<bool>, max_combinations: Option<u32>, extra_lsd: Option<String>
    } [decision],
    /// Replaces the generated LSD input by a text of your own, or returns to the generated one with an empty text.
    "search.set_manual_lsd" SearchSetManualLsd { text: String } [human],
    /// Starts a search for all structures that satisfy atoms, used links, bonds, rules and fragments. Returns at once;
    /// the outcome appears in the run. `long_range` tries this once with so many used links that may span more bonds
    /// than usual, without changing the settings.
    "search.start" SearchStart { #[serde(default)] long_range: Option<u8> } [fact],
    /// Stops a running search. What was found so far is kept and marked as incomplete.
    "search.cancel" SearchCancel { run: Id } [fact],

    /// Goes back to the entries an earlier search was made with: atoms, correlations, bonds, rules, fragments and settings
    /// become what they were then. Peaks, formula, notes and conclusions stay. One step, which undo takes back.
    "rounds.restore" RoundsRestore { run: Id } [decision],

    /// Ranks the structures of a run by their predicted 13C shifts, atom by atom.
    "candidates.rank" CandidatesRank { run: Id } [fact],
    /// Favours or rejects a candidate, named by its InChIKey, or by InChIKey, a space and SMILES if tautomers share the
    /// InChIKey; without a verdict the judgement is taken back.
    "candidates.judge" CandidatesJudge { key: String, verdict: Option<Verdict>, reason: String } [decision],

    /// Declares what can be said: a proposal, undecided between candidates, nothing fits, or not enough data. `key` is
    /// the InChIKey of the proposed candidate, followed by a space and its SMILES if tautomers share it. `run` is
    /// the search the conclusion rests on; without it that of the present entries. Only that the data do not suffice can be said
    /// without any search. `support` and `open` are sentences with the ids they rest on; `open`
    /// must name the strongest rival and every doubt that remains.
    "conclusion.declare" ConclusionDeclare {
        kind: ConclusionKind, key: Option<String>, support: Vec<Statement>, open: Vec<Statement>,
        #[serde(default)] run: Option<Id>
    } [decision],
    /// Withdraws a conclusion.
    "conclusion.withdraw" ConclusionWithdraw { conclusion: Id } [decision],
    /// Records the outcome of an attempt to refute a conclusion.
    "review.record" ReviewRecord { conclusion: Id, verdict: ReviewVerdict, findings: Vec<Statement> } [fact],

    /// Writes a note on an entity or on the whole project.
    "notes.add" NotesAdd { about: Option<Id>, text: String } [step],
    /// Changes a note; an empty text removes it.
    "notes.set" NotesSet { note: Id, text: String } [step],

    /// Records the agreement to send data of this project to a recipient at an address. Replaces an earlier one for the
    /// same recipient and address.
    "consent.give" ConsentGive { recipient: String, address: String, kinds: Vec<DataKind> } [human_fact],
    /// Withdraws an agreement. A run that rests on it ends.
    "consent.withdraw" ConsentWithdraw { consent: Id } [human_fact],
    /// Outcome of a job, written by the app itself.
    "app.record" AppRecord { what: String } [human_fact],
}

impl Command {
    pub fn is_undoable(&self) -> bool {
        self.spec().undoable
    }

    /// Says something about the compound or its data. Agreements to send data and notes of the app do not, whoever caused
    /// them.
    pub fn is_about_the_case(&self) -> bool {
        !matches!(self, Self::ConsentGive { .. } | Self::ConsentWithdraw { .. } | Self::AppRecord { .. })
    }
}

/// A command as it stands in the journal of a project.
///
/// Commands come and go with the versions of the app. What a step did is in its changes, so a command this version does not
/// know, or that has other arguments now, is kept as it was written and does not stand in the way of opening the project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum Recorded {
    Known(Command),
    Other(OtherCommand),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OtherCommand {
    pub cmd: String,
    #[serde(default)]
    #[ts(type = "unknown")]
    pub args: serde_json::Value,
}

impl Recorded {
    pub fn known(&self) -> Option<&Command> {
        match self {
            Self::Known(command) => Some(command),
            Self::Other(_) => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Known(command) => command.name(),
            Self::Other(other) => &other.cmd,
        }
    }

    /// Nobody can say whether an unknown command recorded a fact, so it stays.
    pub fn is_undoable(&self) -> bool {
        self.known().is_some_and(Command::is_undoable)
    }

    pub fn is_about_the_case(&self) -> bool {
        self.known().is_none_or(Command::is_about_the_case)
    }
}

impl From<Command> for Recorded {
    fn from(command: Command) -> Self {
        Self::Known(command)
    }
}
