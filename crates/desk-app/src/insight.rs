//! Questions about the problem as it stands: what a doubtful correlation changes, and why nothing fits.
//!
//! The counting is done by `case_engine::insight`; this module puts names to it.

use crate::app::App;
use crate::search::{Scratch, parallel};
use crate::why::{Why as _, because};
use case_engine::insight::{self, ConflictOptions, Lab, Reading};
use case_engine::lsd::Lsd;
use case_engine::problem::Statement;
use case_engine::search::{Cancel, Limits};
use desk_core::exec::{Refusal, rule_sentence};
use desk_core::model::{Atom, Bond, Fragment, Id, Link, NeighbourRule, SearchOutcome};
use desk_core::problem_of::{LONG_RANGE_REACH, Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use ts_rs::TS;

/// Longest time a question may take while somebody waits for the answer.
const PATIENCE: Duration = Duration::from_secs(20);

/// What is left if a correlation is read in one way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Left {
    /// Largest number of bonds it may span; none if it is not used at all.
    pub bonds: Option<u8>,
    pub structures: u32,
    /// Otherwise there may be more.
    pub complete: bool,
    pub outcome: SearchOutcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct WhatIf {
    pub link: Id,
    /// Over two or three bonds, up to four, not used.
    pub left: Vec<Left>,
}

/// Something that was entered and may be wrong.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Culprit {
    /// None for settings such as a forbidden ring size.
    pub id: Option<Id>,
    pub text: Text,
}

/// Why nothing fits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Blame {
    /// Something fits after all; the rest is empty.
    pub fits: bool,
    /// Without any one of these something fits.
    pub alone: Vec<Culprit>,
    /// Without one of these groups something fits.
    pub together: Vec<Vec<Culprit>>,
    /// Entries that exclude each other whatever the others say.
    pub core: Vec<Culprit>,
    /// Something fits and every entry stays if these atoms are what is said here: one that is enough by itself, or two.
    pub atoms: Vec<Vec<Culprit>>,
    /// Every atom by itself and every pair of atoms was looked at.
    pub all_atoms: bool,
    /// Every question about entries was answered in time.
    pub complete: bool,
}

