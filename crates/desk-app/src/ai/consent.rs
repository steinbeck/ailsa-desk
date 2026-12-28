//! Nothing of a project goes to an AI service before the person at this computer has agreed to it: to whom, to which address
//! and what. An agreement that came with the file of somebody else is shown and does not count, see [`super::agreements`].

use super::services::{self, Destination, Reach};
use crate::app::App;
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Refusal, take_down_consent};
use desk_core::model::{Actor, Consent, DataKind, Id};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::Serialize;
use std::sync::Arc;
use ts_rs::TS;

/// What a run with a service would send, for the question to the person. `consent.give` with these values is the answer.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Needs {
    pub recipient: String,
    pub address: String,
    pub kinds: Vec<DataKind>,
    /// The model runs on this computer; nothing leaves it, and nobody has to agree.
    pub here: bool,
    /// The person has agreed in this project, or does not have to.
    pub agreed: bool,
    /// Somebody agreed to the same in this project before, but not here. Said when the person is asked.
    pub elsewhere: Option<Text>,
    /// What the program on the way adds by itself. The app cannot take it out, so it says it.
    pub adds: Option<Text>,
    pub text: Text,
}

/// Everything the tools can give out. One more kind in a later version is one more thing to be asked for.
const SENT: [DataKind; 5] = DataKind::ALL;

/// Agreements of the project to this recipient at this address, whoever gave them.
fn given<'s>(state: &'s State, recipient: &str, address: &str) -> impl Iterator<Item = &'s Consent> {
    state.all::<Consent>().filter(move |c| c.recipient == recipient && c.address == address)
}

pub(crate) fn is_agreed(app: &App, state: &State, recipient: &str, address: &str) -> bool {
    given(state, recipient, address).any(|c| SENT.iter().all(|k| c.kinds.contains(k)) && app.ai.agreements.knows(c))
}

fn elsewhere(app: &App, state: &State, recipient: &str, address: &str) -> Option<Text> {
    given(state, recipient, address).any(|c| !app.ai.agreements.knows(c)).then(|| {
        text!(
            "Somebody has agreed to this in this project before, but not in this app on this computer. That does not count \
             here, so you are asked.",
            "Jemand hat dem in diesem Projekt schon einmal zugestimmt, aber nicht in dieser App auf diesem Rechner. Hier gilt \
             das nicht, deshalb wirst Du gefragt."
        )
    })
}

/// Takes down an agreement of the person at this computer.
pub(crate) fn give(app: &Arc<App>, actor: &Actor, command: &Command, why: Option<String>) -> Result<Receipt, Refusal> {
    let Command::ConsentGive { recipient, address, kinds } = command else {
        return Err(Refusal::invalid(text!("This is no agreement.", "Das ist keine Zustimmung.")));
    };
    let agreements = &app.ai.agreements;
    app.change(|desk| {
        let mut wanted = kinds.clone();
        wanted.sort_unstable();
        wanted.dedup();
        // Saying the same twice is one fact.
        let own = given(desk.state(), recipient.trim(), address.trim()).find(|c| agreements.knows(c));
        let mark = own
            .filter(|c| c.kinds == wanted)
            .map_or_else(|| uuid::Uuid::new_v4().simple().to_string(), |c| c.mark.clone());
        let receipt = desk.record(actor, command.clone(), why, |tx| {
            take_down_consent(tx, (recipient, address), kinds, &mark, &|c| agreements.knows(c))
        })?;
        if let Some(step) = receipt.step {
            agreements.add(desk.store(), step, &mark);
        }
        Ok(receipt)
    })
}

pub(crate) fn withdraw(app: &Arc<App>, actor: &Actor, consent: &Id) -> Result<Receipt, Refusal> {
    let mark = app.state()?.get::<Consent>(consent).map(|c| c.mark.clone());
    app.change(|desk| {
        let receipt = desk.run(actor, Command::ConsentWithdraw { consent: consent.clone() }, None)?;
        if let Some(mark) = &mark {
            app.ai.agreements.forget(mark);
        }
        Ok(receipt)
    })
}

/// Seen in the requests of Claude Code 2.1.355; the address of the account in its transcripts.
fn adds(to: &Destination) -> Option<Text> {
    (to.address == services::CLAUDE_CODE).then(|| {
        text!(
            "Claude Code itself adds which Claude account you use, possibly with its mail address, your operating system, the \
             date and the path of an empty folder. It is told not to keep the conversation on this computer; you find it in \
             your project.",
            "Claude Code fügt selbst hinzu, welches Claude-Konto Du benutzt, möglicherweise mit dessen E-Mail-Adresse, dazu \
             Dein Betriebssystem, das Datum und den Pfad eines leeren Ordners. Es ist angewiesen, das Gespräch nicht auf \
             diesem Rechner zu behalten; Du findest es in Deinem Projekt."
        )
    })
}

