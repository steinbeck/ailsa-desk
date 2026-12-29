//! Spectra: a 2D spectrum as a chart with its 1D spectra along the edges ([`map`]), 1D spectra below each other over one
//! axis ([`stack`]).

use crate::palette::Palette;
use crate::png::RenderError;
use crate::scale::{Scale, axis_name, section, spread, ticks};
use crate::svg::{Anchor, Pen, Svg, Type, number};
use crate::{Drawing, Line, Remark, font};
use spectro_dsp::contours;
use spectro_io::{Axis, Dataset, Domain, Unit};
use std::fmt::Write;

/// Segments above which contours are left out: more is a black area and makes a file nobody can open.
const MOST_SEGMENTS: usize = 500_000;
/// Contours above the lowest one.
const MOST_LEVELS: usize = 28;
/// Ratio of neighbouring contours, as on the screen.
pub const CONTOUR_FACTOR: f64 = 1.35;

/// A peak.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Position, slowest dimension first.
    pub at: Vec<f64>,
    pub line: Line,
    pub label: Option<String>,
    /// Emphasised.
    pub chosen: bool,
}

/// A known position: a line across the picture, with its name at the edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    /// Along the horizontal axis (drawn as a vertical line) or along the vertical one.
    pub on: Side,
    pub at: f64,
    pub label: String,
    pub chosen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Horizontal,
    Vertical,
}

/// A stretch below a 1D spectrum with what it stands for: `3 H`.
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub label: String,
}

/// Everything around the spectrum.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub title: String,
    /// Section, lowest contour, processing: what one has to know to read the picture.
    pub subtitle: String,
    /// What the kinds of line mean; only those that occur are drawn.
    pub legend: Vec<(Line, String)>,
    pub width: f64,
    pub height: f64,
    pub palette: Palette,
}

/// A 2D spectrum.
pub struct Map<'a> {
    pub frame: Frame,
    pub data: &'a Dataset,
    /// Standard deviation of the noise.
    pub noise: f64,
    pub x: Option<[f64; 2]>,
    pub y: Option<[f64; 2]>,
    /// Lowest contour in multiples of the noise.
    pub lowest: f64,
    /// 1D spectra or projections along the upper and the left edge.
    pub above: Option<&'a Dataset>,
    pub left: Option<&'a Dataset>,
    pub marks: Vec<Mark>,
    pub guides: Vec<Guide>,
}

/// One of several 1D spectra over a common axis.
pub struct Row<'a> {
    pub data: &'a Dataset,
    pub name: String,
    /// Height relative to the highest line of the whole spectrum. Without it the highest line of the section fills the row.
    pub gain: Option<f64>,
    pub marks: Vec<Mark>,
    pub stretches: Vec<Stretch>,
}

/// 1D spectra below each other.
pub struct Stack<'a> {
    pub frame: Frame,
    pub x: Option<[f64; 2]>,
    pub rows: Vec<Row<'a>>,
    pub guides: Vec<Guide>,
}

const PAD: f64 = 12.0;
const TEXT: f64 = 12.0;
const SMALL: f64 = 11.0;

/// Room above a spectrum for names written upright.
fn band<'n>(names: impl Iterator<Item = &'n str>) -> f64 {
    names.map(|n| font::width(n, SMALL) * 1.05 + 20.0).fold(0.0, f64::max)
}

