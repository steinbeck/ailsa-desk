//! From the text of an SD file to a [`Record`].

use super::structure::{self, note};
use super::{AtomRef, Author, Coupling, ListedSignal, PartnerCoupling, Position, Record, Signal, SignalList};
use crate::classify::{Clues, classify, nucleus};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::ExperimentKind;
use std::collections::{HashMap, HashSet};

/// The lines that belong to one record.
pub(super) struct Raw<'a> {
    lines: Vec<&'a str>,
    /// The line that ends a record is there.
    ended: bool,
    /// A molfile without tags that follows the record: the same structure in space (version 2.0).
    model: Option<Vec<&'a str>>,
}

/// More lines than this in the tags of one record are refused.
const MOST_LINES: usize = 50_000;
/// Longer lines are left out; the longest real ones, InChIs of large molecules, have a few thousand characters.
const LONGEST_LINE: usize = 1 << 16;

/// Shift that stands for "unknown".
pub(super) const UNKNOWN_SHIFT: f64 = 777.777;

/// Splits a text into its records; parts without NMReDATA tags are left out.
pub(super) fn records(text: &str) -> Vec<Raw<'_>> {
    let mut records: Vec<Raw> = Vec::new();
    let mut after_record = false;
    let mut lines = Vec::new();
    for (line, ended) in text.split('\n').map(|line| (line, true)).chain([("$$$$", false)]) {
        if !line.starts_with("$$$$") {
            lines.push(line);
            continue;
        }
        let part = std::mem::take(&mut lines);
        let mut found = false;
        if part.iter().any(|l| l.starts_with('>') && l.contains("<NMREDATA_")) {
            records.push(Raw { lines: part, ended, model: None });
            found = true;
        } else if after_record
            && part.iter().any(|l| l.starts_with("M  END"))
            && let Some(record) = records.last_mut()
        {
            record.model = Some(part);
        }
        after_record = found;
    }
    records
}

pub(super) fn read(path: &str, raw: &Raw) -> Result<Record> {
    let mut record = Record::default();
    let mut remarks = Vec::new();
    let end = raw.lines.iter().position(|l| l.starts_with("M  END") || l.starts_with('>'));
    let end = end.unwrap_or(raw.lines.len());
    let (molfile, rest) = raw.lines.split_at(end);
    record.structure = structure::read(path, molfile, &mut remarks)?;
    if !raw.ended {
        remarks.push("The file ends within the record: lists at its end may be incomplete.".to_owned());
    }
    if rest.len() > MOST_LINES {
        let message = format!("a record with more than {MOST_LINES} lines is not read");
        return Err(Error::new(ErrorKind::TooLarge, path, message));
    }
    if let Some(model) = &raw.model {
        match structure::read(path, model, &mut Vec::new()) {
            Ok(model) if same_atoms(&model, &record.structure) => {
                record.model = Some(model.atoms.iter().map(|a| a.position).collect());
            }
            _ => {
                remarks.push("The second structure in the file does not have the same atoms and is ignored.".to_owned())
            }
        }
    }

    let tags = tags(rest, &mut remarks);
    let mut reader = Reader { record, labels: HashSet::new(), places: HashMap::new(), remarks };
    // Labels have to be known before the lists that use them.
    let (assignments, others): (Vec<_>, Vec<_>) =
        tags.into_iter().partition(|(name, _)| matches!(*name, "NMREDATA_ASSIGNMENT" | "NMREDATA_SIGNALS"));
    for (_, body) in &assignments {
        reader.assignment(body);
    }
    let mut level = None;
    for (name, body) in &others {
        reader.tag(name, body, &mut level);
    }
    let Reader { mut record, mut remarks, .. } = reader;
    if record.version.is_empty() {
        remarks.push("The file does not say which version of the format it follows.".to_owned());
    }
    if level.is_some_and(|level| level & record.level() != record.level()) {
        remarks.push("The file has assignments left open although it states a level without them.".to_owned());
    }
    record.remarks = remarks;
    Ok(record)
}

fn same_atoms(a: &super::Structure, b: &super::Structure) -> bool {
    a.atoms.len() == b.atoms.len() && a.atoms.iter().zip(&b.atoms).all(|(a, b)| a.element == b.element)
}

