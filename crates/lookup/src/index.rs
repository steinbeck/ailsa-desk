//! All shifts of the database in one compact file, so that a search without a formula takes a moment instead of a minute.
//!
//! The file is made once after the download and can be made again at any time. Layout, little endian:
//! magic (8 bytes), number of compounds n (u32), number of shifts m (u64), then the columns row id (u32 × n), shifts per
//! compound (u16 × n) and the shifts (i32 × m). A shift is stored in units of 0.0001 ppm, times 8, plus the number of
//! hydrogens (7: unknown). Dividing by 10000 gives back exactly the number that the database holds. Equal shifts of a
//! compound are stored once, see [`crate::compare::distinct`].

use crate::Problem;
use crate::compare::{Fit, Observed, Pairs, Signal, compare, highest_score, order, same};
use crate::database::{Database, hydrogens};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"ADSHIFT2";
const HEAD: u64 = 8 + 4 + 8;
const UNKNOWN: i32 = 7;
/// Compounds per piece of work.
const PIECE: usize = 16_384;
/// Results that fit exactly as well as the last one wanted are kept as well, up to this number.
const MOST_TIES: usize = 3_000;

fn damaged(what: &str) -> Problem {
    Problem::Index(what.to_owned())
}

fn pack(shift: f64, hydrogens: Option<u8>) -> Option<i32> {
    let units = (shift * 10_000.0).round();
    if !(-2.0e8..2.0e8).contains(&units) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    let units = units as i32;
    Some(units * 8 + hydrogens.map_or(UNKNOWN, i32::from))
}

fn unpack(value: i32) -> Signal {
    let h = value.rem_euclid(8);
    Signal { shift: f64::from(value.div_euclid(8)) / 10_000.0, hydrogens: u8::try_from(h).ok().filter(|h| *h <= 3) }
}

/// Writes the list for a database. `told` hears how many of how many shifts are done, about ten times per second.
pub fn build(
    database: &Database,
    to: &Path,
    cancelled: &dyn Fn() -> bool,
    told: &mut dyn FnMut(u64, u64),
) -> Result<(), Problem> {
    let connection = database.connection();
    let mut compounds: Vec<u32> = Vec::new();
    let mut place: HashMap<i64, u32> = HashMap::new();
    let mut read = connection.prepare("SELECT id FROM compounds ORDER BY id")?;
    let mut rows = read.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        place.insert(id, u32::try_from(compounds.len()).map_err(|_| damaged("too many compounds"))?);
        compounds.push(u32::try_from(id).map_err(|_| damaged("a row number is too large"))?);
    }
    // The first and last row numbers bound the count closely and cost nothing.
    let total: i64 = connection.query_row("SELECT COALESCE(MAX(id) - MIN(id) + 1, 0) FROM shifts", [], |r| r.get(0))?;
    let total = u64::try_from(total).unwrap_or(0);

    // The rows of a compound normally lie together. If they do not, the pieces are put together below.
    let mut runs: Vec<(u32, usize)> = Vec::new();
    let mut values: Vec<i32> = Vec::with_capacity(usize::try_from(total).unwrap_or(0).min(200_000_000));
    let mut read = connection.prepare("SELECT compound_id, shift_ppm, hydrogen_count FROM shifts ORDER BY id")?;
    let mut rows = read.query([])?;
    let mut last = i64::MIN;
    let mut done: u64 = 0;
    while let Some(row) = rows.next()? {
        let compound: i64 = row.get(0)?;
        let Some(value) = pack(row.get(1)?, hydrogens(row.get(2)?)) else {
            return Err(Problem::NotTheDatabase("a shift is out of range".into()));
        };
        if compound != last {
            // Shifts without a compound cannot be shown and are left out.
            let Some(at) = place.get(&compound) else { continue };
            runs.push((*at, values.len()));
            last = compound;
        }
        values.push(value);
        done += 1;
        if done.is_multiple_of(200_000) {
            if cancelled() {
                return Err(Problem::Cancelled);
            }
            told(done.min(total), total);
        }
    }

    let ends = runs.iter().skip(1).map(|r| r.1).chain([values.len()]);
    let mut pieces: Vec<(u32, usize, usize)> =
        runs.iter().zip(ends).map(|((c, start), end)| (*c, *start, end)).collect();
    pieces.sort_by_key(|(compound, start, _)| (*compound, *start));
    let mut lengths = vec![0_usize; compounds.len()];
    let mut stored: Vec<i32> = Vec::with_capacity(values.len());
    let mut last = None;
    let mut begin = 0;
    for (compound, start, end) in &pieces {
        if last != Some(*compound) {
            last = Some(*compound);
            begin = stored.len();
        }
        for value in values.get(*start..*end).unwrap_or_default() {
            if !stored.get(begin..).unwrap_or_default().contains(value) {
                stored.push(*value);
            }
        }
        if let Some(length) = lengths.get_mut(*compound as usize) {
            *length = stored.len() - begin;
        }
    }
    drop(values);

    let part = to.with_extension("part");
    let mut out = BufWriter::with_capacity(1 << 20, File::create(&part)?);
    let written = (|| -> Result<(), Problem> {
        out.write_all(MAGIC)?;
        out.write_all(&u32::try_from(compounds.len()).map_err(|_| damaged("too many compounds"))?.to_le_bytes())?;
        out.write_all(&(stored.len() as u64).to_le_bytes())?;
        for id in &compounds {
            out.write_all(&id.to_le_bytes())?;
        }
        for length in &lengths {
            out.write_all(&u16::try_from(*length).map_err(|_| damaged("too many shifts"))?.to_le_bytes())?;
        }
        for value in &stored {
            out.write_all(&value.to_le_bytes())?;
        }
        out.flush()?;
        out.get_ref().sync_all()?;
        Ok(())
    })();
    drop(out);
    let finished = written.and_then(|()| Ok(std::fs::rename(&part, to)?));
    if finished.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    finished
}

