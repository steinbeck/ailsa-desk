//! Reads the real samples in `tests/data` and compares with values taken from the unshortened files by nmrglue.

#![allow(clippy::unwrap_used, clippy::panic, clippy::float_cmp, clippy::indexing_slicing)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]

use spectro_io::source::MemorySource;
use spectro_io::{Dataset, Domain, Encoding2D, ExperimentKind, Find, Format, Unit};
use std::path::Path;

fn open(sample: &str) -> Vec<(Find, Dataset)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(sample);
    let source = spectro_io::source::open(&path).unwrap();
    let finds = spectro_io::scan(source.as_ref()).finds;
    finds.into_iter().map(|f| (f.clone(), spectro_io::read(source.as_ref(), &f).unwrap())).collect()
}

fn only(sample: &str) -> (Find, Dataset) {
    let mut all = open(sample);
    assert_eq!(all.len(), 1, "{sample}");
    all.remove(0)
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn largest(values: &[f64]) -> usize {
    (0..values.len()).max_by(|&a, &b| values[a].total_cmp(&values[b])).unwrap()
}

#[test]
fn bruker_fid_of_an_old_console() {
    let (find, data) = only("bruker/xwinnmr-fid");
    assert_eq!((find.path.as_str(), find.part.as_str(), find.domain), ("1", "fid", Domain::Time));
    assert_eq!(data.experiment.kind, ExperimentKind::Proton);
    assert_eq!(data.experiment.title.as_deref(), Some("1H BBI"));
    assert_eq!(data.experiment.date.as_deref(), Some("2005-11-21T13:38:34Z"));
    assert_eq!(data.shape(), [1024]);
    assert_eq!((data.block.re[1000], data.block.im.unwrap()[1000]), (-62_880.0 / 4.0, -137_443.0 / 4.0));
    let axis = &data.axes[0];
    assert_eq!(axis.group_delay, Some(61.020_833_333_333_336));
    assert!(close(axis.centre_ppm.unwrap(), 7.5, 1e-3));
    assert!(close(axis.step, 1.0 / 4_789.272, 1e-9));
    assert_eq!(axis.nucleus.as_deref(), Some("1H"));
}

#[test]
fn bruker_with_non_uniform_sampling() {
    let (_, data) = only("bruker/nus-hsqc");
    assert_eq!((data.experiment.kind, data.experiment.edited), (ExperimentKind::Hsqc, Some(true)));
    assert!(data.experiment.non_uniform);
    assert_eq!(data.shape(), [32, 125]);
    let indirect = &data.axes[0];
    assert_eq!(indirect.encoding, Some(Encoding2D::EchoAntiecho));
    assert_eq!(indirect.nucleus.as_deref(), Some("13C"));
    assert!(close(indirect.centre_ppm.unwrap(), 75.0, 1e-3));
    let sampling = indirect.sampling.as_ref().unwrap();
    assert_eq!((sampling.grid, sampling.positions.len()), (64, 16));
    assert_eq!(sampling.positions[..4], [0, 22, 58, 56]);
    let last = data.block.re.len() - 1;
    assert_eq!((data.block.re[last], data.block.im.unwrap()[last]), (4331.0 / 64.0, -1409.0 / 64.0));
}

#[test]
fn bruker_processed_in_two_dimensions() {
    let (find, data) = only("bruker/hsqc-cut");
    assert_eq!((find.part.as_str(), find.dimensions), ("pdata/1", 2));
    assert_eq!(data.shape(), [64, 64]);
    let top = largest(&data.block.re);
    assert_eq!((top / 64, top % 64), (20, 40));
    assert_eq!(data.block.re[top], 289_627_587.0 / 64.0);
    assert!(close(data.axes[0].value(20.0), 33.681_34, 1e-4));
    assert!(close(data.axes[1].value(40.0), 3.865_29, 1e-5));
    assert_eq!(data.axes.iter().map(|a| a.unit).collect::<Vec<_>>(), [Unit::Ppm, Unit::Ppm]);
}

/// Another content for a file of this name, or `gone`.
type Change<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// The same spectrum with and without what was saved about its indirect dimension. The editor says "not transformed", an offset
/// 100 ppm away, and tiles the matrix does not have.
#[test]
fn bruker_without_the_parameters_of_the_indirect_dimension() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bruker/hmbc-columns");
    let read = |change: Change| {
        let files = ["acqus", "acqu2s", "pdata/1/2rr", "pdata/1/procs", "pdata/1/proc2s", "pdata/1/proc2"];
        let files = files.map(|name| (format!("5/{name}"), std::fs::read(root.join("5").join(name)).unwrap()));
        let files = files.into_iter().filter_map(|(path, whole)| match path.rsplit('/').next().and_then(change) {
            Some(other) if other == b"gone" => None,
            Some(other) => Some((path, other)),
            None => Some((path, whole)),
        });
        let source = MemorySource::new("test", files);
        spectro_io::read(&source, &spectro_io::scan(&source).finds[0])
    };
    let whole = read(&|_| None).unwrap();
    assert!(whole.remarks.is_empty(), "{:?}", whole.remarks);
    let axis = &whole.axes[0];
    let top = largest(&whole.block.re) / 32;
    let without: [(&str, Change); 3] = [
        ("missing", &|name| (name == "proc2s").then(|| b"gone".to_vec())),
        ("empty", &|name| (name == "proc2s").then(Vec::new)),
        ("nothing at all", &|name| name.starts_with("proc2").then(|| b"gone".to_vec())),
    ];
    for (how, change) in without {
        let data = read(change).unwrap();
        let found = &data.axes[0];
        assert_eq!(data.block.re, whole.block.re, "{how}");
        assert_eq!((found.unit, found.nucleus.as_deref(), found.size), (Unit::Ppm, Some("13C"), 256), "{how}");
        for row in [0.0, top as f64, 255.0] {
            let (was, is) = (axis.value(row), found.value(row));
            assert!(close(is, was, 0.5), "{how}: row {row} at {is} ppm instead of {was}");
        }
        assert!(data.remarks.iter().any(|r| r.contains("(proc2s) are missing")), "{how}: {:?}", data.remarks);
        assert!(!data.remarks.iter().any(|r| r.contains("only the direct dimension")), "{how}: {:?}", data.remarks);
    }
    // What was saved counts: here the rows really are increments.
    let saved = std::fs::read_to_string(root.join("5/pdata/1/proc2s")).unwrap().replace("FT_mod= 6", "FT_mod= 0");
    let increments = read(&|name| (name == "proc2s").then(|| saved.clone().into_bytes())).unwrap();
    assert_eq!(increments.axes[0].unit, Unit::Rows);
    // In a matrix stored in tiles nobody could tell which value belongs where.
    let tiled = std::fs::read_to_string(root.join("5/pdata/1/procs")).unwrap().replace("XDIM= 32", "XDIM= 16");
    let refused = read(&|name| match name {
        "procs" => Some(tiled.clone().into_bytes()),
        "proc2s" => Some(b"gone".to_vec()),
        _ => None,
    });
    assert!(refused.unwrap_err().message.contains("the order of the values"));
}

