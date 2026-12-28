//! The XML of an mzML file, read as a stream: one spectrum in memory at a time.

use super::decode::{Compression, Encoded, Holds, Number};
use super::{Polarity, Precursor, SpectrumInfo};
use crate::error::{Error, ErrorKind, Result};
use crate::source::{Limits, Source};
use flate2::read::MultiGzDecoder;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::collections::HashMap;
use std::io::{BufRead, Read};

/// What stands before the spectra and is needed to understand them.
#[derive(Debug, Clone, Default)]
pub(super) struct Header {
    groups: HashMap<String, Vec<Param>>,
    pub announced: Option<usize>,
    pub instrument: Option<String>,
    pub date: Option<String>,
}

/// A statement in terms of the controlled vocabulary.
#[derive(Debug, Clone)]
struct Param {
    accession: String,
    name: String,
    value: String,
    unit: String,
}

/// A spectrum as it stands in the file, with its arrays still encoded.
#[derive(Debug, Clone, Default)]
pub(super) struct Element {
    pub info: SpectrumInfo,
    pub arrays: Vec<Encoded>,
    /// First byte and length.
    pub place: (u64, u64),
}

/// Statements in the shared groups of a file.
const MOST_PARAMS: usize = 10_000;
/// Groups a spectrum may refer to.
const MOST_REFERENCES: usize = 100;
/// Arrays of one spectrum.
const MOST_ARRAYS: usize = 64;

pub(super) struct Parser<'a> {
    path: &'a str,
    /// Bytes a single tag or text may have.
    longest: u64,
    pub header: Header,
    /// Stop where the spectra begin.
    pub only_header: bool,
}

/// Where a statement belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Elsewhere,
    Group,
    Instrument,
    Spectrum,
    Precursor,
    Array,
}

impl<'a> Parser<'a> {
    pub fn new(path: &'a str, limits: Limits) -> Self {
        // Eight bytes per value make eleven characters.
        let longest = limits.file_bytes.min((limits.points as u64).saturating_mul(12)).max(1 << 16);
        Self { path, longest, header: Header::default(), only_header: false }
    }

