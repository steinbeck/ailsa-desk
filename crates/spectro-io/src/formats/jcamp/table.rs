//! Data tables: numbers written out (AFFN), packed (PAC), and squeezed with pseudo-digits (SQZ, DIF, DUP).
//!
//! The forms are those of McDonald and Wilks, Appl. Spectrosc. 1988, 42, 151. The handling of the check values follows
//! nmrglue 0.12 (`nmrglue/fileio/jcampdx.py`, Copyright 2010-2015 Jonathan J. Helmus, BSD-3-Clause); written anew.

use super::record::without_comment;

/// Positions of table lines are kept up to this number, enough for every real file.
const MAX_LINES: usize = 1 << 20;

/// Decoded ordinates of `(X++(Y..Y))`, not yet multiplied by a factor.
#[derive(Debug, Default, PartialEq)]
pub struct Table {
    pub values: Vec<f64>,
    pub lines: Vec<Line>,
    /// Check values at line starts, and how many of them differ from the decoded value.
    pub checks: usize,
    pub failed_checks: usize,
    /// Points marked `?`; they are set to zero.
    pub missing: usize,
    /// Characters that have no meaning in any of the forms.
    pub unreadable: usize,
}

/// Start of a table line: its abscissa and the index of the value it belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub x: f64,
    /// Value of the last digit written.
    pub resolution: f64,
    pub index: usize,
}

/// The table holds more values than allowed.
#[derive(Debug, PartialEq, Eq)]
pub struct TooMany;

/// The part of a record after the line that names the form of the table.
fn body(record: &str) -> &str {
    let record = record.trim_start_matches([' ', '\t']);
    record.find(['\n', '\r']).and_then(|end| record.get(end..)).unwrap_or("")
}

fn lines(record: &str) -> impl Iterator<Item = &str> {
    body(record).split(['\n', '\r']).map(|line| without_comment(line).trim()).filter(|line| !line.is_empty())
}

/// Whether pseudo-digits occur. `E` and `e` alone do not count, they also introduce exponents.
fn is_squeezed(record: &str) -> bool {
    let pseudo = |b: u8| matches!(b, b'@' | b'%' | b'A'..=b'D' | b'F'..=b'Z' | b'a'..=b'd' | b'f'..=b's');
    lines(record).any(|line| line.bytes().any(pseudo))
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// The number itself (AFFN, PAC, SQZ).
    Value,
    /// Difference to the number before.
    Difference,
    /// How often the number before occurs altogether.
    Repeat,
}

/// Meaning of a pseudo-digit: form, sign and leading digit.
fn pseudo_digit(byte: u8) -> Option<(Form, bool, u8)> {
    Some(match byte {
        b'@' => (Form::Value, false, 0),
        b'A'..=b'I' => (Form::Value, false, byte - b'A' + 1),
        b'a'..=b'i' => (Form::Value, true, byte - b'a' + 1),
        b'%' => (Form::Difference, false, 0),
        b'J'..=b'R' => (Form::Difference, false, byte - b'J' + 1),
        b'j'..=b'r' => (Form::Difference, true, byte - b'j' + 1),
        b'S'..=b'Z' => (Form::Repeat, false, byte - b'S' + 1),
        b's' => (Form::Repeat, false, 9),
        _ => return None,
    })
}

/// Reads one line from left to right.
struct Cursor<'a> {
    rest: &'a [u8],
    squeezed: bool,
    decimal_comma: bool,
}

enum Token {
    Number { form: Form, value: f64, resolution: f64 },
    Missing,
    Unreadable,
}

