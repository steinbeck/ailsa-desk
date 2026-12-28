//! A file that arrives in pieces.

use crate::Stop;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What is downloaded. Two downloads are the same if all of this is the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct What {
    /// Name for people and for telling downloads apart.
    pub name: String,
    pub size: u64,
    /// MD5 of the whole file in hexadecimal digits, as repositories publish it.
    pub md5: String,
}

/// The pieces of one file in a folder that holds nothing else.
///
/// Pieces instead of one file, because a finished piece can be deleted while the archive is unpacked: archive and content
/// never have to fit on the disk together.
#[derive(Debug, Clone)]
pub struct Parts {
    folder: PathBuf,
    what: What,
    /// Length of a piece; the last one may be shorter.
    part: u64,
}

#[derive(Serialize, Deserialize)]
struct Label {
    #[serde(flatten)]
    what: What,
    part: u64,
}

const LABEL: &str = "download.json";

impl Parts {
    /// Continues a download in `folder`, or begins one. Pieces of another file are deleted.
    pub fn open(folder: &Path, what: &What, part: u64) -> io::Result<Self> {
        let wanted = Self { folder: folder.to_owned(), what: what.clone(), part: part.max(1) };
        if let Some(there) = Self::found(folder)?
            && there.what == *what
        {
            return Ok(there);
        }
        wanted.clear()?;
        std::fs::create_dir_all(folder)?;
        let label = Label { what: what.clone(), part: wanted.part };
        std::fs::write(folder.join(LABEL), serde_json::to_vec_pretty(&label)?)?;
        Ok(wanted)
    }

    /// The download begun in `folder`, if there is one.
    pub fn found(folder: &Path) -> io::Result<Option<Self>> {
        let text = match std::fs::read(folder.join(LABEL)) {
            Ok(text) => text,
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(None),
            Err(e) => return Err(e),
        };
        // An unreadable label is as good as none; the pieces are deleted by the next `open`.
        let label = serde_json::from_slice::<Label>(&text).ok().filter(|l| l.part > 0);
        Ok(label.map(|l| Self { folder: folder.to_owned(), what: l.what, part: l.part }))
    }

    pub fn what(&self) -> &What {
        &self.what
    }

    pub fn size(&self) -> u64 {
        self.what.size
    }

    pub fn part_length(&self) -> u64 {
        self.part
    }

    fn count(&self) -> u64 {
        self.what.size.div_ceil(self.part)
    }

    fn path(&self, i: u64) -> PathBuf {
        self.folder.join(format!("{i:05}.part"))
    }

    /// Length the piece has when it is complete.
    fn full(&self, i: u64) -> u64 {
        self.part.min(self.what.size.saturating_sub(i * self.part))
    }

    /// Length of what is there of a piece.
    fn length(&self, i: u64) -> u64 {
        std::fs::metadata(self.path(i)).map_or(0, |m| m.len().min(self.full(i)))
    }

    /// Bytes that have arrived.
    pub fn held(&self) -> u64 {
        (0..self.count()).map(|i| self.length(i)).sum()
    }

    pub fn is_complete(&self) -> bool {
        self.held() == self.what.size
    }

    /// The first stretch that is missing, up to the next piece of which something is there.
    pub(crate) fn gap(&self) -> Option<std::ops::Range<u64>> {
        let first = (0..self.count()).find(|i| self.length(*i) < self.full(*i))?;
        let next = (first + 1..self.count()).find(|i| self.length(*i) > 0).unwrap_or(self.count());
        Some(first * self.part + self.length(first)..(next * self.part).min(self.what.size))
    }

