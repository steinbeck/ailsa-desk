//! Archives and folders that want more than to be read: too large, with names that lead elsewhere, with links.

#![allow(clippy::unwrap_used, clippy::panic)]

use spectro_io::source::{Limits, open, open_with};
use spectro_io::{ErrorKind, scan};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// A folder of its own for each test, empty at the start.
fn place(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("hostile-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn archive(path: &Path, fill: impl FnOnce(&mut zip::ZipWriter<std::fs::File>)) {
    let mut archive = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    fill(&mut archive);
    archive.finish().unwrap();
}

const SMALL: Limits = Limits { entries: 100, depth: 4, file_bytes: 1 << 20, total_bytes: 4 << 20, points: 1 << 16 };

/// 16 MB of zeros in 16 kB.
fn bomb(path: &Path) {
    archive(path, |a| {
        a.start_file("1/fid", SimpleFileOptions::default()).unwrap();
        let zeros = vec![0u8; 1 << 20];
        (0..16).for_each(|_| a.write_all(&zeros).unwrap());
    });
    assert!(std::fs::metadata(path).unwrap().len() < 20_000);
}

#[test]
fn an_archive_that_swells_is_not_opened() {
    let path = place("bomb").join("a.zip");
    bomb(&path);
    assert_eq!(open_with(&path, SMALL).err().unwrap().kind, ErrorKind::TooLarge);
}

#[test]
fn an_archive_that_lies_about_its_size_is_read_up_to_the_limit() {
    let path = place("lie").join("a.zip");
    bomb(&path);
    // The size is at bytes 24 to 27 of the entry in the directory, which begins with PK\x01\x02, and at 22 to 25 of the one
    // before the data.
    let mut bytes = std::fs::read(&path).unwrap();
    let directory = bytes.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    let said = (16u32 << 20).to_le_bytes();
    assert_eq!(bytes[directory + 24..directory + 28], said);
    bytes[directory + 24..directory + 28].copy_from_slice(&100u32.to_le_bytes());
    if bytes[22..26] == said {
        bytes[22..26].copy_from_slice(&100u32.to_le_bytes());
    }
    std::fs::write(&path, bytes).unwrap();
    let source = open_with(&path, SMALL).unwrap();
    assert_eq!(source.entries()[0].bytes, 100);
    // Either the reader notices the contradiction, or it stops at the limit; it never holds what the archive swells to.
    let read = source.read("1/fid");
    assert!(read.as_ref().is_ok_and(|b| b.len() <= 100) || read.is_err(), "{:?}", read.map(|b| b.len()));
    let mut passed = 0;
    let _ = source.stream("1/fid", &mut |input| {
        let mut buffer = [0u8; 65536];
        while let Ok(n @ 1..) = input.read(&mut buffer) {
            passed += n;
        }
        Ok(())
    });
    assert!(passed as u64 <= SMALL.total_bytes, "{passed}");
}

#[test]
fn an_archive_of_countless_files_is_not_opened() {
    let path = place("many").join("a.zip");
    archive(&path, |a| (0..101).for_each(|n| a.start_file(format!("{n}"), SimpleFileOptions::default()).unwrap()));
    assert_eq!(open_with(&path, SMALL).err().unwrap().kind, ErrorKind::TooLarge);
}

#[test]
fn an_archive_with_names_that_lead_elsewhere_is_not_opened() {
    let folder = place("names");
    let mut refused = 0;
    for (n, name) in ["../outside", "a/../../outside", "/etc/outside", "C:\\outside", "..\\outside"].iter().enumerate()
    {
        let path = folder.join(format!("{n}.zip"));
        archive(&path, |a| {
            a.start_file("1/fid", SimpleFileOptions::default()).unwrap();
            a.start_file(*name, SimpleFileOptions::default()).unwrap();
            a.write_all(b"x").unwrap();
        });
        match open(&path) {
            Err(e) => {
                assert_eq!(e.kind, ErrorKind::Hostile, "{name}");
                refused += 1;
            }
            // The library that wrote the archive may have made the name harmless itself.
            Ok(source) => {
                assert!(source.entries().iter().all(|e| !e.path.contains("..") && !e.path.starts_with('/')), "{name}")
            }
        }
    }
    assert!(refused >= 3, "{refused}");
}

#[test]
fn links_in_an_archive_are_not_followed() {
    let folder = place("zip-link");
    std::fs::write(folder.join("secret"), "secret").unwrap();
    let path = folder.join("a.zip");
    archive(&path, |a| {
        a.start_file("1/acqus", SimpleFileOptions::default()).unwrap();
        a.add_symlink("1/fid", folder.join("secret").to_str().unwrap(), SimpleFileOptions::default()).unwrap();
        a.add_symlink("2", "..", SimpleFileOptions::default()).unwrap();
    });
    let source = open(&path).unwrap();
    assert_eq!(source.entries().iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["1/acqus"]);
    assert!(source.read("1/fid").is_err());
    scan(&*source);
    // Whoever misses the file learns why.
    let left: Vec<_> = source.left_out().iter().map(|l| (l.path.as_str(), l.why)).collect();
    let why = "a link to another place; links are not followed";
    assert_eq!(left, [("1/fid", why), ("2", why)]);
}

/// Ninety-six megabytes of zeros in a hundred kilobytes, with limits that would allow them. An aborted measurement is full of
/// zeros as well, but never so many.
#[test]
fn a_file_of_nothing_but_air_is_not_unpacked() {
    let path = place("air").join("a.zip");
    archive(&path, |a| {
        a.start_file("1/fid", SimpleFileOptions::default()).unwrap();
        let zeros = vec![0u8; 1 << 20];
        (0..96).for_each(|_| a.write_all(&zeros).unwrap());
    });
    let error = open(&path).err().unwrap();
    assert_eq!(error.kind, ErrorKind::Hostile);
    assert!(error.message.contains("unpacks to more than 200 times its size"), "{}", error.message);
    // What packs well but is small stays readable.
    bomb(&path);
    assert_eq!(open(&path).unwrap().entries().len(), 1);
}

#[test]
fn what_is_wrong_with_an_archive_is_said_in_words_of_our_own() {
    let folder = place("broken");
    let path = folder.join("a.zip");
    bomb(&path);
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let error = open(&path).err().unwrap();
    assert_eq!(error.message, "this is not a ZIP archive, or its end is missing");
    let error = open(&folder.join("gone.zip")).err().unwrap();
    assert!(error.message.contains("it does not exist"), "{}", error.message);
}

#[cfg(unix)]
#[test]
fn links_out_of_a_folder_are_not_followed() {
    use std::os::unix::fs::symlink;
    let root = place("links");
    let folder = root.join("data");
    std::fs::create_dir_all(folder.join("1")).unwrap();
    std::fs::write(root.join("secret"), "secret").unwrap();
    std::fs::write(folder.join("1/acqus"), "##TITLE= x").unwrap();
    for (to, name) in [
        (root.join("secret"), "1/fid"),
        (root.clone(), "outside"),
        (PathBuf::from(".."), "up"),
        (folder.clone(), "round"),
        (folder.join("1/acqus"), "inside"),
        (PathBuf::from("/dev/zero"), "endless"),
    ] {
        let link = folder.join(name);
        if std::fs::symlink_metadata(&link).is_err() {
            symlink(to, link).unwrap();
        }
    }
    let source = open(&folder).unwrap();
    assert_eq!(source.entries().iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["1/acqus", "inside"]);
    for path in ["1/fid", "outside/secret", "../secret", "up/secret", "endless"] {
        assert!(source.read(path).is_err(), "{path}");
    }
    scan(&*source);
}

/// The system does not let the program look: that is something else than a folder without spectra.
#[cfg(unix)]
#[test]
fn a_folder_that_may_not_be_read_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let root = place("closed");
    let inner = root.join("data/inner");
    std::fs::create_dir_all(&inner).unwrap();
    let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    for closed in [&root.join("data"), &inner] {
        mode(closed, 0o000);
        // Protection does not bind root.
        let bound = std::fs::read_dir(closed).is_err();
        let opened = open(&root.join("data"));
        mode(closed, 0o755);
        if bound {
            let refused = opened.err().unwrap();
            assert_eq!(refused.kind, ErrorKind::NotAccessible);
            assert!(refused.message.contains("permission"), "{}", refused.message);
        }
    }
    // Beside something readable it is named among what was left out.
    std::fs::write(root.join("data/a.dx"), "##TITLE= x").unwrap();
    mode(&inner, 0o000);
    let bound = std::fs::read_dir(&inner).is_err();
    let source = open(&root.join("data")).unwrap();
    mode(&inner, 0o755);
    assert_eq!(source.left_out().iter().any(|l| l.path == "inner"), bound);
}
