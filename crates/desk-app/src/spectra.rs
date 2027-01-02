//! Spectra of the open project: taking them in, reading them again, and handing them to the interface.

use crate::app::{App, lock};
use crate::formula_file::FoundFormula;
use crate::phase::{Outcome, Vendor, phase};
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal, free_label, kind_name};
use desk_core::model::{
    Actor, AxisInfo, DimRecipe, Id, Kind, Origin, Recipe, Sample, SourceFiles, Spectrum, SpectrumKind, Stored,
    StoredFile, Version, Window,
};
use desk_core::state::State;
use desk_core::store::StoreError;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spectro_io::formats::nmredata::Record;
use spectro_io::source::{Entry, LeftOut, MemorySource};
use spectro_io::{Dataset, Domain, ExperimentKind, Find, FindStatus, Quantity, Source, Unit};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ts_rs::TS;

/// Artefact of a source: the finds of the reader, needed to read its files again.
pub const FINDS: &str = "finds.json";
/// Artefact of a source: what an import did not take in, and why.
const REPORT: &str = "import.json";
/// Name of the version processed in this app.
pub const OWN: &str = "own";

/// What was found but not taken in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct ImportReport {
    /// Known formats without a free reader: path and the program that wrote it.
    pub recognised: Vec<Unread>,
    /// What could not be read, with the reason.
    pub damaged: Vec<Unread>,
    /// Files that belong to no spectrum.
    pub ignored: u32,
    /// Files and folders chosen together with this one that could not be opened.
    #[serde(default)]
    pub others: Vec<Unread>,
    /// What is to be said about an NMReDATA record: what was repaired, guessed or left out.
    #[serde(default)]
    pub record: Vec<crate::words::Remark>,
    /// Molecular formulas that files beside the measured data state. Each waits for the answer of a person.
    #[serde(default)]
    pub formulas: Vec<crate::formula_file::FoundFormula>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Unread {
    pub path: String,
    /// Program or reason.
    #[serde(deserialize_with = "in_both_languages")]
    pub what: Text,
    /// How to get the data out of that program.
    #[serde(default)]
    pub advice: Option<Text>,
}

/// Earlier versions wrote down the English sentence alone.
fn in_both_languages<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Text, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Reason {
        Now(Text),
        Before(String),
    }
    Ok(match Reason::deserialize(from)? {
        Reason::Now(text) => text,
        Reason::Before(words) => crate::words::said(&words),
    })
}

impl Unread {
    fn damaged(path: String, what: &str) -> Self {
        Self { path, what: crate::words::said(what), advice: None }
    }

    fn written_by(path: String, product: &str) -> Self {
        let advice = spectro_io::formats::vendor::advice(product).map(|a| Text::new(a.english, a.german));
        Self { path, what: Text::same(product), advice }
    }
}

/// What the readers say about a spectrum, in both languages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SpectrumWords {
    pub spectrum: Id,
    /// What the kind of experiment was recognised by.
    pub basis: Text,
    pub remarks: Vec<crate::words::Remark>,
}

/// The remarks of all spectra; see [`crate::words`] for why they are not kept in both languages.
pub fn words(state: &State) -> Vec<SpectrumWords> {
    let of = |s: &Spectrum| SpectrumWords {
        spectrum: s.id.clone(),
        basis: crate::words::said(&s.kind_basis),
        remarks: s.remarks.iter().map(|r| crate::words::remark(r)).collect(),
    };
    state.all::<Spectrum>().map(of).collect()
}

/// A source that remembers which files the readers needed. Looking for formats touches every file and does not count.
struct Remembering<'a> {
    inner: &'a dyn Source,
    looking: std::sync::atomic::AtomicBool,
    read: Mutex<BTreeSet<String>>,
}

impl Remembering<'_> {
    fn note(&self, path: &str) {
        if !self.looking.load(std::sync::atomic::Ordering::Relaxed) {
            lock(&self.read).insert(path.to_owned());
        }
    }
}

impl Source for Remembering<'_> {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn entries(&self) -> &[Entry] {
        self.inner.entries()
    }
    fn read(&self, path: &str) -> spectro_io::Result<Vec<u8>> {
        self.note(path);
        self.inner.read(path)
    }
    fn head(&self, path: &str, max: usize) -> spectro_io::Result<Vec<u8>> {
        self.note(path);
        self.inner.head(path, max)
    }
    fn stream(
        &self,
        path: &str,
        work: &mut dyn FnMut(&mut dyn std::io::Read) -> spectro_io::Result<()>,
    ) -> spectro_io::Result<()> {
        self.note(path);
        self.inner.stream(path, work)
    }
    fn range(&self, path: &str, start: u64, len: usize) -> spectro_io::Result<Vec<u8>> {
        self.note(path);
        self.inner.range(path, start, len)
    }
    fn left_out(&self) -> &[LeftOut] {
        self.inner.left_out()
    }
    fn limits(&self) -> spectro_io::Limits {
        self.inner.limits()
    }
}

