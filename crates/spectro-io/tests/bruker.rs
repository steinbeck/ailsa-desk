//! Bruker folders with one property each, made up here.

#![allow(clippy::unwrap_used, clippy::panic, clippy::float_cmp, clippy::indexing_slicing)]

use spectro_io::source::MemorySource;
use spectro_io::{Dataset, Encoding2D, ErrorKind, ExperimentKind, FindStatus, Unit};

const ACQUS: &str = "##TITLE= Parameter file\n##$AQ_mod= 3\n##$BF1= 400\n##$BYTORDA= 0\n##$DTYPA= 0\n##$NC= -1\n\
    ##$NUC1= <1H>\n##$PULPROG= <zg30>\n##$SFO1= 400.002\n##$SOLVENT= <CDCl3>\n##$SW_h= 4000\n##$TD= 8\n##$PARMODE= 0\n##END=\n";
const ACQU2S: &str = "##$BF1= 100\n##$FnMODE= 6\n##$NUC1= <13C>\n##$SFO1= 100.01\n##$SW_h= 20000\n##$TD= 4\n##END=\n";
const PROCS: &str = "##$BYTORDP= 0\n##$DTYPP= 0\n##$NC_proc= 1\n##$OFFSET= 10\n##$SF= 400\n##$SI= 8\n##$SW_p= 4000\n##$XDIM= 0\n##END=\n";
const PROC2S: &str = "##$OFFSET= 200\n##$SF= 100\n##$SI= 4\n##$SW_p= 20000\n##$XDIM= 0\n##$MC2= 5\n##END=\n";

fn with(text: &str, changes: &[(&str, &str)]) -> Vec<u8> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (name, value) in changes {
        let start = format!("##${name}=");
        lines.retain(|l| !l.starts_with(&start));
        if !value.is_empty() {
            lines.insert(1, format!("{start} {value}"));
        }
    }
    lines.join("\n").into_bytes()
}

fn ints(values: impl IntoIterator<Item = i32>) -> Vec<u8> {
    values.into_iter().flat_map(i32::to_le_bytes).collect()
}

fn source(files: Vec<(&str, Vec<u8>)>) -> MemorySource {
    MemorySource::new("test", files.into_iter().map(|(n, b)| (n.to_owned(), b)))
}

fn read_first(source: &MemorySource) -> Dataset {
    let finds = spectro_io::scan(source).finds;
    spectro_io::read(source, &finds[0]).unwrap()
}

const HSQC: &[(&str, &str)] = &[("PULPROG", "<hsqcetgp>"), ("PARMODE", "1")];

/// Four rows of eight values, each filled up to 1024 bytes.
fn ser(rows: usize, values: usize) -> Vec<u8> {
    let row = |r: usize| (0..256).map(move |i| if i < values { i32::try_from(10 * r + i + 1).unwrap() } else { 0 });
    ints((0..rows).flat_map(row))
}

#[test]
fn the_source_may_be_opened_at_every_level() {
    let files = |prefix: &str| {
        let name = |n: &str| if prefix.is_empty() { n.to_owned() } else { format!("{prefix}/{n}") };
        MemorySource::new(
            "test",
            [
                (name("acqus"), ACQUS.into()),
                (name("fid"), ints(0..8)),
                (name("pdata/1/procs"), PROCS.into()),
                (name("pdata/1/1r"), ints(0..8)),
                (name("pdata/10/procs"), PROCS.into()),
                (name("pdata/10/1r"), ints(0..8)),
                (name("pdata/2/procs"), PROCS.into()),
                (name("pdata/2/1r"), ints(0..8)),
            ],
        )
    };
    for folder in ["", "10", "sample/10", "some/where/name without number"] {
        let source = files(folder);
        let scan = spectro_io::scan(&source);
        let parts: Vec<_> = scan.finds.iter().map(|f| f.part.as_str()).collect();
        assert_eq!(parts, ["pdata/1", "pdata/2", "pdata/10", "fid"], "{folder:?}");
        assert!(scan.finds.iter().all(|f| f.path == folder && f.group == folder && f.status == FindStatus::Readable));
        assert!(scan.ignored.is_empty());
        assert_eq!(read_first(&source).experiment.solvent.as_deref(), Some("CDCl3"));
    }
    // Only the processed spectrum: the axis is complete, the rest unknown.
    for (procs, r) in [("procs", "1r"), ("1/procs", "1/1r"), ("pdata/1/procs", "pdata/1/1r")] {
        let source = source(vec![(procs, PROCS.into()), (r, ints(0..8))]);
        let data = read_first(&source);
        assert_eq!((data.axes[0].first, data.axes[0].unit), (10.0, Unit::Ppm));
        assert!(data.remarks.iter().any(|r| r.contains("acqus")));
    }
}