struct Room {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// Title above and legend below; returns what is left for the spectrum.
fn furnish(svg: &mut Svg, frame: &Frame, used: &[Line]) -> Room {
    let p = &frame.palette;
    let mut top = PAD;
    if !frame.title.is_empty() {
        svg.text(PAD, top + 13.0, &frame.title, Type::new(15.0, p.ink).bold());
        let after = PAD + font::width(&frame.title, 15.0) * 1.06 + 14.0;
        let fits = after + font::width(&frame.subtitle, SMALL) < frame.width - PAD;
        if !fits && !frame.subtitle.is_empty() {
            svg.text(PAD, top + 29.0, &frame.subtitle, Type::new(SMALL, p.ink_soft));
            top += 16.0;
        } else {
            svg.text(after, top + 13.0, &frame.subtitle, Type::new(SMALL, p.ink_soft));
        }
        top += 22.0;
    }
    let mut bottom = frame.height - PAD;
    let entries: Vec<&(Line, String)> = frame.legend.iter().filter(|(line, _)| used.contains(line)).collect();
    if !entries.is_empty() {
        let mut x = PAD;
        let y = bottom - 7.0;
        svg.open("legend");
        for (line, words) in entries {
            pill(svg, x + 8.0, y, *line, p);
            svg.text(x + 20.0, y + 4.0, words, Type::new(SMALL, p.ink_soft));
            x += 20.0 + font::width(words, SMALL) + 18.0;
        }
        svg.close();
        bottom -= 22.0;
    }
    Room { left: PAD, top, right: frame.width - PAD, bottom }
}

/// The sign of a peak in a 2D spectrum; its line tells how certain it is.
fn pill(svg: &mut Svg, x: f64, y: f64, line: Line, p: &Palette) {
    let (x, y) = (number(x, 2), number(y, 2));
    let shape = format!("M{x} {y}m-1 -5.5h2a5.5 5.5 0 0 1 0 11h-2a5.5 5.5 0 0 1 0 -11z");
    // A rim of paper, so that the sign can be told from strong contours without colour as well.
    let rim = Pen::new(p.paper, 3.4).opacity(0.6);
    match line {
        Line::Open => svg.line(&format!("M{x} {y}m-4.5 0h9m-4.5 -4.5v9"), rim),
        _ => svg.line(&shape, rim),
    }
    match line {
        Line::Solid => svg.line(&shape, Pen::new(p.mark, 1.3)),
        Line::Dashed => svg.line(&shape, Pen::new(p.mark, 1.3).dashed("3 2.4")),
        Line::Dotted => svg.line(&shape, Pen::new(p.mark, 2.2).dashed("0.1 3.8")),
        Line::Struck => {
            svg.line(&shape, Pen::new(p.ink_soft, 1.1));
            svg.line(&format!("M{x} {y}m-6 5l12 -10"), Pen::new(p.ink_soft, 1.1));
        }
        Line::Open => svg.line(&format!("M{x} {y}m-4.5 0h9m-4.5 -4.5v9"), Pen::new(p.mark, 1.2)),
    }
}

fn axis_below(svg: &mut Svg, scale: &Scale, y: f64, name: &str, p: &Palette) {
    svg.open("axis-x");
    let mut d = String::new();
    let name_from = scale.start + scale.length - font::width(name, TEXT) - 8.0;
    for tick in ticks(scale, 58.0) {
        let x = scale.place(tick.value);
        let _ = write!(d, "M{} {}v{}", number(x, 2), number(y, 2), if tick.text.is_some() { 6 } else { 3 });
        if let Some(text) = tick.text {
            let half = font::width(&text, TEXT) / 2.0;
            if x - half > scale.start - 14.0 && x + half < name_from {
                svg.text(x, y + 19.0, &text, Type::new(TEXT, p.ink).anchor(Anchor::Middle));
            }
        }
    }
    svg.line(&d, Pen::new(p.rule_strong, 1.0));
    svg.text(scale.start + scale.length, y + 19.0, name, Type::new(TEXT, p.ink).anchor(Anchor::End));
    svg.close();
}

fn axis_right(svg: &mut Svg, scale: &Scale, x: f64, name: &str, p: &Palette) {
    svg.open("axis-y");
    let mut d = String::new();
    for tick in ticks(scale, 40.0) {
        let y = scale.place(tick.value);
        let _ = write!(d, "M{} {}h{}", number(x, 2), number(y, 2), if tick.text.is_some() { 6 } else { 3 });
        if let Some(text) = tick.text.filter(|_| y > scale.start + 6.0) {
            svg.text(x + 9.0, y + 4.0, &text, Type::new(TEXT, p.ink));
        }
    }
    svg.line(&d, Pen::new(p.rule_strong, 1.0));
    svg.text(x + 48.0, scale.start - 6.0, name, Type::new(TEXT, p.ink).anchor(Anchor::End));
    svg.close();
}

/// Points of a curve, as positions along the axis and across it. Where several values fall on the same place, the smallest
/// and the largest are kept, so that no line gets lost.
fn curve(data: &Dataset, scale: &Scale, across: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
    let Some(axis) = data.axes.first() else { return Vec::new() };
    let values = &data.block.re;
    let from = axis.index(scale.from);
    let per = (axis.index(scale.to) - from) / scale.length;
    let mut out = Vec::new();
    if !per.is_finite() || per == 0.0 || values.is_empty() {
        return out;
    }
    let last = values.len() - 1;
    let clip = |i: f64| (i.max(0.0) as usize).min(last);
    if per.abs() <= 1.5 {
        let end = from + per * scale.length;
        let (a, b) = (clip(from.min(end).floor() - 1.0), clip(from.max(end).ceil() + 1.0));
        for (i, v) in values.iter().enumerate().take(b + 1).skip(a).filter(|(_, v)| v.is_finite()) {
            out.push((scale.start + (i as f64 - from) / per, across(*v)));
        }
        return out;
    }
    let columns = (scale.length * 2.0).ceil() as usize;
    for c in 0..columns {
        let p = from + c as f64 / 2.0 * per;
        let q = p + per / 2.0;
        let (a, b) = (p.min(q).ceil().max(0.0) as usize, (p.max(q).ceil().max(0.0) as usize).min(values.len()));
        if b <= a {
            continue;
        }
        let (mut low, mut high) = ((a, f64::INFINITY), (a, f64::NEG_INFINITY));
        for (i, v) in values.iter().enumerate().take(b).skip(a).filter(|(_, v)| v.is_finite()) {
            if *v < low.1 {
                low = (i, *v);
            }
            if *v > high.1 {
                high = (i, *v);
            }
        }
        if low.1 > high.1 {
            continue;
        }
        let place = scale.start + c as f64 / 2.0;
        let ((_, first), (_, second)) = if (low.0 <= high.0) == (per > 0.0) { (low, high) } else { (high, low) };
        out.push((place, across(first)));
        if first != second {
            out.push((place, across(second)));
        }
    }
    out
}

fn path(points: &[(f64, f64)], turned: bool) -> String {
    let mut d = String::with_capacity(points.len() * 12);
    for (i, (along, across)) in points.iter().enumerate() {
        let (x, y) = if turned { (across, along) } else { (along, across) };
        let _ = write!(d, "{}{} {}", if i == 0 { 'M' } else { 'L' }, number(*x, 2), number(*y, 2));
    }
    d
}

/// Lowest and highest value in the visible part.
fn extremes(data: &Dataset, scale: &Scale) -> (f64, f64) {
    without_foreign(data, scale, &[])
}

/// The same without the lines that are not the substance: a solvent would press everything else into the baseline.
fn without_foreign(data: &Dataset, scale: &Scale, marks: &[&Mark]) -> (f64, f64) {
    let Some(axis) = data.axes.first() else { return (0.0, 0.0) };
    let mut values: Vec<f64> = data.block.re.clone();
    for mark in marks.iter().filter(|m| m.line == Line::Struck) {
        let Some(at) = mark.at.first().map(|v| axis.index(*v).round()).filter(|i| *i >= 0.0) else { continue };
        let at = at as usize;
        let Some(foot) = data.block.re.get(at).map(|v| v.abs() * 0.02) else { continue };
        let ends = |v: &&f64| v.abs() > foot;
        let left = data.block.re[..at].iter().rev().take_while(ends).count();
        let right = data.block.re[at..].iter().take_while(ends).count();
        values[at - left..at + right].fill(0.0);
    }
    let (a, b) = (axis.index(scale.from), axis.index(scale.to));
    let (from, to) = (a.min(b).floor().max(0.0) as usize, a.max(b).ceil().max(0.0) as usize);
    range(values.iter().take(to.saturating_add(1)).skip(from))
}

fn range<'v>(values: impl Iterator<Item = &'v f64>) -> (f64, f64) {
    values.filter(|v| v.is_finite()).fold((0.0, 0.0), |(low, high), v| (low.min(*v), high.max(*v)))
}