fn kind_of(kind: ExperimentKind) -> SpectrumKind {
    match kind {
        ExperimentKind::Proton => SpectrumKind::Proton,
        ExperimentKind::Carbon => SpectrumKind::Carbon,
        ExperimentKind::Dept45 => SpectrumKind::Dept45,
        ExperimentKind::Dept90 => SpectrumKind::Dept90,
        ExperimentKind::Dept135 => SpectrumKind::Dept135,
        ExperimentKind::Apt => SpectrumKind::Apt,
        ExperimentKind::Other1d => SpectrumKind::Other1d,
        ExperimentKind::Cosy => SpectrumKind::Cosy,
        ExperimentKind::Tocsy => SpectrumKind::Tocsy,
        ExperimentKind::Noesy => SpectrumKind::Noesy,
        ExperimentKind::Roesy => SpectrumKind::Roesy,
        ExperimentKind::Hsqc => SpectrumKind::Hsqc,
        ExperimentKind::Hmqc => SpectrumKind::Hmqc,
        ExperimentKind::Hmbc => SpectrumKind::Hmbc,
        ExperimentKind::HsqcTocsy => SpectrumKind::HsqcTocsy,
        ExperimentKind::Inadequate => SpectrumKind::Inadequate,
        ExperimentKind::Other2d => SpectrumKind::Other2d,
        ExperimentKind::MassSpectrum => SpectrumKind::MassSpectrum,
        ExperimentKind::Infrared => SpectrumKind::Infrared,
        ExperimentKind::Raman => SpectrumKind::Raman,
        ExperimentKind::UvVis => SpectrumKind::UvVis,
        ExperimentKind::Unknown => SpectrumKind::Unknown,
    }
}

pub(crate) fn unit_name(unit: Unit) -> &'static str {
    match unit {
        Unit::Ppm => "ppm",
        Unit::Hertz => "Hz",
        Unit::Seconds => "s",
        Unit::PerCentimetre => "1/cm",
        Unit::Nanometre => "nm",
        Unit::MassToCharge => "m/z",
        Unit::Points => "",
        Unit::Rows => "row",
    }
}

pub fn axes_of(data: &Dataset) -> Vec<AxisInfo> {
    data.axes
        .iter()
        .enumerate()
        .map(|(d, a)| AxisInfo {
            nucleus: a.nucleus.clone(),
            unit: unit_name(a.unit).to_owned(),
            size: a.size,
            first: crate::place::value(data, d, 0.0),
            last: crate::place::value(data, d, a.size.saturating_sub(1) as f64),
            mhz: a.reference_mhz,
        })
        .collect()
}

pub fn to_dsp(recipe: &Recipe) -> spectro_dsp::Recipe {
    let window = |w: Window| match w {
        Window::None => spectro_dsp::Window::None,
        Window::Exponential { hz } => spectro_dsp::Window::Exponential { hz },
        Window::Gaussian { lb, gb } => spectro_dsp::Window::Gaussian { lb, gb },
        Window::Sine { ssb } => spectro_dsp::Window::Sine { ssb },
        Window::SineSquared { ssb } => spectro_dsp::Window::SineSquared { ssb },
    };
    spectro_dsp::Recipe {
        dims: recipe
            .dims
            .iter()
            .map(|d| spectro_dsp::DimRecipe {
                window: window(d.window),
                size: d.size,
                phase0: d.phase0,
                phase1: d.phase1,
                pivot: d.pivot,
                magnitude: d.magnitude,
                ..spectro_dsp::DimRecipe::default()
            })
            .collect(),
        baseline: match recipe.baseline {
            desk_core::model::Baseline::None => spectro_dsp::Baseline::None,
            desk_core::model::Baseline::Polynomial { order } => spectro_dsp::Baseline::Polynomial { order },
            desk_core::model::Baseline::Smooth { stiffness } => spectro_dsp::Baseline::Smooth { stiffness },
        },
    }
}

pub fn from_dsp(recipe: &spectro_dsp::Recipe) -> Recipe {
    let window = |w: spectro_dsp::Window| match w {
        spectro_dsp::Window::None => Window::None,
        spectro_dsp::Window::Exponential { hz } => Window::Exponential { hz },
        spectro_dsp::Window::Gaussian { lb, gb } => Window::Gaussian { lb, gb },
        spectro_dsp::Window::Sine { ssb } => Window::Sine { ssb },
        spectro_dsp::Window::SineSquared { ssb } => Window::SineSquared { ssb },
    };
    Recipe {
        dims: recipe
            .dims
            .iter()
            .map(|d| DimRecipe {
                window: window(d.window),
                size: d.size,
                phase0: d.phase0,
                phase1: d.phase1,
                pivot: d.pivot,
                magnitude: d.magnitude,
            })
            .collect(),
        baseline: match recipe.baseline {
            spectro_dsp::Baseline::None => desk_core::model::Baseline::None,
            spectro_dsp::Baseline::Polynomial { order } => desk_core::model::Baseline::Polynomial { order },
            spectro_dsp::Baseline::Smooth { stiffness } => desk_core::model::Baseline::Smooth { stiffness },
        },
    }
}

/// Usual settings for raw data, phased automatically where the spectrum is phase-sensitive. If no phase can be found, because
/// hardly anything stands out from the noise, the settings are given without one, and the reason with them.
pub(crate) fn usual_recipe(
    raw: &Dataset,
    vendor: &dyn Fn() -> Vendor,
) -> Result<(spectro_dsp::Recipe, Outcome), spectro_dsp::Error> {
    let mut recipe = spectro_dsp::Recipe::suggest(raw)?;
    if recipe.dims.iter().all(|d| d.magnitude) {
        return Ok((recipe, Outcome::default()));
    }
    let unphased = spectro_dsp::Unphased::new(raw, &recipe)?;
    let outcome = phase(&unphased, &mut recipe, vendor);
    Ok((recipe, outcome))
}

/// One measurement on its way into the project.
struct Incoming {
    finds: Vec<Find>,
    shown: usize,
    own: Option<Recipe>,
    doubt: Option<Text>,
    axes: Vec<AxisInfo>,
    noise: Option<f64>,
    remarks: Vec<String>,
    /// Versions of it that cannot be read.
    unread: Vec<Unread>,
}

/// A file or folder that could not be opened: said at length if it was chosen alone, in short beside others.
struct NotOpened {
    refusal: Refusal,
    short: Unread,
}