pub struct Best {
    pub compared: u64,
    /// Row numbers of the compounds that fit best, in no particular order.
    pub ids: Vec<i64>,
}

struct Piece {
    first: usize,
    /// Where the shifts of this piece begin, counted in shifts.
    start: u64,
    shifts: usize,
}

/// Compares the signals with every compound and returns the `most` best ones, and those that fit just as well.
pub fn best(
    list: &Path,
    observed: &Observed,
    most: usize,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Best, Problem> {
    let mut file = File::open(list).map_err(|e| Problem::Index(e.to_string()))?;
    let mut head = [0_u8; HEAD as usize];
    file.read_exact(&mut head).map_err(|_| damaged("too short"))?;
    let (magic, rest) = head.split_at(8);
    let (n, m) = rest.split_at(4);
    if magic != MAGIC {
        return Err(damaged("another format"));
    }
    let n = u32::from_le_bytes(n.try_into().unwrap_or_default());
    let m = u64::from_le_bytes(m.try_into().unwrap_or_default());
    let columns = u64::from(n) * 6;
    // Checked before memory is reserved.
    if m.checked_mul(4).and_then(|b| b.checked_add(HEAD + columns)) != Some(file.metadata()?.len()) {
        return Err(damaged("the length is wrong"));
    }
    let n = n as usize;
    let mut bytes = vec![0_u8; n * 6];
    file.read_exact(&mut bytes)?;
    let (ids, lengths) = bytes.split_at(n * 4);
    let number = |column: &[u8], i: usize| -> u16 {
        column.get(i * 2..i * 2 + 2).and_then(|b| b.try_into().ok()).map_or(0, u16::from_le_bytes)
    };
    let id_of =
        |i: usize| -> u32 { ids.get(i * 4..i * 4 + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes) };

    let mut pieces = Vec::new();
    let mut start = 0_u64;
    for first in (0..n).step_by(PIECE) {
        let shifts: usize = (first..(first + PIECE).min(n)).map(|i| usize::from(number(lengths, i))).sum();
        pieces.push(Piece { first, start, shifts });
        start += shifts as u64;
    }
    if start != m {
        return Err(damaged("the numbers of shifts do not add up"));
    }

    let work = |piece: &Piece| -> Result<(u64, Vec<(usize, Fit)>), Problem> {
        if cancelled() {
            return Err(Problem::Cancelled);
        }
        let mut file = File::open(list)?;
        file.seek(SeekFrom::Start(HEAD + columns + piece.start * 4))?;
        let mut bytes = vec![0_u8; piece.shifts * 4];
        file.read_exact(&mut bytes)?;
        let values: Vec<Signal> = bytes.as_chunks::<4>().0.iter().map(|b| unpack(i32::from_le_bytes(*b))).collect();
        let mut rest = values.as_slice();
        let mut pairs = Pairs::default();
        let mut compared = 0;
        let mut fits = Vec::new();
        let mut enough = 0.0;
        for i in piece.first..(piece.first + PIECE).min(n) {
            let (known, tail) = rest.split_at(usize::from(number(lengths, i)).min(rest.len()));
            rest = tail;
            if known.is_empty() {
                continue;
            }
            compared += 1;
            if highest_score(observed, known.len()) < enough {
                continue;
            }
            let fit = compare(observed, known, None, &mut pairs);
            if fit.pairs > 0 {
                fits.push((i, fit));
            }
            if most > 0 && fits.len() >= most * 4 + MOST_TIES {
                fits = leading(fits, most);
                // Rounding must not cost a compound that fits as well as the last one kept.
                enough = fits.get(most - 1).map_or(0.0, |(_, f)| f.score - 1e-9);
            }
        }
        Ok((compared, leading(fits, most)))
    };
    let (compared, fits) = pieces.par_iter().map(work).try_reduce(
        || (0, Vec::new()),
        |(n, mut a), (m, b)| {
            a.extend(b);
            Ok((n + m, leading(a, most)))
        },
    )?;
    Ok(Best { compared, ids: fits.into_iter().map(|(i, _)| i64::from(id_of(i))).collect() })
}

/// The first `most` in order, and those that fit as well as the last of them.
fn leading(mut fits: Vec<(usize, Fit)>, most: usize) -> Vec<(usize, Fit)> {
    if fits.len() <= most || most == 0 {
        fits.truncate(most);
        return fits;
    }
    fits.sort_by(|(i, a), (j, b)| order(a, b).then(i.cmp(j)));
    let ties =
        fits.get(most - 1).map_or(0, |(_, last)| fits.iter().skip(most).take_while(|(_, f)| same(last, f)).count());
    fits.truncate(most + ties.min(MOST_TIES));
    fits
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_shift_is_the_same_number() {
        for text in ["117.15", "-45.8", "292.5", "56.3887", "0", "199.99", "-0.01"] {
            for h in [None, Some(0), Some(3)] {
                let shift: f64 = text.parse().unwrap();
                let back = unpack(pack(shift, h).unwrap());
                assert_eq!(back.shift.to_bits(), (shift + 0.0).to_bits(), "{text}");
                assert_eq!(back.hydrogens, h);
            }
        }
        assert!(pack(f64::NAN, None).is_none());
        assert!(pack(1e9, None).is_none());
    }
}
