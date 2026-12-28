//! Folder, archive, single file and memory give the same bytes, whichever way they are asked.

#![allow(clippy::unwrap_used)]

use spectro_io::source::{Limits, MemorySource, open_with};
use spectro_io::{ErrorKind, Result, Source};
use std::io::Write;
use std::path::Path;

fn streamed(source: &dyn Source, path: &str) -> Result<Vec<u8>> {
    let mut all = Vec::new();
    source.stream(path, &mut |input| {
        input.read_to_end(&mut all).map_err(|e| spectro_io::Error::malformed(path, e.to_string())).map(|_| ())
    })?;
    Ok(all)
}

#[test]
fn pieces_and_streams_agree() {
    let bytes: Vec<u8> = (0..200_000u32).flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("source-pieces");
    let folder = root.join("folder/sub");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.bin"), &bytes).unwrap();
    let mut archive = zip::ZipWriter::new(std::fs::File::create(root.join("a.zip")).unwrap());
    archive.start_file("sub/data.bin", zip::write::SimpleFileOptions::default()).unwrap();
    archive.write_all(&bytes).unwrap();
    archive.finish().unwrap();

    let limits = Limits::default();
    let sources: [(Box<dyn Source>, &str); 4] = [
        (open_with(&root.join("folder"), limits).unwrap(), "sub/data.bin"),
        (open_with(&root.join("a.zip"), limits).unwrap(), "sub/data.bin"),
        (open_with(&folder.join("data.bin"), limits).unwrap(), "data.bin"),
        (Box::new(MemorySource::new("m", [("data.bin".to_owned(), bytes.clone())])), "data.bin"),
    ];
    let end = bytes.len() as u64;
    for (source, path) in &sources {
        assert_eq!(streamed(source.as_ref(), path).unwrap(), bytes);
        assert_eq!(source.range(path, 70_000, 10).unwrap(), bytes[70_000..70_010]);
        assert_eq!(source.range(path, end - 3, 10).unwrap(), bytes[bytes.len() - 3..]);
        assert_eq!(source.range(path, end + 5, 10).unwrap(), Vec::<u8>::new());
        assert_eq!(source.range(path, u64::MAX, usize::MAX).map(|b| b.len()).unwrap_or(0), 0);
        assert_eq!(streamed(source.as_ref(), "missing").unwrap_err().kind, ErrorKind::NotAccessible);
        assert_eq!(source.range("missing", 0, 1).unwrap_err().kind, ErrorKind::NotAccessible);
    }

    // A file beyond the limit ends with an error, not silently.
    let small = Limits { total_bytes: 1000, ..limits };
    let source = open_with(&root.join("folder"), small).unwrap();
    assert!(streamed(source.as_ref(), "sub/data.bin").unwrap_err().message.contains("larger than this program reads"));
}
