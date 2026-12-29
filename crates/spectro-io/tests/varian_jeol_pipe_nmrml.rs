//! Values, axes and descriptions of the samples in `tests/data`, against numbers obtained with nmrglue 0.12, and variants of
//! these formats that are written here because no free sample of them is at hand.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use spectro_io::source::MemorySource;
use spectro_io::{Dataset, Domain, Encoding2D, ErrorKind, ExperimentKind, Find, FindStatus, Unit};
use std::path::Path;

fn sample(path: &str) -> Dataset {
    let source =
        spectro_io::source::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(path)).unwrap();
    let finds = spectro_io::scan(source.as_ref()).finds;
    assert_eq!(finds.len(), 1, "{finds:?}");
    let data = spectro_io::read(source.as_ref(), &finds[0]).unwrap();
    assert_eq!(data.experiment, finds[0].experiment);
    assert_eq!(data.dimensions(), usize::from(finds[0].dimensions));
    data
}

/// Real and imaginary part at a row and column.
fn at(data: &Dataset, row: usize, column: usize) -> (f64, f64) {
    let i = row * data.axes.last().unwrap().size + column;
    (data.block.re[i], data.block.im.as_ref().map_or(0.0, |im| im[i]))
}

fn assert_close(found: (f64, f64), expected: (f64, f64)) {
    let size = expected.0.hypot(expected.1);
    let off = (found.0 - expected.0).hypot(found.1 - expected.1);
    assert!(off <= 1e-6 * size, "{found:?} instead of {expected:?}");
}

fn assert_near(found: f64, expected: f64, tolerance: f64) {
    assert!((found - expected).abs() <= tolerance, "{found} instead of {expected}");
}

// --- Varian ---------------------------------------------------------------------------------------------------------------

#[test]
fn varian_2d_with_integers_from_a_home_made_sequence() {
    let data = sample("varian/ubiquitin-hsqc");
    assert_eq!(data.shape(), [32, 64]);
    // The sense of rotation is turned: imaginary parts have the opposite sign of what nmrglue returns.
    assert_close(at(&data, 0, 0), (-21757.0, 9952.0));
    assert_close(at(&data, 1, 1), (40495.0, 4568.0));
    assert_close(at(&data, 31, 63), (-534.0, -2049.0));
    let [f1, f2] = &data.axes[..] else { panic!() };
    // `refsource1` and `reffrq1` still name the proton channel; `axis` tells the truth.
    assert_eq!((f1.nucleus.as_deref(), f2.nucleus.as_deref()), (Some("15N"), Some("1H")));
    assert_eq!(f1.encoding, Some(Encoding2D::EchoAntiecho));
    assert_near(f1.centre_ppm.unwrap(), 117.8, 0.1); // stated in the script that came with the data
    assert_near(f1.step, 0.5 / 1650.02887551, 1e-12);
    assert_near(f2.centre_ppm.unwrap(), 7.2467, 1e-4);
    assert_near(f2.step, 1.0 / 4000.0, 1e-12);
    assert_eq!(data.experiment.kind, ExperimentKind::Hsqc);
    assert!(data.remarks.iter().any(|r| r.contains("calculated from the direct one")), "{:?}", data.remarks);
}

#[test]
fn varian_dept_with_floating_point_numbers() {
    let data = sample("varian/hygrophorone-dept");
    assert_eq!(data.shape(), [256]);
    assert_close(at(&data, 0, 0), (4768.331, -3853.6868));
    assert_close(at(&data, 0, 255), (-18605.842, 3660.6255));
    let axis = &data.axes[0];
    assert_eq!((axis.domain, axis.unit, axis.width_hz), (Domain::Time, Unit::Seconds, Some(25000.0)));
    assert_near(axis.centre_ppm.unwrap(), (100.5438351 - 100.532776222) / 100.532776222 * 1e6, 1e-3);
    let e = &data.experiment;
    assert_eq!(e.kind, ExperimentKind::Dept135);
    assert_eq!((e.solvent.as_deref(), e.scans, e.temperature_k), (Some("cdcl3"), Some(240), Some(298.15)));
    assert_eq!(e.date.as_deref(), Some("2014-02-19T17:35:05"));
    assert_near(e.spectrometer_mhz.unwrap(), 399.86, 0.05);
}

