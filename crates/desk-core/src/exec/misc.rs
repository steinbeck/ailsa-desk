//! Project, sample, spectra, peaks and notes.

use super::{Context, Done, Refusal, Result, counted, find, remove_with_dependants};
use crate::model::{
    Actor, Atom, ExactMass, Id, Kind, Note, Origin, Peak, PeakRole, Project, Sample, SourceFiles, Spectrum,
    SpectrumKind, Stored,
};
use crate::state::Transaction;
use crate::text;
use crate::text::Text;
use case_engine::formula::{Formula, split_charge};

pub fn project_set(tx: &mut Transaction<'_>, title: &Option<String>, remarks: &Option<String>) -> Result {
    let mut project = tx.get::<Project>(&"project".into()).cloned().unwrap_or_else(|| Project {
        id: "project".into(),
        title: String::new(),
        remarks: String::new(),
    });
    if let Some(title) = title {
        project.title = title.trim().to_owned();
    }
    if let Some(remarks) = remarks {
        project.remarks.clone_from(remarks);
    }
    tx.put(project);
    // The title itself is not repeated: it may name the compound, and the record is read in more places than the title.
    Ok(Done::new(match (title, remarks) {
        (Some(_), None) => text!("Named the project", "Projekt benannt"),
        (None, Some(_)) => text!("Changed the remarks of the project", "Bemerkungen des Projekts geändert"),
        _ => text!("Changed title and remarks of the project", "Titel und Bemerkungen des Projekts geändert"),
    }))
}

/// `+1`, `-1`, `0`.
fn signed(charge: i8) -> String {
    if charge == 0 { "0".into() } else { format!("{charge:+}") }
}

/// `C5H14NO+`, `C4H4O4 2-`, as people write it and [`split_charge`] reads it.
pub fn with_charge(formula: &str, charge: i8) -> String {
    let sign = if charge < 0 { '-' } else { '+' };
    match charge.unsigned_abs() {
        0 => formula.to_owned(),
        1 => format!("{formula}{sign}"),
        n => format!("{formula} {n}{sign}"),
    }
}

pub fn sample_set(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    formula: &Option<String>,
    charge: Option<i8>,
    solvent: &Option<String>,
    exact_mass: &Option<ExactMass>,
) -> Result {
    let mut sample: Sample = tx.get(&"sample".into()).cloned().unwrap_or_else(|| tx.base().sample());
    let given = (sample.formula.clone(), sample.charge);
    let mut said = Vec::new();
    let (formula, written) = match formula {
        Some(text) => {
            let (text, written) = split_charge(text);
            (Some(text), written)
        }
        None => (None, None),
    };
    let charge = charge.or(written);
    if let Some(charge) = charge {
        if !(-4..=4).contains(&charge) {
            return Err(Refusal::invalid(text!(
                "Ions with charges from -4 to +4 are supported.",
                "Unterstützt werden Ionen mit Ladungen von -4 bis +4."
            )));
        }
        if charge != sample.charge || formula.is_none() {
            said.push(text!("charge {}", "Ladung {}"; signed(charge)));
        }
        sample.charge = charge;
    }
    if let Some(text) = formula {
        if text.is_empty() {
            sample.formula = String::new();
            sample.formula_origin = None;
            sample.formula_file = None;
            said.push(text!("no formula", "keine Summenformel"));
        } else {
            let parsed = Formula::parse(&text).map_err(|e| match e {
                case_engine::formula::FormulaError::Syntax(t) => Refusal::invalid(text!(
                    "“{}” is not a molecular formula. Write it like C10H14O2, an ion like C5H14NO+.",
                    "„{}“ ist keine Summenformel. Schreibweise: C10H14O2, für ein Ion C5H14NO+.";
                    t
                )),
                case_engine::formula::FormulaError::Element(e) => Refusal::invalid(text!(
                    "The element {} is not supported.",
                    "Das Element {} wird nicht unterstützt.";
                    e
                )),
            })?;
            let before = std::mem::replace(&mut sample.formula, parsed.to_string());
            if before != sample.formula {
                sample.formula_file = None;
            }
            // An AI that names the formula once more, beside a solvent for instance, has not made it its own.
            let repeated = matches!(cx.actor, Actor::Ai { .. }) && given == (sample.formula.clone(), sample.charge);
            if !repeated {
                sample.formula_origin = Some(cx.origin());
                said.push(text!("formula {}", "Summenformel {}"; with_charge(&sample.formula, sample.charge)));
            }
        }
    }
    // Whoever entered it: what an AI wrote down may be what the person told it.
    if matches!(cx.actor, Actor::Ai { .. }) && !given.0.is_empty() && given != (sample.formula.clone(), sample.charge) {
        return Err(Refusal::not_allowed(text!(
            "A molecular formula is entered, and only people change it. If the spectra do not fit it, say which signals speak against it and why, and go on with what does not depend on it.",
            "Eine Summenformel ist eingetragen, und nur Menschen ändern sie. Passen die Spektren nicht dazu, sag, welche Signale warum dagegen sprechen, und arbeite an dem weiter, was nicht davon abhängt."
        )));
    }
    if let Ok(formula) = Formula::parse(&sample.formula)
        && (charge.is_some() || !said.is_empty())
    {
        let twice = formula.unsaturation_doubled(i32::from(sample.charge));
        if twice < 0 || twice % 2 != 0 {
            let shown = with_charge(&sample.formula, sample.charge);
            return Err(Refusal::invalid(if sample.charge == 0 {
                text!(
                    "No closed-shell molecule has the formula {}: the number of hydrogens does not fit the valences. If it is an ion, write its charge behind it, as in {}+.",
                    "Kein geschlossenschaliges Molekül hat die Formel {}: Die Zahl der Wasserstoffe passt nicht zu den Wertigkeiten. Ist es ein Ion, schreib die Ladung dahinter, etwa {}+.";
                    shown, shown
                )
            } else {
                text!(
                    "No closed-shell ion has the formula {}: the number of hydrogens does not fit the valences and the charge.",
                    "Kein geschlossenschaliges Ion hat die Formel {}: Die Zahl der Wasserstoffe passt nicht zu Wertigkeiten und Ladung.";
                    shown
                )
            }));
        }
    }
    if let Some(solvent) = solvent {
        let solvent = solvent.trim();
        sample.solvent = (!solvent.is_empty()).then(|| solvent.to_owned());
        sample.solvent_origin = sample.solvent.as_ref().map(|_| cx.origin());
        said.push(text!("solvent {}", "Lösungsmittel {}"; solvent));
    }
    if let Some(mass) = exact_mass {
        if !(mass.mz.is_finite() && mass.mz > 0.0 && mass.tolerance_ppm > 0.0) {
            return Err(Refusal::invalid(text!("This is not a usable mass.", "Das ist keine brauchbare Masse.")));
        }
        sample.exact_mass = Some(mass.clone());
        said.push(text!("exact mass {:.4}", "exakte Masse {:.4}"; mass.mz));
    }
    tx.put(sample);
    Ok(Done::new(Text::new(
        format!("Set {}", said.iter().map(|t| t.en.as_str()).collect::<Vec<_>>().join(", ")),
        format!("Gesetzt: {}", said.iter().map(|t| t.de.as_str()).collect::<Vec<_>>().join(", ")),
    )))
}

