//! JCAMP-DX files with one property each, made up here.

#![allow(clippy::unwrap_used, clippy::panic, clippy::float_cmp, clippy::indexing_slicing)]

use spectro_io::source::MemorySource;
use spectro_io::{Dataset, Domain, ExperimentKind, FindStatus, Unit};

fn source(text: &str) -> MemorySource {
    MemorySource::new("test", [("file.jdx".to_owned(), text.as_bytes().to_vec())])
}

fn read(text: &str) -> Dataset {
    let source = source(text);
    let finds = spectro_io::scan(&source).finds;
    spectro_io::read(&source, &finds[0]).unwrap()
}

fn infrared(records: &str) -> String {
    format!("##TITLE= x\n##JCAMP-DX= 4.24\n##DATA TYPE= INFRARED SPECTRUM\n{records}\n##END=\n")
}

#[test]
fn a_violated_check_value_is_reported_and_the_data_are_read() {
    let good = infrared(
        "##XUNITS= 1/CM\n##FIRSTX= 4000\n##LASTX= 3995\n##NPOINTS= 6\n##YFACTOR= 0.5\n##XYDATA= (X++(Y..Y))\n4000A0JK\n3998A3LM\n3996B0%\n3995B0",
    );
    let data = read(&good);
    assert_eq!(data.block.re, [5.0, 5.5, 6.5, 8.0, 10.0, 10.0]);
    assert_eq!(data.remarks, Vec::<String>::new());
    assert_eq!((data.axes[0].first, data.axes[0].step, data.axes[0].unit), (4000.0, -1.0, Unit::PerCentimetre));
    let data = read(&good.replace("3996B0%", "3996B7%"));
    assert_eq!(data.shape(), [6]);
    assert!(data.remarks[0].contains("2 of 3 check values"), "{:?}", data.remarks);
}

#[test]
fn old_files_with_decimal_commas() {
    let data = read(&infrared(
        "##XUNITS= 1/CM\n##FIRSTX= 4000,5\n##LASTX= 3998,5\n##NPOINTS= 3\n##XFACTOR= 1,0\n##YFACTOR= 0,1\n##XYDATA= (X++(Y..Y))\n4000,5 1,5 2,5 3,5",
    ));
    assert_eq!(data.axes[0].first, 4000.5);
    assert!((data.block.re[2] - 0.35).abs() < 1e-12);
}

#[test]
fn wavelengths_stay_wavelengths() {
    let head = "##FIRSTX= 2.5\n##LASTX= 2.7\n##NPOINTS= 3\n##YUNITS= ABSORBANCE\n##XYDATA= (X++(Y..Y))\n2.5 1 2 3";
    let data = read(&infrared(&format!("##XUNITS= MICROMETERS\n{head}")));
    assert_eq!(data.axes[0].unit, Unit::Nanometre);
    assert!((data.axes[0].value(2.0) - 2700.0).abs() < 1e-9);
    assert_eq!(data.remarks, ["vertical axis: absorbance", "horizontal axis converted from micrometers to nanometres"]);
    let uv = infrared(&format!("##XUNITS= NANOMETERS\n{head}")).replace("INFRARED SPECTRUM", "UV/VIS SPECTRUM");
    let data = read(&uv);
    assert_eq!((data.experiment.kind, data.axes[0].value(2.0)), (ExperimentKind::UvVis, 2.7));
}