#[test]
fn values_are_scaled_and_axes_placed() {
    let source = source(vec![
        ("acqus", ACQUS.into()),
        ("fid", ints(0..8)),
        ("pdata/1/procs", PROCS.into()),
        ("pdata/1/1r", ints(0..8)),
    ]);
    let finds = spectro_io::scan(&source).finds;
    let spectrum = spectro_io::read(&source, &finds[0]).unwrap();
    assert_eq!(spectrum.block.re, [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0]);
    assert_eq!((spectrum.axes[0].first, spectrum.axes[0].step), (10.0, -1.25));
    let fid = spectro_io::read(&source, &finds[1]).unwrap();
    assert_eq!(
        (&fid.block.re[..], fid.block.im.as_deref().unwrap()),
        (&[0.0, 1.0, 2.0, 3.0][..], &[0.5, 1.5, 2.5, 3.5][..])
    );
    assert!((fid.axes[0].centre_ppm.unwrap() - 5.0).abs() < 1e-6);
    assert_eq!(fid.axes[0].step, 1.0 / 4000.0);
}

#[test]
fn byte_order_number_type_and_positive_exponents() {
    let acqus = with(ACQUS, &[("BYTORDA", "1"), ("NC", "15")]);
    let bytes = (0..8i32).flat_map(i32::to_be_bytes).collect();
    assert_eq!(read_first(&source(vec![("acqus", acqus), ("fid", bytes)])).block.re, [0.0, 2.0, 4.0, 6.0]);
    let acqus = with(ACQUS, &[("DTYPA", "2"), ("NC", "0")]);
    let bytes = [0.5, f64::NAN, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0].into_iter().flat_map(f64::to_le_bytes).collect();
    let data = read_first(&source(vec![("acqus", acqus), ("fid", bytes)]));
    assert_eq!(data.block.re, [0.5, 1.5, 2.5, 3.5]);
    assert_eq!(data.block.im.unwrap()[0], 0.0);
    assert!(data.remarks[0].contains("1 values"));
    let acqus = with(ACQUS, &[("AQ_mod", "2")]);
    let data = read_first(&source(vec![("acqus", acqus), ("fid", ints(0..8))]));
    assert_eq!((&data.block.im, data.axes[0].step), (&None, 1.0 / 8000.0));
    assert_eq!(data.axes[0].encoding, Some(Encoding2D::Qsec));
    // A single detector: spectro-dsp refuses such data instead of guessing, and relies on this statement.
    let acqus = with(ACQUS, &[("AQ_mod", "0")]);
    let data = read_first(&source(vec![("acqus", acqus), ("fid", ints(0..8))]));
    assert_eq!((data.block.im, data.axes[0].encoding), (None, Some(Encoding2D::Qf)));
}

#[test]
fn a_fid_that_ends_early_is_read_with_a_remark() {
    let data = read_first(&source(vec![("acqus", with(ACQUS, &[("TD", "4096")])), ("fid", ints(0..7))]));
    assert_eq!(data.shape(), [3]);
    assert!(data.remarks[0].contains("7 of 4096"), "{:?}", data.remarks);
}

#[test]
fn rows_of_raw_data() {
    let data = read_first(&source(vec![("acqus", with(ACQUS, HSQC)), ("acqu2s", ACQU2S.into()), ("ser", ser(4, 8))]));
    assert_eq!(data.experiment.kind, ExperimentKind::Hsqc);
    assert_eq!(data.shape(), [4, 4]);
    assert_eq!(data.block.re[4..8], [5.5, 6.5, 7.5, 8.5]);
    let axis = &data.axes[0];
    assert_eq!((axis.encoding, axis.nucleus.as_deref()), (Some(Encoding2D::EchoAntiecho), Some("13C")));
    // Two rows belong to one evolution time of 1/20000 s.
    assert_eq!(axis.step, 1.0 / 40_000.0);
    assert!((axis.centre_ppm.unwrap() - 100.0).abs() < 1e-6);
}

