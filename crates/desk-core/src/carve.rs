//! Finds the rows of a project in the bytes of its file, without the help of SQLite.
//!
//! SQLite gives up when the first page, the schema or a page on the way to a row is damaged. The rows themselves are often
//! still there. This reads every page for itself, as described in the [file format](https://www.sqlite.org/fileformat2.html)
//! (sections 1.6 and 2.1), and tells the rows of a project by their shape. Whoever uses them checks the contents.

/// A row that looks like one of a project.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Step { step: u64, json: String, sum: Option<String> },
    File { sha256: String, bytes: u64, zstd: Vec<u8> },
    Artefact { owner: String, name: String, media: String, zstd: Vec<u8> },
    Line { run: String, line: u64, json: String },
}

/// Page size of the files this app writes, for a file whose first page is damaged.
const USUAL_PAGE: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Null,
    Integer(i64),
    Text(String),
    Blob(Vec<u8>),
}

struct Pages<'a> {
    bytes: &'a [u8],
    size: usize,
}

/// Calls `take` for each row found, page by page.
pub fn rows(bytes: &[u8], mut take: impl FnMut(Row)) {
    let stated = bytes.get(16..18).and_then(|b| b.try_into().ok()).map_or(0, u16::from_be_bytes);
    let size = match usize::from(stated) {
        1 => 65536,
        n if n >= 512 && n.is_power_of_two() && bytes.starts_with(b"SQLite format 3\0") => n,
        _ => USUAL_PAGE,
    };
    let pages = Pages { bytes, size };
    for number in 0..bytes.len().div_ceil(size) {
        for (rowid, record) in pages.records(number) {
            if let Some(row) = recognise(rowid, record) {
                take(row);
            }
        }
    }
}

fn recognise(rowid: Option<i64>, record: Vec<Value>) -> Option<Row> {
    use Value::{Blob, Integer, Null, Text};
    let positive = |n: i64| u64::try_from(n).ok();
    let mut values = record.into_iter();
    let mut next = || values.next();
    Some(match (rowid, next()?, next()?, next()?, next(), next()) {
        (Some(step), Null, Text(_), Text(_), Some(Text(json)), sum) if step > 0 => {
            let sum = if let Some(Text(sum)) = sum { Some(sum) } else { None };
            Row::Step { step: positive(step)?, json, sum }
        }
        (None, Text(sha256), Integer(bytes), Blob(zstd), None, None) if sha256.len() == 64 => {
            Row::File { sha256, bytes: positive(bytes)?, zstd }
        }
        (None, Text(owner), Text(name), Text(media), Some(Blob(zstd)), None) => {
            Row::Artefact { owner, name, media, zstd }
        }
        (None, Text(run), Integer(line), Text(json), None, None) => Row::Line { run, line: positive(line)?, json },
        _ => return None,
    })
}

impl Pages<'_> {
    fn page(&self, number: usize) -> Option<&[u8]> {
        let start = number.checked_mul(self.size)?;
        // The last page of a file cut off may be incomplete.
        self.bytes.get(start..start.saturating_add(self.size).min(self.bytes.len())).filter(|p| !p.is_empty())
    }

    /// The records in the cells of a page of a table (with row number) or of a table without row numbers.
    fn records(&self, number: usize) -> Vec<(Option<i64>, Vec<Value>)> {
        // The first page begins with the header of the file.
        let head = if number == 0 { 100 } else { 0 };
        let Some(page) = self.page(number) else { return Vec::new() };
        let (table, header, before) = match page.get(head) {
            Some(0x0d) => (true, 8, 0),
            Some(0x0a) => (false, 8, 0),
            // Inner pages of an index hold rows as well, each behind the number of a page.
            Some(0x02) => (false, 12, 4),
            _ => return Vec::new(),
        };
        let cells = u16_at(page, head + 3).unwrap_or(0);
        (0..usize::from(cells))
            .filter_map(|n| {
                let mut at = usize::from(u16_at(page, head + header + 2 * n)?) + before;
                let length = usize::try_from(varint(page, &mut at)?).ok()?;
                let rowid = if table { Some(varint(page, &mut at)?) } else { None };
                Some((rowid, record(&self.payload(page, at, length, table)?)?))
            })
            .collect()
    }

    /// Content of a cell, put together from the page and the pages it runs over to.
    fn payload(&self, page: &[u8], at: usize, length: usize, table: bool) -> Option<Vec<u8>> {
        // Nothing can be longer than the file.
        if length > self.bytes.len() {
            return None;
        }
        let most = if table { self.size - 35 } else { (self.size - 12) * 64 / 255 - 23 };
        if length <= most {
            return page.get(at..at.checked_add(length)?).map(<[u8]>::to_vec);
        }
        let (least, room) = ((self.size - 12) * 32 / 255 - 23, self.size - 4);
        let here = least + (length - least) % room;
        let here = if here <= most { here } else { least };
        let mut content = page.get(at..at.checked_add(here)?)?.to_vec();
        let mut next = u32_at(page, at + here)?;
        while content.len() < length {
            let page = self.page(usize::try_from(next).ok()?.checked_sub(1)?)?;
            next = u32_at(page, 0)?;
            let part = page.get(4..4 + (length - content.len()).min(room))?;
            content.extend_from_slice(part);
        }
        Some(content)
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_be_bytes)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes)
}

