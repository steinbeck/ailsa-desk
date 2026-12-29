//! Pictures of the spectra of the open project, drawn without the interface: for the AI, for the report and for people.

use crate::app::App;
use crate::scale::{Scale, scale};
use crate::why::{Why, because};
use desk_core::command::Region;
use desk_core::exec::Refusal;
use desk_core::model::{Atom, Id, Link, LinkStatus, Peak, PeakRole, Range, Spectrum, SpectrumKind};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Language, Text, fixed, ppm};
use desk_render::scale::nucleus_name;
use desk_render::spectrum::{CONTOUR_FACTOR, Frame, Guide, Map, Mark, Row, Side, Stack, Stretch, map, stack};
use desk_render::{Drawing, Line, Palette, Remark, png};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use spectro_dsp::slices::{self, Projection};
use spectro_io::Dataset;
use std::collections::BTreeSet;
use ts_rs::TS;

/// Longest edge of a picture for an AI in pixels.
pub const MOST_PIXELS_AI: u32 = 2000;
/// Longest edge of a picture for people.
const MOST_PIXELS: u32 = 8000;

/// Names written into a picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum Names {
    None,
    /// Shifts at 1D peaks and at the lines of the atoms.
    #[default]
    Shifts,
    /// Shifts and ids (`p41`, `a7`), so that peaks and atoms can be named in commands.
    Ids,
}

/// Which atoms are drawn as lines across a spectrum at their shifts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum AtomLines {
    None,
    /// Only those in `chosen`.
    Chosen,
    #[default]
    All,
}

/// Another trace below a 1D spectrum, over the same axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Below {
    /// A 1D spectrum with the same nucleus, or a 2D spectrum from which a slice is taken.
    pub spectrum: Id,
    /// For a 2D spectrum: position of the slice on its other axis in ppm. A row of the HMBC at a carbon shift shows by its
    /// line shape which of two overlapping protons answers.
    #[serde(default)]
    pub at: Option<f64>,
    /// Height relative to the highest line of the whole trace; without it the section fills the height.
    #[serde(default)]
    pub gain: Option<f64>,
}

/// What a picture of a spectrum shows. Everything but the spectrum may be left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(default)]
pub struct PictureWish {
    pub spectrum: Id,
    /// Section in ppm, slowest dimension first: 1D `[[8, 6]]`, HMBC `[[13C from, to], [1H from, to]]`. Without it the
    /// whole spectrum.
    pub region: Option<Region>,
    /// 2D: lowest contour in multiples of the noise. High levels show the certain correlations, low ones the weak.
    pub level: Option<f64>,
    /// 1D: height relative to the highest line of the whole spectrum. Without it the highest line of the section fills
    /// the picture.
    pub gain: Option<f64>,
    /// 1D: further traces below, over the same axis.
    pub below: Vec<Below>,
    /// Marks of the peaks and correlations.
    pub marks: bool,
    pub names: Names,
    pub atoms: AtomLines,
    /// Peaks, correlations and atoms to emphasise.
    pub chosen: Vec<Id>,
    /// Name, section and settings above the spectrum, and the meaning of the kinds of line below it.
    pub title: bool,
    pub legend: bool,
    /// Size in units of the drawing; text is 12 units high.
    pub width: f64,
    pub height: f64,
    /// Longest edge in pixels, for PNG.
    pub pixels: u32,
    /// Black and grey only.
    pub black: bool,
    #[ts(as = "Option<Language>")]
    #[schemars(skip)]
    pub language: Option<Language>,
}

impl Default for PictureWish {
    fn default() -> Self {
        Self {
            spectrum: "".into(),
            region: None,
            level: None,
            gain: None,
            below: Vec::new(),
            marks: true,
            names: Names::default(),
            atoms: AtomLines::default(),
            chosen: Vec::new(),
            title: true,
            legend: true,
            width: 1000.0,
            height: 750.0,
            pixels: 1600,
            black: false,
            language: None,
        }
    }
}