/// Names along the edge, moved apart, with a small line to the place they belong to.
fn guide_names(svg: &mut Svg, guides: &[&Guide], scale: &Scale, edge: f64, side: Side, p: &Palette) {
    let mut sorted: Vec<(&&Guide, f64)> = guides.iter().map(|g| (g, scale.place(g.at))).collect();
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let places: Vec<f64> = sorted.iter().map(|g| g.1).collect();
    let names = spread(&places, 12.5, scale.start + 5.0, scale.start + scale.length - 5.0);
    for ((guide, at), name) in sorted.into_iter().zip(names) {
        let colour = if guide.chosen { p.mark } else { p.ink };
        let look = if guide.chosen { Type::new(SMALL, colour).bold() } else { Type::new(SMALL, colour) };
        let (at2, name2, e) = (number(at, 2), number(name, 2), |by: f64| number(edge + by, 2));
        match side {
            Side::Horizontal => {
                svg.line(&format!("M{name2} {}V{}L{at2} {}", e(-12.0), e(-9.0), e(-1.0)), Pen::new(p.rule_strong, 0.8));
                svg.text(name + 4.0, edge - 14.0, &guide.label, look.turned(-90.0));
            }
            Side::Vertical => {
                svg.line(&format!("M{} {name2}H{}L{} {at2}", e(-12.0), e(-9.0), e(-1.0)), Pen::new(p.rule_strong, 0.8));
                svg.text(edge - 14.0, name + 4.0, &guide.label, look.anchor(Anchor::End));
            }
        }
    }
}

