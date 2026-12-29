//! Writing a file that belongs to the person.
//!
//! It appears whole or not at all. A version of somebody else is never replaced without being looked at: where the system
//! can do it, the two files change places in one step, and what was there before is examined afterwards. Rights, marks and
//! the date of creation stay with the file, and a link stays a link.

use desk_core::store::{Store, StoreError};
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Size and time of a file as last seen: enough to notice that somebody else wrote it.
#[derive(Debug, Clone, Copy, Eq, Serialize, Deserialize)]
pub(crate) struct Stamp {
    bytes: u64,
    modified_ms: u128,
    /// Start of the SHA-256 of the content, where the time alone may not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<u64>,
}

impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        let content = self.content.zip(other.content).is_none_or(|(a, b)| a == b);
        (self.bytes, self.modified_ms) == (other.bytes, other.modified_ms) && content
    }
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Self> {
        let look = || {
            let meta = std::fs::metadata(path).ok()?;
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some(Self { bytes: meta.len(), modified_ms: modified.as_millis(), content: None })
        };
        let mut seen = look()?;
        // Sticks and older disks count in whole or every other second. Two versions of a project often have the same size, so
        // there the content has to be read. The time is looked at once more afterwards, because reading takes a while.
        for _ in 0..3 {
            if !seen.modified_ms.is_multiple_of(1000) {
                break;
            }
            let content = start_of_hash(path).ok()?;
            let after = look()?;
            if after == seen {
                return Some(Self { content: Some(content), ..seen });
            }
            seen = after;
        }
        Some(seen)
    }
}

fn start_of_hash(path: &Path) -> io::Result<u64> {
    let mut hash = Sha256::new();
    let mut file = File::open(path)?;
    let mut block = vec![0; 1 << 16];
    loop {
        match file.read(&mut block)? {
            0 => break,
            n => hash.update(&block[..n]),
        }
    }
    let start = hash.finalize().first_chunk::<8>().copied().unwrap_or_default();
    Ok(u64::from_be_bytes(start))
}

/// Why a file cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// The file itself is protected. The person can allow it all the same.
    Protected,
    NotAllowed,
    ReadOnlyDisk,
    Full,
    TooLarge,
    Gone,
    InUse,
    Unreachable,
    Name,
    /// The copy in the app's own folder could not be made.
    Own {
        full: bool,
    },
    System(Option<i32>),
}

impl From<&io::Error> for Trouble {
    fn from(e: &io::Error) -> Self {
        // Windows: another program has the file open and does not share it.
        if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
            return Self::InUse;
        }
        match e.kind() {
            ErrorKind::PermissionDenied => Self::NotAllowed,
            ErrorKind::ReadOnlyFilesystem => Self::ReadOnlyDisk,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::Full,
            ErrorKind::FileTooLarge => Self::TooLarge,
            ErrorKind::NotFound | ErrorKind::NotADirectory => Self::Gone,
            ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => Self::InUse,
            ErrorKind::HostUnreachable
            | ErrorKind::NetworkUnreachable
            | ErrorKind::NetworkDown
            | ErrorKind::NotConnected
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::TimedOut
            | ErrorKind::StaleNetworkFileHandle => Self::Unreachable,
            ErrorKind::InvalidFilename => Self::Name,
            _ => Self::System(e.raw_os_error()),
        }
    }
}

impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Self {
        Self::from(&e)
    }
}

impl From<StoreError> for Trouble {
    fn from(e: StoreError) -> Self {
        Self::Own { full: matches!(e, StoreError::Full) }
    }
}

impl Trouble {
    /// It may work later without anybody doing something about the name or the rights.
    pub fn may_pass(self) -> bool {
        !matches!(self, Self::Protected | Self::Name | Self::TooLarge)
    }

    /// What is wrong, as part of a sentence. Never a path of the app's own and never the words of the system, which
    /// speaks another language than the window.
    pub fn reason(self) -> Text {
        match self {
            Self::Protected => text!("the file is write-protected", "die Datei ist schreibgeschützt"),
            Self::NotAllowed => {
                text!("the system does not allow writing there", "das System erlaubt dort kein Schreiben")
            }
            Self::ReadOnlyDisk => text!("the disk can only be read", "der Datenträger lässt sich nur lesen"),
            Self::Full => text!("the disk is full", "der Datenträger ist voll"),
            Self::TooLarge => {
                text!("the file is too large for this disk", "die Datei ist für diesen Datenträger zu groß")
            }
            Self::Gone => text!("the folder is no longer there", "den Ordner gibt es nicht mehr"),
            Self::InUse => text!("another program holds the file", "ein anderes Programm hält die Datei fest"),
            Self::Unreachable => text!("the server does not answer", "der Server antwortet nicht"),
            Self::Name => text!("this name is not possible there", "dieser Name ist dort nicht möglich"),
            Self::Own { full: true } => text!(
                "the disk with the app's own folder is full",
                "der Datenträger mit dem eigenen Ordner der App ist voll"
            ),
            Self::Own { full: false } => text!(
                "the app cannot make a copy in its own folder",
                "die App kann in ihrem eigenen Ordner keine Kopie anlegen"
            ),
            Self::System(Some(code)) => text!("the system reports error {}", "das System meldet Fehler {}"; code),
            Self::System(None) => text!("the system reports an error", "das System meldet einen Fehler"),
        }
    }

