//! What the network providers share: the connection, the reading of a stream, and when to try again.

use crate::link::Link;
use crate::secret::Secret;
use crate::sse;
use crate::stop::StopCause;
use desk_core::text;
use desk_core::text::Text;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

/// How long and how often to try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    /// Attempts for one request, the first included.
    pub attempts: u32,
    /// Wait before the second attempt; it doubles from there, up to 16 times this.
    pub wait: Duration,
    /// Longest silence in the middle of an answer. A computer of one's own may need long before it says anything.
    pub silence: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self { attempts: 4, wait: Duration::from_millis(500), silence: Duration::from_secs(300) }
    }
}

/// Why an attempt failed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Trouble {
    /// Trying again may help.
    Again(Again),
    Stop(StopCause),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Again {
    /// The service asked to wait this long.
    pub after: Option<Duration>,
    /// What it was, for the end if it stays.
    pub cause: StopCause,
    pub why: Text,
}

impl From<StopCause> for Trouble {
    fn from(cause: StopCause) -> Self {
        Self::Stop(cause)
    }
}

/// An answer of the service that is not the stream that was asked for.
#[derive(Debug)]
pub(crate) struct Complaint {
    pub status: u16,
    /// The service's own opinion on whether to try again.
    pub should_retry: Option<bool>,
    pub retry_after: Option<Duration>,
    /// The body if it was JSON, else its beginning as a JSON string.
    pub body: Value,
}

impl Complaint {
    /// `error.message`, wherever the service put it.
    pub fn message(&self) -> &str {
        let error = self.body.get("error");
        error
            .and_then(|e| e.get("message"))
            .or(error)
            .or_else(|| self.body.get("message"))
            .or(Some(&self.body))
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
}

pub(crate) struct Http {
    client: reqwest::Client,
    base: String,
    pub patience: Patience,
}

/// The computer itself, for which no proxy and no key are needed.
pub fn is_loopback(base: &str) -> bool {
    let host = host_of(base);
    host == "localhost" || host == "[::1]" || host.starts_with("127.")
}

/// Host of an address, with the port if one is named: `localhost:11434`.
pub fn address_of(base: &str) -> String {
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    authority.rsplit_once('@').map_or(authority, |(_, h)| h).to_ascii_lowercase()
}

pub(crate) fn host_of(base: &str) -> String {
    let host = address_of(base);
    if host.starts_with('[') {
        return host.split_inclusive(']').next().unwrap_or(&host).to_owned();
    }
    host.split(':').next().unwrap_or(&host).to_owned()
}

impl Http {
    /// `headers` may contain keys; they are marked so that nothing prints them.
    pub fn new(
        base: &str,
        headers: &[(&str, &str)],
        key: Option<(&str, Secret)>,
        patience: Patience,
    ) -> Result<Self, StopCause> {
        let bad = |what: &str| StopCause::Unexpected(format!("the settings of the connection contain {what}"));
        let base = base.trim().trim_end_matches('/').to_owned();
        if !base.starts_with("https://") && !base.starts_with("http://") {
            return Err(bad("an address that does not begin with https:// or http://"));
        }
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            let name = HeaderName::try_from(*name).map_err(|_| bad("an unusable header"))?;
            map.insert(name, HeaderValue::try_from(*value).map_err(|_| bad("an unusable header"))?);
        }
        if let Some((name, key)) = key {
            let text =
                if name == "authorization" { format!("Bearer {}", key.expose()) } else { key.expose().to_owned() };
            let mut value = HeaderValue::try_from(text)
                .map_err(|_| StopCause::NotSignedIn { detail: "the key contains characters no key has".into() })?;
            value.set_sensitive(true);
            map.insert(HeaderName::try_from(name).map_err(|_| bad("an unusable header"))?, value);
        }
        let mut builder = reqwest::Client::builder()
            .default_headers(map)
            .user_agent(concat!("Ailsa-Desk/", env!("CARGO_PKG_VERSION")))
            // Following a redirect would hand the key to another address.
            .redirect(reqwest::redirect::Policy::none())
            // Shorter than the longest silence, so that a missing connection is not taken for a silent service.
            .connect_timeout(Duration::from_secs(20).min(patience.silence / 2))
            .tcp_keepalive(Duration::from_secs(30));
        if is_loopback(&base) {
            // Windows names ::1 first for `localhost`, and local services such as Ollama listen on 127.0.0.1 only. Whoever waits for
            // the first one to fail waits 0.3 s for each connection.
            let both = [IpAddr::from(Ipv4Addr::LOCALHOST), Ipv6Addr::LOCALHOST.into()].map(|ip| SocketAddr::new(ip, 0));
            builder = builder.no_proxy().resolve_to_addrs("localhost", &both);
        }
        let client = builder.build().map_err(|e| StopCause::Unexpected(format!("no network client: {e}")))?;
        Ok(Self { client, base, patience })
    }