#[test]
fn a_wrong_header_is_noticed() {
    let table = "##NPOINTS= 6\n##XYDATA= (X++(Y..Y))\n1000 1 2\n998 3 4\n996 5 6";
    // First and last exchanged.
    let data = read(&infrared(&format!("##XUNITS= 1/CM\n##FIRSTX= 995\n##LASTX= 1000\n{table}")));
    assert_eq!((data.axes[0].first, data.axes[0].step), (1000.0, -1.0));
    assert!(data.remarks[0].contains("contradicts"), "{:?}", data.remarks);
    // A line is missing in the middle.
    let lines =
        (0..20).filter(|i| *i != 14).map(|i| format!("{} 1 2 3 4 5", 1000 - 5 * i)).collect::<Vec<_>>().join("\n");
    let head = "##XUNITS= 1/CM\n##FIRSTX= 1000\n##LASTX= 901\n##NPOINTS= 100\n##XYDATA= (X++(Y..Y))";
    let data = read(&infrared(&format!("{head}\n{lines}")));
    assert!(data.remarks[0].contains("95 of 100"), "{:?}", data.remarks);
    assert!(data.remarks[1].contains("5 of 19 table lines"), "{:?}", data.remarks);
}

#[test]
fn points_in_pairs() {
    let even = read(&infrared("##XUNITS= 1/CM\n##NPOINTS= 3\n##XYPOINTS= (XY..XY)\n400, 1; 402, 2\n404, 3"));
    assert_eq!((even.x, even.axes[0].step), (None, 2.0));
    let uneven = read(&infrared("##XUNITS= 1/CM\n##XYPOINTS= (XY..XY)\n400, 1; 402, 2\n410, 3"));
    assert_eq!(uneven.x.unwrap(), [400.0, 402.0, 410.0]);
    let mass = "##TITLE= x\n##JCAMP-DX= 5.00\n##DATA TYPE= MASS SPECTRUM\n##XUNITS= M/Z\n##NPOINTS= 3\n##PEAK TABLE= (XY..XY)\n43,100 58,20\n71,5\n##END=\n";
    let data = read(mass);
    assert_eq!((data.experiment.kind, data.axes[0].unit), (ExperimentKind::MassSpectrum, Unit::MassToCharge));
    assert_eq!((data.x.unwrap(), data.block.re), (vec![43.0, 58.0, 71.0], vec![100.0, 20.0, 5.0]));
}

#[test]
fn a_spectrum_without_reference_says_so() {
    let nmr = |more: &str, last: &str| {
        format!(
            "##TITLE= x\n##JCAMP-DX= 5.00\n##DATA TYPE= NMR SPECTRUM\n##.OBSERVE FREQUENCY= 400\n##.OBSERVE NUCLEUS= ^1H\n{more}##XUNITS= HZ\n##FIRSTX= 4000\n##LASTX= {last}\n##NPOINTS= 5\n##XYDATA= (X++(Y..Y))\n4000 1 2 3 4 5\n##END=\n"
        )
    };
    let data = read(&nmr("", "0"));
    assert!(data.remarks[0].contains("referenced"));
    let data = read(&nmr("##$OFFSET= 12\n##$SF= 400\n", "0"));
    assert_eq!((data.axes[0].first, data.remarks.len()), (12.0, 0));
    let data = read(&nmr("", "-800"));
    assert!((data.axes[0].value(0.0) - 10.0).abs() < 1e-4 && data.remarks.is_empty());
}

#[test]
fn programs_count_the_lines_in_their_own_ways() {
    let nmr = |head: &str, table: &str| {
        read(&format!(
            "##TITLE= x\n##JCAMP-DX= 5.00\n##DATA TYPE= NMR SPECTRUM\n##.OBSERVE FREQUENCY= 400\n##.OBSERVE NUCLEUS= ^1H\n##XUNITS= HZ\n##XFACTOR= 100\n##NPOINTS= 81\n{head}\n##XYDATA= (X++(Y..Y))\n{table}\n##END=\n"
        ))
    };
    let table = "80@V0\n40@V1";
    // Delta: frequencies in the header, lines counted from the right edge.
    let delta = nmr("##ORIGIN= JEOL\n##FIRSTX= 6000\n##LASTX= -2000\n##DELTAX= 100", table);
    assert!((delta.axes[0].first - 15.0).abs() < 1e-9 && (delta.axes[0].value(80.0) + 5.0).abs() < 1e-9);
    assert_eq!(delta.remarks, Vec::<String>::new());
    // A small export of TopSpin 3.7: first and last exchanged, and `$OFFSET` is the shift of the last point.
    let head = "##FIRSTX= 0\n##LASTX= 8000\n##.SHIFT REFERENCE= INTERNAL, CDCl3, 1, 15.0\n##$OFFSET= -5.0\n##$BF1= 400";
    let small = nmr(head, table);
    assert!((small.axes[0].first - 15.0).abs() < 1e-9 && (small.axes[0].value(80.0) + 5.0).abs() < 1e-9);
    assert!(small.remarks[0].contains("contradicts"));
}