/// One to nine bytes, seven bits in each but the ninth.
fn varint(bytes: &[u8], at: &mut usize) -> Option<i64> {
    let mut value = 0u64;
    for n in 0..9 {
        let byte = *bytes.get(*at)?;
        *at += 1;
        if n == 8 {
            value = value << 8 | u64::from(byte);
            break;
        }
        value = value << 7 | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            break;
        }
    }
    Some(value.cast_signed())
}

fn record(payload: &[u8]) -> Option<Vec<Value>> {
    let mut at = 0;
    let header = usize::try_from(varint(payload, &mut at)?).ok()?;
    let mut content = header;
    let mut values = Vec::new();
    while at < header {
        let kind = varint(payload, &mut at)?;
        let mut bytes = |length: usize| {
            let found = payload.get(content..content.checked_add(length)?)?;
            content += length;
            Some(found)
        };
        values.push(match kind {
            0 => Value::Null,
            1..=6 => {
                let found = bytes([1, 2, 3, 4, 6, 8][usize::try_from(kind).ok()? - 1])?;
                let start = if found[0] & 0x80 == 0 { 0 } else { -1 };
                Value::Integer(found.iter().fold(start, |value, byte| value << 8 | i64::from(*byte)))
            }
            8 => Value::Integer(0),
            9 => Value::Integer(1),
            n if n >= 12 => {
                let found = bytes(usize::try_from((n - 12) / 2).ok()?)?.to_vec();
                if n % 2 == 0 { Value::Blob(found) } else { Value::Text(String::from_utf8(found).ok()?) }
            }
            // Numbers with a fraction and reserved kinds do not occur in a project.
            _ => return None,
        });
    }
    Some(values)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_variable_length() {
        for (bytes, value) in [(vec![0x7f], 127), (vec![0x81, 0x00], 128), (vec![0xff; 9], -1)] {
            assert_eq!(varint(&bytes, &mut 0), Some(value));
        }
        assert_eq!(varint(&[0x80], &mut 0), None);
    }

    /// SQLite is the judge: in a sound file both find the same, whatever the size of rows and pages.
    #[test]
    fn a_sound_file_gives_the_same_rows_as_sqlite() {
        let folder = tempfile::tempdir().unwrap();
        for (n, page) in [512, 1024, 4096, 65536].into_iter().enumerate() {
            let path = folder.path().join(format!("{n}.db"));
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(&format!(
                "PRAGMA page_size = {page};
                 CREATE TABLE journal (step INTEGER PRIMARY KEY, at TEXT, command TEXT, entry TEXT, sha256 TEXT);
                 CREATE TABLE files (sha256 TEXT PRIMARY KEY, bytes INTEGER, zstd BLOB) WITHOUT ROWID;
                 CREATE TABLE artefacts (owner TEXT, name TEXT, media TEXT, zstd BLOB, PRIMARY KEY (owner, name)) WITHOUT ROWID;
                 CREATE TABLE transcript (run TEXT, line INTEGER, json TEXT, PRIMARY KEY (run, line)) WITHOUT ROWID;
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
                 INSERT INTO journal SELECT i, 'at', 'cmd', 'ü' || hex(randomblob(i * i % 7919)), hex(randomblob(32)) FROM n;
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 60)
                 INSERT INTO files SELECT hex(randomblob(32)), i * 70000 - 70000, randomblob(i * i * 11) FROM n;
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 60)
                 INSERT INTO artefacts SELECT 'r' || i, 'name', 'media', randomblob(i * 300) FROM n;
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 300)
                 INSERT INTO transcript SELECT 'ai' || (i % 3), i - 1, hex(randomblob(i)) FROM n;"
            ))
            .unwrap();
            let mut expected: Vec<Row> = Vec::new();
            let number = |n: i64| u64::try_from(n).unwrap();
            let mut ask = |sql: &str, row: &dyn Fn(&rusqlite::Row) -> Row| {
                let mut found = db.prepare(sql).unwrap();
                expected.extend(found.query_map([], |r| Ok(row(r))).unwrap().map(Result::unwrap));
            };
            ask("SELECT step, entry, sha256 FROM journal", &|r| Row::Step {
                step: number(r.get(0).unwrap()),
                json: r.get(1).unwrap(),
                sum: r.get(2).unwrap(),
            });
            ask("SELECT * FROM files", &|r| Row::File {
                sha256: r.get(0).unwrap(),
                bytes: number(r.get(1).unwrap()),
                zstd: r.get(2).unwrap(),
            });
            ask("SELECT * FROM artefacts", &|r| Row::Artefact {
                owner: r.get(0).unwrap(),
                name: r.get(1).unwrap(),
                media: r.get(2).unwrap(),
                zstd: r.get(3).unwrap(),
            });
            ask("SELECT * FROM transcript", &|r| Row::Line {
                run: r.get(0).unwrap(),
                line: number(r.get(1).unwrap()),
                json: r.get(2).unwrap(),
            });
            drop(db);
            let mut found = Vec::new();
            rows(&std::fs::read(&path).unwrap(), |row| found.push(row));
            let sorted = |mut rows: Vec<Row>| {
                rows.sort_by_key(|r| format!("{r:?}"));
                rows
            };
            assert_eq!(found.len(), 820, "pages of {page}");
            assert!(sorted(found) == sorted(expected), "pages of {page}");
        }
    }

    #[test]
    fn random_bytes_are_no_rows() {
        let noise: Vec<u8> = (0u32..70_000).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let mut found = 0;
        rows(&noise, |_| found += 1);
        rows(&[], |_| found += 1);
        assert_eq!(found, 0);
    }
}
