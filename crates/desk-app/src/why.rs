//! Why something did not work, in both languages, as part of a sentence.
//!
//! The system, the database and the libraries speak one language, and not always that of the window. What happens often is said
//! here in words of our own; the rest keeps its name or number in brackets, so that it can be looked up. [`text!`] does not
//! take such errors as they are, see [`desk_core::text::Said`].

use crate::chem::ChemError;
use crate::users_file::Trouble;
use desk_core::store::StoreError;
use desk_core::text;
use desk_core::text::Text;
use std::io;
use zip::result::ZipError;

pub(crate) trait Why {
    fn why(&self) -> Text;
}

/// A reason that is already said in both languages.
impl Why for Text {
    fn why(&self) -> Text {
        self.clone()
    }
}

/// Something was to be written. For reading see [`unread`].
impl Why for io::Error {
    fn why(&self) -> Text {
        if self.kind() == io::ErrorKind::IsADirectory {
            return text!("a folder of this name is already there", "dort liegt schon ein Ordner dieses Namens");
        }
        match Trouble::from(self) {
            // Errors that come from a library and not from the system have a kind and no number.
            Trouble::System(None) => text!(
                "the system reports an error ({})",
                "das System meldet einen Fehler ({})";
                format!("{:?}", self.kind())
            ),
            trouble => trouble.reason(),
        }
    }
}

/// Why a file cannot be read.
pub(crate) fn unread(e: &io::Error) -> Text {
    match e.kind() {
        io::ErrorKind::NotFound => text!("there is no such file", "diese Datei gibt es nicht"),
        io::ErrorKind::PermissionDenied => {
            text!("the system does not allow reading it", "das System erlaubt nicht, sie zu lesen")
        }
        io::ErrorKind::IsADirectory => text!("this is a folder", "das ist ein Ordner"),
        io::ErrorKind::UnexpectedEof => text!("it ends early", "sie endet zu früh"),
        _ => e.why(),
    }
}

impl Why for StoreError {
    fn why(&self) -> Text {
        self.reason()
    }
}

impl Why for ZipError {
    fn why(&self) -> Text {
        match self {
            Self::Io(e) => unread(e),
            _ => text!(
                "it is damaged or no ZIP archive that can be read here",
                "es ist beschädigt oder kein ZIP-Archiv, das sich hier lesen lässt"
            ),
        }
    }
}

impl Why for serde_json::Error {
    fn why(&self) -> Text {
        // A value that did not come from a text has no line.
        if self.line() == 0 {
            return text!("this value is not possible", "dieser Wert ist nicht möglich");
        }
        text!(
            "the entry in line {}, column {} does not make sense",
            "der Eintrag in Zeile {}, Spalte {} ergibt keinen Sinn";
            self.line(), self.column()
        )
    }
}

impl Why for desk_render::RenderError {
    fn why(&self) -> Text {
        match self {
            Self::Size(width, height) => text!(
                "{} × {} pixels are not possible",
                "{} × {} Bildpunkte sind nicht möglich"; width, height
            ),
            Self::Svg(what) | Self::Png(what) => {
                text!("the drawing is faulty ({})", "die Zeichnung ist fehlerhaft ({})"; what)
            }
        }
    }
}

/// Their sentences stand in the list of [`crate::words`].
impl Why for spectro_dsp::Error {
    fn why(&self) -> Text {
        crate::words::said(&self.to_string())
    }
}

impl Why for ChemError {
    fn why(&self) -> Text {
        match self {
            Self::Missing(_) => text!(
                "the part of the app for structures is missing or does not start",
                "der Teil der App für Strukturen fehlt oder startet nicht"
            ),
            Self::Died => text!(
                "the part of the app for structures stopped working",
                "der Teil der App für Strukturen hat aufgehört zu arbeiten"
            ),
            Self::TooSlow => text!("it took too long", "es hat zu lange gedauert"),
            Self::Cancelled => text!("it was stopped", "es wurde angehalten"),
            Self::Call { message, .. } => text!(
                "the part of the app for structures reports an error ({})",
                "der Teil der App für Strukturen meldet einen Fehler ({})";
                message.trim_end_matches('.')
            ),
        }
    }
}

/// What is wrong with a project file. The store and the check of the database say it in English, for the records.
pub(crate) fn damage(what: &str) -> Text {
    let step =
        what.strip_prefix("step ").map(|rest| rest.split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default());
    match (what, step) {
        ("a source file is missing", _) => text!("data of a spectrum are missing", "Daten eines Spektrums fehlen"),
        ("a source file does not match its checksum", _) => {
            text!("data of a spectrum were altered", "Daten eines Spektrums wurden verändert")
        }
        (_, Some(step)) => text!("step {} cannot be read", "Schritt {} ist nicht lesbar"; step),
        _ if what.starts_with("SQLite ") => {
            text!("parts of it cannot be read ({})", "Teile davon sind nicht lesbar ({})"; what)
        }
        _ => text!("its parts do not fit together", "ihre Teile passen nicht zusammen"),
    }
}

