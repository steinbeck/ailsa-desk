//! An open project: the only place where commands take effect.

use crate::command::{Command, Recorded};
use crate::exec::{self, Context, Done, Refusal};
use crate::guard::{self, Guard, Objection};
use crate::journal::{Entry, EntryKind, HistoryError, Journal};
use crate::model::{Actor, Id};
use crate::removed;
use crate::state::{Change, State, Transaction};
use crate::store::{Store, StoreError};
use crate::text;
use crate::text::Text;

/// Source of the current time, replaceable in tests.
pub type Clock = Box<dyn Fn() -> String + Send>;

pub struct Desk {
    store: Store,
    journal: Journal,
    state: State,
    clock: Clock,
    guard: Guard,
    /// The last command that was refused because of what a person decided.
    objected: Option<Objection>,
    /// Set if the file was damaged and only the part before was opened.
    damage: Option<String>,
}

/// What came of a command.
#[derive(Debug, Clone, PartialEq)]
pub struct Receipt {
    /// Step in the journal; `None` if the command changed nothing and was not recorded.
    pub step: Option<u64>,
    pub text: Text,
    pub created: Vec<Id>,
    pub changes: Vec<Change>,
    /// What an AI did not get because a person had removed it before; part of `text` as well.
    pub left_out: Text,
}

impl From<StoreError> for Refusal {
    fn from(e: StoreError) -> Self {
        let why = e.reason();
        let text = Text::new(
            format!("The change was not saved and therefore not made: {}.", why.en),
            format!("Die Änderung ließ sich nicht speichern und wurde deshalb nicht ausgeführt: {}.", why.de),
        );
        Self { code: "storage".into(), text }
    }
}

impl From<HistoryError> for Refusal {
    fn from(e: HistoryError) -> Self {
        let text = match &e {
            HistoryError::NothingToUndo => text!("There is nothing to undo.", "Es gibt nichts rückgängig zu machen."),
            HistoryError::NothingToRedo => text!("There is nothing to redo.", "Es gibt nichts zu wiederholen."),
            HistoryError::NoSuchStep(n) => text!("There is no step {}.", "Schritt {} gibt es nicht."; n),
            HistoryError::Fact(n) => text!(
                "Step {} records something that happened, such as a search, and cannot be taken back.",
                "Schritt {} hält etwas fest, das geschehen ist, etwa eine Suche, und lässt sich nicht zurücknehmen.";
                n
            ),
            HistoryError::BuiltUpon { step, by } => text!(
                "Step {} cannot be taken back on its own because step {} built on it.",
                "Schritt {} lässt sich nicht einzeln zurücknehmen, weil Schritt {} darauf aufbaut.";
                step, by
            ),
        };
        Self { code: "history".into(), text }
    }
}

