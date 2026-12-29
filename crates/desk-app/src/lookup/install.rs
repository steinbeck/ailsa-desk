//! Getting the database: download, checksum, unpacking, the list of shifts, and removing all of it.
//!
//! ```text
//! reference/
//!   download/            pieces of the archive, see desk_net::Parts
//!   ailsa-derep.new      being unpacked
//!   ailsa-derep.db       complete, never changed
//!   shifts.bin           list of all shifts, see lookup::build_index
//!   reference.json       written last: everything is ready
//! ```
//!
//! Each step leaves the folder in a state from which the next start continues.

use super::{OfferFacts, Stage, Work, Worker, problem, storage};
use crate::app::{App, lock};
use crate::why::{Why as _, because, unread};
use desk_core::exec::Refusal;
use desk_core::text;
use desk_core::text::Text;
use desk_net::{Parts, Patience, Release, Stop, Trouble, What, free_space, is_full};
use lookup::{Contents, Database, Problem, build_index};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

const DATABASE: &str = "ailsa-derep.db";
const UNPACKING: &str = "ailsa-derep.new";
const LIST: &str = "shifts.bin";
const RECEIPT: &str = "reference.json";
const PARTS: &str = "download";
/// Held by the app that works on the folder; a second one keeps away.
const LOCK: &str = "in-use";

/// The one version of the database this app was tested with.
///
/// Address and checksum are part of the app instead of being asked for at the source: what is unpacked is then known in
/// advance, whoever controls the connection. A new version of the database comes with a new version of the app.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Offer {
    pub url: String,
    pub what: What,
    pub doi: String,
    pub host: String,
    /// Length of the database in the archive.
    pub unpacked: u64,
    /// Length of the list of shifts, roughly.
    pub list: u64,
    /// Length of a piece of the download.
    pub piece: u64,
    /// Bytes left free for everything else on the disk.
    pub reserve: u64,
    /// Deletes the archive piece by piece while it is unpacked, even if there is room for both.
    pub thrifty: bool,
}

impl Offer {
    pub fn current() -> Self {
        Self {
            url: "https://ndownloader.figshare.com/files/72320854".into(),
            what: What {
                name: "AILSA reference database, version 6".into(),
                size: 1_159_084_658,
                md5: "d13ad76a9012df8f0a66ad81e804bac9".into(),
            },
            doi: "10.6084/m9.figshare.31073554".into(),
            host: "figshare.com".into(),
            unpacked: 4_591_173_632,
            list: 117_500_000,
            piece: 64 << 20,
            reserve: 200_000_000,
            thrifty: false,
        }
    }

    fn installed(&self) -> u64 {
        self.unpacked + self.list
    }

    /// Bytes that must be free if every piece of the archive is deleted as soon as it is unpacked.
    fn least(&self, held: u64) -> u64 {
        let missing = self.what.size.saturating_sub(held);
        missing.max((self.installed() + self.piece).saturating_sub(held)) + self.reserve
    }

    pub(super) fn facts(&self, folder: &Path) -> OfferFacts {
        let held = held(folder, self);
        OfferFacts {
            name: self.what.name.clone(),
            doi: self.doi.clone(),
            host: self.host.clone(),
            download: self.what.size,
            installed: self.installed(),
            needed: if folder.join(DATABASE).exists() { self.list + self.reserve } else { self.least(held) },
            free: free_space(folder).ok(),
        }
    }
}

/// Written when everything is in place.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Receipt {
    name: String,
    /// A file of the user instead of our own.
    file: Option<PathBuf>,
    /// Length of the database; another one means another file.
    bytes: u64,
    contents: Contents,
}

/// What a search needs to know.
pub(super) struct Installed {
    pub database: PathBuf,
    pub list: PathBuf,
    pub name: String,
}

fn receipt(folder: &Path) -> Option<Receipt> {
    serde_json::from_slice(&std::fs::read(folder.join(RECEIPT)).ok()?).ok()
}