fn no_spectra(name: &str, report: &ImportReport) -> NotOpened {
    // A folder recognised as a whole has no place inside itself.
    let at = |path: &str| if path.is_empty() { name.to_owned() } else { path.to_owned() };
    let mut advice = None;
    let (path, text, what) = if let Some(first) = report.recognised.first() {
        let mut text = text!(
            "“{}” was written by {}, whose format is not public, so it cannot be read here.",
            "„{}“ stammt aus {}, dessen Format nicht offengelegt ist; es lässt sich hier nicht lesen.";
            at(&first.path), first.what.en
        );
        if let Some(advice) = &first.advice {
            text.en.push_str(&format!(" {}", advice.en));
            text.de.push_str(&format!(" {}", advice.de));
        }
        advice.clone_from(&first.advice);
        let what = text!(
            "written by {}, whose format is not public",
            "stammt aus {}, dessen Format nicht offengelegt ist"; first.what.en
        );
        (at(&first.path), text, what)
    } else if let Some(first) = report.damaged.first() {
        let place = at(&first.path);
        let text = Text::new(
            format!("The spectra in “{name}” cannot be read. {place}: {}.", first.what.en),
            format!("Die Spektren in „{name}“ lassen sich nicht lesen. {place}: {}.", first.what.de),
        );
        (place, text, first.what.clone())
    } else {
        let text = text!(
            "There are no spectra in “{}” that the app knows.",
            "In „{}“ sind keine Spektren, die die App kennt.";
            name
        );
        (name.to_owned(), text, text!("no spectra that the app knows", "keine Spektren, die die App kennt"))
    };
    let path = if path == name || path.starts_with(&format!("{name}/")) { path } else { format!("{name}/{path}") };
    NotOpened { refusal: Refusal { code: "no_spectra".into(), text }, short: Unread { path, what, advice } }
}

/// So many files are named in one sentence; the rest is counted.
const NAMED: usize = 3;

/// None of several could be opened: each with its reason.
fn none_opened(failed: &[NotOpened]) -> Refusal {
    let mut text = text!(
        "None of the {} files or folders could be opened.",
        "Von den {} Dateien oder Ordnern ließ sich nichts öffnen."; failed.len()
    );
    for NotOpened { short, .. } in failed.iter().take(NAMED) {
        text.en.push_str(&format!(" “{}”: {}.", short.path, short.what.en));
        text.de.push_str(&format!(" „{}“: {}.", short.path, short.what.de));
    }
    if let Some(more) = failed.len().checked_sub(NAMED).filter(|n| *n > 0) {
        text.en.push_str(&format!(" The same goes for {more} more."));
        text.de.push_str(&format!(" Ebenso {more} weitere."));
    }
    Refusal { code: "no_spectra".into(), text }
}

/// Takes files or folders into the project. The originals are only read. What cannot be opened does not keep the rest out; it is
/// named in the last step and in its report.
pub fn import(app: &Arc<App>, actor: &Actor, paths: &[String]) -> Result<Receipt, Refusal> {
    let (mut ready, mut failed) = (Vec::new(), Vec::new());
    let mut looked_at = BTreeSet::new();
    let all: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let mut handed = Vec::new();
    for path in &all {
        match look_into(path) {
            Ok(mut one) => {
                look_for_formulas(app, path, &all, &mut one, &mut looked_at);
                ready.push(one);
            }
            Err(not) => match crate::formula_file::handed_over(path) {
                Some(formula) => handed.push((path.clone(), formula)),
                None => failed.push(*not),
            },
        }
    }
    doubt_what_is_partial(&mut ready, &mut handed);
    let Some(mut last) = ready.pop() else {
        return Err(match failed.len() {
            0 if !handed.is_empty() => Refusal::invalid(text!(
                "That is a molecular formula and no spectrum. Open it together with the spectra, or enter it.",
                "Das ist eine Summenformel und kein Spektrum. Öffne sie zusammen mit den Spektren, oder trage sie ein."
            )),
            0 => Refusal::invalid(text!("Nothing was chosen.", "Es wurde nichts ausgewählt.")),
            1 => failed.remove(0).refusal,
            _ => none_opened(&failed),
        });
    };
    last.report.formulas.extend(handed.into_iter().map(|(_, formula)| formula));
    for one in ready {
        put_in(app, actor, one, &[])?;
    }
    let receipt = put_in(app, actor, last, &failed)?;
    // Only now, because several files and folders may speak about one sample. The spectra are in whatever comes of it.
    if let Err(refusal) = crate::formula_file::settle(app) {
        crate::diagnostics::note(app, "formula", &refusal.code, &refusal.text.en, &[]);
    }
    Ok(receipt)
}

/// What a file or folder holds, before anything of it is in the project. Measured values are not kept here.
struct Ready {
    /// What was chosen.
    opened: PathBuf,
    source: Box<dyn Source>,
    /// Files the readers needed.
    used: BTreeSet<String>,
    incoming: Vec<Incoming>,
    records: Vec<Record>,
    report: ImportReport,
    /// Where measurements and records were found.
    measured: Vec<String>,
}

/// Of several things opened at once each needs a formula that speaks for it: within it, beside it, or handed over from the same folder.
/// If one has none, the formula of the others may be that of another sample.
fn doubt_what_is_partial(ready: &mut [Ready], handed: &mut [(PathBuf, FoundFormula)]) {
    let place = |path: &std::path::Path| path.parent().map(PathBuf::from);
    let places: BTreeSet<_> = ready.iter().map(|r| place(&r.opened)).collect();
    // Folders called after methods, side by side, are of one sample.
    if places.len() == 1 && ready.iter().all(|r| crate::formula_file::names_a_method(r.source.name())) {
        return;
    }
    let found_beside = ready.iter().filter(|r| r.report.formulas.iter().any(|f| f.beside)).map(|r| place(&r.opened));
    let beside: BTreeSet<_> = found_beside.chain(handed.iter().map(|(path, _)| place(path))).collect();
    let speaks_for = |r: &Ready| {
        !r.report.formulas.is_empty()
            || beside.contains(&place(&r.opened))
            || handed.iter().any(|(path, _)| path.starts_with(&r.opened))
    };
    if ready.iter().all(speaks_for) {
        return;
    }
    let all = ready.iter_mut().flat_map(|r| &mut r.report.formulas).chain(handed.iter_mut().map(|(_, f)| f));
    all.for_each(|f| f.unclear = true);
}