/// `The file cannot be written: {}.` with the reason in place of the brackets.
pub(crate) fn because(en: &str, de: &str, why: &impl Why) -> Text {
    let why = why.why();
    Text::new(en.replacen("{}", &why.en, 1), de.replacen("{}", &why.de, 1))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::path::Path;

    fn is_said_in_both(text: &Text, of: &str) {
        assert!(!text.en.is_empty() && text.en != text.de, "{of}: {text:?}");
        assert!(!format!("{} {}", text.en, text.de).contains("os error"), "{of}: {text:?}");
        for english in [" the ", " is ", " not ", " no ", " file", "cannot", "denied", "such "] {
            assert!(!format!(" {} ", text.de.to_lowercase()).contains(english), "{of}: {}", text.de);
        }
    }

    #[test]
    fn errors_of_the_system_are_said_in_both_languages() {
        for number in 1..=130 {
            let e = io::Error::from_raw_os_error(number);
            is_said_in_both(&e.why(), &e.to_string());
            is_said_in_both(&unread(&e), &e.to_string());
        }
        // What has no words of its own keeps its number, or the name of its kind.
        let faulty_device = if cfg!(windows) { 1117 } else { 5 };
        let said = io::Error::from_raw_os_error(faulty_device).why().de;
        assert!(said.ends_with(&format!("Fehler {faulty_device}")), "{said}");
        assert!(io::Error::from(io::ErrorKind::InvalidData).why().de.contains("(InvalidData)"));
        for what in ["a source file is missing", "step 12: checksum", "SQLite 11", "row 3 missing from index x"] {
            is_said_in_both(&damage(what), what);
        }
        is_said_in_both(&ZipError::FileNotFound.why(), "zip");
        is_said_in_both(&serde_json::from_str::<u8>("{").unwrap_err().why(), "json");
    }

    /// [`text!`] refuses errors of the system. What goes past it is listed here, with the reason why it may.
    #[test]
    fn no_error_of_the_system_goes_past_the_macro() {
        const MAY: &[(&str, &str, &str)] = &[
            ("why.rs", "", "the place where they are translated"),
            ("measure.rs", "words::said(&e.to_string())", "a sentence of the processing, translated by its list"),
            ("spectra.rs", "unreadable(&spectrum, &e.to_string())", "the same"),
            ("spectra.rs", "remarks.push(e.to_string())", "a remark, kept in English and translated when shown"),
            ("spectra.rs", "not phased automatically: {e}", "the same"),
            ("output/original.rs", "words::said(&e.to_string())", "the same"),
            ("workspace.rs", "self.problems.note(", "for the report about problems, which is in English"),
            ("bin/ailsa-desk-core.rs", "problems.note(", "the same"),
            ("candidates.rs", "ChemError::Call", "in brackets, as what the chemistry part says of itself"),
            ("idea.rs", "unreadable(e.to_string())", "in brackets"),
            ("rpc.rs", "e.to_string()", "in brackets: only a program that asks wrongly gets to see it"),
            ("ai/tools.rs", "e.to_string()", "the same"),
            ("ai/describe.rs", "equivalent group {e}", "no error: the name of a group"),
            ("output/nmredata.rs", "format!(\"{e}{n}\")", "no error: an element"),
            ("output/clean.rs", ".{e}", "no error: the ending of a file"),
            ("bin/ailsa-desk-core.rs", "eprintln!(", "for whoever starts the core by hand"),
            ("chem.rs", "issing(e.to_string())", "never shown: `Why` has words of its own for it"),
        ];
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut folders = vec![source.clone()];
        let (mut found, mut used) = (Vec::new(), vec![false; MAY.len()]);
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let name = path.strip_prefix(&source).unwrap().to_string_lossy().replace('\\', "/");
                let text = std::fs::read_to_string(&path).unwrap();
                let program = text.split("#[cfg(test)]").next().unwrap_or_default();
                for (n, line) in program.lines().enumerate() {
                    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
                    let of_an_error = line.match_indices("e.to_string()").any(|(at, _)| !line[..at].ends_with(word));
                    let passes =
                        of_an_error || ["{e}", "{e:?}", "dyn std::fmt::Display"].iter().any(|p| line.contains(p));
                    if !passes || line.trim_start().starts_with("//") {
                        continue;
                    }
                    match MAY.iter().position(|(file, part, _)| *file == name && line.contains(part)) {
                        Some(i) => *used.get_mut(i).unwrap() = true,
                        None => found.push(format!("{name}:{}: {}", n + 1, line.trim())),
                    }
                }
            }
        }
        assert!(found.is_empty(), "say the reason with `why::because`, or list it here:\n{}", found.join("\n"));
        let gone: Vec<_> = MAY.iter().zip(&used).filter(|(m, used)| !**used && !m.1.is_empty()).collect();
        assert!(gone.is_empty(), "no longer there: {gone:?}");
    }
}
