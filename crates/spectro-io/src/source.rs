//! Where files come from: a folder, a ZIP archive, a single file or memory.
//!
//! All paths inside a source use `/` and are relative to its root. A source never leaves its root: symbolic links that
//! point outside, `..` and absolute names are not listed and cannot be read.

use crate::error::{Error, ErrorKind, Result};
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// Upper bounds for what an untrusted source may claim.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub entries: usize,
    pub depth: usize,
    /// Bytes of one file after decompression.
    pub file_bytes: u64,
    /// Decompressed bytes of a whole archive.
    pub total_bytes: u64,
    /// Values of one spectrum, real and imaginary part counted separately. Readers check this before they allocate
    /// ([`crate::bytes::check_points`]), because a header of a few bytes can promise any size.
    pub points: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { entries: 200_000, depth: 24, file_bytes: 1 << 30, total_bytes: 8 << 30, points: 1 << 28 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub bytes: u64,
}

/// Something in a source that is not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: String,
    pub why: &'static str,
}

const LINK: &str = "a link to another place; links are not followed";
const CLOSED: &str = "you have no permission to read it";
/// Spectra full of zeros pack well, a measurement stopped early even a hundredfold. Beyond this size and ratio it is a trap: it
/// would cost memory and minutes and hold nothing.
const LARGE: u64 = 64 << 20;
const MOST_RATIO: u64 = 200;

/// What the system says, without its numbers and in words that can be translated.
fn why(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "it does not exist".to_owned(),
        std::io::ErrorKind::PermissionDenied => "you have no permission to read it".to_owned(),
        _ => format!("the system reports an error ({e})"),
    }
}

fn why_not_unpacked(e: &zip::result::ZipError) -> String {
    use zip::result::ZipError;
    match e {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) | ZipError::InvalidPassword => {
            "the archive is protected with a password; unpack it first".to_owned()
        }
        ZipError::CompressionMethodNotSupported(_) | ZipError::UnsupportedArchive(_) => {
            "the archive uses a kind of compression this program does not know; unpack it first".to_owned()
        }
        ZipError::Io(e) => format!("cannot be read: {}", why(e)),
        _ => "this is not a ZIP archive, or its end is missing".to_owned(),
    }
}

pub trait Source: Send + Sync {
    /// Name for people: the folder or file name without its path.
    fn name(&self) -> &str;
    /// All files, sorted by path.
    fn entries(&self) -> &[Entry];
    /// What is there but was not looked at, and why.
    fn left_out(&self) -> &[LeftOut] {
        &[]
    }
    /// Whole content of one file.
    fn read(&self, path: &str) -> Result<Vec<u8>>;
    /// At most `max` bytes from the start of a file, for recognising formats.
    fn head(&self, path: &str, max: usize) -> Result<Vec<u8>> {
        let mut bytes = self.read(path)?;
        bytes.truncate(max);
        Ok(bytes)
    }
    /// Hands the content of a file to `work` piece by piece, for files too large to be held in memory. Ends with an error
    /// after [`Limits::total_bytes`].
    fn stream(&self, path: &str, work: &mut dyn FnMut(&mut dyn Read) -> Result<()>) -> Result<()> {
        work(&mut self.read(path)?.as_slice())
    }
    /// At most `len` bytes from position `start` on; fewer at the end of the file.
    fn range(&self, path: &str, start: u64, len: usize) -> Result<Vec<u8>> {
        let mut bytes = self.read(path)?;
        let start = usize::try_from(start).unwrap_or(usize::MAX).min(bytes.len());
        bytes.drain(..start);
        bytes.truncate(len);
        Ok(bytes)
    }
    fn exists(&self, path: &str) -> bool {
        self.entries().binary_search_by(|e| e.path.as_str().cmp(path)).is_ok()
    }
    fn size(&self, path: &str) -> Option<u64> {
        let found = self.entries().binary_search_by(|e| e.path.as_str().cmp(path)).ok()?;
        self.entries().get(found).map(|e| e.bytes)
    }
    /// The bounds readers have to keep when they allocate memory for this source.
    fn limits(&self) -> Limits {
        Limits::default()
    }
}

/// Opens a folder, a ZIP archive or a single file.
pub fn open(path: &Path) -> Result<Box<dyn Source>> {
    open_with(path, Limits::default())
}

