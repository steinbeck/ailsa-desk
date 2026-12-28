//! Where projects live while they are open.
//!
//! The app never works in the user's file directly. It keeps a copy in its own folder, where each step is on disk at once,
//! and writes the user's file as a whole when things are quiet and at the end. A project may therefore lie in a synchronised
//! or a network folder: nobody ever sees it half written. If the file was changed by somebody else in the meantime, both
//! versions are kept.

use crate::app::{App, Event, lock};
use desk_core::desk::Desk;
use desk_core::exec::Refusal;
use desk_core::mend::mend;
use desk_core::model::{Project, Sample};
use desk_core::state::State;
use desk_core::store::{FORMAT, Store, StoreError};
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use ts_rs::TS;

const EXTENSION: &str = "ailsadesk";
/// The user's file follows after this long without a change, and at the latest after `LATEST`.
const QUIET: Duration = Duration::from_millis(1500);
const LATEST: Duration = Duration::from_secs(20);
/// A damaged file is read into memory as a whole.
const LARGEST_DAMAGED: u64 = 2 << 30;

/// Size and time of a file as last seen: enough to notice that somebody else wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    modified_ms: u128,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self { bytes: meta.len(), modified_ms: modified.as_millis() })
    }
}

/// Kept beside each working copy.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Card {
    /// The user's file; none for a project that was never saved under a name.
    file: Option<PathBuf>,
    seen: Option<Stamp>,
    /// Last step contained in the user's file.
    saved_step: u64,
    /// Last step contained in the working copy.
    step: u64,
    title: String,
    #[serde(default)]
    formula: String,
    /// What was done last.
    #[serde(default)]
    last: Option<Text>,
    opened_at: String,
    /// Format of the user's file if it is older than that of this app. Before it is replaced, it gets a copy.
    #[serde(default)]
    older: Option<i32>,
    /// The project was put together from a damaged file, and has not been saved under a name since.
    #[serde(default)]
    mended: Option<Text>,
}

struct Open {
    copy: PathBuf,
    card: Card,
    /// Locked as long as this process works on the copy; see [`left_behind`].
    mark: Option<File>,
}

/// Whether the user's file is up to date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Saved {
    /// Name of the user's file without its folder; none while the project has no name.
    pub name: Option<String>,
    pub path: Option<String>,
    /// Everything done so far is in the user's file.
    pub up_to_date: bool,
    /// Why it could not be written. The steps are safe in the app's own folder.
    pub problem: Option<Text>,
}

/// A project opened before, or one whose last steps never reached the user's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Known {
    pub path: String,
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub formula: String,
    /// What was done last, for a project that is only in the app's folder.
    #[serde(default)]
    pub last: Option<Text>,
    /// The app ended while it worked on this project.
    #[serde(default)]
    pub interrupted: bool,
    /// RFC 3339.
    pub opened_at: String,
    /// The file is where it was.
    pub exists: bool,
}

#[derive(Default)]
pub struct Workspace {
    open: Mutex<Option<Open>>,
    /// Since when something waits to be written, and when the last change came.
    waiting: Mutex<Option<(Instant, Instant)>>,
    wake: Condvar,
    problem: Mutex<Option<Text>>,
}

fn now() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn storage(e: &dyn std::fmt::Display) -> Refusal {
    Refusal {
        code: "storage".into(),
        text: text!("The project could not be saved: {}.", "Das Projekt ließ sich nicht sichern: {}."; e),
    }
}

impl Card {
    fn path_of(copy: &Path) -> PathBuf {
        copy.with_extension("json")
    }

    fn read(copy: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(Self::path_of(copy)).ok()?).ok()
    }

    /// In one step: a card cut off in the middle would hide the project it belongs to.
    fn write(&self, copy: &Path) -> std::io::Result<()> {
        let (card, new) = (Self::path_of(copy), copy.with_extension("json.new"));
        std::fs::write(&new, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(new, card)
    }

    /// Without a readable card the project itself says what it is. Which file of the user it belongs to is then unknown.
    fn from_copy(copy: &Path) -> Option<Self> {
        let desk = Desk::new(Store::look(copy).ok()?, crate::app::clock()).ok()?;
        let entry = desk.journal().entries().last()?;
        Some(Self { last: Some(entry.text.clone()), opened_at: entry.at.clone(), ..Self::of(&desk) })
    }

    /// Of a project that has no name yet.
    fn of(desk: &Desk) -> Self {
        let (title, formula) = about(desk.state());
        Self {
            file: None,
            seen: None,
            saved_step: 0,
            step: desk.journal().last_step(),
            title,
            formula,
            last: None,
            opened_at: now(),
            older: None,
            mended: None,
        }
    }
}

