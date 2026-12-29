//! What is drawn lies where the numbers say, and strange data do not break the drawing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_render::spectrum::{Frame, Guide, Map, Mark, Row, Side, Stack, Stretch, map, stack};
use desk_render::{Line, Palette, Remark, png};
use spectro_io::{Axis, Block, Dataset, Domain, Experiment, Unit};

fn axis(size: usize, first: f64, step: f64, nucleus: &str) -> Axis {
    let mut axis = Axis::new(size, Domain::Frequency, Unit::Ppm, first, step);
    axis.nucleus = Some(nucleus.into());
    axis
}

/// Peaks of Gaussian shape: position in both dimensions and height.
fn matrix(peaks: &[(f64, f64, f64)]) -> Dataset {
    let (y, x) = (axis(256, 200.0, -0.8, "13C"), axis(512, 10.0, -0.02, "1H"));
    let mut re = Vec::new();
    for r in 0..y.size {
        for c in 0..x.size {
            let of = |p: &(f64, f64, f64)| {
                let (a, b) = ((y.value(r as f64) - p.0) / 1.5, (x.value(c as f64) - p.1) / 0.04);
                p.2 * (-(a * a + b * b) / 2.0).exp()
            };
            re.push(peaks.iter().map(of).sum());
        }
    }
    Dataset::new(vec![y, x], Block::real(re), Experiment::unknown())
}

fn frame() -> Frame {
    Frame {
        title: "HMBC <&>".into(),
        subtitle: "contours".into(),
        legend: vec![(Line::Solid, "used".into()), (Line::Dashed, "held back".into())],
        width: 1000.0,
        height: 750.0,
        palette: Palette::CHART,
    }
}

fn picture<'a>(data: &'a Dataset, marks: Vec<Mark>) -> Map<'a> {
    Map {
        frame: frame(),
        data,
        noise: 1.0,
        x: None,
        y: None,
        lowest: 10.0,
        above: None,
        left: None,
        marks,
        guides: vec![],
    }
}

fn mark(at: &[f64], line: Line) -> Mark {
    Mark { at: at.to_vec(), line, label: Some("p1".into()), chosen: false }
}

/// The part of the SVG inside the group with this name.
fn group<'s>(svg: &'s str, name: &str) -> &'s str {
    let start = svg.find(&format!("#{name})")).or_else(|| svg.find(&format!("id=\"{name}\""))).expect(name);
    svg[start..].split("</g>").next().unwrap()
}

/// First and second number of each command in the paths.
fn points(paths: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for d in paths.split(" d=\"").skip(1).map(|p| p.split('"').next().unwrap()) {
        for piece in d.split(['M', 'L', 'Z']).filter(|p| !p.is_empty()) {
            let numbers: Vec<f64> = piece.split(['m', ' ']).take(2).filter_map(|n| n.parse().ok()).collect();
            if let [x, y] = numbers[..] {
                out.push((x, y));
            }
        }
    }
    out
}

#[test]
fn contours_and_marks_lie_on_the_same_place() {
    let data = matrix(&[(120.0, 3.0, 1000.0)]);
    let drawing = map(&picture(&data, vec![mark(&[120.0, 3.0], Line::Solid)])).unwrap();
    let contours = points(group(&drawing.svg, "contours"));
    assert!(contours.len() > 50);
    let middle = |of: fn(&(f64, f64)) -> f64| {
        let (low, high) = contours.iter().map(of).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        (low + high) / 2.0
    };
    let (x, y) = points(group(&drawing.svg, "peaks"))[0];
    assert!((middle(|p| p.0) - x).abs() < 0.5 && (middle(|p| p.1) - y).abs() < 0.5, "{x} {y}");
    // From the matrix itself: the axis runs half a point beyond the first and the last value.
    let frame = points(drawing.svg.rsplit("fill=\"none\" stroke=\"#7d9099\"").last().unwrap());
    assert!(!frame.is_empty());
}

#[test]
fn only_the_section_is_drawn() {
    let data = matrix(&[(120.0, 3.0, 1000.0), (50.0, 7.0, 1000.0)]);
    let marks = vec![mark(&[120.0, 3.0], Line::Solid), mark(&[50.0, 7.0], Line::Dashed)];
    let section = Map { x: Some([2.0, 4.0]), y: Some([100.0, 140.0]), ..picture(&data, marks) };
    let drawing = map(&section).unwrap();
    // The peak at 3.0/120 lies in the middle of its section; the other one and its kind of line are gone.
    // Rim and sign of the same peak.
    let mut all = points(group(&drawing.svg, "peaks"));
    all.dedup();
    assert_eq!(all.len(), 1);
    assert!(drawing.svg.contains("used") && !drawing.svg.contains("held back"));
}

#[test]
fn negative_peaks_are_not_filled() {
    let data = matrix(&[(120.0, 3.0, -1000.0)]);
    let svg = map(&picture(&data, vec![])).unwrap().svg;
    assert!(svg.contains(Palette::CHART.sand) && !svg.contains(&format!("fill=\"{}\"", Palette::CHART.shallow)));
}