/// A folder with 16-bit data: one block of 64 numbers per row, which counts up from the number of the row.
fn varian(rows: usize, parameters: &[(&str, &str)], recorded: usize) -> Vec<(String, Vec<u8>)> {
    let long = |n: usize| (n as i32).to_be_bytes();
    let mut fid = [long(rows), long(1), long(64), long(2), long(128), long(156), [0, 0, 0, 0x41], long(1)].concat();
    for row in 0..rows {
        let status = if row < recorded { 0x41 } else { 0 };
        fid.extend([0, 0, 0, status, 0, 0, 0, 0].iter().chain(&long(4)).chain(&[0; 16]));
        fid.extend((0..64).flat_map(|i| if row < recorded { ((row * 100 + i) as i16).to_be_bytes() } else { [0; 2] }));
    }
    let basic = [("seqfil", "\"s2pul\""), ("tn", "\"C13\""), ("dn", "\"H1\""), ("sw", "25000"), ("sfrq", "100.6")];
    let mut procpar = String::new();
    for (name, values) in basic.iter().filter(|(n, _)| parameters.iter().all(|(p, _)| p != n)).chain(parameters) {
        let kind = if values.starts_with('"') { 2 } else { 1 };
        let count = if kind == 2 { values.matches('"').count() / 2 } else { values.split(' ').count() };
        procpar += &format!("{name} 1 {kind} 0 0 0 2 1 0 1 64\n{count} {values}\n0 \n");
    }
    vec![("a.fid/fid".into(), fid), ("a.fid/procpar".into(), procpar.into_bytes())]
}

fn finds(files: &[(String, Vec<u8>)]) -> (MemorySource, Vec<Find>) {
    let source = MemorySource::new("memory", files.to_vec());
    let finds = spectro_io::scan(&source).finds;
    (source, finds)
}

#[test]
fn a_series_of_dept_spectra_becomes_single_spectra() {
    let (source, finds) = finds(&varian(
        4,
        &[("seqfil", "\"DEPT\""), ("array", "\"mult\""), ("arraydim", "4"), ("mult", "0.5 1 1 1.5")],
        4,
    ));
    let kinds: Vec<_> = finds.iter().map(|f| f.experiment.kind).collect();
    use ExperimentKind::*;
    assert_eq!(kinds, [Dept45, Dept90, Dept90, Dept135]);
    let last = spectro_io::read(&source, &finds[3]).unwrap();
    assert_eq!(last.shape(), [32]);
    assert_eq!(at(&last, 0, 1), (302.0, -303.0));
}

#[test]
fn other_series_stay_together() {
    let (source, finds) = finds(&varian(5, &[("array", "\"d2\""), ("arraydim", "5"), ("d2", "0 0.1 0.2 0.5 1")], 5));
    assert_eq!((finds.len(), finds[0].dimensions, finds[0].experiment.kind), (1, 2, ExperimentKind::Other2d));
    let data = spectro_io::read(&source, &finds[0]).unwrap();
    assert_eq!((data.shape(), data.axes[0].unit), (vec![5, 32], Unit::Rows));
    let said = data.remarks.iter().any(|r| r.contains("5 one-dimensional spectra, d2 changes"));
    assert!(said, "{:?}", data.remarks);
}