    /// Deletes the pieces, the label and, if it is empty then, the folder.
    pub fn clear(&self) -> io::Result<()> {
        let entries = match std::fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "part") || path.file_name().is_some_and(|n| n == LABEL) {
                std::fs::remove_file(path)?;
            }
        }
        // Anything else in the folder is not ours and keeps it alive.
        let _ = std::fs::remove_dir(&self.folder);
        Ok(())
    }

    pub(crate) fn writer(&self, at: u64) -> Writer<'_> {
        Writer { parts: self, at, open: None }
    }

    /// Computes the checksum of everything and compares it. `None` if stopped.
    pub fn verify(&self, stop: &Stop, told: &mut dyn FnMut(u64)) -> io::Result<Option<bool>> {
        if !self.is_complete() {
            return Ok(Some(false));
        }
        let mut reader = self.reader();
        let mut hash = Md5::new();
        let mut buffer = vec![0_u8; 1 << 20];
        let mut done = 0;
        loop {
            if stop.is_stopped() {
                return Ok(None);
            }
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(buffer.get(..n).unwrap_or_default());
            done += n as u64;
            told(done);
        }
        let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Ok(Some(hex.eq_ignore_ascii_case(&self.what.md5)))
    }

    /// Reads the pieces as one file.
    pub fn reader(&self) -> Reader {
        Reader { parts: self.clone(), at: 0, open: None, release: Release::default() }
    }
}

/// Appends to the pieces, starting where the data end.
pub(crate) struct Writer<'a> {
    parts: &'a Parts,
    at: u64,
    open: Option<(u64, File)>,
}

impl Writer<'_> {
    pub fn at(&self) -> u64 {
        self.at
    }

    pub fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let i = self.at / self.parts.part;
            let inside = self.at % self.parts.part;
            if self.open.as_ref().is_none_or(|(there, _)| *there != i) {
                self.finish()?;
                let mut file = OpenOptions::new().create(true).write(true).truncate(false).open(self.parts.path(i))?;
                file.set_len(inside)?;
                file.seek(SeekFrom::Start(inside))?;
                self.open = Some((i, file));
            }
            let room = usize::try_from(self.parts.part - inside).unwrap_or(usize::MAX);
            let (now, later) = bytes.split_at(bytes.len().min(room));
            if let Some((_, file)) = &mut self.open {
                file.write_all(now)?;
            }
            self.at += now.len() as u64;
            bytes = later;
        }
        Ok(())
    }

    /// Makes sure that the data are on the disk.
    pub fn finish(&mut self) -> io::Result<()> {
        if let Some((_, file)) = self.open.take() {
            file.sync_data()?;
        }
        Ok(())
    }
}

/// All pieces as one file.
#[derive(Debug)]
pub struct Reader {
    parts: Parts,
    at: u64,
    open: Option<(u64, File)>,
    release: Release,
}

/// Lets a [`Reader`] that was given away delete what it has read.
#[derive(Debug, Clone, Default)]
pub struct Release(Arc<AtomicBool>);

