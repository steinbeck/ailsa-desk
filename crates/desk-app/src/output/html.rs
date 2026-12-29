//! The report as one HTML document that needs nothing else: style, fonts and pictures are inside, there is no script and
//! no address. The window prints it as PDF; it can also be saved as it is.
//!
//! Everything that does not come from this file passes through [`text`] or [`esc`]. The document forbids itself scripts
//! and loading, so that even an error here could do nothing.

use super::drawn;
use super::report::{Assumption, Claim, Correlation, Headline, Report, Side, kind_name};
use super::rich;
use super::signals::{Case, Position, kind_of};
use crate::app::App;
use crate::checks::{CheckKind, Weight};
use crate::picture::{self, AtomLines, Names, PictureWish};
use base64::Engine;
use desk_core::exec::Refusal;
use desk_core::model::{
    Actor, AiState, Atom, Id, LinkKind, LinkStatus, Origin, Peak, Range, ReviewVerdict, SearchOutcome, Spectrum,
    SpectrumKind, Verdict,
};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Language, Text, fixed, ppm};
use desk_render::scale::nucleus_name;
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

/// Text for HTML, also inside of attributes.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' | '\t' => out.push(' '),
            // Signs that turn the direction of writing could make a sentence read differently from what it says.
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn signed(v: f64) -> String {
    format!("{}{}", if v < 0.0 { "−" } else { "+" }, fixed(v.abs(), 1))
}

/// `C14H18O2` with lowered numbers.
fn formula(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            let _ = write!(out, "<sub>{c}</sub>");
        } else {
            out += &esc(&c.to_string());
        }
    }
    out.replace("</sub><sub>", "")
}

/// `C5H14NO+` with its charge raised.
fn ion(text: &str, charge: i8) -> String {
    let size = if charge.unsigned_abs() > 1 { charge.unsigned_abs().to_string() } else { String::new() };
    match charge {
        0 => formula(text),
        c => format!("{}<sup>{size}{}</sup>", formula(text), if c < 0 { '−' } else { '+' }),
    }
}

/// A place in the document other parts can point to.
fn anchor(id: &Id) -> String {
    format!("e-{}", id.as_str().chars().filter(char::is_ascii_alphanumeric).collect::<String>())
}

struct Page<'a> {
    report: &'a Report,
    case: &'a Case,
    language: Language,
    out: String,
}

/// Why no structure is shown, if a search or a conclusion makes one expect it.
fn without_structure(r: &Report) -> Option<Text> {
    if r.structure.is_some() {
        return None;
    }
    if r.no_search {
        return Some(text!(
            "There is no search with these entries, so there is no structure and no number to report.",
            "Es gibt keine Suche mit diesen Einträgen, deshalb steht hier keine Struktur und keine Zahl."
        ));
    }
    r.conclusion.as_ref()?;
    Some(match r.complete? {
        true => text!(
            "The search with these entries was complete and found no structure.",
            "Die Suche mit diesen Einträgen war vollständig und fand keine Struktur."
        ),
        false => text!(
            "The search with these entries was cut short; until then it had found no structure.",
            "Die Suche mit diesen Einträgen wurde vorzeitig beendet; bis dahin hatte sie keine Struktur gefunden."
        ),
    })
}

impl Page<'_> {
    /// One of the app's own sentences, safe for HTML.
    fn text(&self, words: &Text) -> String {
        esc(words.get(self.language))
    }

    fn say(&self, en: &str, de: &str) -> String {
        esc(if self.language == Language::De { de } else { en })
    }

    fn heading(&mut self, en: &str, de: &str) {
        let words = self.say(en, de);
        let _ = writeln!(self.out, "<h2>{words}</h2>");
    }

    /// The one who acts, at the head of a sentence.
    fn doer(&self, origin: &Origin) -> String {
        match origin {
            Origin::Human => self.say("A person", "Ein Mensch"),
            other => self.who(other),
        }
    }

    fn who(&self, origin: &Origin) -> String {
        match origin {
            Origin::Human => self.say("a person", "einem Menschen"),
            Origin::Ai { model, .. } => esc(model),
            Origin::Computed { by, .. } | Origin::Imported { by } => esc(by),
            Origin::Measured => self.say("the measurement", "der Messung"),
        }
    }

    /// The things a sentence rests on, each leading to its row or picture further down.
    fn evidence(&self, refs: &[Id]) -> String {
        const MOST: usize = 4;
        let state = &self.case.state;
        let names: Vec<String> = refs
            .iter()
            .filter_map(|id| {
                let name = if let Some(c) = self.report.correlations.iter().find(|c| c.id == *id) {
                    format!("{} {}", kind_name(c.kind), shifts_of(c))
                } else if let Some(atom) = state.get::<Atom>(id) {
                    atom.shift.map_or_else(|| atom.label.clone(), |s| format!("{} {}", atom.label, ppm(s)))
                } else if let Some(peak) = state.get::<Peak>(id) {
                    // The proton first, as in the names of correlations.
                    let at = peak.at.iter().rev().map(|v| ppm(*v)).collect::<Vec<_>>().join(" / ");
                    let kind = state.get::<Spectrum>(&peak.spectrum).map_or("", |s| desk_core::exec::kind_name(s.kind));
                    format!("{kind} {at}")
                } else {
                    let place = self.report.searches.iter().position(|s| s.id == *id)?;
                    format!("{} {}", if self.language == Language::De { "Suche" } else { "search" }, place + 1)
                };
                let target = match state.get::<Peak>(id) {
                    Some(peak) => anchor(&peak.spectrum),
                    None => anchor(id),
                };
                Some(format!("<a href=\"#{target}\">{}</a>", esc(&name)))
            })
            .collect();
        if names.is_empty() {
            return String::new();
        }
        let more = names.len().saturating_sub(MOST);
        let mut list = names.into_iter().take(MOST).collect::<Vec<_>>().join(", ");
        if more > 0 {
            let _ = write!(list, " {} {more} {}", self.say("and", "und"), self.say("more", "weitere"));
        }
        format!(" <span class=\"refs\">[{list}]</span>")
    }

    fn claims(&mut self, claims: &[Claim]) {
        self.out.push_str("<ul>\n");
        for claim in claims {
            let (words, refs) = (self.text(&claim.text), self.evidence(&claim.refs));
            let _ = writeln!(self.out, "<li>{words}{refs}</li>");
        }
        self.out.push_str("</ul>\n");
    }
}

