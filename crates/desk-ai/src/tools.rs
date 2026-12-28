//! What an AI may do: the tools the app offers, and how their results look to every provider.

use desk_core::model::Wish;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Longest text a tool may return. Longer ones are cut with a note, the same for every provider.
pub const MOST_TEXT: usize = 100_000;
/// Longest edge of a picture. Claude Code scales larger ones down, and more than 20 larger ones in one request are
/// refused by the Claude API.
pub const MOST_PIXELS: u32 = 2000;

/// The tools behind an AI run or a client from outside. The app implements this on top of its commands and queries.
///
/// `call` runs on a thread of its own and may take long; it should look at [`Call::is_cancelled`] and must check the
/// input itself, because models do not always keep to the schema.
pub trait Tools: Send + Sync {
    fn list(&self) -> Vec<ToolSpec>;
    fn call(&self, name: &str, input: Value, call: &Call) -> ToolOutput;

    /// Somebody asks for a tool that does not exist. What comes back, if anything, is the answer instead of the usual one.
    fn unknown(&self, _name: &str) -> Option<ToolOutput> {
        None
    }
}

/// A name as a model or client wrote it, fit to be shown and stored.
pub(crate) fn plain_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(100).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    /// The app's own name, such as `links.set`. Providers see it with dots replaced by underscores.
    pub name: String,
    pub description: String,
    /// JSON schema of the input, an object.
    pub input: Value,
    /// JSON schema of [`ToolOutput::data`], if there is one. Shown to clients from outside only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    #[serde(default)]
    pub nature: Nature,
}

/// Hints for clients. The names follow the tool annotations of the Model Context Protocol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nature {
    /// Changes nothing.
    pub read_only: bool,
    /// May overwrite or remove something.
    pub destructive: bool,
    /// Doing it twice is the same as doing it once.
    pub idempotent: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolOutput {
    #[serde(default)]
    pub text: String,
    /// The same content for programs. It has to say the same as `text`: some clients show the model only one of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Png>,
    #[serde(default)]
    pub is_error: bool,
}

impl ToolOutput {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
    pub fn error(text: impl Into<String>) -> Self {
        Self { text: text.into(), is_error: true, ..Self::default() }
    }

    /// Applies the limits that hold for every provider.
    pub(crate) fn within_limits(mut self) -> Self {
        let notes: Vec<String> = self
            .images
            .iter()
            .filter(|i| !i.fits())
            .map(|i| match i.size() {
                Some((w, h)) => format!("[A picture of {w} x {h} pixels was left out; at most {MOST_PIXELS} fit.]"),
                None => "[Something that is not a PNG picture was left out.]".to_owned(),
            })
            .collect();
        self.images.retain(Png::fits);
        if self.text.len() > MOST_TEXT {
            let end = (0..=MOST_TEXT).rev().find(|i| self.text.is_char_boundary(*i)).unwrap_or(0);
            let all = self.text.len();
            self.text.truncate(end);
            self.text.push_str(&format!("\n[Cut after {end} of {all} bytes. Ask for a smaller part.]"));
        }
        for note in notes {
            append(&mut self.text, &note);
        }
        self
    }

    /// The text a model gets: the sentence, and the data unless the sentence already is the data.
    pub(crate) fn full_text(&self) -> String {
        let mut text = self.text.clone();
        if let Some(data) = &self.data {
            let json = data.to_string();
            if json != text {
                append(&mut text, &json);
            }
        }
        text
    }
}

pub(crate) fn append(text: &mut String, more: &str) {
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(more);
}

/// A PNG picture.
#[derive(Clone, PartialEq, Eq)]
pub struct Png(pub Vec<u8>);

impl Png {
    /// Width and height from the header, if this is a PNG at all.
    pub fn size(&self) -> Option<(u32, u32)> {
        let rest = self.0.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
        let head = rest.get(4..16)?.strip_prefix(b"IHDR")?;
        let (w, h) = head.split_first_chunk::<4>()?;
        Some((u32::from_be_bytes(*w), u32::from_be_bytes(*h.first_chunk::<4>()?)))
    }
    pub fn fits(&self) -> bool {
        self.size().is_some_and(|(w, h)| w.max(h) <= MOST_PIXELS && w.min(h) > 0)
    }
    pub fn base64(&self) -> String {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(&self.0)
    }
    pub fn from_base64(text: &str) -> Option<Self> {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(text).ok().map(Self)
    }
}

impl fmt::Debug for Png {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Png({:?}, {} bytes)", self.size(), self.0.len())
    }
}

impl Serialize for Png {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.base64())
    }
}

impl<'de> Deserialize<'de> for Png {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Self::from_base64(&text).ok_or_else(|| serde::de::Error::custom("not base64"))
    }
}