#[test]
fn a_varian_measurement_stopped_early_ends_with_the_last_complete_increment() {
    let parameters = [
        ("seqfil", "\"NOESY\""),
        ("tn", "\"H1\""),
        ("ni", "8"),
        ("sw1", "5000"),
        ("array", "\"phase\""),
        ("arraydim", "16"),
        ("phase", "1 2"),
        ("f1coef", "\"1 0 0 0 0 0 -1 0\""),
        ("axis", "\"pp\""),
    ];
    let (source, finds) = finds(&varian(16, &parameters, 7));
    let data = spectro_io::read(&source, &finds[0]).unwrap();
    assert_eq!((data.shape(), data.axes[0].encoding), (vec![6, 32], Some(Encoding2D::States)));
    assert_eq!(data.experiment.kind, ExperimentKind::Noesy);
    // The second row of a pair is negated, both are conjugated.
    assert_eq!((at(&data, 2, 0), at(&data, 3, 0)), ((200.0, -201.0), (-300.0, 301.0)));
    assert_eq!(
        data.remarks.iter().filter(|r| r.contains("7 of 16") || r.contains("one row instead of two")).count(),
        2
    );
    assert!(data.axes[0].centre_ppm.is_none());
}

#[test]
fn a_varian_file_cannot_make_the_reader_allocate_more_than_it_holds() {
    let mut files = varian(4, &[("array", "\"d2\""), ("d2", "0 1 2 3")], 4);
    // Two billion blocks. Found by fuzzing: a list of all promised rows took 15 GB.
    files[0].1[..4].copy_from_slice(&i32::MAX.to_be_bytes());
    let (source, finds) = finds(&files);
    let started = std::time::Instant::now();
    let data = spectro_io::read(&source, &finds[0]).unwrap();
    assert_eq!(data.shape(), [4, 32]);
    assert!(data.remarks.iter().any(|r| r.contains("4 of 2147483647 planned rows")), "{:?}", data.remarks);
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn varian_files_that_belong_together_are_asked_for() {
    let mut files = varian(1, &[], 1);
    let procpar = files.pop().unwrap();
    let (source, only_fid) = finds(&files);
    let FindStatus::Damaged { error } = &only_fid[0].status else { panic!("{only_fid:?}") };
    assert!(error.message.contains("procpar"), "{error}");
    assert_eq!(&spectro_io::read(&source, &only_fid[0]).unwrap_err(), error);
    let (_, only_parameters) = finds(&[procpar]);
    assert!(matches!(&only_parameters[0].status, FindStatus::Damaged { error } if error.message.contains("fid")));
}

#[test]
fn a_j_resolved_spectrum_has_couplings_and_no_shifts_in_the_indirect_dimension() {
    let varian_2d = varian(
        8,
        &[
            ("seqfil", "\"HOMO2DJ\""),
            ("tn", "\"H1\""),
            ("sfrq", "400"),
            ("reffrq", "399.998"),
            ("rfl", "10500"),
            ("ni", "8"),
            ("sw1", "50"),
            ("reffrq1", "399.998"),
            ("rfl1", "25"),
        ],
        8,
    );
    let (source, all) = finds(&varian_2d);
    let data = spectro_io::read(&source, &all[0]).unwrap();
    assert!(all[0].experiment.basis.contains("couplings"), "{}", all[0].experiment.basis);
    assert_eq!((data.axes[0].centre_ppm, data.axes[0].width_hz), (None, Some(50.0)));
    assert!(data.axes[1].centre_ppm.is_some());
    assert!(data.remarks.iter().all(|r| !r.contains("reference")), "{:?}", data.remarks);

    // The JEOL sample as if it were J-resolved; only the name in the program is changed, to the same length.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jeol/quercetin-cosy/cosy.jdf");
    let mut cosy = std::fs::read(path).unwrap();
    let at = cosy.windows(12).position(|w| w == b"cosy_pfg.jxp").unwrap();
    let last = cosy.windows(12).rposition(|w| w == b"cosy_pfg.jxp").unwrap();
    for start in [at, last] {
        cosy[start..start + 12].copy_from_slice(b"homo_2dj.jxp");
    }
    let (source, all) = finds(&[("j.jdf".into(), cosy)]);
    let data = spectro_io::read(&source, &all[0]).unwrap();
    assert_eq!((data.axes[0].centre_ppm, data.axes[0].unit), (None, Unit::Seconds));
    assert_eq!(data.axes[1].centre_ppm, Some(5.0));
}

#[test]
fn an_experiment_open_in_vnmrj_offers_its_raw_data_or_says_what_to_do() {
    let move_to = |folder: &str| {
        let files = varian(1, &[], 1).into_iter().map(move |(name, b)| (name.replace("a.fid", folder), b));
        files.collect::<Vec<_>>()
    };
    let rest = [("exp1/procpar".to_owned(), vec![0]), ("exp1/datdir/phasefile".to_owned(), vec![0; 64])];
    let (source, with_raw) = finds(&[move_to("exp1/acqfil"), rest.to_vec()].concat());
    assert_eq!(with_raw.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["exp1/acqfil"]);
    assert!(spectro_io::read(&source, &with_raw[0]).is_ok());
    let (source, without) = finds(&rest);
    assert_eq!((without.len(), without[0].path.as_str()), (1, "exp1"));
    assert_eq!(without[0].status, FindStatus::Recognised { product: "VnmrJ".into() });
    assert!(spectro_io::read(&source, &without[0]).unwrap_err().message.contains(".fid"));
}

// --- JEOL -----------------------------------------------------------------------------------------------------------------

#[test]
fn jeol_1d_raw() {
    let data = sample("jeol/samara-dept");
    assert_eq!(data.shape(), [512]);
    assert_close(at(&data, 0, 511), (4.962408310307193, -2.373690861901799));
    let axis = &data.axes[0];
    assert_near(axis.step, 3.184e-5, 1e-15);
    assert_near(axis.centre_ppm.unwrap(), 120.0, 1e-9);
    // Two stages of length 28 and 73 that thin out by 4 and 2, less the 21.89 µs between pulse and first point.
    assert_near(axis.group_delay.unwrap(), 27.0 / 2.0 / 8.0 + 72.0 / 2.0 / 2.0 - 21.89 / 31.84, 1e-9);
    let e = &data.experiment;
    assert_eq!((e.kind, e.pulse_sequence.as_deref()), (ExperimentKind::Dept135, Some("dept.ex2")));
    assert_eq!((e.scans, e.solvent.as_deref()), (Some(500), Some("DMSO-D6")));
    assert_eq!(e.date.as_deref(), Some("2021-02-25T02:02:43Z"));
    assert_near(e.spectrometer_mhz.unwrap(), 399.78, 0.01);
}

#[test]
fn jeol_2d_with_non_uniform_sampling() {
    let data = sample("jeol/limonene-hsqc-nus");
    assert_eq!(data.shape(), [64, 64]);
    assert_close(at(&data, 63, 63), (-0.008642874623178785, 0.0871462211758911));
    assert_close(at(&data, 63, 31), (0.041784836098156426, -0.07612186267395146));
    assert_close(at(&data, 1, 8), (-3.380611741765833e-05, -3.499498102270619e-05));
    let [f1, _] = &data.axes[..] else { panic!() };
    assert_eq!((f1.nucleus.as_deref(), f1.encoding), (Some("13C"), Some(Encoding2D::States)));
    let sampling = f1.sampling.as_ref().unwrap();
    assert_eq!(sampling.grid, 128);
    // The list of the pulse program, which counts from one: 1, 3, 5, 8, 9, 12, 13, 15, ..., 120, 122.
    assert_eq!(sampling.positions[..8], [0, 2, 4, 7, 8, 11, 12, 14]);
    assert_eq!(sampling.positions[30..], [119, 121]);
    assert_eq!((data.experiment.kind, data.experiment.edited), (ExperimentKind::Hsqc, Some(true)));
    assert!(data.experiment.non_uniform);
}

#[test]
fn jeol_pairs_of_rows_are_recognised_by_the_data() {
    // Neither the head nor the name of the sequence tells this measurement from one with cosine and sine.
    let data = sample("jeol/hsqc-echo-antiecho");
    assert_eq!(data.experiment.pulse_sequence.as_deref(), Some("hsqc.jxp"));
    assert_eq!((data.shape(), data.axes[0].encoding), (vec![64, 64], Some(Encoding2D::EchoAntiecho)));
    // In the file the antiecho comes first, and nmrglue negates the second row.
    assert_close(at(&data, 0, 40), (0.07324171117215869, -0.03207286678802328));
    assert_close(at(&data, 1, 40), (0.04055999937591731, -0.0160787223433893));
    assert!(data.remarks.is_empty(), "{:?}", data.remarks);
}

#[test]
fn jeol_pairs_that_tell_nothing_are_mentioned() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jeol/hsqc-echo-antiecho/hsqc.jdf");
    let mut file = std::fs::read(path).unwrap();
    let start = usize::try_from(u32::from_be_bytes(file[1284..1288].try_into().unwrap())).unwrap();
    file[start..start + 4 * 64 * 32 * 8].fill(0);
    let (source, all) = finds(&[("empty.jdf".into(), file)]);
    let data = spectro_io::read(&source, &all[0]).unwrap();
    assert_eq!(data.axes[0].encoding, Some(Encoding2D::States));
    assert!(data.remarks.iter().any(|r| r.contains("echo/antiecho")), "{:?}", data.remarks);
}

