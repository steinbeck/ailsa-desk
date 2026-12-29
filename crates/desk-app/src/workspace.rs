//! Where projects live while they are open.
//!
//! The app never works in the user's file directly. It keeps a copy in its own folder, where each step is on disk at once,
//! and writes the user's file as a whole when things are quiet and at the end. A project may therefore lie in a synchronised
//! or a network folder: nobody ever sees it half written. If the file was changed by somebody else in the meantime, both
//! versions are kept.

use crate::app::{App, Event, lock};
use crate::users_file::{Moment, Put, Stamp, Trouble, apart, clear_leftovers, clear_part, complete, is_protected};
use crate::users_file::{behind_links, make_writable, part_of, put};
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
use std::time::{Duration, Instant};
use ts_rs::TS;

const EXTENSION: &str = "ailsadesk";
/// The user's file follows after this long without a change, and at the latest after `LATEST`.
const QUIET: Duration = Duration::from_millis(1500);
const LATEST: Duration = Duration::from_secs(20);
/// After a failure that may pass by itself, such as a server that does not answer.
const AGAIN: Duration = Duration::from_secs(30);
/// A damaged file is read into memory as a whole.
const LARGEST_DAMAGED: u64 = 2 << 30;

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
    /// The person has said that this write-protected file may be replaced.
    #[serde(default)]
    over_protection: bool,
    /// Name under which a file of the person is written at this moment. If it is still set later, the app has crashed.
    #[serde(default)]
    part: Option<PathBuf>,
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
    /// The file is write-protected. It is only replaced after `project.save` with `protected`.
    pub protected: bool,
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
    waiting: Mutex<Option<Waiting>>,
    wake: Condvar,
    problem: Mutex<Option<Text>>,
    /// What happened to the person's file although it was written. It stays until the project is closed or gets another name;
    /// the window puts it aside when somebody has read it.
    news: Mutex<Option<Text>>,
    /// The last writing ended at a protected file.
    protected: Mutex<bool>,
    /// One file of the person at a time, and none while the project is being closed.
    saving: Mutex<()>,
}

/// Something waits to be written.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    since: Instant,
    /// When the last change came.
    last: Instant,
    /// Not before this, because it has just failed.
    again: Option<Instant>,
}

impl Waiting {
    fn after(before: Option<Self>, now: Instant) -> Self {
        Self { since: before.map_or(now, |w| w.since), last: now, again: None }
    }

    fn is_due(self, now: Instant) -> bool {
        let passed = |since: Instant| now.saturating_duration_since(since);
        self.again.map_or(passed(self.last) >= QUIET || passed(self.since) >= LATEST, |again| now >= again)
    }
}

fn now() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Something is wrong with the folder of the app itself.
fn storage(trouble: impl Into<Trouble>) -> Refusal {
    let why = trouble.into().reason();
    Refusal {
        code: "storage".into(),
        text: Text::new(
            format!("The app cannot keep the project in its own folder: {}.", why.en),
            format!("Die App kann das Projekt nicht in ihrem eigenen Ordner aufheben: {}.", why.de),
        ),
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
            over_protection: false,
            part: None,
        }
    }

    /// If a session ended between writing the person's file and noting it here, the file looks like somebody else's. Whose it is
    /// says the content. None if there is nothing in the copy that the file does not have; the copy is then gone.
    fn after_crash(mut self, copy: &Path) -> Option<Self> {
        let Some(file) = self.file.clone().filter(|f| Stamp::of(f).is_some_and(|there| Some(there) != self.seen))
        else {
            return Some(self);
        };
        // The copy may have to finish or take back a step that was interrupted, so it is opened for writing.
        let (Ok(ours), Ok(theirs)) = (Store::open(copy), Store::look(&file)) else { return Some(self) };
        if ours.is_contained_in(&theirs).unwrap_or(false) {
            drop(ours);
            self.clear_part(copy);
            discard(copy);
            return None;
        }
        if theirs.is_contained_in(&ours).unwrap_or(false) {
            // First, while the card still names the version before: it is that one which may lie beside the file.
            self.clear_part(copy);
            self.seen = Stamp::of(&file);
            self.saved_step = theirs.load().map_or(0, |l| l.entries.len() as u64);
            let _ = self.write(copy);
        }
        Some(self)
    }

    /// Clears away what an earlier session of the app was writing when it ended.
    fn clear_part(&mut self, copy: &Path) {
        if let Some(part) = self.part.take() {
            clear_part(&part, &copy.with_extension("whole"), self.seen, self.file.as_deref());
            let _ = self.write(copy);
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
        // Shared: two that look at the same time must not take each other for somebody at work.
        Ok(file) => file.try_lock_shared().ok().map(|()| true),
        Err(_) => Some(false),
    }
}

