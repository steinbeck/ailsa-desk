//! NMReDATA: real records read as their files say, and everything written comes back the same.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use spectro_io::formats::nmredata::{
    self, Atom, AtomRef, Bond, Coupling, Drawn, ListedSignal, PartnerCoupling, Position, Record, Signal, SignalList,
    Structure,
};
use spectro_io::source::MemorySource;
use spectro_io::{ErrorKind, ExperimentKind, FindStatus, Format};
use std::path::Path;

fn sample(name: &str) -> Record {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nmredata").join(name);
    let source = spectro_io::source::open(&folder).unwrap();
    let finds = spectro_io::scan(source.as_ref()).finds;
    let [find] = finds.as_slice() else { panic!("{} finds in {name}", finds.len()) };
    assert_eq!((find.format, &find.status, find.dimensions), (Format::NmreData, &FindStatus::Readable, 0));
    // There is no spectrum to read, and the error says so.
    assert_eq!(spectro_io::read(source.as_ref(), find).unwrap_err().kind, ErrorKind::Unsupported);
    nmredata::open(source.as_ref(), find).unwrap()
}

#[test]
fn eugenol_from_cmcse() {
    let record = sample("eugenol");
    assert_eq!(record.version, "1.1");
    assert_eq!(record.solvent.as_deref(), Some("CDCl3"));
    assert_eq!(record.temperature_k, Some(292.3));
    assert_eq!(record.formula.as_deref(), Some("C10H12O2"));
    let atoms = record.heavy_atoms();
    let hydrogens: usize = atoms.iter().map(|a| a.hydrogens).sum();
    assert_eq!((atoms.len(), hydrogens), (12, 12));
    // C6 is the =CH2 with two different protons, C9 the methoxy group.
    assert_eq!((atoms[5].shift, atoms[5].proton_shifts.as_slice()), (Some(115.742), &[5.095, 5.053][..]));
    assert_eq!(
        (atoms[8].shift, atoms[8].hydrogens, atoms[8].proton_shifts.as_slice()),
        (Some(55.955), 3, &[3.868][..])
    );
    let kinds: Vec<_> = record.spectra.iter().map(|s| (s.kind, s.signals.len())).collect();
    use ExperimentKind::*;
    assert_eq!(kinds, [(Proton, 9), (Carbon, 0), (Hsqc, 8), (Hmbc, 16), (Cosy, 2)]);
    // c1/h8: the methoxy protons see the carbon that carries the oxygen.
    let correlations = record.correlations();
    assert!(correlations.iter().any(|c| c.kind == Hmbc && c.a == [0] && c.b == [8]));
    assert_eq!(correlations.len(), 26);
}

#[test]
fn flavanone_from_mnova() {
    let record = sample("flavanone");
    assert_eq!(record.structure.atoms.len(), 49);
    let hydrogens: usize = record.heavy_atoms().iter().map(|a| a.hydrogens).sum();
    assert_eq!(hydrogens, 44, "C42H44O7");
    assert!(record.remarks.iter().any(|r| r.contains("same point")));
    assert!(record.remarks.iter().any(|r| r.contains("more than once")));
    // `5', 3', N=1, 1`: two labels with one proton each.
    let carbon = record.spectra.iter().find(|s| s.kind == ExperimentKind::Carbon).unwrap();
    let both = carbon.signals.iter().find(|s| s.at[0].labels == ["5'", "3'"]).unwrap();
    assert_eq!((both.nuclei, both.at[0].until, both.at[0].ambiguous), (Some(2.0), Some(128.4023), false));
}

#[test]
fn abienol_names_atoms_that_are_not_there() {
    let record = sample("cis-abienol");
    assert_eq!(record.structure.atoms.len(), 21);
    assert_eq!(record.assignment.len(), 42);
    assert!(record.remarks.iter().any(|r| r.contains("atoms the structure does not have")));
    assert_eq!(record.heavy_atoms().iter().filter(|a| a.shift.is_some()).count(), 20);
}