pub fn data_remove(tx: &mut Transaction<'_>, source: &Id) -> Result {
    let files = find::<SourceFiles>(tx, source)?;
    let base = tx.base();
    let spectra: Vec<Id> = base.all::<Spectrum>().filter(|s| &s.source == source).map(|s| s.id.clone()).collect();
    let count = spectra.len();
    remove_with_dependants(tx, base, &spectra);
    remove_with_dependants(tx, base, std::slice::from_ref(source));
    Ok(Done::new(
        text!("Removed “{}” with {} ⟨spectrum|spectra⟩", "„{}“ mit {} ⟨Spektrum|Spektren⟩ entfernt"; files.name, count),
    ))
}

pub fn set_kind(tx: &mut Transaction<'_>, cx: &Context<'_>, id: &Id, kind: SpectrumKind) -> Result {
    let mut spectrum = find::<Spectrum>(tx, id)?;
    let two = matches!(
        kind,
        SpectrumKind::Cosy
            | SpectrumKind::Tocsy
            | SpectrumKind::Noesy
            | SpectrumKind::Roesy
            | SpectrumKind::Hsqc
            | SpectrumKind::Hmqc
            | SpectrumKind::Hmbc
            | SpectrumKind::HsqcTocsy
            | SpectrumKind::Inadequate
            | SpectrumKind::Other2d
    );
    if kind != SpectrumKind::Unknown && two != (spectrum.axes.len() == 2) {
        let n = spectrum.axes.len();
        return Err(Refusal::invalid(Text::new(
            format!(
                "{} has {}; that does not fit the experiment chosen.",
                spectrum.label,
                counted(n, "dimension", "dimensions")
            ),
            format!(
                "{} hat {}; das passt nicht zum gewählten Experiment.",
                spectrum.label,
                counted(n, "Dimension", "Dimensionen")
            ),
        )));
    }
    spectrum.kind = kind;
    spectrum.kind_basis = if cx.why.is_empty() { "set by hand".into() } else { cx.why.to_owned() };
    spectrum.kind_origin = cx.origin();
    let name = kind_name(kind);
    let text = text!("{} is a {} spectrum", "{} ist ein {}-Spektrum"; spectrum.label, name);
    spectrum.label = free_label(tx, name, id);
    tx.put(spectrum);
    Ok(Done::new(text))
}

/// `HMBC`, or `HMBC (2)` if another spectrum already has that name.
pub fn free_label(tx: &Transaction<'_>, name: &str, own: &Id) -> String {
    let taken: Vec<&str> =
        tx.all::<Spectrum>().into_iter().filter(|s| &s.id != own).map(|s| s.label.as_str()).collect();
    if !taken.contains(&name) {
        return name.to_owned();
    }
    (2..).map(|n| format!("{name} ({n})")).find(|l| !taken.contains(&l.as_str())).unwrap_or_else(|| name.to_owned())
}