/// Whoever puts the formula beside the data has said it once. In the folder first; above it only if there is none.
fn look_for_formulas(
    app: &App,
    path: &std::path::Path,
    all: &[PathBuf],
    ready: &mut Ready,
    looked_at: &mut BTreeSet<PathBuf>,
) {
    let mut found = crate::formula_file::within(&app.chem, ready.source.as_ref(), &ready.measured);
    let used = u32::try_from(found.formulas.len() + found.unusable.len()).unwrap_or(u32::MAX);
    ready.report.ignored = ready.report.ignored.saturating_sub(used);
    if found.formulas.is_empty() {
        // One measurement, and not the folder or archive of a sample.
        let single = ready.measured.iter().all(|m| m.is_empty() || m == ready.source.name());
        let above = crate::formula_file::beside(path, all, single, looked_at);
        found.formulas = above.formulas;
        found.unusable.extend(above.unusable);
    }
    ready.report.formulas = found.formulas;
    ready.report.damaged.extend(found.unusable);
}

fn look_into(path: &std::path::Path) -> Result<Ready, Box<NotOpened>> {
    let source = spectro_io::source::open(path).map_err(|e| {
        // The sentence around it says already that it does not open.
        let reason = ["cannot be opened: ", "cannot be read: "].iter().find_map(|p| e.message.strip_prefix(p));
        let what = crate::words::said(reason.unwrap_or(&e.message));
        let text = Text::new(
            format!("“{}” cannot be opened: {}.", e.path, what.en),
            format!("„{}“ lässt sich nicht öffnen: {}.", e.path, what.de),
        );
        Box::new(NotOpened {
            refusal: Refusal { code: "not_readable".into(), text },
            short: Unread { path: e.path, what, advice: None },
        })
    })?;
    let remembering = Remembering { inner: source.as_ref(), looking: true.into(), read: Mutex::default() };
    let scan = spectro_io::scan(&remembering);
    remembering.looking.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut report =
        ImportReport { ignored: u32::try_from(scan.ignored.len()).unwrap_or(u32::MAX), ..Default::default() };
    let mut groups: Vec<(String, Vec<Find>)> = Vec::new();
    let measured = scan.finds.iter().map(|f| f.path.clone()).collect();
    for find in scan.finds {
        match &find.status {
            FindStatus::Recognised { product } => {
                report.recognised.push(Unread::written_by(find.path.clone(), product));
            }
            FindStatus::Damaged { error } => {
                report.damaged.push(Unread::damaged(error.path.clone(), &error.message));
            }
            FindStatus::Readable => match groups.iter_mut().find(|(g, _)| *g == find.group) {
                Some((_, list)) => list.push(find),
                None => groups.push((find.group.clone(), vec![find])),
            },
        }
    }
    // A record holds no points but an assignment; it is taken in as atoms and correlations.
    let mut records = Vec::new();
    groups.retain(|(_, finds)| {
        let Some(find) = finds.iter().find(|f| f.format == spectro_io::Format::NmreData) else { return true };
        match spectro_io::formats::nmredata::open(&remembering, find) {
            Ok(record) => records.push(record),
            Err(e) => report.damaged.push(Unread::damaged(e.path, &e.message)),
        }
        false
    });
    join_raw_and_processed(&mut groups);
    let mut incoming = Vec::new();
    for (_, finds) in groups {
        match take_in(&remembering, finds) {
            Ok(mut one) => {
                report.damaged.append(&mut one.unread);
                incoming.push(one);
            }
            Err(problem) => report.damaged.push(problem),
        }
    }
    for left in remembering.left_out() {
        report.damaged.push(Unread::damaged(left.path.clone(), left.why));
    }
    // A file may be looked at in several ways; one line about it is enough.
    for list in [&mut report.recognised, &mut report.damaged] {
        let mut seen = BTreeSet::new();
        list.retain(|u| seen.insert((u.path.clone(), u.what.en.clone())));
    }
    report.record = crate::output::nmredata::remarks(&records);
    if incoming.is_empty() && records.is_empty() {
        return Err(Box::new(no_spectra(remembering.name(), &report)));
    }
    let used = std::mem::take(&mut *lock(&remembering.read));
    drop(remembering);
    Ok(Ready { opened: path.to_owned(), source, used, incoming, records, report, measured })
}