fn drawable(data: &Dataset) -> bool {
    data.is_consistent() && data.axes.iter().all(|a| a.size > 0)
}

fn frequency_axes(data: &Dataset) -> Result<(&Axis, &Axis), RenderError> {
    match data.axes.as_slice() {
        [y, x] if x.domain == Domain::Frequency && y.domain == Domain::Frequency && drawable(data) => Ok((y, x)),
        _ => Err(RenderError::Svg("this is not a 2D spectrum".to_owned())),
    }
}

/// Draws a 2D spectrum.
pub fn map(m: &Map<'_>) -> Result<Drawing, RenderError> {
    let p = &m.frame.palette;
    let (y_axis, x_axis) = frequency_axes(m.data)?;
    let (xs, ys) = (section(x_axis, m.x), section(y_axis, m.y));
    let mut svg = Svg::new(m.frame.width, m.frame.height, p.paper, &m.frame.title);
    let mut remarks = Vec::new();

    let inside = |g: &&Guide| {
        let [a, b] = if g.on == Side::Horizontal { xs } else { ys };
        g.at >= a.min(b) && g.at <= a.max(b)
    };
    let of = |side: Side| m.guides.iter().filter(|g| g.on == side).filter(inside).collect::<Vec<_>>();
    let (columns, rows) = (of(Side::Horizontal), of(Side::Vertical));
    let shown = |mark: &&Mark| {
        let between = |v: Option<&f64>, [a, b]: [f64; 2]| v.is_some_and(|v| *v >= a.min(b) && *v <= a.max(b));
        between(mark.at.first(), ys) && between(mark.at.get(1), xs)
    };
    let marks: Vec<&Mark> = m.marks.iter().filter(shown).collect();
    let used: Vec<Line> = marks.iter().map(|mark| mark.line).collect();

    let mut room = furnish(&mut svg, &m.frame, &used);
    let above = if m.above.is_some() { 58.0 } else { 0.0 };
    let beside = if m.left.is_some() { 48.0 } else { 0.0 };
    let names_above = band(columns.iter().map(|g| g.label.as_str()));
    let names_beside = if rows.is_empty() {
        0.0
    } else {
        rows.iter().map(|g| font::width(&g.label, SMALL)).fold(0.0, f64::max) * 1.05 + 16.0
    };
    room.top += names_above + above + if above + names_above == 0.0 { 14.0 } else { 0.0 };
    room.left += names_beside + beside;
    room.right -= 50.0;
    room.bottom -= 26.0;
    let (width, height) = (room.right - room.left, room.bottom - room.top);
    if width < 40.0 || height < 40.0 {
        return Err(RenderError::Size(m.frame.width as u32, m.frame.height as u32));
    }
    let x = Scale { from: xs[0], to: xs[1], start: room.left, length: width };
    let y = Scale { from: ys[0], to: ys[1], start: room.top, length: height };

    // Edges: the 1D spectra belong to the chart, so the guides run through them.
    if let Some(data) = m.above {
        let (low, high) = extremes(data, &x);
        let most = high.max(-low).max(1e-300);
        svg.open_clipped("edge-above", room.left, room.top - above, width, above);
        svg.line(&path(&curve(data, &x, |v| room.top - 4.0 - v / most * (above - 8.0)), false), Pen::new(p.sea, 0.9));
        svg.close();
    }
    if let Some(data) = m.left {
        let (low, high) = extremes(data, &y);
        let most = high.max(-low).max(1e-300);
        svg.open_clipped("edge-left", room.left - beside, room.top, beside, height);
        svg.line(&path(&curve(data, &y, |v| room.left - 4.0 - v / most * (beside - 8.0)), true), Pen::new(p.sea, 0.9));
        svg.close();
    }
    guide_names(&mut svg, &columns, &x, room.top - above, Side::Horizontal, p);
    guide_names(&mut svg, &rows, &y, room.left - beside, Side::Vertical, p);

    let traced = contour_paths(m, x_axis, y_axis, &x, &y);
    if let Some(from) = traced.from {
        remarks.push(Remark::ContoursFrom(from));
    }
    svg.open_clipped("spectrum", room.left, room.top, width, height);
    if let Some(lowest) = traced.positive.first() {
        svg.area(lowest, p.shallow);
    }
    // Behind the contours, so that an emphasised peak stays visible.
    for mark in marks.iter().filter(|m| m.chosen) {
        let (Some(h), Some(v)) = (mark.at.get(1), mark.at.first()) else { continue };
        let (h, v) = (number(x.place(*h), 2), number(y.place(*v), 2));
        svg.area(&format!("M{h} {v}m-13 0a13 13 0 1 0 26 0a13 13 0 1 0 -26 0z"), p.mark_soft);
    }
    let guide_pen = |g: &Guide| if g.chosen { Pen::new(p.mark, 1.0) } else { Pen::new(p.ink_soft, 0.7).opacity(0.45) };
    svg.close();
    svg.open("guides");
    for g in &columns {
        svg.line(
            &format!("M{} {}V{}", number(x.place(g.at), 2), number(room.top - above, 2), number(room.bottom, 2)),
            guide_pen(g),
        );
    }
    for g in &rows {
        svg.line(
            &format!("M{} {}H{}", number(room.left - beside, 2), number(y.place(g.at), 2), number(room.right, 2)),
            guide_pen(g),
        );
    }
    svg.close();
    svg.open_clipped("contours", room.left, room.top, width, height);
    for (k, d) in traced.positive.iter().enumerate() {
        svg.line(d, Pen::new(p.sea, if k == 0 { 0.8 } else { 0.55 }));
    }
    for (k, d) in traced.negative.iter().enumerate() {
        svg.line(d, Pen::new(p.sand, if k == 0 { 0.8 } else { 0.55 }));
    }
    svg.close();
    svg.open_clipped("peaks", room.left, room.top, width, height);
    for mark in &marks {
        let (Some(h), Some(v)) = (mark.at.get(1), mark.at.first()) else { continue };
        pill(&mut svg, x.place(*h), y.place(*v), mark.line, p);
    }
    svg.close();
    let left_out = mark_names(&mut svg, &marks, &x, &y, p);
    if left_out > 0 {
        remarks.push(Remark::LabelsLeftOut(left_out));
    }
    svg.line(
        &format!(
            "M{} {}h{}v{}h{}z",
            number(room.left, 2),
            number(room.top, 2),
            number(width, 2),
            number(height, 2),
            number(-width, 2)
        ),
        Pen::new(p.rule_strong, 1.0),
    );
    axis_below(&mut svg, &x, room.bottom, &axis_name(x_axis), p);
    axis_right(&mut svg, &y, room.right, &axis_name(y_axis), p);
    Ok(Drawing { svg: svg.finish(), width: m.frame.width, height: m.frame.height, remarks })
}

