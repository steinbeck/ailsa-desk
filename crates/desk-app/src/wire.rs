//! Frames between the core and whoever talks to it.
//!
//! A frame is a length (u32, little endian), a kind (u8) and a payload. Kind 0 is a JSON message; kind 1 is a JSON message
//! followed by raw bytes: length of the JSON (u32), JSON, bytes. The JSON is a [`Request`], a [`Response`] or an event.
//! The same frames run over standard input and output (interface) and over the local socket (MCP bridge).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, Read, Write};
use ts_rs::TS;

/// Largest frame accepted from the other side. Requests are small; data flow the other way.
const MOST_IN: u32 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Request {
    #[ts(type = "number")]
    pub id: u64,
    pub method: String,
    #[serde(default)]
    #[ts(type = "unknown")]
    pub params: Value,
}

/// Answer to a request: either a result or a problem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum Response {
    Fine {
        #[ts(type = "number")]
        id: u64,
        #[ts(type = "unknown")]
        result: Value,
    },
    Problem {
        #[ts(type = "number")]
        id: u64,
        error: desk_core::exec::Refusal,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Json(Value),
    Data(Value, Vec<u8>),
}

pub fn write_frame(out: &mut impl Write, frame: &Frame) -> io::Result<()> {
    let too_long = |_| io::Error::new(io::ErrorKind::InvalidData, "frame too long");
    let (json, bytes) = match frame {
        Frame::Json(json) => (serde_json::to_vec(json)?, None),
        Frame::Data(json, bytes) => (serde_json::to_vec(json)?, Some(bytes)),
    };
    match bytes {
        None => {
            out.write_all(&u32::try_from(json.len() + 1).map_err(too_long)?.to_le_bytes())?;
            out.write_all(&[0])?;
            out.write_all(&json)?;
        }
        Some(bytes) => {
            out.write_all(&u32::try_from(json.len() + bytes.len() + 5).map_err(too_long)?.to_le_bytes())?;
            out.write_all(&[1])?;
            out.write_all(&u32::try_from(json.len()).map_err(too_long)?.to_le_bytes())?;
            out.write_all(&json)?;
            out.write_all(bytes)?;
        }
    }
    out.flush()
}

/// Reads one frame; `None` at the end of the stream.
pub fn read_frame(input: &mut impl Read) -> io::Result<Option<Frame>> {
    let bad = |text: &str| io::Error::new(io::ErrorKind::InvalidData, text.to_owned());
    let mut length = [0u8; 4];
    match input.read_exact(&mut length) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let length = u32::from_le_bytes(length);
    if length == 0 || length > MOST_IN {
        return Err(bad("unreasonable frame length"));
    }
    // Memory grows with what arrives, not with what was announced.
    let mut body = Vec::new();
    input.take(length.into()).read_to_end(&mut body)?;
    if body.len() != length as usize {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let (kind, payload) = body.split_first().ok_or_else(|| bad("empty frame"))?;
    match kind {
        0 => Ok(Some(Frame::Json(serde_json::from_slice(payload)?))),
        1 => {
            let (size, rest) = payload.split_first_chunk::<4>().ok_or_else(|| bad("frame cut short"))?;
            let size = u32::from_le_bytes(*size) as usize;
            let (json, bytes) = rest.split_at_checked(size).ok_or_else(|| bad("frame cut short"))?;
            Ok(Some(Frame::Data(serde_json::from_slice(json)?, bytes.to_vec())))
        }
        _ => Err(bad("unknown kind of frame")),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_survive_the_way() {
        let frames = [Frame::Json(json!({"id": 1, "text": "Prüfung"})), Frame::Data(json!({"id": 2}), vec![0, 1, 255])];
        let mut wire = Vec::new();
        for f in &frames {
            write_frame(&mut wire, f).unwrap();
        }
        let mut input = wire.as_slice();
        assert_eq!(read_frame(&mut input).unwrap().as_ref(), Some(&frames[0]));
        assert_eq!(read_frame(&mut input).unwrap().as_ref(), Some(&frames[1]));
        assert!(read_frame(&mut input).unwrap().is_none());
    }

    #[test]
    fn nonsense_is_refused_without_reserving_memory() {
        assert!(read_frame(&mut [255u8; 8].as_slice()).is_err());
        assert!(read_frame(&mut [5u8, 0, 0, 0, 1, 200, 0, 0, 0].as_slice()).is_err());
    }
}