/// `failed`: what was chosen together with this one and could not be opened.
fn put_in(app: &Arc<App>, actor: &Actor, ready: Ready, failed: &[NotOpened]) -> Result<Receipt, Refusal> {
    let Ready { source, used, incoming, records, mut report, .. } = ready;
    report.others = failed.iter().map(|f| f.short.clone()).collect();
    let name = source.name().to_owned();
    let mut files = Vec::new();
    for path in used {
        let Ok(content) = source.read(&path) else { continue };
        files.push((path, content));
    }
    let finds: Vec<&Find> = incoming.iter().flat_map(|i| &i.finds).collect();
    let finds = serde_json::to_vec(&finds).unwrap_or_default();
    // The path on this computer is nobody's business once the project is passed on.
    let command = Command::DataImport { paths: vec![name.clone()] };
    app.change(|desk| {
        let mut stored = Vec::new();
        for (path, content) in &files {
            let sha256 = desk.store().put_file(content)?;
            stored.push(StoredFile { path: path.clone(), bytes: content.len() as u64, sha256 });
        }
        let id = desk.next_id(Kind::Source);
        desk.store().put_artefact(id.as_str(), FINDS, "application/json", &finds)?;
        desk.store().put_artefact(
            id.as_str(),
            REPORT,
            "application/json",
            &serde_json::to_vec(&report).unwrap_or_default(),
        )?;
        desk.record(actor, command, None, |tx| {
            let source = tx.new_id(Kind::Source);
            tx.put(SourceFiles { id: source.clone(), name: name.clone(), files: stored });
            let count = incoming.len();
            let mut created = vec![source.clone()];
            let mut solvents = BTreeSet::new();
            for one in incoming {
                let Some(first) = one.finds.first() else { continue };
                let experiment = first.experiment.clone();
                let id = tx.new_id(Kind::Spectrum);
                let kind = kind_of(experiment.kind);
                // The course of a run over time is no experiment of its own, but should be recognised.
                let over_time = kind == SpectrumKind::Unknown && one.axes.first().is_some_and(|a| a.unit == "s");
                let label = free_label(tx, if over_time { "Chromatogram" } else { kind_name(kind) }, &id);
                let mut versions: Vec<Version> = one
                    .finds
                    .iter()
                    .map(|f| Version { part: f.part.clone(), raw: f.domain == Domain::Time, recipe: None, doubt: None })
                    .collect();
                if let Some(recipe) = one.own {
                    versions.push(Version { part: OWN.into(), raw: false, recipe: Some(recipe), doubt: one.doubt });
                }
                if let Some(text) = experiment.solvent.as_deref().filter(|s| !s.trim().is_empty()) {
                    solvents.insert(crate::solvents::known(text));
                }
                tx.put(Spectrum {
                    id: id.clone(),
                    source: source.clone(),
                    path: first.path.clone(),
                    label,
                    title: experiment.title,
                    kind,
                    kind_basis: experiment.basis,
                    kind_origin: Origin::computed("reader", ""),
                    solvent: experiment.solvent,
                    pulse_sequence: experiment.pulse_sequence,
                    edited: experiment.edited,
                    non_uniform: experiment.non_uniform,
                    versions,
                    shown: u32::try_from(one.shown).unwrap_or(0),
                    reference: vec![0.0; one.axes.len()],
                    axes: one.axes,
                    reference_basis: None,
                    noise: one.noise,
                    remarks: one.remarks,
                });
                created.push(id);
            }
            // One solvent in all spectra: that is the solvent of the sample, unless somebody said otherwise. Another text in
            // that place stays with the spectrum, where people can read it.
            if let (1, Some(Some(solvent))) = (solvents.len(), solvents.into_iter().next()) {
                let mut sample = tx.get::<Sample>(&"sample".into()).cloned().unwrap_or_else(|| tx.base().sample());
                if sample.solvent.is_none() {
                    sample.solvent = Some(solvent);
                    sample.solvent_origin = Some(Origin::computed("reader", ""));
                    tx.put(sample);
                }
            }
            let mut text = text!(
                "Opened “{}”: {} ⟨spectrum|spectra⟩", "„{}“ geöffnet: {} ⟨Spektrum|Spektren⟩"; name, count
            );
            // One case has one assignment. Further records of the file are other compounds.
            if let Some(record) = records.first() {
                let taken = crate::output::nmredata::take_in(tx, record)?;
                let what = crate::output::nmredata::summary(&taken);
                created.extend(taken.created);
                let spectra = text!("{} ⟨spectrum|spectra⟩", "{} ⟨Spektrum|Spektren⟩"; count);
                text = Text::new(
                    format!("Opened “{name}”: {}, {}", what.en, spectra.en),
                    format!("„{name}“ geöffnet: {}, {}", what.de, spectra.de),
                );
            }
            // Their names stand in the report. Here they would stay in a copy that is passed on without names.
            if !failed.is_empty() {
                let others = text!(
                    "{} ⟨other file|other files⟩ could not be opened",
                    "{} ⟨weitere Datei ließ|weitere Dateien ließen⟩ sich nicht öffnen"; failed.len()
                );
                text.en.push_str(&format!("; {}", others.en));
                text.de.push_str(&format!("; {}", others.de));
            }
            Ok(Done::with(text, created))
        })
    })
}

/// `HMBC.dx` and `HMBC_fid.dx` are one measurement exported twice: once processed, once as raw data.
fn join_raw_and_processed(groups: &mut Vec<(String, Vec<Find>)>) {
    let stem = |find: &Find| -> Option<String> {
        let path = find.path.to_lowercase();
        let (stem, _) = path.rsplit_once('.')?;
        let end = ["_fid", "-fid", " fid", ".fid", "_raw", "-raw"].iter().find_map(|e| stem.strip_suffix(e));
        Some(end.unwrap_or(stem).to_owned())
    };
    let single = |finds: &[Find], domain: Domain| {
        matches!(finds, [one] if one.domain == domain).then(|| finds.first().and_then(stem)).flatten()
    };
    let mut at = 0;
    while at < groups.len() {
        let partner = single(&groups[at].1, Domain::Time).and_then(|name| {
            let raw = groups[at].1.first()?;
            groups.iter().position(|(_, other)| {
                single(other, Domain::Frequency).as_ref() == Some(&name)
                    && other.first().is_some_and(|o| {
                        o.format == raw.format
                            && o.dimensions == raw.dimensions
                            && o.experiment.kind == raw.experiment.kind
                    })
            })
        });
        if let Some(partner) = partner {
            let (_, raw) = groups.remove(at);
            let partner = if partner > at { partner - 1 } else { partner };
            groups[partner].1.extend(raw);
        } else {
            at += 1;
        }
    }
}