#[test]
fn jeol_2d_in_single_precision() {
    let data = sample("jeol/quercetin-cosy");
    assert_eq!((data.shape(), data.axes[0].encoding), (vec![64, 96], Some(Encoding2D::Qf)));
    // One value in each of three tiles.
    assert_close(at(&data, 1, 40), (2.98468279838562, 8.857463836669922));
    assert_close(at(&data, 40, 70), (-13.573477745056152, -1.2791765928268433));
    assert_close(at(&data, 63, 95), (6.790797710418701, 1.4976056814193726));
    assert_eq!(data.experiment.kind, ExperimentKind::Cosy);
}

#[test]
fn jeol_processed_spectrum_shows_the_part_that_counts() {
    let data = sample("jeol/malonate-processed");
    assert_eq!(data.shape(), [179]);
    // In the frequency domain the imaginary part keeps the sign of the file.
    assert_close(at(&data, 0, 178), (-0.0005402569500768319, 0.0015947865826172261));
    let axis = &data.axes[0];
    assert_eq!((axis.domain, axis.unit), (Domain::Frequency, Unit::Ppm));
    assert_near(axis.value(0.0), 12.49781342167374, 1e-9);
    assert_near(axis.value(178.0), 12.39598914540473, 1e-9);
}

#[test]
fn jeol_files_of_one_measurement_form_a_group() {
    let read =
        |name: &str| std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jeol").join(name)).unwrap();
    let dept = read("samara-dept/dept135.jdf");
    let files =
        [("a-1.jdf", dept.clone()), ("a-2.jdf", dept.clone()), ("b.jdf", read("malonate-processed/proton.jdf"))];
    let (_, all) = finds(&files.map(|(name, bytes)| (format!("x/{name}"), bytes)));
    assert_eq!(all.iter().map(|f| f.group.as_str()).collect::<Vec<_>>(), ["x/a-1.jdf", "x/a-1.jdf", "x/b.jdf"]);
}

