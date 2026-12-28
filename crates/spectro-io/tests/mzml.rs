//! mzML: small files made here and samples, in every encoding, whole and damaged. Compared with pyteomics and pymzML by
//! `tools/verify/check_mzml.py`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use base64::Engine;
use proptest::prelude::*;
use spectro_io::formats::mzml::{Polarity, Run};
use spectro_io::source::{Limits, MemorySource};
use spectro_io::{Domain, ErrorKind, ExperimentKind, Find, FindStatus, Unit};
use std::fmt::Write as _;
use std::io::Write as _;

const MZ: [f64; 7] = [110.0713, 138.0662, 195.0877, 196.0907, 197.0930, 400.25, 1500.5];
const COUNTS: [f64; 7] = [21000.0, 0.0, 98000.0, 1.0, 12000.0, 7.0, 4_000_000.0];

const F64: &str = "MS:1000523";
const F32: &str = "MS:1000521";
const I32: &str = "MS:1000519";
const PLAIN: &str = "MS:1000576";
const ZLIB: &str = "MS:1000574";

fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn zlib(bytes: &[u8]) -> Vec<u8> {
    let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    packer.write_all(bytes).unwrap();
    packer.finish().unwrap()
}

fn doubles(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn array(holds: &str, number: &str, packing: &str, text: &str) -> String {
    let mut out = String::from("<binaryDataArray>");
    for accession in [holds, number, packing] {
        let _ = write!(out, "<cvParam accession=\"{accession}\" name=\"compression\" value=\"\"/>");
    }
    out + "<binary>" + text + "</binary></binaryDataArray>"
}

struct Made {
    level: u8,
    minutes: f64,
    arrays: String,
    points: usize,
}

impl Made {
    fn new(level: u8, minutes: f64, mz: &[f64], intensity: &[f64]) -> Self {
        let arrays = array("MS:1000514", F64, PLAIN, &base64(&doubles(mz)))
            + &array("MS:1000515", F64, ZLIB, &base64(&zlib(&doubles(intensity))));
        Self { level, minutes, arrays, points: mz.len() }
    }
}

/// A file as msconvert would write it, with an index at the end.
fn file(spectra: &[Made]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<indexedmzML>\n<mzML version=\"1.1.0\">\n\
         <referenceableParamGroupList count=\"1\"><referenceableParamGroup id=\"common\">\
         <cvParam accession=\"MS:1000130\" name=\"positive scan\" value=\"\"/>\
         <cvParam accession=\"MS:1000127\" name=\"centroid spectrum\"/></referenceableParamGroup></referenceableParamGroupList>\n\
         <instrumentConfigurationList count=\"1\"><instrumentConfiguration id=\"IC1\">\
         <cvParam accession=\"MS:1000529\" name=\"instrument serial number\" value=\"1\"/>\
         <cvParam accession=\"MS:1000556\" name=\"LTQ Orbitrap XL\" value=\"\"/>\
         <componentList><source><cvParam accession=\"MS:1000073\" name=\"electrospray ionization\"/></source></componentList>\
         </instrumentConfiguration></instrumentConfigurationList>\n<run id=\"r\" startTimeStamp=\"2026-01-01T00:00:00Z\">\n",
    );
    let _ = writeln!(out, "<spectrumList count=\"{}\">", spectra.len());
    let mut places = Vec::new();
    for (n, s) in spectra.iter().enumerate() {
        places.push(out.len());
        let _ = write!(
            out,
            "<spectrum index=\"{n}\" id=\"controllerType=0 controllerNumber=1 scan={}\" defaultArrayLength=\"{}\">\
             <referenceableParamGroupRef ref=\"common\"/><cvParam accession=\"MS:1000511\" name=\"ms level\" value=\"{}\"/>\
             <scanList count=\"1\"><scan><cvParam accession=\"MS:1000016\" name=\"scan start time\" value=\"{}\" \
             unitAccession=\"UO:0000031\"/></scan></scanList>",
            (n + 1) * 10,
            s.points,
            s.level,
            s.minutes
        );
        if s.level > 1 {
            out.push_str(
                "<precursorList count=\"1\"><precursor><selectedIonList count=\"1\"><selectedIon>\
                 <cvParam accession=\"MS:1000744\" name=\"selected ion m/z\" value=\"195.0877\"/>\
                 <cvParam accession=\"MS:1000041\" name=\"charge state\" value=\"1\"/>\
                 </selectedIon></selectedIonList></precursor></precursorList>",
            );
        }
        let _ = writeln!(out, "<binaryDataArrayList count=\"2\">{}</binaryDataArrayList></spectrum>", s.arrays);
    }
    out.push_str("</spectrumList></run></mzML>\n");
    let index = out.len();
    out.push_str("<indexList count=\"1\"><index name=\"spectrum\">");
    for place in places {
        let _ = write!(out, "<offset idRef=\"x\">{place}</offset>");
    }
    let _ = write!(out, "</index></indexList>\n<indexListOffset>{index}</indexListOffset>\n</indexedmzML>");
    out
}