    pub fn host(&self) -> String {
        host_of(&self.base)
    }

    fn lost(&self, e: &reqwest::Error) -> Trouble {
        // The text of the error may contain the address with everything in it, so only its kind is used.
        let why = if e.is_timeout() {
            text!("no answer in time", "keine Antwort in der erwarteten Zeit")
        } else if e.is_connect() {
            text!("no connection", "keine Verbindung")
        } else {
            text!("the connection broke", "die Verbindung ist abgerissen")
        };
        Trouble::Again(Again { after: None, cause: StopCause::Offline { host: self.host() }, why })
    }

    /// Asks for JSON.
    pub async fn get(&self, path: &str) -> Result<Result<Value, Complaint>, Trouble> {
        let request = self.client.get(format!("{}{path}", self.base)).timeout(Duration::from_secs(30));
        let answer = request.send().await.map_err(|e| self.lost(&e))?;
        self.sort(answer).await
    }

    /// Sends JSON and takes JSON.
    pub async fn post(&self, path: &str, body: String) -> Result<Result<Value, Complaint>, Trouble> {
        let request = self
            .client
            .post(format!("{}{path}", self.base))
            .header("content-type", "application/json")
            .timeout(self.patience.silence)
            .body(body);
        let answer = request.send().await.map_err(|e| self.lost(&e))?;
        self.sort(answer).await
    }

    async fn sort(&self, answer: reqwest::Response) -> Result<Result<Value, Complaint>, Trouble> {
        if answer.status().is_success() {
            let bytes = answer.bytes().await.map_err(|e| self.lost(&e))?;
            let json = serde_json::from_slice(&bytes);
            return json.map(Ok).map_err(|_| Trouble::Stop(self.not_the_service()));
        }
        Ok(Err(complaint(answer).await))
    }

    fn not_the_service(&self) -> StopCause {
        StopCause::Unexpected(format!("{} answered with something that is not the expected format", self.host()))
    }

    /// Sends a request whose answer is a stream.
    pub async fn stream(&self, path: &str, body: &str) -> Result<Result<Stream, Complaint>, Trouble> {
        let request = self
            .client
            .post(format!("{}{path}", self.base))
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .body(body.to_owned());
        let answer = tokio::time::timeout(self.patience.silence, request.send())
            .await
            .map_err(|_| self.silent())?
            .map_err(|e| self.lost(&e))?;
        if !answer.status().is_success() {
            return Ok(Err(complaint(answer).await));
        }
        let kind = answer.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default();
        if !kind.starts_with("text/event-stream") {
            // Some servers answer with an error and the status 200.
            let mut c = complaint(answer).await;
            if c.body.get("error").is_none() {
                return Err(Trouble::Stop(self.not_the_service()));
            }
            c.status = 0;
            return Ok(Err(c));
        }
        Ok(Ok(Stream { answer, reader: sse::Reader::default(), ready: Vec::new().into_iter() }))
    }

    fn silent(&self) -> Trouble {
        Trouble::Again(Again {
            after: None,
            cause: StopCause::Unavailable { status: None },
            why: text!("the service stopped answering", "der Dienst antwortet nicht mehr"),
        })
    }