#[test]
fn bruker_processing_parameters_of_the_vendor() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bruker/noesy-states-tppi");
    let source = spectro_io::source::open(&path).unwrap();
    let find = spectro_io::scan(source.as_ref()).finds.remove(0);
    let [indirect, direct] = &spectro_io::formats::bruker::processing(source.as_ref(), &find)[..] else { panic!() };
    assert_eq!((indirect.si, direct.si), (Some(256), Some(1024)));
    assert_eq!((indirect.mc2, indirect.wdw, direct.wdw), (Some(4), Some(4), Some(1)));
    // No parameters, no guess.
    let find = Find { path: "nowhere".to_owned(), ..find };
    assert!(spectro_io::formats::bruker::processing(source.as_ref(), &find).is_empty());
}

#[test]
fn bruker_series_in_floating_point_numbers() {
    let (_, data) = only("bruker/t1-doubles");
    assert_eq!(data.experiment.kind, ExperimentKind::Other2d);
    assert_eq!(data.shape(), [10, 50]);
    // A series of delays has no second frequency.
    assert_eq!((data.axes[0].unit, data.axes[0].encoding), (Unit::Rows, None));
    let im = data.block.im.unwrap();
    assert_eq!((data.block.re[0], im[0]), (0.4375, 2.21875));
    assert_eq!((data.block.re[499], im[499]), (-6_240.671_875, -21_706.648_437_5));
}

