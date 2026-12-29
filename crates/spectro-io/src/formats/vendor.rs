//! Formats that are recognised but have no free reader: the find names the program that wrote them, and [`advice`] says how
//! to get the data out of that program.
//!
//! Files are recognised by what they contain where a signature is known, otherwise by their extension; the basis of the
//! find says which. A `.spc` or `.raw` alone says too little and always needs the signature.

use crate::bytes::{file_name, parent};
use crate::data::{Dataset, Domain};
use crate::error::{Error, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// How to get data out of a program. Names of menus and buttons are the English ones in both languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Advice {
    /// As in [`FindStatus::Recognised`].
    pub product: &'static str,
    pub english: &'static str,
    pub german: &'static str,
}

/// What is known about a program.
struct Product {
    format: Format,
    advice: Advice,
    extensions: &'static [&'static str],
    signature: Signature,
    /// The extension belongs to this program alone, so it is enough if the content is unknown.
    own_extension: bool,
}

/// How the content of a file begins.
#[derive(Clone, Copy)]
enum Signature {
    Unknown,
    /// These bytes at this position; found nowhere else, so the extension does not matter.
    Bytes(usize, &'static [u8]),
    /// Too short to be looked for in files with another extension.
    Weak(usize, &'static [&'static [u8]]),
    /// The compound file of Microsoft, used by many programs.
    Ole,
}

const OLE: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";
/// Archives are not opened within archives: nobody could say how deep that goes.
const ARCHIVE: &[u8] = b"PK\x03\x04";
const INSIDE: &str =
    "an archive inside the opened folder or archive is not looked into; unpack it or open the ZIP file itself";
const HEAD: usize = 64;
/// In a source with more files than this only those with a promising name are looked into.
const FEW: usize = 64;

const fn advice_for(product: &'static str, english: &'static str, german: &'static str) -> Advice {
    Advice { product, english, german }
}

// ProteoWizard, https://www.proteowizard.org/doc_users.html (formats) and https://www.proteowizard.org/download.html
// (systems); steps: NIST, https://pages.nist.gov/dimspec/docs/file_convert.pdf. All read in December 2026.
const MSCONVERT_EN: &str = "Convert the data to mzML with the free program MSConvert (ProteoWizard) on Windows: Browse, choose \
     the data, set Output format to mzML, Start. Then open the mzML file here.";
const MSCONVERT_DE: &str = "Mit dem freien Programm MSConvert (ProteoWizard) unter Windows in mzML umwandeln: Browse, die Daten \
     auswählen, Output format auf mzML stellen, Start. Danach die mzML-Datei hier öffnen.";
const MSCONVERT_LINUX_EN: &str = "Convert the data to mzML with the free program MSConvert (ProteoWizard). On Windows: Browse, \
     choose the data, set Output format to mzML, Start. The command line version for Linux reads this format as well. Then \
     open the mzML file here.";
const MSCONVERT_LINUX_DE: &str = "Mit dem freien Programm MSConvert (ProteoWizard) in mzML umwandeln. Unter Windows: Browse, die \
     Daten auswählen, Output format auf mzML stellen, Start. Auch die Befehlszeilenfassung für Linux liest dieses Format. \
     Danach die mzML-Datei hier öffnen.";
const NONE_EN: &str = "No way to export these data to a format this app reads is documented. If the program offers JCAMP-DX or, \
     for mass spectra, mzML, use that.";
const NONE_DE: &str = "Ein Weg, diese Daten in ein Format auszugeben, das diese App liest, ist nicht dokumentiert. Bietet das \
     Programm JCAMP-DX oder für Massenspektren mzML an, dann dieses verwenden.";