/// Name and lines of each tag.
fn tags<'a>(lines: &[&'a str], remarks: &mut Vec<String>) -> Vec<(&'a str, Vec<&'a str>)> {
    let header = |line: &'a str| -> Option<&'a str> {
        let (_, name) = line.strip_prefix('>')?.split_once('<')?;
        name.split_once('>').map(|(name, _)| name.trim())
    };
    let mut tags: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut open = false;
    for line in lines {
        if let Some(name) = header(line) {
            tags.push((name, Vec::new()));
            open = true;
        } else if line.trim().is_empty() {
            open = false;
        } else if let Some((_, body)) = tags.last_mut() {
            if open {
                body.push(line);
            } else {
                note(remarks, "Some lines stand outside of any tag and are ignored.");
            }
        }
    }
    tags
}

/// Statements that always begin a line, so that a missing backslash before them does no harm.
const BEGINNINGS: &[&str] = &[
    "Larmor=",
    "Spectrum_Location",
    "Spectrum_Jcamp",
    "Pulseprogram=",
    "CorType=",
    "Sequence=",
    "Decoupled=",
    "Interchangeable",
    "Equivalent",
    "MD5",
];

/// Puts the lines of a tag together as the format demands: since version 1.1 a backslash ends a line, and a line end without
/// one may have been inserted anywhere by some program. Older files have no backslashes. Comments are cut off.
fn logical(body: &[&str]) -> Vec<String> {
    let is_comment = |line: &&&str| line.trim_start().starts_with(';');
    let count = body.iter().filter(|l| !is_comment(l)).count();
    let ended = body.iter().filter(|l| !is_comment(l) && l.trim_end().ends_with('\\')).count();
    let joins = ended * 2 > count;

    let mut lines = Vec::new();
    let mut line = String::new();
    // Inside <"...">, where a backslash is part of a label.
    let mut quoted = false;
    for physical in body {
        if lines.len() > MOST_LINES {
            break;
        }
        if line.is_empty() && is_comment(&physical) {
            continue;
        }
        if BEGINNINGS.iter().any(|b| physical.starts_with(b)) {
            lines.push(std::mem::take(&mut line));
            quoted = false;
        }
        let is_path = physical.split_once('=').is_some_and(|(key, _)| key.trim_end().ends_with("Location"));
        let trimmed = physical.trim_end();
        let ends = trimmed.ends_with('\\');
        let text = trimmed.strip_suffix('\\').unwrap_or(if joins { physical } else { trimmed });
        if is_path {
            line.push_str(text);
        } else {
            let mut rest = text;
            while let Some(c) = rest.chars().next() {
                if rest.starts_with("<\"") {
                    quoted = true;
                } else if rest.starts_with("\">") {
                    quoted = false;
                }
                if c == '\\' && !quoted {
                    lines.push(std::mem::take(&mut line));
                } else {
                    line.push(c);
                }
                rest = rest.get(c.len_utf8()..).unwrap_or("");
            }
        }
        if ends || !joins {
            lines.push(std::mem::take(&mut line));
            quoted = false;
        }
    }
    lines.push(line);
    lines.truncate(MOST_LINES);
    lines.retain(|line| line.len() <= LONGEST_LINE);
    let without_comment = |line: String| {
        let at = positions(&line, ';', false).first().copied();
        at.map_or_else(|| line.trim().to_owned(), |at| line.get(..at).unwrap_or("").trim().to_owned())
    };
    lines.into_iter().map(without_comment).filter(|l| !l.is_empty()).collect()
}

