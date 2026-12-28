//! A file server on this computer that behaves as badly as a test wants it to.
#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How one request is answered.
#[derive(Debug, Clone, Default)]
pub enum Manner {
    /// As it should be: the stretch asked for.
    #[default]
    Good,
    /// The connection breaks after this many bytes of the stretch.
    Break(usize),
    /// Like `Break`, but the connection stays open and silent.
    Fall(usize),
    /// Sends the whole file, whatever was asked for.
    NoRanges,
    /// Sends pieces of 16 KiB with this pause between them.
    Slow(Duration),
    /// One byte is wrong.
    Wrong(usize),
    /// Only a status, and seconds to wait if not zero.
    Status(u16, u32),
    /// The page on which a network asks people to sign in.
    SignIn,
    /// Sends elsewhere: another path of this server, or a whole address.
    Redirect(String),
    /// A file with another content and length.
    Replaced(Vec<u8>),
}

pub struct Server {
    pub address: SocketAddr,
    state: Arc<Mutex<State>>,
}

struct State {
    content: Arc<Vec<u8>>,
    next: VecDeque<Manner>,
    always: Manner,
    requests: Vec<String>,
}

impl Server {
    pub fn new(content: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(State {
            content: Arc::new(content),
            next: VecDeque::new(),
            always: Manner::Good,
            requests: Vec::new(),
        }));
        let shared = Arc::clone(&state);
        // Ends with the test process.
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&shared);
                // Clients that went away are part of the tests.
                std::thread::spawn(move || drop(serve(stream, &shared)));
            }
        });
        Self { address, state }
    }

    pub fn url(&self) -> String {
        format!("http://{}/file.zip", self.address)
    }

    /// The next requests are answered like this, one each.
    pub fn next(&self, manners: impl IntoIterator<Item = Manner>) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).next = manners.into_iter().collect();
    }

    /// All others are answered like this.
    pub fn always(&self, manner: Manner) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).always = manner;
    }

    /// Head of every request so far, in lower case.
    pub fn requests(&self) -> Vec<String> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).requests.clone()
    }

    /// First and last byte asked for by every request so far.
    pub fn ranges(&self) -> Vec<(u64, u64)> {
        self.requests().iter().filter_map(|r| range(r)).collect()
    }
}

fn range(request: &str) -> Option<(u64, u64)> {
    let line = request.lines().find_map(|l| l.strip_prefix("range: bytes="))?;
    let (from, to) = line.split_once('-')?;
    Some((from.parse().ok()?, to.parse().ok()?))
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    let mut head = String::new();
    let mut reader = BufReader::new(stream.try_clone()?);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        head.push_str(&line.to_lowercase().replace('\r', ""));
    }
    let (content, manner) = {
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        state.requests.push(head.clone());
        let manner = state.next.pop_front().unwrap_or_else(|| state.always.clone());
        (Arc::clone(&state.content), manner)
    };
    let asked = range(&head);
    let send = |stream: &mut TcpStream, content: &[u8], ranges: bool, most: usize| -> std::io::Result<()> {
        let all = content.len();
        let (from, to) = match asked.filter(|_| ranges) {
            Some((from, to)) => (usize::try_from(from).unwrap(), (usize::try_from(to).unwrap() + 1).min(all)),
            None => (0, all),
        };
        let status = if ranges && asked.is_some() {
            format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{all}", to - 1)
        } else {
            "200 OK".to_owned()
        };
        let length = to - from;
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: application/zip\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
        )?;
        stream.write_all(content.get(from..from + length.min(most)).unwrap_or_default())?;
        stream.flush()
    };
    let empty = |stream: &mut TcpStream, lines: &str| {
        write!(stream, "HTTP/1.1 {lines}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    };
    match manner {
        Manner::Good => send(&mut stream, &content, true, usize::MAX),
        Manner::Break(n) => send(&mut stream, &content, true, n),
        Manner::Fall(n) => {
            send(&mut stream, &content, true, n)?;
            std::thread::sleep(Duration::from_secs(600));
            Ok(())
        }
        Manner::NoRanges => send(&mut stream, &content, false, usize::MAX),
        Manner::Slow(pause) => {
            send(&mut stream, &content, true, 0)?;
            let from = asked.map_or(0, |(from, _)| usize::try_from(from).unwrap());
            for piece in content.get(from..).unwrap_or_default().chunks(16 * 1024) {
                stream.write_all(piece)?;
                std::thread::sleep(pause);
            }
            Ok(())
        }
        Manner::Wrong(at) => {
            let mut wrong = content.to_vec();
            if let Some(byte) = wrong.get_mut(at) {
                *byte ^= 0x40;
            }
            send(&mut stream, &wrong, true, usize::MAX)
        }
        Manner::Status(code, 0) => empty(&mut stream, &format!("{code} No")),
        Manner::Status(code, wait) => empty(&mut stream, &format!("{code} No\r\nRetry-After: {wait}")),
        Manner::SignIn => {
            let page = "<html>Welcome to the guest network</html>";
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{page}", page.len())
        }
        Manner::Redirect(to) => empty(&mut stream, &format!("302 Found\r\nLocation: {to}")),
        Manner::Replaced(other) => send(&mut stream, &other, true, usize::MAX),
    }
}
