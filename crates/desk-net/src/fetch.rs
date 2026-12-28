//! Getting the missing pieces from a server.

use crate::{Parts, Stop, USER_AGENT, is_full};
use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, CONTENT_TYPE, RANGE, RETRY_AFTER};
use reqwest::{Client, Response, StatusCode};
use std::error::Error as _;
use std::io;
use std::time::{Duration, Instant};

/// How long and how often to try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    /// Attempts in a row that bring nothing before giving up.
    pub attempts: u32,
    /// Wait after the first of them; doubles up to 16 times this.
    pub wait: Duration,
    pub connect: Duration,
    /// Longest silence of the server.
    pub silence: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            attempts: 6,
            wait: Duration::from_secs(1),
            connect: Duration::from_secs(20),
            silence: Duration::from_secs(45),
        }
    }
}

/// Why a download ended early. What has arrived stays and is used by the next attempt.
#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    #[error("stopped")]
    Stopped,
    /// No connection, or it broke again and again.
    #[error("no connection: {0}")]
    Offline(String),
    /// The certificate of the server is not trusted by this computer.
    #[error("the connection is not secure: {0}")]
    Certificate(String),
    /// The server refuses or does not have the file.
    #[error("the server answered {0}")]
    Refused(u16),
    /// Something other than the file came back: another length, or a page of the network asking to sign in.
    #[error("the server sent something else: {0}")]
    Other(String),
    #[error("the disk is full")]
    Full,
    #[error("cannot write: {0}")]
    Disk(io::Error),
}

impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Self {
        if is_full(&e) { Self::Full } else { Self::Disk(e) }
    }
}

/// Failed attempts end in one of these.
enum Attempt {
    Again { why: String, after: Option<Duration> },
    End(Trouble),
}

impl<T: Into<Trouble>> From<T> for Attempt {
    fn from(t: T) -> Self {
        Self::End(t.into())
    }
}

/// Downloads what is missing of `parts` and returns when everything is there or nothing more can be done.
///
/// Waits in the calling thread, which must not belong to an asynchronous runtime. `told` hears how many bytes are there,
/// at most ten times per second. Only `https` is accepted, also after a redirection, except from this computer.
pub fn fetch(
    url: &str,
    parts: &Parts,
    patience: Patience,
    stop: &Stop,
    told: &mut dyn FnMut(u64),
) -> Result<(), Trouble> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let client = client(url, patience)?;
    runtime.block_on(async {
        let mut failed = 0;
        while let Some(gap) = parts.gap() {
            let before = parts.held();
            told(before);
            let attempt = tokio::select! {
                biased;
                () = stop.stopped() => return Err(Trouble::Stopped),
                attempt = fill(&client, url, parts, gap, before, told) => attempt,
            };
            let (why, after) = match attempt {
                Ok(()) => ("the server ended early".to_owned(), None),
                Err(Attempt::Again { why, after }) => (why, after),
                Err(Attempt::End(trouble)) => return Err(trouble),
            };
            if parts.held() > before {
                failed = 0;
                continue;
            }
            failed += 1;
            if failed >= patience.attempts {
                return Err(Trouble::Offline(why));
            }
            let wait = after.unwrap_or(patience.wait * 2_u32.pow((failed - 1).min(4)));
            tokio::select! {
                biased;
                () = stop.stopped() => return Err(Trouble::Stopped),
                () = tokio::time::sleep(wait.min(Duration::from_secs(120))) => {}
            }
        }
        told(parts.held());
        Ok(())
    })
}

fn client(url: &str, patience: Patience) -> Result<Client, Trouble> {
    let here = ["http://127.0.0.1:", "http://[::1]:", "http://localhost:"].iter().any(|h| url.starts_with(h));
    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .https_only(!here)
        .redirect(reqwest::redirect::Policy::limited(5))
        // One long stream gains nothing from HTTP/2.
        .http1_only()
        .connect_timeout(patience.connect)
        .read_timeout(patience.silence);
    if here {
        builder = builder.no_proxy();
    }
    // Fails on a system without any certificates, such as a bare container.
    builder.build().map_err(|e| Trouble::Certificate(chain(&e)))
}