const PRODUCTS: &[Product] = &[
    // https://www.mestrelabcn.com/Manual_HTML_Mnova_15/multipage_software.htm (File/Save As),
    // https://mestrelab.com/articles/top-highlights-in-mnova-14-3.html (all pages),
    // .../options.htm (only the real part), .../how_to_carry_out_assignments.htm (Script: NMReData).
    Product {
        format: Format::Mnova,
        advice: advice_for(
            "Mnova",
            "Best open the folder the spectrometer wrote, if you still have it: it holds the raw data. Otherwise open the \
             file in Mnova and choose File > Save As > JCAMP-DX. If the document contains a structure with assignments, \
             File > Save As > Script: NMReData (*.zip) saves them together with the data; this app opens the ZIP file.",
            "Am besten den Ordner öffnen, den das Spektrometer geschrieben hat, falls es ihn noch gibt: Er enthält die \
             Rohdaten. Sonst die Datei in Mnova öffnen und File > Save As > JCAMP-DX wählen. Enthält das Dokument eine \
             Struktur mit Zuordnung, speichert File > Save As > Script: NMReData (*.zip) sie zusammen mit den Daten; die \
             ZIP-Datei öffnet diese App.",
        ),
        extensions: &["mnova"],
        signature: Signature::Bytes(0, b"Mestrelab Research"),
        own_extension: true,
    },
    // The predecessor of Mnova. Mnova reads it: https://support.mestrelab.com/kb/article/419-nmr-supported-file-formats
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "MestReC",
            "Best open the folder the spectrometer wrote, if you still have it. Otherwise open the file in Mnova, which reads \
             the files of its predecessor MestReC, and choose File > Save As > JCAMP-DX.",
            "Am besten den Ordner öffnen, den das Spektrometer geschrieben hat, falls es ihn noch gibt. Sonst die Datei in \
             Mnova öffnen, das die Dateien seines Vorgängers MestReC liest, und File > Save As > JCAMP-DX wählen.",
        ),
        // Electron microscopy uses the extension as well.
        extensions: &["mrc"],
        signature: Signature::Bytes(0, b"<NMRabc>"),
        own_extension: false,
    },
    // Export: product manager's blog, http://acdlabs.typepad.com/my_weblog/2007/08/ (1D NMR Processor; no newer page names the
    // menu). Only 1D: https://www.acdlabs.com/technical-support/supported-data-formats/. Signature: seen in a file.
    Product {
        format: Format::AcdLabs,
        advice: advice_for(
            "ACD/Labs",
            "Open the file in the ACD/Labs program and choose File > Export, file type JCAMP (*.jdx, *.dx). This works for 1D \
             spectra only; for 2D spectra open the folder the spectrometer wrote.",
            "Die Datei im Programm von ACD/Labs öffnen und File > Export wählen, Dateityp JCAMP (*.jdx, *.dx). Das geht nur \
             für 1D-Spektren; für 2D-Spektren den Ordner öffnen, den das Spektrometer geschrieben hat.",
        ),
        extensions: &["esp", "spectrus"],
        signature: Signature::Bytes(4, b") ACD 1994"),
        own_extension: true,
    },
    Product {
        format: Format::MassVendor,
        advice: advice_for("Thermo Xcalibur", MSCONVERT_LINUX_EN, MSCONVERT_LINUX_DE),
        extensions: &["raw"],
        signature: Signature::Bytes(0, b"\x01\xA1F\0i\0n\0n\0i\0g\0a\0n\0"),
        own_extension: false,
    },
    Product {
        format: Format::MassVendor,
        advice: advice_for("Sciex Analyst", MSCONVERT_EN, MSCONVERT_DE),
        extensions: &["wiff", "wiff2"],
        signature: Signature::Ole,
        own_extension: true,
    },
    Product {
        format: Format::MassVendor,
        advice: advice_for("Shimadzu LabSolutions", MSCONVERT_EN, MSCONVERT_DE),
        extensions: &["lcd"],
        signature: Signature::Ole,
        own_extension: false,
    },
    // MSConvert reads mzXML: Adusumilli and Mallick, Methods Mol. Biol. 2017, 1550, 339.
    Product {
        format: Format::MassVendor,
        advice: advice_for("mzXML", MSCONVERT_LINUX_EN, MSCONVERT_LINUX_DE),
        extensions: &["mzxml"],
        signature: Signature::Unknown,
        own_extension: true,
    },
    // Reader documentation, https://nmrglue.readthedocs.io/en/latest/reference/spinsolve.html; nothing from the manufacturer.
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "Magritek Spinsolve",
            "Spinsolve can save a JCAMP-DX file (nmr_fid.dx) with every measurement: switch it on under System > Prefs > \
             Setup > Global data storage. Then open the folder here.",
            "Spinsolve kann zu jeder Messung eine JCAMP-DX-Datei (nmr_fid.dx) speichern: einschalten unter System > Prefs > \
             Setup > Global data storage. Danach den Ordner hier öffnen.",
        ),
        extensions: &[],
        signature: Signature::Unknown,
        own_extension: false,
    },
    // The reference guide of TNMR names only text and MacNMR under File > Export.
    Product {
        format: Format::OtherVendor,
        advice: advice_for("Tecmag TNMR", NONE_EN, NONE_DE),
        extensions: &["tnt"],
        signature: Signature::Bytes(0, b"TNT1."),
        own_extension: false,
    },
    // https://docs.nmrium.org/general/save_export/ and https://docs.nmrium.org/help/nmrium_zip
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "NMRium",
            "Open the file in NMRium and use the export button > Save as (NMRium). The .nmrium.zip file it writes contains the \
             original data and can be opened here.",
            "Die Datei in NMRium öffnen und über die Schaltfläche für den Export > Save as (NMRium) speichern. Die \
             geschriebene Datei .nmrium.zip enthält die Originaldaten und lässt sich hier öffnen.",
        ),
        extensions: &["nmrium"],
        signature: Signature::Unknown,
        own_extension: true,
    },
    // OPUS 5: https://www.cigs.unimore.it/CigsDownloads/labs/FTIR2/manuali_letture/OPUS_Introduction.pdf
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "Bruker OPUS",
            "Open the file in OPUS and choose File > Save File As. On the Mode tab select JCAMP-DX, then save.",
            "Die Datei in OPUS öffnen und File > Save File As wählen. Auf der Karte Mode JCAMP-DX auswählen, dann speichern.",
        ),
        extensions: &[],
        signature: Signature::Bytes(0, b"\x0A\x0A\xFE\xFE"),
        own_extension: false,
    },
    // OMNIC 7.3: https://mmrc.caltech.edu/FTIR/Nicolet/Nicolet%20manuals/Omnic%20Users%20Manual%207.3.pdf; Paradigm: user guide,
    // "Import and export data", on knowledge1.thermofisher.com. Signature: PRONOM fmt/963.
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "Thermo OMNIC",
            "Open the file in OMNIC and choose File > Save As, file type JCAMP-DX (.JDX). OMNIC Paradigm does not offer \
             JCAMP-DX; the older OMNIC does.",
            "Die Datei in OMNIC öffnen und File > Save As wählen, Dateityp JCAMP-DX (.JDX). OMNIC Paradigm bietet JCAMP-DX \
             nicht an, das ältere OMNIC schon.",
        ),
        extensions: &["spa"],
        signature: Signature::Bytes(0, b"Spectral Data File"),
        own_extension: false,
    },
    // Spectrum 10 user's guide, https://manualzz.com/doc/45470799/user-s-guide
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "PerkinElmer Spectrum",
            "Open the file in PerkinElmer Spectrum and choose File > Export, file type JCAMP-DX (*.DX).",
            "Die Datei in PerkinElmer Spectrum öffnen und File > Export wählen, Dateityp JCAMP-DX (*.DX).",
        ),
        extensions: &["sp"],
        signature: Signature::Weak(0, &[b"PEPE"]),
        own_extension: false,
    },
    // GRAMS Suite 9.1: https://photos.labwrench.com/equipmentManuals/13283-5213.pdf (the exact name of the entry is not given).
    // Signature: "Universal Data Format Specification", Thermo Galactic; the second byte is the version.
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "GRAMS",
            "Open the file in GRAMS and export it as JCAMP from the File menu.",
            "Die Datei in GRAMS öffnen und über das Menü File als JCAMP ausgeben.",
        ),
        extensions: &["spc"],
        signature: Signature::Weak(1, &[b"\x4B", b"\x4C", b"\x4D"]),
        own_extension: false,
    },
    // Spectra Analysis: https://www.xtal.iqf.csic.es/TBIO/laboratory/J-810-Spectra_Analysis.pdf
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "JASCO Spectra Manager",
            "Open the file in Spectra Analysis and choose File > Save As, file type JCAMP-DX (*.dx).",
            "Die Datei in Spectra Analysis öffnen und File > Save As wählen, Dateityp JCAMP-DX (*.dx).",
        ),
        extensions: &["jws"],
        signature: Signature::Ole,
        own_extension: true,
    },
    // https://chemistry.unt.edu/system/files/labsolutions_ir_2_13_instruction_manual.pdf
    Product {
        format: Format::OtherVendor,
        advice: advice_for(
            "Shimadzu LabSolutions IR",
            "Open the file in LabSolutions IR and choose File > Export, file type Jcamp-DX.",
            "Die Datei in LabSolutions IR öffnen und File > Export wählen, Dateityp Jcamp-DX.",
        ),
        extensions: &["ispd"],
        signature: Signature::Unknown,
        own_extension: true,
    },
    // The manuals name text and CSV only: https://cos.unt.edu/chemistry/system/files/cary_winuv_5_13_1042.pdf
    Product {
        format: Format::OtherVendor,
        advice: advice_for("Agilent Cary WinUV", NONE_EN, NONE_DE),
        extensions: &["dsw", "bsw"],
        signature: Signature::Bytes(1, b"Varian UV-VIS-NIR"),
        own_extension: true,
    },
    // UVProbe writes text only (Data Print Table), the way out of LabSolutions UV-Vis is not documented publicly.
    Product {
        format: Format::OtherVendor,
        advice: advice_for("Shimadzu UVProbe", NONE_EN, NONE_DE),
        extensions: &["spc", "vspd"],
        signature: Signature::Ole,
        own_extension: false,
    },
    Product {
        format: Format::MassVendor,
        advice: advice_for("Waters MassLynx", MSCONVERT_LINUX_EN, MSCONVERT_LINUX_DE),
        extensions: &[],
        signature: Signature::Unknown,
        own_extension: false,
    },
    Product {
        format: Format::MassVendor,
        advice: advice_for("Agilent MassHunter", MSCONVERT_EN, MSCONVERT_DE),
        extensions: &[],
        signature: Signature::Unknown,
        own_extension: false,
    },
    Product {
        format: Format::MassVendor,
        advice: advice_for("Bruker Compass", MSCONVERT_LINUX_EN, MSCONVERT_LINUX_DE),
        extensions: &[],
        signature: Signature::Unknown,
        own_extension: false,
    },
];