#[test]
fn the_observe_frequency_of_jeol_is_that_of_zero_ppm() {
    let carbon = |origin: &str| {
        let text = format!(
            "##TITLE= x\n##JCAMP-DX= 6.0\n##DATA TYPE= NMR SPECTRUM\n##ORIGIN= {origin}\n##.OBSERVE FREQUENCY= 100\n##.OBSERVE NUCLEUS= ^13C\n##XUNITS= HZ\n##FIRSTX= 20100\n##LASTX= 100\n##NPOINTS= 201\n##XYDATA= (X++(Y..Y))\n20100@T01\n##END=\n"
        );
        let whole = read(&text).axes[0].first;
        // A file that ends early keeps its axis.
        assert!((read(&text.replace("@T01", "@S50")).axes[0].first - whole).abs() < 1e-9);
        whole
    };
    assert!((carbon("JEOL") - 201.0).abs() < 1e-9);
    // Elsewhere it is the transmitter, here at 100.5 ppm.
    assert!((carbon("Bruker BioSpin GmbH") - 201.0 * 1.000_100_5).abs() < 1e-4);
}

#[test]
fn matrix_of_phase_sensitive_raw_data() {
    let mut text = "##TITLE= x\n##JCAMP-DX= 6.0\n##DATA TYPE= nD NMR FID\n##NUM DIM= 2\n##.OBSERVE FREQUENCY= 400.002\n##.OBSERVE NUCLEUS= ^1H\n##.PULSE SEQUENCE= hsqcetgp\n##.ACQUISITION SCHEME= Echo-Antiecho\n##$SF= 400\n##$SF= 100\n##$SFO1= 400.002\n##$SFO1= 100.01\n##NTUPLES= nD NMR FID\n##SYMBOL= T1, T2, R, I\n##.NUCLEUS= 13C, 1H\n##VAR_DIM= 4, 3, 3, 3\n##UNITS= SECONDS, SECONDS, ARBITRARY UNITS, ARBITRARY UNITS\n##FACTOR= 0.001, 0.0001, 2, 3\n##FIRST= 0, 0, 1, 1\n##LAST= 0.003, 0.0002, 1, 1\n".to_owned();
    for row in 0..4 {
        for part in ["R", "I"] {
            text.push_str(&format!(
                "##PAGE= T1={}\n##DATA TABLE= (T2++({part}..{part})), PROFILE\n0A{row}JJ\n2A{}\n",
                0.001 * f64::from(row),
                row + 2
            ));
        }
    }
    text.push_str("##END NTUPLES= nD NMR FID\n##END=\n");
    let data = read(&text);
    assert_eq!((data.shape(), data.experiment.kind), (vec![4, 3], ExperimentKind::Hsqc));
    assert_eq!(data.block.re[9..], [26.0, 28.0, 30.0]);
    assert_eq!(data.block.im.as_ref().unwrap()[..3], [30.0, 33.0, 36.0]);
    assert_eq!(data.axes[0].encoding, Some(spectro_io::Encoding2D::EchoAntiecho));
    assert!((data.axes[0].centre_ppm.unwrap() - 100.0).abs() < 1e-6);
    assert!((data.axes[1].centre_ppm.unwrap() - 5.0).abs() < 1e-6);
    assert_eq!(data.axes[1].domain, Domain::Time);
}