impl Cursor<'_> {
    fn next(&mut self) -> Option<Token> {
        loop {
            let (&first, rest) = self.rest.split_first()?;
            if first.is_ascii_whitespace() || first == b';' || (first == b',' && !self.decimal_comma) {
                self.rest = rest;
                continue;
            }
            if first == b'?' {
                self.rest = rest;
                return Some(Token::Missing);
            }
            let mut digits = String::new();
            let mut form = Form::Value;
            if first.is_ascii_digit() || matches!(first, b'.' | b',') {
                // The first character is part of the number.
            } else if matches!(first, b'+' | b'-') {
                digits.push(char::from(first));
                self.rest = rest;
            } else if let Some((meaning, negative, digit)) = pseudo_digit(first).filter(|_| self.squeezed) {
                form = meaning;
                if negative {
                    digits.push('-');
                }
                digits.push(char::from(b'0' + digit));
                self.rest = rest;
            } else {
                self.rest = rest;
                return Some(Token::Unreadable);
            }
            return Some(self.number(form, digits));
        }
    }

    fn number(&mut self, form: Form, mut digits: String) -> Token {
        let mut decimals: Option<i32> = None;
        while let Some((&byte, rest)) = self.rest.split_first() {
            if byte.is_ascii_digit() {
                digits.push(char::from(byte));
                decimals = decimals.map(|d| d.saturating_add(1));
            } else if decimals.is_none() && (byte == b'.' || (byte == b',' && self.decimal_comma)) {
                digits.push('.');
                decimals = Some(0);
            } else {
                break;
            }
            self.rest = rest;
        }
        let mut exponent = 0;
        if let Some((text, used)) = self.exponent() {
            exponent = text.parse::<i32>().unwrap_or(0);
            digits.push('e');
            digits.push_str(&text);
            self.rest = self.rest.get(used..).unwrap_or(&[]);
        }
        match digits.parse::<f64>() {
            Ok(value) if value.is_finite() => {
                let places = decimals.unwrap_or(0).saturating_neg().saturating_add(exponent);
                Token::Number { form, value, resolution: 10f64.powi(places) }
            }
            _ => Token::Unreadable,
        }
    }

    /// An exponent at the current position and its length. Among pseudo-digits, where `E` also means 5, it needs a sign.
    fn exponent(&self) -> Option<(String, usize)> {
        let rest = self.rest.strip_prefix(b"E").or_else(|| self.rest.strip_prefix(b"e"))?;
        let (sign, digits) = match rest.split_first()? {
            (b'-', digits) => ("-", digits),
            (b'+', digits) => ("", digits),
            _ if self.squeezed => return None,
            _ => ("", rest),
        };
        let count = digits.iter().take_while(|b| b.is_ascii_digit()).count();
        if count == 0 || count > 3 {
            return None;
        }
        let number: String = digits.iter().take(count).map(|&b| char::from(b)).collect();
        Some((format!("{sign}{number}"), self.rest.len() - digits.len() + count))
    }
}

/// Decodes a table of the form `(X++(Y..Y))`.
pub fn ordinates(record: &str, limit: usize, decimal_comma: bool) -> Result<Table, TooMany> {
    let table = decode(record, limit, decimal_comma, true)?;
    // Some programs write differences but no check values. Then nearly all "checks" fail.
    if table.checks > 4 && table.failed_checks * 4 > table.checks * 3 {
        let without = decode(record, limit, decimal_comma, false)?;
        return Ok(Table { checks: table.checks, failed_checks: 0, ..without });
    }
    Ok(table)
}

