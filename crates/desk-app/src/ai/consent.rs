//! Nothing of a project goes to an AI service before a person has agreed to it: to whom, to which address and what.

use super::services::{self, Destination, Reach};
use crate::app::App;
use desk_core::exec::Refusal;
use desk_core::model::{Consent, DataKind};
use desk_core::state::State;
use desk_core::text::Text;
use serde::Serialize;
use ts_rs::TS;

/// What a run with a service would send, for the question to the person. `consent.give` with these values is the answer.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Needs {
    pub recipient: String,
    pub address: String,
    pub kinds: Vec<DataKind>,
    /// The model runs on this computer; nothing leaves it, and nobody has to agree.
    pub here: bool,
    /// A person has agreed in this project, or does not have to.
    pub agreed: bool,
    pub text: Text,
}

/// Everything the tools can give out. One more kind in a later version is one more thing to be asked for.
const SENT: [DataKind; 5] = DataKind::ALL;

pub(crate) fn is_agreed(state: &State, recipient: &str, address: &str) -> bool {
    state
        .all::<Consent>()
        .any(|c| c.recipient == recipient && c.address == address && SENT.iter().all(|k| c.kinds.contains(k)))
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
    } else if address == "Claude Code" {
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
    Text::new(
        format!(
            "The AI needs data of this project. They go to: {to_en}.\nSent are: {en}, and what you write to the AI.\n\
             Not sent are titles, file names, folders and comments of the data; they often name the compound."
        ),
        format!(
            "Die KI braucht Daten dieses Projekts. Sie gehen an: {to_de}.\nGesendet werden: {de} und was Du der KI \
             schreibst.\nNicht gesendet werden Titel, Dateinamen, Ordner und Kommentare der Daten; sie nennen oft die \
             Verbindung."
        ),
    )
}

/// `model`: if another one than usual is meant; it can decide where the data go.
pub fn needs(app: &App, service: &str, model: Option<&str>) -> Result<Needs, Refusal> {
    let service = services::find(app, service)?;
    let to = service.destination(model.unwrap_or(&service.model));
    let agreed = may_send(&*app.state()?, &to);
    Ok(Needs {
        text: words(&to),
        agreed,
        kinds: SENT.to_vec(),
        here: to.reach == Reach::Here,
        recipient: to.recipient,
        address: to.address,
    })
}

/// Somebody has agreed, or nothing leaves this computer.
pub(crate) fn may_send(state: &State, to: &Destination) -> bool {
    to.reach == Reach::Here || is_agreed(state, &to.recipient, &to.address)
}

/// Refuses if nobody has agreed. Asked again in the same moment in which a run is recorded.
pub(crate) fn require(state: &State, to: &Destination) -> Result<(), Refusal> {
    if may_send(state, to) {
        return Ok(());
    }
    Err(Refusal { code: "consent".into(), text: words(to) })
}

/// Stands for the address of a program from outside: where it sends what it reads is not known here.
pub(crate) const OUTSIDE: &str = "MCP";

/// The question about a program from outside. `name` is what it calls itself.
pub(crate) fn needs_outside(name: &str) -> Needs {
    let what = |pick: fn(Text) -> String| SENT.iter().map(|k| pick(k.text())).collect::<Vec<_>>().join(", ");
    let text = Text::new(
        format!(
            "A program that calls itself “{name}” wants to work on this project. It would get: {}; and it could change \
             the project, except what a person decided.\nIt has an AI and tools of its own, which this app does not see: it may send data \
             elsewhere or look the compound up. What it does is marked as not isolated.",
            what(|t| t.en)
        ),
        format!(
            "Ein Programm, das sich „{name}“ nennt, möchte an diesem Projekt arbeiten. Es bekäme: {}; und es könnte das \
             Projekt ändern, außer dem, was ein Mensch entschieden hat.\nEs hat eine eigene KI und eigene Werkzeuge, die diese App nicht sieht: Es kann \
             Daten weitergeben oder die Verbindung nachschlagen. Was es tut, wird als nicht isoliert gekennzeichnet.",
            what(|t| t.de)
        ),
    );
    Needs {
        recipient: name.to_owned(),
        address: OUTSIDE.to_owned(),
        kinds: SENT.to_vec(),
        here: false,
        agreed: false,
        text,
    }
}