/// Where a character stands outside of `<"...">` and, if asked for, outside of parentheses.
fn positions(text: &str, wanted: char, respect_parentheses: bool) -> Vec<usize> {
    let mut found = Vec::new();
    let (mut depth, mut quoted) = (0usize, false);
    for (i, c) in text.char_indices() {
        let rest = text.get(i..).unwrap_or("");
        if rest.starts_with("<\"") {
            quoted = true;
        } else if rest.starts_with("\">") {
            quoted = false;
        }
        if quoted {
            continue;
        }
        match c {
            _ if c == wanted && depth == 0 => found.push(i),
            '(' if respect_parentheses => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if depth > 0 {
        // A parenthesis is never closed, so it belongs to a label.
        return positions(text, wanted, false);
    }
    found
}

fn split(text: &str, at: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for cut in positions(text, at, true) {
        parts.push(text.get(start..cut).unwrap_or("").trim());
        start = cut + at.len_utf8();
    }
    parts.push(text.get(start..).unwrap_or("").trim());
    parts
}

/// A label without the `<"...">` around it.
fn unquote(label: &str) -> &str {
    let label = label.trim();
    label.strip_prefix("<\"").and_then(|l| l.strip_suffix("\">")).unwrap_or(label)
}

fn number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The number a text begins with: `298.0 K`, `9.30(b)`.
fn leading_number(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    let mut end = 0;
    let mut previous = ' ';
    for c in text.chars() {
        let sign = matches!(c, '+' | '-') && (end == 0 || matches!(previous, 'e' | 'E'));
        let exponent = matches!(c, 'e' | 'E') && previous.is_ascii_digit();
        if !(c.is_ascii_digit() || c == '.' || sign || exponent) {
            break;
        }
        end += 1;
        previous = c;
    }
    let digits = text.get(..end)?;
    Some((number(digits)?, text.get(end..)?.trim()))
}

/// `2.35` or `2.30-2.40`.
fn shift_or_range(text: &str) -> Option<(f64, Option<f64>)> {
    if let Some(value) = number(text) {
        return Some((value, None));
    }
    let (from, rest) = leading_number(text)?;
    let until = rest.strip_prefix('-').or_else(|| rest.strip_prefix('–'))?;
    Some((from, Some(number(until)?)))
}

/// Attributes of signals. A new one may follow without a comma, as in `L=a J=9.32`.
const ATTRIBUTES: &[&str] = &["S", "J", "N", "L", "E", "I", "W", "T1", "T2", "Diff", "Ja", "J1", "J2", "W1", "W2"];

/// `S=dd` as `("S", "dd")`; none if the text is no attribute.
fn attribute(text: &str) -> Option<(&str, &str)> {
    let (key, value) = text.split_once('=')?;
    let key = key.trim();
    let named = key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    named.then(|| (key, value.trim()))
}

/// Cuts a line into its first field and the attributes with all their values.
fn fields(line: &str) -> (&str, Vec<(&str, Vec<&str>)>) {
    let begins = |text: &str| {
        let named = |key: &&str| text.strip_prefix(*key).is_some_and(|rest| rest.trim_start().starts_with('='));
        ATTRIBUTES.iter().any(named)
    };
    let mut pieces: Vec<&str> = Vec::new();
    for part in split(line, ',') {
        let mut start = 0;
        // Attributes separated by a space only.
        for at in positions(part, ' ', true) {
            if begins(part.get(at + 1..).unwrap_or("")) {
                pieces.push(part.get(start..at).unwrap_or("").trim());
                start = at + 1;
            }
        }
        pieces.push(part.get(start..).unwrap_or("").trim());
    }
    let mut pieces = pieces.into_iter();
    let first = pieces.next().unwrap_or("");
    let mut attributes: Vec<(&str, Vec<&str>)> = Vec::new();
    for piece in pieces {
        match attribute(piece) {
            Some((key, value)) => attributes.push((key, vec![value])),
            None => {
                if let Some((_, values)) = attributes.last_mut() {
                    values.push(piece);
                }
            }
        }
    }
    (first, attributes)
}

struct Reader {
    record: Record,
    labels: HashSet<String>,
    /// Where a label with a certain shift stands in the assignment.
    places: HashMap<(String, Option<u64>), usize>,
    remarks: Vec<String>,
}

impl Reader {
    fn note(&mut self, text: &str) {
        note(&mut self.remarks, text);
    }

    fn odd_line(&mut self, tag: &str, line: &str) {
        let line: String = line.chars().take(60).collect();
        // One example per tag is enough.
        let start = format!("Not understood in {tag}: ");
        if !self.remarks.iter().any(|r| r.starts_with(&start)) {
            self.remarks.push(format!("{start}“{line}”"));
        }
    }

    fn tag(&mut self, name: &str, body: &[&str], level: &mut Option<u8>) {
        let Some(short) = name.strip_prefix("NMREDATA_") else {
            return self.record.other.push((name.to_owned(), body.join("\n")));
        };
        // In SMILES the backslash is a bond and in InChI the semicolon separates parts.
        let raw = || {
            let line = body.iter().map(|l| l.trim()).find(|l| !l.is_empty())?;
            Some(line.strip_suffix('\\').unwrap_or(line).trim().to_owned())
        };
        let lines = logical(body);
        let first = lines.first().cloned();
        let Some(first) = first else { return };
        match short {
            "VERSION" => self.record.version = first,
            "LEVEL" => *level = first.parse().ok(),
            "SOLVENT" => self.record.solvent = Some(first),
            "FORMULA" => self.record.formula = Some(first),
            "SMILES" => self.record.smiles = raw(),
            "INCHI" => {
                self.record.inchi =
                    raw().map(|l| l.strip_prefix("InChI=InChI=").map_or(l.clone(), |r| format!("InChI={r}")))
            }
            "TEMPERATURE" => match leading_number(&first) {
                Some((value, "" | "K")) => self.record.temperature_k = Some(value),
                Some((value, "C" | "°C")) => {
                    self.record.temperature_k = Some(value + 273.15);
                    self.note("The temperature is given in °C and was converted to kelvin.");
                }
                _ => self.odd_line(short, &first),
            },
            "PH" => match leading_number(&first) {
                Some((value, _)) => self.record.ph = Some(value),
                None => self.odd_line(short, &first),
            },
            "CONCENTRATION" => match leading_number(&first) {
                Some((value, "" | "mM")) => self.record.concentration_mm = Some(value),
                Some((value, "M")) => self.record.concentration_mm = Some(value * 1000.0),
                _ => self.odd_line(short, &first),
            },
            "ID" => {
                for line in &lines {
                    let (key, value) = line.split_once('=').unwrap_or(("Comment", line));
                    self.record.ids.push((key.trim().to_owned(), value.trim().to_owned()));
                }
            }
            "AUTHOR" => self.authors(&lines),
            "J" => self.couplings(&lines),
            _ if is_spectrum(short) => self.spectrum(short, &lines),
            _ => self.record.other.push((name.to_owned(), body.join("\n"))),
        }
    }

    fn authors(&mut self, lines: &[String]) {
        // The number of the version precedes the author it belongs to.
        let mut version = None;
        for (key, value) in lines.iter().filter_map(|l| l.split_once('=')) {
            let (key, value) = (key.trim().to_owned(), value.trim().to_owned());
            match key.as_str() {
                "Version" => version = Some(value),
                "Author" | "Robot" => {
                    let mut author = Author { name: value, details: Vec::new() };
                    if let Some(version) = version.take() {
                        author.details.push(("Version".to_owned(), version));
                    }
                    self.record.authors.push(author);
                }
                _ => {
                    if let Some(author) = self.record.authors.last_mut() {
                        author.details.push((key, value));
                    }
                }
            }
        }
    }

    fn assignment(&mut self, body: &[&str]) {
        let lines = logical(body);
        for line in &lines {
            if statement(line, "Interchangeable").is_none() && statement(line, "Equivalent").is_none() {
                self.signal(line);
            }
        }
        for line in &lines {
            if let Some(list) = statement(line, "Interchangeable") {
                let set: Vec<Vec<String>> = split(list, ',').into_iter().map(|part| self.group(part)).collect();
                if set.len() > 1 && set.iter().all(|group| !group.is_empty()) {
                    self.record.interchangeable.push(set);
                } else {
                    self.odd_line("ASSIGNMENT", line);
                }
            } else if let Some(list) = statement(line, "Equivalent") {
                let labels: Vec<String> = split(list, ',').into_iter().flat_map(|part| self.group(part)).collect();
                self.record.equivalent.push(labels);
            }
        }
    }

    /// `a` or `(a, CA)`.
    fn group(&mut self, text: &str) -> Vec<String> {
        let whole = unquote(text);
        let labels: Vec<String> = match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            Some(inside) if !self.labels.contains(whole) => {
                split(inside, ',').into_iter().map(|l| unquote(l).to_owned()).collect()
            }
            _ => vec![whole.to_owned()],
        };
        let labels: Vec<String> = labels.into_iter().filter(|l| !l.is_empty()).collect();
        for label in &labels {
            self.check_label(label);
        }
        labels
    }

    fn check_label(&mut self, label: &str) {
        if !self.labels.contains(label) {
            self.note("Some signals carry labels that are missing in the assignment.");
        }
    }

    fn signal(&mut self, line: &str) {
        let parts = split(line, ',');
        let [label, shift, atoms @ ..] = parts.as_slice() else { return self.odd_line("ASSIGNMENT", line) };
        let label = unquote(label).to_owned();
        let shift = match shift_or_range(shift) {
            Some((value, None)) => Some(value).filter(|v| (v - UNKNOWN_SHIFT).abs() > 1e-6),
            Some((from, Some(until))) => {
                self.note("The assignment gives a range instead of a shift; its middle was taken.");
                Some((from + until) / 2.0)
            }
            None => return self.odd_line("ASSIGNMENT", line),
        };
        if label.is_empty() {
            return self.odd_line("ASSIGNMENT", line);
        }
        let mut found = Vec::new();
        let mut known = HashSet::new();
        for text in atoms.iter().filter(|a| !a.is_empty()) {
            match self.atom(text) {
                Some(atom) if known.insert(atom) => found.push(atom),
                Some(_) => {}
                None => self.note("The assignment names atoms the structure does not have; they are left out."),
            }
        }
        if !self.labels.insert(label.clone()) {
            // The same signal in two lines, or two signals with one name.
            self.note("A label occurs more than once in the assignment.");
        }
        let place = self.places.entry((label.clone(), shift.map(f64::to_bits))).or_insert(self.record.assignment.len());
        if let Some(same) = self.record.assignment.get_mut(*place) {
            let known: HashSet<AtomRef> = same.atoms.iter().copied().collect();
            same.atoms.extend(found.into_iter().filter(|a| !known.contains(a)));
        } else {
            self.record.assignment.push(Signal { label, shift, atoms: found });
        }
    }

    fn atom(&mut self, text: &str) -> Option<AtomRef> {
        let digits = text.strip_prefix(['H', 'h']);
        let index = digits.unwrap_or(text).trim().parse::<usize>().ok()?.checked_sub(1)?;
        self.record.structure.atoms.get(index)?;
        // `H12` although atom 12 is itself a hydrogen.
        let counted = digits.is_some() && !self.record.structure.is_hydrogen(index);
        Some(if counted { AtomRef::HydrogensOf(index) } else { AtomRef::Atom(index) })
    }

    fn couplings(&mut self, lines: &[String]) {
        for line in lines {
            if statement(line, "Equivalent").is_some() {
                self.note("The file lists equivalent couplings; this statement is not kept.");
                continue;
            }
            let parts = split(line, ',');
            let read = match parts.as_slice() {
                [a, b, value, rest @ ..] => leading_number(value).map(|(value, _)| (*a, *b, value, rest)),
                _ => None,
            };
            let Some((a, b, value, rest)) = read else {
                self.odd_line("J", line);
                continue;
            };
            let bonds = rest.iter().filter_map(|t| attribute(t)).find(|(key, _)| *key == "nb");
            let (a, b) = (unquote(a).to_owned(), unquote(b).to_owned());
            self.check_label(&a);
            self.check_label(&b);
            let bonds = bonds.and_then(|(_, n)| n.parse().ok());
            self.record.couplings.push(Coupling { a, b, value, bonds });
        }
    }

    fn spectrum(&mut self, tag: &str, lines: &[String]) {
        let name = TagName::parse(tag);
        let mut list = SignalList {
            kind: ExperimentKind::Unknown,
            nuclei: name.nuclei,
            dimensions: name.dimensions,
            mixing: name.mixing,
            larmor_mhz: None,
            location: None,
            pulse_sequence: None,
            properties: Vec::new(),
            signals: Vec::new(),
        };
        // A J-resolved spectrum is described like a 1D spectrum.
        let pairs = list.dimensions >= 2 && list.nuclei.len() >= 2;
        for line in lines {
            let property = line.split_once('=').map(|(key, value)| (key.trim(), value.trim()));
            let property = property.filter(|(key, _)| {
                key.starts_with(|c: char| c.is_ascii_alphabetic()) && !key.contains([',', '/', '(', '<'])
            });
            if let Some((key, value)) = property {
                match key {
                    "Larmor" => list.larmor_mhz = leading_number(value).map(|(v, _)| v).filter(|v| *v > 0.0),
                    "Spectrum_Location" if list.location.is_none() => {
                        list.location = Some(value.to_owned()).filter(|v| !v.is_empty() && v != "none");
                    }
                    "Pulseprogram" | "PulseProgram" => {
                        list.pulse_sequence = Some(value.to_owned()).filter(|v| !v.is_empty());
                    }
                    "CorrType" => list.properties.push(("CorType".to_owned(), value.to_owned())),
                    _ => list.properties.push((key.to_owned(), value.to_owned())),
                }
                continue;
            }
            match self.listed(tag, line, pairs) {
                Some(signal) => list.signals.push(signal),
                None => self.odd_line(tag, line),
            }
        }
        list.kind = kind(&list);
        self.record.spectra.push(list);
    }

    fn listed(&mut self, tag: &str, line: &str, pairs: bool) -> Option<ListedSignal> {
        let (first, attributes) = fields(line);
        let mut signal = ListedSignal::default();
        if pairs {
            let sides = split(first, '/');
            let [a, b] = sides.as_slice() else { return None };
            signal.at = vec![self.position(a)?, self.position(b)?];
        } else {
            let (from, until) = shift_or_range(first)?;
            signal.at = vec![Position { shift: Some(from), until, ..Position::default() }];
        }
        for (key, values) in attributes {
            let one = || values.first().and_then(|v| leading_number(v)).map(|(v, _)| v);
            match key {
                // In cross-peaks S is sometimes the volume.
                "S" if pairs => signal.integral = signal.integral.or(one()),
                "S" => signal.multiplicity = values.first().map(|v| (*v).to_owned()).filter(|v| !v.is_empty()),
                "J" | "J2" => signal.couplings = self.partners(tag, line, &values),
                "J1" => signal.couplings_indirect = self.partners(tag, line, &values),
                "Ja" => signal.active_coupling = one(),
                // One number per label: `L=5', 3', N=1, 1`.
                "N" => {
                    let numbers: Vec<f64> = values.iter().filter_map(|v| number(v)).collect();
                    signal.nuclei = (!numbers.is_empty()).then(|| numbers.iter().sum());
                }
                "E" => signal.integral = one(),
                "I" => signal.intensity = one(),
                "W" | "W2" => signal.width_hz = one(),
                "W1" => signal.width_indirect_hz = one(),
                "T1" => signal.t1_s = one(),
                "T2" => signal.t2_s = one(),
                "Diff" => signal.diffusion = one(),
                "L" => {
                    for value in values.iter().filter(|v| !v.is_empty() && **v != "<>" && **v != "<\"\">") {
                        let group = self.group(value);
                        if let Some(position) = signal.at.first_mut() {
                            position.ambiguous |= group.len() > 1;
                            position.labels.extend(group);
                        }
                    }
                }
                _ => self.note(&format!("The attribute “{}” of some signals is not known and was left out.", cut(key))),
            }
        }
        Some(signal)
    }

    /// One side of a cross-peak: a label, `(a, b)` for one of several, or a shift.
    fn position(&mut self, text: &str) -> Option<Position> {
        let label = unquote(text);
        if label.is_empty() {
            return None;
        }
        if !self.labels.contains(label)
            && let Some((shift, until)) = shift_or_range(label)
        {
            return Some(Position { shift: Some(shift), until, ..Position::default() });
        }
        let labels = self.group(text);
        (!labels.is_empty()).then(|| Position { ambiguous: labels.len() > 1, labels, ..Position::default() })
    }

    /// `9.30(b), 4.80(c)`.
    fn partners(&mut self, tag: &str, line: &str, values: &[&str]) -> Vec<PartnerCoupling> {
        let mut found = Vec::new();
        for text in values.iter().filter(|v| !v.is_empty()) {
            let Some((value, rest)) = leading_number(text) else {
                self.odd_line(tag, line);
                continue;
            };
            // The last parenthesis closes the label, which may have parentheses of its own.
            let with = rest.strip_prefix('(').and_then(|r| r.rfind(')').and_then(|end| r.get(..end)));
            let with = with.map(|l| unquote(l).to_owned()).filter(|l| !l.is_empty());
            if let Some(label) = &with {
                self.check_label(label);
            }
            found.push(PartnerCoupling { value, with });
        }
        found
    }
}

fn cut(text: &str) -> String {
    text.chars().take(20).collect()
}

/// What follows a keyword, with or without an equals sign: `Equivalent=a, b`, `Equivalent a, b`.
fn statement<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.get(keyword.len()..).filter(|_| line.starts_with(keyword))?;
    let value = rest.trim_start();
    match value.strip_prefix('=') {
        Some(value) => Some(value.trim()),
        None => (rest.len() > value.len() && !value.starts_with(',')).then_some(value),
    }
}