/// Three survey spectra and one of fragments.
fn run_of_four() -> String {
    file(&[
        Made::new(1, 0.5, &[100.0, 200.0, 300.0], &[10.0, 40.0, 20.0]),
        Made::new(2, 0.6, &[50.0, 110.0], &[5000.0, 1.0]),
        Made::new(1, 0.7, &[100.0002, 200.01], &[30.0, 5.0]),
        Made::new(1, 0.8, &MZ, &COUNTS),
    ])
}

fn source(name: &str, bytes: impl Into<Vec<u8>>) -> MemorySource {
    MemorySource::new("m", [(name.to_owned(), bytes.into())])
}

fn with_part(find: &Find, part: &str) -> Find {
    Find { part: part.to_owned(), ..find.clone() }
}

#[test]
fn contents_and_single_spectra() {
    let gzip = |text: &str| {
        let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        packer.write_all(text.as_bytes()).unwrap();
        packer.finish().unwrap()
    };
    let text = run_of_four();
    for (name, bytes) in [("a.mzML", text.clone().into_bytes()), ("a.mzML.gz", gzip(&text))] {
        let source = source(name, bytes);
        let run = Run::open(&source, name).unwrap();
        assert_eq!(run.remarks, Vec::<String>::new());
        assert_eq!(run.instrument.as_deref(), Some("LTQ Orbitrap XL"));
        assert_eq!(run.spectra.len(), 4);
        let info = &run.spectra[1];
        assert_eq!((info.scan, info.ms_level, info.points), (Some(20), Some(2), 2));
        assert_eq!((info.polarity, info.centroided), (Some(Polarity::Positive), Some(true)));
        assert_eq!((info.precursors[0].mz, info.precursors[0].charge), (195.0877, Some(1)));
        assert!((info.retention_s.unwrap() - 36.0).abs() < 1e-9);
        // Not stated in the file, so taken from the points.
        assert_eq!(info.base_peak, Some((50.0, 5000.0)));
        let last = run.spectrum(&source, 3).unwrap();
        assert_eq!((last.x.as_slice(), last.intensity.as_slice()), (&MZ[..], &COUNTS[..]));
        assert_eq!(run.spectrum(&source, 4).unwrap_err().kind, ErrorKind::NotAccessible);
    }
}