    /// Reads a file or a piece of it and hands over each spectrum. `visit` returns false to stop.
    pub fn run(&mut self, input: &mut dyn Read, visit: &mut dyn FnMut(&Element) -> Result<bool>) -> Result<()> {
        let mut reader = Reader::from_reader(Feed::new(input, self.longest));
        let mut buffer = Vec::new();
        let mut element: Option<Element> = None;
        let mut place = vec![(String::new(), Place::Elsewhere)];
        let mut group = String::new();
        let mut params = 0usize;
        let mut references = 0usize;
        let mut in_binary = false;
        let mut in_list = false;
        loop {
            buffer.clear();
            reader.get_mut().used = 0;
            let start = reader.buffer_position();
            let event = reader.read_event_into(&mut buffer).map_err(|e| self.broken(&e))?;
            let empty = matches!(event, Event::Empty(_));
            match event {
                Event::Start(tag) | Event::Empty(tag) => {
                    let name = tag.local_name().as_ref().to_owned();
                    let around = place.last().map_or(Place::Elsewhere, |p| p.1);
                    let mut inside = around;
                    match name.as_str() {
                        "referenceableParamGroup" => {
                            group = attribute(&tag, "id").unwrap_or_default();
                            inside = Place::Group;
                        }
                        "instrumentConfiguration" => inside = Place::Instrument,
                        // Source, analyser and detector of the instrument have statements of their own.
                        "componentList" | "chromatogramList" | "precursorList" | "productList" => {
                            inside = Place::Elsewhere;
                        }
                        // Drafts from before the standard store numbers in ways they do not state.
                        "mzML" => {
                            if let Some(version) = attribute(&tag, "version").filter(|v| v.starts_with("0.")) {
                                let version: String = version.chars().take(12).collect();
                                let message =
                                    format!("the file follows a draft of mzML (version {version}) and is not read");
                                return Err(Error::unsupported(self.path, message));
                            }
                        }
                        "run" => self.header.date = attribute(&tag, "startTimeStamp"),
                        "spectrumList" => {
                            self.header.announced = attribute(&tag, "count").and_then(|n| n.parse().ok());
                            if self.only_header {
                                return Ok(());
                            }
                            in_list = true;
                        }
                        "spectrum" => {
                            references = 0;
                            let id = attribute(&tag, "id").unwrap_or_default();
                            let number = |name| attribute(&tag, name).and_then(|n| n.parse().ok());
                            let info = SpectrumInfo {
                                index: number("index").unwrap_or(usize::MAX),
                                scan: scan_number(&id),
                                id,
                                points: number("defaultArrayLength").unwrap_or(0),
                                ..SpectrumInfo::default()
                            };
                            element = Some(Element { info, arrays: Vec::new(), place: (start, 0) });
                            inside = Place::Spectrum;
                        }
                        "selectedIon" => {
                            if let Some(e) = element.as_mut().filter(|e| e.info.precursors.len() < MOST_ARRAYS) {
                                e.info.precursors.push(Precursor::default());
                                inside = Place::Precursor;
                            }
                        }
                        "binaryDataArray" => {
                            if let Some(e) = &mut element {
                                if e.arrays.len() >= MOST_ARRAYS {
                                    return Err(Error::malformed(self.path, "a spectrum has too many arrays"));
                                }
                                let length = attribute(&tag, "arrayLength").and_then(|n| n.parse().ok());
                                e.arrays.push(Encoded::new(length.unwrap_or(e.info.points)));
                                inside = Place::Array;
                            }
                        }
                        "binary" => in_binary = !empty,
                        "cvParam" => {
                            let param = Param::read(&tag);
                            if around == Place::Group {
                                params += 1;
                                if params > MOST_PARAMS {
                                    return Err(Error::malformed(self.path, "the file has too many shared statements"));
                                }
                                self.header.groups.entry(group.clone()).or_default().push(param);
                            } else {
                                self.apply(&param, around, element.as_mut());
                            }
                        }
                        "referenceableParamGroupRef" => {
                            references += 1;
                            let name = attribute(&tag, "ref").filter(|_| references <= MOST_REFERENCES);
                            let group = name.and_then(|name| self.header.groups.get(&name).cloned());
                            for param in group.unwrap_or_default() {
                                self.apply(&param, around, element.as_mut());
                            }
                        }
                        _ => {}
                    }
                    if !empty {
                        if place.len() > 256 {
                            return Err(Error::new(
                                ErrorKind::Hostile,
                                self.path,
                                "the elements are nested too deeply",
                            ));
                        }
                        place.push((name, inside));
                    } else if name == "spectrum"
                        && let Some(element) = element.take()
                        && !visit(&element)?
                    {
                        return Ok(());
                    }
                }
                Event::End(tag) => {
                    let name = tag.local_name().as_ref().to_owned();
                    place.pop();
                    match name.as_str() {
                        "binary" => in_binary = false,
                        "spectrum" => {
                            if let Some(mut element) = element.take() {
                                element.place.1 = reader.buffer_position().saturating_sub(element.place.0);
                                if !visit(&element)? {
                                    return Ok(());
                                }
                            }
                        }
                        // Chromatograms and the index follow; they are not needed.
                        "spectrumList" => return Ok(()),
                        _ => {}
                    }
                }
                Event::Text(text) if in_binary => {
                    let array = element.as_mut().and_then(|e| e.arrays.last_mut());
                    if let Some(array) = array {
                        array.text.push_str(&text);
                    }
                }
                Event::DocType(_) => {
                    let message =
                        "the file declares its own document type, which mzML does not allow; it is not opened";
                    return Err(Error::new(ErrorKind::Hostile, self.path, message));
                }
                Event::Eof => {
                    return if in_list || element.is_some() {
                        Err(Error::new(ErrorKind::Truncated, self.path, "the file ends before its last spectrum."))
                    } else {
                        Ok(())
                    };
                }
                _ => {}
            }
        }
    }

    fn broken(&self, error: &quick_xml::Error) -> Error {
        match error {
            quick_xml::Error::Io(e) => Error::malformed(self.path, format!("the file cannot be read further: {e}.")),
            e => Error::malformed(self.path, format!("the XML is damaged: {e}.")),
        }
    }