    pub fn cut_off(&self) -> Trouble {
        Trouble::Again(Again {
            after: None,
            cause: StopCause::Offline { host: self.host() },
            why: text!("the answer broke off", "die Antwort ist abgebrochen"),
        })
    }

    /// The next event; none if the stream is over.
    pub async fn next(&self, stream: &mut Stream) -> Result<Option<sse::Event>, Trouble> {
        loop {
            if let Some(event) = stream.ready.next() {
                return Ok(Some(event));
            }
            let piece = tokio::time::timeout(self.patience.silence, stream.answer.chunk())
                .await
                .map_err(|_| self.silent())?
                .map_err(|e| self.lost(&e))?;
            match piece {
                Some(bytes) => stream.ready = stream.reader.feed(&bytes).into_iter(),
                None => return Ok(None),
            }
        }
    }

    /// After a failed attempt: waits and lets the caller try again, or gives up with the cause.
    pub async fn again(&self, link: &Link, attempt: u32, trouble: Trouble) -> Result<(), StopCause> {
        const LONGEST: Duration = Duration::from_secs(90);
        let again = match trouble {
            Trouble::Stop(cause) => return Err(cause),
            Trouble::Again(again) => again,
        };
        if attempt >= self.patience.attempts || again.after.is_some_and(|a| a > LONGEST) {
            return Err(again.cause);
        }
        let step = self.patience.wait * 2u32.saturating_pow(attempt.saturating_sub(1).min(4));
        // Up to a quarter more, so that many clients do not come back at the same moment.
        let spread = step.mul_f64(f64::from(jiff::Timestamp::now().subsec_nanosecond().unsigned_abs() % 1000) / 4000.0);
        let wait = again.after.unwrap_or(step + spread);
        link.retrying(attempt, self.patience.attempts, wait, again.why);
        tokio::time::sleep(wait).await;
        Ok(())
    }
}

pub(crate) struct Stream {
    answer: reqwest::Response,
    reader: sse::Reader,
    ready: std::vec::IntoIter<sse::Event>,
}

async fn complaint(answer: reqwest::Response) -> Complaint {
    let header = |name: &str| answer.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let status = answer.status().as_u16();
    let should_retry = header("x-should-retry").and_then(|v| v.parse().ok());
    let retry_after =
        header("retry-after").and_then(|v| v.parse::<f64>().ok()).and_then(|s| Duration::try_from_secs_f64(s).ok());
    let bytes = answer.bytes().await.unwrap_or_default();
    let body = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).chars().take(300).collect()));
    Complaint { status, should_retry, retry_after, body }
}

/// Statuses that usually pass: timeout, conflict, too many requests, trouble inside the service.
pub(crate) fn usually_passes(status: u16) -> bool {
    matches!(status, 408 | 409 | 429) || status >= 500
}

pub(crate) fn busy(complaint: &Complaint) -> Trouble {
    let why = match complaint.status {
        429 => text!("too many requests at once", "zu viele Anfragen auf einmal"),
        503 | 529 => text!("the service is overloaded", "der Dienst ist überlastet"),
        _ => text!("the service has a problem", "der Dienst hat ein Problem"),
    };
    let status = (complaint.status > 0).then_some(complaint.status);
    Trouble::Again(Again { after: complaint.retry_after, cause: StopCause::Unavailable { status }, why })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_found_in_addresses() {
        for (base, host, own) in [
            ("https://api.anthropic.com/v1", "api.anthropic.com", false),
            ("http://localhost:11434", "localhost", true),
            ("http://127.0.0.1:1234/v1", "127.0.0.1", true),
            ("http://[::1]:8000/v1", "[::1]", true),
            ("https://user:pw@example.org:8443/x", "example.org", false),
            ("https://localhost.example.org", "localhost.example.org", false),
        ] {
            assert_eq!(host_of(base), host);
            assert_eq!(is_loopback(base), own, "{base}");
        }
    }
}
