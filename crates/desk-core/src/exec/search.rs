//! Settings of the search.

use super::{Done, Refusal, Result};
use crate::command::Command;
use crate::model::SearchSettings;
use crate::state::Transaction;
use crate::text;
use crate::text::Text;

fn current(tx: &Transaction<'_>) -> SearchSettings {
    tx.get(&SearchSettings::ID.into()).cloned().unwrap_or_default()
}

pub fn set(tx: &mut Transaction<'_>, command: &Command) -> Result {
    let Command::SearchSet {
        engine,
        time_limit_s,
        max_solutions,
        long_range,
        forbidden_rings,
        bredt,
        max_combinations,
        extra_lsd,
    } = command
    else {
        return Err(Refusal::invalid(text!("Wrong command.", "Falscher Befehl.")));
    };
    let mut settings = current(tx);
    let mut said: Vec<Text> = Vec::new();
    if let Some(engine) = engine {
        if !["lsd", "surge"].contains(&engine.as_str()) {
            return Err(Refusal::invalid(text!("There is no engine “{}”.", "Es gibt keine Engine „{}“."; engine)));
        }
        settings.engine.clone_from(engine);
        said.push(text!("engine {}", "Engine {}"; if engine == "surge" { "Surge" } else { "LSD" }));
    }
    if let Some(limit) = *time_limit_s {
        if !(1..=86_400).contains(&limit) {
            return Err(Refusal::invalid(text!(
                "The time limit lies between 1 second and 24 hours.",
                "Die Zeitgrenze liegt zwischen 1 Sekunde und 24 Stunden."
            )));
        }
        settings.time_limit_s = limit;
        said.push(text!("time limit {} s", "Zeitgrenze {} s"; limit));
    }
    if let Some(limit) = *max_solutions {
        if !(1..=200_000).contains(&limit) {
            return Err(Refusal::invalid(text!(
                "The limit of assignments lies between 1 and 200000.",
                "Die Grenze der Zuordnungen liegt zwischen 1 und 200000."
            )));
        }
        settings.max_solutions = limit;
        said.push(text!("at most {} ⟨assignment|assignments⟩ of the signals", "höchstens {} ⟨Zuordnung|Zuordnungen⟩ der Signale"; limit));
    }
    if let Some(n) = *long_range {
        if n > 9 {
            return Err(Refusal::invalid(text!(
                "At most 9 correlations may span more bonds than usual.",
                "Höchstens 9 Korrelationen dürfen über mehr Bindungen reichen als üblich."
            )));
        }
        settings.long_range = n;
        said.push(Text::new(
            format!("{} may be long-range", super::counted(n as usize, "correlation", "correlations")),
            if n == 1 {
                "1 Korrelation darf weiter reichen".into()
            } else {
                format!("{n} Korrelationen dürfen weiter reichen")
            },
        ));
    }
    if let Some(rings) = forbidden_rings {
        if rings.iter().any(|r| !(3..=8).contains(r)) {
            return Err(Refusal::invalid(text!(
                "Rings of 3 to 8 atoms can be forbidden.",
                "Verboten werden können Ringe aus 3 bis 8 Atomen."
            )));
        }
        let mut rings = rings.clone();
        rings.sort_unstable();
        rings.dedup();
        let names = rings.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        said.push(if rings.is_empty() {
            text!("all ring sizes allowed", "alle Ringgrößen erlaubt")
        } else {
            text!("no rings of {} atoms", "keine Ringe aus {} Atomen"; names)
        });
        settings.forbidden_rings = rings;
    }
    if let Some(bredt) = *bredt {
        settings.bredt = bredt;
        said.push(if bredt {
            text!("no double bonds at bridgeheads", "keine Doppelbindungen am Brückenkopf")
        } else {
            text!("double bonds at bridgeheads allowed", "Doppelbindungen am Brückenkopf erlaubt")
        });
    }
    if let Some(n) = *max_combinations {
        if !(1..=1000).contains(&n) {
            return Err(Refusal::invalid(text!(
                "Between 1 and 1000 combinations can be searched.",
                "Durchsuchen lassen sich 1 bis 1000 Kombinationen."
            )));
        }
        settings.max_combinations = n;
        said.push(text!("at most {} ⟨combination|combinations⟩", "höchstens {} ⟨Kombination|Kombinationen⟩"; n));
    }
    if let Some(lines) = extra_lsd {
        settings.extra_lsd.clone_from(lines);
        said.push(text!("additional LSD lines", "zusätzliche LSD-Zeilen"));
    }
    tx.put(settings);
    let join = |f: fn(&Text) -> &str| said.iter().map(f).collect::<Vec<_>>().join(", ");
    Ok(Done::new(Text::new(format!("Search: {}", join(|t| &t.en)), format!("Suche: {}", join(|t| &t.de)))))
}

pub fn set_manual(tx: &mut Transaction<'_>, text: &str) -> Result {
    let mut settings = current(tx);
    settings.manual_lsd = (!text.trim().is_empty()).then(|| text.to_owned());
    let done = if settings.manual_lsd.is_some() {
        text!("LSD input edited by hand", "LSD-Eingabe von Hand bearbeitet")
    } else {
        text!("Back to the generated LSD input", "Zurück zur erzeugten LSD-Eingabe")
    };
    tx.put(settings);
    Ok(Done::new(done))
}