// --- NMRPipe --------------------------------------------------------------------------------------------------------------

#[test]
fn nmrpipe_1d() {
    let data = sample("nmrpipe/azobenzene-13c");
    assert_eq!(data.shape(), [2048]);
    assert_close(at(&data, 0, 2047), (5.8452948e7, 0.0));
    let axis = &data.axes[0];
    assert_near(axis.value(0.0), 262.42302934858503, 1e-4);
    assert_near(axis.value(2047.0), -59.07596191197223, 1e-4);
    assert_eq!((axis.nucleus.as_deref(), data.experiment.kind), (Some("13C"), ExperimentKind::Carbon));
    assert_near(data.experiment.temperature_k.unwrap(), 298.0, 0.01);
}

#[test]
fn nmrpipe_2d_in_the_time_domain() {
    let data = sample("nmrpipe/ubiquitin-hsqc-time");
    assert_eq!((data.shape(), data.axes[0].encoding), (vec![32, 64], Some(Encoding2D::States)));
    assert_close(at(&data, 0, 1), (-76883.0, -8564.0));
    assert_close(at(&data, 1, 2), (2620.0, -5314.0));
    let [f1, f2] = &data.axes[..] else { panic!() };
    assert_eq!((f1.nucleus.as_deref(), f2.nucleus.as_deref()), (Some("15N"), Some("1H")));
    assert_near(f1.step, 0.5 / 1650.0, 1e-12);
    assert_near(f1.centre_ppm.unwrap(), 117.8, 1e-4);
    assert_near(f2.centre_ppm.unwrap(), 7.28, 1e-4);
    assert!(data.remarks.iter().any(|r| r.contains("mirrored")), "{:?}", data.remarks);
}