/// The way out of a program, by the name in [`FindStatus::Recognised`].
pub fn advice(product: &str) -> Option<&'static Advice> {
    PRODUCTS.iter().map(|p| &p.advice).find(|a| a.product == product)
}

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds: BTreeMap<String, Find> = BTreeMap::new();
    for entry in source.entries() {
        if let Some((folder, product)) = folder(source, &entry.path) {
            finds.entry(folder.to_owned()).or_insert_with(|| found(folder, product, "files in the folder"));
        }
    }
    let folders: HashSet<String> = finds.keys().cloned().collect();
    let covered = |path: &str| {
        let above = path.match_indices('/').map(|(i, _)| path.split_at(i).0);
        folders.contains("") || above.into_iter().any(|folder| folders.contains(folder))
    };
    let few = source.entries().len() <= FEW;
    for entry in source.entries().iter().filter(|e| e.bytes > 0 && !covered(&e.path)) {
        if let Some((product, basis)) = file(source, &entry.path, few) {
            finds.insert(entry.path.clone(), found(&entry.path, product, basis));
        } else if is_archive(source, &entry.path) {
            let error = Error::unsupported(&entry.path, INSIDE);
            let basis = "recognised by its content".to_owned();
            let find = Find {
                format: Format::OtherVendor,
                path: entry.path.clone(),
                part: String::new(),
                group: entry.path.clone(),
                domain: Domain::Frequency,
                dimensions: 0,
                experiment: Experiment { basis, ..Experiment::unknown() },
                status: FindStatus::Damaged { error },
            };
            finds.insert(entry.path.clone(), find);
        }
    }
    finds.into_values().collect()
}