/// `1D_13C#2`, `2D_13C_NJ_1H`, `19F_1J_1H`.
fn is_spectrum(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    matches!(bytes, [b'1'..=b'9', b'D', b'_', ..]) || TagName::parse(tag).nuclei.len() > 1
}

struct TagName {
    dimensions: u8,
    nuclei: Vec<String>,
    mixing: Vec<String>,
}

impl TagName {
    fn parse(tag: &str) -> Self {
        let tag = tag.split('#').next().unwrap_or(tag);
        let (dimensions, rest) = match tag.as_bytes() {
            [n @ b'1'..=b'9', b'D', b'_', ..] => (n - b'0', tag.get(3..).unwrap_or("")),
            _ => (1, tag),
        };
        let mut nuclei = Vec::new();
        let mut mixing: Vec<String> = Vec::new();
        for part in split(rest, '_') {
            // 13C13C is the double-quantum dimension of an INADEQUATE spectrum.
            let half = part.split_at_checked(part.len() / 2).filter(|(a, b)| a == b && !a.is_empty());
            // `1J` looks like an isotope as well.
            let isotope = part.starts_with(|c: char| c.is_ascii_digit()) && !part.ends_with('J');
            match nucleus(half.map_or(part, |h| h.0)).filter(|_| isotope) {
                Some(_) if half.is_some() => nuclei.push(part.to_owned()),
                Some(nucleus) if nucleus == part => nuclei.push(nucleus),
                _ => mixing.push(part.to_owned()),
            }
        }
        Self { dimensions, nuclei, mixing }
    }
}

