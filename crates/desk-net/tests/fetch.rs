//! Downloads from a server that misbehaves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

use desk_net::test_server::{Manner, Server};
use desk_net::{Parts, Patience, Stop, Trouble, What, fetch};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

const SIZE: usize = 300_000;
const PART: u64 = 64_000;

/// Bytes in which every position can be told from its neighbours.
fn content(size: usize) -> Vec<u8> {
    let mut x = 0x2545_F491_u32;
    (0..size)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x.to_le_bytes()[0]
        })
        .collect()
}

fn what(size: usize) -> What {
    // The checksum is not looked at by `fetch`; the tests compare the bytes themselves.
    What { name: "file 1".into(), size: size as u64, md5: String::new() }
}

fn patience() -> Patience {
    Patience {
        attempts: 3,
        wait: Duration::from_millis(5),
        connect: Duration::from_secs(5),
        silence: Duration::from_millis(400),
    }
}

struct Case {
    server: Server,
    parts: Parts,
    content: Vec<u8>,
    _folder: tempfile::TempDir,
}

fn case() -> Case {
    let folder = tempfile::tempdir().unwrap();
    let content = content(SIZE);
    Case {
        server: Server::new(content.clone()),
        parts: Parts::open(&folder.path().join("parts"), &what(SIZE), PART).unwrap(),
        content,
        _folder: folder,
    }
}

impl Case {
    fn fetch(&self) -> Result<(), Trouble> {
        fetch(&self.server.url(), &self.parts, patience(), &Stop::default(), &mut |_| {})
    }

    fn arrived(&self) -> bool {
        let mut all = Vec::new();
        self.parts.reader().read_to_end(&mut all).is_ok() && all == self.content
    }
}