/// A drawing and what it shows in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub drawing: Drawing,
    pub text: Text,
    pixels: u32,
}

impl Picture {
    /// As PNG, no edge longer than `most` pixels.
    pub fn png(&self, most: u32) -> Result<Vec<u8>, Refusal> {
        let longest = self.drawing.width.max(self.drawing.height);
        let pixels = self.pixels.clamp(64, most.min(MOST_PIXELS));
        png(&self.drawing, f64::from(pixels) / longest).map_err(|e| cannot_draw(&e))
    }
}

fn cannot_draw(why: &impl Why) -> Refusal {
    Refusal {
        code: "picture".into(),
        text: because("The picture cannot be drawn: {}.", "Das Bild lässt sich nicht zeichnen: {}.", why),
    }
}

/// A picture of a spectrum for an AI: PNG, at most 2000 pixels wide and high, with what it shows in words.
pub fn render_spectrum(app: &App, wish: &PictureWish) -> Result<(Vec<u8>, Text), Refusal> {
    let picture = draw(app, wish)?;
    Ok((picture.png(MOST_PIXELS_AI)?, picture.text))
}

/// Where the contours start if nobody has chosen: low enough for weak correlations, above the noise. As in the interface.
pub fn usual_level(data: &Dataset, noise: f64) -> f64 {
    let most = data.block.re.iter().filter(|v| v.is_finite()).fold(0.0, |m: f64, v| m.max(v.abs()));
    (most / if noise > 0.0 { noise } else { 1.0 } * 0.018).clamp(7.0, 60.0)
}

pub fn draw(app: &App, wish: &PictureWish) -> Result<Picture, Refusal> {
    let size = [wish.width, wish.height];
    if size.iter().any(|s| !s.is_finite() || *s < 160.0 || *s > 6000.0) {
        return Err(Refusal::invalid(text!(
            "A picture has to be between 160 and 6000 units wide and high.",
            "Ein Bild muss zwischen 160 und 6000 Einheiten breit und hoch sein."
        )));
    }
    let state = app.state()?;
    let (spectrum, _) = app.loaded(&wish.spectrum)?;
    let Drawer { drawing, text } = match spectrum.axes.len() {
        1 => one_dimension(app, &state, wish)?,
        2 => two_dimensions(app, &state, wish)?,
        _ => return Err(cannot_draw(&text!("it has more than two dimensions", "es hat mehr als zwei Dimensionen"))),
    };
    let mut said = text;
    for remark in &drawing.remarks {
        let more = match remark {
            Remark::LabelsLeftOut(n) => text!(
                " {} names found no room; a smaller section shows them.",
                " Für {} Namen war kein Platz; ein kleinerer Ausschnitt zeigt sie."; n
            ),
            Remark::ForeignCutOff => text!(
                " Lines that do not belong to the substance are cut off at the top.",
                " Linien, die nicht zur Substanz gehören, sind oben abgeschnitten."
            ),
            Remark::ContoursFrom(level) => text!(
                " Contours below {:.0} × noise would fill the picture and were left out.",
                " Höhenlinien unter {:.0} × Rauschen würden das Bild füllen und fehlen."; level
            ),
        };
        said = Text::new(said.en + &more.en, said.de + &more.de);
    }
    Ok(Picture { drawing, text: said, pixels: wish.pixels })
}

struct Drawer {
    drawing: Drawing,
    text: Text,
}

fn excluded(role: PeakRole) -> bool {
    matches!(role, PeakRole::Solvent | PeakRole::Impurity | PeakRole::Artefact)
}

/// How certain a peak is: by its correlation, otherwise by what it is taken for.
pub fn line_of(peak: &Peak, link: Option<&Link>) -> Line {
    match link {
        _ if excluded(peak.role) => Line::Struck,
        None if peak.at.len() == 1 && peak.role == PeakRole::Signal => Line::Solid,
        None => Line::Open,
        Some(l) => line_of_link(l),
    }
}