fn no_engine() -> Refusal {
    Refusal { code: "missing".into(), text: text!("LSD is not installed.", "LSD ist nicht installiert.") }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub(crate) fn with_lab<T>(
    app: &App,
    work: impl FnOnce(&Lab<'_>) -> Result<T, insight::InsightError>,
) -> Result<T, Refusal> {
    let lsd = Lsd::new(app.places.lsd.as_deref().ok_or_else(no_engine)?);
    let trouble = |why: Text| Refusal {
        code: "engine".into(),
        text: because("The question could not be answered: {}.", "Die Frage ließ sich nicht beantworten: {}.", &why),
    };
    let scratch = Scratch::new(app).map_err(|e| trouble(e.why()))?;
    let cancel = Cancel::default();
    let lab = Lab {
        engine: &lsd,
        folder: scratch.path(),
        limits: Limits { time: PATIENCE, solutions: 3000, combinations: 200, parallel: parallel() },
        cancel: &cancel,
    };
    // Neither can happen with a problem the app has made; the words are for whoever looks for the fault.
    work(&lab).map_err(|e| {
        trouble(text!(
        "the search cannot be asked this ({})", "die Suche lässt sich das nicht fragen ({})"; e))
    })
}

/// As long as the atoms do not add up to the formula, every answer would be about another substance.
pub(crate) fn add_up(posed: &Posed) -> Result<(), Refusal> {
    posed.unlike().map_or(Ok(()), |text| Err(Refusal { code: "first".into(), text }))
}

/// Counts for each correlation what each reading of it would leave.
pub fn what_if(app: &App, state: &State, links: &[Id]) -> Result<Vec<WhatIf>, Refusal> {
    let posed = pose(state);
    add_up(&posed)?;
    let problem = posed.problem;
    let ids: Vec<String> = links.iter().map(ToString::to_string).collect();
    let answers = with_lab(app, |lab| insight::what_if(lab, &problem, &ids, &[LONG_RANGE_REACH], &|_| {}))?;
    Ok(answers
        .into_iter()
        .map(|a| WhatIf {
            link: Id::from(a.link.as_str()),
            left: a
                .readings
                .into_iter()
                .map(|r| Left {
                    bonds: match r.reading {
                        Reading::Ordinary => Some(3),
                        Reading::UpTo { bonds } => Some(bonds),
                        Reading::NotUsed => None,
                    },
                    structures: count(r.count.structures),
                    complete: r.count.outcome.is_complete(),
                    outcome: crate::search::outcome(r.count.outcome),
                })
                .collect(),
        })
        .collect())
}

/// Looks for the entries that exclude every structure.
pub fn blame(app: &App, state: &State) -> Result<Blame, Refusal> {
    let posed = pose(state);
    let found = with_lab(app, |lab| insight::conflict(lab, &posed.problem, &ConflictOptions::default(), &|_| {}))?;
    let name = |s: &Statement| culprit(state, &posed, s);
    let fits = matches!(found.whole, Some(insight::Answer::Fits));
    Ok(Blame {
        fits,
        alone: found.singles.list.iter().map(name).collect(),
        together: found.together.list.iter().map(|g| g.iter().map(name).collect()).collect(),
        core: found.core.iter().flat_map(|c| &c.statements).map(name).collect(),
        atoms: found.atoms.list.iter().map(|pair| pair.iter().map(|c| instead(&posed, c)).collect()).collect(),
        all_atoms: found.atoms.complete,
        complete: found.complete,
    })
}

/// `C5: CH instead of CH2`.
fn instead(posed: &Posed, changed: &insight::Changed) -> Culprit {
    let spec = &posed.problem.atoms[changed.atom];
    let hydrogens = |h: u8| match h {
        0 => spec.element.clone(),
        1 => format!("{}H", spec.element),
        n => format!("{}H{n}", spec.element),
    };
    let hybrid = |y: u8| ["", "sp", "sp²", "sp³"].get(usize::from(y)).copied().unwrap_or("").to_owned();
    let (mut now, mut was) = (Vec::new(), Vec::new());
    if !spec.hydrogens.contains(&changed.hydrogens) {
        now.push(hydrogens(changed.hydrogens));
        was.extend(spec.hydrogens.first().map(|h| hydrogens(*h)));
    }
    if !spec.hybrid.contains(&changed.hybrid) {
        now.push(hybrid(changed.hybrid));
        was.extend(spec.hybrid.first().map(|y| hybrid(*y)));
    }
    let (label, now, was) = (&spec.label, now.join(", "), was.join(", "));
    Culprit {
        id: posed.atoms.get(changed.atom).cloned(),
        text: text!("{label}: {now} instead of {was}", "{label}: {now} statt {was}"),
    }
}

/// `HMBC H-9 – 5 (0.93/163.11)`.
pub fn name_of_link(state: &State, link: &Link) -> String {
    let names = |ids: &[Id]| {
        let label = |id: &Id| state.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone());
        ids.iter().map(label).collect::<Vec<_>>().join("/")
    };
    // The shift is the name of an atom, so the atoms speak here; the peak lies a few hundredths beside them. Only what
    // the peak decides is taken from it: which of the two protons of a CH2 it is, or everything if several atoms fit.
    let ends = crate::ends::ends(state, link);
    let shift = |side: &[crate::ends::End], at: f64| match side {
        [one] => one.shifts.first().copied().unwrap_or(at),
        _ => at,
    };
    let at =
        ends.at.map(|[a, b]| format!(" ({}/{})", ppm(shift(&ends.b, b)), ppm(shift(&ends.a, a)))).unwrap_or_default();
    let kind = match link.kind {
        desk_core::model::LinkKind::OneBond => "HSQC",
        desk_core::model::LinkKind::Hmbc => "HMBC",
        desk_core::model::LinkKind::Cosy => "COSY",
    };
    format!("{kind} H-{} – {}{at}", names(&link.b), names(&link.a))
}

pub(crate) fn culprit(state: &State, posed: &Posed, statement: &Statement) -> Culprit {
    let label = |atom: usize| {
        posed.atoms.get(atom).and_then(|id| state.get::<Atom>(id)).map_or_else(String::new, |a| a.label.clone())
    };
    let known = |id: &String, text: Text| Culprit { id: Some(Id::from(id.as_str())), text };
    match statement {
        Statement::Link { id } => {
            let name = state.get::<Link>(&Id::from(id.as_str())).map_or_else(|| id.clone(), |l| name_of_link(state, l));
            known(id, Text::same(&name))
        }
        Statement::Bond { id } => {
            let name = state.get::<Bond>(&Id::from(id.as_str())).map_or_else(
                || id.clone(),
                |b| {
                    let of = |id: &Id| state.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone());
                    format!("{}–{}", of(&b.a), of(&b.b))
                },
            );
            known(id, text!("bond {}", "Bindung {}"; name))
        }
        Statement::Rule { id } => {
            let of = |id: &Id| state.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone());
            let rule = state.get::<NeighbourRule>(&Id::from(id.as_str()));
            known(id, rule.map_or_else(|| Text::same(id), |r| rule_sentence(r, &of)))
        }
        Statement::Fragment { id } => {
            let name = state.get::<Fragment>(&Id::from(id.as_str())).map_or_else(|| id.clone(), |f| f.name.clone());
            known(id, text!("fragment “{}”", "Fragment „{}“"; name))
        }
        Statement::Ring { size } => Culprit { id: None, text: text!("no rings of {}", "keine {}-Ringe"; size) },
        Statement::Hydrogens { atom } => Culprit {
            id: posed.atoms.get(*atom).cloned(),
            text: text!("number of hydrogens on {}", "Wasserstoffzahl an {}"; label(*atom)),
        },
        Statement::Hybridisation { atom } => Culprit {
            id: posed.atoms.get(*atom).cloned(),
            text: text!("hybridisation of {}", "Hybridisierung von {}"; label(*atom)),
        },
        Statement::Valence { element } => {
            let atoms = &posed.problem.atoms;
            let members: Vec<usize> = (0..atoms.len())
                .filter(|i| atoms[*i].element == *element && atoms[*i].charge == 0 && atoms[*i].or_valences.is_empty())
                .collect();
            Culprit {
                id: members.first().and_then(|i| posed.atoms.get(*i).cloned()),
                text: crate::bonds::settled(
                    element,
                    &members.iter().map(|i| (label(*i), atoms[*i].valence)).collect::<Vec<_>>(),
                ),
            }
        }
        Statement::Bredt => {
            Culprit { id: None, text: text!("no double bonds at bridgeheads", "keine Doppelbindungen am Brückenkopf") }
        }
        Statement::Equivalent { class } => {
            let atoms = &posed.problem.atoms;
            let members: Vec<usize> = (0..atoms.len()).filter(|i| atoms[*i].class == Some(*class)).collect();
            let names = members.iter().map(|i| label(*i)).collect::<Vec<_>>().join(", ");
            Culprit {
                id: members.first().and_then(|i| posed.atoms.get(*i).cloned()),
                text: text!("{} are equivalent", "{} sind gleichwertig"; names),
            }
        }
        Statement::Extra => {
            Culprit { id: None, text: text!("LSD lines added by hand", "von Hand ergänzte LSD-Zeilen") }
        }
    }
}