#[test]
fn aborted_measurements_keep_what_was_recorded() {
    // The file was created in full length, but only the first three of eight rows were recorded.
    let mut bytes = ser(3, 8);
    bytes.resize(8 * 1024, 0);
    let acqu2s = with(ACQU2S, &[("TD", "8")]);
    let data = read_first(&source(vec![("acqus", with(ACQUS, HSQC)), ("acqu2s", acqu2s.clone()), ("ser", bytes)]));
    assert_eq!(data.shape(), [4, 4]);
    assert!(data.remarks[0].contains("4 of 8"), "{:?}", data.remarks);
    // The file itself ends early.
    let data = read_first(&source(vec![("acqus", with(ACQUS, HSQC)), ("acqu2s", acqu2s), ("ser", ser(5, 8))]));
    assert_eq!(data.shape(), [4, 4]);
    assert!(data.remarks[0].contains("5 of 8"), "{:?}", data.remarks);
}

#[test]
fn encoding_from_processing_if_the_measurement_does_not_say() {
    let acqu2s = with(ACQU2S, &[("FnMODE", "0")]);
    let data = read_first(&source(vec![
        ("acqus", with(ACQUS, HSQC)),
        ("acqu2s", acqu2s),
        ("ser", ser(4, 8)),
        ("pdata/1/proc2s", PROC2S.into()),
    ]));
    assert_eq!(data.axes[0].encoding, Some(Encoding2D::EchoAntiecho));
    assert!(data.remarks[0].contains("MC2"));
}

#[test]
fn leftovers_in_the_parameters_do_not_move_the_axes() {
    // TopSpin does not always update SW_h of the indirect dimension; SW in ppm is right.
    let acqu2s = with(ACQU2S, &[("SW_h", "2000"), ("SW", "200")]);
    // Processed with the reference frequency of another spectrometer.
    let procs = with(PROCS, &[("SF", "500.18"), ("OFFSET", "-200000")]);
    let files = vec![
        ("acqus", with(ACQUS, HSQC)),
        ("acqu2s", acqu2s),
        ("ser", ser(4, 8)),
        ("pdata/1/procs", procs),
        ("pdata/1/proc2s", PROC2S.into()),
        ("pdata/1/2rr", ints(0..32)),
    ];
    let source = source(files);
    let finds = spectro_io::scan(&source).finds;
    let raw = spectro_io::read(&source, &finds[1]).unwrap();
    assert_eq!(raw.axes[0].width_hz, Some(200.0 * 100.01));
    let processed = spectro_io::read(&source, &finds[0]).unwrap();
    assert!((processed.axes[1].first - 10.0).abs() < 1e-3, "{}", processed.axes[1].first);
    assert_eq!(processed.axes[1].reference_mhz, Some(400.0));
    assert!(processed.remarks[0].contains("OFFSET"));
}

#[test]
fn a_leftover_list_is_no_non_uniform_sampling() {
    let files = |kind: &str| {
        let mut changes = HSQC.to_vec();
        changes.push(("FnTYPE", kind));
        let list = b"0\n5\n".to_vec();
        let acqu2s = with(ACQU2S, &[("NusTD", "16")]);
        source(vec![("acqus", with(ACQUS, &changes)), ("acqu2s", acqu2s), ("ser", ser(4, 8)), ("nuslist", list)])
    };
    let uniform = read_first(&files("0"));
    assert!(!uniform.experiment.non_uniform && uniform.axes[0].sampling.is_none());
    let sampled = read_first(&files("2"));
    let sampling = sampled.axes[0].sampling.as_ref().unwrap();
    assert_eq!((sampling.grid, &sampling.positions[..]), (8, &[0, 5][..]));
}

#[test]
fn tiles_are_put_together() {
    // Spectrum of 4 x 8 points in tiles of 2 x 4; each value says where it belongs.
    let mut stored = Vec::new();
    for (top, left) in [(0, 0), (0, 4), (2, 0), (2, 4)] {
        for row in top..top + 2 {
            stored.extend((left..left + 4).map(|column| 10 * row + column));
        }
    }
    let files = |tile: &str| {
        source(vec![
            ("acqus", with(ACQUS, HSQC)),
            ("acqu2s", ACQU2S.into()),
            ("pdata/1/procs", with(PROCS, &[("XDIM", tile), ("NC_proc", "0")])),
            ("pdata/1/proc2s", with(PROC2S, &[("XDIM", "2")])),
            ("pdata/1/2rr", ints(stored.clone())),
            ("pdata/1/2ir", ints(stored.iter().map(|v| -v))),
        ])
    };
    let data = read_first(&files("4"));
    let expected: Vec<f64> = (0..4).flat_map(|r| (0..8).map(move |c| f64::from(10 * r + c))).collect();
    assert_eq!(data.block.re, expected);
    assert_eq!(data.block.im.unwrap()[9], -11.0);
    assert_eq!((data.axes[0].first, data.axes[0].step), (200.0, -50.0));
    let scan = spectro_io::scan(&files("3"));
    assert!(matches!(&scan.finds[0].status, FindStatus::Damaged { error } if error.message.contains("XDIM")));
}