#[test]
fn nmrpipe_2d_transposed_in_the_file() {
    let data = sample("nmrpipe/ph-domain-hsqc");
    assert_eq!(data.shape(), [32, 48]);
    // Row and column are exchanged against nmrglue, which returns the order of the file.
    assert_close(at(&data, 1, 0), (435019.28, 0.0));
    assert_close(at(&data, 2, 1), (408028.4, 0.0));
    let [f1, f2] = &data.axes[..] else { panic!() };
    assert_near(f1.value(0.0), 119.18934193509773, 1e-3);
    assert_near(f1.value(31.0), 110.95625159046143, 1e-3);
    assert_near(f2.value(0.0), 8.296857315665527, 1e-4);
    assert_near(f2.value(47.0), 7.560977674954212, 1e-4);
}

/// The sample with some numbers of the head changed, in big-endian order.
fn nmrpipe(changes: &[(usize, f32)]) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nmrpipe/ph-domain-hsqc/hsqc.ft2");
    let bytes = std::fs::read(path).unwrap();
    let mut numbers: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    for (position, value) in changes {
        numbers[*position] = *value;
    }
    numbers.iter().flat_map(|n| n.to_be_bytes()).collect()
}

#[test]
fn nmrpipe_in_the_other_byte_order() {
    let (source, finds) = finds(&[("a.ft2".into(), nmrpipe(&[]))]);
    let data = spectro_io::read(&source, &finds[0]).unwrap();
    assert_close(at(&data, 1, 0), (435019.28, 0.0));
}

#[test]
fn nmrpipe_complex_in_both_dimensions() {
    // Both dimensions half as long, with imaginary parts: 24 pairs of rows, 16 real and 16 imaginary numbers each.
    let (source, finds) = finds(&[("a.ft2".into(), nmrpipe(&[(99, 16.0), (106, 0.0), (55, 0.0), (56, 0.0)]))]);
    let data = spectro_io::read(&source, &finds[0]).unwrap();
    assert_eq!(data.shape(), [16, 24]);
    let plain = nmrpipe(&[]);
    let stored = |row: usize, column: usize| {
        let start = 2048 + (row * 32 + column) * 4;
        f64::from(f32::from_be_bytes(plain[start..start + 4].try_into().unwrap()))
    };
    // Direct dimension: slow in this file, so its imaginary part stands in every second row. Point 3 of 16, 5 of 24.
    assert_eq!(at(&data, 3, 5), (stored(10, 3), -stored(11, 3)));
    assert!(data.remarks.iter().any(|r| r.contains("imaginary part of the indirect dimension")), "{:?}", data.remarks);
}