fn found(path: &str, product: &Product, basis: &str) -> Find {
    let mass = product.format == Format::MassVendor;
    Find {
        format: product.format,
        path: path.to_owned(),
        part: String::new(),
        group: path.to_owned(),
        domain: Domain::Frequency,
        // Nothing to show.
        dimensions: 0,
        experiment: Experiment {
            kind: if mass { ExperimentKind::MassSpectrum } else { ExperimentKind::Unknown },
            basis: format!("recognised by {basis}"),
            ..Experiment::unknown()
        },
        status: FindStatus::Recognised { product: product.advice.product.to_owned() },
    }
}

fn is_archive(source: &dyn Source, path: &str) -> bool {
    file_name(path).to_ascii_lowercase().ends_with(".zip")
        && source.head(path, HEAD).is_ok_and(|h| h.starts_with(ARCHIVE))
}

fn product(name: &str) -> Option<&'static Product> {
    PRODUCTS.iter().find(|p| p.advice.product == name)
}

/// Measurements that are folders, by files only this program writes. Gives the folder and the program.
fn folder<'a>(source: &dyn Source, path: &'a str) -> Option<(&'a str, &'static Product)> {
    let name = file_name(path).to_ascii_lowercase();
    let dir = parent(path);
    match name.as_str() {
        "_func001.dat" => Some((dir, product("Waters MassLynx")?)),
        "analysis.baf" | "analysis.tdf" | "analysis.tsf" | "analysis.yep" => Some((dir, product("Bruker Compass")?)),
        "msscan.bin" | "mspeak.bin" | "msprofile.bin" if file_name(dir).eq_ignore_ascii_case("AcqData") => {
            Some((parent(dir), product("Agilent MassHunter")?))
        }
        "acqu.par" => {
            let inside = |name: &str| source.exists(&crate::bytes::join(dir, name));
            let data = ["data.1d", "spectrum.1d", "fid.1d", "data.2d"].iter().any(|name| inside(name));
            // With the JCAMP-DX file beside them the data are readable.
            (data && !inside("nmr_fid.dx")).then_some(())?;
            Some((dir, product("Magritek Spinsolve")?))
        }
        _ => None,
    }
}