pub fn line_of_link(link: &Link) -> Line {
    match link.status {
        LinkStatus::Rejected => Line::Struck,
        LinkStatus::Held => Line::Dashed,
        LinkStatus::Used if link.reach.is_some_and(|r| r[1] > 3) => Line::Dotted,
        LinkStatus::Used => Line::Solid,
    }
}

pub fn legend(language: Language) -> Vec<(Line, String)> {
    let words = [
        (Line::Solid, text!("used", "verwendet")),
        (Line::Dotted, text!("may span more bonds", "darf weiter reichen")),
        (Line::Dashed, text!("held back", "zurückgehalten")),
        (Line::Struck, text!("rejected", "verworfen")),
        (Line::Open, text!("not interpreted", "nicht gedeutet")),
    ];
    words.into_iter().map(|(line, words)| (line, words.get(language).to_owned())).collect()
}

/// Peaks and atoms that mean the same as the chosen things.
fn emphasised(state: &State, chosen: &[Id]) -> BTreeSet<Id> {
    let mut all: BTreeSet<Id> = chosen.iter().cloned().collect();
    for id in chosen {
        if let Some(link) = state.get::<Link>(id) {
            all.extend(link.a.iter().chain(&link.b).chain(&link.peak).cloned());
        } else if let Some(atom) = state.get::<Atom>(id) {
            all.extend(atom.peak.clone());
        } else if state.get::<Peak>(id).is_some() {
            all.extend(state.all::<Atom>().filter(|a| a.peak.as_ref() == Some(id)).map(|a| a.id.clone()));
            for link in state.all::<Link>().filter(|l| l.peak.as_ref() == Some(id)) {
                all.extend(link.a.iter().chain(&link.b).cloned());
            }
        }
    }
    all
}

fn guides(state: &State, wish: &PictureWish, lit: &BTreeSet<Id>, side: Side, nucleus: Option<&str>) -> Vec<Guide> {
    let mut out = Vec::new();
    if wish.atoms == AtomLines::None {
        return out;
    }
    for atom in state.all::<Atom>() {
        let chosen = lit.contains(&atom.id);
        if wish.atoms == AtomLines::Chosen && !chosen {
            continue;
        }
        let shifts: Vec<f64> = match nucleus {
            Some("1H") => atom.proton_shifts.clone(),
            // `13C`: the element after the mass number.
            Some(n) if n.trim_start_matches(|c: char| c.is_ascii_digit()) == atom.element => {
                atom.shift.into_iter().collect()
            }
            _ => continue,
        };
        for shift in shifts {
            let label = match wish.names {
                Names::None => String::new(),
                Names::Shifts => ppm(shift),
                Names::Ids => format!("{} {}", atom.id, ppm(shift)),
            };
            // Equivalent atoms share their line.
            if out.iter().any(|g: &Guide| (g.at - shift).abs() < 1e-9 && wish.names != Names::Ids) {
                continue;
            }
            out.push(Guide { on: side, at: shift, label, chosen });
        }
    }
    out
}

fn mhz(axis: &spectro_io::Axis) -> String {
    axis.reference_mhz.map(|f| format!(", {f:.0} MHz")).unwrap_or_default()
}

fn made_by(spectrum: &Spectrum) -> Text {
    match spectrum.versions.get(spectrum.shown as usize) {
        Some(v) if v.recipe.is_some() => text!("processed in Ailsa-Desk", "in Ailsa-Desk verarbeitet"),
        _ => text!("as processed by the spectrometer", "wie vom Spektrometer verarbeitet"),
    }
}

fn scale_of(axis: &spectro_io::Axis) -> Scale {
    scale(crate::spectra::unit_name(axis.unit), axis.nucleus.as_deref())
}