fn about(state: &State) -> (String, String) {
    (
        state.get::<Project>(&"project".into()).map(|p| p.title.clone()).unwrap_or_default(),
        state.get::<Sample>(&"sample".into()).map(|s| s.formula.clone()).unwrap_or_default(),
    )
}

/// A complete copy of the open project, on its way to the person's file.
struct Whole {
    path: PathBuf,
    /// The last step in it.
    step: u64,
    /// The working copy it was made of.
    copy: PathBuf,
    card: Card,
}

/// A file of the person that does not open, without the words of the system.
fn cannot_read(path: &Path, e: &std::io::Error) -> Refusal {
    let why = crate::why::unread(e);
    let name = name_of(path);
    Refusal {
        code: "cannot_open".into(),
        text: Text::new(
            format!("“{name}” cannot be opened: {}.", why.en),
            format!("„{name}“ lässt sich nicht öffnen: {}.", why.de),
        ),
    }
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

/// `Prüfung (conflict 2026-12-28 13.50.07).ailsadesk`, with a number behind it if that is taken.
fn conflict_name(target: &Path, n: u32) -> PathBuf {
    let stamp = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H.%M.%S").to_string();
    let more = if n == 0 { String::new() } else { format!(" {n}") };
    apart(target, &format!("conflict {stamp}{more}"))
}

/// The ending is part of the name. A name with a dot in it is not cut: `Fraction 3.2` is no file of the kind `2`.
fn with_ending(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(format!(".{EXTENSION}"));
    name.into()
}

/// What the person has already said yes to.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub struct Agreed {
    /// The file with this name may be replaced.
    pub replace: bool,
    /// Also if it is write-protected. It stays so afterwards.
    pub protected: bool,
}

/// The name of a file that is not there any more is no reason to lose the rest.
fn cannot_save(path: &Path, trouble: Trouble) -> Refusal {
    let (why, what) = (trouble.reason(), trouble.advice());
    let name = name_of(path);
    Refusal {
        code: if trouble == Trouble::Protected { "protected" } else { "storage" }.into(),
        text: Text::new(
            format!("“{name}” cannot be saved: {}. {}", why.en, what.en),
            format!("„{name}“ lässt sich nicht sichern: {}. {}", why.de, what.de),
        ),
    }
}

impl App {
    fn working_folder(&self) -> Result<PathBuf, Refusal> {
        let folder = self.places.data.join("working");
        std::fs::create_dir_all(&folder).map_err(storage)?;
        Ok(folder)
    }

    fn fresh_copy(&self) -> Result<PathBuf, Refusal> {
        let folder = self.working_folder()?;
        let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
        (0..10_000)
            .map(|n| folder.join(format!("{stamp}-{n:04}.{EXTENSION}")))
            .find(|p| !p.exists())
            .ok_or_else(|| storage(Trouble::Name))
    }