pub(super) fn installed(folder: &Path) -> Option<Installed> {
    let receipt = receipt(folder)?;
    let database = receipt.file.unwrap_or_else(|| folder.join(DATABASE));
    let fine = std::fs::metadata(&database).is_ok_and(|m| m.len() == receipt.bytes);
    fine.then(|| Installed { database, list: folder.join(LIST), name: receipt.name })
}

/// Says so if a database of the user was in use and is gone.
pub(super) fn lost_file(folder: &Path) -> Option<Text> {
    let file = receipt(folder)?.file.filter(|_| installed(folder).is_none())?;
    Some(text!(
        "The file {} is no longer there or was changed.",
        "Die Datei {} ist nicht mehr da oder wurde geändert.";
        file.display()
    ))
}

fn held(folder: &Path, offer: &Offer) -> u64 {
    match Parts::found(&folder.join(PARTS)) {
        Ok(Some(parts)) if *parts.what() == offer.what => parts.held(),
        _ => 0,
    }
}

pub(super) fn stage_on_disk(folder: &Path, offer: &Offer) -> Stage {
    if installed(folder).is_some()
        && let Some(receipt) = receipt(folder)
    {
        return Stage::Ready {
            contents: receipt.contents,
            name: receipt.name,
            file: receipt.file.map(|f| f.to_string_lossy().into_owned()),
        };
    }
    let held = if folder.join(DATABASE).exists() { offer.what.size } else { held(folder, offer) };
    if held > 0 { Stage::Begun { held } } else { Stage::Missing }
}

/// Why the work ended before the database was ready.
enum End {
    Stopped,
    Trouble(Text),
}

impl From<Text> for End {
    fn from(text: Text) -> Self {
        Self::Trouble(text)
    }
}

fn full() -> Text {
    text!(
        "The disk is full. What has arrived is kept; make room and continue.",
        "Der Datenträger ist voll. Was angekommen ist, bleibt erhalten; schaffe Platz und mach dann weiter."
    )
}

fn disk(e: &io::Error) -> End {
    End::Trouble(if is_full(e) {
        full()
    } else {
        because("The files cannot be written: {}.", "Die Dateien lassen sich nicht schreiben: {}.", e)
    })
}

impl From<io::Error> for End {
    fn from(e: io::Error) -> Self {
        disk(&e)
    }
}

impl From<Problem> for End {
    fn from(e: Problem) -> Self {
        match e {
            Problem::Cancelled => Self::Stopped,
            Problem::Io(e) => disk(&e),
            e => Self::Trouble(problem(&e).text),
        }
    }
}

fn net(e: Trouble) -> End {
    let again = |en: &str, de: &str| {
        End::Trouble(Text::new(
            format!("{en} What has arrived is kept; you can continue at any time."),
            format!("{de} Was angekommen ist, bleibt erhalten; Du kannst jederzeit weitermachen."),
        ))
    };
    match e {
        Trouble::Stopped => End::Stopped,
        Trouble::Full => End::Trouble(full()),
        Trouble::Disk(e) => disk(&e),
        Trouble::Offline(why) => again(
            &format!("The connection to the server failed again and again ({why})."),
            &format!("Die Verbindung zum Server ist immer wieder fehlgeschlagen ({why})."),
        ),
        Trouble::Certificate(why) => End::Trouble(text!(
            "This computer does not trust the certificate of the server, so nothing was downloaded. On networks that inspect \
             connections, the certificate of the institute has to be installed in the operating system ({}).",
            "Dieser Rechner vertraut dem Zertifikat des Servers nicht, deshalb wurde nichts geladen. In Netzen, die \
             Verbindungen prüfen, muss das Zertifikat der Einrichtung im Betriebssystem installiert sein ({}).";
            why
        )),
        Trouble::Refused(status) => again(
            &format!("The server does not hand out the file (answer {status})."),
            &format!("Der Server gibt die Datei nicht heraus (Antwort {status})."),
        ),
        Trouble::Other(what) => again(
            &format!(
                "Something other than the database came back ({what}). Perhaps this network asks you to sign in first; \
                 open any web page in a browser to see."
            ),
            &format!(
                "Es kam etwas anderes zurück als die Datenbank ({what}). Vielleicht verlangt dieses Netz erst eine Anmeldung; \
                 das zeigt sich, wenn Du im Browser eine beliebige Seite öffnest."
            ),
        ),
    }
}