/// Whether anybody tried to refute the conclusion, and what came of it.
fn checked(verdict: Option<ReviewVerdict>) -> Text {
    match verdict {
        None => text!("No second AI has checked this conclusion.", "Keine zweite KI hat diesen Schluss geprüft."),
        Some(ReviewVerdict::Holds) => text!(
            "A second AI tried to refute this conclusion and did not succeed. That is no proof.",
            "Eine zweite KI hat versucht, diesen Schluss zu widerlegen, ohne Erfolg. Das ist kein Beweis."
        ),
        Some(ReviewVerdict::Objections) => text!(
            "A second AI has objections to this conclusion. They stand under “Attempt to refute it”.",
            "Eine zweite KI hat Einwände gegen diesen Schluss. Sie stehen unter „Versuch, es zu widerlegen“."
        ),
        Some(ReviewVerdict::Refuted) => text!(
            "A second AI finds that this conclusion contradicts the data. Its reasons stand under “Attempt to refute it”.",
            "Eine zweite KI findet, dass dieser Schluss den Daten widerspricht. Ihre Gründe stehen unter „Versuch, es zu \
             widerlegen“."
        ),
    }
}

fn side(sides: &[Side]) -> String {
    let mut all: Vec<String> = sides.iter().map(|s| s.shift.map_or(s.name.clone(), ppm)).collect();
    all.dedup();
    all.join(", ")
}

fn shifts_of(c: &Correlation) -> String {
    format!("{} / {}", side(&c.b), side(&c.a))
}

fn outcome(o: SearchOutcome, n: u32) -> Text {
    match o {
        SearchOutcome::Solutions => {
            text!("{} ⟨structure|structures⟩, complete", "{} ⟨Struktur|Strukturen⟩, vollständig"; n)
        }
        SearchOutcome::NoSolution => text!("no structure fits", "keine Struktur passt"),
        SearchOutcome::SolutionLimit => text!(
            "at least {} ⟨structure|structures⟩, cut off", "mindestens {} ⟨Struktur|Strukturen⟩, abgeschnitten"; n
        ),
        SearchOutcome::TimeLimit => text!(
            "{} ⟨structure|structures⟩ until the time limit, incomplete",
            "{} ⟨Struktur|Strukturen⟩ bis zur Zeitgrenze, unvollständig"; n
        ),
        SearchOutcome::CombinationLimit => text!(
            "{} ⟨structure|structures⟩, not every combination searched",
            "{} ⟨Struktur|Strukturen⟩, nicht jede Kombination durchsucht"; n
        ),
        SearchOutcome::Cancelled => {
            text!("cancelled after {} ⟨structure|structures⟩", "nach {} ⟨Struktur|Strukturen⟩ abgebrochen"; n)
        }
        SearchOutcome::Refused => text!("could not begin", "konnte nicht beginnen"),
        SearchOutcome::Failed => text!("failed", "fehlgeschlagen"),
        SearchOutcome::NotRun => text!("not started", "nicht gestartet"),
    }
}

fn status(s: LinkStatus) -> Text {
    match s {
        LinkStatus::Used => text!("used", "verwendet"),
        LinkStatus::Held => text!("held back", "zurückgehalten"),
        LinkStatus::Rejected => text!("rejected", "verworfen"),
    }
}

fn ai_state(s: &AiState) -> Text {
    match s {
        AiState::Finished => text!("finished", "beendet"),
        AiState::Running | AiState::Paused | AiState::Asking { .. } | AiState::TakenOver => {
            text!("not finished", "nicht beendet")
        }
        AiState::Refused { .. } => text!("refused by the service", "vom Dienst abgelehnt"),
        AiState::LimitReached { .. } | AiState::QuotaUsedUp { .. } => {
            text!("stopped by a limit", "durch eine Grenze beendet")
        }
        _ => text!("stopped early", "vorzeitig beendet"),
    }
}

const STYLE: &str = include_str!("report.css");

fn fonts() -> String {
    let mut out = String::new();
    for (name, content) in desk_render::font::FILES {
        let family = if name.starts_with("SourceSans3") { "Source Sans 3" } else { "Source Serif 4" };
        let (style, weight) = if name.contains("-It") {
            ("italic", 400)
        } else if name.contains("Semibold") {
            ("normal", 600)
        } else {
            ("normal", 400)
        };
        let data = base64::engine::general_purpose::STANDARD.encode(content);
        let _ = writeln!(
            out,
            "@font-face{{font-family:\"{family}\";font-style:{style};font-weight:{weight};src:url(data:font/otf;base64,{data}) format(\"opentype\")}}"
        );
    }
    out
}