fn decode(record: &str, limit: usize, decimal_comma: bool, with_checks: bool) -> Result<Table, TooMany> {
    let squeezed = is_squeezed(record);
    let mut table = Table::default();
    let mut last = 0.0;
    // The step that a repetition repeats: a difference, or nothing after a plain value.
    let mut difference: Option<f64> = None;
    for line in lines(record) {
        let mut cursor = Cursor { rest: line.as_bytes(), squeezed, decimal_comma };
        let Some(first) = cursor.next() else { continue };
        let expects_check = with_checks && difference.is_some();
        match first {
            Token::Number { form: Form::Value, value: x, resolution } if table.lines.len() < MAX_LINES => {
                let index = table.values.len().saturating_sub(usize::from(expects_check));
                table.lines.push(Line { x, resolution, index });
            }
            Token::Number { form: Form::Value, .. } => {}
            _ => table.unreadable += 1,
        }
        let mut at_start = true;
        while let Some(token) = cursor.next() {
            let is_check = at_start && expects_check;
            at_start = false;
            match token {
                Token::Number { form: Form::Value, value, .. } => {
                    difference = None;
                    if is_check {
                        table.checks += 1;
                        if differs(value, last) {
                            table.failed_checks += 1;
                            // The check value was written on its own, the decoded one is a sum of many.
                            if let Some(slot) = table.values.last_mut() {
                                *slot = value;
                            }
                        }
                    } else {
                        table.values.push(value);
                    }
                    last = value;
                }
                Token::Number { form: Form::Difference, value, .. } => {
                    last += value;
                    difference = Some(value);
                    table.values.push(last);
                }
                Token::Number { form: Form::Repeat, value, .. } => {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let more = (value.max(1.0).min(limit as f64 + 2.0) as usize).saturating_sub(1);
                    if table.values.len().saturating_add(more) > limit {
                        return Err(TooMany);
                    }
                    for _ in 0..more {
                        last += difference.unwrap_or(0.0);
                        table.values.push(last);
                    }
                }
                Token::Missing => {
                    table.missing += 1;
                    difference = None;
                    table.values.push(0.0);
                }
                Token::Unreadable => table.unreadable += 1,
            }
            if table.values.len() > limit {
                return Err(TooMany);
            }
        }
    }
    for value in &mut table.values {
        if !value.is_finite() {
            *value = 0.0;
            table.unreadable += 1;
        }
    }
    Ok(table)
}

/// Whole numbers must agree exactly; sums of decimal fractions only as far as they are represented.
fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-9 * a.abs().max(b.abs()).max(1e-300)
}

/// Decodes a table of points `(XY..XY)`, `(XYW..XYW)`, `(XYA)`: the first two numbers of each group. Also returns the number
/// of lines that could not be divided into groups.
pub fn points(record: &str, limit: usize, decimal_comma: bool) -> Result<(Vec<(f64, f64)>, usize), TooMany> {
    let columns = columns(record);
    let mut points = Vec::new();
    let mut incomplete = 0;
    for line in lines(record) {
        // Assignments and multiplicities are written between angle brackets.
        let line: String = line
            .split('<')
            .enumerate()
            .map(|(i, s)| if i == 0 { s } else { s.split_once('>').map_or("", |(_, r)| r) })
            .collect();
        let line = line.replace(['(', ')'], " ");
        let mut cursor = Cursor { rest: line.as_bytes(), squeezed: false, decimal_comma };
        let mut numbers = Vec::new();
        while let Some(token) = cursor.next() {
            if let Token::Number { value, .. } = token {
                numbers.push(value);
            }
            if numbers.len() > limit {
                return Err(TooMany);
            }
        }
        let groups = numbers.chunks_exact(columns);
        incomplete += usize::from(!groups.remainder().is_empty());
        points.extend(groups.filter_map(|g| Some((*g.first()?, *g.get(1)?))));
        if points.len() > limit {
            return Err(TooMany);
        }
    }
    Ok((points, incomplete))
}