    /// What can be done about it, as a sentence.
    pub fn advice(self) -> Text {
        match self {
            Self::Protected => text!(
                "You can have it replaced all the same, or give your version a name of its own with “Save as…”.",
                "Du kannst sie trotzdem ersetzen lassen oder Deiner Fassung mit „Sichern als…“ einen eigenen Namen geben."
            ),
            Self::NotAllowed => text!(
                "Choose another place with “Save as…”, or change the rights of the folder.",
                "Wähle mit „Sichern als…“ einen anderen Ort, oder ändere die Rechte des Ordners."
            ),
            Self::Full | Self::Own { full: true } => text!(
                "Make room, or choose another place with “Save as…”.",
                "Schaffe Platz, oder wähle mit „Sichern als…“ einen anderen Ort."
            ),
            Self::Gone => text!(
                "Connect the disk again, or choose another place with “Save as…”.",
                "Schließe den Datenträger wieder an, oder wähle mit „Sichern als…“ einen anderen Ort."
            ),
            Self::InUse => text!("Close it there and try again.", "Schließe sie dort und versuche es noch einmal."),
            Self::Unreachable => text!(
                "Check the connection, or choose another place with “Save as…”.",
                "Prüfe die Verbindung, oder wähle mit „Sichern als…“ einen anderen Ort."
            ),
            Self::Name => {
                text!("Choose another name with “Save as…”.", "Wähle mit „Sichern als…“ einen anderen Namen.")
            }
            Self::ReadOnlyDisk | Self::TooLarge | Self::Own { full: false } | Self::System(_) => {
                text!("Choose another place with “Save as…”.", "Wähle mit „Sichern als…“ einen anderen Ort.")
            }
        }
    }
}

/// How an attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Put {
    Done(Stamp),
    /// There is a version the app does not know. It is where it was, ours is not written.
    Changed,
}

/// Moments at which somebody else could come in between; tests do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moment {
    Written,
    Checked,
    Exchanged,
}

/// Where a file really is. The link the person sees stays, also if its target does not exist yet.
pub(crate) fn behind_links(path: &Path) -> PathBuf {
    let mut real = path.to_owned();
    for _ in 0..40 {
        let Ok(to) = std::fs::read_link(&real) else { break };
        real = real.parent().map_or_else(|| to.clone(), |folder| folder.join(&to));
    }
    real
}

/// Whether the file is protected against writing: by its rights, by a mark, or because it belongs to somebody else.
pub(crate) fn is_protected(path: &Path) -> bool {
    #[cfg(unix)]
    {
        // A disk that can only be read is another matter: no yes of the person helps there.
        let allowed = rustix::fs::access(path, rustix::fs::Access::WRITE_OK);
        path.exists() && allowed.is_err_and(|e| e != rustix::io::Errno::ROFS)
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly())
    }
}

/// The app's own copy of a protected file. Copying takes the rights along.
pub(crate) fn make_writable(copy: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(copy, std::fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        let mut rights = std::fs::metadata(copy)?.permissions();
        #[allow(clippy::permissions_set_readonly_false)] // on Windows this is a mark, not a right for everybody
        rights.set_readonly(false);
        std::fs::set_permissions(copy, rights)
    }
}

/// A name for the file while it is written, beside the one it will replace.
pub(crate) fn part_of(real: &Path) -> PathBuf {
    let token = &uuid::Uuid::new_v4().simple().to_string()[..12];
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    // Most systems allow 255 bytes for a name.
    let name = if name.len() > 200 { "project" } else { &*name };
    real.with_file_name(format!(".{name}.{token}.part"))
}