pub fn open_with(path: &Path, limits: Limits) -> Result<Box<dyn Source>> {
    let name = path.file_name().map_or_else(|| "data".to_owned(), |n| n.to_string_lossy().into_owned());
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, &name, format!("cannot be opened: {}", why(&e))))?;
    if meta.is_dir() {
        return Ok(Box::new(FolderSource::new(path, name, limits)?));
    }
    let mut file = std::fs::File::open(path)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, &name, format!("cannot be opened: {}", why(&e))))?;
    let mut magic = [0u8; 4];
    let got = file.read(&mut magic).unwrap_or(0);
    if got == 4 && (magic == *b"PK\x03\x04" || magic == *b"PK\x05\x06") {
        file.rewind()
            .map_err(|e| Error::new(ErrorKind::NotAccessible, &name, format!("cannot be read: {}", why(&e))))?;
        return Ok(Box::new(ZipSource::new(file, name, limits)?));
    }
    Ok(Box::new(SingleFile::new(path, name, meta.len(), limits)))
}

struct FolderSource {
    root: PathBuf,
    name: String,
    entries: Vec<Entry>,
    left_out: Vec<LeftOut>,
    limits: Limits,
}

impl FolderSource {
    fn new(root: &Path, name: String, limits: Limits) -> Result<Self> {
        let root = root
            .canonicalize()
            .map_err(|e| Error::new(ErrorKind::NotAccessible, &name, format!("cannot be opened: {}", why(&e))))?;
        let mut entries = Vec::new();
        let mut left_out = Vec::new();
        let mut open = vec![(root.clone(), String::new(), 0usize)];
        while let Some((dir, prefix, depth)) = open.pop() {
            let list = match std::fs::read_dir(&dir) {
                Ok(list) => list,
                // On the Mac the person decides for some folders whether a program may look into them.
                Err(e) if prefix.is_empty() => {
                    let what = format!("cannot be read: {}", why(&e));
                    return Err(Error::new(ErrorKind::NotAccessible, &name, what));
                }
                Err(_) => {
                    left_out.push(LeftOut { path: prefix, why: CLOSED });
                    continue;
                }
            };
            for item in list.flatten() {
                let file_name = item.file_name().to_string_lossy().into_owned();
                if file_name == ".DS_Store" || file_name == "__MACOSX" || file_name.starts_with("._") {
                    continue;
                }
                let path = if prefix.is_empty() { file_name } else { format!("{prefix}/{file_name}") };
                let Ok(kind) = item.file_type() else { continue };
                // A link is followed only if it stays inside the folder and leads to a file.
                if kind.is_symlink() {
                    let inside = item.path().canonicalize().is_ok_and(|t| t.starts_with(&root) && t.is_file());
                    if !inside {
                        left_out.push(LeftOut { path, why: LINK });
                        continue;
                    }
                }
                if kind.is_dir() {
                    if depth < limits.depth {
                        open.push((item.path(), path, depth + 1));
                    }
                } else if let Ok(meta) = std::fs::metadata(item.path())
                    && meta.is_file()
                {
                    entries.push(Entry { path, bytes: meta.len() });
                }
                if entries.len() > limits.entries {
                    return Err(Error::new(
                        ErrorKind::TooLarge,
                        &name,
                        format!("the folder holds more than {} files; choose a smaller one", limits.entries),
                    ));
                }
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        left_out.sort_by(|a, b| a.path.cmp(&b.path));
        if entries.is_empty()
            && let Some(closed) = left_out.iter().find(|l| l.why == CLOSED)
        {
            let what = "cannot be read: you have no permission to read it";
            return Err(Error::new(ErrorKind::NotAccessible, format!("{name}/{}", closed.path), what));
        }
        Ok(Self { root, name, entries, left_out, limits })
    }

    fn locate(&self, path: &str) -> Result<PathBuf> {
        if !self.exists(path) {
            return Err(Error::new(ErrorKind::NotAccessible, path, "there is no such file"));
        }
        Ok(self.root.join(path))
    }
}

impl Source for FolderSource {
    fn name(&self) -> &str {
        &self.name
    }
    fn limits(&self) -> Limits {
        self.limits
    }
    fn left_out(&self) -> &[LeftOut] {
        &self.left_out
    }
    fn entries(&self) -> &[Entry] {
        &self.entries
    }
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        read_bounded(&self.locate(path)?, path, self.limits.file_bytes)
    }
    fn head(&self, path: &str, max: usize) -> Result<Vec<u8>> {
        head_of(&self.locate(path)?, path, max)
    }
    fn stream(&self, path: &str, work: &mut dyn FnMut(&mut dyn Read) -> Result<()>) -> Result<()> {
        stream_file(&self.locate(path)?, path, self.limits.total_bytes, work)
    }
    fn range(&self, path: &str, start: u64, len: usize) -> Result<Vec<u8>> {
        range_of(&self.locate(path)?, path, start, len)
    }
}

struct SingleFile {
    path: PathBuf,
    name: String,
    entries: Vec<Entry>,
    limits: Limits,
}

impl SingleFile {
    fn new(path: &Path, name: String, bytes: u64, limits: Limits) -> Self {
        let entries = vec![Entry { path: name.clone(), bytes }];
        Self { path: path.to_owned(), name, entries, limits }
    }