/// Tells the interface how far the work is, a few times per second.
struct Progress<'a> {
    app: &'a App,
    work: Work,
    total: u64,
    told: Option<Instant>,
    /// Beginning of the measurement of the speed.
    since: (Instant, u64),
    speed: Option<f64>,
}

impl<'a> Progress<'a> {
    fn new(app: &'a App, work: Work, done: u64, total: u64) -> Self {
        let mut new = Self { app, work, total, told: None, since: (Instant::now(), done), speed: None };
        new.at(done);
        new
    }

    fn at(&mut self, done: u64) {
        if self.told.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) && done < self.total {
            return;
        }
        self.told = Some(Instant::now());
        let (begun, from) = self.since;
        let seconds = begun.elapsed().as_secs_f64();
        if seconds >= 1.0 {
            #[allow(clippy::cast_precision_loss)]
            let now = done.saturating_sub(from) as f64 / seconds;
            self.speed = Some(self.speed.map_or(now, |before| 0.7 * before + 0.3 * now));
            self.since = (Instant::now(), done);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let speed = self.speed.map(|s| s as u64);
        *lock(&self.app.lookup.working) = Some(Stage::Working { work: self.work, done, total: self.total, speed });
        self.app.tell_lookup();
    }
}

fn busy() -> Refusal {
    Refusal::not_allowed(text!(
        "The reference database is already being fetched.",
        "Die Referenzdatenbank wird bereits geholt."
    ))
}

/// Begins or continues; returns at once. The rest is told by events.
pub(super) fn download(app: &Arc<App>) -> Result<(), Refusal> {
    let folder = app.lookup.folder();
    let offer = lock(&app.lookup.offer).clone();
    if installed(&folder).is_some() {
        return Ok(());
    }
    let facts = offer.facts(&folder);
    if let Some(free) = facts.free.filter(|free| *free < facts.needed) {
        return Err(Refusal {
            code: "no_space".into(),
            text: text!(
                "There is not enough room: {} GB must be free, {} GB are.",
                "Der Platz reicht nicht: {} GB müssen frei sein, {} GB sind es.";
                gigabytes(facts.needed), gigabytes(free)
            ),
        });
    }
    begin(app, move |app, stop| get(app, &folder, &offer, stop))
}

fn gigabytes(bytes: u64) -> String {
    // Rounded up, so that following the advice is enough.
    format!("{:.1}", bytes.div_ceil(100_000_000).to_string().parse::<f64>().unwrap_or(0.0) / 10.0)
}

fn begin(app: &Arc<App>, work: impl FnOnce(&App, &Stop) -> Result<(), End> + Send + 'static) -> Result<(), Refusal> {
    let mut worker = lock(&app.lookup.worker);
    if worker.as_ref().is_some_and(|w| !w.over.load(Ordering::Acquire) && !w.thread.is_finished()) {
        return Err(busy());
    }
    if let Some(old) = worker.take() {
        // It has nothing left to do but to tell its end, which must not come after the news of the new one.
        let _ = old.thread.join();
    }
    let folder = app.lookup.folder();
    let alone =
        std::fs::create_dir_all(&folder).and_then(|()| File::create(folder.join(LOCK))).map_err(|e| storage(&e))?;
    if matches!(alone.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
        return Err(busy());
    }
    *lock(&app.lookup.trouble) = None;
    let stop = Stop::default();
    let over = Arc::new(AtomicBool::new(false));
    let (app, seen, done) = (Arc::clone(app), stop.clone(), Arc::clone(&over));
    let thread = std::thread::spawn(move || {
        let end = work(&app, &seen);
        drop(alone);
        if let Err(End::Trouble(text)) = end {
            *lock(&app.lookup.trouble) = Some(text);
        }
        *lock(&app.lookup.working) = None;
        done.store(true, Ordering::Release);
        app.tell_lookup();
    });
    *worker = Some(Worker { stop, over, thread });
    Ok(())
}