#[test]
fn jcamp_from_topspin() {
    let (_, data) = only("jcamp/bruker-1d");
    assert_eq!(data.shape(), [1483]);
    let im = data.block.im.as_ref().unwrap();
    assert_eq!((data.block.re[0], data.block.re[1482]), (-2627.0, -6157.0));
    assert_eq!((im[0], im[1482]), (-421_180.0, -72_250.0));
    assert_eq!(largest(&data.block.re), 392);
    assert!(close(data.axes[0].first, -3.637_002_6, 1e-6));
    assert_eq!(data.remarks, Vec::<String>::new());
}

#[test]
fn jcamp_matrix_cut_down_to_some_rows() {
    let (find, data) = only("jcamp/bruker-2d-cut");
    assert_eq!((find.dimensions, data.experiment.kind), (2, ExperimentKind::Cosy));
    assert_eq!(data.shape(), [6, 1024]);
    let row = &data.block.re[3 * 1024..4 * 1024];
    assert_eq!((largest(row), row[940]), (940, 424_898_800.0));
    assert_eq!((row[0], row[1023]), (331.0, -555.0));
    // The strongest signal of a COSY lies on the diagonal.
    assert!(close(data.axes[0].value(3.0), data.axes[1].value(940.0), 0.5 * data.axes[1].step.abs()));
    assert!(data.remarks.iter().any(|r| r.contains("6 of 1024 rows")), "{:?}", data.remarks);
}

#[test]
fn jcamp_with_spectrum_and_list_of_peaks() {
    let all = open("jcamp/mestrelab-link");
    let [(first, spectrum), (second, peaks)] = &all[..] else { panic!("{} finds", all.len()) };
    assert_eq!((first.part.as_str(), second.part.as_str()), ("block 1", "block 2"));
    assert_eq!(first.group, second.group);
    assert_eq!(spectrum.shape(), [3184]);
    assert_eq!(largest(&spectrum.block.re), 886);
    assert!(close(spectrum.block.re[886], 21_384.0 * 0.046_309_568, 1e-3));
    let positions = peaks.x.as_ref().unwrap();
    assert_eq!(positions.len(), 13);
    assert!(close(positions[0], 22.661_666, 1e-6));
    assert!(peaks.experiment.basis.contains("list of peaks"));
    // Each isolated peak of the list is a maximum of the spectrum.
    for peak in [0, 1, 12] {
        let expected = spectrum.axes[0].index(positions[peak]);
        let start = expected.round() as usize - 10;
        let found = start + largest(&spectrum.block.re[start..start + 21]);
        assert!((found as f64 - expected).abs() <= 1.0, "{found} {expected}");
    }
}

#[test]
fn jcamp_from_a_benchtop_console() {
    let (_, data) = only("jcamp/magritek-fid");
    assert_eq!(data.shape(), [1026]);
    assert_eq!(data.experiment.solvent.as_deref(), Some("Methanol"));
    // The file has the sense of rotation turned round, so the imaginary part changes its sign.
    assert_eq!((data.block.re[0], data.block.im.unwrap()[0]), (744.425_668, 38.019_876));
    assert_eq!(data.remarks.len(), 1);
    assert!(data.remarks[0].contains("REVERSE"));
    let axis = &data.axes[0];
    assert!(close(axis.step, 2e-4, 1e-12) && close(axis.width_hz.unwrap(), 5000.0, 1e-6));
    assert!(close(axis.centre_ppm.unwrap(), 4.74, 1e-3));
}

#[test]
fn a_measurement_converted_from_varian_is_one_measurement() {
    // TopSpin leaves the parameters of the original (procpar) beside those of the processed spectrum.
    let (find, data) = only("bruker/curcumin-converted");
    assert_eq!((find.format, find.path.as_str(), find.part.as_str()), (Format::Bruker, "2", "fid"));
    assert_eq!((data.shape(), data.axes[0].nucleus.as_deref()), (vec![1024], Some("13C")));
}

#[test]
fn jcamp_infrared() {
    let (_, data) = only("jcamp/infrared");
    assert_eq!(data.experiment.kind, ExperimentKind::Infrared);
    assert_eq!((data.shape(), data.axes[0].unit), (vec![416], Unit::PerCentimetre));
    assert!(close(data.axes[0].first, 649.8934, 1e-9));
    assert!(close(data.block.re[0], 0.9478, 1e-12));
    assert_eq!(data.remarks, ["vertical axis: transmittance"]);
}