/// The program that wrote a single file, and what tells it.
fn file(source: &dyn Source, path: &str, few: bool) -> Option<(&'static Product, &'static str)> {
    let name = file_name(path).to_ascii_lowercase();
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let by_name = |p: &&Product| p.extensions.contains(&extension);
    // OPUS counts its files: `sample.0`, `sample.1`.
    let numbered = !extension.is_empty() && extension.bytes().all(|b| b.is_ascii_digit());
    if !few && !numbered && !PRODUCTS.iter().any(|p| by_name(&p)) {
        return None;
    }
    let head = source.head(path, HEAD).ok()?;
    let at = |from: usize, bytes: &[u8]| head.get(from..).is_some_and(|rest| rest.starts_with(bytes));
    let fits = |p: &&Product| match p.signature {
        Signature::Unknown => false,
        Signature::Bytes(from, bytes) => at(from, bytes),
        Signature::Weak(from, any) => by_name(p) && any.iter().any(|bytes| at(from, bytes)),
        Signature::Ole => by_name(p) && at(0, OLE),
    };
    if let Some(product) = PRODUCTS.iter().find(fits) {
        return Some((product, "its content"));
    }
    PRODUCTS.iter().filter(|p| p.own_extension).find(by_name).map(|p| (p, "its name"))
}