pub fn kind_name(kind: SpectrumKind) -> &'static str {
    match kind {
        SpectrumKind::Proton => "1H",
        SpectrumKind::Carbon => "13C",
        SpectrumKind::Dept45 => "DEPT-45",
        SpectrumKind::Dept90 => "DEPT-90",
        SpectrumKind::Dept135 => "DEPT-135",
        SpectrumKind::Apt => "APT",
        SpectrumKind::Other1d => "1D",
        SpectrumKind::Cosy => "COSY",
        SpectrumKind::Tocsy => "TOCSY",
        SpectrumKind::Noesy => "NOESY",
        SpectrumKind::Roesy => "ROESY",
        SpectrumKind::Hsqc => "HSQC",
        SpectrumKind::Hmqc => "HMQC",
        SpectrumKind::Hmbc => "HMBC",
        SpectrumKind::HsqcTocsy => "HSQC-TOCSY",
        SpectrumKind::Inadequate => "INADEQUATE",
        SpectrumKind::Other2d => "2D",
        SpectrumKind::MassSpectrum => "MS",
        SpectrumKind::Infrared => "IR",
        SpectrumKind::Raman => "Raman",
        SpectrumKind::UvVis => "UV/Vis",
        SpectrumKind::Unknown => "?",
    }
}

pub fn set_role(tx: &mut Transaction<'_>, cx: &Context<'_>, ids: &[Id], role: PeakRole) -> Result {
    for id in ids {
        let mut peak = find::<Peak>(tx, id)?;
        peak.role = role;
        peak.origin = cx.origin();
        tx.put(peak);
    }
    let role = match role {
        PeakRole::Signal => text!("signal", "Signal"),
        PeakRole::Solvent => text!("solvent", "Lösungsmittel"),
        PeakRole::Impurity => text!("impurity", "Verunreinigung"),
        PeakRole::Artefact => text!("artefact", "Artefakt"),
        PeakRole::Unsure => text!("unsure", "unsicher"),
    };
    Ok(Done::new(Text::new(
        format!("Marked {} as {}", counted(ids.len(), "peak", "peaks"), role.en),
        format!("{} als {} markiert", counted(ids.len(), "Signal", "Signale"), role.de),
    )))
}

pub fn remove_peaks(tx: &mut Transaction<'_>, ids: &[Id]) -> Result {
    for id in ids {
        find::<Peak>(tx, id)?;
    }
    let base = tx.base();
    let used: Vec<String> = base
        .all::<Atom>()
        .filter(|a| a.peak.as_ref().is_some_and(|p| ids.contains(p)))
        .map(|a| a.label.clone())
        .collect();
    remove_with_dependants(tx, base, ids);
    let mut text = Text::new(
        format!("Removed {}", counted(ids.len(), "peak", "peaks")),
        format!("{} entfernt", counted(ids.len(), "Signal", "Signale")),
    );
    if !used.is_empty() {
        let names = super::list(&used);
        text.en.push_str(&format!("; {} keep their shift without a peak", names.en));
        text.de.push_str(&format!("; {} behalten ihre Verschiebung ohne Signal", names.de));
    }
    Ok(Done::new(text))
}

pub fn remove<T: Stored>(tx: &mut Transaction<'_>, ids: &[Id], one: &Text, many: &Text) -> Result {
    for id in ids {
        find::<T>(tx, id)?;
    }
    let base = tx.base();
    remove_with_dependants(tx, base, ids);
    let name = if ids.len() == 1 { one } else { many };
    Ok(Done::new(Text::new(
        format!("Removed {} {}", ids.len(), name.en),
        format!("{} {} entfernt", ids.len(), name.de),
    )))
}

pub fn note_add(tx: &mut Transaction<'_>, cx: &Context<'_>, about: &Option<Id>, text: &str) -> Result {
    if let Some(id) = about.as_ref().filter(|id| !tx.exists(id)) {
        return Err(Refusal::not_found(id));
    }
    if text.trim().is_empty() {
        return Err(Refusal::invalid(text!("The note is empty.", "Die Notiz ist leer.")));
    }
    let id = tx.new_id(Kind::Note);
    tx.put(Note { id: id.clone(), about: about.clone(), text: text.trim().to_owned(), origin: Origin::of(cx.actor) });
    Ok(Done::with(text!("Wrote a note", "Notiz geschrieben"), vec![id]))
}

pub fn note_set(tx: &mut Transaction<'_>, cx: &Context<'_>, id: &Id, text: &str) -> Result {
    let mut note = find::<Note>(tx, id)?;
    if text.trim().is_empty() {
        tx.remove(id);
        return Ok(Done::new(text!("Removed a note", "Notiz entfernt")));
    }
    note.text = text.trim().to_owned();
    note.origin = cx.origin();
    tx.put(note);
    Ok(Done::new(text!("Changed a note", "Notiz geändert")))
}
