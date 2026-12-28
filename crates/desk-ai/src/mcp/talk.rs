//! What bridge and app say to each other: one JSON object per line.

use crate::tools::{Progress, ToolOutput, ToolSpec};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::io;
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _};

/// Changes when either side can no longer understand the other.
pub(crate) const VERSION: u32 = 1;

/// A program that uses our tools from outside, as it introduces itself. Not a proof of anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Client {
    pub name: String,
    pub version: String,
}

impl Client {
    /// Name and version come from outside and are shown and stored, so they are kept short and plain.
    pub(crate) fn new(name: &str, version: &str) -> Self {
        let plain = |s: &str, most: usize| -> String {
            s.chars().filter(|c| !c.is_control()).take(most).collect::<String>().trim().to_owned()
        };
        let name = plain(name, 60);
        Self { name: if name.is_empty() { "unknown".into() } else { name }, version: plain(version, 30) }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
pub(crate) enum ToApp {
    /// First line of a connection.
    Hello {
        version: u32,
        client: Client,
        pass: Option<String>,
    },
    List {
        id: u64,
    },
    Call {
        id: u64,
        tool: String,
        input: Value,
        name: Option<String>,
    },
    Cancel {
        id: u64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
pub(crate) enum FromApp {
    Welcome { instructions: String },
    Denied { why: String },
    Tools { id: u64, tools: Vec<ToolSpec> },
    Output { id: u64, output: ToolOutput },
    Progress { id: u64, progress: Progress },
}

/// Longest line accepted from the other side: a result with several pictures fits.
const MOST: usize = 64 * 1024 * 1024;

pub(crate) fn line(message: &impl Serialize) -> String {
    // These types always become JSON; an empty line would be skipped by the reader.
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

/// Reads one line; none at the end.
pub(crate) async fn read_line(from: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let piece = from.fill_buf().await?;
        if piece.is_empty() {
            return Ok((!line.is_empty()).then_some(line));
        }
        let end = piece.iter().position(|b| *b == b'\n');
        let used = end.map_or(piece.len(), |e| e + 1);
        line.extend_from_slice(&piece[..end.unwrap_or(piece.len())]);
        from.consume(used);
        if end.is_some() {
            return Ok(Some(line));
        }
        if line.len() > MOST {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
        }
    }
}

/// Reads one message; none at the end or if the other side talks nonsense.
pub(crate) async fn read<T: DeserializeOwned>(from: &mut (impl AsyncBufRead + Unpin)) -> Option<T> {
    let line = read_line(from).await.ok()??;
    serde_json::from_slice(&line).ok()
}
