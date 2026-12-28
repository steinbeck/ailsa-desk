//! Structure of a JCAMP-DX file: labelled records in blocks, blocks in link blocks.

/// One block from `##TITLE=` to `##END=`. Records of the link blocks around it are not repeated here.
#[derive(Debug, Default)]
pub struct Block<'a> {
    records: Vec<(String, &'a str)>,
}

/// All blocks that are not mere containers, in the order of the file.
///
/// Missing `##END=` records are tolerated: a new title ends the block before it unless that is a link block.
pub fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut done = Vec::new();
    let mut open: Vec<Block> = Vec::new();
    for (label, value) in records(text) {
        match label.as_str() {
            "TITLE" => {
                if open.last().is_some_and(|b| !b.is_link()) {
                    done.extend(open.pop());
                }
                open.push(Block { records: vec![(label, value)] });
            }
            "END" => done.extend(open.pop()),
            _ => match open.last_mut() {
                Some(block) => block.records.push((label, value)),
                // The title is missing; everything else may still be there.
                None => open.push(Block { records: vec![(label, value)] }),
            },
        }
    }
    done.extend(open);
    done.retain(|b| !b.is_link());
    done
}

/// Label and value of each record. The value reaches to the start of the next record and still contains comments.
fn records(text: &str) -> impl Iterator<Item = (String, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            let start = record_start(rest)?;
            let record = rest.get(start + 2..)?;
            let end = record_start(record).unwrap_or(record.len());
            let (body, tail) = record.split_at_checked(end)?;
            rest = tail;
            let line = body.split(['\n', '\r']).next().unwrap_or("");
            if let Some((label, _)) = line.split_once('=') {
                return Some((normalised(label), body.get(label.len() + 1..)?));
            }
        }
    })
}

/// Position of the next `##` at the beginning of a line, possibly after blanks.
fn record_start(text: &str) -> Option<usize> {
    text.match_indices("##").map(|(at, _)| at).find(|&at| {
        let before = text.get(..at).unwrap_or("").trim_end_matches([' ', '\t']);
        before.is_empty() || before.ends_with(['\n', '\r'])
    })
}

/// Labels are compared without blanks, dashes, slashes, underscores and case.
pub fn normalised(label: &str) -> String {
    label.chars().filter(|c| !matches!(c, ' ' | '\t' | '-' | '/' | '_')).map(|c| c.to_ascii_uppercase()).collect()
}

/// Removes a comment from a single line.
pub fn without_comment(line: &str) -> &str {
    line.split("$$").next().unwrap_or(line)
}

impl<'a> Block<'a> {
    fn is_link(&self) -> bool {
        self.first("DATATYPE").is_some_and(|t| normalised(&t) == "LINK")
    }

    pub fn records(&self) -> impl Iterator<Item = (&str, &'a str)> {
        self.records.iter().map(|(label, value)| (label.as_str(), *value))
    }

    /// The value as written, with comments, further lines and all.
    pub fn raw(&self, label: &str) -> Option<&'a str> {
        self.records().find(|(l, _)| *l == label).map(|(_, value)| value)
    }

    /// The first line of the value, without comment and brackets; nothing if it is blank.
    pub fn first(&self, label: &str) -> Option<String> {
        self.nth(label, 0)
    }

    /// The same for the n-th record with this label. Bruker repeats its parameters for each dimension.
    pub fn nth(&self, label: &str, n: usize) -> Option<String> {
        let (_, value) = self.records().filter(|(l, _)| *l == label).nth(n)?;
        let line = value.trim_start_matches([' ', '\t']).split(['\n', '\r']).next().unwrap_or("");
        let line = if line.starts_with('<') { line } else { without_comment(line) }.trim();
        let line = line.strip_prefix('<').map_or(line, |inner| inner.split('>').next().unwrap_or(inner)).trim();
        (!line.is_empty()).then(|| line.to_owned())
    }

    /// All lines of a value, for texts.
    pub fn text(&self, label: &str) -> Option<String> {
        let value = self.raw(label)?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    }

    pub fn number(&self, label: &str) -> Option<f64> {
        self.nth_number(label, 0)
    }

    pub fn nth_number(&self, label: &str, n: usize) -> Option<f64> {
        parse_number(self.nth(label, n)?.split_whitespace().next()?)
    }

    pub fn positive(&self, label: &str) -> Option<f64> {
        self.number(label).filter(|v| *v > 0.0)
    }

    /// The entries of a list separated by commas, as in the header of an `NTUPLES` block.
    pub fn list(&self, label: &str) -> Vec<String> {
        self.first(label).map(|line| split_list(&line)).unwrap_or_default()
    }

    /// Files written with a decimal comma: visible where a single number is expected.
    pub fn has_decimal_comma(&self) -> bool {
        let labels = ["FIRSTX", "LASTX", "DELTAX", "XFACTOR", "YFACTOR", "FIRSTY", "MAXX", "MINX", "MAXY", "MINY"];
        labels.into_iter().filter_map(|label| self.first(label)).any(|value| {
            value.split_once(',').is_some_and(|(whole, part)| {
                let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
                digits(whole.trim_start_matches(['+', '-'])) && digits(part.split(['E', 'e']).next().unwrap_or(""))
            })
        })
    }
}

pub fn split_list(line: &str) -> Vec<String> {
    line.split(',').map(|entry| entry.trim().to_owned()).collect()
}

/// A finite number, with a decimal point or comma.
pub fn parse_number(word: &str) -> Option<f64> {
    let value: f64 = word.parse().or_else(|_| word.replacen(',', ".", 1).parse()).ok()?;
    value.is_finite().then_some(value)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn labels_ignore_blanks_and_case() {
        for label in ["DATA TYPE", "Data-Type", "DATA_TYPE", "datatype", "DATA/TYPE"] {
            assert_eq!(normalised(label), "DATATYPE");
        }
        assert_eq!(normalised("$SW_p"), "$SWP");
    }

    #[test]
    fn nested_links_and_missing_ends() {
        let text = "##TITLE= all\n##DATA TYPE= LINK\n##TITLE= inner\n##DATATYPE=LINK\n##TITLE= a\n##NPOINTS= 3 $$ x\n##END=\n\
                    ##TITLE= b\r\n##XYDATA=(X++(Y..Y))\r\n1 2\r\n##TITLE= c\n##END=\n##END=\n##END=\n";
        let found = blocks(text);
        let titles: Vec<_> = found.iter().map(|b| b.first("TITLE").unwrap()).collect();
        assert_eq!(titles, ["a", "b", "c"]);
        assert_eq!(found[0].number("NPOINTS"), Some(3.0));
        assert_eq!(found[1].raw("XYDATA").unwrap().trim(), "(X++(Y..Y))\r\n1 2");
    }

    #[test]
    fn values_with_comments_brackets_and_commas() {
        let text =
            "##TITLE=x\n##$NUC1= <13C>\n##$NUC1= <1H>\n##FIRSTX= 4000,25\n##FACTOR= 1, 0.5 ,2\n##$NAME= <a $$ b>\n";
        let block = &blocks(text)[0];
        assert_eq!(block.nth("$NUC1", 1).as_deref(), Some("1H"));
        assert_eq!(block.number("FIRSTX"), Some(4000.25));
        assert!(block.has_decimal_comma());
        assert_eq!(block.list("FACTOR"), ["1", "0.5", "2"]);
        assert_eq!(block.first("$NAME").as_deref(), Some("a $$ b"));
        assert_eq!(block.first("OWNER"), None);
    }
}