/// Real spectra of both byte orders without what was saved about their numbers. Whatever the editor says about order and type,
/// the values are those of the file; only their common factor is unknown.
#[test]
fn bruker_numbers_whose_order_was_not_saved() {
    for (sample, saved, editor, data) in [
        ("processed-big-endian/1", "pdata/1/procs", "pdata/1/proc", "pdata/1/1r"),
        ("processed-little-endian/1", "pdata/1/procs", "pdata/1/proc", "pdata/1/1r"),
        ("hmbc-columns/5", "pdata/1/procs", "pdata/1/proc", "pdata/1/2rr"),
        ("xwinnmr-fid/1", "acqus", "acqu", "fid"),
        ("nus-hsqc/21", "acqus", "acqu", "ser"),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bruker").join(sample);
        let text = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        let read = |parameters: (&str, String)| {
            let others = ["acqus", "acqu2s", "pdata/1/procs", "pdata/1/proc2s", data];
            let others = others.into_iter().filter(|name| *name != saved && root.join(name).exists());
            let mut files: Vec<_> =
                others.map(|name| (format!("1/{name}"), std::fs::read(root.join(name)).unwrap())).collect();
            files.push((format!("1/{}", parameters.0), parameters.1.into_bytes()));
            let source = MemorySource::new("test", files);
            let find = spectro_io::scan(&source).finds.into_iter().find(|f| data.starts_with(&f.part)).unwrap();
            spectro_io::read(&source, &find).unwrap()
        };
        let whole = read((saved, text(saved)));
        let (order, kind) = if saved == "acqus" { ("BYTORDA", "DTYPA") } else { ("BYTORDP", "DTYPP") };
        for (big, double) in [("0", "0"), ("1", "0"), ("0", "2")] {
            let mut lines: Vec<String> = text(saved).lines().map(str::to_owned).collect();
            lines.retain(|l| ![order, kind].iter().any(|n| l.starts_with(&format!("##${n}="))));
            lines.splice(1..1, [format!("##${order}= {big}"), format!("##${kind}= {double}")]);
            let found = read((editor, lines.join("\n")));
            let factor = whole.block.re[largest(&whole.block.re)] / found.block.re[largest(&found.block.re)];
            assert_eq!(factor.log2().fract(), 0.0, "{sample}, editor {big} {double}: {factor}");
            let same = found.block.re.iter().zip(&whole.block.re).all(|(is, was)| is * factor == *was);
            assert!(same && found.block.re.len() == whole.block.re.len(), "{sample}, editor {big} {double}");
            assert!(found.remarks.iter().any(|r| r.contains("found from the values")), "{:?}", found.remarks);
        }
    }
}

/// A real UV/Vis spectrum in JCAMP-DX: UTF-16, one pair of numbers in each line under the label for ordinates. The second block
/// is the variance of the same measurement.
#[test]
fn jcamp_ultraviolet() {
    let all = open("jcamp/uv-chemstation");
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|(find, data)| {
        (find.group.as_str(), data.experiment.kind) == ("BM_CLEAN_GLASS.TXT#1", ExperimentKind::UvVis)
    }));
    // Read here once more, line by line.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jcamp/uv-chemstation/BM_CLEAN_GLASS.TXT");
    let units: Vec<u16> =
        std::fs::read(path).unwrap()[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let text = String::from_utf16(&units).unwrap();
    let pairs = text.lines().filter_map(|l| l.split_once(' '));
    let pairs: Vec<(f64, f64)> = pairs.filter_map(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).collect();
    for (part, (_, data)) in all.iter().enumerate() {
        let pairs = &pairs[part * 911..(part + 1) * 911];
        assert!(data.block.re.iter().zip(pairs).all(|(is, (_, was))| is == was));
        let axis = &data.axes[0];
        assert_eq!((axis.unit, axis.size), (Unit::Nanometre, 911));
        assert!((0..911).all(|i| close(axis.value(i as f64), pairs[i].0, 1e-9)));
    }
    assert!(all[0].1.remarks[0].contains("absorbance") && all[1].1.remarks[0].contains("variance"));
}