    fn locate(&self, path: &str) -> Result<&Path> {
        if path == self.name {
            Ok(&self.path)
        } else {
            Err(Error::new(ErrorKind::NotAccessible, path, "there is no such file"))
        }
    }
}

impl Source for SingleFile {
    fn name(&self) -> &str {
        &self.name
    }
    fn limits(&self) -> Limits {
        self.limits
    }
    fn entries(&self) -> &[Entry] {
        &self.entries
    }
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        read_bounded(self.locate(path)?, path, self.limits.file_bytes)
    }
    fn head(&self, path: &str, max: usize) -> Result<Vec<u8>> {
        head_of(self.locate(path)?, path, max)
    }
    fn stream(&self, path: &str, work: &mut dyn FnMut(&mut dyn Read) -> Result<()>) -> Result<()> {
        stream_file(self.locate(path)?, path, self.limits.total_bytes, work)
    }
    fn range(&self, path: &str, start: u64, len: usize) -> Result<Vec<u8>> {
        range_of(self.locate(path)?, path, start, len)
    }
}

fn read_bounded(file: &Path, shown: &str, limit: u64) -> Result<Vec<u8>> {
    let open = std::fs::File::open(file)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, shown, format!("cannot be read: {}", why(&e))))?;
    let mut bytes = Vec::new();
    let got = open
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, shown, format!("cannot be read: {}", why(&e))))?;
    if got as u64 > limit {
        return Err(Error::new(ErrorKind::TooLarge, shown, format!("the file is larger than {limit} bytes")));
    }
    Ok(bytes)
}

fn head_of(file: &Path, shown: &str, max: usize) -> Result<Vec<u8>> {
    let open = std::fs::File::open(file)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, shown, format!("cannot be read: {}", why(&e))))?;
    let mut bytes = Vec::new();
    open.take(max as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, shown, format!("cannot be read: {}", why(&e))))?;
    Ok(bytes)
}

fn opened(file: &Path, shown: &str) -> Result<std::fs::File> {
    std::fs::File::open(file)
        .map_err(|e| Error::new(ErrorKind::NotAccessible, shown, format!("cannot be read: {}", why(&e))))
}

fn stream_file(file: &Path, shown: &str, limit: u64, work: &mut dyn FnMut(&mut dyn Read) -> Result<()>) -> Result<()> {
    let mut bounded = Bounded { inner: opened(file, shown)?, left: limit };
    work(&mut bounded)
}

fn range_of(file: &Path, shown: &str, start: u64, len: usize) -> Result<Vec<u8>> {
    let mut open = opened(file, shown)?;
    let mut bytes = Vec::new();
    open.seek(std::io::SeekFrom::Start(start))
        .and_then(|_| open.take(len as u64).read_to_end(&mut bytes))
        .map_err(|e| Error::new(ErrorKind::NotAccessible, shown, format!("cannot be read: {}", why(&e))))?;
    Ok(bytes)
}