struct Traced {
    /// One path per level, lowest first.
    positive: Vec<String>,
    negative: Vec<String>,
    /// Lowest level drawn in multiples of the noise, if it is not the one asked for.
    from: Option<f64>,
}

fn contour_paths(m: &Map<'_>, x_axis: &Axis, y_axis: &Axis, x: &Scale, y: &Scale) -> Traced {
    // Cut out the visible part with one point around it, and a rim of zeros, so that every line is closed.
    let span = |axis: &Axis, s: &Scale| {
        let (a, b) = (axis.index(s.from), axis.index(s.to));
        let last = axis.size as f64 - 1.0;
        ((a.min(b).floor() - 1.0).clamp(0.0, last) as usize, (a.max(b).ceil() + 1.0).clamp(0.0, last) as usize)
    };
    let ((c0, c1), (r0, r1)) = (span(x_axis, x), span(y_axis, y));
    let (columns, rows) = (c1 - c0 + 3, r1 - r0 + 3);
    let mut part = vec![0.0; columns * rows];
    for r in r0..=r1 {
        let from = &m.data.block.re[r * x_axis.size + c0..=r * x_axis.size + c1];
        let start = (r - r0 + 1) * columns + 1;
        for (to, v) in part[start..].iter_mut().zip(from) {
            *to = if v.is_finite() { *v } else { 0.0 };
        }
    }
    let (low, high) = range(part.iter());
    let base = (m.lowest.abs() * m.noise).max(1e-300);
    let up = |most: f64| (0..MOST_LEVELS).map(|k| base * CONTOUR_FACTOR.powi(k as i32)).take_while(move |l| *l < most);
    let positive: Vec<f64> = up(high).collect();
    let negative: Vec<f64> = up(-low).map(|l| -l).collect();
    let all: Vec<f64> = positive.iter().chain(&negative).copied().collect();
    let found = contours::trace(&part, rows, columns, &all, MOST_SEGMENTS);
    let from =
        found.left_out.iter().map(|l| l.abs()).reduce(f64::max).map(|l| l * CONTOUR_FACTOR / m.noise.max(1e-300));
    let place = |[c, r]: [f32; 2]| {
        (x.place(x_axis.value(f64::from(c) + c0 as f64 - 1.0)), y.place(y_axis.value(f64::from(r) + r0 as f64 - 1.0)))
    };
    let mut paths = found.levels.iter().map(|level| {
        let mut d = String::new();
        for line in &level.lines {
            closed(&mut d, line.iter().map(|q| place(*q)));
        }
        d
    });
    let positive = paths.by_ref().take(positive.len()).filter(|d| !d.is_empty()).collect();
    Traced { positive, negative: paths.filter(|d| !d.is_empty()).collect(), from }
}