    /// Starts a project without a name. Each step is kept from the beginning.
    pub fn new_project(self: &Arc<Self>) -> Result<(), Refusal> {
        let copy = self.fresh_copy()?;
        let store = Store::create(&copy).map_err(storage)?;
        let mut desk = Desk::new(store, crate::app::clock()).map_err(storage)?;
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
        let damaged = std::fs::read(&copy).map_err(storage)?;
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
        // A folder opens like a file on some systems, and on others it is refused as if a right were missing.
        let there = std::fs::metadata(&path).and_then(|m| match m.is_dir() {
            true => Err(std::io::ErrorKind::IsADirectory.into()),
            false => File::open(&path).map(drop),
        });
        there.map_err(|e| cannot_read(&path, &e))?;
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
        let copy = self.fresh_copy()?;
        let mut stamp = Stamp::of(&path);
        // If somebody writes the file at this moment, half of it would be old.
        for _ in 0..5 {
            let _ = std::fs::remove_file(&copy);
            std::fs::copy(&path, &copy).map_err(|e| {
                discard(&copy);
                cannot_read(&path, &e)
            })?;
            make_writable(&copy).map_err(storage)?;
            let after = Stamp::of(&path);
            if after == stamp {
                break;
            }
            stamp = after;
        }
        let ready = self.prepare(copy.clone(), false).inspect_err(|_| discard(&copy))?;
        self.finish();
        for (left, mut card) in self.cards() {
            if card.file.as_ref() != Some(&path) {
                continue;
            }
            card.clear_part(&left);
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
        card.write(&copy).map_err(storage)?;
        let mark = mark(&copy);
        *lock(&self.workspace.open) = Some(Open { copy, card, mark });
        *lock(&self.workspace.news) = None;
        self.say(None, false);
        self.install(desk);
        self.tell(Event::Saved { saved: self.saved() });
        Ok(())
    }

    /// Says how the last writing went; the window shows it beside the name.
    fn say(&self, problem: Option<Text>, protected: bool) {
        *lock(&self.workspace.problem) = problem;
        *lock(&self.workspace.protected) = protected;
    }

    /// A complete copy of the open project in the app's own folder, and the last step in it. The project is only held for
    /// this moment: how long the disk or the server of the person takes, nobody who works has to wait for.
    fn whole(&self) -> Result<Whole, Trouble> {
        let open = lock(&self.workspace.open).as_ref().map(|o| (o.copy.clone(), o.card.clone()));
        let (copy, card) = open.ok_or(Trouble::Gone)?;
        let made = self.with_desk(|desk| Ok(complete(desk.store(), &copy).map(|p| (p, desk.journal().last_step()))));
        let (path, step) = made.map_err(|_| Trouble::Gone)?.inspect_err(|e| {
            self.problems.note("project", "storage", &e.to_string());
        })?;
        Ok(Whole { path, step, copy, card })
    }

    /// Puts the project where the person wants it, with everything that is asked before.
    fn write(&self, whole: &Whole, target: &Path, known: Option<Stamp>, over: bool) -> Result<Put, Trouble> {
        let real = behind_links(target);
        if !over && is_protected(&real) {
            return Err(Trouble::Protected);
        }
        let part = part_of(&real);
        self.note_part(&whole.copy, Some(part.clone()));
        let put = put(&whole.path, target, known, &part, &|_: Moment| {});
        self.note_part(&whole.copy, None);
        if let Err(e) = &put {
            self.problems.note("project", "save", &format!("{e:?}"));
        } else {
            clear_leftovers(target);
        }
        put
    }

    fn note_part(&self, copy: &Path, part: Option<PathBuf>) {
        if let Some(open) = lock(&self.workspace.open).as_mut().filter(|o| o.copy == copy) {
            open.card.part = part;
            // Without it a crash at the wrong moment leaves a file behind, nothing worse.
            let _ = open.card.write(&open.copy);
        }
    }

    /// Writes to a place the person has chosen. Refuses, with a question for the window, what they have not agreed to.
    fn write_chosen(
        &self,
        whole: &Whole,
        path: &Path,
        own: Option<Stamp>,
        agreed: Agreed,
    ) -> Result<(Stamp, Option<Text>), Refusal> {
        let exists = |new: bool| Refusal {
            code: "exists".into(),
            text: if new {
                text!(
                    "“{}” was written by another program just now. Replace it?",
                    "„{}“ wurde gerade eben von einem anderen Programm geschrieben. Ersetzen?"; name_of(path)
                )
            } else {
                text!("“{}” exists already. Replace it?", "„{}“ gibt es schon. Ersetzen?"; name_of(path))
            },
        };
        let there = Stamp::of(path);
        if there.is_some() && !agreed.replace && there != own {
            return Err(exists(own.is_some()));
        }
        // Before a file of an older format gets its copy: a refusal leaves everything as it was.
        if !agreed.protected && is_protected(&behind_links(path)) {
            return Err(cannot_save(path, Trouble::Protected));
        }
        let kept = self.keep_older(path).map_err(|e| cannot_save(path, e.into()))?;
        match self.write(whole, path, there, agreed.protected).map_err(|e| cannot_save(path, e))? {
            Put::Done(stamp) => Ok((stamp, kept)),
            Put::Changed => Err(exists(true)),
        }
    }

    /// Gives the project a name and a place, or a new one.
    pub fn save_as(self: &Arc<Self>, path: &Path) -> Result<(), Refusal> {
        self.save_as_agreed(path, Agreed::default())
    }

    pub fn save_as_agreed(self: &Arc<Self>, path: &Path, agreed: Agreed) -> Result<(), Refusal> {
        let path = with_ending(path);
        {
            let _alone = lock(&self.workspace.saving);
            let whole = self.whole().map_err(|e| cannot_save(&path, e))?;
            let own = whole.card.seen.filter(|_| whole.card.file.as_ref() == Some(&path));
            let written = self.write_chosen(&whole, &path, own, agreed);
            let _ = std::fs::remove_file(&whole.path);
            let (stamp, kept) = written?;
            if let Some(open) = lock(&self.workspace.open).as_mut().filter(|o| o.copy == whole.copy) {
                open.card.file = Some(path.clone());
                open.card.seen = Some(stamp);
                open.card.saved_step = whole.step;
                open.card.step = open.card.step.max(whole.step);
                open.card.older = None;
                open.card.mended = None;
                open.card.over_protection = agreed.protected;
                open.card.write(&open.copy).map_err(storage)?;
            }
            *lock(&self.workspace.news) = kept;
            self.say(None, false);
        }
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
        self.save_copy_agreed(path, Agreed::default())
    }

    pub fn save_copy_agreed(&self, path: &Path, agreed: Agreed) -> Result<(), Refusal> {
        let path = with_ending(path);
        let _alone = lock(&self.workspace.saving);
        let whole = self.whole().map_err(|e| cannot_save(&path, e))?;
        let written = self.write_chosen(&whole, &path, None, agreed);
        let _ = std::fs::remove_file(&whole.path);
        written.map(|_| ())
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
            *waiting = Some(Waiting::after(*waiting, Instant::now()));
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
                            Some(w) if w.is_due(Instant::now()) => break,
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

    /// Writes the user's file now, if there is one.
    pub fn write_through(&self) {
        let _alone = lock(&self.workspace.saving);
        self.write_now();
    }

    /// The person has said that the protected file may be replaced, now and as long as they work on it.
    pub fn write_over_protection(&self) {
        if let Some(open) = lock(&self.workspace.open).as_mut() {
            open.card.over_protection = true;
        }
        self.write_through();
    }

    fn write_now(&self) {
        let Some((target, card)) =
            lock(&self.workspace.open).as_ref().and_then(|o| Some((o.card.file.clone()?, o.card.clone())))
        else {
            return;
        };
        // A file of an older format is only replaced if there is something new to save.
        if card.older.is_some() && card.step <= card.saved_step {
            return;
        }
        let whole = match self.whole() {
            Ok(whole) => whole,
            Err(e) => return self.failed(&target, e),
        };
        let written = self.write_or_keep_both(&whole, &target);
        let _ = std::fs::remove_file(&whole.path);
        let (place, stamp, kept) = match written {
            Ok(written) => written,
            Err(e) => return self.failed(&target, e),
        };
        if let Some(open) = lock(&self.workspace.open).as_mut().filter(|o| o.copy == whole.copy) {
            open.card.file = Some(place.clone());
            open.card.seen = Some(stamp);
            open.card.saved_step = whole.step;
            open.card.step = open.card.step.max(whole.step);
            let _ = open.card.write(&open.copy);
        }
        let conflict = (place != target).then(|| {
            let (title, formula) = self.state().map(|s| about(&s)).unwrap_or_default();
            self.remember(&place, &title, &formula);
            text!(
                "“{}” was changed by another program or computer. Your version is now saved as “{}”; the other one is unchanged.",
                "„{}“ wurde von einem anderen Programm oder Rechner geändert. Deine Fassung heißt jetzt „{}“, die andere ist unverändert.";
                name_of(&target), name_of(&place)
            )
        });
        if let Some(news) = conflict.or(kept) {
            *lock(&self.workspace.news) = Some(news);
        }
        self.say(None, false);
        self.tell(Event::Saved { saved: self.saved() });
    }

    /// The person's file, or one beside it if somebody else has written theirs in the meantime.
    fn write_or_keep_both(&self, whole: &Whole, target: &Path) -> Result<(PathBuf, Stamp, Option<Text>), Trouble> {
        let there = Stamp::of(target);
        // A file that is gone is written again; the folder may have been away for a moment.
        if there.is_none() || there == whole.card.seen {
            if !whole.card.over_protection && is_protected(&behind_links(target)) {
                return Err(Trouble::Protected);
            }
            let kept = self.keep_older(target)?;
            if let Put::Done(stamp) = self.write(whole, target, there, whole.card.over_protection)? {
                return Ok((target.to_owned(), stamp, kept));
            }
        }
        for n in 0..100 {
            let place = conflict_name(target, n);
            if let Put::Done(stamp) = self.write(whole, &place, None, false)? {
                return Ok((place, stamp, None));
            }
        }
        Err(Trouble::Name)
    }

    fn failed(&self, target: &Path, trouble: Trouble) {
        let (why, what) = (trouble.reason(), trouble.advice());
        let name = name_of(target);
        let safe = if trouble.may_pass() {
            text!(
                "Your steps are safe in the app and will be saved there as soon as it works again.",
                "Deine Schritte sind in der App sicher und werden dort gesichert, sobald es wieder geht."
            )
        } else {
            text!("Your steps are safe in the app.", "Deine Schritte sind in der App sicher.")
        };
        let problem = Text::new(
            format!("“{name}” cannot be saved: {}. {} {}", why.en, what.en, safe.en),
            format!("„{name}“ lässt sich nicht sichern: {}. {} {}", why.de, what.de, safe.de),
        );
        self.say(Some(problem), trouble == Trouble::Protected);
        if trouble.may_pass() {
            let now = Instant::now();
            let mut waiting = lock(&self.workspace.waiting);
            waiting.get_or_insert(Waiting { since: now, last: now, again: Some(now + AGAIN) });
        }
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
            problem: lock(&self.workspace.problem).clone().or_else(|| lock(&self.workspace.news).clone()),
            protected: *lock(&self.workspace.protected),
        }
    }

    /// Ends work on the open project: the user's file gets the last steps, the working copy is no longer needed.
    pub fn finish(&self) {
        // Their last lines belong into the file.
        self.ai_leave();
        let behind = lock(&self.workspace.open)
            .as_ref()
            .is_some_and(|o| o.card.file.is_some() && o.card.saved_step < o.card.step);
        let _alone = lock(&self.workspace.saving);
        if behind {
            self.write_now();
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
            .filter_map(|(copy, card)| Some((copy.clone(), card.after_crash(&copy)?)))
            .collect();
        cards.sort_by(|a, b| b.1.opened_at.cmp(&a.1.opened_at));
        cards
    }

    /// Projects with steps that are only in the app's folder: never named, or left behind by a crash.
    pub fn unsaved(&self) -> Vec<Known> {
        self.cards()
            .into_iter()
            // Also if a crash came in the moment in which the old file was gone and the new one not there yet.
            .filter(|(_, c)| c.step > c.saved_step || c.file.as_ref().is_some_and(|f| !f.exists()))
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
        let (copy, mut card) = known.ok_or_else(|| Refusal {
            code: "missing".into(),
            text: text!("This project is no longer there.", "Dieses Projekt gibt es nicht mehr."),
        })?;
        card.clear_part(&copy);
        let Ready { desk, copy, older, mended } = self.prepare(copy, true)?;
        card.opened_at = now();
        card.older = card.older.or(older);
        if card.file.as_ref().is_some_and(|f| !f.exists()) {
            // Nothing of it is in the person's file any more.
            card.saved_step = 0;
        }
        if mended.is_some() {
            card = Card { mended, ..Card::of(&desk) };
        }
        self.take(desk, copy, card)?;
        self.touched();
        Ok(())
    }

    /// Deletes a project from [`App::unsaved`] for good.
    pub fn forget_unsaved(&self, copy: &Path) {
        if let Some((copy, mut card)) = self.cards().into_iter().find(|(p, _)| p == copy) {
            card.clear_part(&copy);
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

/// With everything that lies beside it, also what was only being written when the app was killed.
fn discard(copy: &Path) {
    let _ = std::fs::remove_file(copy);
    for beside in ["json", "json.new", "open", "whole", "whole-journal"] {
        let _ = std::fs::remove_file(copy.with_extension(beside));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use desk_core::command::Command;
    use desk_core::model::Actor;

    #[test]
    fn what_failed_is_tried_again_after_a_while_and_at_once_after_a_change() {
        let start = Instant::now();
        let at = |seconds: f64| start + Duration::from_secs_f64(seconds);
        let first = Waiting::after(None, start);
        assert!(!first.is_due(at(1.0)) && first.is_due(at(1.6)));
        // Somebody who never pauses gets their file all the same.
        let busy = (1..=20).fold(first, |w, second| Waiting::after(Some(w), at(f64::from(second))));
        assert!(busy.is_due(at(20.1)));
        let failed = Waiting { since: start, last: start, again: Some(start + AGAIN) };
        assert!(!failed.is_due(at(29.0)) && failed.is_due(at(30.0)));
        assert!(Waiting::after(Some(failed), at(5.0)).is_due(at(6.6)));
    }

    /// The app ended after the new version had taken its place and before that was noted, and the copy has gone on since. The
    /// version before is one the app knew, so nothing of it may stay beside the person's file.
    #[test]
    fn the_version_before_is_cleared_away_although_the_copy_holds_more() {
        let (folder, own) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (file, copy) = (folder.path().join("case.ailsadesk"), own.path().join("copy.ailsadesk"));
        let step = |text: &str| {
            let store = if copy.exists() { Store::open(&copy) } else { Store::create(&copy) }.unwrap();
            let mut desk = Desk::new(store, crate::app::clock()).unwrap();
            desk.run(&Actor::Human, Command::NotesAdd { about: None, text: text.into() }, None).unwrap();
            Card::of(&desk)
        };
        let part = part_of(&file);
        step("one");
        std::fs::copy(&copy, &part).unwrap();
        // Both are of the same size. Written in the same millisecond they would be the same to the app.
        let earlier = std::time::SystemTime::now() - Duration::from_secs(10);
        File::options().write(true).open(&part).unwrap().set_modified(earlier).unwrap();
        let seen = Stamp::of(&part);
        step("two");
        std::fs::copy(&copy, &file).unwrap();
        let card = Card { file: Some(file.clone()), seen, part: Some(part), saved_step: 1, ..step("three") };

        let mut card = card.after_crash(&copy).expect("the copy holds more than the file");
        card.clear_part(&copy);
        let names = std::fs::read_dir(folder.path()).unwrap().map(|e| e.unwrap().file_name());
        assert_eq!(names.collect::<Vec<_>>(), ["case.ailsadesk"]);
        assert_eq!((card.seen, card.saved_step), (Stamp::of(&file), 2));
    }
}