/// Puts a complete file in the place of another.
///
/// `new` lies in the app's own folder and stays there. `known` is the version the app has seen at `target`, none if there
/// should be no file. `part` is a name from [`part_of`]; the caller has written down that it is ours.
pub(crate) fn put(
    new: &Path,
    target: &Path,
    known: Option<Stamp>,
    part: &Path,
    meanwhile: &dyn Fn(Moment),
) -> Result<Put, Trouble> {
    let real = &behind_links(target);
    let without_part = |result| {
        let _ = std::fs::remove_file(part);
        result
    };
    if Stamp::of(real) != known {
        return Ok(Put::Changed);
    }
    let ours = match write_part(new, real, part) {
        Ok(ours) => ours,
        Err(e) => return without_part(Err(e.into())),
    };
    meanwhile(Moment::Written);
    // Writing may have taken minutes on a slow network.
    let there = Stamp::of(real);
    if there.is_some() && there != known {
        return without_part(Ok(Put::Changed));
    }
    meanwhile(Moment::Checked);
    let Some(there) = there else {
        // No file, or it has been taken away since. A name that is suddenly in use is left alone.
        return match put_new(part, real) {
            Ok(true) => Ok(settled(ours, new, real)),
            Ok(false) => without_part(Ok(Put::Changed)),
            Err(e) => without_part(Err(e.into())),
        };
    };
    // From here on nothing is deleted that is not certainly ours or the version the app knew.
    let clear = |file: &Path, known: Stamp| {
        if Stamp::of(file) == Some(known) || known == ours && same_content(new, file) {
            let _ = remove(file);
            Ok(())
        } else {
            keep_apart(file, real)
        }
    };
    let before = match exchange(part, real) {
        Ok(Exchange::Done(before)) => before,
        Ok(Exchange::Taken(before)) => {
            clear(&before, there)?;
            return without_part(Ok(Put::Changed));
        }
        // This place cannot exchange two files. Between the look above and this line lies nothing but the call itself.
        Ok(Exchange::Impossible) => {
            return match std::fs::rename(part, real) {
                Ok(()) => Ok(settled(ours, new, real)),
                Err(e) => without_part(Err(e.into())),
            };
        }
        Err(e) => return without_part(Err(e.into())),
    };
    meanwhile(Moment::Exchanged);
    if Stamp::of(&before) == Some(there) {
        let _ = remove(&before);
        return Ok(settled(ours, new, real));
    }
    // Somebody was faster by a moment: their version goes back to where they put it.
    match exchange(&before, real) {
        Ok(Exchange::Done(after)) => clear(&after, ours)?,
        // And somebody else in the moment after that.
        Ok(Exchange::Taken(after)) => {
            clear(&after, ours)?;
            keep_apart(&before, real)?;
        }
        Ok(Exchange::Impossible) | Err(_) => {
            keep_apart(&before, real)?;
            return Ok(settled(ours, new, real));
        }
    }
    Ok(Put::Changed)
}

/// Deletes a file of the app, or the version it has replaced, also if that was protected.
fn remove(file: &Path) -> io::Result<()> {
    #[cfg(windows)]
    make_writable(file)?;
    std::fs::remove_file(file)
}

/// How two files changed places.
enum Exchange {
    /// The new one is at its place, the one from there has this name now.
    Done(PathBuf),
    /// Somebody else has put a version there in the meantime. The one from before has this name; the new one stayed where it was.
    Taken(PathBuf),
    Impossible,
}

/// Lets two files change places.
fn exchange(file: &Path, target: &Path) -> io::Result<Exchange> {
    #[cfg(test)]
    match tests::WAY.get() {
        tests::Way::Usual => {}
        tests::Way::Simple => return Ok(Exchange::Impossible),
        tests::Way::Steps => return exchange_in_steps(file, target),
    }
    #[cfg(windows)]
    return exchange_in_steps(file, target);
    #[cfg(not(windows))]
    system::exchange(file, target)
}