/// Appends a closed line, without points that nobody can tell apart.
fn closed(d: &mut String, points: impl Iterator<Item = (f64, f64)>) {
    const NEAR: f64 = 0.22;
    let mut last: Option<(f64, f64)> = None;
    let mut count = 0;
    let start = d.len();
    let mut points = points.peekable();
    while let Some(q) = points.next() {
        // The last point repeats the first.
        if points.peek().is_none() && count > 0 {
            break;
        }
        if last.is_some_and(|l| (l.0 - q.0).abs() < NEAR && (l.1 - q.1).abs() < NEAR) {
            continue;
        }
        let _ = write!(d, "{}{} {}", if count == 0 { 'M' } else { 'L' }, number(q.0, 1), number(q.1, 1));
        last = Some(q);
        count += 1;
    }
    if count < 3 { d.truncate(start) } else { d.push('Z') }
}

type Box4 = [f64; 4];

fn overlap(a: &Box4, b: &Box4) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Writes names next to the peaks where there is room; returns how many found none.
fn mark_names(svg: &mut Svg, marks: &[&Mark], x: &Scale, y: &Scale, p: &Palette) -> usize {
    let at = |m: &Mark| Some((x.place(*m.at.get(1)?), y.place(*m.at.first()?)));
    let mut taken: Vec<Box4> =
        marks.iter().filter_map(|m| at(m)).map(|(h, v)| [h - 6.5, v - 5.5, h + 6.5, v + 5.5]).collect();
    let mut left_out = 0;
    svg.open("peak-names");
    for mark in marks {
        let (Some(label), Some((h, v))) = (&mark.label, at(mark)) else { continue };
        let (w, t) = (font::width(label, SMALL) + 2.0, SMALL);
        let places = [
            (9.0, 4.0),
            (-9.0 - w, 4.0),
            (-w / 2.0, -8.5),
            (-w / 2.0, 8.0 + t * 0.8),
            (7.0, -6.0),
            (7.0, 13.0),
            (-7.0 - w, -6.0),
            (-7.0 - w, 13.0),
        ];
        let free = places.iter().find_map(|(dx, dy)| {
            let b = [h + dx, v + dy - t * 0.8, h + dx + w, v + dy + t * 0.15];
            let inside = b[0] > x.start && b[2] < x.start + x.length && b[1] > y.start && b[3] < y.start + y.length;
            (inside && !taken.iter().any(|o| overlap(o, &b))).then_some(b)
        });
        let Some(b) = free else {
            left_out += 1;
            continue;
        };
        let colour = if mark.line == Line::Struck { p.ink_soft } else { p.mark };
        svg.text(b[0] + 1.0, b[3] - t * 0.15, label, Type::new(t, colour).halo(p.paper));
        taken.push(b);
    }
    svg.close();
    left_out
}