#[test]
fn a_good_server_is_asked_once() {
    let c = case();
    let mut told = Vec::new();
    fetch(&c.server.url(), &c.parts, patience(), &Stop::default(), &mut |n| told.push(n)).unwrap();
    assert!(c.arrived());
    assert_eq!(c.server.ranges(), [(0, SIZE as u64 - 1)]);
    assert_eq!((told.first(), told.last()), (Some(&0), Some(&(SIZE as u64))));
    assert!(told.is_sorted());
    // Nothing about the user or the computer.
    let request = c.server.requests().remove(0);
    let mut names: Vec<&str> = request.lines().skip(1).filter_map(|l| l.split_once(':')).map(|(n, _)| n).collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "accept-encoding", "host", "range", "user-agent"]);
    assert!(request.contains(&format!("user-agent: ailsa-desk/{}\n", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn a_broken_connection_is_taken_up_where_it_broke() {
    let c = case();
    // More breaks than attempts: every one of them brought something.
    c.server.next([70_000, 1, 30_000, 63_999, 10].map(Manner::Break));
    c.fetch().unwrap();
    assert!(c.arrived());
    let starts: Vec<u64> = c.server.ranges().iter().map(|r| r.0).collect();
    if cfg!(windows) {
        // Windows may throw away what lies in its buffer when the other side breaks off: less has arrived than was sent. Nothing
        // that arrived is asked for again, and nothing is left out.
        let sent = [70_000, 1, 30_000, 63_999, 10];
        assert!(starts[0] == 0 && starts.len() >= 6, "{starts:?}");
        assert!(starts.windows(2).zip(sent).all(|(w, n)| w[1] >= w[0] && w[1] <= w[0] + n), "{starts:?}");
    } else {
        assert_eq!(starts, [0, 70_000, 70_001, 100_001, 164_000, 164_010]);
    }
}

#[test]
fn a_silent_server_is_left() {
    let c = case();
    c.server.next([Manner::Fall(100_000)]);
    let begun = Instant::now();
    c.fetch().unwrap();
    assert!(c.arrived());
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_server_without_ranges_is_no_reason_to_fail() {
    let c = case();
    c.server.next([Manner::Break(120_000), Manner::NoRanges]);
    c.fetch().unwrap();
    assert!(c.arrived());
}

#[test]
fn giving_up_keeps_what_arrived() {
    let c = case();
    c.server.next([Manner::Break(100_000)]);
    c.server.always(Manner::Status(503, 0));
    assert!(matches!(c.fetch(), Err(Trouble::Offline(why)) if why.contains("503")));
    assert_eq!(c.parts.held(), 100_000);
    assert_eq!(c.server.requests().len(), 4);
    c.server.always(Manner::Good);
    c.fetch().unwrap();
    assert!(c.arrived());
    assert_eq!(c.server.ranges().last(), Some(&(100_000, SIZE as u64 - 1)));
}

#[test]
fn the_wait_a_server_asks_for_is_kept() {
    let c = case();
    c.server.next([Manner::Status(429, 1)]);
    let begun = Instant::now();
    c.fetch().unwrap();
    assert!(begun.elapsed() >= Duration::from_secs(1));
    assert!(c.arrived());
}

#[test]
fn no_server_at_all() {
    let c = case();
    // A port that was just free.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/x");
    let outcome = fetch(&url, &c.parts, patience(), &Stop::default(), &mut |_| {});
    assert!(matches!(outcome, Err(Trouble::Offline(_))), "{outcome:?}");
}

#[test]
fn something_else_than_the_file_is_not_stored() {
    let other = |manner: Manner| {
        let c = case();
        c.server.next([Manner::Break(10_000)]);
        c.server.always(manner);
        let outcome = c.fetch();
        assert_eq!(c.parts.held(), 10_000);
        outcome.unwrap_err()
    };
    assert!(matches!(other(Manner::SignIn), Trouble::Other(what) if what.contains("web page")));
    assert!(matches!(other(Manner::Replaced(vec![1; 200_000])), Trouble::Other(what) if what.contains("200000")));
    assert!(matches!(other(Manner::Status(416, 0)), Trouble::Other(_)));
    for status in [401, 403, 404, 410] {
        assert!(matches!(other(Manner::Status(status, 0)), Trouble::Refused(s) if s == status));
    }
}

#[test]
fn redirections_are_followed_but_not_to_unprotected_addresses() {
    let c = case();
    c.server.next([Manner::Redirect("/elsewhere".into())]);
    c.fetch().unwrap();
    assert!(c.arrived());
    // The range must survive the redirection.
    assert_eq!(c.server.ranges().len(), 2);
    c.server.always(Manner::Redirect("/again".into()));
    let around = case();
    around.server.always(Manner::Redirect("/again".into()));
    assert!(matches!(around.fetch(), Err(Trouble::Other(_))));
    // Without TLS only this computer is asked.
    let outcome = fetch("http://192.0.2.1/x", &around.parts, patience(), &Stop::default(), &mut |_| {});
    assert!(matches!(outcome, Err(Trouble::Other(_))), "{outcome:?}");
}

#[test]
fn stopping_takes_effect_at_once_and_loses_nothing() {
    let c = case();
    c.server.always(Manner::Slow(Duration::from_millis(100)));
    let stop = Stop::default();
    let from_outside = stop.clone();
    let mut stopped_at = None;
    let outcome = fetch(&c.server.url(), &c.parts, patience(), &stop, &mut |n| {
        if n > 80_000 && stopped_at.is_none() {
            stopped_at = Some(Instant::now());
            from_outside.stop();
        }
    });
    assert!(matches!(outcome, Err(Trouble::Stopped)));
    assert!(stopped_at.unwrap().elapsed() < Duration::from_millis(500));
    let held = c.parts.held();
    assert!((80_000..SIZE as u64).contains(&held), "{held}");
    c.server.always(Manner::Good);
    c.fetch().unwrap();
    assert!(c.arrived());
    assert_eq!(c.server.ranges().last().unwrap().0, held);
}

#[test]
fn stopping_also_ends_a_wait() {
    let c = case();
    c.server.always(Manner::Status(503, 60));
    let stop = Stop::default();
    let from_outside = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        from_outside.stop();
    });
    let begun = Instant::now();
    let outcome = fetch(&c.server.url(), &c.parts, patience(), &stop, &mut |_| {});
    assert!(matches!(outcome, Err(Trouble::Stopped)));
    assert!(begun.elapsed() < Duration::from_secs(5));
}

/// `AILSA_DESK_SMALL_DISK` names a folder on a file system of some 20 MB; see the workflow.
#[test]
fn a_full_disk_is_named_and_the_rest_stays_usable() {
    let Some(small) = std::env::var_os("AILSA_DESK_SMALL_DISK") else {
        eprintln!("skipped: AILSA_DESK_SMALL_DISK is not set");
        return;
    };
    let folder = Path::new(&small).join("parts");
    let free = desk_net::free_space(&folder).unwrap();
    assert!(free < 100_000_000, "this is no small disk");
    let size = usize::try_from(free).unwrap() + 5_000_000;
    let content = content(size);
    let server = Server::new(content.clone());
    let parts = Parts::open(&folder, &what(size), 4_000_000).unwrap();
    let outcome = fetch(&server.url(), &parts, patience(), &Stop::default(), &mut |_| {});
    assert!(matches!(outcome, Err(Trouble::Full)), "{outcome:?}");
    let held = parts.held();
    assert!(held > 1_000_000);
    // What was written before the disk was full is what the server sent.
    let mut start = vec![0; usize::try_from(held).unwrap()];
    parts.reader().read_exact(&mut start).unwrap();
    assert!(content.starts_with(&start));
    parts.clear().unwrap();
}