pub fn read(_source: &dyn Source, find: &Find) -> Result<Dataset> {
    let FindStatus::Recognised { product } = &find.status else {
        return Err(Error::unsupported(&find.path, NONE_EN));
    };
    let advice = advice(product).map_or(NONE_EN, |a| a.english);
    Err(Error::unsupported(&find.path, format!("the format of {product} has no free reader. {advice}")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::source::MemorySource;

    fn products(files: &[(&str, &[u8])]) -> Vec<(String, String, String)> {
        let source = MemorySource::new("m", files.iter().map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec())));
        let name = |find: &Find| match &find.status {
            FindStatus::Recognised { product } => product.clone(),
            status => format!("{status:?}"),
        };
        scan(&source).iter().map(|f| (f.path.clone(), name(f), f.experiment.basis.clone())).collect()
    }

    fn one(path: &str, bytes: &[u8]) -> Option<(String, String)> {
        let mut found = products(&[(path, bytes)]);
        assert!(found.len() < 2);
        found.pop().map(|(_, product, basis)| (product, basis))
    }

    #[test]
    fn single_files() {
        let ole = [OLE, &[0; 60]].concat();
        let content = "recognised by its content";
        for (path, bytes, product) in [
            ("a.mnova", &b"Mestrelab Research S.L.\xf1\xe2"[..], "Mnova"),
            ("renamed", b"Mestrelab Research S.L.\xf1\xe2", "Mnova"),
            ("a.esp", b"\x0c\x00(C) ACD 1994\x0e\x00.ESP", "ACD/Labs"),
            ("a.raw", b"\x01\xA1F\0i\0n\0n\0i\0g\0a\0n\0\0\0", "Thermo Xcalibur"),
            ("a.tnt", b"TNT1.005", "Tecmag TNMR"),
            ("sample.0", b"\x0a\x0a\xfe\xfe\0\0", "Bruker OPUS"),
            ("a.SPA", b"Spectral Data File 1", "Thermo OMNIC"),
            ("a.sp", b"PEPE2D constant", "PerkinElmer Spectrum"),
            ("a.spc", b"\x00\x4b\x01", "GRAMS"),
            ("a.spc", &ole, "Shimadzu UVProbe"),
            ("a.jws", &ole, "JASCO Spectra Manager"),
            ("a.wiff", &ole, "Sciex Analyst"),
            ("a.lcd", &ole, "Shimadzu LabSolutions"),
            ("a.dsw", b"\x11Varian UV-VIS-NIR", "Agilent Cary WinUV"),
            ("a.mrc", b"<NMRabc>\r\n<Spectrum Name=\"1H\">", "MestReC"),
        ] {
            assert_eq!(one(path, bytes), Some((product.to_owned(), content.to_owned())), "{path}");
        }
        for (path, product) in [("a.mnova", "Mnova"), ("a.spectrus", "ACD/Labs"), ("a.wiff2", "Sciex Analyst")] {
            assert_eq!(
                one(path, b"something"),
                Some((product.to_owned(), "recognised by its name".to_owned())),
                "{path}"
            );
        }
        // Extensions that many programs use say nothing without the signature.
        for path in ["a.raw", "a.spc", "a.sp", "a.0", "a.lcd", "a.txt", "fid", "a.zip", "a.mrc"] {
            assert_eq!(one(path, b"something"), None, "{path}");
        }
        assert_eq!(one("empty.mnova", b""), None);
    }

    #[test]
    fn an_archive_within_is_not_called_the_file_of_a_program() {
        let source = MemorySource::new("m", [("x/a.nmrium.zip".to_owned(), [ARCHIVE, &[0; 40]].concat())]);
        let finds = scan(&source);
        assert_eq!(finds.len(), 1);
        let FindStatus::Damaged { error } = &finds[0].status else { panic!("{:?}", finds[0].status) };
        assert_eq!((error.path.as_str(), error.message.as_str()), ("x/a.nmrium.zip", INSIDE));
    }

    #[test]
    fn folders() {
        let list = products(&[
            ("w.raw/_FUNC001.DAT", b"1"),
            ("w.raw/_HEADER.TXT", b"1"),
            ("a.d/AcqData/MSScan.bin", b"1"),
            ("a.d/AcqData/MSPeak.bin", b"1"),
            ("b.d/analysis.tdf", b"1"),
            ("spin/acqu.par", b"1"),
            ("spin/data.1d", b"SORPATAD1.1V"),
            ("open/acqu.par", b"1"),
            ("open/data.1d", b"SORPATAD1.1V"),
            ("open/nmr_fid.dx", b"##TITLE="),
        ]);
        let list: Vec<_> = list.iter().map(|(path, product, _)| (path.as_str(), product.as_str())).collect();
        let expected = [
            ("a.d", "Agilent MassHunter"),
            ("b.d", "Bruker Compass"),
            ("spin", "Magritek Spinsolve"),
            ("w.raw", "Waters MassLynx"),
        ];
        assert_eq!(list, expected);
        // The opened folder itself is the measurement.
        assert_eq!(products(&[("_FUNC001.DAT", b"1"), ("_extern.inf", b"1")])[0].0, "");
    }

    #[test]
    fn every_product_has_advice_in_both_languages() {
        for (i, p) in PRODUCTS.iter().enumerate() {
            let Advice { product: name, english, german } = p.advice;
            assert!(PRODUCTS.iter().skip(i + 1).all(|q| q.advice.product != name), "{name} twice");
            assert!(!english.contains("  ") && !german.contains("  "), "{name}");
            // The same menus in both languages.
            let menus = |text: &str| text.matches('>').count();
            assert_eq!(menus(english), menus(german), "{name}");
            assert_eq!(advice(name), Some(&p.advice));
        }
        assert!(advice("Mnova").unwrap().english.contains("File > Save As > JCAMP-DX"));
    }

    #[test]
    fn reading_explains_the_way_out() {
        let source = MemorySource::new("m", [("a.mnova".to_owned(), b"Mestrelab Research".to_vec())]);
        let error = read(&source, &scan(&source)[0]).unwrap_err();
        assert!(error.message.contains("Mnova") && error.message.contains("File > Save As"), "{error}");
    }
}