#[test]
fn overviews_and_parts() {
    let source = source("a.mzML", run_of_four());
    let finds = spectro_io::scan(&source).finds;
    let [sum, chromatogram] = finds.as_slice() else { panic!("{} finds", finds.len()) };
    assert_eq!((sum.group.as_str(), chromatogram.group.as_str()), ("a.mzML", "a.mzML base peak chromatogram"));

    let data = spectro_io::read(&source, chromatogram).unwrap();
    assert_eq!((data.axes[0].unit, data.axes[0].domain), (Unit::Seconds, Domain::Frequency));
    assert_eq!(data.block.re, [40.0, 30.0, 4_000_000.0]);

    let data = spectro_io::read(&source, sum).unwrap();
    assert_eq!((data.axes[0].unit, data.experiment.kind), (Unit::MassToCharge, ExperimentKind::MassSpectrum));
    let x = data.x.unwrap();
    // 100.0 and 100.0002 lie within 10 ppm and become one point, 200.0 and 200.01 or fragments do not.
    assert!((x[0] - (100.0 * 10.0 + 100.0002 * 30.0) / 40.0).abs() < 1e-9 && data.block.re[0] == 40.0);
    assert!(x.contains(&200.0) && !x.contains(&50.0));
    assert!(x.is_sorted());

    let single = spectro_io::read(&source, &with_part(sum, "spectrum 2")).unwrap();
    assert_eq!(single.block.re, [5000.0, 1.0]);
    assert!(single.experiment.basis.contains("scan 20, MS level 2, fragments of m/z 195.0877"));
    for part in ["spectrum 0", "spectrum 5", "spectrum x", "scan 10"] {
        assert_eq!(
            spectro_io::read(&source, &with_part(sum, part)).unwrap_err().kind,
            ErrorKind::NotAccessible,
            "{part}"
        );
    }
}

#[test]
fn a_file_with_one_spectrum_is_that_spectrum() {
    let source = source("a.mzML", file(&[Made::new(1, 0.5, &MZ, &COUNTS)]));
    let finds = spectro_io::scan(&source).finds;
    assert_eq!(finds.iter().map(|f| f.part.as_str()).collect::<Vec<_>>(), ["spectrum 1"]);
    assert_eq!(spectro_io::read(&source, &finds[0]).unwrap().block.re, COUNTS);
}

#[test]
fn a_wrong_index_does_no_harm() {
    let text = run_of_four().replace("<offset idRef=\"x\">", "<offset idRef=\"x\">1");
    let source = source("a.mzML", text);
    let find = &spectro_io::scan(&source).finds[0];
    assert_eq!(spectro_io::read(&source, &with_part(find, "spectrum 3")).unwrap().block.re, [30.0, 5.0]);
}

#[test]
fn all_encodings_give_the_same_points() {
    let floats: Vec<u8> = COUNTS.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect();
    let integers: Vec<u8> = COUNTS.iter().flat_map(|v| (*v as i32).to_le_bytes()).collect();
    // Made with pynumpress, the reference implementation.
    let linear = "QUI5hYAAAAAICKwPpW2oExRwAiSY+CYI2HkCOmjMEEXXq/c=";
    let positive = "SAJYMN5xcUDuJ3IAkNM=";
    let slof = "QLDXAAAAAACYpwAAicGsCyyeBCP//w==";
    let again = |text: &str| base64(&zlib(&base64::engine::general_purpose::STANDARD.decode(text).unwrap()));
    let mz = [
        (F64, PLAIN, base64(&doubles(&MZ)), 1e-12),
        (F64, ZLIB, base64(&zlib(&doubles(&MZ))), 1e-12),
        (F64, "MS:1002312", linear.to_owned(), 1e-8),
        (F64, "MS:1002746", again(linear), 1e-8),
    ];
    let counts = [
        (F64, PLAIN, base64(&doubles(&COUNTS)), 1e-12),
        (F32, PLAIN, base64(&floats), 1e-12),
        (I32, ZLIB, base64(&zlib(&integers)), 1e-12),
        (F64, "MS:1002313", positive.to_owned(), 1e-12),
        (F64, "MS:1002747", again(positive), 1e-12),
        (F64, "MS:1002314", slof.to_owned(), 2e-4),
        (F64, "MS:1002748", again(slof), 2e-4),
    ];
    for (mz_number, mz_packing, mz_text, mz_error) in &mz {
        for (number, packing, text, error) in &counts {
            // Line breaks inside base64 are allowed.
            let broken = format!("\n{}\n{}\n", &text[..4], &text[4..]);
            let arrays =
                array("MS:1000514", mz_number, mz_packing, mz_text) + &array("MS:1000515", number, packing, &broken);
            let source = source("a.mzML", file(&[Made { level: 1, minutes: 1.0, arrays, points: 7 }]));
            let spectrum = Run::open(&source, "a.mzML").unwrap().spectrum(&source, 0).unwrap();
            let near = |a: &[f64], b: &[f64], error: f64| {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= error * b.abs().max(1.0))
            };
            assert!(near(&spectrum.x, &MZ, *mz_error), "{mz_packing}: {:?}", spectrum.x);
            assert!(near(&spectrum.intensity, &COUNTS, *error), "{packing}: {:?}", spectrum.intensity);
        }
    }
}