#[test]
fn a_signal_without_imaginary_part_says_how_it_was_recorded() {
    let fid = |mode: &str| {
        read(&format!(
            "##TITLE= x\n##JCAMP-DX= 5.00\n##DATA TYPE= NMR FID\n##.OBSERVE FREQUENCY= 400.002\n##.OBSERVE NUCLEUS= ^1H\n##$SF= 400\n{mode}##XUNITS= SECONDS\n##FIRSTX= 0\n##LASTX= 0.0003\n##NPOINTS= 4\n##XYDATA= (X++(Y..Y))\n0 1 2 3 4\n##END=\n"
        ))
    };
    let sequential = fid("##.ACQUISITION MODE= SEQUENTIAL\n");
    assert_eq!(sequential.axes[0].encoding, Some(spectro_io::Encoding2D::Qsec));
    assert!((sequential.axes[0].width_hz.unwrap() - 5000.0).abs() < 1e-6 && sequential.remarks.is_empty());
    for mode in ["", "##.ACQUISITION MODE= SIMULTANEOUS\n"] {
        let single = fid(mode);
        assert_eq!(single.axes[0].encoding, Some(spectro_io::Encoding2D::Qf));
        assert!(single.remarks[0].contains("only the real part"));
    }
}

#[test]
fn files_without_a_spectrum() {
    let find = |text: &str| spectro_io::scan(&source(text)).finds;
    let finds = find("##TITLE= x\n##JCAMP-DX= 5\n##DATA TYPE= NMR SPECTRUM\n##END=\n");
    assert!(matches!(&finds[0].status, FindStatus::Damaged { error } if error.message.contains("no spectrum")));
    assert!(find("##TITLE= x\n##JCAMP-CS= 3.7\n##ATOMLIST=\n##END=\n").is_empty());
    assert!(find("this is something else").is_empty());
    let parameters =
        MemorySource::new("t", [("x.dx".to_owned(), b"##TITLE= P\n##DATATYPE= Parameter Values\n##$TD= 5\n".to_vec())]);
    assert!(spectro_io::scan(&parameters).finds.is_empty());
}

#[test]
fn files_are_recognised_by_content_as_well() {
    let text = infrared("##XUNITS= 1/CM\n##FIRSTX= 1\n##LASTX= 2\n##NPOINTS= 2\n##XYDATA= (X++(Y..Y))\n1 5 6");
    let source =
        MemorySource::new("t", [("spectrum.txt".to_owned(), text.into_bytes()), ("b.txt".to_owned(), b"x".to_vec())]);
    let scan = spectro_io::scan(&source);
    assert_eq!((scan.finds.len(), scan.ignored), (1, vec!["b.txt".to_owned()]));
}

/// The head of an FID as Oxford Instruments writes it: header and table agree in seconds, but a factor of 0.1 is stated.
fn oxford(factor: &str) -> String {
    let table = |letter: char| {
        format!(
            "##PAGE= N=1\n##DATATABLE= (X++({letter}..{letter})), XYDATA\n0 5\n0.000192 4\n0.000384 3\n0.000576 2\n"
        )
    };
    format!(
        "##TITLE= x\n##JCAMPDX= 6.0\n##DATATYPE= NMR FID\n##DATACLASS= NTUPLES\n##NUMDIM= 1\n##.OBSERVENUCLEUS= ^1H\n\
         ##.OBSERVEFREQUENCY= 59.6920431\n##$SF= 59.6920431\n##$SFO1= 59.692341601\n##.ACQUISITIONTIME= 0.000576\n\
         ##.ACQUISITION MODE= SIMULTANEOUS\n##NTUPLES= NMRFID\n##SYMBOL= X, R, I, N\n##VARDIM= 4, 4, 4, 2\n\
         ##UNITS= SECONDS, ARBITRARY UNITS, ARBITRARY UNITS\n##FIRST= 0, 0, 0, 1\n##LAST= 0.000576, 0, 0, 2\n\
         ##FACTOR= {factor}, 1, 1, 1\n{}{}##ENDNTUPLES= NMR FID\n##END=\n",
        table('R'),
        table('I')
    )
}