fn get(app: &App, folder: &Path, offer: &Offer, stop: &Stop) -> Result<(), End> {
    let database = folder.join(DATABASE);
    if !database.exists() {
        let parts = Parts::open(&folder.join(PARTS), &offer.what, offer.piece)?;
        let mut progress = Progress::new(app, Work::Downloading, parts.held(), offer.what.size);
        desk_net::fetch(&offer.url, &parts, Patience::default(), stop, &mut |n| progress.at(n)).map_err(net)?;

        let mut progress = Progress::new(app, Work::Checking, 0, offer.what.size);
        match parts.verify(stop, &mut |n| progress.at(n))? {
            None => return Err(End::Stopped),
            Some(true) => {}
            Some(false) => {
                parts.clear()?;
                return Err(End::Trouble(text!(
                    "What arrived is not what the source published: the checksum differs. It was deleted; please try again.",
                    "Was angekommen ist, ist nicht das, was die Quelle veröffentlicht hat: Die Prüfsumme stimmt nicht. Es wurde \
                     gelöscht; versuch es bitte noch einmal."
                )));
            }
        }

        // With enough room the archive stays until its content is safe. Otherwise it goes piece by piece while it is
        // unpacked, and an interruption costs a new download of the pieces that are gone.
        let room = !offer.thrifty && free_space(folder).unwrap_or(0) >= offer.installed() + offer.reserve;
        let reader = parts.reader();
        let release = (!room).then(|| reader.release());
        unpack(app, reader, release.as_ref(), Some(offer.unpacked), folder, stop)?;
        parts.clear()?;
    }
    prepare(app, folder, None, &offer.what.name, stop)
}

/// Writes the one database of a ZIP archive to the folder.
fn unpack(
    app: &App,
    archive: impl Read + Seek,
    release: Option<&Release>,
    expected: Option<u64>,
    folder: &Path,
    stop: &Stop,
) -> Result<(), End> {
    let unusable = |why: Text| {
        End::Trouble(because("The archive cannot be unpacked: {}.", "Das Archiv lässt sich nicht entpacken: {}.", &why))
    };
    let mut archive = zip::ZipArchive::new(archive).map_err(|e| unusable(e.why()))?;
    let is_database = |i: &usize| {
        let name = archive.name_for_index(*i).and_then(Result::ok);
        name.is_some_and(|n| n.to_ascii_lowercase().ends_with(".db") && !n.starts_with("__MACOSX"))
    };
    let found: Vec<usize> = (0..archive.len()).filter(is_database).collect();
    let [index] = found.as_slice() else {
        return Err(unusable(text!(
            "it holds {} databases instead of one",
            "es enthält {} Datenbanken statt einer"; found.len()
        )));
    };
    let mut file = archive.by_index(*index).map_err(|e| unusable(e.why()))?;
    let size = file.size();
    if expected.is_some_and(|e| e != size) {
        return Err(unusable(text!("its content has {} bytes", "sein Inhalt hat {} Bytes"; size)));
    }
    if free_space(folder).is_ok_and(|free| release.is_none() && free < size) {
        return Err(End::Trouble(full()));
    }
    // The directory at the end was read. From here on the archive is read from front to back.
    if let Some(release) = release {
        release.begin();
    }
    let new = folder.join(UNPACKING);
    let mut out = BufWriter::with_capacity(1 << 20, File::create(&new)?);
    let mut progress = Progress::new(app, Work::Unpacking, 0, size);
    let mut buffer = vec![0_u8; 1 << 20];
    let mut done = 0;
    let written = loop {
        if stop.is_stopped() {
            break Err(End::Stopped);
        }
        // The last read also compares the checksum inside the archive.
        match file.read(&mut buffer) {
            Ok(0) if done == size => break Ok(()),
            Ok(0) => break Err(unusable(text!("it ends early", "es endet zu früh"))),
            Ok(n) if done + n as u64 > size => {
                break Err(unusable(text!("it is longer than it says", "es ist länger, als es angibt")));
            }
            Ok(n) => {
                if let Err(e) = out.write_all(buffer.get(..n).unwrap_or_default()) {
                    break Err(disk(&e));
                }
                done += n as u64;
                progress.at(done);
            }
            Err(e) => break Err(unusable(unread(&e))),
        }
    };
    let written = written.and_then(|()| Ok(out.flush().and_then(|()| out.get_ref().sync_all())?));
    // Without the data still in memory, which could not be written on a full disk.
    drop(out.into_parts());
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
        return written;
    }
    std::fs::rename(&new, folder.join(DATABASE))?;
    Ok(())
}