/// Takes the address from links whose target has no place in this document, such as an oxygen without a signal.
fn without_dead_links(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("<a href=\"#") {
        let (before, link) = rest.split_at(start);
        out += before;
        let target = link[10..].split('"').next().unwrap_or_default();
        if body.contains(&format!("id=\"{target}\"")) {
            out.push_str("<a");
            rest = &link[2..];
        } else {
            let Some(words) = link.find('>').map(|i| &link[i + 1..]) else { break };
            let end = words.find("</a>").unwrap_or(words.len());
            out += &words[..end];
            rest = words.get(end + 4..).unwrap_or_default();
        }
    }
    out + rest
}

/// The document.
pub fn document(app: &App, language: Language, paper: Paper) -> Result<String, Refusal> {
    let (report, case) = super::report::report(app)?;
    let mut page = Page { report: &report, case: &case, language, out: String::new() };
    page.head();
    page.reasons();
    page.rival();
    page.positions();
    page.pictures(app);
    page.correlations();
    page.method();
    let lang = if language == Language::De { "de" } else { "en" };
    let size = if paper == Paper::Letter { "letter" } else { "A4" };
    let title =
        if report.title.is_empty() { page.say("Structure report", "Strukturbericht") } else { esc(&report.title) };
    // The strings of the margin stand in a style sheet, where other characters than in HTML have a meaning.
    let margin: String = format!("Ailsa-Desk {} · {}", env!("CARGO_PKG_VERSION"), report.formula)
        .chars()
        .filter(|c| c.is_alphanumeric() || " .-·".contains(*c))
        .collect();
    Ok(format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; font-src data:\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n<title>{title}</title>\n<style>\n{}{STYLE}\n\
         @page{{size:{size};@bottom-left{{content:\"{margin}\"}}}}\n</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        fonts(),
        without_dead_links(&page.out)
    ))
}

impl Page<'_> {
    fn head(&mut self) {
        let r = self.report;
        let date = esc(r.made_at.split('T').next().unwrap_or_default());
        let kind = self.say("Structure report", "Strukturbericht");
        let name = if r.title.is_empty() { String::new() } else { format!("{} · ", esc(&r.title)) };
        let _ = writeln!(self.out, "<header>\n<p class=\"over\">{kind} · {name}{date}</p>");
        let head = match r.headline {
            Headline::Proposal => self.say("Proposed structure", "Vorgeschlagene Struktur"),
            Headline::Undecided => {
                self.say("Undecided: several structures fit", "Unentschieden: mehrere Strukturen passen")
            }
            Headline::NothingFits => {
                self.say("No structure found fits the data", "Keine gefundene Struktur passt zu den Daten")
            }
            Headline::NotEnoughData => self.say("The data are not sufficient", "Die Daten reichen nicht aus"),
            Headline::NotConcluded => self.say("No conclusion yet", "Noch kein Schluss gezogen"),
            Headline::FromFile => self.say("Structure from the file", "Struktur aus der Datei"),
        };
        let refuted = match r.verdict {
            Some(ReviewVerdict::Refuted) => self.say("Refuted: ", "Widerlegt: "),
            _ => Default::default(),
        };
        let _ = writeln!(self.out, "<h1>{refuted}{head}</h1>");
        if let Some(by) = &r.concluded_by {
            let (who, words) = (self.doer(by), self.say("drew this conclusion.", "hat diesen Schluss gezogen."));
            let _ = writeln!(self.out, "<p class=\"soft\">{who} {words}</p>");
        }
        if r.conclusion.is_some() {
            let class = if r.verdict >= Some(ReviewVerdict::Objections) { "attention" } else { "soft" };
            let _ = writeln!(self.out, "<p class=\"{class}\">{}</p>", self.text(&checked(r.verdict)));
        }
        if let Some(words) = without_structure(r) {
            let _ = writeln!(self.out, "<p>{}</p>", self.text(&words));
        } else if r.headline == Headline::NotConcluded {
            let words = match r.place {
                Some([_, 1]) => self.say(
                    "Shown is the only candidate. That is no proof.",
                    "Zu sehen ist der einzige Kandidat. Das ist kein Beweis.",
                ),
                Some([_, n]) => self.text(&text!(
                    "Shown is the first of {} candidates. That is an order, not a result.",
                    "Zu sehen ist der erste von {} Kandidaten. Das ist eine Reihenfolge, kein Ergebnis."; n
                )),
                None => self.say("There is no structure to report yet.", "Noch gibt es keine Struktur zu berichten."),
            };
            let _ = writeln!(self.out, "<p>{words}</p>");
        }
        if r.headline == Headline::FromFile {
            let mut words = self.text(&text!(
                "Shown is the structure the opened file came with. No conclusion has been drawn yet.",
                "Zu sehen ist die Struktur, die in der geöffneten Datei stand. Ein Schluss ist noch nicht gezogen."
            ));
            if let Some([place, n]) = r.place {
                words.push(' ');
                words.push_str(&self.text(&text!(
                    "The search finds it as well, on place {} of {}.",
                    "Auch die Suche findet sie, auf Platz {} von {}."; place, n
                )));
            }
            let _ = writeln!(self.out, "<p>{words}</p>");
        }
        if r.changed_since.is_some() {
            let words = self.say(
                "Entries were changed after this conclusion was drawn. The report shows them as they were then; the conclusion \
                 says nothing about the changes.",
                "Nach diesem Schluss wurden Einträge geändert. Der Bericht zeigt sie so, wie sie damals waren; über die \
                 Änderungen sagt der Schluss nichts.",
            );
            let _ = writeln!(self.out, "<p><strong>{words}</strong></p>");
        }
        if r.outdated {
            let words = self.say(
                "Entries were changed after the search this result comes from.",
                "Nach der Suche, aus der dieses Ergebnis stammt, wurden Einträge geändert.",
            );
            let _ = writeln!(self.out, "<p><strong>{words}</strong></p>");
        }
        self.out.push_str("</header>\n<section class=\"result\">\n");
        if let Some(c) = &r.structure {
            let _ = writeln!(self.out, "<figure class=\"structure\">{}</figure>", drawn(c).inline("s0"));
        }
        self.facts();
        self.out.push_str("</section>\n");
        if !r.remarks.trim().is_empty() {
            let _ = writeln!(self.out, "<p>{}</p>", esc(&r.remarks));
        }
    }

    fn facts(&mut self) {
        let r = self.report;
        let mut facts: Vec<(String, String)> = Vec::new();
        if !r.formula.is_empty() {
            let n = r
                .unsaturation
                .map(|n| self.text(&text!(", {} ⟨ring or double bond|rings and double bonds⟩", ", {} ⟨Ring oder Doppelbindung|Ringe und Doppelbindungen⟩"; n)));
            facts.push((self.say("Formula", "Summenformel"), ion(&r.formula, r.charge) + &n.unwrap_or_default()));
        }
        if let Some(m) = &r.mass {
            let words = match (m.calculated, m.ppm) {
                (Some(c), Some(ppm)) => self.text(&text!(
                    "{} {:.4}, calculated {c:.4} ({} ppm)", "{} {:.4}, berechnet {c:.4} ({} ppm)";
                    m.ion, m.measured, signed(ppm)
                )),
                _ => esc(&format!("{} {:.4}", m.ion, m.measured)),
            };
            facts.push((self.say("Exact mass", "Exakte Masse"), words));
        }
        if let Some(c) = &r.structure {
            if let (Some(mean), Some(largest)) = (c.mean, c.largest) {
                let mut words = self.text(&text!(
                    "{mean:.1} ppm mean, {largest:.1} ppm largest",
                    "{mean:.1} ppm mittlere, {largest:.1} ppm größte"
                ));
                if let Some(usual) = r.usual_mean {
                    words += "<br>";
                    words += &self.text(&text!(
                        "right structures of this size usually stay below {usual:.1} ppm",
                        "richtige Strukturen dieser Größe bleiben meist unter {usual:.1} ppm"
                    ));
                }
                if c.outside > 0 {
                    let many = c.outside > r.usual_outside.unwrap_or(0);
                    let line = self.text(&text!(
                        "{} of {} carbons outside the usual range",
                        "{} von {} Kohlenstoffen außerhalb des üblichen Bereichs"; c.outside, c.compared
                    ));
                    words += &if many { format!("<br><strong>{line}</strong>") } else { format!("<br>{line}") };
                }
                facts.push((self.say("¹³C deviation", "¹³C-Abweichung"), words));
            }
            if let Some([rank, n]) = r.place {
                let words = match (rank, n) {
                    (_, 1) => self.say("the only one; nothing to compare with", "der einzige; kein Vergleich möglich"),
                    (0, n) => self.text(&text!("one of {}, not ranked", "einer von {}, nicht geordnet"; n)),
                    (rank, n) => self.text(&text!("no. {} of {}", "Nr. {} von {}"; rank, n)),
                };
                facts.push((self.say("Among the candidates", "Unter den Kandidaten"), words));
            }
            let words = if r.complete == Some(true) {
                self.say(
                    "complete: these are all structures that fit the entries",
                    "vollständig: das sind alle Strukturen, die zu den Einträgen passen",
                )
            } else {
                format!(
                    "<strong>{}</strong>",
                    self.say(
                        "incomplete: other structures may fit as well",
                        "unvollständig: auch andere Strukturen können passen",
                    )
                )
            };
            facts.push((self.say("Search", "Suche"), words));
            facts.push(("SMILES".into(), format!("<code>{}</code>", esc(&c.smiles))));
            facts.push(("InChIKey".into(), format!("<code>{}</code>", esc(&c.key))));
        }
        self.out.push_str("<dl>\n");
        for (name, value) in facts {
            let _ = writeln!(self.out, "<dt>{name}</dt><dd>{value}</dd>");
        }
        self.out.push_str("</dl>\n");
    }

    fn reasons(&mut self) {
        let r = self.report;
        if !r.support.is_empty() {
            self.heading("What it rests on", "Worauf es sich stützt");
            self.claims(&r.support);
        }
        if !r.open.is_empty() {
            self.heading("What is open", "Was offen ist");
            self.claims(&r.open);
        }
        if !r.checks.is_empty() {
            self.heading("What has to be known about it", "Was man dazu wissen muss");
            self.out.push_str("<ul>\n");
            for check in &r.checks {
                let before = if check.weight == Weight::Objection {
                    format!("<strong>{}:</strong> ", self.say("Objection", "Einwand"))
                } else {
                    String::new()
                };
                // What to do next is advice for whoever works on the case. Only what would settle an open choice tells a reader more.
                let next = check.next.as_ref().filter(|_| check.kind == CheckKind::NotSeparated);
                let next = next.map(|n| format!(" <span class=\"soft\">{}</span>", self.text(n)));
                // These sentences name the atoms and correlations themselves.
                let words = self.text(&check.text);
                let _ = writeln!(self.out, "<li>{before}{words}{}</li>", next.unwrap_or_default());
            }
            let words = self.say(
                "The app works this list out from the entries. That something is not in it does not confirm anything.",
                "Diese Liste errechnet die App aus den Einträgen. Dass etwas darin fehlt, bestätigt nichts.",
            );
            let _ = writeln!(self.out, "</ul>\n<p class=\"soft\">{words}</p>");
        }
        if !r.reviews.is_empty() {
            self.heading("Attempt to refute it", "Versuch, es zu widerlegen");
            for review in &r.reviews {
                let verdict = match review.verdict {
                    ReviewVerdict::Holds => self.say("It was not refuted.", "Es wurde nicht widerlegt."),
                    ReviewVerdict::Objections => self.say("Objections remain.", "Einwände bleiben."),
                    ReviewVerdict::Refuted => self.say("It contradicts the data.", "Es widerspricht den Daten."),
                };
                let _ = writeln!(self.out, "<p>{verdict} <span class=\"soft\">{}</span></p>", self.who(&review.by));
                self.claims(&review.findings);
            }
        }
        if !r.judgements.is_empty() {
            self.heading("Judged candidates", "Beurteilte Kandidaten");
            self.out.push_str("<ul>\n");
            for j in &r.judgements {
                let verdict = match j.verdict {
                    Verdict::Favoured => self.say("favoured", "bevorzugt"),
                    Verdict::Rejected => self.say("rejected", "verworfen"),
                };
                let (reason, by) = (esc(&j.reason), self.who(&j.by));
                let _ = writeln!(
                    self.out,
                    "<li><code>{}</code>: {verdict}. {reason} <span class=\"soft\">{by}</span></li>",
                    esc(&j.smiles)
                );
            }
            self.out.push_str("</ul>\n");
        }
    }

    fn rival(&mut self) {
        let Some(rival) = &self.report.rival else { return };
        self.out.push_str("<section class=\"together\">\n");
        self.heading("Strongest rival", "Stärkster Rivale");
        let _ = writeln!(
            self.out,
            "<div class=\"rival\">\n<figure class=\"structure\">{}</figure>\n<div>",
            drawn(&rival.candidate).inline("s1")
        );
        if let Some(mean) = rival.candidate.mean {
            let words = self.text(&text!("{mean:.1} ppm mean deviation", "{mean:.1} ppm mittlere Abweichung"));
            let _ = writeln!(self.out, "<p>{words}</p>");
        }
        self.out.push_str("<ul>\n");
        if rival.candidate.tied {
            let words = self.say("The shifts do not separate the two.", "Die Verschiebungen trennen die beiden nicht.");
            let _ = writeln!(self.out, "<li><strong>{words}</strong></li>");
        }
        if let Some(s) = &rival.shift {
            let words = self.text(&text!(
                "{} ppm: the prediction is off by {} ppm in the structure and by {} ppm in the rival",
                "{} ppm: Die Vorhersage liegt in der Struktur um {} ppm daneben, im Rivalen um {} ppm";
                ppm(s.observed), signed(s.here), signed(s.there)
            ));
            let _ = writeln!(self.out, "<li>{words}</li>");
        }
        for s in &rival.separated_by {
            let state = status(s.status);
            let words = Text::new(
                format!("{}: {} bonds in the structure, {} in the rival", state.en, s.here, s.there),
                format!("{}: {} Bindungen in der Struktur, {} im Rivalen", state.de, s.here, s.there),
            );
            let (words, link) = (self.text(&words), self.evidence(std::slice::from_ref(&s.link)));
            let _ = writeln!(self.out, "<li>{link} {words}</li>");
        }
        if rival.separated_by.is_empty() {
            let words = self.say("No correlation separates the two.", "Keine Korrelation trennt die beiden.");
            let _ = writeln!(self.out, "<li>{words}</li>");
        }
        self.out.push_str("</ul>\n</div>\n</div>\n</section>\n");
    }

    fn table_head(&mut self, columns: &[(String, bool)]) {
        self.out.push_str("<table>\n<thead><tr>");
        for (name, right) in columns {
            let _ = write!(self.out, "<th scope=\"col\"{}>{name}</th>", if *right { " class=\"num\"" } else { "" });
        }
        self.out.push_str("</tr></thead>\n<tbody>\n");
    }

    fn positions(&mut self) {
        let rows: Vec<&Position> =
            self.report.positions.iter().filter(|p| p.shift.is_some() || !p.protons.is_empty()).collect();
        if rows.is_empty() {
            return;
        }
        self.heading("Assignment", "Zuordnung");
        let words = self.say(
            "In brackets: also fits other protons that lie in the same place. * Outside the range in which nine of ten \
             measured shifts lie. Proton shifts are those of the atom list, by which correlations are named here; the text for \
             journals takes them from the 1H spectrum where a signal was analysed, a few hundredths beside.",
            "In Klammern: passt auch zu anderen Protonen an derselben Stelle. * Außerhalb des Bereichs, in dem neun von \
             zehn gemessenen Verschiebungen liegen. Die Protonenverschiebungen sind die der Atomliste, nach denen hier auch die \
             Korrelationen heißen; der Text für Zeitschriften nimmt sie aus dem 1H-Spektrum, wo ein Signal ausgewertet ist, \
             wenige Hundertstel daneben.",
        );
        let _ = writeln!(self.out, "<p class=\"soft\">{words}</p>");
        let columns = [
            (self.say("Position", "Position"), false),
            ("<sup>13</sup>C".into(), true),
            (self.say("Type", "Art"), false),
            (self.say("Hybrid.", "Hybrid."), false),
            (
                rich::to_html(&rich::read(if self.language == Language::De {
                    "^{1}H, Multiplizität (*J* in Hz)"
                } else {
                    "^{1}H, multiplicity (*J* in Hz)"
                })),
                false,
            ),
            ("COSY".into(), false),
            (self.say("HMBC to", "HMBC zu"), false),
            (self.say("Predicted", "Vorhersage"), true),
            (self.say("Deviation", "Abweichung"), true),
        ];
        self.table_head(&columns);
        let overlapped = self.say("overlapped", "überlagert");
        for p in rows {
            let protons: Vec<String> = p
                .protons
                .iter()
                .map(|h| {
                    let mut words = ppm(h.listed);
                    if h.overlapped {
                        let _ = write!(words, ", {overlapped}");
                    } else if let Some(pattern) = &h.pattern {
                        let _ = write!(words, ", {}", esc(pattern));
                        if !h.couplings.is_empty() {
                            let j: Vec<String> = h.couplings.iter().map(|j| format!("{j:.1}")).collect();
                            let _ = write!(words, " ({})", j.join(", "));
                        }
                    }
                    words
                })
                .collect();
            let partners = |sure: &[String], unsure: &[String]| {
                let mut all = sure.join(", ");
                if !unsure.is_empty() {
                    let _ = write!(all, "{}({})", if all.is_empty() { "" } else { " " }, unsure.join(", "));
                }
                esc(&all)
            };
            let number = |v: Option<f64>| v.map(ppm).unwrap_or_default();
            let off = p.deviation.map(signed).unwrap_or_default();
            let marks = p.atoms.iter().map(|a| format!("<span id=\"{}\"></span>", anchor(a))).collect::<String>();
            let _ = writeln!(
                self.out,
                "<tr><th scope=\"row\">{marks}{}</th><td class=\"num\">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>\
                 <td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                esc(&p.name),
                number(p.shift),
                esc(&kind_of(p)),
                esc(&p.hybrid),
                protons.join("<br>"),
                partners(&p.cosy, &p.cosy_unsure),
                partners(&p.hmbc, &p.hmbc_unsure),
                number(p.predicted),
                if p.outside { format!("<strong>{off}*</strong>") } else { off },
            );
        }
        self.out.push_str("</tbody>\n</table>\n");
    }

    /// Spectra with what was marked in them, cut to the stretch in which the substance has signals.
    fn pictures(&mut self, app: &App) {
        let state = &self.case.state;
        let shown = |s: &&Spectrum| {
            use SpectrumKind::{Apt, Carbon, Cosy, Dept45, Dept90, Dept135, Hmbc, Hmqc, Hsqc, Proton};
            matches!(s.kind, Proton | Carbon | Dept45 | Dept90 | Dept135 | Apt | Cosy | Hsqc | Hmqc | Hmbc)
        };
        let spectra: Vec<Spectrum> = state.all::<Spectrum>().filter(shown).cloned().collect();
        if spectra.is_empty() {
            return;
        }
        self.heading("Spectra", "Spektren");
        for (n, s) in spectra.iter().enumerate() {
            let region: Option<Vec<[f64; 2]>> = s.axes.iter().map(|a| stretch(state, a.nucleus.as_deref()?)).collect();
            let two = s.axes.len() == 2;
            let wish = PictureWish {
                spectrum: s.id.clone(),
                region,
                names: Names::Shifts,
                atoms: if two { AtomLines::All } else { AtomLines::None },
                width: 680.0,
                // Two of them fit on a page.
                height: if two { 465.0 } else { 270.0 },
                language: Some(self.language),
                ..PictureWish::default()
            };
            // A spectrum that cannot be drawn is no reason to have no report; the text says which one is missing.
            let content = match picture::draw(app, &wish) {
                Ok(p) => p.drawing.inline(&format!("p{n}")),
                Err(why) => {
                    format!("<p>{}: {}</p>", esc(&picture::title_of(s)), self.text(&why.text))
                }
            };
            let _ = writeln!(self.out, "<figure class=\"spectrum\" id=\"{}\">{content}</figure>", anchor(&s.id));
            // Most correlations of an HMBC crowd in one corner; there the whole spectrum is too small to tell them apart.
            let crowded: Option<Vec<[f64; 2]>> = match s.kind {
                SpectrumKind::Hmbc => s.axes.iter().map(|a| crowd(state, a.nucleus.as_deref()?)).collect(),
                _ => None,
            };
            if let Some(region) = crowded {
                let near = PictureWish { region: Some(region), height: 560.0, ..wish };
                if let Ok(p) = picture::draw(app, &near) {
                    let content = p.drawing.inline(&format!("c{n}"));
                    let _ = writeln!(self.out, "<figure class=\"spectrum\">{content}</figure>");
                }
            }
        }
    }

    fn correlations(&mut self) {
        // Carbons with their own protons stand in the table of the assignment.
        let all: Vec<&Correlation> = self.report.correlations.iter().filter(|c| c.kind != LinkKind::OneBond).collect();
        if all.is_empty() {
            return;
        }
        self.heading("Correlations", "Korrelationen");
        let words = self.say(
            "Bonds are counted between the nuclei in the structure of this report, on the shortest way where several atoms are \
             possible. An asterisk marks correlations that are longer there than usual (HMBC 3, COSY 3). The app chose the \
             status unless somebody else is named.",
            "Bindungen sind zwischen den Kernen in der Struktur dieses Berichts gezählt, auf dem kürzesten Weg, wo mehrere Atome \
             möglich sind. Ein Stern kennzeichnet Korrelationen, die dort länger sind als üblich (HMBC 3, COSY 3). Den Status \
             hat die App gewählt, wo niemand anders genannt ist.",
        );
        let _ = writeln!(self.out, "<p>{words}</p>");
        let columns = [
            (String::new(), false),
            ("<sup>1</sup>H".into(), false),
            (self.say("¹³C or ¹H", "¹³C oder ¹H"), false),
            (self.say("× noise", "× Rauschen"), true),
            (self.say("Status", "Status"), false),
            (self.say("Bonds", "Bindungen"), true),
            (self.say("Why", "Warum"), false),
        ];
        self.table_head(&columns);
        for c in all {
            let bonds = c.bonds.map(|n| n.to_string()).unwrap_or_default();
            let class = match c.status {
                LinkStatus::Used => "used",
                LinkStatus::Held => "held",
                LinkStatus::Rejected => "rejected",
            };
            let _ = writeln!(
                self.out,
                "<tr id=\"{}\"><th scope=\"row\">{}</th><td>{}</td><td>{}</td><td class=\"num\">{}</td>\
                 <td><span class=\"{class}\">{}</span>{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                anchor(&c.id),
                kind_name(c.kind),
                esc(&side(&c.b)),
                esc(&side(&c.a)),
                c.snr.map(|n| format!("{n:.0}")).unwrap_or_default(),
                self.text(&status(c.status)),
                self.chosen_by(c),
                if c.long { format!("<strong>{bonds}*</strong>") } else { bonds },
                self.text(&c.basis),
            );
        }
        self.out.push_str("</tbody>\n</table>\n");
    }

    /// Who set the status if it was not the app, and what the app had chosen.
    fn chosen_by(&self, c: &Correlation) -> String {
        if !c.origin.is_decision() {
            return String::new();
        }
        let who = match &c.origin {
            Origin::Human => self.say("a person", "ein Mensch"),
            other => self.who(other),
        };
        let more = match c.proposed {
            Some(was) if was == c.status => self.say(", as the app", ", wie die App"),
            Some(was) => {
                let was = status(was);
                self.text(&Text::new(format!("; the app: {}", was.en), format!("; die App: {}", was.de)))
            }
            None => String::new(),
        };
        format!("<br><small>{who}{more}</small>")
    }

    fn assumption(&mut self, a: &Assumption) {
        let basis = self.text(&a.basis);
        let basis = if basis.is_empty() { self.say("no reason given", "ohne Begründung") } else { basis };
        let (words, by) = (self.text(&a.text), self.who(&a.by));
        let decided = self.say("decided by", "entschieden von");
        let _ = writeln!(self.out, "<li>{words}. <span class=\"soft\">{decided} {by}: {basis}</span></li>");
    }

    fn method(&mut self) {
        let r = self.report;
        if self.case.found.is_some() {
            self.heading("What went into the search", "Was in die Suche einging");
        } else {
            self.heading("What is entered so far", "Was bisher eingetragen ist");
        }
        self.out.push_str("<ul>\n");
        for claim in &r.given {
            let words = self.text(&claim.text);
            let _ = writeln!(self.out, "<li>{words}</li>");
        }
        self.out.push_str("</ul>\n");
        if r.assumptions.is_empty() {
            let words = self.say(
                "No person and no AI entered, changed or confirmed anything else.",
                "Kein Mensch und keine KI hat sonst etwas eingetragen, geändert oder bestätigt.",
            );
            let _ = writeln!(self.out, "<p>{words}</p>");
        } else {
            let words = self.say(
                "Entered, changed or confirmed by a person or an AI:",
                "Von einem Menschen oder einer KI eingetragen, geändert oder bestätigt:",
            );
            let _ = writeln!(self.out, "<p>{words}</p>\n<ul>");
            for a in &r.assumptions {
                self.assumption(a);
            }
            self.out.push_str("</ul>\n");
        }
        self.heading("How it was found", "Wie es gefunden wurde");
        if r.along && r.structure.is_some() {
            let words = self.say(
                "The candidates come from the search that follows every change, with a short time limit. It is not kept in \
                 the record.",
                "Die Kandidaten stammen aus der Suche, die jeder Änderung folgt, mit kurzer Zeitgrenze. Sie steht nicht im \
                 Verlauf.",
            );
            let _ = writeln!(self.out, "<p>{words}</p>");
        }
        if !r.searches.is_empty() {
            self.out.push_str("<ol>\n");
            for s in &r.searches {
                let mut words = format!("{}: {}", esc(&s.engine), self.text(&outcome(s.outcome, s.structures)));
                let mut more = Vec::new();
                if s.long_range > 0 {
                    more.push(self.text(&if s.long_range == 1 {
                        text!("one correlation could be longer", "eine Korrelation durfte länger sein")
                    } else {
                        text!("{} correlations could be longer", "{} Korrelationen durften länger sein"; s.long_range)
                    }));
                }
                if s.combinations_skipped > 0 {
                    more.push(self.text(&text!(
                        "{} ⟨combination|combinations⟩ left out", "{} ⟨Kombination|Kombinationen⟩ ausgelassen"; s.combinations_skipped
                    )));
                }
                if s.removed > 0 {
                    more.push(self.text(&text!(
                        "{} removed by the check afterwards", "{} durch die Nachprüfung entfernt"; s.removed
                    )));
                }
                if s.manual_input {
                    more.push(self.say("input written by hand", "Eingabe von Hand geschrieben"));
                }
                if !more.is_empty() {
                    let _ = write!(words, " ({})", more.join("; "));
                }
                if s.basis {
                    let _ = write!(
                        words,
                        ", <strong>{}</strong>",
                        self.say("basis of this report", "Grundlage dieses Berichts")
                    );
                }
                let _ = writeln!(self.out, "<li id=\"{}\">{words}</li>", anchor(&s.id));
            }
            self.out.push_str("</ol>\n");
        }
        if let Some(claim) = &r.known_compounds {
            let words = self.text(&claim.text);
            let _ = writeln!(self.out, "<p>{words}</p>");
        }
        self.out.push_str("<ul>\n");
        for share in &r.shares {
            let who = match &share.who {
                Actor::Ai { model, .. } => esc(model),
                _ => self.say("a person", "einem Menschen"),
            };
            let steps = self.text(&text!(
                "{} ⟨step|steps⟩ of the record by", "{} ⟨Schritt|Schritte⟩ im Verlauf von"; share.steps
            ));
            let more = self.say(", requests for proposals included", ", angeforderte Vorschläge eingeschlossen");
            let _ = writeln!(self.out, "<li>{steps} {who}{more}</li>");
        }
        for ai in &r.ai {
            let role = if ai.reviewer { self.say("AI as reviewer", "KI als Prüfer") } else { self.say("AI", "KI") };
            let _ = writeln!(
                self.out,
                "<li>{role}: {}, {}; {} {}; {}</li>",
                esc(&ai.model),
                esc(&ai.provider),
                self.say("instructions", "Anweisungen"),
                esc(&ai.strategy),
                self.text(&ai_state(&ai.state))
            );
        }
        let steps_of_ai = r.shares.iter().any(|s| matches!(s.who, Actor::Ai { .. }));
        if r.ai.is_empty() && !steps_of_ai {
            let words = self.say("No AI took part.", "Keine KI war beteiligt.");
            let _ = writeln!(self.out, "<li>{words}</li>");
        }
        self.out.push_str("</ul>\n");
        self.measured();
        let words = self.say("Programs", "Programme");
        let list: Vec<String> = r
            .programs
            .iter()
            .map(|p| format!("{} {} ({})", esc(&p.name), esc(&p.version), self.text(&p.what_for)))
            .collect();
        let _ = writeln!(self.out, "<p>{words}: {}.</p>", list.join("; "));
    }

    fn measured(&mut self) {
        let r = self.report;
        if r.spectra.is_empty() {
            return;
        }
        let list: Vec<String> = r
            .spectra
            .iter()
            .map(|s| {
                let mut parts = Vec::new();
                parts.extend(s.mhz.map(|f| format!("{f:.0} MHz")));
                parts.extend(s.pulse_sequence.clone());
                if s.own {
                    parts.push(
                        if self.language == Language::De {
                            "in Ailsa-Desk verarbeitet"
                        } else {
                            "processed in Ailsa-Desk"
                        }
                        .into(),
                    );
                }
                let known = s.nuclei.last().is_some_and(|n| s.label.starts_with(n.as_str()));
                let name = if known { nucleus_name(&s.label) } else { s.label.clone() };
                esc(&if parts.is_empty() { name } else { format!("{name} ({})", parts.join(", ")) })
            })
            .collect();
        let solvent =
            r.solvent.as_deref().map(|s| format!(" {} {}", self.say("in", "in"), formula(s))).unwrap_or_default();
        let _ = writeln!(
            self.out,
            "<p class=\"names\">{}{solvent}: {}.</p>",
            self.say("Measured", "Gemessen"),
            list.join("; ")
        );
    }
}

fn shifts(state: &State, nucleus: &str) -> Option<Vec<f64>> {
    let atoms = state.all::<Atom>();
    match nucleus {
        "1H" => Some(atoms.flat_map(|a| a.proton_shifts.clone()).collect()),
        "13C" => Some(atoms.filter(|a| a.element == "C").filter_map(|a| a.shift).collect()),
        _ => None,
    }
}

/// The side of the widest gap on which most signals lie, if they fill much less than the whole.
fn crowd(state: &State, nucleus: &str) -> Option<[f64; 2]> {
    let mut all = shifts(state, nucleus)?;
    all.sort_by(f64::total_cmp);
    let whole = all.last()? - all.first()?;
    let (at, gap) = all.windows(2).map(|w| w[1] - w[0]).enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let (low, high) = all.split_at(at + 1);
    let most = if low.len() >= high.len() { low } else { high };
    if gap < 0.2 * whole || most.len() < 5 {
        return None;
    }
    let (from, to) = (*most.last()?, *most.first()?);
    let room = (from - to) * 0.08;
    Some([from + room, to - room])
}

/// The stretch of an axis in which the substance has signals, with some room; the whole axis if nothing is known.
fn stretch(state: &State, nucleus: &str) -> Option<[f64; 2]> {
    let mut shifts = shifts(state, nucleus)?;
    if nucleus == "1H" {
        shifts
            .extend(state.all::<Range>().filter(|r| r.protons.is_some_and(|n| n >= 0.5)).flat_map(|r| [r.from, r.to]));
    }
    let (low, high) = shifts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let room = ((high - low) * 0.06).max(if nucleus == "1H" { 0.3 } else { 5.0 });
    (low <= high).then_some([high + room, low - room])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_breaks_out() {
        assert_eq!(esc("</li><script>\"'&"), "&lt;/li&gt;&lt;script&gt;&quot;&#39;&amp;");
        assert_eq!(esc("a\u{202e}b\u{0}c"), "abc");
        assert_eq!(formula("C14H18O2"), "C<sub>14</sub>H<sub>18</sub>O<sub>2</sub>");
        assert_eq!(formula("<b>1"), "&lt;b&gt;<sub>1</sub>");
        assert_eq!(ion("CH6N", 1), "CH<sub>6</sub>N<sup>+</sup>");
        assert_eq!(ion("C4H4O4", -2), "C<sub>4</sub>H<sub>4</sub>O<sub>4</sub><sup>2−</sup>");
        assert_eq!(anchor(&"l\"><x>7".into()), "e-lx7");
    }

    #[test]
    fn links_lead_somewhere_or_are_text() {
        let body = "a <a href=\"#e-1\">one</a>, <a href=\"#e-2\">two</a> <p id=\"e-1\"></p>";
        assert_eq!(without_dead_links(body), "a <a href=\"#e-1\">one</a>, two <p id=\"e-1\"></p>");
    }
}