fn head_and_tables(text: &str) -> (String, String) {
    let at = text.find("##PAGE=").unwrap();
    (text[..at].to_owned(), text[at..].to_owned())
}

#[test]
fn a_factor_that_fits_neither_header_nor_table_is_left_out() {
    let right = read(&oxford("1"));
    assert_eq!(right.remarks, Vec::<String>::new());
    let data = read(&oxford("0.1"));
    assert_eq!(data.axes, right.axes);
    assert!((data.axes[0].width_hz.unwrap() - 5208.33).abs() < 0.01);
    assert!(data.remarks.iter().any(|r| r.contains("factor")), "{:?}", data.remarks);
    // Real files count the last point one too far and round the positions, which drift away over a long table.
    let (n, step) = (32_768u32, 1.0 / 5208.0);
    let table = |letter: char| {
        let lines: String = (0..n).map(|k| format!("{:.6} {}\n", f64::from(k) * 0.000_192, k % 7)).collect();
        format!("##PAGE= N=1\n##DATATABLE= (X++({letter}..{letter})), XYDATA\n{lines}")
    };
    let (head, _) = head_and_tables(&oxford("0.1"));
    let head = head.replace("##VARDIM= 4, 4, 4, 2", "##VARDIM= 32768, 32768, 32768, 2");
    let head = head.replace("##LAST= 0.000576", &format!("##LAST= {:.12}", f64::from(n) * step));
    let long = read(&format!("{head}{}{}##ENDNTUPLES= NMR FID\n##END=\n", table('R'), table('I')));
    assert!((long.axes[0].width_hz.unwrap() - 5208.0).abs() < 0.5, "{:?}", long.axes[0].width_hz);
    assert_eq!(long.remarks.len(), 1, "{:?}", long.remarks);
    // A factor the table needs still counts: here it counts tenths of milliseconds.
    let scaled = oxford("0.0001")
        .replace("0.000192 4", "1.92 4")
        .replace("0.000384 3", "3.84 3")
        .replace("0.000576 2", "5.76 2");
    let scaled = read(&scaled);
    assert!((scaled.axes[0].step - 0.000_192).abs() < 1e-12);
    assert_eq!(scaled.remarks, Vec::<String>::new());
}

#[test]
fn a_reference_without_a_standard_is_mentioned() {
    let with = |line: &str| read(&oxford("1").replace("##$SF= 59.6920431\n##$SFO1= 59.692341601\n", line)).remarks;
    assert!(with("##.SHIFT REFERENCE= INTERNAL,  ,2.5  ,0\n").iter().any(|r| r.contains("names no standard")));
    assert_eq!(with("##.SHIFT REFERENCE= INTERNAL, TMS, 2.5, 0\n"), Vec::<String>::new());
}

/// A T1 measurement as Nanalysis writes it: rows with real and imaginary part, delays that grow by a factor.
fn relaxation(sequence: &str, delays: &[f64]) -> String {
    let mut text = format!(
        "##TITLE= x\n##JCAMP-DX= 6.0\n##DATA TYPE= NDNMRFID\n##DATA CLASS= NTUPLES\n##NUMDIM= 2\n##.OBSERVE FREQUENCY= 60.12\n##.OBSERVE NUCLEUS= ^1H\n##.ACQUISITION SCHEME= NOT PHASE SENSITIVE\n##.PULSE SEQUENCE= {sequence}\n##NTUPLES= NDNMRFID\n##SYMBOL= T1, T2, R, I\n##.NUCLEUS= 1H, 1H\n##VAR_DIM= {}, 3, 3, 3\n##UNITS= SECONDS, SECONDS, ARBITRARY UNITS, ARBITRARY UNITS\n##FIRST= {}, 0, 1, 1\n##LAST= {}, 0.002, 1, 1\n##FACTOR= 1, 0.001, 1, 1\n",
        delays.len(),
        delays[0],
        delays[delays.len() - 1]
    );
    for delay in delays {
        for part in ["R", "I"] {
            text.push_str(&format!("##PAGE= T1={delay}\n##DATA TABLE= (T2++({part}..{part})), XYDATA\n0 1 2 3\n"));
        }
    }
    text + "##END NTUPLES= NDNMRFID\n##END=\n"
}