#[test]
fn planes_of_a_3d_spectrum_are_listed_once() {
    let plane = nmrpipe(&[(9, 3.0)]);
    let files = [1, 2, 3].map(|n| (format!("ft/test{n:03}.ft3"), plane.clone()));
    let (source, finds) = finds(&files);
    assert_eq!((finds.len(), finds[0].dimensions), (1, 3));
    let FindStatus::Damaged { error } = &finds[0].status else { panic!() };
    assert_eq!(error.kind, ErrorKind::Unsupported);
    assert!(error.message.contains("3-dimensional") && error.message.contains("3 files"), "{error}");
    assert_eq!(spectro_io::read(&source, &finds[0]).unwrap_err().kind, ErrorKind::Unsupported);
}

// --- nmrML ----------------------------------------------------------------------------------------------------------------

const NMRML: &str = include_str!("data/nmrml/hygrophorone-dept/dept.nmrML");

fn nmrml(text: String) -> (MemorySource, Vec<Find>) {
    finds(&[("a.nmrML".into(), text.into_bytes())])
}

#[test]
fn nmrml_fid_and_spectrum() {
    let (source, finds) = nmrml(NMRML.to_owned());
    assert_eq!(finds.iter().map(|f| f.part.as_str()).collect::<Vec<_>>(), ["fid", "spectrum 1"]);
    assert!(
        finds.iter().all(|f| f.experiment.kind == ExperimentKind::Other1d || f.experiment.pulse_sequence.is_some())
    );
    let fid = spectro_io::read(&source, &finds[0]).unwrap();
    // The same as in the Varian folder it was made from.
    assert_eq!(fid.block, sample("varian/hygrophorone-dept").block);
    let axis = &fid.axes[0];
    assert_eq!((axis.nucleus.as_deref(), axis.width_hz), (Some("13C"), Some(25000.0)));
    assert_near(axis.centre_ppm.unwrap(), 110.0027, 1e-3);
    let spectrum = spectro_io::read(&source, &finds[1]).unwrap();
    assert_eq!((spectrum.shape(), spectrum.axes[0].unit), (vec![512], Unit::Ppm));
    assert_near(spectrum.axes[0].step, -25000.0 / 100.5327762 / 512.0, 1e-6);
}

/// Replaces the FID by other numbers.
fn with_fid(format: &str, points: usize, bytes: &[u8]) -> String {
    use base64::Engine;
    let (head, rest) = NMRML.split_once("<fidData").unwrap();
    let (_, tail) = rest.split_once("</fidData>").unwrap();
    let head = head.replace("numberOfDataPoints=\"512\"", &format!("numberOfDataPoints=\"{points}\""));
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    // Some writers break the lines.
    let data = data.as_bytes().chunks(60).map(|l| std::str::from_utf8(l).unwrap()).collect::<Vec<_>>().join("\n    ");
    format!(
        "{head}<fidData compressed=\"false\" encodedLength=\"7\" byteFormat=\"{format}\">\n{data}\n</fidData>{tail}"
    )
}

#[test]
fn nmrml_numbers_are_what_they_are_and_not_what_the_file_calls_them() {
    let values = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0];
    let expected = (vec![1.0, 3.0, 5.0], vec![-2.0, -4.0, -6.0]);
    let big: Vec<u8> = values.iter().flat_map(|v| (*v as i32).to_be_bytes()).collect();
    let little: Vec<u8> = values.iter().flat_map(|v| (*v as i32).to_le_bytes()).collect();
    let single: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    for (format, bytes, remark) in [
        ("class java.lang.Integer", &big, false),
        ("Complex64Int", &little, false),
        ("complex64", &single, false),
        // Early converters wrote 32-bit numbers and called them 64-bit ones.
        ("Complex128", &single, true),
    ] {
        let (source, finds) = nmrml(with_fid(format, 6, bytes));
        let data = spectro_io::read(&source, &finds[0]).unwrap();
        assert_eq!((data.block.re, data.block.im.unwrap()), expected, "{format}");
        assert_eq!(data.remarks.iter().any(|r| r.contains("32-bit")), remark, "{format}: {:?}", data.remarks);
    }
}