#[test]
fn a_slice_of_a_matrix_is_not_a_proton_spectrum() {
    let source = source(vec![
        ("acqus", with(ACQUS, HSQC)),
        ("acqu2s", ACQU2S.into()),
        ("ser", ser(4, 8)),
        ("pdata/2/procs", PROCS.into()),
        ("pdata/2/1r", ints(0..8)),
    ]);
    let find = &spectro_io::scan(&source).finds[0];
    assert_eq!((find.dimensions, find.experiment.kind), (1, ExperimentKind::Other1d));
    assert!(find.experiment.basis.contains("slice or projection"));
}

#[test]
fn the_title_does_not_decide_what_was_measured() {
    let source = source(vec![
        ("1/acqus", with(ACQUS, &[("PULPROG", "<selnogp>")])),
        ("1/fid", ints(0..8)),
        ("1/pdata/1/title", b"1H standard\r\nzg30 in CDCl3\r\n".to_vec()),
    ]);
    let data = read_first(&source);
    assert_eq!(data.experiment.kind, ExperimentKind::Other1d);
    assert!(data.experiment.basis.contains("selnogp"));
    assert_eq!(data.experiment.title.as_deref(), Some("1H standard\nzg30 in CDCl3"));
}

#[test]
fn problems_are_explained() {
    let status = |files| match spectro_io::scan(&source(files)).finds.remove(0).status {
        FindStatus::Damaged { error } => error,
        other => panic!("{other:?}"),
    };
    let missing = status(vec![("7/acqus", ACQUS.into())]);
    assert_eq!((missing.kind, missing.path.as_str()), (ErrorKind::NotAccessible, "7/fid"));
    let short =
        status(vec![("7/acqus", ACQUS.into()), ("7/pdata/1/procs", PROCS.into()), ("7/pdata/1/1r", ints(0..7))]);
    assert_eq!(short.kind, ErrorKind::Truncated);
    let headless = status(vec![("7/fid", ints(0..8)), ("7/pulseprogram", b";zg".to_vec())]);
    assert!(headless.message.contains("acquisition parameters are missing"));
    let cube =
        status(vec![("7/acqus", with(ACQUS, &[("PARMODE", "2")])), ("7/acqu2s", ACQU2S.into()), ("7/ser", ser(4, 8))]);
    assert_eq!(cube.kind, ErrorKind::Unsupported);
    let absurd = with(PROCS, &[("SI", "2147483647")]);
    let large = status(vec![("7/acqus", ACQUS.into()), ("7/pdata/1/procs", absurd), ("7/pdata/1/1r", ints(0..8))]);
    assert_eq!(large.kind, ErrorKind::TooLarge);
}

#[test]
fn other_files_are_left_alone() {
    let varian =
        source(vec![("a.fid/fid", ints(0..8)), ("a.fid/procpar", b"x".to_vec()), ("notes.txt", b"x".to_vec())]);
    let finds = spectro_io::scan(&varian).finds;
    assert!(finds.iter().all(|f| f.format != spectro_io::Format::Bruker));
}

#[test]
fn capital_letters_in_file_names() {
    let source = source(vec![
        ("1/ACQUS", ACQUS.into()),
        ("1/FID", ints(0..8)),
        ("1/PDATA/1/PROCS", PROCS.into()),
        ("1/PDATA/1/1R", ints(0..8)),
    ]);
    let parts: Vec<_> = spectro_io::scan(&source).finds.into_iter().map(|f| (f.part, f.status)).collect();
    assert_eq!(parts, [("PDATA/1".to_owned(), FindStatus::Readable), ("fid".to_owned(), FindStatus::Readable)]);
}