/// `¹³C 210.0 to −10.0`
fn stretch(axis: &spectro_io::Axis, [from, to]: [f64; 2]) -> Text {
    let scale = scale_of(axis);
    let digits = if axis.nucleus.as_deref() == Some("1H") { 2 } else { scale.digits.min(1) };
    if scale.unit == "m/z" {
        return text!("m/z {from:.digits$} to {to:.digits$}", "m/z {from:.digits$} bis {to:.digits$}");
    }
    let name = axis.nucleus.as_deref().map(|n| nucleus_name(n) + " ").unwrap_or_default();
    let number = |v: f64| format!("{v:.digits$}").replace('-', "−");
    text!("{}{} to {}", "{}{} bis {}"; name, number(from), number(to))
}

/// Name of a spectrum in print: `¹³C (2)`.
pub fn title_of(spectrum: &Spectrum) -> String {
    let nucleus = spectrum.axes.last().and_then(|a| a.nucleus.as_deref());
    match nucleus.filter(|n| spectrum.label.starts_with(n)) {
        Some(_) => nucleus_name(&spectrum.label),
        None => spectrum.label.clone(),
    }
}

fn frame(wish: &PictureWish, title: String, subtitle: &Text) -> Frame {
    let language = wish.language.unwrap_or(Language::En);
    Frame {
        title: if wish.title { title } else { String::new() },
        subtitle: if wish.title { subtitle.get(language).to_owned() } else { String::new() },
        legend: if wish.legend { legend(language) } else { Vec::new() },
        width: wish.width,
        height: wish.height,
        palette: if wish.black { Palette::BLACK } else { Palette::CHART },
    }
}

fn first_1d(state: &State, nucleus: Option<&str>, kinds: &[SpectrumKind]) -> Option<Id> {
    kinds.iter().find_map(|kind| {
        state
            .all::<Spectrum>()
            .find(|s| s.kind == *kind && matches!(s.axes.as_slice(), [a] if a.nucleus.as_deref() == nucleus))
            .map(|s| s.id.clone())
    })
}