/// The name of the tag decides, then what the file says in words, then the pulse sequence.
fn kind(list: &SignalList) -> ExperimentKind {
    use ExperimentKind::*;
    let direct = list.nuclei.last().map(String::as_str);
    let indirect = list.nuclei.first().filter(|_| list.nuclei.len() > 1).map(String::as_str);
    let clues =
        |sequence| Clues { sequence, description: "", direct, indirect, dimensions: list.dimensions, dept_angle: None };
    let program = classify(&clues(list.pulse_sequence.as_deref().unwrap_or(""))).kind;
    if list.dimensions == 1 {
        let named = list.property("Sequence").map(|s| s.to_ascii_uppercase().replace(['-', ' '], ""));
        return match (indirect, direct, named.as_deref()) {
            (Some(_), ..) => Other1d,
            (_, _, Some("DEPT135")) => Dept135,
            (_, _, Some("DEPT90")) => Dept90,
            (_, _, Some("DEPT45")) => Dept45,
            (_, _, Some("APT" | "ATP")) => Apt,
            (_, Some("13C"), _) if matches!(program, Dept45 | Dept90 | Dept135 | Apt) => program,
            (_, Some("13C"), _) => Carbon,
            (_, Some("1H"), _) => Proton,
            _ => Other1d,
        };
    }
    let same = indirect.is_some() && indirect == direct;
    let mixing: Vec<&str> = list.mixing.iter().map(String::as_str).collect();
    let named = list.property("CorType").map(|s| s.to_ascii_uppercase());
    let stated = match named.as_deref() {
        Some("HSQC") => Hsqc,
        Some("HMQC") => Hmqc,
        Some("HMBC") => Hmbc,
        Some("COSY") => Cosy,
        Some("TOCSY") => Tocsy,
        Some("NOESY") => Noesy,
        Some("ROESY") => Roesy,
        Some("INADEQUATE") => Inadequate,
        Some("HSQC-TOCSY" | "HSQCTOCSY") => HsqcTocsy,
        _ => Unknown,
    };
    let finer =
        |plain, special| if stated == special || (stated == Unknown && program == special) { special } else { plain };
    match mixing.as_slice() {
        ["NJ"] if same => Cosy,
        ["TJ"] if same => Tocsy,
        ["D"] if same => finer(Noesy, Roesy),
        ["D"] => Other2d,
        ["1J"] if indirect == Some("13C13C") => Inadequate,
        ["1J"] if !same => finer(Hsqc, Hmqc),
        ["NJ"] => Hmbc,
        [mixing] if mixing.starts_with("1J(1H_TJ") => HsqcTocsy,
        ["2J" | "3QJ" | "EJ" | "RJ"] | [] => Other2d,
        _ if stated != Unknown => stated,
        _ if program != Unknown => program,
        _ => Other2d,
    }
}