/// Files from before version 1.0 often leave the width out. No referencing could then give the axis a scale.
#[test]
fn nmrml_without_a_spectral_width_counts_points() {
    let start = NMRML.find("<sweepWidth").unwrap();
    let end = start + NMRML[start..].find("/>").unwrap() + 2;
    let (source, finds) = nmrml(format!("{}{}", &NMRML[..start], &NMRML[end..]));
    let fid = finds.iter().find(|f| f.domain == Domain::Time).unwrap();
    let data = spectro_io::read(&source, fid).unwrap();
    assert_eq!((data.axes[0].unit, data.axes[0].width_hz), (Unit::Points, None));
    assert!(data.remarks.iter().any(|r| r.contains("does not state the spectral width")), "{:?}", data.remarks);
    assert!(!data.remarks.iter().any(|r| r.contains("referenced by hand")), "{:?}", data.remarks);
}

#[test]
fn nmrml_two_dimensional_raw_data() {
    let numbers: Vec<u8> = (0..32).flat_map(|n| f64::from(n).to_le_bytes()).collect();
    let text = with_fid("complex128", 8, &numbers).replace("acquisition1D", "acquisitionMultiD").replace(
        "</acquisitionParameterSet>",
        "<IndirectDimensionParameterSet decoupled=\"false\" numberOfDataPoints=\"4\">
             <acquisitionNucleus name=\"hydrogen atom\"/><sweepWidth value=\"5000\"/>
             <effectiveExcitationField value=\"399.8\"/><irradiationFrequency value=\"399.802\"/>
             <encodingMethod name=\"States\"/></IndirectDimensionParameterSet></acquisitionParameterSet>",
    );
    let (source, finds) = nmrml(text);
    let data = spectro_io::read(&source, &finds[0]).unwrap();
    assert_eq!((data.shape(), finds[0].dimensions), (vec![4, 4], 2));
    assert_eq!(at(&data, 1, 1), (10.0, -11.0));
    let f1 = &data.axes[0];
    assert_eq!((f1.nucleus.as_deref(), f1.encoding), (Some("1H"), Some(Encoding2D::States)));
    assert_near(f1.step, 1e-4, 1e-15);
}

#[test]
fn nmrml_does_not_expand_entities_and_bounds_what_it_unpacks() {
    let bomb = "<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;\">\
                <!ENTITY f SYSTEM \"file:///etc/passwd\">]>";
    let text = NMRML.split_once("?>").unwrap().1.replace("value=\"DEPT\"", "value=\"&b;&f;\"");
    let (_, finds) = nmrml(format!("{bomb}{text}"));
    assert_eq!(finds[0].experiment.pulse_sequence.as_deref(), Some("&b;&f;"));

    let limits = spectro_io::source::Limits { points: 100, ..Default::default() };
    let source = MemorySource::new("memory", [("a.nmrML".to_owned(), NMRML.as_bytes().to_vec())]).with_limits(limits);
    let finds = spectro_io::scan(&source).finds;
    assert_eq!(spectro_io::read(&source, &finds[0]).unwrap_err().kind, ErrorKind::TooLarge);
}

#[test]
fn nmrml_without_data_says_so() {
    let text = NMRML.replace("fidData", "somethingElse").replace("spectrumDataArray", "nothing");
    let (source, finds) = nmrml(text);
    let FindStatus::Damaged { error } = &finds[0].status else { panic!("{finds:?}") };
    assert!(error.message.contains("neither an FID nor a spectrum"));
    assert_eq!(&spectro_io::read(&source, &finds[0]).unwrap_err(), error);
}