impl Desk {
    pub fn new(store: Store, clock: Clock) -> Result<Self, StoreError> {
        let loaded = store.load()?;
        let (journal, state, mismatch) = Journal::replay(loaded.entries);
        let damage = loaded.damage.or_else(|| mismatch.map(|m| m.to_string()));
        Ok(Self { store, journal, state, clock, guard: Guard::default(), objected: None, damage })
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The id the next entity of a kind will get, for things stored beside the journal before the step is committed.
    pub fn next_id(&self, kind: crate::model::Kind) -> Id {
        Transaction::new(&self.state).new_id(kind)
    }

    /// What was refused last because a person decided otherwise.
    pub fn objected(&self) -> Option<&Objection> {
        self.objected.as_ref()
    }

    /// Which AI has heard of what, and what a person agreed to.
    pub fn guard(&mut self) -> &mut Guard {
        &mut self.guard
    }

    /// What others changed since an AI was last told, oldest first.
    pub fn news<'a>(&'a self, actor: &'a Actor) -> Vec<&'a Entry> {
        let seen = match actor {
            Actor::Ai { run, .. } => self.guard.seen(run),
            Actor::Human | Actor::App => self.journal.last_step(),
        };
        self.journal.since(seen, actor).collect()
    }

    pub fn damage(&self) -> Option<&str> {
        self.damage.as_deref()
    }

    /// Carries out a command, or refuses it and changes nothing.
    pub fn run(&mut self, actor: &Actor, command: Command, why: Option<String>) -> Result<Receipt, Refusal> {
        self.run_with(actor, command, why, |_, _| {})
    }

    /// Like [`Self::run`]. `more` adds to what was created what only the caller knows, in the same step.
    pub fn run_with(
        &mut self,
        actor: &Actor,
        command: Command,
        why: Option<String>,
        more: impl FnOnce(&mut Transaction<'_>, &[Id]),
    ) -> Result<Receipt, Refusal> {
        let why = why.map(|w| w.trim().to_owned()).filter(|w| !w.is_empty());
        self.admit(actor, &command, why.as_deref())?;
        let mut tx = Transaction::new(&self.state);
        let cx = Context { actor, why: why.as_deref().unwrap_or("") };
        let Done { text, created } = match &command {
            Command::RoundsRestore { run } => {
                let run = exec::find::<crate::model::EngineRun>(&tx, run)?;
                exec::rounds::restore(&mut tx, &self.journal.state_at(run.of_step), &run)?
            }
            _ => exec::apply(&mut tx, &command, &cx)?,
        };
        more(&mut tx, &created);
        let changes = tx.finish();
        self.commit(actor, EntryKind::Do, command.into(), why, text, created, changes)
    }

    /// What a command would make of the project. Nothing is changed or recorded.
    pub fn rehearse(&self, actor: &Actor, command: &Command) -> Result<State, Refusal> {
        let mut tx = Transaction::new(&self.state);
        exec::apply(&mut tx, command, &Context { actor, why: "" })?;
        let mut next = self.state.clone();
        next.apply(&tx.finish()).map_err(|m| Refusal {
            code: "internal".into(),
            text: text!("Internal error at {}.", "Interner Fehler bei {}."; m.0),
        })?;
        Ok(next)
    }

    /// Records something the app did or observed: a search that starts or ends, an AI run, an upgrade.
    ///
    /// Such steps are facts and must not touch entities that undo works on, or undo would trip over them.
    pub fn record(
        &mut self,
        actor: &Actor,
        command: Command,
        why: Option<String>,
        work: impl FnOnce(&mut Transaction<'_>) -> Result<Done, Refusal>,
    ) -> Result<Receipt, Refusal> {
        self.admit(actor, &command, why.as_deref())?;
        let mut tx = Transaction::new(&self.state);
        let Done { mut text, mut created } = work(&mut tx)?;
        let mut left_out = Text::default();
        if matches!(actor, Actor::Ai { .. }) && removed::makes_many(&command) {
            left_out = removed::leave_out(&mut tx, &self.journal, &guard::void(&self.journal));
            created.retain(|id| tx.exists(id));
        }
        if !left_out.is_empty() {
            text = Text::new(format!("{}; {}", text.en, left_out.en), format!("{}; {}", text.de, left_out.de));
        }
        let changes = tx.finish();
        let receipt = self.commit(actor, EntryKind::Do, command.into(), why, text, created, changes)?;
        Ok(Receipt { left_out, ..receipt })
    }

    /// Whether this actor may give this command now. Asked before anything is read or started, and again when it takes
    /// effect.
    pub fn admit(&self, actor: &Actor, command: &Command, why: Option<&str>) -> Result<(), Refusal> {
        if self.damage.is_some() {
            return Err(Refusal::not_allowed(text!(
                "The project file is damaged and open for reading only. Save a copy to continue working.",
                "Die Projektdatei ist beschädigt und nur zum Lesen geöffnet. Zum Weiterarbeiten bitte eine Kopie sichern."
            )));
        }
        let spec = command.spec();
        if matches!(actor, Actor::Ai { .. }) {
            if !spec.ai {
                return Err(Refusal::not_allowed(text!(
                    "“{}” is reserved for people.", "„{}“ ist Menschen vorbehalten."; command.name()
                )));
            }
            // LSD can read other files; lines in its language come from people only.
            if matches!(command, Command::SearchSet { extra_lsd: Some(_), .. }) {
                return Err(Refusal::not_allowed(text!(
                    "Lines for LSD can only be written by people.",
                    "Zeilen für LSD können nur Menschen schreiben."
                )));
            }
            if spec.why && why.is_none() {
                return Err(Refusal::invalid(text!(
                    "Say in one sentence why (`why`).",
                    "Bitte in einem Satz begründen (`why`)."
                )));
            }
            self.guard.up_to_date(&self.journal, actor)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn commit(
        &mut self,
        actor: &Actor,
        kind: EntryKind,
        command: Recorded,
        why: Option<String>,
        text: Text,
        created: Vec<Id>,
        changes: Vec<Change>,
    ) -> Result<Receipt, Refusal> {
        if changes.is_empty() {
            return Ok(Receipt { step: None, text, created, changes, left_out: Text::default() });
        }
        let mut agreed = false;
        if kind == EntryKind::Do
            && let Err(against) = Guard::respects_people(&self.journal, &self.state, actor, &changes)
        {
            let (objection, refusal) = *against;
            agreed = command.known().is_some_and(|c| self.guard.take_agreement(actor, c));
            if !agreed {
                self.objected = Some(objection);
                return Err(refusal);
            }
        }
        let entry = Entry {
            step: self.journal.last_step() + 1,
            at: (self.clock)(),
            actor: actor.clone(),
            kind,
            command,
            why,
            text: text.clone(),
            changes: changes.clone(),
            agreed,
        };
        // Order matters: check, then disk, then memory.
        let mut next = self.state.clone();
        next.apply(&changes).map_err(|m| Refusal {
            code: "internal".into(),
            text: text!("Internal error at {}; nothing was changed.", "Interner Fehler bei {}; nichts wurde geändert."; m.0),
        })?;
        self.store.append(&entry)?;
        self.state = next;
        let step = entry.step;
        self.journal.push(entry);
        Ok(Receipt { step: Some(step), text, created, changes, left_out: Text::default() })
    }

    pub fn undo(&mut self, actor: &Actor) -> Result<Receipt, Refusal> {
        let (kind, changes) = self.journal.undo()?;
        self.step_back(actor, kind, changes)
    }

    pub fn redo(&mut self, actor: &Actor) -> Result<Receipt, Refusal> {
        let (kind, changes) = self.journal.redo()?;
        self.step_back(actor, kind, changes)
    }

    /// Takes back one earlier step and keeps the later ones.
    pub fn withdraw(&mut self, actor: &Actor, step: u64) -> Result<Receipt, Refusal> {
        let (kind, changes) = self.journal.withdraw(step, &self.state)?;
        self.step_back(actor, kind, changes)
    }

    fn step_back(&mut self, actor: &Actor, kind: EntryKind, changes: Vec<Change>) -> Result<Receipt, Refusal> {
        let (EntryKind::Undo { of } | EntryKind::Redo { of } | EntryKind::Withdraw { of }) = kind else {
            return Err(HistoryError::NothingToUndo.into());
        };
        let (command, was) =
            self.journal.entry(of).map(|e| (e.command.clone(), e.text.clone())).ok_or(HistoryError::NoSuchStep(of))?;
        let text = match kind {
            EntryKind::Redo { .. } => Text::new(format!("Redone: {}", was.en), format!("Wiederholt: {}", was.de)),
            EntryKind::Withdraw { .. } => {
                Text::new(format!("Taken back: {}", was.en), format!("Zurückgenommen: {}", was.de))
            }
            _ => Text::new(format!("Undone: {}", was.en), format!("Rückgängig: {}", was.de)),
        };
        self.commit(actor, kind, command, None, text, Vec::new(), changes)
    }
}