    fn apply(&mut self, param: &Param, place: Place, element: Option<&mut Element>) {
        let value = || param.value.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        if place == Place::Instrument {
            // The model is a term without a value; "instrument model" stands for "not known".
            let generic = matches!(param.accession.as_str(), "MS:1000031" | "MS:1000529");
            if self.header.instrument.is_none() && !generic && param.value.is_empty() {
                self.header.instrument = Some(param.name.clone());
            }
            return;
        }
        let Some(element) = element else { return };
        let info = &mut element.info;
        if place == Place::Array {
            if let Some(array) = element.arrays.last_mut() {
                array.describe(&param.accession, &param.name);
            }
            return;
        }
        if place == Place::Precursor {
            let Some(ion) = info.precursors.last_mut() else { return };
            match param.accession.as_str() {
                "MS:1000744" | "MS:1000040" => ion.mz = value().unwrap_or(0.0),
                "MS:1000041" => ion.charge = param.value.trim().parse().ok(),
                "MS:1000042" => ion.intensity = value(),
                _ => {}
            }
            return;
        }
        if place != Place::Spectrum {
            return;
        }
        match param.accession.as_str() {
            "MS:1000511" => info.ms_level = param.value.trim().parse().ok(),
            // "MS1 spectrum", for files that leave out the level.
            "MS:1000579" => info.ms_level = info.ms_level.or(Some(1)),
            "MS:1000130" => info.polarity = Some(Polarity::Positive),
            "MS:1000129" => info.polarity = Some(Polarity::Negative),
            "MS:1000127" => info.centroided = Some(true),
            "MS:1000128" => info.centroided = Some(false),
            "MS:1000285" => info.total_intensity = value(),
            "MS:1000504" => info.base_peak = value().map(|mz| (mz, info.base_peak.map_or(f64::NAN, |p| p.1))),
            "MS:1000505" => info.base_peak = value().map(|i| (info.base_peak.map_or(f64::NAN, |p| p.0), i)),
            "MS:1000016" => {
                let seconds = match param.unit.as_str() {
                    "UO:0000010" | "MS:1000039" => 1.0,
                    "UO:0000028" => 1e-3,
                    "UO:0000032" => 3600.0,
                    // Minutes, and the usual meaning if no unit is given.
                    _ => 60.0,
                };
                // A sum of several scans begins with the first of them.
                info.retention_s = info.retention_s.or(value().map(|t| t * seconds));
            }
            _ => {}
        }
    }
}

impl Param {
    fn read(tag: &BytesStart) -> Self {
        let text = |name| attribute(tag, name).unwrap_or_default();
        Self { accession: text("accession"), name: text("name"), value: text("value"), unit: text("unitAccession") }
    }
}

/// Only the five entities every XML file knows are replaced; an attribute with others counts as missing.
fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let found = tag.try_get_attribute(name).ok()??;
    Some(found.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok()?.into_owned())
}

/// `scan=17` in `controllerType=0 controllerNumber=1 scan=17`; `scanId=17` of Agilent and `spectrum=17`.
fn scan_number(id: &str) -> Option<u64> {
    let value =
        |key: &str| id.split_whitespace().find_map(|part| part.strip_prefix(key)?.strip_prefix('=')?.parse().ok());
    value("scan").or_else(|| value("scanId")).or_else(|| value("spectrum"))
}

/// Buffered input that refuses endless tags and texts, which would otherwise fill the memory, and replaces everything
/// beyond ASCII, so that the declared encoding does not matter: the parts that are used are ASCII.
struct Feed<'a> {
    inner: &'a mut dyn Read,
    buffer: Vec<u8>,
    start: usize,
    /// Bytes handed out since the last event.
    used: u64,
    longest: u64,
}

impl<'a> Feed<'a> {
    fn new(inner: &'a mut dyn Read, longest: u64) -> Self {
        Self { inner, buffer: Vec::new(), start: 0, used: 0, longest }
    }
}

impl Read for Feed<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let ready = self.fill_buf()?;
        let n = ready.len().min(out.len());
        for (to, from) in out.iter_mut().zip(ready) {
            *to = *from;
        }
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Feed<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.start >= self.buffer.len() {
            if self.used > self.longest {
                return Err(std::io::Error::other("one of its parts is larger than this program reads"));
            }
            self.start = 0;
            self.buffer.resize(1 << 16, 0);
            let got = loop {
                match self.inner.read(&mut self.buffer) {
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    other => break other,
                }
            };
            self.buffer.truncate(*got.as_ref().unwrap_or(&0));
            got?;
            self.buffer.iter_mut().filter(|b| !b.is_ascii()).for_each(|b| *b = b'?');
        }
        Ok(self.buffer.get(self.start..).unwrap_or_default())
    }

    fn consume(&mut self, n: usize) {
        self.start += n;
        self.used += n as u64;
    }
}

pub(super) fn is_gzip(source: &dyn Source, path: &str) -> Result<bool> {
    Ok(source.head(path, 2)? == [0x1f, 0x8b])
}