/// Ethanol, with everything the format offers for a small molecule.
const ETHANOL: &str = "Ethanol
  by hand           2D

  3  2  0  0  0  0  0  0  0  0999 V2000
    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
    1.2990    0.7500    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
    2.5981    0.0000    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0
  1  2  1  0
  2  3  1  0
M  END
>  <NMREDATA_VERSION>
1.1\\

>  <NMREDATA_LEVEL>
3\\

>  <NMREDATA_ID>
Doi=10.1234/none\\
Title=Ethanol; not from the bottle\\

>  <NMREDATA_SMILES>
CCO

>  <NMREDATA_TEMPERATURE>
298.0 K\\

>  <NMREDATA_ASSIGNMENT> ;names as in the article
A, 58.301, 2 ;carbon of the CH2\\
B, 18.322, 1\\
<\"a/b\">, 3.6102, H2\\
c, 1.1
801, H1 ;split by some program\\
OH, 777.777, H3\\
Interchangeable=(A, <\"a/b\">), (B, c)\\
Equivalent=A, B\\

>  <NMREDATA_J>
<\"a/b\">, c, 7.05, nb=3\\

>  <NMREDATA_1D_1H>
Larmor=500.13\\
Spectrum_Location=file:./nmr/10/pdata/1\\
Pulseprogram=zg30\\
3.6102, S=q, J=7.05(c), N=2, L=<\"a/b\">\\
1.1801, S=t, N=3, L=c J=7.05(<\"a/b\">)\\
2.5000-2.4000, N=1, L=(OH, c)\\

>  <NMREDATA_1D_13C>
Larmor=125.757\\
Sequence=DEPT135\\
58.301, L=A, I=-120.5\\

>  <NMREDATA_2D_13C_NJ_1H>
Larmor=500.13\\
CorType=HMBC\\
A/(c, OH), I=1.2e6\\
B/3.6102, E=33, Ja=4.5, J1=1.00(A), 2.00, J2=7.05(c), W1=20.5, W2=3\\

>  <NMREDATA_2D_1H_NJ_1H#2>
Larmor=500.13\\
c/<\"a/b\">\\

$$$$
";

#[test]
fn a_record_with_everything() {
    let record = nmredata::parse(ETHANOL).unwrap();
    assert_eq!(record.remarks, Vec::<String>::new());
    assert_eq!(record.level(), 3);
    assert_eq!(record.ids[1], ("Title".to_owned(), "Ethanol".to_owned()));
    assert_eq!(record.signal("c").unwrap().shift, Some(1.1801));
    assert_eq!(record.signal("OH").unwrap().shift, None);
    assert_eq!(record.signal("a/b").unwrap().atoms, [AtomRef::HydrogensOf(1)]);
    assert_eq!(record.interchangeable, [[vec!["A", "a/b"], vec!["B", "c"]]]);
    assert_eq!(record.couplings[0], Coupling { a: "a/b".into(), b: "c".into(), value: 7.05, bonds: Some(3) });
    let proton = &record.spectra[0];
    assert_eq!(proton.signals[1].couplings, [PartnerCoupling { value: 7.05, with: Some("a/b".into()) }]);
    assert_eq!(proton.signals[1].at[0].labels, ["c"]);
    assert!(proton.signals[2].at[0].ambiguous);
    assert_eq!(record.spectra[1].kind, ExperimentKind::Dept135);
    let hmbc = &record.spectra[2];
    assert_eq!(hmbc.signals[1].at[1].shift, Some(3.6102));
    assert_eq!(hmbc.signals[1].couplings_indirect.len(), 2);
    // The second cross-peak is not assigned on both sides.
    let correlations = record.correlations();
    assert_eq!(correlations.len(), 2);
    assert_eq!((correlations[0].a.as_slice(), correlations[0].b.as_slice()), (&[1][..], &[0, 2][..]));

    let written = record.to_sdf().unwrap();
    assert_eq!(nmredata::parse(&written).unwrap(), record);
    // The same with other line ends, and with every line end of the tags lost except the mandatory ones.
    assert_eq!(nmredata::parse(&written.replace('\n', "\r\n")).unwrap(), record);
    assert_eq!(nmredata::parse(&written.replace('\n', "\r")).unwrap(), record);
}

#[test]
fn spectra_are_found_beside_the_record() {
    let files = ["case/nmr/10/pdata/1/1r", "case/nmr/10/fid", "case/menthol.sdf"].map(|p| (p.to_owned(), vec![1]));
    let source = MemorySource::new("archive.zip", files);
    let find = |location: &str| {
        let mut list = SignalList::new(ExperimentKind::Proton, None, "1H", 500.0).unwrap();
        list.location = Some(location.to_owned());
        list.find_spectrum(&source, "case/menthol.sdf")
    };
    let expected = Some("case/nmr/10/pdata/1".to_owned());
    assert_eq!(find("file:./nmr/10/pdata/1/"), expected);
    assert_eq!(find("file::/Volumes/Data/work/nmr/10/pdata/1 "), expected);
    assert_eq!(find("file:C:\\work\\nmr\\10\\pdata\\1"), expected);
    assert_eq!(find("https://example.org/a.zip ./nmr/10"), Some("case/nmr/10".to_owned()));
    assert_eq!(find("https://example.org/nmr/10"), None);
    assert_eq!(find("file:./nmr/11"), None);
    assert_eq!(find("file:../../../etc"), None);
}

#[test]
fn version_two_brings_a_model_and_authors() {
    let model = ETHANOL.split("M  END").next().unwrap().replace("0.0000 O", "1.2345 O").replace("2D", "3D");
    let authors = ">  <NMREDATA_AUTHOR>\nAuthor=van Halle, John\\\nRole=Assignment\\\nVersion=2\\\nRobot=Sup\\\n\n$$$$";
    let text = format!("{}{model}M  END\n$$$$\n", ETHANOL.replace("$$$$", authors));
    let record = nmredata::parse(&text).unwrap();
    assert_eq!(record.model.as_ref().unwrap()[2], [2.5981, 0.0, 1.2345]);
    assert_eq!(record.authors.len(), 2);
    assert_eq!(record.authors[1].details, [("Version".to_owned(), "2".to_owned())]);
    // A structure with other atoms is not a model of this one.
    let record = nmredata::parse(&text.replace("1.2345 O", "1.2345 S")).unwrap();
    assert!(record.model.is_none() && record.remarks.iter().any(|r| r.contains("second structure")));
}

#[test]
fn several_records_in_one_file() {
    let source = MemorySource::new("m", [("two.sdf".to_owned(), ETHANOL.repeat(2).into_bytes())]);
    let finds = spectro_io::scan(&source).finds;
    assert_eq!(finds.iter().map(|f| f.part.as_str()).collect::<Vec<_>>(), ["record 1", "record 2"]);
    assert_eq!(nmredata::open(&source, &finds[1]).unwrap(), nmredata::parse(ETHANOL).unwrap());
}

/// The last line of a record says that it is whole.
#[test]
fn a_record_cut_short_says_so() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nmredata/eugenol/Classics_Eugenol.nmredata.sdf");
    let whole = std::fs::read_to_string(path).unwrap();
    let said = |text: &str| nmredata::parse(text).unwrap().remarks.iter().any(|r| r.contains("ends within the record"));
    assert!(!said(&whole));
    let half = whole.find("<NMREDATA_2D_13C_NJ_1H").unwrap() + 300;
    assert!(said(&whole[..half]));
}

#[test]
fn an_sd_file_without_nmredata_is_left_alone() {
    let plain = ETHANOL.split(">  <").next().unwrap().to_owned() + "> <NAME>\nethanol\n\n$$$$\n";
    let source = MemorySource::new("m", [("plain.sdf".to_owned(), plain.into_bytes())]);
    let scan = spectro_io::scan(&source);
    assert!(scan.finds.is_empty());
    assert_eq!(scan.ignored, ["plain.sdf"]);
}

#[test]
fn what_the_format_forbids_is_not_written() {
    let good = nmredata::parse(ETHANOL).unwrap();
    type Spoil = fn(&mut Record);
    let broken: [(&str, Spoil); 9] = [
        ("occurs twice", |r| r.assignment.push(r.assignment[0].clone())),
        ("missing in the assignment", |r| r.couplings[0].a = "Z".into()),
        ("does not exist", |r| r.assignment[0].atoms.push(AtomRef::Atom(3))),
        ("frequency", |r| r.spectra[0].larmor_mhz = None),
        ("nuclei", |r| r.spectra[0].nuclei.clear()),
        ("usable number", |r| r.assignment[0].shift = Some(f64::NAN)),
        ("alternatives", |r| r.spectra[2].signals[0].at[1].ambiguous = false),
        ("two positions", |r| r.spectra[2].signals[0].at.truncate(1)),
        ("label", |r| r.assignment[0].label = "a\nb".into()),
    ];
    for (reason, spoil) in broken {
        let mut record = good.clone();
        spoil(&mut record);
        let error = record.to_sdf().expect_err(reason).to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    }
}

#[test]
fn free_text_cannot_break_the_file() {
    let mut record = nmredata::parse(ETHANOL).unwrap();
    record.solvent = Some(">  <NMREDATA_X>\n$$$$".into());
    record.ids = vec![("a b;=\\".into(), "1\n>  <NMREDATA_Y>\n\n$$$$ \\;\0 ".into())];
    record.spectra[0].pulse_sequence = Some("zg30\0 \u{1}".into());
    record.other = vec![("NOTE".into(), "one\n\n$$$$\n>  <NMREDATA_Z>\ntwo".into())];
    let text = record.to_sdf().unwrap();
    let again = nmredata::parse(&text).unwrap();
    assert_eq!(again.remarks, Vec::<String>::new());
    assert_eq!(again.solvent.as_deref(), Some("<NMREDATA_X> $$$$"));
    assert_eq!(again.ids, [("a_b___".to_owned(), "1 >  <NMREDATA_Y>  $$$$ /,".to_owned())]);
    assert_eq!(again.spectra[0].pulse_sequence.as_deref(), Some("zg30"));
    assert_eq!(again.other, [("NOTE".to_owned(), "one\ntwo".to_owned())]);
    assert_eq!(again.to_sdf().unwrap(), text);
    // The title is the first line of the record; found by the fuzzer.
    for (title, kept) in
        [("$$$$", ""), ("$$$$ Brucine", "Brucine"), ("> <NMREDATA_LEVEL>", "<NMREDATA_LEVEL>"), ("M  END", "M END")]
    {
        let mut titled = record.clone();
        titled.structure.title = title.into();
        let text = titled.to_sdf().unwrap();
        let again = nmredata::parse(&text).unwrap();
        assert_eq!(again.structure.title, kept, "{title}");
        assert_eq!(again.structure.atoms.len(), record.structure.atoms.len());
    }
}

fn label() -> impl Strategy<Value = String> {
    // Everything a chemist may use, the characters with a meaning included.
    "[A-Za-z0-9'(),/&=+*\\\\][A-Za-z0-9'(),/&=+* \\\\|;-]{0,6}[A-Za-z0-9')]"
}

fn shift() -> impl Strategy<Value = f64> {
    (-500_000i32..2_500_000).prop_map(|n| f64::from(n) / 1e4)
}

fn hertz() -> impl Strategy<Value = f64> {
    (-3000i32..30_000).prop_map(|n| f64::from(n) / 100.0)
}

fn structure() -> impl Strategy<Value = Structure> {
    let element = prop::sample::select(vec!["C", "C", "C", "N", "O", "S", "P", "Cl", "H", "Si", "B"]);
    let place = || (-99_999i32..99_999).prop_map(|n| f64::from(n) / 1e4);
    let atom =
        (element, place(), place(), -1i8..=1, 0u8..=3, prop::option::of(label()), prop::option::of(1u16..80), 0u8..=2)
            .prop_map(|(element, x, y, charge, hydrogens, label, isotope, unpaired)| Atom {
                element: element.to_owned(),
                position: [x, y, 0.0],
                charge,
                isotope,
                unpaired,
                hydrogens: if element == "H" { 0 } else { hydrogens },
                label,
            });
    (prop::collection::vec(atom, 1..40), "[A-Za-z0-9]{0,20}", any::<bool>())
        .prop_flat_map(|(atoms, title, chiral)| {
            let n = atoms.len();
            let drawn = prop::sample::select(vec![Drawn::Plain, Drawn::Up, Drawn::Down, Drawn::Either]);
            // A chain with branches: every atom is bound to an earlier one, at most three times.
            let bonds = prop::collection::vec((any::<prop::sample::Index>(), 1u8..=3, drawn), n - 1);
            (Just(atoms), Just(title), Just(chiral), bonds)
        })
        .prop_map(|(atoms, title, chiral, bonds)| {
            let mut taken = vec![0u32; atoms.len()];
            let mut list = Vec::new();
            for (i, (to, order, drawn)) in bonds.into_iter().enumerate() {
                let (a, b) = (to.index(i + 1), i + 1);
                if taken[a] + u32::from(order) <= 9 {
                    taken[a] += u32::from(order);
                    taken[b] += u32::from(order);
                    list.push(Bond { a, b, order, drawn });
                }
            }
            Structure { title, spatial: false, chiral, atoms, bonds: list }
        })
}

/// A record in which all labels exist, as the app would make it.
fn record() -> impl Strategy<Value = Record> {
    let index = any::<prop::sample::Index>;
    let assignment = prop::collection::btree_map(
        label().prop_filter("a shift", |l| l.parse::<f64>().is_err()),
        (prop::option::of(shift()), prop::collection::vec((index(), any::<bool>()), 0..4)),
        2..12,
    );
    let partners = move || prop::collection::vec((hertz(), prop::option::of(index())), 0..4);
    let number = || prop::option::of(prop_oneof![Just(0.0), 1e-12..1e12f64, -1e6..0.0f64]);
    let multiplet = (
        (shift(), prop::option::of(shift()), prop::collection::vec(index(), 0..3), any::<bool>()),
        (prop::option::of("[a-z ]{0,3}[a-z]"), partners(), number(), number(), number(), number(), number(), number()),
    );
    let side = move || prop_oneof![shift().prop_map(Err), prop::collection::vec(index(), 1..3).prop_map(Ok)];
    let peak = (side(), side(), number(), number(), prop::option::of(hertz()), partners(), partners(), number());
    let kinds = prop::sample::select(vec![
        ExperimentKind::Hsqc,
        ExperimentKind::Hmbc,
        ExperimentKind::Hmqc,
        ExperimentKind::Tocsy,
        ExperimentKind::HsqcTocsy,
    ]);
    let one = prop::collection::vec((any::<bool>(), prop::collection::vec(multiplet, 0..5)), 0..3);
    let two = prop::collection::vec((kinds, prop::collection::vec(peak, 0..5)), 0..3);
    let text = || prop::option::of("[A-Za-z0-9=()#/@\\\\\\[\\]+-]{0,30}[A-Za-z0-9)]");
    (structure(), assignment, partners(), one, two, (text(), text(), index(), any::<bool>())).prop_map(
        move |(structure, assignment, couplings, one, two, (smiles, inchi, extra, exchange))| {
            let labels: Vec<String> = assignment.keys().cloned().collect();
            let pick = |i: &prop::sample::Index| labels[i.index(labels.len())].clone();
            let several = |list: &[prop::sample::Index]| {
                let mut found: Vec<String> = Vec::new();
                for label in list.iter().map(pick) {
                    if !found.contains(&label) {
                        found.push(label);
                    }
                }
                found
            };
            let partner = |list: Vec<(f64, Option<prop::sample::Index>)>| -> Vec<PartnerCoupling> {
                list.into_iter().map(|(value, with)| PartnerCoupling { value, with: with.as_ref().map(pick) }).collect()
            };
            let atoms = structure.atoms.clone();
            let mut record = Record { version: "1.1".into(), structure, smiles, inchi, ..Record::default() };
            for (label, (shift, list)) in &assignment {
                let mut found = Vec::new();
                for (i, counted) in list {
                    let i = i.index(atoms.len());
                    let atom =
                        if *counted && atoms[i].element != "H" { AtomRef::HydrogensOf(i) } else { AtomRef::Atom(i) };
                    if !found.contains(&atom) {
                        found.push(atom);
                    }
                }
                let shift = shift.filter(|s| (s - 777.777).abs() > 1e-3);
                record.assignment.push(Signal { label: label.clone(), shift, atoms: found });
            }
            if exchange {
                record.interchangeable.push(vec![vec![labels[0].clone()], vec![labels[1].clone()]]);
                record.equivalent.push(labels[..2].to_vec());
            }
            for PartnerCoupling { value, with } in partner(couplings) {
                let coupling =
                    Coupling { a: pick(&extra), b: with.unwrap_or(labels[0].clone()), value, bonds: Some(3) };
                record.couplings.push(coupling);
            }
            for (carbon, signals) in one {
                let kind = if carbon { ExperimentKind::Carbon } else { ExperimentKind::Proton };
                let mut list = SignalList::new(kind, None, if carbon { "13C" } else { "1H" }, 100.62).unwrap();
                list.location = Some("file:./nmr/10".into());
                for ((shift, until, at, ambiguous), (multiplicity, couplings, n, e, i, w, t1, t2)) in signals {
                    let at = several(&at);
                    let ambiguous = ambiguous && at.len() > 1;
                    list.signals.push(ListedSignal {
                        at: vec![Position { shift: Some(shift), until, labels: at, ambiguous }],
                        multiplicity: multiplicity.map(|m| m.trim().to_owned()),
                        couplings: partner(couplings),
                        nuclei: n,
                        integral: e,
                        intensity: i,
                        width_hz: w,
                        t1_s: t1,
                        t2_s: t2,
                        ..ListedSignal::default()
                    });
                }
                record.spectra.push(list);
            }
            for (kind, peaks) in two {
                let indirect = if kind == ExperimentKind::Tocsy { "1H" } else { "13C" };
                let mut list = SignalList::new(kind, Some(indirect), "1H", 400.13).unwrap();
                for (a, b, i, e, active, first, second, w) in peaks {
                    let side = |side: Result<Vec<prop::sample::Index>, f64>| match side {
                        Err(shift) => Position { shift: Some(shift), ..Position::default() },
                        Ok(list) => {
                            let labels = several(&list);
                            Position { ambiguous: labels.len() > 1, labels, ..Position::default() }
                        }
                    };
                    list.signals.push(ListedSignal {
                        at: vec![side(a), side(b)],
                        intensity: i,
                        integral: e,
                        active_coupling: active,
                        couplings_indirect: partner(first),
                        couplings: partner(second),
                        width_hz: w,
                        ..ListedSignal::default()
                    });
                }
                record.spectra.push(list);
            }
            record
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 600, ..ProptestConfig::default() })]

    #[test]
    fn what_is_written_is_read_again(record in record()) {
        let text = record.to_sdf().map_err(|e| TestCaseError::fail(e.to_string()))?;
        let again = nmredata::parse(&text).map_err(|e| TestCaseError::fail(format!("{e}\n{text}")))?;
        prop_assert_eq!(&again, &record, "{}", text);
    }
}