#[test]
fn spectra_after_different_delays_are_a_series_and_no_second_frequency() {
    // By the name of the sequence, and without a name that says anything by delays no transform can use.
    for (sequence, delays) in [("T1", vec![0.01, 0.02, 0.03]), ("mine", vec![0.01, 0.034, 0.12, 0.42, 1.44])] {
        let data = read(&relaxation(sequence, &delays));
        let rows = &data.axes[0];
        assert_eq!((rows.unit, rows.encoding, rows.first, rows.step), (Unit::Rows, None, 1.0, 1.0), "{sequence}");
        assert_eq!((rows.size, rows.nucleus.as_ref()), (delays.len(), None));
        assert_eq!(data.experiment.kind, ExperimentKind::Other2d);
        let said = format!("with delays from 0.01 to {} s", delays[delays.len() - 1]);
        assert!(data.remarks.iter().any(|r| r.contains(&said)), "{:?}", data.remarks);
    }
    // Even delays under a name nobody knows are increments.
    assert_eq!(read(&relaxation("mine", &[0.0, 0.01, 0.02])).axes[0].unit, Unit::Seconds);
    // A known correlation stays one, however its rows are labelled.
    assert_eq!(read(&relaxation("cosygpqf", &[0.0, 0.01, 0.05])).axes[0].unit, Unit::Seconds);
}

#[test]
fn a_raman_spectrum_is_not_called_infrared() {
    let table =
        "##XUNITS= 1/CM\n##YUNITS= COUNTS\n##FIRSTX= 1\n##LASTX= 3\n##NPOINTS= 3\n##XYDATA= (X++(Y..Y))\n1 5 6 7";
    let kind = |path: &str, text: &str| {
        let source = MemorySource::new("test", [(path.to_owned(), text.as_bytes().to_vec())]);
        spectro_io::scan(&source).finds[0].experiment.kind
    };
    let honest = infrared(table).replace("INFRARED SPECTRUM", "RAMAN SPECTRUM");
    assert_eq!(kind("a.dx", &honest), ExperimentKind::Raman);
    // Programs that measure both write "infrared" into either; the name of the file or its title says otherwise.
    assert_eq!(kind("Raman Comp (1).dx", &infrared(table)), ExperimentKind::Raman);
    assert_eq!(kind("a.dx", &infrared(table).replace("TITLE= x", "TITLE= FT-Raman, 1064 nm")), ExperimentKind::Raman);
    for (path, title) in [("a.dx", "x"), ("IR and Raman.dx", "x"), ("ramanujan.dx", "x"), ("a.dx", "ATR-IR, not Raman")]
    {
        let text = infrared(table).replace("TITLE= x", &format!("TITLE= {title}"));
        assert_eq!(kind(path, &text), ExperimentKind::Infrared, "{path} {title}");
    }
}

/// Curves read from a printed spectrum have uneven distances. Each point stays where the file puts it.
#[test]
fn points_of_a_digitised_curve_keep_their_places() {
    let table = "##XUNITS= Wavelength (nm)\n##YUNITS= Logarithm epsilon\n##NPOINTS= 4\n##XYPOINTS= (XY..XY)\n206.9, 2.1\n205.7, 2.3\n205.0, 2.2\n204.0, 2.5";
    let data = read(&infrared(table).replace("INFRARED SPECTRUM", "UV/VIS SPECTRUM"));
    assert_eq!(data.x, Some(vec![206.9, 205.7, 205.0, 204.0]));
    assert_eq!((data.axes[0].unit, data.block.re), (Unit::Nanometre, vec![2.1, 2.3, 2.2, 2.5]));
}