/// Ends with an error instead of silently when the limit is reached.
struct Bounded<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let most = usize::try_from(self.left).unwrap_or(usize::MAX).min(buffer.len());
        let got = self.inner.read(buffer.get_mut(..most).unwrap_or_default())?;
        if most == 0 && !buffer.is_empty() {
            return Err(std::io::Error::other("the file is larger than this program reads"));
        }
        self.left -= got as u64;
        Ok(got)
    }
}

struct ZipSource {
    name: String,
    entries: Vec<Entry>,
    left_out: Vec<LeftOut>,
    index: BTreeMap<String, usize>,
    archive: Mutex<zip::ZipArchive<std::fs::File>>,
    limits: Limits,
}

impl ZipSource {
    fn new(file: std::fs::File, name: String, limits: Limits) -> Result<Self> {
        let mut archive = zip::ZipArchive::new(file).map_err(|e| Error::malformed(&name, why_not_unpacked(&e)))?;
        if archive.len() > limits.entries {
            return Err(Error::new(
                ErrorKind::TooLarge,
                &name,
                format!("the archive holds more than {} files", limits.entries),
            ));
        }
        let mut entries = Vec::new();
        let mut left_out = Vec::new();
        let mut index = BTreeMap::new();
        let mut total = 0u64;
        for i in 0..archive.len() {
            let item = archive.by_index_raw(i).map_err(|e| Error::malformed(&name, why_not_unpacked(&e)))?;
            if item.is_dir() {
                continue;
            }
            let raw_name = item.name().map_or_else(|_| String::new(), |n| n.into_owned());
            if item.is_symlink() {
                left_out.push(LeftOut { path: clean_name(&raw_name).unwrap_or_else(|| name.clone()), why: LINK });
                continue;
            }
            let Some(path) = clean_name(&raw_name) else {
                return Err(Error::new(
                    ErrorKind::Hostile,
                    &name,
                    "the archive contains names that point outside of it and is not opened",
                ));
            };
            if path.split('/').any(|p| p == "__MACOSX" || p == ".DS_Store" || p.starts_with("._")) {
                continue;
            }
            if item.size() > LARGE && item.size() / item.compressed_size().max(1) > MOST_RATIO {
                let message = format!(
                    "the archive contains a file that unpacks to more than {MOST_RATIO} times its size, {} bytes, and is not opened",
                    item.size()
                );
                return Err(Error::new(ErrorKind::Hostile, &name, message));
            }
            total = total.saturating_add(item.size());
            if total > limits.total_bytes {
                return Err(Error::new(
                    ErrorKind::TooLarge,
                    &name,
                    format!("unpacked, the archive would be larger than {} bytes", limits.total_bytes),
                ));
            }
            // Of two entries with the same name only the first counts.
            if let std::collections::btree_map::Entry::Vacant(slot) = index.entry(path.clone()) {
                slot.insert(i);
                entries.push(Entry { path, bytes: item.size() });
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self { name, entries, left_out, index, archive: Mutex::new(archive), limits })
    }

    /// Opens one file of the archive. The archive stays locked until `work` is done.
    fn with<T>(&self, path: &str, work: impl FnOnce(&mut dyn Read) -> Result<T>) -> Result<T> {
        let Some(&i) = self.index.get(path) else {
            return Err(Error::new(ErrorKind::NotAccessible, path, "there is no such file"));
        };
        let mut archive = self.archive.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut item = archive.by_index(i).map_err(|_| Error::malformed(path, "the archive is damaged"))?;
        work(&mut item)
    }

    fn read_up_to(&self, path: &str, limit: u64) -> Result<(Vec<u8>, bool)> {
        // The declared size is not trusted: the actual output is bounded as well.
        let mut bytes = Vec::new();
        self.with(path, |item| {
            item.take(limit + 1).read_to_end(&mut bytes).map_err(|_| Error::malformed(path, "the archive is damaged"))
        })?;
        let over = bytes.len() as u64 > limit;
        bytes.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok((bytes, over))
    }
}

impl Source for ZipSource {
    fn name(&self) -> &str {
        &self.name
    }
    fn limits(&self) -> Limits {
        self.limits
    }
    fn left_out(&self) -> &[LeftOut] {
        &self.left_out
    }
    fn entries(&self) -> &[Entry] {
        &self.entries
    }
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let (bytes, over) = self.read_up_to(path, self.limits.file_bytes)?;
        if over {
            return Err(Error::new(
                ErrorKind::TooLarge,
                path,
                format!("unpacked, the file is larger than {} bytes", self.limits.file_bytes),
            ));
        }
        Ok(bytes)
    }
    fn head(&self, path: &str, max: usize) -> Result<Vec<u8>> {
        Ok(self.read_up_to(path, max as u64)?.0)
    }
    fn stream(&self, path: &str, work: &mut dyn FnMut(&mut dyn Read) -> Result<()>) -> Result<()> {
        self.with(path, |item| work(&mut Bounded { inner: item, left: self.limits.total_bytes }))
    }
    fn range(&self, path: &str, start: u64, len: usize) -> Result<Vec<u8>> {
        // Compressed data can only be read from the beginning.
        self.with(path, |item| {
            let mut bytes = Vec::new();
            std::io::copy(&mut item.take(start), &mut std::io::sink())
                .and_then(|_| item.take(len as u64).read_to_end(&mut bytes))
                .map_err(|_| Error::malformed(path, "the archive is damaged"))?;
            Ok(bytes)
        })
    }
}