/// Draws 1D spectra below each other.
pub fn stack(s: &Stack<'_>) -> Result<Drawing, RenderError> {
    let p = &s.frame.palette;
    let first = s.rows.first().and_then(|r| r.data.axes.first());
    let Some(axis) = first.filter(|_| s.rows.iter().all(|r| r.data.dimensions() == 1 && drawable(r.data))) else {
        return Err(RenderError::Svg("there is no 1D spectrum to draw".to_owned()));
    };
    let xs = section(axis, s.x);
    let mut svg = Svg::new(s.frame.width, s.frame.height, p.paper, &s.frame.title);
    let shown = |at: f64| at >= xs[0].min(xs[1]) && at <= xs[0].max(xs[1]);
    let used: Vec<Line> = Vec::new();
    let mut room = furnish(&mut svg, &s.frame, &used);
    let guides: Vec<&Guide> = s.guides.iter().filter(|g| g.on == Side::Horizontal && shown(g.at)).collect();
    room.left += 2.0;
    room.right -= 2.0;
    room.bottom -= 26.0;
    room.top += band(guides.iter().map(|g| g.label.as_str()));
    let x = Scale { from: xs[0], to: xs[1], start: room.left, length: room.right - room.left };
    let marks: Vec<Vec<&Mark>> =
        s.rows.iter().map(|r| r.marks.iter().filter(|m| m.at.first().is_some_and(|v| shown(*v))).collect()).collect();
    let stretches: Vec<Vec<&Stretch>> =
        s.rows.iter().map(|r| r.stretches.iter().filter(|i| shown((i.from + i.to) / 2.0)).collect()).collect();
    let names: Vec<f64> = marks.iter().map(|m| band(m.iter().filter_map(|m| m.label.as_deref()))).collect();
    let bands: f64 = names.iter().sum::<f64>() + stretches.iter().filter(|i| !i.is_empty()).count() as f64 * 24.0;
    let each = (room.bottom - room.top - bands) / s.rows.len() as f64;
    if each < 24.0 || x.length < 40.0 {
        return Err(RenderError::Size(s.frame.width as u32, s.frame.height as u32));
    }
    svg.open("guides");
    for g in &guides {
        let pen = if g.chosen { Pen::new(p.mark, 1.0) } else { Pen::new(p.ink_soft, 0.7).opacity(0.45) };
        svg.line(&format!("M{} {}V{}", number(x.place(g.at), 2), number(room.top, 2), number(room.bottom, 2)), pen);
    }
    svg.close();
    guide_names(&mut svg, &guides, &x, room.top, Side::Horizontal, p);

    let mut top = room.top;
    let mut cut_off = 0;
    for (k, (((row, marks), stretches), band)) in s.rows.iter().zip(&marks).zip(&stretches).zip(names).enumerate() {
        let (low, high) = match row.gain {
            Some(_) => range(row.data.block.re.iter()),
            None => {
                let all = extremes(row.data, &x);
                let own = without_foreign(row.data, &x, marks);
                if own.1 > 0.0 && own.1 < 0.7 * all.1 {
                    cut_off += 1;
                    (all.0.max(-own.1), own.1)
                } else {
                    all
                }
            }
        };
        let bottom = top + band + each;
        // Negative signals get as much room as they need.
        let below = if low < -0.12 * high { (-low / (high - low)).clamp(0.1, 0.9) } else { 0.04 };
        let (up, down) = ((each - 10.0) * (1.0 - below), (each - 10.0) * below);
        let zero = bottom - 3.0 - down;
        let unit = (up / high.max(1e-300)).min(if below > 0.05 { down / (-low).max(1e-300) } else { f64::INFINITY });
        let unit = unit * row.gain.unwrap_or(1.0);
        svg.open_clipped(&format!("row-{}", k + 1), room.left, top + band, x.length, each);
        let cut = |v: f64| (zero - v * unit).clamp(top - 80.0, bottom + 50.0);
        match &row.data.x {
            None => svg.line(&path(&curve(row.data, &x, cut), false), Pen::new(p.sea, 1.0)),
            // Points of a digitised curve lie at uneven distances, but belong together.
            Some(at) if axis.unit != Unit::MassToCharge => {
                let points: Vec<(f64, f64)> = at
                    .iter()
                    .zip(&row.data.block.re)
                    .filter(|(a, v)| x.contains(**a) && v.is_finite())
                    .map(|(a, v)| (x.place(*a), cut(*v)))
                    .collect();
                svg.line(&path(&points, false), Pen::new(p.sea, 1.0));
            }
            Some(at) => svg.line(&sticks(at, &row.data.block.re, &x, zero, cut), Pen::new(p.sea, 1.0)),
        }
        svg.close();
        peak_numbers(&mut svg, marks, row.data, &x, top + band, cut, p);
        svg.text(room.left + 2.0, top + band + 14.0, &row.name, Type::new(TEXT, p.ink).bold().halo(p.paper));
        top = bottom;
        if !stretches.is_empty() {
            brackets(&mut svg, stretches, &x, top + 5.0, p);
            top += 24.0;
        }
        if k + 1 < s.rows.len() {
            svg.line(
                &format!("M{} {}h{}", number(room.left, 2), number(top, 2), number(x.length, 2)),
                Pen::new(p.rule, 0.8),
            );
        }
    }
    svg.line(
        &format!("M{} {}h{}", number(room.left, 2), number(room.bottom, 2), number(x.length, 2)),
        Pen::new(p.rule_strong, 1.0),
    );
    axis_below(&mut svg, &x, room.bottom, &axis_name(axis), p);
    let remarks = if cut_off > 0 { vec![Remark::ForeignCutOff] } else { Vec::new() };
    Ok(Drawing { svg: svg.finish(), width: s.frame.width, height: s.frame.height, remarks })
}