/// Beside the spectra, spectrometers keep displays of their own: a single row taken during a 2D measurement, profiles of
/// the shim. They have fewer dimensions than the measurement or a scale no nucleus has.
fn is_a_display(data: &Dataset, dimensions: usize) -> bool {
    data.axes.len() < dimensions
        || data.axes.iter().any(|a| {
            #[allow(clippy::cast_precision_loss)]
            let last = a.value(a.size.saturating_sub(1) as f64);
            a.unit == spectro_io::data::Unit::Ppm
                && matches!(a.nucleus.as_deref(), Some("1H" | "13C" | "15N" | "19F" | "31P"))
                && (a.first.abs() > 1000.0 || last.abs() > 1000.0)
        })
}

/// Reads all versions of a measurement and decides which one is shown first: the one the spectroscopist saw.
fn take_in(source: &dyn Source, mut finds: Vec<Find>) -> Result<Incoming, Unread> {
    finds.sort_by_key(|f| f.domain == Domain::Time);
    let mut remarks = Vec::new();
    let mut read = Vec::new();
    let mut unread = Vec::new();
    for find in finds {
        match spectro_io::read(source, &find) {
            Ok(data) if data.is_consistent() => read.push((find, data)),
            Ok(_) => unread.push(Unread::damaged(find.path.clone(), "the data do not fit their axes")),
            Err(e) => unread.push(Unread::damaged(e.path, &e.message)),
        }
    }
    let dimensions = read.iter().map(|(_, d)| d.axes.len()).max().unwrap_or(0);
    let before = read.len();
    read.retain(|(_, data)| !is_a_display(data, dimensions));
    if read.is_empty() && before > 0 {
        return Err(Unread::damaged(String::new(), "a display of the spectrometer, not a spectrum"));
    }
    let is_scatter = |data: &Dataset| data.vertical.as_ref().is_some_and(|v| v.quantity == Some(Quantity::Variance));
    let before = read.len();
    read.retain(|(_, data)| !is_scatter(data));
    let scatter = read.len() < before;
    if read.is_empty() && scatter {
        return Err(Unread::damaged(String::new(), "the variance of a measurement, not a spectrum"));
    }
    let Some((find, first)) = read.first() else {
        return Err(unread.pop().unwrap_or_else(|| Unread::damaged(String::new(), "the data do not fit their axes")));
    };
    remarks.extend(first.remarks.iter().cloned());
    if scatter {
        remarks
            .push("the file also holds the variance of the measurement; it is not a spectrum and was left out".into());
    }
    let direction = crate::marks::direction(first);
    if !crate::marks::is_nmr(first) && direction.assumed {
        let way = if direction.down { "down" } else { "up" };
        remarks.push(format!("the file does not say whether its bands point up or down; {way} was assumed"));
    }
    let mut own = None;
    let mut doubt = None;
    let mut processed = None;
    if first.axes.iter().any(|a| a.domain == Domain::Time) && !first.experiment.non_uniform {
        let known: Vec<Find> = read.iter().map(|(find, _)| find.clone()).collect();
        let made = usual_recipe(first, &|| Vendor::of(source, &known, find))
            .and_then(|(recipe, phased)| Ok((spectro_dsp::process(first, &recipe)?, recipe, phased)));
        match made {
            Ok((spectrum, recipe, phased)) => {
                remarks.extend(phased.failure.map(|e| format!("not phased automatically: {e}")));
                remarks.extend(phased.note.map(|note| note.en));
                doubt = phased.doubt;
                own = Some(from_dsp(&recipe));
                processed = Some(spectrum);
            }
            Err(e) => remarks.push(e.to_string()),
        }
    }
    let shown_data = processed.as_ref().unwrap_or(first);
    let axes = axes_of(shown_data);
    let noise = Some(crate::marks::noise(shown_data).sigma).filter(|s| *s > 0.0);
    let finds: Vec<Find> = read.into_iter().map(|(find, _)| find).collect();
    let shown = if own.is_some() { finds.len() } else { 0 };
    Ok(Incoming { finds, shown, own, doubt, axes, noise, remarks, unread })
}

/// A spectrum in memory, as it is shown: axes with referencing applied.
pub struct Loaded {
    pub data: Dataset,
    pub noise: spectro_dsp::noise::Noise,
    /// Reduced copies for drawing from far away; empty in 1D.
    pub layers: Vec<spectro_dsp::view::Layer>,
}

impl Loaded {
    pub fn new(data: Dataset) -> Self {
        let noise = crate::marks::noise(&data);
        let layers = match data.shape().as_slice() {
            [rows, columns] => spectro_dsp::view::pyramid(&data.block.re, *rows, *columns, 1),
            _ => Vec::new(),
        };
        Self { data, noise, layers }
    }

    /// Axes and noise as JSON; numbers as f32, little endian, in 2D followed by the reduced copies.
    pub fn describe(&self, id: &Id) -> (Value, Vec<u8>) {
        let data = &self.data;
        let axes: Vec<Value> = data
            .axes
            .iter()
            .map(|a| {
                json!({
                    "size": a.size, "first": a.first, "step": a.step, "nucleus": a.nucleus, "unit": unit_name(a.unit),
                    "mhz": a.reference_mhz, "time": a.domain == Domain::Time,
                })
            })
            .collect();
        let extra: usize = self.layers.iter().map(|l| l.values.len()).sum();
        let mut bytes = Vec::with_capacity((data.block.re.len() + extra) * 4);
        #[allow(clippy::cast_possible_truncation)] // drawing needs no more than single precision
        bytes.extend(data.block.re.iter().flat_map(|v| (*v as f32).to_le_bytes()));
        let mut levels = Vec::new();
        if let [rows, columns] = data.shape().as_slice() {
            levels.push([*columns, *rows]);
            for layer in &self.layers {
                levels.push([layer.columns, layer.rows]);
                bytes.extend(layer.values.iter().flat_map(|v| v.to_le_bytes()));
            }
        }
        let (mut low, mut high) = (0.0f64, 0.0f64);
        for v in data.block.re.iter().filter(|v| v.is_finite()) {
            low = low.min(*v);
            high = high.max(*v);
        }
        let head = json!({
            "spectrum": id, "axes": axes, "levels": levels, "noise": self.noise.sigma, "offset": self.noise.offset,
            "low": low, "high": high, "x": data.x, "sticks": crate::marks::is_sticks(data),
            "down": !crate::marks::is_nmr(data) && crate::marks::direction(data).down,
        });
        (head, bytes)
    }
}