/// Stops one piece of work, or tells whether it was stopped.
#[derive(Debug, Clone, Default)]
pub struct Cancel(pub(crate) CancellationToken);

impl Cancel {
    pub fn cancel(&self) {
        self.0.cancel();
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub done: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

pub(crate) type OnProgress = Arc<dyn Fn(Progress) + Send + Sync>;
type OnWish = Arc<dyn Fn(Wish) -> Option<Verdict> + Send + Sync>;

/// What the user says to a command that needs their agreement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Agreed,
    /// With their remark, if there is one.
    Declined(Option<String>),
}

/// One call of a tool while it runs.
#[derive(Clone)]
pub struct Call {
    /// Name of this call in the transcript.
    pub id: String,
    pub cancel: Cancel,
    pub(crate) on_progress: OnProgress,
    pub(crate) on_wish: OnWish,
}

impl Call {
    /// A call nobody watches, for tests of the tools themselves.
    pub fn alone() -> Self {
        Self {
            id: "alone".into(),
            cancel: Cancel::default(),
            on_progress: Arc::new(|_| {}),
            on_wish: Arc::new(|_| None),
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
    pub fn progress(&self, done: f64, total: Option<f64>, text: impl Into<String>) {
        (self.on_progress)(Progress { done, total, text: text.into() });
    }
    /// Asks the user to agree to a command that changes what a person decided, and waits. None if nobody can be asked
    /// or the run ends before the answer.
    pub fn wish(&self, wish: Wish) -> Option<Verdict> {
        (self.on_wish)(wish)
    }
}

/// Names that every provider accepts: letters, digits, `_` and `-`, at most 64.
pub(crate) fn wire_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(64).collect()
}

/// The tools as a provider sees them: sorted, so that the beginning of every request stays the same and is cached.
#[derive(Debug, Clone, Default)]
pub(crate) struct Catalogue(BTreeMap<String, ToolSpec>);

impl Catalogue {
    /// Two tools with the same name on the wire are a mistake in the app; the second is reported.
    pub fn new(tools: impl IntoIterator<Item = ToolSpec>) -> Result<Self, String> {
        let mut map = BTreeMap::new();
        for tool in tools {
            let name = tool.name.clone();
            if map.insert(wire_name(&name), tool).is_some() {
                return Err(name);
            }
        }
        Ok(Self(map))
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, &ToolSpec)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }
    pub fn names(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
    /// The beginning of every request, as far as the tools make it up.
    pub fn text(&self) -> String {
        self.0.iter().map(|(name, t)| format!("{name}\n{}\n{}\n", t.description, t.input)).collect()
    }
    /// The app's name of a tool.
    pub fn original(&self, wire: &str) -> Option<&str> {
        self.0.get(wire).map(|t| t.name.as_str())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn png(w: u32, h: u32) -> Png {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        Png(b)
    }

    #[test]
    fn large_and_broken_pictures_are_named_not_sent() {
        let out = ToolOutput {
            images: vec![png(2000, 1200), png(2001, 10), Png(b"GIF89a".to_vec())],
            ..ToolOutput::text("View")
        }
        .within_limits();
        assert_eq!(out.images, vec![png(2000, 1200)]);
        assert!(out.text.contains("2001 x 10"), "{}", out.text);
        assert!(out.text.contains("not a PNG"));
    }

    #[test]
    fn long_text_is_cut_at_a_character() {
        let out = ToolOutput::text("ä".repeat(MOST_TEXT)).within_limits();
        assert!(out.text.len() < MOST_TEXT + 100);
        assert!(out.text.contains("Ask for a smaller part"));
    }

    #[test]
    fn data_are_added_to_the_text_once() {
        let data = json!({"n": 2});
        let mut out = ToolOutput { data: Some(data.clone()), ..ToolOutput::text("Two.") };
        assert_eq!(out.full_text(), "Two.\n\n{\"n\":2}");
        out.text = data.to_string();
        assert_eq!(out.full_text(), "{\"n\":2}");
    }

    #[test]
    fn names_on_the_wire_are_sorted_and_unique() {
        let tool = |name: &str| ToolSpec {
            name: name.into(),
            description: String::new(),
            input: json!({"type": "object"}),
            output: None,
            nature: Nature::default(),
        };
        let c = Catalogue::new([tool("links.set"), tool("atoms.set")]).unwrap();
        assert_eq!(c.names(), ["atoms_set", "links_set"]);
        assert_eq!(c.original("links_set"), Some("links.set"));
        assert_eq!(Catalogue::new([tool("a.b"), tool("a_b")]).unwrap_err(), "a_b");
    }
}
