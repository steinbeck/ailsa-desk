//! Bruker parameter files (`acqus`, `procs`, ...): a JCAMP-DX dialect with one parameter per record.

use crate::bytes::text;
use std::collections::HashMap;

/// The parameters of one file. Values are kept as written; the accessors interpret them.
#[derive(Debug, Clone, Default)]
pub struct Params {
    values: HashMap<String, String>,
}

impl Params {
    /// Never fails: what cannot be understood is not there.
    ///
    /// A record starts with `##NAME=` at the beginning of a line and may continue over several lines, both in arrays and in
    /// strings between `<` and `>`. A later record of the same name replaces an earlier one, as in the vendor's software.
    pub fn parse(bytes: &[u8]) -> Self {
        let content = text(bytes);
        let mut values = HashMap::new();
        let mut open: Option<(String, String)> = None;
        for line in content.split(['\n', '\r']) {
            if let Some((name, value)) = line.strip_prefix("##").and_then(|l| l.split_once('=')) {
                if let Some((name, value)) = open.take() {
                    values.insert(name, value);
                }
                let name = name.trim().trim_start_matches('$').to_owned();
                open = Some((name, value.trim_start().to_owned()));
            } else if let Some((_, value)) = &mut open {
                let in_string = value.starts_with('<') && !value.contains('>');
                if in_string || !line.starts_with("$$") {
                    value.push('\n');
                    value.push_str(line);
                }
            }
        }
        if let Some((name, value)) = open {
            values.insert(name, value);
        }
        Self { values }
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    fn raw(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(|v| v.trim())
    }

    /// The content of `<...>`, or the value itself if it has no brackets; nothing if it is blank.
    pub fn text(&self, name: &str) -> Option<&str> {
        let raw = self.raw(name)?;
        let inner = match raw.strip_prefix('<') {
            Some(rest) => rest.rfind('>').and_then(|end| rest.get(..end)).unwrap_or(rest),
            None => raw.split("$$").next().unwrap_or(raw),
        };
        let inner = inner.trim();
        (!inner.is_empty()).then_some(inner)
    }

    /// A finite number.
    pub fn number(&self, name: &str) -> Option<f64> {
        parse_number(self.raw(name)?.split_whitespace().next()?)
    }

    /// `yes` as TopSpin writes it.
    pub fn is_yes(&self, name: &str) -> bool {
        self.text(name).is_some_and(|value| value.eq_ignore_ascii_case("yes"))
    }

    pub fn positive(&self, name: &str) -> Option<f64> {
        self.number(name).filter(|v| *v > 0.0)
    }

    /// A whole number; also written as `1024.0`.
    pub fn integer(&self, name: &str) -> Option<i64> {
        let value = self.number(name)?;
        #[allow(clippy::cast_possible_truncation)]
        (value.fract() == 0.0 && value.abs() < 9e15).then_some(value as i64)
    }

    /// A size of at least one.
    pub fn size(&self, name: &str) -> Option<usize> {
        self.integer(name).and_then(|v| usize::try_from(v).ok()).filter(|v| *v > 0)
    }

    /// Element of a numeric array `(0..63)` followed by its values.
    pub fn element(&self, name: &str, index: usize) -> Option<f64> {
        array_element(self.raw(name)?, index)
    }
}

/// Element of an array written as `(0..63)` and its values.
pub fn array_element(raw: &str, index: usize) -> Option<f64> {
    let (_, values) = raw.split_once(')')?;
    parse_number(values.split_whitespace().nth(index)?)
}

fn parse_number(word: &str) -> Option<f64> {
    let value: f64 = word.parse().or_else(|_| word.replace(',', ".").parse()).ok()?;
    value.is_finite().then_some(value)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FILE: &[u8] = b"##TITLE= Parameter file, TOPSPIN\t\tVersion 2.0\r\n##JCAMPDX= 5.0\r\n\
$$ 2008-08-13 17:40:37.171 -0300  Administrator@host\r\n##$AMP= (0..5)\r\n100 101 102 \r\n103 104 105\r\n\
##$AUNM= <>\r\n##$TD= 1024\r\n##$SW_h= 4006.41025641026\r\n##$NOTE= <two\r\n$$ lines>\r\n##$NUC1= <13C>\r\n\
##$OFFSET= 8.448633e+010\r\n##$USER= <J\xfcrgen>\r\n##$NC= -2\t$$ comment\r\n##$BAD= nan\r\n##$TD= 2048\r\n##$COMMA= 12,5\r\n##END=\r\n";

    #[test]
    fn records_of_all_kinds() {
        let p = Params::parse(FILE);
        assert_eq!(p.text("TITLE"), Some("Parameter file, TOPSPIN\t\tVersion 2.0"));
        assert_eq!(p.element("AMP", 0), Some(100.0));
        assert_eq!(p.element("AMP", 4), Some(104.0));
        assert_eq!(p.element("AMP", 6), None);
        assert_eq!(p.text("AUNM"), None);
        assert_eq!(p.size("TD"), Some(2048));
        assert_eq!(p.number("SW_h"), Some(4_006.410_256_410_26));
        assert_eq!(p.text("NOTE"), Some("two\n\n$$ lines"));
        assert_eq!(p.text("NUC1"), Some("13C"));
        assert_eq!(p.number("OFFSET"), Some(8.448_633e10));
        assert_eq!(p.text("USER"), Some("Jürgen"));
        assert_eq!(p.integer("NC"), Some(-2));
        assert_eq!(p.size("NC"), None);
        assert_eq!(p.number("BAD"), None);
        assert_eq!(p.number("COMMA"), Some(12.5));
        assert_eq!(p.text("MISSING"), None);
    }

    #[test]
    fn an_unterminated_string_does_not_swallow_the_rest() {
        let p = Params::parse(b"##$A= <never closed\n##$TD= 8\n");
        assert_eq!(p.text("A"), Some("never closed"));
        assert_eq!(p.size("TD"), Some(8));
    }
}