fn mark_of(copy: &Path) -> PathBuf {
    copy.with_extension("open")
}

/// A mark beside the working copy that stays locked as long as this process lives.
fn mark(copy: &Path) -> Option<File> {
    let file = File::create(mark_of(copy)).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Whether the mark of an earlier session is still there although nobody holds it: that session ended without closing the
/// project. None if another process is working on the copy.
fn left_behind(copy: &Path) -> Option<bool> {
    match File::open(mark_of(copy)) {
        Ok(file) => file.try_lock().ok().map(|()| true),
        Err(_) => Some(false),
    }
}

fn about(state: &State) -> (String, String) {
    (
        state.get::<Project>(&"project".into()).map(|p| p.title.clone()).unwrap_or_default(),
        state.get::<Sample>(&"sample".into()).map(|s| s.formula.clone()).unwrap_or_default(),
    )
}

/// Writes a complete copy of a project and puts it in place of the old file in one step.
fn replace(store: &Store, target: &Path) -> Result<Stamp, StoreError> {
    let io = |e: std::io::Error| StoreError::Io(e.to_string());
    let folder = target.parent().ok_or_else(|| StoreError::Io("this place has no folder".into()))?;
    let temporary = folder.join(format!(".{}.{}.tmp", name_of(target), std::process::id()));
    let _ = std::fs::remove_file(&temporary);
    let written = store.copy_to(&temporary).and_then(|()| std::fs::rename(&temporary, target).map_err(io));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written?;
    Stamp::of(target).ok_or_else(|| StoreError::Io("the file vanished after writing".into()))
}

/// A working copy, ready for work.
struct Ready {
    desk: Desk,
    copy: PathBuf,
    /// Format it had before, if that was an older one.
    older: Option<i32>,
    mended: Option<Text>,
}

/// Copies the user's file before it is replaced by one of the present format, and returns the name of the copy.
fn back_up(target: &Path, format: i32) -> std::io::Result<PathBuf> {
    let stem = target.file_stem().map_or_else(|| "project".to_owned(), |s| s.to_string_lossy().into_owned());
    let name = |n: u32| {
        let more = if n == 0 { String::new() } else { format!(" {n}") };
        target.with_file_name(format!("{stem} (format {format}{more}).{EXTENSION}"))
    };
    let mut from = File::open(target)?;
    for n in 0..1000 {
        match File::create_new(name(n)) {
            Ok(mut to) => {
                let copied = std::io::copy(&mut from, &mut to).and_then(|_| to.sync_all());
                if copied.is_err() {
                    let _ = std::fs::remove_file(name(n));
                }
                return copied.map(|()| name(n));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// `Prüfung (conflict 2026-12-28 13.50).ailsadesk`: a name that does not exist yet.
fn conflict_name(target: &Path) -> PathBuf {
    let stem = target.file_stem().map_or_else(|| "project".to_owned(), |s| s.to_string_lossy().into_owned());
    let stamp = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H.%M.%S").to_string();
    target.with_file_name(format!("{stem} (conflict {stamp}).{EXTENSION}"))
}

impl App {
    fn working_folder(&self) -> Result<PathBuf, Refusal> {
        let folder = self.places.data.join("working");
        std::fs::create_dir_all(&folder).map_err(|e| storage(&e))?;
        Ok(folder)
    }

    fn fresh_copy(&self) -> Result<PathBuf, Refusal> {
        let folder = self.working_folder()?;
        let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
        (0..10_000)
            .map(|n| folder.join(format!("{stamp}-{n:04}.{EXTENSION}")))
            .find(|p| !p.exists())
            .ok_or_else(|| storage(&"too many projects"))
    }

    /// Starts a project without a name. Each step is kept from the beginning.
    pub fn new_project(self: &Arc<Self>) -> Result<(), Refusal> {
        let copy = self.fresh_copy()?;
        let store = Store::create(&copy).map_err(|e| storage(&e))?;
        let mut desk = Desk::new(store, crate::app::clock()).map_err(|e| storage(&e))?;
        self.limit(&mut desk)?;
        let card = Card { step: 0, ..Card::of(&desk) };
        self.take(desk, copy, card)
    }

    /// Makes a working copy ready: an older one is brought to the present format, from a damaged one a new one is made with
    /// everything that can be saved. `keep` leaves the damaged one there under another name, because there is no other.
    fn prepare(&self, copy: PathBuf, keep: bool) -> Result<Ready, Refusal> {
        let opened = Store::upgrade(&copy).and_then(|format| {
            let store = Store::open(&copy)?;
            store.check()?;
            let desk = Desk::new(store, crate::app::clock())?;
            match desk.damage() {
                Some(what) => Err(StoreError::Damaged(what.to_owned())),
                None => Ok((desk, (format < FORMAT).then_some(format))),
            }
        });
        let problem = match opened {
            Ok((desk, older)) => return Ok(Ready { desk, copy, older, mended: None }),
            Err(e @ StoreError::TooNew { .. }) => return Err(crate::app::cannot_open(&e)),
            Err(e) => e,
        };
        let damaged = std::fs::read(&copy).map_err(|e| storage(&e))?;
        let new = self.fresh_copy()?;
        let saved = Store::create(&new).and_then(|store| {
            let mended = mend(&damaged, &store, &now())?;
            Ok((Desk::new(store, crate::app::clock())?, mended.text()))
        });
        let (desk, text) = saved.map_err(|_| {
            discard(&new);
            // What was wrong in the first place says more than that nothing could be saved.
            crate::app::cannot_open(&problem)
        })?;
        self.problems.note("project", "mended", &format!("{problem}; {}", text.en));
        if keep {
            let _ = std::fs::rename(&copy, copy.with_extension("damaged"));
        }
        discard(&copy);
        Ok(Ready { desk, copy: new, older: None, mended: Some(text) })
    }

    /// Opens the user's file. If an earlier session ended before its last steps were written there, those are taken up again.
    pub fn open_project(self: &Arc<Self>, path: &Path) -> Result<(), Refusal> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        // What cannot be opened at all is reported before the open project is put away. A file that does not look like a
        // project may still be one: the first page may be the damaged one.
        match Store::look(&path) {
            Err(e @ (StoreError::TooNew { .. } | StoreError::Io(_))) => return Err(crate::app::cannot_open(&e)),
            Err(e) if std::fs::metadata(&path).is_ok_and(|m| m.len() > LARGEST_DAMAGED) => {
                return Err(crate::app::cannot_open(&e));
            }
            _ => {}
        }
        // The file that is open already gets its last steps first, so that they are not missing in the new copy.
        let is_open = lock(&self.workspace.open).as_ref().is_some_and(|o| o.card.file.as_ref() == Some(&path));
        if is_open {
            self.finish();
        }
        let stamp = Stamp::of(&path);
        let copy = self.fresh_copy()?;
        std::fs::copy(&path, &copy).map_err(|e| storage(&e))?;
        let ready = self.prepare(copy.clone(), false).inspect_err(|_| discard(&copy))?;
        self.finish();
        for (left, card) in self.cards() {
            if card.file.as_ref() != Some(&path) {
                continue;
            }
            if card.step > card.saved_step && card.seen == stamp {
                drop(ready.desk);
                discard(&ready.copy);
                return self.resume(&left);
            }
            if card.step <= card.saved_step {
                discard(&left);
            }
            // Unsaved steps AND a file changed elsewhere: the copy stays and is offered by `unsaved`.
        }
        let Ready { desk, copy, older, mended } = ready;
        let card = Card::of(&desk);
        if mended.is_some() {
            // The damaged file is not replaced; the project gets a name of its own.
            self.take(desk, copy, Card { mended, ..card })?;
            self.touched();
            return Ok(());
        }
        self.remember(&path, &card.title, &card.formula);
        self.take(desk, copy, Card { file: Some(path), seen: stamp, saved_step: card.step, older, ..card })
    }

    fn take(self: &Arc<Self>, desk: Desk, copy: PathBuf, card: Card) -> Result<(), Refusal> {
        self.finish();
        card.write(&copy).map_err(|e| storage(&e))?;
        let mark = mark(&copy);
        *lock(&self.workspace.open) = Some(Open { copy, card, mark });
        *lock(&self.workspace.problem) = None;
        self.install(desk);
        self.tell(Event::Saved { saved: self.saved() });
        Ok(())
    }

    /// Gives the project a name and a place, or a new one.
    pub fn save_as(self: &Arc<Self>, path: &Path) -> Result<(), Refusal> {
        let mut path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(EXTENSION)) {
            path = PathBuf::from(format!("{}.{EXTENSION}", path.display()));
        }
        let kept = self.keep_older(&path).map_err(|e| storage(&e))?;
        let (stamp, step) = self.with_desk(|desk| {
            Ok((replace(desk.store(), &path).map_err(|e| storage(&e))?, desk.journal().last_step()))
        })?;
        if let Some(open) = lock(&self.workspace.open).as_mut() {
            open.card.file = Some(path.clone());
            open.card.seen = Some(stamp);
            open.card.saved_step = step;
            open.card.step = step;
            open.card.older = None;
            open.card.mended = None;
            open.card.write(&open.copy).map_err(|e| storage(&e))?;
        }
        *lock(&self.workspace.problem) = kept;
        let (title, formula) = self.state().map(|s| about(&s)).unwrap_or_default();
        self.remember(&path, &title, &formula);
        self.tell(Event::Saved { saved: self.saved() });
        Ok(())
    }

    /// If the user's file at this place is of an older format, it gets a copy before it is replaced. Says so for the window.
    fn keep_older(&self, target: &Path) -> std::io::Result<Option<Text>> {
        let mut open = lock(&self.workspace.open);
        let Some(open) = open.as_mut().filter(|o| o.card.file.as_deref() == Some(target) && target.is_file()) else {
            return Ok(None);
        };
        let Some(format) = open.card.older else { return Ok(None) };
        let copy = back_up(target, format)?;
        open.card.older = None;
        let _ = open.card.write(&open.copy);
        Ok(Some(text!(
            "“{}” came from an older version of the app and is now saved in the new format. The old file is kept as “{}”.",
            "„{}“ stammte aus einer älteren Fassung der App und ist jetzt im neuen Format gesichert. Die alte Datei heißt „{}“.";
            name_of(target), name_of(&copy)
        )))
    }

    /// Writes a copy somewhere else; the project itself stays where it is.
    pub fn save_copy(&self, path: &Path) -> Result<(), Refusal> {
        self.with_desk(|desk| replace(desk.store(), path).map(|_| ()).map_err(|e| storage(&e)))
    }

    /// Called after each step: the working copy has it, the user's file follows.
    pub(crate) fn touched(self: &Arc<Self>) {
        let entry = self.with_desk(|desk| Ok(desk.journal().entries().last().map(|e| (e.step, e.text.clone()))));
        let (step, last) = entry.ok().flatten().map_or((0, None), |(step, text)| (step, Some(text)));
        let (title, formula) = self.state().map(|s| about(&s)).unwrap_or_default();
        let has_file = {
            let mut open = lock(&self.workspace.open);
            let Some(open) = open.as_mut() else { return };
            open.card.step = step;
            open.card.title = title;
            open.card.formula = formula;
            open.card.last = last;
            // If this fails, only the list of recovered projects is less informative.
            let _ = open.card.write(&open.copy);
            open.card.file.is_some()
        };
        if has_file {
            let mut waiting = lock(&self.workspace.waiting);
            let now = Instant::now();
            *waiting = Some((waiting.map_or(now, |(since, _)| since), now));
            self.workspace.wake.notify_all();
        }
        self.tell(Event::Saved { saved: self.saved() });
    }

    /// The thread that keeps the user's file up to date. Runs as long as the app.
    pub fn keep_saving(self: &Arc<Self>) {
        let app = Arc::clone(self);
        std::thread::spawn(move || {
            loop {
                {
                    let mut waiting = lock(&app.workspace.waiting);
                    loop {
                        match *waiting {
                            Some((since, last)) if last.elapsed() >= QUIET || since.elapsed() >= LATEST => break,
                            _ => {
                                waiting = app
                                    .workspace
                                    .wake
                                    .wait_timeout(waiting, Duration::from_millis(300))
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .0;
                            }
                        }
                    }
                    *waiting = None;
                }
                app.write_through();
            }
        });
    }

    /// Writes the user's file now, if there is one and it is behind.
    pub fn write_through(&self) {
        let Some((target, seen, card)) =
            lock(&self.workspace.open).as_ref().and_then(|o| Some((o.card.file.clone()?, o.card.seen, o.card.clone())))
        else {
            return;
        };
        // A file of an older format is only replaced if there is something new to save.
        if card.older.is_some() && card.step <= card.saved_step {
            return;
        }
        let found = Stamp::of(&target);
        let changed_elsewhere = found.is_some() && found != seen;
        let place = if changed_elsewhere { conflict_name(&target) } else { target.clone() };
        let mut kept = None;
        let written = self.with_desk(|desk| {
            Ok(self.keep_older(&place).map_err(|e| StoreError::Io(e.to_string())).and_then(|text| {
                kept = text;
                replace(desk.store(), &place).map(|stamp| (stamp, desk.journal().last_step()))
            }))
        });
        let problem = match written {
            Ok(Ok((stamp, step))) => {
                if let Some(open) = lock(&self.workspace.open).as_mut() {
                    open.card.file = Some(place.clone());
                    open.card.seen = Some(stamp);
                    open.card.saved_step = step;
                    let _ = open.card.write(&open.copy);
                }
                if changed_elsewhere {
                    let (title, formula) = self.state().map(|s| about(&s)).unwrap_or_default();
                    self.remember(&place, &title, &formula);
                }
                let conflict = changed_elsewhere.then(|| {
                    text!(
                        "“{}” was changed by another program or computer. Your version is now saved as “{}”; the other one is unchanged.",
                        "„{}“ wurde von einem anderen Programm oder Rechner geändert. Deine Fassung heißt jetzt „{}“, die andere ist unverändert.";
                        name_of(&target), name_of(&place)
                    )
                });
                conflict.or(kept)
            }
            Ok(Err(e)) => Some(text!(
                "“{}” cannot be written: {}. Your steps are safe in the app and will be saved there as soon as it works again.",
                "„{}“ lässt sich nicht schreiben: {}. Deine Schritte sind in der App sicher und werden dort gesichert, sobald es wieder geht.";
                name_of(&target), e
            )),
            // No project is open any more.
            Err(_) => return,
        };
        *lock(&self.workspace.problem) = problem;
        self.tell(Event::Saved { saved: self.saved() });
    }

    /// Set as long as a project put together from a damaged file has no name of its own.
    pub fn mended(&self) -> Option<Text> {
        lock(&self.workspace.open).as_ref().and_then(|o| o.card.mended.clone())
    }

    pub fn saved(&self) -> Saved {
        let open = lock(&self.workspace.open);
        let card = open.as_ref().map(|o| &o.card);
        let file = card.and_then(|c| c.file.as_ref());
        Saved {
            name: file.map(|f| name_of(f)),
            path: file.map(|f| f.to_string_lossy().into_owned()),
            up_to_date: card.is_some_and(|c| c.file.is_some() && c.saved_step >= c.step),
            problem: lock(&self.workspace.problem).clone(),
        }
    }

    /// Ends work on the open project: the user's file gets the last steps, the working copy is no longer needed.
    pub fn finish(&self) {
        // Their last lines belong into the file.
        self.ai_leave();
        let behind = lock(&self.workspace.open)
            .as_ref()
            .is_some_and(|o| o.card.file.is_some() && o.card.saved_step < o.card.step);
        if behind {
            self.write_through();
        }
        self.close();
        *lock(&self.workspace.waiting) = None;
        if let Some(mut open) = lock(&self.workspace.open).take() {
            if let Some(file) = &open.card.file {
                self.remember(file, &open.card.title, &open.card.formula);
            }
            // Closed as it should be. Windows does not delete open files.
            drop(open.mark.take());
            let _ = std::fs::remove_file(mark_of(&open.copy));
            let safe = open.card.file.is_some() && open.card.saved_step >= open.card.step;
            // A project without a name and without content leaves nothing behind.
            if safe || open.card.step == 0 {
                discard(&open.copy);
            }
        }
    }

    fn cards(&self) -> Vec<(PathBuf, Card)> {
        let Ok(folder) = self.working_folder() else { return Vec::new() };
        let Ok(list) = std::fs::read_dir(folder) else { return Vec::new() };
        let current = lock(&self.workspace.open).as_ref().map(|o| o.copy.clone());
        let mut cards: Vec<(PathBuf, Card)> = list
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == EXTENSION) && Some(p) != current.as_ref())
            .filter(|p| left_behind(p).is_some())
            .filter_map(|p| Card::read(&p).or_else(|| Card::from_copy(&p)).map(|c| (p, c)))
            .collect();
        cards.sort_by(|a, b| b.1.opened_at.cmp(&a.1.opened_at));
        cards
    }

    /// Projects with steps that are only in the app's folder: never named, or left behind by a crash.
    pub fn unsaved(&self) -> Vec<Known> {
        self.cards()
            .into_iter()
            .filter(|(_, c)| c.step > c.saved_step)
            .map(|(copy, c)| Known {
                name: c.file.as_ref().map(|f| name_of(f)).unwrap_or_default(),
                interrupted: left_behind(&copy) == Some(true),
                path: copy.to_string_lossy().into_owned(),
                title: c.title,
                formula: c.formula,
                last: c.last,
                opened_at: c.opened_at,
                exists: true,
            })
            .collect()
    }

    /// Takes up a project from [`App::unsaved`] again.
    pub fn resume(self: &Arc<Self>, copy: &Path) -> Result<(), Refusal> {
        let known = self.cards().into_iter().find(|(p, _)| p == copy);
        let (copy, mut card) = known.ok_or_else(|| storage(&"it is no longer there"))?;
        let Ready { desk, copy, older, mended } = self.prepare(copy, true)?;
        card.opened_at = now();
        card.older = card.older.or(older);
        if mended.is_some() {
            card = Card { mended, ..Card::of(&desk) };
        }
        self.take(desk, copy, card)?;
        self.touched();
        Ok(())
    }

    /// Deletes a project from [`App::unsaved`] for good.
    pub fn forget_unsaved(&self, copy: &Path) {
        if let Some((copy, _)) = self.cards().into_iter().find(|(p, _)| p == copy) {
            discard(&copy);
        }
    }

    fn recent_file(&self) -> PathBuf {
        self.places.data.join("recent.json")
    }

    fn remember(&self, path: &Path, title: &str, formula: &str) {
        let mut list = self.recent();
        let entry = Known {
            path: path.to_string_lossy().into_owned(),
            name: name_of(path),
            title: title.to_owned(),
            formula: formula.to_owned(),
            last: None,
            interrupted: false,
            opened_at: now(),
            exists: true,
        };
        list.retain(|k| k.path != entry.path);
        list.insert(0, entry);
        list.truncate(12);
        // The list is a convenience; without it everything still works.
        let _ = std::fs::write(self.recent_file(), serde_json::to_vec_pretty(&list).unwrap_or_default());
    }

    /// Takes a project off the list of recent ones; its file stays.
    pub fn forget_recent(&self, path: &Path) {
        let mut list = self.recent();
        list.retain(|k| Path::new(&k.path) != path);
        let _ = std::fs::write(self.recent_file(), serde_json::to_vec_pretty(&list).unwrap_or_default());
    }

    /// Projects opened or saved lately, newest first.
    pub fn recent(&self) -> Vec<Known> {
        let list: Vec<Known> =
            std::fs::read(self.recent_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        list.into_iter().map(|k| Known { exists: Path::new(&k.path).is_file(), ..k }).collect()
    }
}

fn discard(copy: &Path) {
    let _ = std::fs::remove_file(copy);
    let _ = std::fs::remove_file(Card::path_of(copy));
    let _ = std::fs::remove_file(mark_of(copy));
}