/// Numbers per point: the letters of the first group in `(XYW..XYW)`, without the assignment (`A`) and the multiplicity
/// (`M`), which are texts.
fn columns(record: &str) -> usize {
    let form = record.trim_start().split(['\n', '\r']).next().unwrap_or("");
    let group: String =
        form.chars().skip_while(|c| *c != '(').skip(1).take_while(|c| !matches!(c, '.' | ')')).collect();
    group.chars().filter(|c| c.is_ascii_uppercase() && !matches!(c, 'A' | 'M')).count().max(2)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn values(lines: &str) -> Vec<f64> {
        let table = ordinates(&format!("(X++(Y..Y))\n{lines}"), 1000, false).unwrap();
        assert_eq!((table.failed_checks, table.unreadable), (0, 0), "{lines}");
        table.values
    }

    /// The same numbers in all forms.
    #[test]
    fn all_forms_give_the_same() {
        let expected = [10.0, 10.0, 10.0, 12.0, 14.0, 16.0, 16.0, 13.0, -5.0, -5.0, 0.0];
        for (form, lines) in [
            ("AFFN", "0 10 10 10 12 14 16\n6 16 13 -5 -5 0\n"),
            ("AFFN with exponents", "0 1.0E1 10 1e+01 12 14 16\n6 1.6E+001 13 -0.5E1 -5 0\n"),
            ("PAC", "0+10+10+10+12+14+16\n6+16+13-5-5+0\n"),
            ("SQZ", "0A0A0A0A2A4A6\n6A6A3ee@\n"),
            ("DIF", "0A0%%KKK\n5A6%lj8%N\n10@\n"),
            ("DUP", "0A0%TKU\n5A6%lj8%N\n10@\n"),
        ] {
            assert_eq!(values(lines), expected, "{form}");
        }
    }

    #[test]
    fn a_repetition_counts_the_number_itself() {
        assert_eq!(values("0 5S\n1 7W\n"), [5.0, 7.0, 7.0, 7.0, 7.0, 7.0]);
        assert_eq!(values("0A0JV\n4A4\n"), [10.0, 11.0, 12.0, 13.0, 14.0]);
        assert_eq!(values("0@T0\n"), [0.0; 20]);
    }

    #[test]
    fn e_is_a_digit_or_an_exponent() {
        assert_eq!(values("0E03J\n1E04\n"), [503.0, 504.0]);
        assert_eq!(values("4.0E+03 A1B2\n"), [11.0, 22.0]);
        assert_eq!(values("1.5e3 2.5e-1\n"), [0.25]);
    }

    #[test]
    fn a_broken_check_value_is_counted_and_followed() {
        let table = ordinates("(X++(Y..Y))\n0A0J1\n1B5J\n2B6\n", 100, false).unwrap();
        assert_eq!((table.checks, table.failed_checks), (2, 1));
        assert_eq!(table.values, [10.0, 25.0, 26.0]);
        assert_eq!(table.lines.iter().map(|l| l.index).collect::<Vec<_>>(), [0, 1, 2]);
    }

    #[test]
    fn differences_without_check_values() {
        let lines: String = (0..8).map(|i| format!("{}A{i}J7\n", i * 2)).collect();
        let table = ordinates(&format!("(X++(Y..Y))\n{lines}"), 100, false).unwrap();
        assert_eq!(table.values.len(), 16);
        assert_eq!(table.values[..4], [10.0, 27.0, 11.0, 28.0]);
    }

    #[test]
    fn comments_missing_points_and_rubbish() {
        let table = ordinates("(X++(Y..Y))\n0 1 2 $$ note 7\n$$ only a note\n2 ? 4 #\n", 100, false).unwrap();
        assert_eq!(table.values, [1.0, 2.0, 0.0, 4.0]);
        assert_eq!((table.missing, table.unreadable), (1, 1));
    }

    #[test]
    fn decimal_commas() {
        let table = ordinates("(X++(Y..Y))\n4000,5 0,25 0,5\n", 100, true).unwrap();
        assert_eq!(table.values, [0.25, 0.5]);
        assert_eq!(table.lines[0].x, 4000.5);
    }

    #[test]
    fn the_number_of_values_is_bounded() {
        assert_eq!(ordinates("(X++(Y..Y))\n0A0Z99999999999999999999\n", 1000, false), Err(TooMany));
        assert_eq!(ordinates("(X++(Y..Y))\n0 1 2 3\n", 2, false), Err(TooMany));
    }

    #[test]
    fn points_with_and_without_further_columns() {
        let read = |text: &str| points(text, 100, false).unwrap();
        assert_eq!(read("(XY..XY)\n1.5, 2; 3,4\n5 6 7 8\n"), (vec![(1.5, 2.0), (3.0, 4.0), (5.0, 6.0), (7.0, 8.0)], 0));
        assert_eq!(read("(XYW..XYW)\n1,2,3 4,5,6\n7,8\n"), (vec![(1.0, 2.0), (4.0, 5.0)], 1));
        assert_eq!(
            read("(XYMA)\n(7.26, 100, <S>, <1,2>)\n(3.1, 50, <T>, <4>)\n"),
            (vec![(7.26, 100.0), (3.1, 50.0)], 0)
        );
        assert_eq!(points("(XY..XY)\n1,5 2,25\n", 100, true).unwrap().0, [(1.5, 2.25)]);
    }
}