fn two_dimensions(app: &App, state: &State, wish: &PictureWish) -> Result<Drawer, Refusal> {
    let (spectrum, loaded) = app.loaded(&wish.spectrum)?;
    let [y_axis, x_axis] = loaded.data.axes.as_slice() else {
        return Err(cannot_draw(&text!("axes are missing", "es fehlen Achsen")));
    };
    let region = wish.region.as_deref().unwrap_or_default();
    let (ys, xs) = (
        desk_render::scale::section(y_axis, region.first().copied()),
        desk_render::scale::section(x_axis, region.get(1).copied()),
    );
    let level = wish
        .level
        .filter(|l| l.is_finite() && *l > 0.0)
        .unwrap_or_else(|| usual_level(&loaded.data, loaded.noise.sigma));
    let edge = |axis: &spectro_io::Axis, onto: usize, kinds: &[SpectrumKind], other: [f64; 2]| {
        first_1d(state, axis.nucleus.as_deref(), kinds)
            .and_then(|id| app.loaded(&id).ok())
            .map(|(_, one)| one.data.clone())
            // Without a spectrum of its own: the highest value over the visible part.
            .or_else(|| slices::projection(&loaded.data, onto, Projection::Largest, Some((other[0], other[1]))).ok())
    };
    let above = edge(x_axis, 1, &[SpectrumKind::Proton], ys);
    let left = edge(y_axis, 0, &[SpectrumKind::Carbon, SpectrumKind::Proton], xs);
    let lit = emphasised(state, &wish.chosen);
    let mut marks = Vec::new();
    if wish.marks {
        for peak in state.all::<Peak>().filter(|p| p.spectrum == spectrum.id) {
            let link = state.all::<Link>().find(|l| l.peak.as_ref() == Some(&peak.id));
            marks.push(Mark {
                at: peak.at.clone(),
                line: line_of(peak, link),
                label: (wish.names == Names::Ids).then(|| peak.id.to_string()),
                chosen: lit.contains(&peak.id) || link.is_some_and(|l| lit.contains(&l.id)),
            });
        }
    }
    let mut lines = guides(state, wish, &lit, Side::Horizontal, x_axis.nucleus.as_deref());
    lines.extend(guides(state, wish, &lit, Side::Vertical, y_axis.nucleus.as_deref()));
    let (down, across, made) = (stretch(y_axis, ys), stretch(x_axis, xs), made_by(&spectrum));
    let ranges = Text::new(format!("{}, {} ppm", down.en, across.en), format!("{}, {} ppm", down.de, across.de));
    let subtitle = Text::new(
        format!(
            "{} · contours from {level:.0} × noise, each {CONTOUR_FACTOR} × the one before · {}",
            ranges.en, made.en
        ),
        format!(
            "{} · Höhenlinien ab {level:.0} × Rauschen, jede das {CONTOUR_FACTOR}-Fache der vorigen · {}",
            ranges.de, made.de
        ),
    );
    let inside = |v: f64, [a, b]: [f64; 2]| v >= a.min(b) && v <= a.max(b);
    let count = marks.iter().filter(|m| inside(m.at[0], ys) && m.at.get(1).is_some_and(|x| inside(*x, xs))).count();
    let drawing = map(&Map {
        frame: frame(wish, title_of(&spectrum), &subtitle),
        data: &loaded.data,
        noise: loaded.noise.sigma,
        x: Some(xs),
        y: Some(ys),
        lowest: level,
        above: above.as_ref(),
        left: left.as_ref(),
        marks,
        guides: lines,
    })
    .map_err(|e| cannot_draw(&e))?;
    let text = Text::new(
        format!(
            "{}: {}. Contours from {level:.0} × noise; positive ones are blue and filled, negative ones brown. {count} marked \
             peaks in this section.",
            spectrum.label, ranges.en
        ),
        format!(
            "{}: {}. Höhenlinien ab {level:.0} × Rauschen; positive sind blau und gefüllt, negative braun. {count} \
             markierte Signale in diesem Ausschnitt.",
            spectrum.label, ranges.de
        ),
    );
    Ok(Drawer { drawing, text })
}

/// Peaks of a 1D spectrum with their numbers, and its integrals.
fn notes_of(state: &State, wish: &PictureWish, id: &Id, lit: &BTreeSet<Id>) -> (Vec<Mark>, Vec<Stretch>) {
    if !wish.marks {
        return (Vec::new(), Vec::new());
    }
    let axis = state.get::<Spectrum>(id).and_then(|s| s.axes.first());
    // Two digits are enough between the lines of an NMR spectrum, where room is short.
    let digits = axis.filter(|a| a.unit != "ppm").map_or(2, |a| scale(&a.unit, None).digits);
    let marks = state.all::<Peak>().filter(|p| p.spectrum == *id).map(|peak| {
        let shift = peak.at.first().copied().unwrap_or_default();
        Mark {
            at: peak.at.clone(),
            line: line_of(peak, None),
            label: match wish.names {
                Names::None => None,
                Names::Shifts => Some(fixed(shift, digits)),
                Names::Ids => Some(format!("{} {}", peak.id, fixed(shift, digits))),
            },
            chosen: lit.contains(&peak.id),
        }
    });
    let stretches = state.all::<Range>().filter(|r| r.spectrum == *id).map(|r| Stretch {
        from: r.from,
        to: r.to,
        label: r.protons.map(|n| format!("{}H", (n * 10.0).round() / 10.0)).unwrap_or_default(),
    });
    (marks.collect(), stretches.collect())
}