/// Peak lists without an axis of equal steps, such as mass spectra.
fn sticks(at: &[f64], values: &[f64], x: &Scale, zero: f64, cut: impl Fn(f64) -> f64) -> String {
    let mut d = String::new();
    for (position, value) in at.iter().zip(values).filter(|(a, v)| x.contains(**a) && v.is_finite()) {
        let _ = write!(d, "M{} {}V{}", number(x.place(*position), 2), number(zero, 2), number(cut(*value), 2));
    }
    d
}

/// Numbers above the lines, moved apart where lines are close.
fn peak_numbers(
    svg: &mut Svg,
    marks: &[&Mark],
    data: &Dataset,
    x: &Scale,
    edge: f64,
    cut: impl Fn(f64) -> f64,
    p: &Palette,
) {
    let mut sorted: Vec<(&&Mark, f64)> = marks.iter().filter_map(|m| Some((m, x.place(*m.at.first()?)))).collect();
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let places: Vec<f64> = sorted.iter().map(|m| m.1).collect();
    let names = spread(&places, 12.5, x.start + 5.0, x.start + x.length - 5.0);
    svg.open("peaks");
    for ((mark, at), name) in sorted.into_iter().zip(names) {
        let grey = mark.line == Line::Struck;
        let colour = if mark.chosen {
            p.mark
        } else if grey {
            p.ink_soft
        } else {
            p.ink
        };
        let height = data.axes.first().zip(mark.at.first()).and_then(|(axis, v)| {
            let i = axis.index(*v).round();
            (i >= 0.0).then(|| data.block.re.get(i as usize).copied())?
        });
        // The line ends above the signal, or stays short where the signal points downwards.
        let tip = height.filter(|h| *h > 0.0).map_or(edge + 2.0, |h| (cut(h) - 3.0).clamp(edge + 2.0, edge + 12.0));
        svg.line(
            &format!(
                "M{n} {}V{}L{a} {}V{}",
                number(edge - 10.0, 2),
                number(edge - 7.0, 2),
                number(edge, 2),
                number(tip, 2),
                n = number(name, 2),
                a = number(at, 2)
            ),
            Pen::new(if mark.chosen { p.mark } else { p.rule_strong }, 0.8),
        );
        let Some(label) = &mark.label else { continue };
        let look = Type::new(SMALL, colour).turned(-90.0).struck(grey);
        svg.text(name + 4.0, edge - 12.0, label, if mark.chosen { look.bold() } else { look });
    }
    svg.close();
}

/// Integrals: a line over the stretch, below it the number of protons.
fn brackets(svg: &mut Svg, stretches: &[&Stretch], x: &Scale, y: f64, p: &Palette) {
    let mut sorted: Vec<(&&Stretch, f64, f64)> = stretches
        .iter()
        .map(|s| {
            let (a, b) = (x.place(s.from), x.place(s.to));
            (s, a.min(b).max(x.start), a.max(b).min(x.start + x.length))
        })
        .collect();
    sorted.sort_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
    let widest = sorted.iter().map(|s| font::width(&s.0.label, SMALL)).fold(0.0, f64::max) + 5.0;
    let middles: Vec<f64> = sorted.iter().map(|s| (s.1 + s.2) / 2.0).collect();
    let names = spread(&middles, widest, x.start + widest / 2.0, x.start + x.length - widest / 2.0);
    svg.open("integrals");
    for ((s, a, b), name) in sorted.into_iter().zip(names) {
        svg.line(
            &format!("M{} {}v3H{}v-3", number(a, 2), number(y, 2), number(b.max(a + 1.0), 2)),
            Pen::new(p.mark, 1.0),
        );
        svg.text(name, y + 14.0, &s.label, Type::new(SMALL, p.mark).anchor(Anchor::Middle));
    }
    svg.close();
}