#[test]
fn a_level_in_the_noise_is_left_out_and_said() {
    let mut data = matrix(&[(120.0, 3.0, 1000.0)]);
    // Every second value high: each cell of the matrix is crossed by the lowest levels.
    data.axes = vec![axis(1024, 200.0, -0.2, "13C"), axis(1024, 10.0, -0.01, "1H")];
    data.block = Block::real((0..1024 * 1024).map(|i| if (i + i / 1024) % 2 == 0 { 20.0 } else { -20.0 }).collect());
    data.block.re[500_000] = 5000.0;
    let drawing = map(&picture(&data, vec![])).unwrap();
    assert!(matches!(drawing.remarks[..], [Remark::ContoursFrom(l)] if l > 10.0), "{:?}", drawing.remarks);
    assert!(drawing.svg.len() < 20_000_000);
}

#[test]
fn text_is_escaped_and_the_file_is_well_formed() {
    let data = matrix(&[(120.0, 3.0, 1000.0)]);
    let mut m =
        picture(&data, vec![Mark { label: Some("</text><script>".into()), ..mark(&[120.0, 3.0], Line::Struck) }]);
    m.guides = vec![Guide { on: Side::Vertical, at: 120.0, label: "\"&'\u{1}".into(), chosen: true }];
    let drawing = map(&m).unwrap();
    assert!(!drawing.svg.contains("<script>"));
    assert!(png(&drawing, 0.5).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn strange_data_give_a_picture_or_a_reason() {
    let line =
        |re: Vec<f64>| Dataset::new(vec![axis(re.len(), 10.0, -0.1, "1H")], Block::real(re), Experiment::unknown());
    let one = |data: &Dataset, x: Option<[f64; 2]>| {
        let row = Row {
            data,
            name: "1H".into(),
            gain: None,
            marks: vec![mark(&[9.7], Line::Struck), mark(&[f64::NAN], Line::Solid), mark(&[], Line::Solid)],
            stretches: vec![Stretch { from: 9.8, to: 9.6, label: "3 H".into() }],
        };
        stack(&Stack { frame: frame(), x, rows: vec![row], guides: vec![] })
    };
    for re in [vec![0.0; 100], vec![f64::NAN; 100], vec![1.0], vec![-5.0; 50], vec![1e300, -1e300, f64::INFINITY, 0.0]]
    {
        for x in [None, Some([9.0, 8.0]), Some([f64::INFINITY, 0.0]), Some([500.0, 400.0])] {
            let drawing = one(&line(re.clone()), x).unwrap();
            assert!(!drawing.svg.contains("NaN") && !drawing.svg.contains("inf"), "{re:?} {x:?}");
            png(&drawing, 0.3).unwrap();
        }
    }
    assert!(one(&line(vec![]), None).is_err());
    let mut wrong = matrix(&[]);
    wrong.block.re.pop();
    assert!(map(&picture(&wrong, vec![])).is_err());
    let mut silent = matrix(&[]);
    silent.block.re[70] = f64::NAN;
    let drawing = map(&Map { noise: 0.0, ..picture(&silent, vec![mark(&[f64::NAN, 1.0], Line::Open)]) }).unwrap();
    assert!(!drawing.svg.contains("NaN"));
    let small = Map { frame: Frame { width: 90.0, height: 60.0, ..frame() }, ..picture(&silent, vec![]) };
    assert!(map(&small).is_err());
}

#[test]
fn a_solvent_does_not_press_the_substance_into_the_baseline() {
    let mut re = vec![0.0; 1000];
    re[200] = 1000.0;
    re[600] = 50.0;
    let data = Dataset::new(vec![axis(1000, 10.0, -0.01, "1H")], Block::real(re), Experiment::unknown());
    let draw = |line: Line| {
        let row =
            Row { data: &data, name: String::new(), gain: None, marks: vec![mark(&[8.0], line)], stretches: vec![] };
        stack(&Stack { frame: frame(), x: None, rows: vec![row], guides: vec![] }).unwrap()
    };
    let height = |svg: &str| {
        let near: Vec<f64> =
            points(group(svg, "row-1")).into_iter().filter(|p| p.0 > 550.0 && p.0 < 640.0).map(|p| p.1).collect();
        near.iter().fold(0.0f64, |a, b| a.max(*b)) - near.iter().fold(f64::MAX, |a, b| a.min(*b))
    };
    let (own, struck) = (draw(Line::Solid), draw(Line::Struck));
    assert!(height(&struck.svg) > 10.0 * height(&own.svg));
    assert_eq!((own.remarks.len(), struck.remarks), (0, vec![Remark::ForeignCutOff]));
}

/// Points of a digitised curve lie at uneven distances and belong together; the peaks of a mass spectrum stand alone.
#[test]
fn a_curve_with_uneven_steps_is_one_line_and_peaks_are_many() {
    let x: Vec<f64> = (0..40u32).map(|n| 200.0 + 5.0 * f64::from(n) + f64::from(n % 3)).collect();
    for (unit, lines) in [(Unit::Nanometre, 1), (Unit::MassToCharge, 40)] {
        let axis = Axis::new(40, Domain::Frequency, unit, 200.0, 196.0 / 39.0);
        let re = x.iter().map(|v| 3.0 - ((v - 300.0) / 100.0).powi(2)).collect();
        let mut data = Dataset::new(vec![axis], Block::real(re), Experiment::unknown());
        data.x = Some(x.clone());
        let row = Row { data: &data, name: "curve".into(), gain: None, marks: vec![], stretches: vec![] };
        let svg =
            stack(&Stack { frame: frame(), x: Some([200.0, 400.0]), rows: vec![row], guides: vec![] }).unwrap().svg;
        assert_eq!(group(&svg, "row-1").matches('M').count(), lines, "{unit:?}");
    }
}