/// Makes the list of shifts and writes the receipt. `file` is a database of the user that stays where it is.
fn prepare(app: &App, folder: &Path, file: Option<PathBuf>, name: &str, stop: &Stop) -> Result<(), End> {
    let path = file.clone().unwrap_or_else(|| folder.join(DATABASE));
    let database = Database::open(&path)?;
    std::fs::create_dir_all(folder)?;
    let mut progress: Option<Progress<'_>> = None;
    build_index(&database, &folder.join(LIST), &|| stop.is_stopped(), &mut |done, total| {
        progress.get_or_insert_with(|| Progress::new(app, Work::Preparing, 0, total)).at(done);
    })?;
    let contents = database.contents()?;
    let receipt = Receipt { name: name.to_owned(), file, bytes: std::fs::metadata(&path)?.len(), contents };
    let new = folder.join(RECEIPT).with_extension("new");
    std::fs::write(&new, serde_json::to_vec_pretty(&receipt).map_err(io::Error::from)?)?;
    std::fs::rename(&new, folder.join(RECEIPT))?;
    Ok(())
}

/// Uses a database, or an archive with one, that is already on this computer: for computers without a network, and for
/// people who have AILSA. A database is read where it is; an archive is unpacked into the app's folder.
pub(super) fn use_file(app: &Arc<App>, path: &Path) -> Result<(), Refusal> {
    let folder = app.lookup.folder();
    let path = path.to_owned();
    let mut magic = [0_u8; 4];
    File::open(&path).and_then(|mut f| f.read_exact(&mut magic)).map_err(|e| problem(&Problem::Io(e)))?;
    let archived = magic == *b"PK\x03\x04";
    if !archived {
        // Said at once, not later by an event.
        Database::open(&path).map_err(|e| problem(&e))?;
    }
    let offer = lock(&app.lookup.offer).clone();
    begin(app, move |app, stop| {
        let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        std::fs::create_dir_all(&folder)?;
        if archived {
            let known = std::fs::metadata(&path)?.len() == offer.what.size;
            let expected = known.then_some(offer.unpacked);
            unpack(app, BufReader::new(File::open(&path)?), None, expected, &folder, stop)?;
            return prepare(app, &folder, None, if known { &offer.what.name } else { &name }, stop);
        }
        let known = std::fs::metadata(&path)?.len() == offer.unpacked;
        prepare(app, &folder, Some(path.clone()), if known { &offer.what.name } else { &name }, stop)
    })
}

/// Deletes everything the app has of the database. A file of the user stays.
pub(super) fn remove(app: &Arc<App>) -> Result<(), Refusal> {
    app.lookup.pause();
    lock(&app.lookup.searching).stop();
    let _alone = app.lookup.using.write().unwrap_or_else(PoisonError::into_inner);
    let folder = app.lookup.folder();
    // The receipt first: whatever happens then, nothing half deleted is taken for complete.
    for name in [RECEIPT, LIST, UNPACKING, DATABASE, LOCK] {
        match std::fs::remove_file(folder.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(storage(&e)),
            _ => {}
        }
    }
    if let Some(parts) = Parts::found(&folder.join(PARTS)).map_err(|e| storage(&e))? {
        parts.clear().map_err(|e| storage(&e))?;
    }
    let _ = std::fs::remove_dir(&folder);
    *lock(&app.lookup.trouble) = None;
    app.tell_lookup();
    Ok(())
}