/// Runs the parser over a whole file, unpacking it if necessary.
pub(super) fn stream(
    source: &dyn Source,
    path: &str,
    parser: &mut Parser,
    visit: &mut dyn FnMut(&Element) -> Result<bool>,
) -> Result<()> {
    let packed = is_gzip(source, path)?;
    let limit = source.limits().total_bytes;
    source.stream(path, &mut |input| {
        if packed { parser.run(&mut MultiGzDecoder::new(input).take(limit), visit) } else { parser.run(input, visit) }
    })
}

/// The beginning of a file, unpacked.
pub(super) fn head(source: &dyn Source, path: &str, len: usize) -> Result<Vec<u8>> {
    let bytes = source.head(path, len)?;
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok(bytes);
    }
    let mut out = Vec::new();
    // The packed head ends somewhere in the middle; what comes before is good.
    let _ = MultiGzDecoder::new(bytes.as_slice()).take(len as u64).read_to_end(&mut out);
    Ok(out)
}

/// Reads the spectrum at a known place; none if there is no whole spectrum.
pub(super) fn at(source: &dyn Source, path: &str, header: &Header, start: u64, len: u64) -> Result<Option<Element>> {
    let limits = source.limits();
    let mut parser = Parser::new(path, limits);
    let len = usize::try_from(len.min(parser.longest.saturating_mul(4))).unwrap_or(usize::MAX);
    let bytes = source.range(path, start, len)?;
    parser.header = header.clone();
    let mut found = None;
    // The piece may end in the middle of whatever follows the spectrum.
    let end = parser.run(&mut bytes.as_slice(), &mut |element| {
        found = Some(element.clone());
        Ok(false)
    });
    if found.is_none() {
        end?;
    }
    Ok(found)
}

/// Looks a spectrum up in the index at the end of an indexed file. None if there is no index or it makes no sense; what is
/// found there still has to be checked, because the index is wrong whenever a file was edited.
pub(super) fn indexed_place(source: &dyn Source, path: &str, index: usize) -> Option<(u64, u64)> {
    const TAIL: u64 = 1024;
    let size = source.size(path)?;
    if is_gzip(source, path).unwrap_or(true) {
        return None;
    }
    let tail = source.range(path, size.saturating_sub(TAIL), TAIL as usize).ok()?;
    let tail = String::from_utf8_lossy(&tail).into_owned();
    let (_, offset) = tail.split_once("<indexListOffset>")?;
    let offset: u64 = offset.split_once('<')?.0.trim().parse().ok()?;
    let length = size.checked_sub(offset).filter(|n| *n < 1 << 30)?;
    let list = source.range(path, offset, usize::try_from(length).ok()?).ok()?;
    let list = String::from_utf8_lossy(&list);
    let (_, list) = list.split_once("name=\"spectrum\"")?;
    let list = list.split_once("</index>").map_or(list, |(list, _)| list);
    let mut places = list.split("</offset>").filter_map(|entry| entry.rsplit_once('>')?.1.trim().parse::<u64>().ok());
    let start = places.nth(index)?;
    let end = places.next().unwrap_or(offset);
    Some((start, end.checked_sub(start)?))
}

impl Encoded {
    fn new(length: usize) -> Self {
        Self { holds: Holds::Unknown, number: None, compression: Compression::None, length, text: String::new() }
    }

    fn describe(&mut self, accession: &str, name: &str) {
        match accession {
            "MS:1000514" => self.holds = Holds::MassToCharge,
            "MS:1000515" => self.holds = Holds::Intensity,
            "MS:1000617" => self.holds = Holds::Wavelength,
            "MS:1000523" => self.number = Some(Number::F64),
            "MS:1000521" => self.number = Some(Number::F32),
            "MS:1000522" => self.number = Some(Number::I64),
            "MS:1000519" => self.number = Some(Number::I32),
            "MS:1000576" => self.compression = Compression::None,
            "MS:1000574" => self.compression = Compression::Zlib,
            "MS:1002312" => self.compression = Compression::Linear { zlib: false },
            "MS:1002313" => self.compression = Compression::Positive { zlib: false },
            "MS:1002314" => self.compression = Compression::Slof { zlib: false },
            "MS:1002746" => self.compression = Compression::Linear { zlib: true },
            "MS:1002747" => self.compression = Compression::Positive { zlib: true },
            "MS:1002748" => self.compression = Compression::Slof { zlib: true },
            _ if name.contains("compression") || name.contains("zstd") || name.contains("prediction") => {
                self.compression = Compression::Unknown(name.chars().take(80).collect());
            }
            _ => {}
        }
    }
}