type Kept = (String, Arc<Loaded>);

/// The spectra looked at last. A 2D matrix takes some ten megabytes, so only a few are kept.
#[derive(Default)]
pub struct SpectrumCache {
    kept: Mutex<Vec<Kept>>,
}

const KEPT: usize = 24;

impl SpectrumCache {
    pub fn clear(&self) {
        lock(&self.kept).clear();
    }
}

/// `spectrum 17`: a single spectrum of a mass spectrometry run.
pub(crate) fn is_of_run(part: &str) -> bool {
    part.strip_prefix("spectrum ").is_some_and(|n| n.parse::<u32>().is_ok_and(|n| n > 0))
}

pub(crate) fn unreadable(spectrum: &Spectrum, why: &str) -> Refusal {
    let why = crate::words::said(why);
    Refusal {
        code: "not_readable".into(),
        text: Text::new(
            format!("{} cannot be read: {}.", spectrum.label, why.en),
            format!("{} lässt sich nicht lesen: {}.", spectrum.label, why.de),
        ),
    }
}

/// Files that did not survive a damaged project. The store knows files by their content, so taking in the original once more
/// brings them back for this spectrum as well.
fn lost() -> Refusal {
    Refusal {
        code: "lost".into(),
        text: text!(
            "Measured data of this spectrum are lost because the project file was damaged. Open the original again.",
            "Messdaten dieses Spektrums sind verloren, weil die Projektdatei beschädigt war. Öffne das Original noch einmal."
        ),
    }
}