fn one_dimension(app: &App, state: &State, wish: &PictureWish) -> Result<Drawer, Refusal> {
    let (spectrum, loaded) = app.loaded(&wish.spectrum)?;
    let Some(axis) = loaded.data.axes.first() else {
        return Err(cannot_draw(&text!("axes are missing", "es fehlen Achsen")));
    };
    let xs = desk_render::scale::section(axis, wish.region.as_ref().and_then(|r| r.first().copied()));
    let lit = emphasised(state, &wish.chosen);
    let mut below = Vec::new();
    for more in &wish.below {
        let (other, theirs) = app.loaded(&more.spectrum)?;
        let nucleus = axis.nucleus.as_deref();
        let (data, name) = match (theirs.data.axes.as_slice(), more.at) {
            ([_], _) => (theirs.data.clone(), title_of(&other)),
            ([_, x], Some(at)) if x.nucleus.as_deref() == nucleus => (
                slices::row(&theirs.data, at).map_err(|e| cannot_draw(&e))?,
                format!("{} · {} ppm", other.label, ppm(at)),
            ),
            ([_, _], Some(at)) => (
                slices::column(&theirs.data, at).map_err(|e| cannot_draw(&e))?,
                format!("{} · {} ppm", other.label, ppm(at)),
            ),
            _ => {
                return Err(Refusal::invalid(text!(
                    "A slice of {} needs the position `at`.",
                    "Ein Schnitt durch {} braucht die Stelle `at`."; other.label
                )));
            }
        };
        if data.axes.first().and_then(|a| a.nucleus.as_deref()) != nucleus {
            return Err(Refusal::invalid(text!(
                "{} has no axis in common with {}.",
                "{} hat keine Achse mit {} gemeinsam."; other.label, spectrum.label
            )));
        }
        let (marks, stretches) =
            if other.axes.len() == 1 { notes_of(state, wish, &other.id, &lit) } else { Default::default() };
        below.push((data, name, more.gain, marks, stretches));
    }
    let (marks, stretches) = notes_of(state, wish, &spectrum.id, &lit);
    // Numbers at the peaks say the same as lines at the atoms, unless a slice is compared with them.
    let numbered = !marks.is_empty() && below.is_empty() && wish.atoms == AtomLines::All;
    let lines =
        if numbered { Vec::new() } else { guides(state, wish, &lit, Side::Horizontal, axis.nucleus.as_deref()) };
    let count = marks.iter().filter(|m| m.at[0] >= xs[0].min(xs[1]) && m.at[0] <= xs[0].max(xs[1])).count();
    let unit = match scale_of(axis).unit {
        "" | "m/z" => String::new(),
        unit => format!(" {unit}"),
    };
    let (range, made) = (stretch(axis, xs), made_by(&spectrum));
    let subtitle = Text::new(
        format!("{}{unit}{} · {}", range.en, mhz(axis), made.en),
        format!("{}{unit}{} · {}", range.de, mhz(axis), made.de),
    );
    let single = below.is_empty();
    let mut rows = vec![Row {
        data: &loaded.data,
        name: if single { String::new() } else { title_of(&spectrum) },
        gain: wish.gain.filter(|g| g.is_finite() && *g > 0.0),
        marks,
        stretches,
    }];
    rows.extend(below.iter_mut().map(|(data, name, gain, marks, stretches)| Row {
        data,
        name: std::mem::take(name),
        gain: gain.filter(|g| g.is_finite() && *g > 0.0),
        marks: std::mem::take(marks),
        stretches: std::mem::take(stretches),
    }));
    let title = if single { title_of(&spectrum) } else { String::new() };
    let title =
        if title.is_empty() { rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ") } else { title };
    let drawing = stack(&Stack { frame: frame(wish, title.clone(), &subtitle), x: Some(xs), rows, guides: lines })
        .map_err(|e| cannot_draw(&e))?;
    let marked = text!(
        "{} ⟨marked peak|marked peaks⟩ in this section.",
        "{} ⟨markiertes Signal|markierte Signale⟩ in diesem Ausschnitt."; count
    );
    let text = Text::new(
        format!("{title}: {}{unit}. {}", range.en, marked.en),
        format!("{title}: {}{unit}. {}", range.de, marked.de),
    );
    Ok(Drawer { drawing, text })
}