/// One request for one stretch. Fine also if the server closed before everything was sent.
async fn fill(
    client: &Client,
    url: &str,
    parts: &Parts,
    gap: std::ops::Range<u64>,
    held: u64,
    told: &mut dyn FnMut(u64),
) -> Result<(), Attempt> {
    let answer = client
        .get(url)
        .header(RANGE, format!("bytes={}-{}", gap.start, gap.end - 1))
        // The numbers of bytes count what the checksum was computed of.
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(sort)?;
    // Bytes to pass over because the server begins at the beginning.
    let mut skip = check(&answer, parts, &gap)?;
    let mut answer = answer;
    let mut writer = parts.writer(gap.start);
    let mut last = Instant::now();
    let ended = loop {
        let chunk = match answer.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break Ok(()),
            Err(e) => break Err(sort(e)),
        };
        let passed = usize::try_from(skip).unwrap_or(usize::MAX).min(chunk.len());
        skip -= passed as u64;
        let room = usize::try_from(gap.end - writer.at()).unwrap_or(usize::MAX);
        let new = chunk.get(passed..).unwrap_or_default();
        writer.write(new.get(..new.len().min(room)).unwrap_or_default())?;
        if last.elapsed() > Duration::from_millis(100) {
            last = Instant::now();
            told(held + (writer.at() - gap.start));
        }
        if writer.at() >= gap.end {
            break Ok(());
        }
    };
    writer.finish()?;
    ended
}

/// Whether the answer is the stretch that was asked for; how many bytes come before it.
fn check(answer: &Response, parts: &Parts, gap: &std::ops::Range<u64>) -> Result<u64, Attempt> {
    let status = answer.status();
    let header = |name| answer.headers().get(name).and_then(|v| v.to_str().ok());
    let other = |what: String| Attempt::End(Trouble::Other(what));
    if status == StatusCode::REQUEST_TIMEOUT || status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        let after = header(RETRY_AFTER).and_then(|s| s.trim().parse().ok()).map(Duration::from_secs);
        return Err(Attempt::Again { why: format!("the server answered {}", status.as_u16()), after });
    }
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        return Err(other("the file there is shorter".into()));
    }
    if !status.is_success() {
        return Err(Attempt::End(Trouble::Refused(status.as_u16())));
    }
    if header(CONTENT_TYPE).is_some_and(|t| t.starts_with("text/html")) {
        return Err(other("a web page".into()));
    }
    if status == StatusCode::PARTIAL_CONTENT {
        let range = header(CONTENT_RANGE).and_then(content_range);
        return match range {
            Some((start, total)) if start == gap.start && total.is_none_or(|t| t == parts.size()) => Ok(0),
            Some((_, Some(total))) if total != parts.size() => {
                Err(other(format!("{total} bytes instead of {}", parts.size())))
            }
            _ => Err(other("another part of the file".into())),
        };
    }
    // The server ignores ranges and sends the whole file.
    match answer.content_length() {
        Some(length) if length != parts.size() => Err(other(format!("{length} bytes instead of {}", parts.size()))),
        _ if status == StatusCode::OK => Ok(gap.start),
        // 202 without content: the file is being made ready.
        _ => Err(Attempt::Again { why: format!("the server answered {}", status.as_u16()), after: None }),
    }
}

/// `bytes 100-199/1000`: first byte and, if known, the length of the whole.
fn content_range(text: &str) -> Option<(u64, Option<u64>)> {
    let (range, total) = text.trim().strip_prefix("bytes ")?.split_once('/')?;
    Some((range.split_once('-')?.0.trim().parse().ok()?, total.trim().parse().ok()))
}

fn sort(e: reqwest::Error) -> Attempt {
    // Addresses may carry signatures and are of no use to the reader.
    let e = e.without_url();
    let why = chain(&e);
    if why.contains("certificate") {
        Attempt::End(Trouble::Certificate(why))
    } else if e.is_builder() || e.is_redirect() {
        Attempt::End(Trouble::Other(why))
    } else {
        Attempt::Again { why, after: None }
    }
}

/// The error with everything that caused it.
fn chain(e: &reqwest::Error) -> String {
    let mut text = e.to_string();
    let mut next = e.source();
    while let Some(cause) = next {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text = format!("{text}: {cause_text}");
        }
        next = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_read() {
        assert_eq!(content_range("bytes 100-199/1000"), Some((100, Some(1000))));
        assert_eq!(content_range("bytes 0-0/*"), Some((0, None)));
        assert_eq!(content_range("items 0-0/1"), None);
        assert_eq!(content_range("bytes */1000"), None);
    }
}