fn sample(folder: &str, file: &str) -> Vec<spectro_io::formats::mzml::Spectrum> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/mzml").join(folder);
    let source = spectro_io::source::open(&folder).unwrap();
    let run = Run::open(source.as_ref(), file).unwrap();
    assert_eq!(run.remarks, Vec::<String>::new());
    (0..run.spectra.len()).map(|index| run.spectrum(source.as_ref(), index).unwrap()).collect()
}

#[test]
fn files_of_other_writers() {
    let plain = sample("made-up-plain", "plain.mzML");
    assert_eq!(plain.len(), 6);
    assert_eq!((plain[3].info.ms_level, plain[3].x.as_slice()), (Some(2), &[110.0713, 138.0662, 195.0877][..]));
    for (folder, file, error) in [
        ("made-up-zlib-indexed", "zlib-indexed.mzML", 1e-12),
        ("made-up-numpress", "numpress.mzML", 2e-4),
        ("made-up-numpress-zlib", "numpress-zlib.mzML", 1e-8),
    ] {
        for (a, b) in sample(folder, file).iter().zip(&plain) {
            assert_eq!((&a.info.id, a.x.len()), (&b.info.id, b.x.len()), "{folder}");
            assert!(a.x.iter().zip(&b.x).all(|(a, b)| (a - b).abs() < 1e-6), "{folder}");
            assert!(a.intensity.iter().zip(&b.intensity).all(|(a, b)| (a - b).abs() <= error * b.max(1.0)), "{folder}");
        }
    }
    let urine = sample("sacurine-excerpt", "QC1_014-excerpt.mzML");
    assert_eq!(urine.iter().map(|s| s.x.len()).sum::<usize>(), 1410);
    assert!(urine.iter().all(|s| s.info.polarity == Some(Polarity::Negative) && s.info.centroided == Some(true)));
}

#[test]
fn an_unknown_packing_is_named() {
    let text = file(&[Made::new(1, 0.5, &MZ, &COUNTS)])
        .replace("accession=\"MS:1000574\" name=\"compression\"", "accession=\"MS:1003780\" name=\"zstd compression\"");
    let source = source("a.mzML", text);
    let find = &spectro_io::scan(&source).finds[0];
    let error = spectro_io::read(&source, find).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unsupported);
    assert!(error.message.contains("zstd compression"), "{error}");
}

#[test]
fn what_stands_before_the_damage_is_still_read() {
    let text = run_of_four();
    let third = text.match_indices("<spectrum ").nth(2).unwrap().0;
    let source = source("a.mzML", &text.as_bytes()[..third + 40]);
    let run = Run::open(&source, "a.mzML").unwrap();
    assert_eq!(run.spectra.len(), 2);
    assert!(run.remarks[0].contains("2 of 4 spectra"), "{:?}", run.remarks);
    assert_eq!(run.spectrum(&source, 1).unwrap().intensity, [5000.0, 1.0]);
    let find = &spectro_io::scan(&source).finds[0];
    assert!(spectro_io::read(&source, find).unwrap().remarks.iter().any(|r| r.contains("damaged")));
}

