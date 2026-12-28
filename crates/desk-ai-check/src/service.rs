//! A service on this computer that answers from a script.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One answer. What it looks like on the wire depends on the interface that was asked.
#[derive(Debug, Clone)]
pub enum Reply {
    Text(&'static str),
    /// Tool calls, all in one answer: name, input as JSON text (which may be broken on purpose).
    Calls(Vec<(&'static str, String)>),
    /// The model declines, after some text or right away.
    Refusal {
        said_before: &'static str,
    },
    /// The answer reached its longest length, in the middle of a tool call.
    TooLong,
    /// An error before anything was generated.
    Error {
        status: u16,
        headers: Vec<(&'static str, String)>,
        body: Value,
    },
    /// Some text, then an error in the middle of the stream, with the status 200 long sent.
    ErrorInStream {
        kind: &'static str,
    },
    /// Some text, then the connection is closed.
    BreaksOff,
    /// Some text, then nothing for this long.
    Silence(Duration),
    /// Text in many pieces with pauses.
    Slow {
        pieces: usize,
        pause: Duration,
    },
    /// The same answer with a stop reason nobody knows.
    OddStop,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Send the stream in pieces of this many bytes.
    pub chop: Option<usize>,
    /// Put events, fields and blocks into the stream that do not exist yet.
    pub odd: bool,
    /// Name of the model in the answers, if not the one that was asked for.
    pub model: Option<&'static str>,
    /// Count only this many tokens of each prompt, like a server with a small context.
    pub context: Option<u64>,
    /// Quote the key in error messages.
    pub quote_key: bool,
    /// Whether the stand-in for a model sees pictures and calls tools when probed.
    pub blind: bool,
    pub clumsy: bool,
}

/// A request as it arrived. The key itself is not kept, only which header had it.
#[derive(Debug, Clone)]
pub struct Seen {
    pub path: String,
    pub key_in: Option<&'static str>,
    pub version: Option<String>,
    pub raw: String,
    pub body: Value,
}

pub struct Service {
    pub address: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    script: Arc<Mutex<VecDeque<Reply>>>,
}

impl Service {
    pub fn start(options: Options, script: impl IntoIterator<Item = Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let script = Arc::new(Mutex::new(script.into_iter().collect::<VecDeque<_>>()));
        let (s, q) = (seen.clone(), script.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (s, q, options) = (s.clone(), q.clone(), options.clone());
                // A client that hangs up in the middle is part of the tests.
                std::thread::spawn(move || drop(serve(stream, &s, &q, &options)));
            }
        });
        Self { address, seen, script }
    }

    pub fn then(&self, reply: Reply) {
        self.script.lock().unwrap().push_back(reply);
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// The requests for an answer of the model.
    pub fn asked(&self) -> Vec<Seen> {
        self.seen()
            .into_iter()
            .filter(|s| s.path.contains("messages") && !s.path.contains("count") || s.path.contains("completions"))
            .collect()
    }

    /// Checks what must hold for every conversation: it is only extended, byte for byte; nothing before it changes; every
    /// tool call has exactly one result.
    pub fn audit(&self) -> Result<(), String> {
        let mut before: Option<(String, String)> = None;
        for seen in self.asked() {
            let (head, messages) = seen.raw.split_once("\"messages\":[").ok_or("a request without messages")?;
            let head = head.split("\"max_").next().unwrap_or(head).to_owned();
            let messages = messages.strip_suffix("]}").ok_or("messages are not the last field")?.to_owned();
            if let Some((old_head, old)) = &before {
                if *old_head != head {
                    return Err(format!("the beginning changed:\n{old_head}\n{head}"));
                }
                if !messages.starts_with(old.as_str()) {
                    return Err(format!("the conversation was changed, not extended:\n{old}\n{messages}"));
                }
            }
            before = Some((head, messages));
            calls_and_results(&seen.body)?;
        }
        Ok(())
    }
}

fn calls_and_results(body: &Value) -> Result<(), String> {
    let messages = body["messages"].as_array().ok_or("no messages")?;
    let mut open: Vec<String> = Vec::new();
    for m in messages {
        let blocks = m["content"].as_array().map_or(&[][..], Vec::as_slice);
        let mut results: Vec<&str> =
            blocks.iter().filter(|b| b["type"] == "tool_result").filter_map(|b| b["tool_use_id"].as_str()).collect();
        results.extend(m["tool_call_id"].as_str());
        for id in results {
            let at = open.iter().position(|o| o == id).ok_or(format!("a result without a call: {id}"))?;
            open.remove(at);
        }
        if m["role"] == "assistant" {
            if !open.is_empty() {
                return Err(format!("calls without a result: {open:?}"));
            }
            let calls = blocks.iter().filter(|b| b["type"] == "tool_use");
            let more = m["tool_calls"].as_array().map_or(&[][..], Vec::as_slice).iter();
            open.extend(calls.chain(more).filter_map(|b| b["id"].as_str()).map(str::to_owned));
        }
    }
    if open.is_empty() { Ok(()) } else { Err(format!("calls without a result at the end: {open:?}")) }
}

fn serve(
    stream: TcpStream,
    seen: &Mutex<Vec<Seen>>,
    script: &Mutex<VecDeque<Reply>>,
    options: &Options,
) -> std::io::Result<()> {
    let mut input = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    input.read_line(&mut first)?;
    let mut words = first.split_whitespace();
    let (method, path) = (words.next().unwrap_or_default().to_owned(), words.next().unwrap_or_default().to_owned());
    let (mut length, mut key, mut key_in, mut version) = (0, String::new(), None, None);
    loop {
        let mut line = String::new();
        input.read_line(&mut line)?;
        let Some((name, value)) = line.trim().split_once(':') else { break };
        let value = value.trim().to_owned();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap_or(0),
            "x-api-key" => (key, key_in) = (value, Some("x-api-key")),
            "authorization" => (key, key_in) = (value.replace("Bearer ", ""), Some("authorization")),
            "anthropic-version" => version = Some(value),
            _ => {}
        }
    }
    let mut raw = vec![0; length];
    input.read_exact(&mut raw)?;
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let body: Value = serde_json::from_str(&raw).unwrap_or_default();
    seen.lock().unwrap().push(Seen { path: path.clone(), key_in, version, raw, body: body.clone() });

    let mut out = Out { stream, chop: options.chop };
    if method != "POST" {
        let models = json!({ "data": [{ "id": "claude-opus-5-6" }, { "id": "local-model" }] });
        return if path.contains("/models") { out.json(200, &[], &models) } else { out.json(404, &[], &json!({})) };
    }
    if path.contains("count_tokens") {
        return out.json(200, &[], &json!({ "input_tokens": 1000 }));
    }
    let openai = path.contains("completions");
    let model = options.model.map_or_else(|| body["model"].as_str().unwrap_or_default().to_owned(), str::to_owned);
    if body["stream"] != true {
        return out.json(200, &[], &if openai { probe(&body, options, &model) } else { whole(&model) });
    }
    let reply = script.lock().unwrap().pop_front().unwrap_or(Reply::Text("Done."));
    if let Reply::Error { status, headers, mut body } = reply {
        if options.quote_key {
            body["error"]["message"] = format!("Incorrect API key provided: {key}").into();
        }
        return out.json(status, &headers, &body);
    }
    let prompt = (body.to_string().len() as u64 / 4).min(options.context.unwrap_or(u64::MAX));
    out.begin_stream()?;
    if openai {
        chat(&mut out, reply, options, &model, prompt)
    } else {
        claude(&mut out, reply, options, &model, prompt)
    }
}

struct Out {
    stream: TcpStream,
    chop: Option<usize>,
}

impl Out {
    fn json(&mut self, status: u16, headers: &[(&str, String)], body: &Value) -> std::io::Result<()> {
        let body = body.to_string();
        write!(
            self.stream,
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n",
            body.len()
        )?;
        for (name, value) in headers {
            write!(self.stream, "{name}: {value}\r\n")?;
        }
        write!(self.stream, "connection: close\r\n\r\n{body}")
    }

    fn begin_stream(&mut self) -> std::io::Result<()> {
        write!(
            self.stream,
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream; charset=utf-8\r\nconnection: close\r\n\r\n"
        )
    }

    fn send(&mut self, text: &str) -> std::io::Result<()> {
        for piece in text.as_bytes().chunks(self.chop.unwrap_or(usize::MAX).max(1)) {
            self.stream.write_all(piece)?;
            self.stream.flush()?;
        }
        Ok(())
    }

    fn event(&mut self, name: &str, mut data: Value) -> std::io::Result<()> {
        data["type"] = name.into();
        self.send(&format!("event: {name}\ndata: {data}\n\n"))
    }

    fn chunk(&mut self, data: &Value) -> std::io::Result<()> {
        self.send(&format!("data: {data}\n\n"))
    }
}

/// An answer in one piece, which Claude Code asks for now and then.
fn whole(model: &str) -> Value {
    json!({
        "id": "msg_whole", "type": "message", "role": "assistant", "model": model, "stop_reason": "end_turn",
        "stop_sequence": null, "content": [{ "type": "text", "text": "Done." }],
        "usage": { "input_tokens": 10, "output_tokens": 2, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0 }
    })
}

fn claude(out: &mut Out, reply: Reply, options: &Options, model: &str, prompt: u64) -> std::io::Result<()> {
    out.event("message_start", json!({ "message": {
        "id": "msg_1", "type": "message", "role": "assistant", "model": model, "content": [], "stop_reason": null,
        "stop_sequence": null,
        "usage": { "input_tokens": 10, "cache_creation_input_tokens": prompt / 2, "cache_read_input_tokens": prompt / 2, "output_tokens": 1 }
    }}))?;
    let mut at = 0;
    if options.odd {
        out.send(": a comment\n\n")?;
        out.event("ping", json!({}))?;
        out.event(
            "content_block_start",
            json!({ "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
        )?;
        out.event(
            "content_block_delta",
            json!({ "index": 0, "delta": { "type": "thinking_delta", "thinking": "Hm, 199 ppm …" } }),
        )?;
        out.event(
            "content_block_delta",
            json!({ "index": 0, "delta": { "type": "signature_delta", "signature": "c2ln" } }),
        )?;
        out.event("content_block_stop", json!({ "index": 0 }))?;
        out.event(
            "content_block_start",
            json!({ "index": 1, "content_block": { "type": "invented_later", "x": [1.50, null], "a": "ä" } }),
        )?;
        out.event("content_block_stop", json!({ "index": 1 }))?;
        out.event("event_invented_later", json!({ "y": 1 }))?;
        at = 2;
    }
    let text = |out: &mut Out, at: u64, pieces: &[String], pause: Duration| -> std::io::Result<()> {
        out.event("content_block_start", json!({ "index": at, "content_block": { "type": "text", "text": "" } }))?;
        for piece in pieces {
            out.event("content_block_delta", json!({ "index": at, "delta": { "type": "text_delta", "text": piece } }))?;
            std::thread::sleep(pause);
        }
        Ok(())
    };
    let words = |t: &str| t.split_inclusive(' ').map(str::to_owned).collect::<Vec<_>>();
    let mut stop = ("end_turn", Value::Null);
    match reply {
        Reply::Text(t) => {
            text(out, at, &words(t), Duration::ZERO)?;
            out.event("content_block_stop", json!({ "index": at }))?;
        }
        Reply::Slow { pieces, pause } => {
            text(out, at, &vec!["word ".to_owned(); pieces], pause)?;
            out.event("content_block_stop", json!({ "index": at }))?;
        }
        Reply::Calls(calls) => {
            for (i, (name, input)) in calls.iter().enumerate() {
                let (index, id) = (at + i as u64, format!("toolu_{prompt}_{i}"));
                out.event("content_block_start", json!({ "index": index, "content_block": { "type": "tool_use", "id": id, "name": name, "input": {} } }))?;
                let middle = (0..=input.len() / 2).rev().find(|m| input.is_char_boundary(*m)).unwrap_or(0);
                for piece in [&input[..middle], &input[middle..]] {
                    out.event(
                        "content_block_delta",
                        json!({ "index": index, "delta": { "type": "input_json_delta", "partial_json": piece } }),
                    )?;
                }
                out.event("content_block_stop", json!({ "index": index }))?;
            }
            stop.0 = "tool_use";
        }
        Reply::Refusal { said_before } => {
            if !said_before.is_empty() {
                text(out, at, &words(said_before), Duration::ZERO)?;
                out.event("content_block_stop", json!({ "index": at }))?;
            }
            stop = (
                "refusal",
                json!({ "type": "refusal", "category": "bio", "explanation": "This request was flagged." }),
            );
        }
        Reply::TooLong => {
            out.event("content_block_start", json!({ "index": at, "content_block": { "type": "tool_use", "id": "toolu_cut", "name": "links_set", "input": {} } }))?;
            out.event(
                "content_block_delta",
                json!({ "index": at, "delta": { "type": "input_json_delta", "partial_json": "{\"id\":" } }),
            )?;
            stop.0 = "max_tokens";
        }
        Reply::ErrorInStream { kind } => {
            text(out, at, &words("Half a"), Duration::ZERO)?;
            return out.event("error", json!({ "error": { "type": kind, "message": "Overloaded" } }));
        }
        Reply::BreaksOff => return text(out, at, &words("Half a"), Duration::ZERO),
        Reply::Silence(long) => {
            text(out, at, &words("Half a"), Duration::ZERO)?;
            std::thread::sleep(long);
            return Ok(());
        }
        Reply::OddStop => stop.0 = "invented_later",
        Reply::Error { .. } => unreachable!("answered before the stream"),
    }
    out.event("message_delta", json!({ "delta": { "stop_reason": stop.0, "stop_sequence": null, "stop_details": stop.1 }, "usage": { "output_tokens": 20 } }))?;
    out.event("message_stop", json!({}))
}

fn chat(out: &mut Out, reply: Reply, options: &Options, model: &str, prompt: u64) -> std::io::Result<()> {
    let chunk = |delta: Value, finish: Value| {
        json!({ "id": "c1", "object": "chat.completion.chunk", "model": model,
                "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
    };
    out.chunk(&chunk(json!({ "role": "assistant", "content": "" }), Value::Null))?;
    if options.odd {
        out.send(": OPENROUTER PROCESSING\n\n")?;
        out.chunk(&chunk(json!({ "reasoning_content": "Hm, 199 ppm …", "invented_later": 1 }), Value::Null))?;
    }
    let mut finish = "stop";
    match reply {
        Reply::Text(t) => {
            for word in t.split_inclusive(' ') {
                out.chunk(&chunk(json!({ "content": word }), Value::Null))?;
            }
        }
        Reply::Slow { pieces, pause } => {
            for _ in 0..pieces {
                out.chunk(&chunk(json!({ "content": "word " }), Value::Null))?;
                std::thread::sleep(pause);
            }
        }
        Reply::Calls(calls) => {
            for (i, (name, input)) in calls.iter().enumerate() {
                let id = format!("call_{prompt}_{i}");
                let middle = (0..=input.len() / 2).rev().find(|m| input.is_char_boundary(*m)).unwrap_or(0);
                out.chunk(&chunk(json!({ "tool_calls": [{ "index": i, "id": id, "type": "function", "function": { "name": name, "arguments": "" } }] }), Value::Null))?;
                for piece in [&input[..middle], &input[middle..]] {
                    out.chunk(&chunk(
                        json!({ "tool_calls": [{ "index": i, "function": { "arguments": piece } }] }),
                        Value::Null,
                    ))?;
                }
            }
            // Several servers say `stop` although there are calls.
            finish = if options.odd { "stop" } else { "tool_calls" };
        }
        Reply::Refusal { said_before } => {
            out.chunk(&chunk(json!({ "content": said_before }), Value::Null))?;
            out.chunk(&chunk(json!({ "refusal": "This request was flagged." }), Value::Null))?;
        }
        Reply::TooLong => finish = "length",
        Reply::ErrorInStream { kind } => {
            out.chunk(&chunk(json!({ "content": "Half a" }), Value::Null))?;
            return out.chunk(&json!({ "error": { "code": 502, "type": kind, "message": "Overloaded" }, "choices": [{ "index": 0, "delta": {}, "finish_reason": "error" }] }));
        }
        Reply::BreaksOff => return out.chunk(&chunk(json!({ "content": "Half a" }), Value::Null)),
        Reply::Silence(long) => {
            out.chunk(&chunk(json!({ "content": "Half a" }), Value::Null))?;
            std::thread::sleep(long);
            return Ok(());
        }
        Reply::OddStop => finish = "invented_later",
        Reply::Error { .. } => unreachable!("answered before the stream"),
    }
    out.chunk(&chunk(json!({}), finish.into()))?;
    out.chunk(&json!({ "id": "c1", "model": model, "choices": [], "usage": { "prompt_tokens": prompt, "completion_tokens": 20 } }))?;
    out.send("data: [DONE]\n\n")
}

/// The answer to the two small requests that find out what a model can do.
fn probe(body: &Value, options: &Options, model: &str) -> Value {
    let message = if body.get("tools").is_some() {
        if options.clumsy {
            json!({ "role": "assistant", "content": "<tool_call>report_word ready</tool_call>" })
        } else {
            json!({ "role": "assistant", "content": null, "tool_calls": [{ "id": "p", "type": "function",
                    "function": { "name": "report_word", "arguments": "{\"word\":\"ready\"}" } }] })
        }
    } else {
        json!({ "role": "assistant", "content": if options.blind { "I cannot see pictures." } else { "Red." } })
    };
    json!({ "id": "c0", "model": model, "choices": [{ "index": 0, "message": message, "finish_reason": "stop" }] })
}