/// `proc` holds what was set last, perhaps for another spectrum: an offset from there puts water at -5 ppm.
#[test]
fn the_axis_is_not_taken_from_the_settings_of_the_editor() {
    let elsewhere = [("OFFSET", "-20"), ("SF", "400.02"), ("SW_p", "8000")];
    let one = |name: &'static str, saved: Vec<u8>| {
        source(vec![
            ("1/acqus", ACQUS.into()),
            ("1/pdata/1/proc", with(PROCS, &elsewhere)),
            (name, saved),
            ("1/pdata/1/1r", ints(0..8)),
        ])
    };
    let axis = |data: &Dataset, d: usize| (data.axes[d].first, data.axes[d].step * data.axes[d].size as f64);
    for (name, saved) in [("1/pdata/1/procs", Vec::new()), ("1/pdata/1/title", b"no procs".to_vec())] {
        let data = read_first(&one(name, saved));
        let (first, width) = axis(&data, 0);
        assert!((first - 10.0).abs() < 1e-6 && (width + 10.0).abs() < 1e-6, "{name}: {first} {width}");
        assert!(data.remarks.iter().any(|r| r.contains("frequency of the transmitter")), "{:?}", data.remarks);
    }
    // Without the measurement there is nothing better than the editor, and that is said.
    let alone = read_first(&source(vec![("1/pdata/1/proc", PROCS.into()), ("1/pdata/1/1r", ints(0..8))]));
    assert!(alone.remarks.iter().any(|r| r.contains("settings of the editor")), "{:?}", alone.remarks);
    // What was saved with the spectrum counts, also beside other settings in the editor.
    assert_eq!(axis(&read_first(&one("1/pdata/1/procs", PROCS.into())), 0).0, 10.0);
    let other = with(PROCS, &[("OFFSET", "11")]);
    assert_eq!(axis(&read_first(&one("1/pdata/1/procs", other)), 0).0, 11.0);

    // Of a matrix the direct dimension may be missing as well: whole rows are read, tiles are not guessed.
    let turned = |rows: &str| {
        source(vec![
            ("1/acqus", with(ACQUS, HSQC)),
            ("1/acqu2s", ACQU2S.into()),
            ("1/pdata/1/proc", with(PROCS, &[("OFFSET", "-20"), ("XDIM", "4")])),
            ("1/pdata/1/proc2s", with(PROC2S, &[("XDIM", rows)])),
            ("1/pdata/1/2rr", ints(0..32)),
        ])
    };
    let whole = read_first(&turned("4"));
    assert!((whole.axes[1].first - 10.0).abs() < 1e-6 && whole.block.re[4] == 4.0, "{:?}", whole.axes[1]);
    let tiled = spectro_io::scan(&turned("2")).finds.remove(0);
    assert!(matches!(tiled.status, FindStatus::Damaged { .. }), "{:?}", tiled.status);

    // The indirect dimension in the same way.
    let plane = source(vec![
        ("1/acqus", with(ACQUS, HSQC)),
        ("1/acqu2s", with(ACQU2S, &[("SW", "200")])),
        ("1/pdata/1/procs", PROCS.into()),
        ("1/pdata/1/proc2", with(PROC2S, &[("OFFSET", "20")])),
        ("1/pdata/1/2rr", ints(0..32)),
    ]);
    let (first, width) = axis(&read_first(&plane), 0);
    assert!((first - 200.0).abs() < 0.02 && (width + 200.0).abs() < 0.03, "{first} {width}");
}

/// Floating-point numbers are recognised in either order, and what could be either is not read.
#[test]
fn numbers_that_do_not_tell_their_order_are_refused() {
    let folder = |values: Vec<u8>| {
        source(vec![
            ("1/acqus", ACQUS.into()),
            ("1/pdata/1/proc", with(PROCS, &[("BYTORDP", "1")])),
            ("1/pdata/1/1r", values),
        ])
    };
    let values = [0.5, -3.25, 1000.0, 7e5, -0.1, 12.0, 1.5e9, 3.0];
    let (little, big): (Vec<u8>, Vec<u8>) = (
        values.iter().flat_map(|v: &f64| v.to_le_bytes()).collect(),
        values.iter().flat_map(|v: &f64| v.to_be_bytes()).collect(),
    );
    for bytes in [little, big] {
        assert_eq!(read_first(&folder(bytes)).block.re, values);
    }
    // The same from both ends.
    let either =
        [0x0102_0201, 0x0304_0403, 0x1122_2211, 0x0506_0605, 0x0101_0101, 0x2233_3322, 0x0707_0707, 0x0102_0201];
    let find = spectro_io::scan(&folder(ints(either))).finds.remove(0);
    let FindStatus::Damaged { error } = find.status else { panic!("{:?}", find.status) };
    assert!(error.message.contains("the values do not tell"), "{}", error.message);
}