#[test]
fn hostile_files_are_refused() {
    let good = run_of_four();
    let entity = good.replace(
        "<indexedmzML>",
        "<!DOCTYPE x [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;&a;\"><!ENTITY c SYSTEM \"file:///etc/passwd\">]>\n<indexedmzML>",
    );
    let deep = good.replace("<run ", &("<x>".repeat(5000) + "<run "));
    for text in [entity, deep] {
        let source = source("a.mzML", text);
        assert_eq!(Run::open(&source, "a.mzML").unwrap_err().kind, ErrorKind::Hostile);
        let find = &spectro_io::scan(&source).finds[0];
        assert!(matches!(&find.status, FindStatus::Damaged { error } if error.kind == ErrorKind::Hostile));
    }

    // A few kilobytes that unpack to 80 megabytes, and a text without end.
    let limits = Limits { points: 1 << 16, ..Limits::default() };
    let zeros = base64(&zlib(&vec![0u8; 80 << 20]));
    let arrays = array("MS:1000514", F64, ZLIB, &zeros) + &array("MS:1000515", F64, ZLIB, &zeros);
    let bomb = file(&[Made { level: 1, minutes: 1.0, arrays, points: 7 }]);
    let source = source("a.mzML", bomb).with_limits(limits);
    let find = &spectro_io::scan(&source).finds[0];
    assert_eq!(spectro_io::read(&source, find).unwrap_err().kind, ErrorKind::TooLarge);
    let endless = good.replacen("<binary>", &("<binary>".to_owned() + &"A".repeat(4 << 20)), 1);
    let source = self::source("a.mzML", endless).with_limits(limits);
    assert!(Run::open(&source, "a.mzML").unwrap_err().message.contains("larger than this program reads"));
}

#[test]
fn other_files_are_told_apart() {
    let finds = |name: &str, text: &str| spectro_io::scan(&source(name, text)).finds;
    assert!(finds("a.xml", "<?xml version=\"1.0\"?><nothing/>").is_empty());
    assert_eq!(finds("a.xml", &run_of_four()).len(), 2);
    let refused = |name: &str, text: &str| match &finds(name, text)[0].status {
        FindStatus::Damaged { error } => error.clone(),
        status => panic!("{status:?}"),
    };
    assert_eq!(refused("a.mzML", "nothing").kind, ErrorKind::Malformed);
    let draft = refused("a.mzML", &run_of_four().replace("version=\"1.1.0\"", "version=\"0.99.1\""));
    assert!(draft.kind == ErrorKind::Unsupported && draft.message.contains("draft"));
    let none = "<mzML version=\"1.1.0\"><run id=\"r\"><chromatogramList count=\"1\"></chromatogramList></run></mzML>";
    assert!(refused("a.mzML", none).message.contains("no spectra"));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// Bytes overwritten, numbers replaced, pieces removed or repeated: an answer or an error, never a crash.
    #[test]
    fn damaged_files_never_crash(
        damages in prop::collection::vec((any::<prop::sample::Index>(), 0u8..4, any::<[u8; 6]>(), 1usize..300), 1..6),
    ) {
        let mut bytes = run_of_four().into_bytes();
        for (at, what, new, len) in damages {
            let at = at.index(bytes.len());
            let end = (at + len).min(bytes.len());
            match what {
                0 => bytes[at..].iter_mut().zip(new).for_each(|(old, new)| *old = new),
                1 => {
                    let digits = bytes[at..].iter().take_while(|b| b.is_ascii_digit()).count();
                    bytes.splice(at..at + digits, *b"99999999999999999999");
                }
                2 => drop(bytes.drain(at..end)),
                _ => {
                    let piece = bytes[at..end].to_vec();
                    bytes.splice(at..at, piece);
                }
            }
            if bytes.is_empty() {
                break;
            }
        }
        let limits = Limits { points: 1 << 16, ..Limits::default() };
        let source = source("a.mzML", bytes).with_limits(limits);
        for find in spectro_io::scan(&source).finds {
            for part in [find.part.as_str(), "spectrum 3"] {
                if let Ok(data) = spectro_io::read(&source, &with_part(&find, part)) {
                    prop_assert!(data.is_consistent() && data.block.re.len() <= limits.points);
                }
            }
        }
        if let Ok(run) = Run::open(&source, "a.mzML") {
            for index in 0..run.spectra.len().min(6) {
                let _ = run.spectrum(&source, index);
            }
        }
    }
}
