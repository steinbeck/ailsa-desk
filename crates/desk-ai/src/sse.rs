//! Reading a stream of server-sent events, however the network cuts it.

/// One event: its name (empty if the server gave none) and its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Event {
    pub name: String,
    pub data: String,
}

#[derive(Default)]
pub(crate) struct Reader {
    /// Bytes of a line that is not complete yet.
    line: Vec<u8>,
    /// The last byte was a carriage return; a line feed right after it belongs to it.
    after_return: bool,
    started: bool,
    name: String,
    data: Vec<u8>,
    has_data: bool,
}

impl Reader {
    /// Takes the next bytes and gives the events they complete. An event cut off by the end of the stream never comes.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for &b in bytes {
            let skip = self.after_return && b == b'\n';
            self.after_return = b == b'\r';
            match b {
                _ if skip => {}
                b'\n' | b'\r' => {
                    let line = std::mem::take(&mut self.line);
                    events.extend(self.take(&line));
                }
                _ => self.line.push(b),
            }
        }
        events
    }

    fn take(&mut self, line: &[u8]) -> Option<Event> {
        let line = if self.started { line } else { line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line) };
        self.started = true;
        if line.is_empty() {
            let name = std::mem::take(&mut self.name);
            let data = std::mem::take(&mut self.data);
            return std::mem::take(&mut self.has_data)
                .then(|| Event { name, data: String::from_utf8_lossy(&data).into_owned() });
        }
        let (field, value) = match line.iter().position(|b| *b == b':') {
            // A comment, sent to keep the connection open.
            Some(0) => return None,
            Some(i) => {
                let value = &line[i + 1..];
                (&line[..i], value.strip_prefix(b" ").unwrap_or(value))
            }
            None => (line, &[][..]),
        };
        match field {
            b"event" => self.name = String::from_utf8_lossy(value).into_owned(),
            b"data" => {
                if self.has_data {
                    self.data.push(b'\n');
                }
                self.has_data = true;
                self.data.extend_from_slice(value);
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = "\u{feff}: hello\r\nevent: a\r\ndata: {\"x\":\"ä€😀\"}\r\n\r\n\
                          : OPENROUTER PROCESSING\n\ndata: one\ndata: two\nid: 7\n\ndata\n\nevent: lost\ndata: cut off";

    fn expected() -> Vec<Event> {
        let e = |name: &str, data: &str| Event { name: name.into(), data: data.into() };
        vec![e("a", "{\"x\":\"ä€😀\"}"), e("", "one\ntwo"), e("", "")]
    }

    #[test]
    fn every_way_to_cut_the_stream_gives_the_same_events() {
        let bytes = STREAM.as_bytes();
        for size in 1..=bytes.len() {
            let mut reader = Reader::default();
            let events: Vec<Event> = bytes.chunks(size).flat_map(|c| reader.feed(c)).collect();
            assert_eq!(events, expected(), "pieces of {size}");
        }
    }
}