fn words(to: &Destination) -> Text {
    let what = |pick: fn(Text) -> String| SENT.iter().map(|k| pick(k.text())).collect::<Vec<_>>().join(", ");
    let (en, de) = (what(|t| t.en), what(|t| t.de));
    let Destination { recipient, address, reach } = to;
    let (to_en, to_de) = if *reach == Reach::Here {
        (
            format!("{recipient} on this computer ({address}); the data do not leave it"),
            format!("{recipient} auf diesem Rechner ({address}); die Daten verlassen ihn nicht"),
        )
    } else if address == services::CLAUDE_CODE {
        (
            format!("{recipient}, through Claude Code with the account you use there"),
            format!("{recipient}, über Claude Code mit dem Konto, das Du dort benutzt"),
        )
    } else if *reach == Reach::Unknown {
        (
            format!(
                "{recipient}, a program on this computer ({address}); where it passes them on to is not known here"
            ),
            format!(
                "{recipient}, ein Programm auf diesem Rechner ({address}); wohin es sie weitergibt, ist hier nicht bekannt"
            ),
        )
    } else if *reach == Reach::Open {
        (
            format!("{recipient} ({address}), without encryption, so that others on the way could read them"),
            format!("{recipient} ({address}), unverschlüsselt, sodass andere auf dem Weg sie lesen könnten"),
        )
    } else {
        (format!("{recipient} ({address})"), format!("{recipient} ({address})"))
    };
    let more = adds(to).map_or_else(Text::default, |t| Text::new(format!("\n{}", t.en), format!("\n{}", t.de)));
    let mut text = Text::new(
        format!(
            "The AI needs data of this project. They go to: {to_en}.\nSent are: {en}, and what you write to the AI.\n\
             Not sent are titles, file names, folders and comments of the data; they often name the compound."
        ),
        format!(
            "Die KI braucht Daten dieses Projekts. Sie gehen an: {to_de}.\nGesendet werden: {de} und was Du der KI \
             schreibst.\nNicht gesendet werden Titel, Dateinamen, Ordner und Kommentare der Daten; sie nennen oft die \
             Verbindung."
        ),
    );
    text.en += &more.en;
    text.de += &more.de;
    text
}

/// `model`: if another one than usual is meant; it can decide where the data go.
pub fn needs(app: &App, service: &str, model: Option<&str>) -> Result<Needs, Refusal> {
    let service = services::find(app, service)?;
    let to = service.destination(model.unwrap_or(&service.model));
    let state = app.state()?;
    let agreed = may_send(app, &state, &to);
    Ok(Needs {
        text: words(&to),
        adds: adds(&to),
        agreed,
        elsewhere: if agreed { None } else { elsewhere(app, &state, &to.recipient, &to.address) },
        kinds: SENT.to_vec(),
        here: to.reach == Reach::Here,
        recipient: to.recipient,
        address: to.address,
    })
}

/// Somebody has agreed, or nothing leaves this computer.
pub(crate) fn may_send(app: &App, state: &State, to: &Destination) -> bool {
    to.reach == Reach::Here || is_agreed(app, state, &to.recipient, &to.address)
}

/// Refuses if nobody has agreed. Asked again in the same moment in which a run is recorded.
pub(crate) fn require(app: &App, state: &State, to: &Destination) -> Result<(), Refusal> {
    if may_send(app, state, to) {
        return Ok(());
    }
    Err(Refusal { code: "consent".into(), text: words(to) })
}

/// Stands for the address of a program from outside: where it sends what it reads is not known here.
pub(crate) const OUTSIDE: &str = "MCP";

/// The question about a program from outside. `name` is what it calls itself.
pub(crate) fn needs_outside(app: &App, state: &State, name: &str) -> Needs {
    let what = |pick: fn(Text) -> String| SENT.iter().map(|k| pick(k.text())).collect::<Vec<_>>().join(", ");
    let text = Text::new(
        format!(
            "A program that calls itself “{name}” wants to work on this project. It would get: {}; and it could change \
             the project, except what a person decided.\nIt has an AI and tools of its own, which this app does not see: it may send data \
             elsewhere, keep them or look the compound up. What it does is marked as not isolated.",
            what(|t| t.en)
        ),
        format!(
            "Ein Programm, das sich „{name}“ nennt, möchte an diesem Projekt arbeiten. Es bekäme: {}; und es könnte das \
             Projekt ändern, außer dem, was ein Mensch entschieden hat.\nEs hat eine eigene KI und eigene Werkzeuge, die diese App nicht sieht: Es kann \
             Daten weitergeben, aufbewahren oder die Verbindung nachschlagen. Was es tut, wird als nicht isoliert gekennzeichnet.",
            what(|t| t.de)
        ),
    );
    Needs {
        recipient: name.to_owned(),
        address: OUTSIDE.to_owned(),
        kinds: SENT.to_vec(),
        here: false,
        agreed: false,
        elsewhere: elsewhere(app, state, name, OUTSIDE),
        adds: None,
        text,
    }
}