impl Release {
    /// From now on every piece is deleted once it was read to its end. Reading backwards is no longer possible then.
    pub fn begin(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Reader {
    pub fn release(&self) -> Release {
        self.release.clone()
    }
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.parts.what.size || buffer.is_empty() {
            return Ok(0);
        }
        let i = self.at / self.parts.part;
        if self.open.as_ref().is_none_or(|(there, _)| *there != i) {
            let before = self.open.take();
            if let Some((read, file)) = before
                && self.release.0.load(Ordering::Relaxed)
                && read < i
            {
                // Windows deletes nothing that is open.
                drop(file);
                std::fs::remove_file(self.parts.path(read))?;
            }
            self.open = Some((i, File::open(self.parts.path(i))?));
        }
        let inside = self.at % self.parts.part;
        let left = usize::try_from(self.parts.full(i) - inside).unwrap_or(usize::MAX);
        let wanted = buffer.len().min(left);
        let (Some((_, file)), Some(buffer)) = (&mut self.open, buffer.get_mut(..wanted)) else { return Ok(0) };
        file.seek(SeekFrom::Start(inside))?;
        let n = file.read(buffer)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "a piece of the download is missing"));
        }
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.parts.what.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = to.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "position before the beginning"))?;
        Ok(self.at)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parts(folder: &Path, size: u64) -> Parts {
        let what = What { name: "test".into(), size, md5: String::new() };
        Parts::open(folder, &what, 10).unwrap()
    }

    #[test]
    fn gaps_are_found_and_filled() {
        let folder = tempfile::tempdir().unwrap();
        let p = parts(&folder.path().join("a"), 35);
        assert_eq!(p.gap(), Some(0..35));
        p.writer(0).write(&[1; 13]).unwrap();
        assert_eq!((p.held(), p.gap()), (13, Some(13..35)));
        // A later piece is already there, as after an interrupted unpacking.
        p.writer(30).write(&[4; 5]).unwrap();
        assert_eq!((p.held(), p.gap()), (18, Some(13..30)));
        let mut w = p.writer(13);
        w.write(&[2; 17]).unwrap();
        assert_eq!(w.at(), 30);
        assert_eq!((p.is_complete(), p.gap()), (true, None));
        let mut all = Vec::new();
        p.reader().read_to_end(&mut all).unwrap();
        assert_eq!(all, [vec![1; 13], vec![2; 17], vec![4; 5]].concat());
    }

    #[test]
    fn pieces_go_while_they_are_read() {
        let folder = tempfile::tempdir().unwrap();
        let p = parts(folder.path(), 35);
        p.writer(0).write(&(0..35).collect::<Vec<u8>>()).unwrap();
        let mut r = p.reader();
        r.seek(SeekFrom::End(-3)).unwrap();
        let mut tail = [0; 3];
        r.read_exact(&mut tail).unwrap();
        assert_eq!(tail, [32, 33, 34]);
        r.seek(SeekFrom::Start(5)).unwrap();
        r.release().begin();
        let mut middle = [0; 20];
        r.read_exact(&mut middle).unwrap();
        assert_eq!(middle.to_vec(), (5..25).collect::<Vec<u8>>());
        // The first two pieces were read to their end, the third one is being read.
        assert_eq!((p.length(0), p.length(1), p.length(2)), (0, 0, 10));
        assert_eq!(p.gap(), Some(0..20));
    }

    #[test]
    fn a_download_of_something_else_is_not_continued() {
        let folder = tempfile::tempdir().unwrap();
        let p = parts(folder.path(), 35);
        p.writer(0).write(&[1; 13]).unwrap();
        assert_eq!(parts(folder.path(), 35).held(), 13);
        assert_eq!(Parts::found(folder.path()).unwrap().unwrap().held(), 13);
        std::fs::write(folder.path().join("letter.txt"), "mine").unwrap();
        assert_eq!(parts(folder.path(), 36).held(), 0);
        assert!(folder.path().join("letter.txt").exists());
        std::fs::write(folder.path().join(LABEL), "{").unwrap();
        assert!(Parts::found(folder.path()).unwrap().is_none());
        assert_eq!(parts(folder.path(), 36).held(), 0);
    }

    #[test]
    fn the_checksum_covers_every_byte() {
        let folder = tempfile::tempdir().unwrap();
        // MD5 of "The quick brown fox jumps over the lazy dog", RFC 1321 implementations agree.
        let text = b"The quick brown fox jumps over the lazy dog";
        let what = What { name: "fox".into(), size: text.len() as u64, md5: "9e107d9d372bb6826bd81d3542a419d6".into() };
        let p = Parts::open(folder.path(), &what, 10).unwrap();
        p.writer(0).write(text).unwrap();
        assert_eq!(p.verify(&Stop::default(), &mut |_| {}).unwrap(), Some(true));
        std::fs::write(p.path(2), "own fox jX").unwrap();
        assert_eq!(p.verify(&Stop::default(), &mut |_| {}).unwrap(), Some(false));
        std::fs::remove_file(p.path(2)).unwrap();
        assert_eq!(p.verify(&Stop::default(), &mut |_| {}).unwrap(), Some(false));
        p.clear().unwrap();
        assert!(!folder.path().exists());
    }
}