/// For Windows, which cannot do it in one step. `ReplaceFile` seems made for it, but if another program comes in between, it
/// puts the old file back over theirs. Here a name that is in use is never written over, so nothing can be lost; for a
/// moment there is no file under the name.
#[cfg_attr(not(windows), allow(dead_code))]
fn exchange_in_steps(file: &Path, target: &Path) -> io::Result<Exchange> {
    let aside = aside_of(file);
    if !put_new(target, &aside)? {
        return Err(ErrorKind::AlreadyExists.into());
    }
    match put_new(file, target) {
        Ok(true) => Ok(Exchange::Done(aside)),
        Ok(false) => Ok(Exchange::Taken(aside)),
        Err(e) => {
            // The old one goes back. A virus scanner may hold a new file for a moment.
            for _ in 0..50 {
                match put_new(&aside, target) {
                    Ok(true) => return Err(e),
                    Ok(false) => return Ok(Exchange::Taken(aside)),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
            Err(e)
        }
    }
}

/// Where the old version is between the two steps, and after a crash at that moment.
fn aside_of(part: &Path) -> PathBuf {
    part.with_extension("old.part")
}

/// Moves a file to a name that is free. False if it is not.
fn put_new(file: &Path, target: &Path) -> io::Result<bool> {
    #[cfg(test)]
    if tests::WAY.get() == tests::Way::Simple {
        return system::put_new_simply(file, target);
    }
    system::put_new(file, target)
}

/// Writes the file beside its place, down to the disk, with everything that belongs to the old one.
fn write_part(new: &Path, real: &Path, part: &Path) -> io::Result<Stamp> {
    std::fs::copy(new, part)?;
    File::options().write(true).open(part)?.sync_all()?;
    take_over(real, part);
    Stamp::of(part).ok_or_else(|| ErrorKind::NotFound.into())
}

/// What a crash left under a name the app had written down. Normally the beginning of our own file, or the old version in the
/// moment after the exchange. If it is neither, it belongs to somebody else and gets a name that can be seen.
pub(crate) fn clear_part(part: &Path, whole: &Path, seen: Option<Stamp>, target: Option<&Path>) {
    for part in [part.to_owned(), aside_of(part)] {
        let Some(stamp) = Stamp::of(&part) else { continue };
        let known = Some(stamp) == seen || is_unfinished(&part, whole).unwrap_or(false);
        match target {
            Some(target) if !known && Store::look(&part).is_ok() => {
                let _ = keep_apart(&part, target);
            }
            _ => {
                let _ = remove(&part);
            }
        }
    }
}

/// Some systems give the file another time when it is moved. Whether it is still ours then says its content.
fn settled(ours: Stamp, new: &Path, real: &Path) -> Put {
    #[cfg(unix)]
    if let Some(folder) = real.parent().and_then(|f| File::open(f).ok()) {
        let _ = folder.sync_all();
    }
    match Stamp::of(real) {
        Some(there) if there != ours && same_content(new, real) => Put::Done(there),
        _ => Put::Done(ours),
    }
}

fn same_content(a: &Path, b: &Path) -> bool {
    let length = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
    length(a).is_some() && length(a) == length(b) && is_beginning(a, b).unwrap_or(false)
}

/// Whether `part` is what a copy of `whole` looks like when it was interrupted: its beginning or, on Windows, a file of the full
/// length with zeros where nothing has arrived yet.
fn is_unfinished(part: &Path, whole: &Path) -> io::Result<bool> {
    let (mut part, mut whole) = (File::open(part)?, File::open(whole)?);
    let (mut x, mut y) = (vec![0; 1 << 12], vec![0; 1 << 12]);
    loop {
        let n = part.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        if whole.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] && x[..n].iter().any(|b| *b != 0) {
            return Ok(false);
        }
    }
}

/// Whether `whole` begins with everything `part` holds.
fn is_beginning(part: &Path, whole: &Path) -> io::Result<bool> {
    let (mut part, mut whole) = (File::open(part)?, File::open(whole)?);
    let (mut x, mut y) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = part.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        if whole.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

/// Gives a version without a place a name of its own beside the file.
fn keep_apart(version: &Path, real: &Path) -> io::Result<()> {
    for n in 1..1000 {
        if put_new(version, &apart(real, &format!("version {n}")))? {
            return Ok(());
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// `Prüfung.ailsadesk` and `conflict 1` give `Prüfung (conflict 1).ailsadesk`.
pub(crate) fn apart(path: &Path, what: &str) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" ({what})"));
    if let Some(ending) = path.extension() {
        name.push(".");
        name.push(ending);
    }
    path.with_file_name(name)
}

/// Rights, marks and the date of creation of the file that is replaced. What the system does not allow stays undone: the
/// content matters more.
#[cfg(unix)]
fn take_over(old: &Path, new: &Path) {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
    let (Ok(was), Ok(is)) = (std::fs::metadata(old), std::fs::metadata(new)) else { return };
    #[cfg(target_os = "macos")]
    if let (Ok(created), Ok(file)) = (was.created(), File::options().write(true).open(new)) {
        use std::os::macos::fs::FileTimesExt;
        let _ = file.set_times(std::fs::FileTimes::new().set_created(created));
    }
    let marks = marks_of(old);
    // Marks are written like content, so before the file may be protected; lists of rights belong to the rights.
    let (rights, others): (Vec<_>, Vec<_>) = marks.iter().partition(|(name, _)| name.starts_with("system."));
    set_marks(new, &others);
    let mut mode = was.mode() & 0o777;
    if was.gid() != is.gid() && chown(new, None, Some(was.gid())).is_err() {
        // What a group was allowed to do is not meant for another one.
        mode &= 0o707;
    }
    if was.uid() != is.uid() {
        let _ = chown(new, Some(was.uid()), None);
    }
    let _ = std::fs::set_permissions(new, std::fs::Permissions::from_mode(mode));
    set_marks(new, &rights);
}

/// Extended attributes: labels of the Finder, tags of the desktops of Linux, lists of rights.
#[cfg(unix)]
fn marks_of(path: &Path) -> Vec<(String, Vec<u8>)> {
    const LARGEST: usize = 1 << 20;
    let mut names = vec![0u8; 1 << 16];
    let Ok(length) = rustix::fs::listxattr(path, names.as_mut_slice()) else { return Vec::new() };
    let names = names.get(..length).unwrap_or_default().split(|b| *b == 0).filter(|n| !n.is_empty());
    names
        .filter_map(|name| {
            let name = std::str::from_utf8(name).ok()?;
            let size = rustix::fs::getxattr_query(path, name).ok().filter(|n| *n <= LARGEST)?;
            let mut value = vec![0u8; size];
            let read = rustix::fs::getxattr(path, name, value.as_mut_slice()).ok()?;
            value.truncate(read);
            Some((name.to_owned(), value))
        })
        .collect()
}

#[cfg(unix)]
fn set_marks(path: &Path, marks: &[&(String, Vec<u8>)]) {
    for (name, value) in marks {
        let _ = rustix::fs::setxattr(path, name.as_str(), value, rustix::fs::XattrFlags::empty());
    }
}

/// Windows: the rights come from the folder. The date of creation and the mark for protection are taken along.
#[cfg(windows)]
fn take_over(old: &Path, new: &Path) {
    use std::os::windows::fs::FileTimesExt;
    let Ok(was) = std::fs::metadata(old) else { return };
    if let (Ok(created), Ok(file)) = (was.created(), File::options().write(true).open(new)) {
        let _ = file.set_times(std::fs::FileTimes::new().set_created(created));
    }
    if was.permissions().readonly() {
        let _ = std::fs::set_permissions(new, was.permissions());
    }
}

/// Removes what a crash of an earlier version left beside this file. What another computer may be writing at this moment, and
/// whatever only looks similar, stays.
pub(crate) fn clear_leftovers(target: &Path) {
    /// Nothing is written for this long.
    const OLD: Duration = Duration::from_secs(3600);
    let real = behind_links(target);
    let (Some(folder), Some(name)) = (real.parent(), real.file_name().and_then(|n| n.to_str())) else { return };
    let Ok(list) = std::fs::read_dir(folder) else { return };
    for entry in list.flatten() {
        let is_ours = entry.file_name().to_str().is_some_and(|n| is_leftover(n, name));
        let age = || {
            let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            SystemTime::now().duration_since(meta.modified().ok()?).ok()
        };
        if is_ours && age().is_some_and(|age| age > OLD) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// `.Name.ailsadesk.4711.tmp` and its journal: until December 2026 the app wrote under such names.
fn is_leftover(name: &str, target: &str) -> bool {
    let rest = name.strip_prefix('.').and_then(|n| n.strip_prefix(target)).and_then(|n| n.strip_prefix('.'));
    let number = rest.map(|r| r.strip_suffix("-journal").unwrap_or(r)).and_then(|r| r.strip_suffix(".tmp"));
    number.is_some_and(|n| (1..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A complete copy of a project in the app's own folder. The database is never written over a network, and in the person's
/// folder there is at no time more than one file of the app.
pub(crate) fn complete(store: &Store, copy: &Path) -> Result<PathBuf, StoreError> {
    let whole = copy.with_extension("whole");
    let _ = std::fs::remove_file(&whole);
    store.copy_to(&whole).inspect_err(|_| {
        let _ = std::fs::remove_file(&whole);
    })?;
    Ok(whole)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod system {
    use super::Exchange;
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;
    use std::io;
    use std::path::Path;

    /// Servers and some file systems for sticks cannot do it; the system then says so in different ways.
    fn is_impossible(e: Errno) -> bool {
        [Errno::NOSYS, Errno::INVAL, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&e)
    }

    pub fn exchange(file: &Path, target: &Path) -> io::Result<Exchange> {
        match renameat_with(CWD, file, CWD, target, RenameFlags::EXCHANGE) {
            Ok(()) => Ok(Exchange::Done(file.to_owned())),
            Err(e) if is_impossible(e) => Ok(Exchange::Impossible),
            Err(e) => Err(e.into()),
        }
    }

    pub fn put_new(file: &Path, target: &Path) -> io::Result<bool> {
        match renameat_with(CWD, file, CWD, target, RenameFlags::NOREPLACE) {
            Ok(()) => Ok(true),
            Err(Errno::EXIST) => Ok(false),
            Err(e) if is_impossible(e) => put_new_simply(file, target),
            Err(e) => Err(e.into()),
        }
    }

    pub fn put_new_simply(file: &Path, target: &Path) -> io::Result<bool> {
        // A second name for the same file is refused as well if the name is taken.
        match std::fs::hard_link(file, target) {
            Ok(()) => {
                let _ = std::fs::remove_file(file);
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(_) if std::fs::symlink_metadata(target).is_ok() => Ok(false),
            Err(_) => std::fs::rename(file, target).map(|()| true),
        }
    }
}

#[cfg(windows)]
mod system {
    use std::io;
    use std::path::Path;
    use winsafe::{MoveFileEx, co};

    fn error(e: co::ERROR) -> io::Error {
        io::Error::from_raw_os_error(i32::try_from(e.raw()).unwrap_or(0))
    }

    /// This call takes the usual paths only.
    fn usual(path: &Path) -> Option<&str> {
        path.to_str().filter(|p| p.encode_utf16().count() < 240)
    }

    pub fn put_new(file: &Path, target: &Path) -> io::Result<bool> {
        let (Some(from), Some(to)) = (usual(file), usual(target)) else { return put_new_simply(file, target) };
        match MoveFileEx(from, Some(to), co::MOVEFILE::WRITE_THROUGH).map_err(error) {
            Ok(()) => Ok(true),
            Err(e) if matches!(e.raw_os_error(), Some(80 | 183)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn put_new_simply(file: &Path, target: &Path) -> io::Result<bool> {
        if target.exists() { Ok(false) } else { std::fs::rename(file, target).map(|()| true) }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    thread_local! {
        pub(super) static WAY: Cell<Way> = const { Cell::new(Way::Usual) };
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Way {
        Usual,
        /// As on a server or a stick that can neither exchange files nor refuse a name that is taken.
        Simple,
        /// As on Windows.
        Steps,
    }

    struct Place {
        /// Of the person, and of the app.
        folder: tempfile::TempDir,
        own: tempfile::TempDir,
    }

    impl Place {
        fn new() -> Self {
            let place = Self { folder: tempfile::tempdir().unwrap(), own: tempfile::tempdir().unwrap() };
            std::fs::write(place.new_version(), "mine").unwrap();
            place
        }

        fn file(&self) -> PathBuf {
            self.folder.path().join("Prüfung 1.ailsadesk")
        }

        fn new_version(&self) -> PathBuf {
            self.own.path().join("copy.whole")
        }

        fn put(&self, known: Option<Stamp>, meanwhile: &dyn Fn(Moment)) -> Result<Put, Trouble> {
            put(&self.new_version(), &self.file(), known, &part_of(&self.file()), meanwhile)
        }

        /// Everything in the folder of the person.
        fn all(&self) -> BTreeMap<String, String> {
            let list = std::fs::read_dir(self.folder.path()).unwrap().map(|e| e.unwrap());
            // Some disks of the Mac take letters apart.
            let name =
                |n: std::ffi::OsString| n.into_string().unwrap().replace("u\u{308}", "ü").replace("a\u{308}", "ä");
            list.map(|e| (name(e.file_name()), std::fs::read_to_string(e.path()).unwrap())).collect()
        }

        /// Whether this disk can let two files change places; sticks cannot.
        fn can_exchange(&self) -> bool {
            let (a, b) = (self.folder.path().join("a"), self.folder.path().join("b"));
            std::fs::write(&a, "").unwrap();
            std::fs::write(&b, "").unwrap();
            let can = matches!(exchange(&a, &b), Ok(Exchange::Done(_)));
            std::fs::read_dir(self.folder.path())
                .unwrap()
                .for_each(|e| std::fs::remove_file(e.unwrap().path()).unwrap());
            if !can {
                println!("this disk cannot exchange files");
            }
            can
        }

        /// As a synchronisation does it: written beside, then put in place.
        fn somebody_writes(&self, content: &str) {
            let beside = self.own.path().join("theirs");
            std::fs::write(&beside, content).unwrap();
            std::fs::rename(beside, self.file()).unwrap();
        }
    }

    fn all(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter().map(|(n, c)| ((*n).to_owned(), (*c).to_owned())).collect()
    }

    #[test]
    fn whoever_comes_in_between_keeps_their_version() {
        for way in [Way::Usual, Way::Steps] {
            WAY.set(way);
            whoever_comes_in_between(way);
        }
    }

    fn whoever_comes_in_between(way: Way) {
        for before in [None, Some("old")] {
            for moment in [Moment::Written, Moment::Checked, Moment::Exchanged] {
                let place = Place::new();
                if !place.can_exchange() && moment != Moment::Written {
                    continue;
                }
                if let Some(old) = before {
                    std::fs::write(place.file(), old).unwrap();
                }
                let done = place.put(Stamp::of(&place.file()), &|m| {
                    if m == moment {
                        place.somebody_writes("somebody else's");
                    }
                });
                let expected = match (before, moment) {
                    // Nothing was exchanged, so nobody came in between.
                    (None, Moment::Exchanged) => all(&[("Prüfung 1.ailsadesk", "mine")]),
                    _ => all(&[("Prüfung 1.ailsadesk", "somebody else's")]),
                };
                assert_eq!(place.all(), expected, "{way:?} {before:?} {moment:?} {done:?}");
                // Theirs came after ours was in place: then ours is the version before, and the next writing notices it.
                let last = before.is_some() && moment == Moment::Exchanged;
                let mine = expected == all(&[("Prüfung 1.ailsadesk", "mine")]);
                assert_eq!(matches!(done, Ok(Put::Done(_))), last || mine, "{way:?} {before:?} {moment:?}");
                if let (Ok(Put::Done(stamp)), true) = (done, last) {
                    assert_ne!(Some(stamp), Stamp::of(&place.file()));
                }
            }
        }
    }

    /// As on a stick: the same size, and the same time because it counts in whole seconds.
    #[test]
    fn versions_with_the_same_size_and_time_are_told_apart() {
        let place = Place::new();
        let at = UNIX_EPOCH + Duration::from_secs(1_798_000_000);
        let write = |content: &str| {
            std::fs::write(place.file(), content).unwrap();
            File::options().write(true).open(place.file()).unwrap().set_modified(at).unwrap();
            Stamp::of(&place.file())
        };
        let (first, second) = (write("one"), write("two"));
        assert_ne!(first, second);
        assert_eq!(write("one"), first);
        assert_eq!(place.put(second, &|_| {}), Ok(Put::Changed));
        // What an earlier version of the app wrote down has no content.
        let earlier: Stamp = serde_json::from_str(r#"{ "bytes": 3, "modified_ms": 1798000000000 }"#).unwrap();
        assert_eq!(Some(earlier), first);
    }

    #[test]
    fn of_two_who_come_in_between_neither_is_lost() {
        let place = Place::new();
        if !place.can_exchange() {
            return;
        }
        std::fs::write(place.file(), "old").unwrap();
        let done = place.put(Stamp::of(&place.file()), &|m| match m {
            Moment::Checked => place.somebody_writes("the first"),
            Moment::Exchanged => place.somebody_writes("the second one"),
            Moment::Written => {}
        });
        assert_eq!(done, Ok(Put::Changed));
        let kept = all(&[("Prüfung 1 (version 1).ailsadesk", "the second one"), ("Prüfung 1.ailsadesk", "the first")]);
        assert_eq!(place.all(), kept);
    }

    #[test]
    fn a_place_without_exchange_is_looked_at_just_before() {
        WAY.set(Way::Simple);
        for before in [None, Some("old")] {
            let place = Place::new();
            if let Some(old) = before {
                std::fs::write(place.file(), old).unwrap();
            }
            let known = Stamp::of(&place.file());
            let done = place.put(known, &|m| {
                if m == Moment::Written {
                    place.somebody_writes("somebody else's");
                }
            });
            assert_eq!(done, Ok(Put::Changed));
            assert_eq!(place.all(), all(&[("Prüfung 1.ailsadesk", "somebody else's")]));
            let done = place.put(Stamp::of(&place.file()), &|_| {});
            assert_eq!(done, Ok(Put::Done(Stamp::of(&place.file()).unwrap())));
            assert_eq!(place.all(), all(&[("Prüfung 1.ailsadesk", "mine")]));
        }
        WAY.set(Way::Usual);
    }

    /// A name longer than most systems allow with something added, and one with a dot at the front.
    #[test]
    fn unusual_names_work() {
        for name in [format!("{}.ailsadesk", "ä".repeat(110)), ".hidden.ailsadesk".to_owned(), "no ending".to_owned()]
        {
            let place = Place::new();
            let target = place.folder.path().join(&name);
            for _ in 0..2 {
                let done = put(&place.new_version(), &target, Stamp::of(&target), &part_of(&target), &|_| {});
                assert!(matches!(done, Ok(Put::Done(_))), "{name}: {done:?}");
            }
            assert_eq!(place.all(), all(&[(&name, "mine")]));
        }
    }

    #[test]
    fn what_a_crash_leaves_is_told_apart() {
        let kept = Path::new("Prüfung 1 (version 1).ailsadesk");
        let place = Place::new();
        let project = |path: &Path| drop(Store::create(path).unwrap());
        project(&place.file());
        let seen = Stamp::of(&place.file());
        std::fs::remove_file(place.new_version()).unwrap();
        project(&place.new_version());
        let ours = std::fs::read(place.new_version()).unwrap();
        let part = part_of(&place.file());
        let mut left: Vec<(&str, Vec<u8>, bool)> = vec![
            ("the beginning of ours", ours[..5000].to_vec(), false),
            ("all of ours", ours.clone(), false),
            // Windows gives a copy its full length at once and fills it afterwards.
            (
                "ours, filled up to the middle",
                [&ours[..ours.len() / 2], &vec![0; ours.len() - ours.len() / 2]].concat(),
                false,
            ),
            ("nothing yet", Vec::new(), false),
            ("the beginning of something forgotten", vec![7; 5000], false),
        ];
        // Another project under our name: somebody's version in the moment of the exchange.
        let other = place.own.path().join("other.ailsadesk");
        project(&other);
        rusqlite::Connection::open(&other).unwrap().execute("UPDATE meta SET value = 'x'", []).unwrap();
        left.push(("somebody's version", std::fs::read(&other).unwrap(), true));
        for (what, content, stays) in left {
            std::fs::write(&part, content).unwrap();
            clear_part(&part, &place.new_version(), seen, Some(&place.file()));
            assert!(!part.exists(), "{what}");
            assert_eq!(place.folder.path().join(kept).exists(), stays, "{what}");
        }
        // The version from before the exchange, known by its size and time.
        std::fs::rename(place.file(), &part).unwrap();
        std::fs::remove_file(place.folder.path().join(kept)).unwrap();
        clear_part(&part, &place.own.path().join("nothing"), seen, Some(&place.file()));
        assert!(std::fs::read_dir(place.folder.path()).unwrap().next().is_none());
    }

    /// Other programs put their versions in place at any moment. Each has to be found again: at its place, or displaced by a
    /// later one of theirs, but never by ours.
    #[test]
    fn no_version_is_lost_in_a_race() {
        for way in [Way::Usual, Way::Steps] {
            WAY.set(way);
            race(way);
        }
    }

    fn race(way: Way) {
        let place = Place::new();
        if !place.can_exchange() {
            return;
        }
        std::fs::write(place.file(), "version 0").unwrap();
        let mut known = Stamp::of(&place.file());
        let (mut noticed, mut written) = (0, 0);
        // Theirs comes at every moment from the start to a little after the end.
        let start = std::time::Instant::now();
        (0..5).for_each(|_| known = place.put(known, &|_| {}).ok().and_then(|_| Stamp::of(&place.file())));
        let usual = start.elapsed() / 5;
        for round in 1..=300u64 {
            let theirs = format!("version {round} {}", "x".repeat(usize::try_from(round % 7).unwrap()));
            let beside = place.own.path().join("beside");
            std::fs::write(&beside, &theirs).unwrap();
            std::fs::write(place.new_version(), format!("mine {round}")).unwrap();
            let done = RefCell::new(None);
            std::thread::scope(|s| {
                let (place, beside) = (&place, &beside);
                s.spawn(move || {
                    let wait = std::time::Instant::now();
                    while wait.elapsed() < usual * u32::try_from(round * 7 % 60).unwrap() / 40 {
                        std::hint::spin_loop();
                    }
                    // On Windows a file that is just being exchanged may be held for a moment.
                    while std::fs::rename(beside, place.file()).is_err() {
                        std::thread::yield_now();
                    }
                });
                *done.borrow_mut() = Some(place.put(known, &|_| {}));
            });
            let there = std::fs::read_to_string(place.file()).unwrap();
            assert_eq!(there, theirs, "{way:?}, round {round}: {:?}", done.borrow());
            match done.into_inner().unwrap() {
                // Ours was in place first; the next writing has to notice theirs.
                Ok(Put::Done(stamp)) => {
                    written += 1;
                    assert_ne!(Some(stamp), Stamp::of(&place.file()), "round {round}");
                }
                Ok(Put::Changed) => noticed += 1,
                // Windows may refuse while the other one is at it. Then ours is written later.
                Err(e) => assert!(cfg!(windows) && e.may_pass(), "round {round}: {e:?}"),
            }
            known = Stamp::of(&place.file());
            assert_eq!(place.all().len(), 1, "{way:?}, round {round}: {:?}", place.all());
        }
        println!("{way:?}: {noticed} noticed, {written} after ours");
        assert!(noticed > 0 && written > 0, "{noticed} noticed, {written} after ours");
    }
}