/// Relative name with `/`, or `None` if it would leave the root.
fn clean_name(raw: &str) -> Option<String> {
    let unified = raw.replace('\\', "/");
    if unified.starts_with('/') || unified.contains('\0') || unified.split('/').next().is_some_and(|p| p.contains(':'))
    {
        return None;
    }
    let mut parts = Vec::new();
    for part in Path::new(&unified).components() {
        match part {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Files held in memory: the source files stored in a project, and tests.
pub struct MemorySource {
    name: String,
    entries: Vec<Entry>,
    files: BTreeMap<String, Vec<u8>>,
    limits: Limits,
}

impl MemorySource {
    pub fn new(name: impl Into<String>, files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        let files: BTreeMap<_, _> =
            files.into_iter().filter_map(|(path, bytes)| Some((clean_name(&path)?, bytes))).collect();
        let entries = files.iter().map(|(p, b)| Entry { path: p.clone(), bytes: b.len() as u64 }).collect();
        Self { name: name.into(), entries, files, limits: Limits::default() }
    }

    /// The same files with other bounds, for tests with untrusted content.
    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }
}

impl Source for MemorySource {
    fn name(&self) -> &str {
        &self.name
    }
    fn limits(&self) -> Limits {
        self.limits
    }
    fn entries(&self) -> &[Entry] {
        &self.entries
    }
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        self.file(path).cloned()
    }
    fn head(&self, path: &str, max: usize) -> Result<Vec<u8>> {
        self.range(path, 0, max)
    }
    fn stream(&self, path: &str, work: &mut dyn FnMut(&mut dyn Read) -> Result<()>) -> Result<()> {
        work(&mut self.file(path)?.as_slice())
    }
    fn range(&self, path: &str, start: u64, len: usize) -> Result<Vec<u8>> {
        let bytes = self.file(path)?;
        let start = usize::try_from(start).unwrap_or(usize::MAX).min(bytes.len());
        let end = start.saturating_add(len).min(bytes.len());
        Ok(bytes.get(start..end).unwrap_or_default().to_vec())
    }
}

impl MemorySource {
    fn file(&self, path: &str) -> Result<&Vec<u8>> {
        self.files.get(path).ok_or_else(|| Error::new(ErrorKind::NotAccessible, path, "there is no such file"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_that_leave_the_root_are_refused() {
        for bad in ["../x", "a/../../x", "/etc/passwd", "C:\\x", "..\\x", "a\0b"] {
            assert_eq!(clean_name(bad), None, "{bad:?}");
        }
        assert_eq!(clean_name("./10/pdata\\1/1r").as_deref(), Some("10/pdata/1/1r"));
    }

    #[test]
    fn memory_source_lists_and_reads() {
        let source = MemorySource::new("m", [("b/2".to_owned(), vec![1, 2, 3]), ("a".to_owned(), vec![9])]);
        assert_eq!(source.entries().iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["a", "b/2"]);
        assert_eq!(source.head("b/2", 2).unwrap(), [1, 2]);
        assert!(source.read("c").is_err());
        assert_eq!(source.size("b/2"), Some(3));
    }
}