/// Whether a file of a source lies where the spectrum was found: it is that file, or in that folder.
fn belongs_to(file: &str, spectrum: &Spectrum) -> bool {
    let rest = file.strip_prefix(spectrum.path.as_str());
    spectrum.path.is_empty() || rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

impl App {
    /// The files a spectrum was taken in with. Those of other spectra may be lost; of its own none, because a reader that
    /// misses one could take another value in its place.
    pub(crate) fn stored_source(&self, spectrum: &Spectrum) -> Result<(MemorySource, Vec<Find>), Refusal> {
        let source = &spectrum.source;
        self.with_desk(|desk| {
            // Whoever looks back sees spectra whose import has been taken back since; their files are still there.
            let known = desk.journal().last_known(source).and_then(|e| SourceFiles::of(e));
            let files = known.ok_or_else(|| Refusal::not_found(source))?;
            let mut contents = Vec::new();
            for file in &files.files {
                match desk.store().file(&file.sha256) {
                    Ok(content) => contents.push((file.path.clone(), content)),
                    Err(StoreError::Damaged(_)) if belongs_to(&file.path, spectrum) => return Err(lost()),
                    Err(StoreError::Damaged(_)) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            let finds = desk.store().artefact(source.as_str(), FINDS)?.unwrap_or_default();
            Ok((MemorySource::new(files.name.clone(), contents), serde_json::from_slice(&finds).unwrap_or_default()))
        })
    }

    /// What the vendor's software made of the measurement of a spectrum; nothing if that cannot be told.
    pub(crate) fn vendor_of(&self, spectrum: &Spectrum) -> Vendor {
        let Ok((source, finds)) = self.stored_source(spectrum) else { return Vendor::default() };
        let raw = finds.iter().find(|f| f.path == spectrum.path && f.domain == Domain::Time);
        raw.map_or_else(Vendor::default, |raw| Vendor::of(&source, &finds, raw))
    }

    /// A version of a spectrum exactly as the file holds it.
    pub fn read_version(&self, spectrum: &Spectrum, part: &str) -> Result<Dataset, Refusal> {
        let (source, finds) = self.stored_source(spectrum)?;
        let known = finds.iter().find(|f| f.path == spectrum.path && f.part == part).cloned();
        // The single spectra of a run are not listed; the reader finds them by their number.
        let of_run = || {
            let run = finds.iter().find(|f| f.path == spectrum.path && f.format == spectro_io::Format::MzMl)?;
            is_of_run(part).then(|| Find { part: part.to_owned(), ..run.clone() })
        };
        let find = known.or_else(of_run).ok_or_else(|| unreadable(spectrum, "this version is missing"))?;
        spectro_io::read(&source, &find).map_err(|e| unreadable(spectrum, &e.message))
    }

    pub fn raw_version(&self, spectrum: &Spectrum) -> Result<Dataset, Refusal> {
        let raw = spectrum.versions.iter().find(|v| v.raw).ok_or_else(|| {
            Refusal::invalid(text!(
                "{} has no raw data to process.",
                "Zu {} gibt es keine Rohdaten, die sich verarbeiten ließen.";
                spectrum.label
            ))
        })?;
        self.read_version(spectrum, &raw.part)
    }

    /// The version shown at the moment, from memory if possible.
    pub fn loaded(&self, id: &Id) -> Result<(Spectrum, Arc<Loaded>), Refusal> {
        self.loaded_after(None, id)
    }

    /// The version shown after an earlier step.
    fn loaded_after(&self, step: Option<u64>, id: &Id) -> Result<(Spectrum, Arc<Loaded>), Refusal> {
        let state = self.state_after(step)?;
        let spectrum = state.get::<Spectrum>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
        let version = spectrum
            .versions
            .get(spectrum.shown as usize)
            .ok_or_else(|| unreadable(&spectrum, "this version is missing"))?;
        let recipe = serde_json::to_string(&version.recipe).unwrap_or_default();
        let name = format!("{} {} {} {recipe} {:?}", spectrum.source, spectrum.path, version.part, spectrum.reference);
        if let Some((_, loaded)) = lock(&self.spectra.kept).iter().find(|(n, _)| *n == name) {
            return Ok((spectrum.clone(), Arc::clone(loaded)));
        }
        let mut data = match &version.recipe {
            None => self.read_version(&spectrum, &version.part)?,
            Some(recipe) => {
                let raw = self.raw_version(&spectrum)?;
                spectro_dsp::process(&raw, &to_dsp(recipe)).map_err(|e| unreadable(&spectrum, &e.to_string()))?
            }
        };
        for (axis, offset) in data.axes.iter_mut().zip(&spectrum.reference) {
            axis.first += offset;
        }
        let loaded = Arc::new(Loaded::new(data));
        let mut kept = lock(&self.spectra.kept);
        kept.push((name, Arc::clone(&loaded)));
        if kept.len() > KEPT {
            kept.remove(0);
        }
        Ok((spectrum, loaded))
    }

    /// Axes, noise and numbers of the version shown, see [`Loaded::describe`].
    pub fn spectrum_data(&self, id: &Id) -> Result<(Value, Vec<u8>), Refusal> {
        self.spectrum_data_after(None, id)
    }

    /// The same after an earlier step.
    pub fn spectrum_data_after(&self, step: Option<u64>, id: &Id) -> Result<(Value, Vec<u8>), Refusal> {
        let (spectrum, loaded) = self.loaded_after(step, id)?;
        let (mut head, bytes) = loaded.describe(&spectrum.id);
        if spectrum.edited == Some(true)
            && let Some(head) = head.as_object_mut()
        {
            head.insert("ch_up".into(), ch_up(&loaded.data, loaded.noise.sigma).into());
        }
        Ok((head, bytes))
    }

    pub fn import_report(&self, source: &Id) -> Result<ImportReport, Refusal> {
        let bytes = self.with_desk(|desk| Ok(desk.store().artefact(source.as_str(), REPORT)?))?;
        Ok(bytes.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
    }
}

/// Whether CH and CH3 are the positive ones in an edited HSQC as it stands: that depends on who phased it. Above 120 ppm lie the CH of
/// double bonds and rings and hardly a CH2, below 20 ppm mostly CH3. None if there are no clear signals in either place.
fn ch_up(data: &Dataset, sigma: f64) -> Option<bool> {
    let [carbon, proton] = data.axes.as_slice() else { return None };
    let extremes = |from: f64, to: f64| {
        let rows = (0..carbon.size).filter(|i| (from..to).contains(&carbon.value(*i as f64)));
        let values = rows.filter_map(|i| data.block.re.get(i * proton.size..(i + 1) * proton.size)).flatten();
        values.fold((0.0f64, 0.0f64), |(low, high), v| (low.min(*v), high.max(*v)))
    };
    [(120.0, 165.0), (5.0, 20.0)].into_iter().find_map(|(from, to)| {
        let (low, high) = extremes(from, to);
        let clear = high.max(-low) > 20.0 * sigma && (high > -2.0 * low || -low > 2.0 * high);
        clear.then_some(high > -low)
    })
}

/// For messages in both languages.
pub fn name_of(spectrum: &Spectrum) -> Text {
    Text::new(spectrum.label.clone(), spectrum.label.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectro_io::data::{Axis, Block, Unit};
    use spectro_io::experiment::{Experiment, ExperimentKind};

    fn find(path: &str, domain: Domain, kind: ExperimentKind) -> Find {
        Find {
            format: spectro_io::Format::JcampDx,
            path: path.into(),
            part: String::new(),
            group: path.into(),
            domain,
            dimensions: 2,
            experiment: Experiment { kind, ..Experiment::unknown() },
            status: FindStatus::Readable,
        }
    }

    #[test]
    fn raw_and_processed_exports_of_a_measurement_are_one_spectrum() {
        let list = [
            find("HMBC.dx", Domain::Frequency, ExperimentKind::Hmbc),
            find("HMBC_fid.dx", Domain::Time, ExperimentKind::Hmbc),
            find("COSY_fid.dx", Domain::Time, ExperimentKind::Cosy),
            find("HSQC.dx", Domain::Frequency, ExperimentKind::Hsqc),
            find("other/HSQC_fid.dx", Domain::Time, ExperimentKind::Hsqc),
        ];
        let mut groups: Vec<(String, Vec<Find>)> = list.into_iter().map(|f| (f.group.clone(), vec![f])).collect();
        join_raw_and_processed(&mut groups);
        let sizes: Vec<(String, usize)> = groups.iter().map(|(g, f)| (g.clone(), f.len())).collect();
        assert_eq!(
            sizes,
            [("HMBC.dx".into(), 2), ("COSY_fid.dx".into(), 1), ("HSQC.dx".into(), 1), ("other/HSQC_fid.dx".into(), 1)]
        );
    }

    #[test]
    fn displays_of_the_spectrometer_are_no_spectra() {
        let axis = |first: f64, step: f64| {
            let mut axis = Axis::new(4, Domain::Frequency, Unit::Ppm, first, step);
            axis.nucleus = Some("1H".into());
            axis
        };
        let data = |axes: Vec<Axis>| Dataset::new(axes, Block::real(vec![0.0; 4]), Experiment::unknown());
        assert!(!is_a_display(&data(vec![axis(12.0, -4.0)]), 1));
        // One row taken while the 2D measurement was running, and a profile of the shim.
        assert!(is_a_display(&data(vec![axis(12.0, -4.0)]), 2));
        assert!(is_a_display(&data(vec![axis(12_498.9, -8_300.0)]), 1));
    }
}
