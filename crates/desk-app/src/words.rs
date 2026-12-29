//! What the readers and the processing say about a file, in German.
//!
//! `spectro-io` and `spectro-dsp` know nothing about the app and speak English. Their sentences are translated here, as a
//! program with message files does it: each entry is the sentence as it stands in the source, with `{}` for what is filled in.
//! What is filled in may be a sentence of its own. A test reads the source of both crates and fails if a sentence is missing.
//!
//! The project keeps the English sentence. It is translated whenever it is shown, so projects made before an entry was added
//! profit as well.
//!
//! An entry also says whether the person has to know: [`Weight::Serious`] is what makes a spectrum look like something it is not
//! (parts are missing, the axis is uncertain). It is shown at the spectrum itself; the rest is found under "Info".

use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What a reader has to say about a spectrum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Remark {
    pub text: Text,
    /// The spectrum is not what it looks like: parts are missing, or its axis is uncertain.
    pub serious: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weight {
    Plain,
    Serious,
}
use Weight::{Plain as P, Serious as S};

/// Weight, English, German. More special entries come before more general ones.
#[rustfmt::skip]
const WORDS: &[(Weight, &str, &str)] = &[
    // Incomplete or damaged data.
    (S, "the file ends early: {} bytes expected, {} found", "die Datei endet zu früh: {} Bytes erwartet, {} vorhanden"),
    (S, "{} of {} increments are in the file: the measurement was stopped early or the file is incomplete", "nur {} von {} Inkrementen sind in der Datei: Die Messung wurde vorzeitig beendet, oder die Datei ist unvollständig"),
    (S, "the FID ends after {} of {} values: the measurement was stopped early or the file is incomplete", "der FID endet nach {} von {} Werten: Die Messung wurde vorzeitig beendet, oder die Datei ist unvollständig"),
    (S, "the FID ends after {} of {} points: the measurement was stopped early or the file is incomplete", "der FID endet nach {} von {} Punkten: Die Messung wurde vorzeitig beendet, oder die Datei ist unvollständig"),
    (S, "{} of {} planned rows are in the file: the measurement was stopped early or the file is incomplete", "nur {} von {} geplanten Zeilen sind in der Datei: Die Messung wurde vorzeitig beendet, oder die Datei ist unvollständig"),
    (S, "only {} of {} increments contain data: the measurement was stopped early; the empty rest was left out", "nur {} von {} Inkrementen enthalten Daten: Die Messung wurde vorzeitig beendet; der leere Rest wurde weggelassen"),
    (S, "the data table ends after {} of {} points: the file is incomplete", "die Datentabelle endet nach {} von {} Punkten: Die Datei ist unvollständig"),
    (S, "{} of {} rows are in the file", "nur {} von {} Zeilen sind in der Datei: Sie ist unvollständig"),
    (S, "The file is damaged ({}): {} of {} spectra can be read.", "Die Datei ist beschädigt ({}): {} von {} Spektren lassen sich lesen."),
    (S, "The file is damaged ({}): {} spectra can be read.", "Die Datei ist beschädigt ({}): {} Spektren lassen sich lesen."),
    (S, "The file is damaged ({}); the sum covers what can be read.", "Die Datei ist beschädigt ({}); die Summe umfasst, was sich lesen lässt."),
    (S, "The file announces {} spectra, but holds {}.", "Die Datei kündigt {} Spektren an, enthält aber {}."),
    (S, "The file announces {} points, but holds {}.", "Die Datei kündigt {} Punkte an, enthält aber {}."),
    (S, "The file ends within the record: lists at its end may be incomplete.", "Die Datei endet mitten im Datensatz: Listen an ihrem Ende können unvollständig sein."),
    (S, "the file contains nothing but zeros", "die Datei enthält nur Nullen"),
    (S, "{} of {} check values in the file do not match the data: the file was altered or damaged, and intensities may be wrong", "{} von {} Prüfwerten in der Datei passen nicht zu den Daten: Sie wurde verändert oder beschädigt, und Intensitäten können falsch sein"),
    (S, "{} of {} table lines not beginning where they should: lines are missing or were altered, and positions may be shifted", "{} von {} Tabellenzeilen beginnen nicht, wo sie sollten: Zeilen fehlen oder wurden verändert, und Lagen können verschoben sein"),
    (S, "{} points are marked as missing and were set to zero", "{} Punkte sind als fehlend gekennzeichnet und wurden auf null gesetzt"),
    (S, "{} point is marked as missing and was set to zero", "{} Punkt ist als fehlend gekennzeichnet und wurde auf null gesetzt"),
    (S, "characters or numbers in the data table not readable and skipped: {}", "nicht lesbare und übergangene Zeichen oder Zahlen der Datentabelle: {}"),
    (S, "{} values in the file are not numbers and were set to zero", "Werte in der Datei, die keine Zahlen sind und auf null gesetzt wurden: {}"),
    (S, "lines of the data table without complete groups of numbers: {}", "Zeilen der Datentabelle ohne vollständige Zahlengruppen: {}"),
    (S, "rows with fewer or more points than stated, filled up with zeros or cut: {}", "Zeilen mit weniger oder mehr Punkten als angegeben, mit Nullen aufgefüllt oder gekürzt: {}"),
    (S, "the data table holds {} points, {} are stated; the rest was left out", "die Datentabelle enthält {} Punkte, angegeben sind {}; der Rest wurde weggelassen"),
    (S, "the data table holds {} points, {} are stated", "die Datentabelle enthält {} Punkte, angegeben sind {}"),
    (S, "real and imaginary part have different lengths; the first {} points were used", "Real- und Imaginärteil sind verschieden lang; benutzt wurden die ersten {} Punkte"),
    (S, "Some points are not numbers and were left out.", "Einige Punkte sind keine Zahlen und wurden weggelassen."),
    (S, "Some recorded values are not numbers; they count as zero.", "Einige aufgenommene Werte sind keine Zahlen; sie zählen als null."),
    (S, "Missing in the sum because they cannot be read: {} of the spectra.", "In der Summe fehlen, weil sie sich nicht lesen lassen: {} der Spektren."),
    (S, "Left out because they carry no time: {} of the spectra.", "Weggelassen, weil sie keine Zeit tragen: {} der Spektren."),
    // An axis that may be wrong.
    (S, "the file says that the indirect axis has to be turned round (REVERSE= yes), which is not possible with raw data of this kind; after an own transform it is mirrored", "laut Datei muss die indirekte Achse umgekehrt werden (REVERSE= yes), was mit Rohdaten dieser Art nicht geht; nach einer eigenen Transformation ist sie gespiegelt"),
    (S, "the indirect axis may be mirrored: the file states an unusual sense of rotation", "die indirekte Achse ist vielleicht gespiegelt: Die Datei nennt einen ungewöhnlichen Drehsinn"),
    (S, "the format does not state the sense of rotation in the indirect dimension; after a transform its axis may be mirrored", "das Format nennt den Drehsinn der indirekten Dimension nicht; nach einer Transformation ist ihre Achse vielleicht gespiegelt"),
    (S, "the file does not state how the indirect dimension was recorded, and the data do not tell; if signals appear twice, mirrored about the middle of the axis, it was echo/antiecho", "die Datei sagt nicht, wie die indirekte Dimension aufgenommen wurde, und die Daten verraten es nicht; erscheinen Signale doppelt, gespiegelt an der Mitte der Achse, war es Echo/Antiecho"),
    (S, "the file does not say how the indirect dimension was recorded; echo/antiecho is assumed because the sequence selects by gradients", "die Datei sagt nicht, wie die indirekte Dimension aufgenommen wurde; angenommen ist Echo/Antiecho, weil die Pulsfolge mit Gradienten auswählt"),
    (S, "recorded with TPPI, which has not been tried with data of this vendor; check the shifts of the indirect dimension", "mit TPPI aufgenommen, was an Daten dieses Herstellers nicht erprobt ist; bitte die Verschiebungen der indirekten Dimension prüfen"),
    (S, "the file does not say where 0 ppm lies; the axis starts at the right edge of the spectrum and has to be referenced", "die Datei sagt nicht, wo 0 ppm liegt; die Achse beginnt am rechten Rand des Spektrums und muss referenziert werden"),
    (S, "the file states where a known shift lies, but names no standard; compare with the solvent and set the reference if it does not fit", "die Datei nennt die Lage einer bekannten Verschiebung, aber keinen Standard; mit dem Lösungsmittel vergleichen und neu referenzieren, falls es nicht passt"),
    (S, "the file states no reference for the shift axis; the spectrum has to be referenced by hand", "die Datei nennt keine Referenz für die Verschiebungsachse; das Spektrum muss von Hand referenziert werden"),
    (P, "the file states no valid reference for the indirect axis; it was calculated from the direct one, on the scale of liquid ammonia", "die Datei nennt keine gültige Referenz für die indirekte Achse; sie wurde aus der direkten berechnet, auf der Skala des flüssigen Ammoniaks"),
    (P, "the file states no valid reference for the indirect axis; it was calculated from the direct one", "die Datei nennt keine gültige Referenz für die indirekte Achse; sie wurde aus der direkten berechnet"),
    (P, "the horizontal axis in the header contradicts the data table; the one in the table was used", "die waagerechte Achse im Kopf der Datei widerspricht der Datentabelle; benutzt wurde die der Tabelle"),
    (P, "the positions written at the rows contradict the header of the file; those of the header were used", "die an den Zeilen vermerkten Lagen widersprechen dem Kopf der Datei; benutzt wurden die des Kopfes"),
    (S, "the position of the first point (OFFSET) is missing or belongs to a wrong reference frequency; the axis was derived from the frequency of the transmitter", "die Lage des ersten Punktes (OFFSET) fehlt oder gehört zu einer falschen Referenzfrequenz; die Achse wurde aus der Senderfrequenz abgeleitet"),
    (S, "the frequency of the spectrometer is not stated; the axis is in Hz instead of ppm", "die Frequenz des Spektrometers ist nicht angegeben; die Achse zählt in Hz statt in ppm"),
    (S, "reference frequency or spectral width are not stated; the axis counts points instead of ppm", "Referenzfrequenz oder spektrale Breite sind nicht angegeben; die Achse zählt Punkte statt ppm"),
    (S, "the spectral width in the parameters is absurd; the axis counts points instead of ppm", "die spektrale Breite in den Parametern ist unsinnig; die Achse zählt Punkte statt ppm"),
    (S, "the spectral width of the indirect dimension is unknown; its axis counts increments", "die spektrale Breite der indirekten Dimension ist unbekannt; ihre Achse zählt Inkremente"),
    (S, "the file does not state the spectral width; the axis counts points", "die Datei nennt die spektrale Breite nicht; die Achse zählt Punkte"),
    (S, "the unit of an axis is not known; it counts points", "die Einheit einer Achse ist nicht bekannt; sie zählt Punkte"),
    (S, "the file does not describe the axis of the spectrum; it counts points", "die Datei beschreibt die Achse des Spektrums nicht; sie zählt Punkte"),
    (S, "the axis of the indirect dimension is not stated; it counts rows", "die Achse der indirekten Dimension ist nicht angegeben; sie zählt Zeilen"),
    (P, "unit of the horizontal axis: {}; the numbers are shown as they are", "Einheit der waagerechten Achse: {}; die Zahlen sind gezeigt, wie sie sind"),
    (S, "the file holds only the real part of the signal; the two sides of the centre cannot be told apart, and an own transform is not possible", "die Datei enthält nur den Realteil des Signals; die beiden Seiten der Mitte sind nicht zu unterscheiden, und eine eigene Transformation ist nicht möglich"),
    // Nothing that changes what is seen, but good to know.
    (P, "the file says that the spectrum has to be turned round (REVERSE= yes); this was taken into account", "laut Datei muss das Spektrum umgekehrt werden (REVERSE= yes); das ist berücksichtigt"),
    (P, "the factor stated for the horizontal axis ({}) fits neither the header nor the table and was left out", "der angegebene Faktor der waagerechten Achse ({}) passt weder zum Kopf noch zur Tabelle und blieb unberücksichtigt"),
    (P, "the shift axis was calculated from the frequencies in the file; it is only as good as their reference", "die Verschiebungsachse wurde aus den Frequenzen der Datei berechnet; sie ist nur so gut wie deren Referenz"),
    (P, "the file has room for {} increments, {} are stated as recorded; the rest was left out", "die Datei hat Platz für {} Inkremente, als aufgenommen angegeben sind {}; der Rest wurde weggelassen"),
    (P, "the file holds {} values, the parameters state {}; the rest was left out", "die Datei enthält {} Werte, die Parameter nennen {}; der Rest wurde weggelassen"),
    (P, "the last increment consists of one row instead of two and was left out", "das letzte Inkrement besteht aus einer Zeile statt aus zweien und wurde weggelassen"),
    (P, "The last signal of the indirect dimension has no partner and was left out.", "Das letzte Signal der indirekten Dimension hat keinen Partner und wurde weggelassen."),
    (S, "how the numbers are stored was not saved with them; it was found from the values themselves, and their common factor is unknown, so the intensities cannot be compared with those of other spectra", "wie die Zahlen abgelegt sind, wurde nicht mit ihnen gespeichert; es ist aus den Werten selbst erschlossen, und ihr gemeinsamer Faktor ist unbekannt, sodass sich die Intensitäten nicht mit denen anderer Spektren vergleichen lassen"),
    (P, "how the numbers are stored was not saved with them, and the values do not tell", "wie die Zahlen abgelegt sind, wurde nicht mit ihnen gespeichert, und die Werte verraten es nicht"),
    (S, "the parameters saved with the measurement (acqus) are missing; those of the editor (acqu) were used", "die mit der Messung gespeicherten Parameter (acqus) fehlen; benutzt wurden die des Editors (acqu)"),
    (S, "the parameters saved for the indirect dimension (proc2s) are missing; its axis was derived from the frequency of the transmitter and may be shifted; compare with known signals", "die für die indirekte Dimension gespeicherten Parameter (proc2s) fehlen; ihre Achse wurde aus der Senderfrequenz abgeleitet und ist vielleicht verschoben; bitte mit bekannten Signalen vergleichen"),
    (S, "the parameters saved for the indirect dimension (proc2s) are missing; its axis comes from the settings of the editor (proc2), which may belong to another spectrum; compare with known signals", "die für die indirekte Dimension gespeicherten Parameter (proc2s) fehlen; ihre Achse stammt aus den Einstellungen des Editors (proc2), die zu einem anderen Spektrum gehören können; bitte mit bekannten Signalen vergleichen"),
    (P, "the parameters saved with the spectrum are missing, and without them the order of the values in the matrix is not known", "die mit dem Spektrum gespeicherten Parameter fehlen, und ohne sie ist die Reihenfolge der Werte in der Matrix nicht bekannt"),
    (S, "the parameters saved with the spectrum (procs) are missing; the axis was derived from the frequency of the transmitter and may be shifted; compare with the solvent", "die mit dem Spektrum gespeicherten Parameter (procs) fehlen; die Achse wurde aus der Senderfrequenz abgeleitet und ist vielleicht verschoben; bitte mit dem Lösungsmittel vergleichen"),
    (S, "the parameters saved with the spectrum (procs) are missing; the axis comes from the settings of the editor (proc), which may belong to another spectrum; compare with the solvent", "die mit dem Spektrum gespeicherten Parameter (procs) fehlen; die Achse stammt aus den Einstellungen des Editors (proc), die zu einem anderen Spektrum gehören können; bitte mit dem Lösungsmittel vergleichen"),
    (P, "the parameters of the measurement (acqus) are not there; solvent, pulse sequence and kind of experiment are unknown. Open the folder of the whole measurement if you have it", "die Parameter der Messung (acqus) fehlen; Lösungsmittel, Pulsfolge und Art des Experiments sind unbekannt. Öffne den Ordner der ganzen Messung, wenn Du ihn hast"),
    (P, "the parameters do not state the number of points (TD); it was taken from the size of the file", "die Parameter nennen die Zahl der Punkte (TD) nicht; sie wurde aus der Größe der Datei bestimmt"),
    (P, "the parameters of the indirect dimension (acqu2s) do not state its size; it was taken from the size of the file", "die Parameter der indirekten Dimension (acqu2s) nennen ihre Größe nicht; sie wurde aus der Größe der Datei bestimmt"),
    (P, "only the direct dimension is transformed; the rows are increments, not a second frequency", "nur die direkte Dimension ist transformiert; die Zeilen sind Inkremente, keine zweite Frequenz"),
    (P, "the delay of the digital filter is not stated and not in the table for older consoles; an own transform needs a large first-order phase correction", "die Verzögerung des digitalen Filters ist nicht angegeben und steht nicht in der Tabelle älterer Konsolen; eine eigene Transformation braucht eine große Phasenkorrektur erster Ordnung"),
    (P, "the delay of the digital filter is not stated; an own transform needs a first-order phase correction", "die Verzögerung des digitalen Filters ist nicht angegeben; eine eigene Transformation braucht eine Phasenkorrektur erster Ordnung"),
    (P, "how the indirect dimension was recorded (FnMODE) is not stated; it was concluded from the processing parameters (MC2)", "wie die indirekte Dimension aufgenommen wurde (FnMODE), ist nicht angegeben; es wurde aus den Verarbeitungsparametern (MC2) geschlossen"),
    (P, "how the indirect dimension was recorded (FnMODE) is not stated; an own transform needs this information", "wie die indirekte Dimension aufgenommen wurde (FnMODE), ist nicht angegeben; eine eigene Transformation braucht diese Angabe"),
    (P, "how the indirect dimension was recorded is not stated; an own transform needs this information", "wie die indirekte Dimension aufgenommen wurde, ist nicht angegeben; eine eigene Transformation braucht diese Angabe"),
    (P, "non-uniform sampling: the list of recorded increments (nuslist) is missing, so the raw data cannot be transformed; use the processed spectrum", "lückenhafte Aufnahme: Die Liste der aufgenommenen Inkremente (nuslist) fehlt, die Rohdaten lassen sich deshalb nicht transformieren; benutze das verarbeitete Spektrum"),
    (P, "non-uniform sampling: the list of increments (nuslist) has {} entries for {} recorded increments, so the raw data cannot be transformed; use the processed spectrum", "lückenhafte Aufnahme: Die Liste der Inkremente (nuslist) hat {} Einträge für {} aufgenommene Inkremente, die Rohdaten lassen sich deshalb nicht transformieren; benutze das verarbeitete Spektrum"),
    (P, "non-uniform sampling: the list of recorded increments is missing or damaged, so the raw data cannot be transformed", "lückenhafte Aufnahme: Die Liste der aufgenommenen Inkremente fehlt oder ist beschädigt, die Rohdaten lassen sich deshalb nicht transformieren"),
    (P, "non-uniform sampling: the list of recorded increments (sampling.sch) is missing or too short, so the raw data cannot be transformed", "lückenhafte Aufnahme: Die Liste der aufgenommenen Inkremente (sampling.sch) fehlt oder ist zu kurz, die Rohdaten lassen sich deshalb nicht transformieren"),
    (P, "non-uniform sampling: JCAMP-DX does not carry the list of recorded increments, so the raw data cannot be transformed", "lückenhafte Aufnahme: JCAMP-DX überliefert die Liste der aufgenommenen Inkremente nicht, die Rohdaten lassen sich deshalb nicht transformieren"),
    (P, "non-uniform sampling: {} of {} increments were recorded", "lückenhafte Aufnahme: {} von {} Inkrementen wurden aufgenommen"),
    (P, "the imaginary part is incomplete and was left out", "der Imaginärteil ist unvollständig und wurde weggelassen"),
    (P, "the imaginary part of the indirect dimension was left out; its phase cannot be changed any more", "der Imaginärteil der indirekten Dimension wurde weggelassen; ihre Phase lässt sich nicht mehr ändern"),
    (P, "rows with fewer than {} scans were scaled up to match the others", "Zeilen mit weniger als {} Scans wurden hochgerechnet, damit sie zu den anderen passen"),
    (P, "the file calls its numbers {}, but holds 32-bit numbers; they were read as such", "die Datei nennt ihre Zahlen {}, enthält aber Zahlen mit 32 Bit; so wurden sie gelesen"),
    (P, "a series of {} one-dimensional spectra, {} changes from one to the next", "eine Reihe von {} eindimensionalen Spektren, {} ändert sich von einem zum nächsten"),
    (P, "a series of {} one-dimensional spectra with delays from {} to {} s", "eine Reihe von {} eindimensionalen Spektren, Wartezeiten von {} bis {} s"),
    (P, "a series of {} one-dimensional spectra", "eine Reihe von {} eindimensionalen Spektren"),
    (P, "vertical axis: {}", "senkrechte Achse: {}"),
    (S, "the file does not say whether its bands point up or down; down was assumed", "die Datei sagt nicht, ob ihre Banden nach oben oder nach unten zeigen; angenommen wurde nach unten"),
    (S, "the file does not say whether its bands point up or down; up was assumed", "die Datei sagt nicht, ob ihre Banden nach oben oder nach unten zeigen; angenommen wurde nach oben"),
    (P, "the file also holds the variance of the measurement; it is not a spectrum and was left out", "die Datei enthält auch die Varianz der Messung; sie ist kein Spektrum und wurde weggelassen"),
    (P, "the variance of a measurement, not a spectrum", "die Varianz einer Messung, kein Spektrum"),
    (P, "horizontal axis converted from {} to nanometres", "waagerechte Achse aus {} in Nanometer umgerechnet"),
    (P, "Sum of {} spectra of MS level {}; points within {} ppm were put together.", "Summe von {} Spektren der MS-Stufe {}; Punkte innerhalb von {} ppm sind zusammengefasst."),
    (P, "The file contains no survey spectra, so fragments of different ions were added up.", "Die Datei enthält keine Übersichtsspektren, addiert sind deshalb Fragmente verschiedener Ionen."),
    (P, "The file contains no survey spectra; these are fragment spectra of MS level {}.", "Die Datei enthält keine Übersichtsspektren; dies sind Fragmentspektren der MS-Stufe {}."),
    (P, "Points outside of m/z 1 to 100000 were left out.", "Punkte außerhalb von m/z 1 bis 100000 wurden weggelassen."),
    (P, "The sum mixes spectra of positive and negative ions.", "Die Summe mischt Spektren positiver und negativer Ionen."),
    (P, "not phased automatically: {}", "nicht automatisch phasiert: {}"),
    (P, "the data do not fit their axes", "die Daten passen nicht zu ihren Achsen"),
    (P, "a display of the spectrometer, not a spectrum", "eine Anzeige des Spektrometers, kein Spektrum"),
    (P, "The indirect dimension was extended from {} to {} signals by linear prediction.", "Die indirekte Dimension wurde durch lineare Vorhersage von {} auf {} Signale verlängert."),
    (P, "linear prediction is meant for the indirect dimension", "lineare Vorhersage ist für die indirekte Dimension gedacht"),
    // NMReDATA.
    (P, "All atoms of the structure lie at the same point; the file holds no drawing of it.", "Alle Atome der Struktur liegen am selben Punkt; die Datei enthält keine Zeichnung von ihr."),
    (S, "The assignment names atoms the structure does not have; they are left out.", "Die Zuordnung nennt Atome, die es in der Struktur nicht gibt; sie wurden weggelassen."),
    (S, "Some signals carry labels that are missing in the assignment.", "Einige Signale tragen Marken, die in der Zuordnung fehlen."),
    (P, "The header of the structure has {} lines instead of 3.", "Der Kopf der Struktur hat {} Zeilen statt 3."),
    (P, "The structure has bonds of an unusual kind; they are taken as single bonds.", "Die Struktur hat Bindungen einer ungewöhnlichen Art; sie gelten als Einfachbindungen."),
    (P, "The structure has no atoms.", "Die Struktur hat keine Atome."),
    (P, "The structure is drawn with aromatic bonds; hydrogens at ring nitrogens cannot be told from it.", "Die Struktur ist mit aromatischen Bindungen gezeichnet; Wasserstoffe an Ringstickstoffen sind daraus nicht zu erkennen."),
    (P, "“{}” in the structure is not an element this program knows.", "„{}“ in der Struktur ist kein Element, das dieses Programm kennt."),
    (P, "The second structure in the file does not have the same atoms and is ignored.", "Die zweite Struktur in der Datei hat nicht dieselben Atome und bleibt unbeachtet."),
    (P, "The file does not say which version of the format it follows.", "Die Datei sagt nicht, welcher Fassung des Formats sie folgt."),
    (P, "The file has assignments left open although it states a level without them.", "Die Datei lässt Zuordnungen offen, obwohl sie eine Stufe ohne offene Zuordnungen angibt."),
    (P, "Some lines stand outside of any tag and are ignored.", "Einige Zeilen stehen außerhalb jeder Marke und bleiben unbeachtet."),
    (P, "Not understood in {}: “{}”", "Nicht verstanden in {}: „{}“"),
    (P, "The temperature is given in °C and was converted to kelvin.", "Die Temperatur ist in °C angegeben und wurde in Kelvin umgerechnet."),
    (P, "The assignment gives a range instead of a shift; its middle was taken.", "Die Zuordnung nennt einen Bereich statt einer Verschiebung; benutzt wurde seine Mitte."),
    (P, "A label occurs more than once in the assignment.", "Eine Marke kommt in der Zuordnung mehr als einmal vor."),
    (P, "The file lists equivalent couplings; this statement is not kept.", "Die Datei nennt gleichwertige Kopplungen; diese Angabe wird nicht übernommen."),
    (P, "The attribute “{}” of some signals is not known and was left out.", "Die Angabe „{}“ einiger Signale ist nicht bekannt und wurde weggelassen."),
    // Why something cannot be read.
    (P, "the file is empty", "die Datei ist leer"),
    (P, "the file states a size of zero points", "die Datei nennt eine Größe von null Punkten"),
    (P, "the file claims {} points, more than the {} this program reads; it is probably damaged", "die Datei behauptet {} Punkte, mehr als die {}, die dieses Programm liest; sie ist wahrscheinlich beschädigt"),
    (P, "the file claims more than the {} points this program reads; it is probably damaged", "die Datei behauptet mehr als die {} Punkte, die dieses Programm liest; sie ist wahrscheinlich beschädigt"),
    (P, "numbers of the unknown type {} ({})", "Zahlen der unbekannten Art {} ({})"),
    (P, "the file contains numbers of an unknown type", "die Datei enthält Zahlen einer unbekannten Art"),
    (P, "the file contains no spectrum (data type {})", "die Datei enthält kein Spektrum (Datenart {})"),
    (P, "the file contains no spectrum", "die Datei enthält kein Spektrum"),
    (P, "the folder holds no processed spectrum (1r or 2rr)", "der Ordner enthält kein verarbeitetes Spektrum (1r oder 2rr)"),
    (P, "a spectrum with three dimensions; only one and two are supported", "ein Spektrum mit drei Dimensionen; unterstützt sind nur eine und zwei"),
    (P, "a spectrum with three or more dimensions; only one and two are supported", "ein Spektrum mit drei oder mehr Dimensionen; unterstützt sind nur eine und zwei"),
    (P, "a measurement with {} dimensions; only one and two are supported", "eine Messung mit {} Dimensionen; unterstützt sind nur eine und zwei"),
    (P, "three- and higher-dimensional measurements are not supported", "Messungen mit drei und mehr Dimensionen sind nicht unterstützt"),
    (P, "raw data with more than two dimensions are not supported", "Rohdaten mit mehr als zwei Dimensionen sind nicht unterstützt"),
    (P, "data with more than two dimensions are not supported", "Daten mit mehr als zwei Dimensionen sind nicht unterstützt"),
    (P, "{}-dimensional NMRPipe data are not supported, only one- and two-dimensional ones", "{}-dimensionale NMRPipe-Daten sind nicht unterstützt, nur ein- und zweidimensionale"),
    (P, "{} phases per increment; one or two are supported", "{} Phasen je Inkrement; unterstützt sind eine und zwei"),
    (P, "the processing parameters are missing; without them the spectrum cannot be read", "die Verarbeitungsparameter fehlen; ohne sie lässt sich das Spektrum nicht lesen"),
    (P, "the parameters do not state the number of points (SI)", "die Parameter nennen die Zahl der Punkte (SI) nicht"),
    (P, "the size of the stored tiles (XDIM) does not divide the size of the spectrum (SI)", "die Größe der gespeicherten Kacheln (XDIM) teilt die Größe des Spektrums (SI) nicht"),
    (P, "the acquisition parameters are missing; without them the raw data cannot be read", "die Aufnahmeparameter fehlen; ohne sie lassen sich die Rohdaten nicht lesen"),
    (P, "the folder holds the parameters of a measurement but no data (fid, ser or a processed spectrum)", "der Ordner enthält die Parameter einer Messung, aber keine Daten (fid, ser oder ein verarbeitetes Spektrum)"),
    (P, "the spectral width (SW_h) is missing or zero; without it the time axis is unknown", "die spektrale Breite (SW_h) fehlt oder ist null; ohne sie ist die Zeitachse unbekannt"),
    (P, "several spectra in one table (NTUPLES), as in chromatographic runs; only NMR data of this form can be read", "mehrere Spektren in einer Tabelle (NTUPLES), wie bei Chromatographieläufen; in dieser Form sind nur NMR-Daten lesbar"),
    (P, "the file does not state {}", "die Datei nennt nicht: {}"),
    (P, "the horizontal axis (FIRSTX, LASTX)", "die waagerechte Achse (FIRSTX, LASTX)"),
    (P, "a table with real values", "eine Tabelle mit reellen Werten"),
    (P, "the data table is empty", "die Datentabelle ist leer"),
    (P, "the time axis of the indirect dimension runs backwards", "die Zeitachse der indirekten Dimension läuft rückwärts"),
    (P, "the time axis runs backwards", "die Zeitachse läuft rückwärts"),
    (P, "the file describes no dimension", "die Datei beschreibt keine Dimension"),
    (P, "this is not a JEOL Delta file", "das ist keine Datei von JEOL Delta"),
    (P, "this is not an nmrML file", "das ist keine nmrML-Datei"),
    (P, "this is not an NMRPipe file", "das ist keine NMRPipe-Datei"),
    (P, "this is not a raw data file of a Varian or Agilent spectrometer", "das ist keine Rohdatendatei eines Spektrometers von Varian oder Agilent"),
    (P, "the byte order stated in the file is not valid", "die in der Datei angegebene Bytefolge ist ungültig"),
    (P, "data stored as an envelope are not supported", "als Hüllkurve gespeicherte Daten sind nicht unterstützt"),
    (P, "the data are arranged in an unknown way", "die Daten sind auf unbekannte Weise angeordnet"),
    (P, "the size stated in the file does not fit the arrangement of the data", "die angegebene Größe passt nicht zur Anordnung der Daten"),
    (P, "the {} of dimension {} is not valid", "ungültige Angabe ({}) für Dimension {}"),
    (P, "the spectrum “{}” {}", "das Spektrum „{}“ {}"),
    (P, "has {} m/z values but {} intensities", "hat {} m/z-Werte, aber {} Intensitäten"),
    (P, "has no points", "hat keine Punkte"),
    (P, "has no usable points", "hat keine brauchbaren Punkte"),
    (P, "has no m/z values", "hat keine m/z-Werte"),
    (P, "has no intensities", "hat keine Intensitäten"),
    (P, "a spectrum has more than {} points", "ein Spektrum hat mehr als {} Punkte"),
    (P, "the points are packed with a method this program does not know ({})", "die Punkte sind mit einem Verfahren gepackt, das dieses Programm nicht kennt ({})"),
    (P, "the points are not valid base64: {}", "die Punkte sind kein gültiges Base64: {}"),
    (P, "the points cannot be unpacked: {}", "die Punkte lassen sich nicht entpacken: {}"),
    (P, "the points packed with MS-Numpress are damaged", "die mit MS-Numpress gepackten Punkte sind beschädigt"),
    (P, "the file does not say how the points are stored", "die Datei sagt nicht, wie die Punkte gespeichert sind"),
    (P, "the file holds more than {} spectra", "die Datei enthält mehr als {} Spektren"),
    (P, "the file has no spectrum {}", "die Datei hat kein Spektrum {}"),
    (P, "the file is named like an mzML file, but does not contain one", "die Datei heißt wie eine mzML-Datei, ist aber keine"),
    (P, "the file contains no spectra, only chromatograms or nothing at all", "die Datei enthält keine Spektren, nur Chromatogramme oder gar nichts"),
    (P, "there is no part “{}”", "es gibt keinen Teil „{}“"),
    (P, "there is no part {}", "es gibt keinen Teil {}"),
    (P, "there is no record {}", "es gibt keinen Datensatz {}"),
    (P, "there is no such file", "es gibt keine solche Datei"),
    (P, "there is no reader for this format", "für dieses Format gibt es keinen Leser"),
    (P, "the spectrum has no points", "das Spektrum hat keine Punkte"),
    (P, "the spectrum is empty", "das Spektrum ist leer"),
    (P, "the FID is empty", "der FID ist leer"),
    (P, "the overview has more than {} points", "die Übersicht hat mehr als {} Punkte"),
    (P, "the file contains no mass spectrum that can be read", "die Datei enthält kein lesbares Massenspektrum"),
    (P, "the file contains no mass spectrum", "die Datei enthält kein Massenspektrum"),
    (P, "the spectra carry no times, so there is no chromatogram", "die Spektren tragen keine Zeiten, deshalb gibt es kein Chromatogramm"),
    (P, "the file follows a draft of mzML (version {}) and is not read", "die Datei folgt einem Entwurf von mzML (Version {}) und wird nicht gelesen"),
    (P, "a spectrum has too many arrays", "ein Spektrum hat zu viele Datenreihen"),
    (P, "the file has too many shared statements", "die Datei hat zu viele gemeinsame Angaben"),
    (P, "the elements are nested too deeply", "die Elemente sind zu tief verschachtelt"),
    (P, "the file declares its own document type, which mzML does not allow; it is not opened", "die Datei erklärt einen eigenen Dokumenttyp, was mzML nicht erlaubt; sie wird nicht geöffnet"),
    (P, "the file ends before its last spectrum.", "die Datei endet vor ihrem letzten Spektrum."),
    (P, "the file cannot be read further: {}.", "die Datei lässt sich nicht weiter lesen: {}."),
    (P, "the XML is damaged at byte {}", "das XML ist bei Byte {} beschädigt"),
    (P, "the XML is damaged.", "das XML ist beschädigt."),
    (P, "one of its parts is larger than this program reads", "einer ihrer Teile ist größer, als dieses Programm liest"),
    (P, "the file holds more than {} records; split it first", "die Datei enthält mehr als {} Datensätze; teile sie zuerst auf"),
    (P, "the file has no NMReDATA tags", "die Datei hat keine NMReDATA-Marken"),
    (P, "the text has no NMReDATA tags", "der Text hat keine NMReDATA-Marken"),
    (P, "an NMReDATA record holds a structure and lists of signals, but no spectrum; the spectra lie beside it", "ein NMReDATA-Datensatz enthält eine Struktur und Signallisten, aber kein Spektrum; die Spektren liegen daneben"),
    (P, "the file has no structure: the molfile ends within its header", "die Datei hat keine Struktur: Das Molfile endet in seinem Kopf"),
    (P, "the file has no structure: the numbers of atoms and bonds are missing", "die Datei hat keine Struktur: Die Zahlen der Atome und Bindungen fehlen"),
    (P, "a structure with more than {} atoms is not read", "eine Struktur mit mehr als {} Atomen wird nicht gelesen"),
    (P, "a structure with {} atoms is not read", "eine Struktur mit {} Atomen wird nicht gelesen"),
    (P, "the structure is cut off: {} atoms and {} bonds are announced", "die Struktur ist abgeschnitten: angekündigt sind {} Atome und {} Bindungen"),
    (P, "the line of atom {} cannot be understood", "die Zeile von Atom {} ist nicht zu verstehen"),
    (P, "the line of bond {} cannot be understood", "die Zeile von Bindung {} ist nicht zu verstehen"),
    (P, "an atom cannot be understood: “{}”", "ein Atom ist nicht zu verstehen: „{}“"),
    (P, "a bond cannot be understood: “{}”", "eine Bindung ist nicht zu verstehen: „{}“"),
    (P, "a record with more than {} lines is not read", "ein Datensatz mit mehr als {} Zeilen wird nicht gelesen"),
    (P, "the format does not describe the axes of processed multidimensional spectra; only the raw data can be read", "das Format beschreibt die Achsen verarbeiteter mehrdimensionaler Spektren nicht; lesbar sind nur die Rohdaten"),
    (P, "the file contains neither an FID nor a spectrum", "die Datei enthält weder einen FID noch ein Spektrum"),
    (P, "the file contains no FID", "die Datei enthält keinen FID"),
    (P, "the positions of the points of this spectrum are not evenly spaced", "die Punkte dieses Spektrums liegen nicht in gleichen Abständen"),
    (P, "the number format {} is not known", "das Zahlenformat {} ist nicht bekannt"),
    (P, "the encoded data are damaged", "die kodierten Daten sind beschädigt"),
    (P, "the compressed data are damaged", "die gepackten Daten sind beschädigt"),
    (P, "unpacked, the data would be larger than this program reads", "entpackt wären die Daten größer, als dieses Programm liest"),
    (P, "only the parameters (procpar) are here, the file fid with the measured data is missing", "nur die Parameter (procpar) sind da, die Datei fid mit den Messdaten fehlt"),
    (P, "these are processed data in the internal format of VnmrJ, which cannot be read; save the measurement in VnmrJ (File, Save as) and open the folder whose name ends in .fid", "das sind verarbeitete Daten im internen Format von VnmrJ, das sich nicht lesen lässt; speichere die Messung in VnmrJ (File, Save as) und öffne den Ordner, dessen Name auf .fid endet"),
    (P, "the file holds processed data; only raw data of VnmrJ can be read", "die Datei enthält verarbeitete Daten; von VnmrJ sind nur Rohdaten lesbar"),
    (P, "the file procpar with the parameters is missing; open the folder that contains both fid and procpar", "die Datei procpar mit den Parametern fehlt; öffne den Ordner, der fid und procpar enthält"),
    (P, "the file contains no parameters", "die Datei enthält keine Parameter"),
    (P, "the file was created but contains no measured data yet", "die Datei wurde angelegt, enthält aber noch keine Messdaten"),
    (P, "the number of values does not fit the axes stated in the file", "die Zahl der Werte passt nicht zu den in der Datei angegebenen Achsen"),
    (P, "the file contains {}", "die Datei enthält {}"),
    // Files, folders, archives.
    (P, "cannot be opened: {}", "lässt sich nicht öffnen: {}"),
    (P, "cannot be read: {}", "lässt sich nicht lesen: {}"),
    (P, "it does not exist", "es ist nicht vorhanden"),
    (P, "you have no permission to read it", "Dir fehlt die Berechtigung, es zu lesen"),
    (P, "the system reports an error ({})", "das System meldet einen Fehler ({})"),
    (P, "the folder holds more than {} files; choose a smaller one", "der Ordner enthält mehr als {} Dateien; wähle einen kleineren"),
    (P, "the file is larger than {} bytes", "die Datei ist größer als {} Bytes"),
    (P, "the file is larger than this program reads", "die Datei ist größer, als dieses Programm liest"),
    (P, "this is not a ZIP archive, or its end is missing", "das ist kein ZIP-Archiv, oder sein Ende fehlt"),
    (P, "an archive inside the opened folder or archive is not looked into; unpack it or open the ZIP file itself", "ein Archiv in dem geöffneten Ordner oder Archiv wird nicht durchsucht; entpacke es oder öffne die ZIP-Datei selbst"),
    (P, "the archive is damaged", "das Archiv ist beschädigt"),
    (P, "the archive is protected with a password; unpack it first", "das Archiv ist mit einem Kennwort geschützt; entpacke es zuerst"),
    (P, "the archive uses a kind of compression this program does not know; unpack it first", "das Archiv ist auf eine Weise gepackt, die dieses Programm nicht kennt; entpacke es zuerst"),
    (P, "the archive holds more than {} files", "das Archiv enthält mehr als {} Dateien"),
    (P, "the archive contains names that point outside of it and is not opened", "das Archiv enthält Namen, die aus ihm hinausführen, und wird nicht geöffnet"),
    (P, "the archive contains a file that unpacks to more than {} times its size, {} bytes, and is not opened", "das Archiv enthält eine Datei, die sich auf mehr als das {}-Fache ihrer Größe entpackt, {} Bytes, und wird nicht geöffnet"),
    (P, "unpacked, the archive would be larger than {} bytes", "entpackt wäre das Archiv größer als {} Bytes"),
    (P, "unpacked, the file is larger than {} bytes", "entpackt ist die Datei größer als {} Bytes"),
    (P, "a link to another place; links are not followed", "ein Verweis auf einen anderen Ort; Verweisen wird nicht gefolgt"),
    // Processing.
    (P, "the data set contains no points", "die Daten enthalten keine Punkte"),
    (P, "the number of values does not match the axes", "die Zahl der Werte passt nicht zu den Achsen"),
    (P, "data with {} dimensions are not supported here", "Daten mit {} Dimensionen sind hier nicht unterstützt"),
    (P, "expected a signal over time, got a spectrum", "erwartet war ein Signal über der Zeit, da ist ein Spektrum"),
    (P, "expected a spectrum, got a signal over time", "erwartet war ein Spektrum, da ist ein Signal über der Zeit"),
    (P, "recorded with gaps in the indirect dimension; an ordinary transform would be wrong", "in der indirekten Dimension mit Lücken aufgenommen; eine gewöhnliche Transformation wäre falsch"),
    (P, "recorded with a single detector, which cannot tell the two sides of the carrier apart", "mit einem einzigen Detektor aufgenommen, der die beiden Seiten des Trägers nicht unterscheiden kann"),
    (P, "unusable setting: {}", "unbrauchbare Einstellung: {}"),
    (P, "the result would have {} points, the limit is {}", "das Ergebnis hätte {} Punkte, die Grenze liegt bei {}"),
    (P, "no signal stands out from the noise", "kein Signal hebt sich vom Rauschen ab"),
    (P, "the range contains no points of the spectrum", "der Bereich enthält keine Punkte des Spektrums"),
    (P, "this version is missing", "diese Fassung fehlt"),
    (P, "no line stands out from the noise", "keine Linie hebt sich vom Rauschen ab"),
    (P, "{} lines, too many for a first-order pattern", "{} Linien, zu viele für ein Muster erster Ordnung"),
    (P, "no first-order pattern fits", "kein Muster erster Ordnung passt"),
    (P, "the best first-order pattern ({}) leaves {} % of the curve unexplained", "das beste Muster erster Ordnung ({}) lässt {} % der Kurve unerklärt"),
    (P, "{} and {} fit equally well", "{} und {} passen gleich gut"),
    (P, "{} fits, but not the line at {} ppm", "{} passt, aber nicht die Linie bei {} ppm"),
    (P, "settings do not match the number of dimensions", "die Einstellungen passen nicht zur Zahl der Dimensionen"),
    (P, "settings for {} dimensions, data with {}", "Einstellungen für {} Dimensionen, Daten mit {}"),
    (P, "a matrix has no axis {}", "eine Matrix hat keine Achse {}"),
    (P, "{} is not a number", "{} ist keine Zahl"),
    (P, "gb must lie between 0 and 1", "gb muss zwischen 0 und 1 liegen"),
    (P, "ssb must not be negative", "ssb darf nicht negativ sein"),
    (P, "a spectrum needs at least 2 points", "ein Spektrum braucht mindestens 2 Punkte"),
    (P, "a known position is not a number", "eine bekannte Lage ist keine Zahl"),
    (P, "both dimensions must show the same nucleus", "beide Dimensionen müssen denselben Kern zeigen"),
    (P, "the indirect dimension needs pairs of signals", "die indirekte Dimension braucht Paare von Signalen"),
    (P, "the shift is not a number", "die Verschiebung ist keine Zahl"),
    (P, "the phase is not a number", "die Phase ist keine Zahl"),
    (P, "The imaginary part was computed from the real part.", "Der Imaginärteil wurde aus dem Realteil berechnet."),
    // Writing a record.
    (P, "the NMReDATA record cannot be written: {}", "der NMReDATA-Datensatz lässt sich nicht schreiben: {}"),
    (P, "the structure has {} atoms and {} bonds; the format allows {} of each", "die Struktur hat {} Atome und {} Bindungen; das Format erlaubt je {}"),
    (P, "atom {} has no element symbol", "Atom {} hat kein Elementsymbol"),
    (P, "the coordinates of atom {} cannot be written", "die Koordinaten von Atom {} lassen sich nicht schreiben"),
    (P, "atom {} has {} bonds", "Atom {} hat {} Bindungen"),
    (P, "the structure has a bond without two atoms", "die Struktur hat eine Bindung ohne zwei Atome"),
    (P, "the label “{}” occurs twice in the assignment", "die Marke „{}“ kommt in der Zuordnung zweimal vor"),
    (P, "the {} contains a space or ends with a backslash", "{}: enthält ein Leerzeichen oder endet mit einem umgekehrten Schrägstrich"),
    (P, "the signal “{}” is assigned to an atom that does not exist", "das Signal „{}“ ist einem Atom zugeordnet, das es nicht gibt"),
    (P, "a set of exchangeable assignments has only one member", "eine Gruppe vertauschbarer Zuordnungen hat nur ein Mitglied"),
    (P, "“{}” is not a possible name of a tag", "„{}“ ist als Name einer Marke nicht möglich"),
    (P, "{} is not a usable number", "{} ist keine brauchbare Zahl"),
    (P, "the label “{}” is missing in the assignment", "die Marke „{}“ fehlt in der Zuordnung"),
    (P, "“{}” cannot be used as a label", "„{}“ ist als Marke nicht möglich"),
    (P, "an empty group of labels", "eine leere Gruppe von Marken"),
    (P, "a list of signals does not say which nuclei it belongs to", "eine Signalliste sagt nicht, zu welchen Kernen sie gehört"),
    (P, "the frequency of the detected nucleus is missing", "die Frequenz des beobachteten Kerns fehlt"),
    (P, "a 1D signal needs exactly one position", "ein 1D-Signal braucht genau eine Lage"),
    (P, "a 1D signal has no shift", "ein 1D-Signal hat keine Verschiebung"),
    (P, "“{}” is not a multiplicity", "„{}“ ist keine Multiplizität"),
    (P, "a cross-peak needs two positions", "ein Kreuzsignal braucht zwei Lagen"),
    (P, "“{}” is a shift and a label", "„{}“ ist zugleich Verschiebung und Marke"),
    (P, "a cross-peak has neither label nor shift", "ein Kreuzsignal hat weder Marke noch Verschiebung"),
    (P, "a cross-peak belongs to one pair of signals; others have to be marked as alternatives", "ein Kreuzsignal gehört zu einem Paar von Signalen; weitere müssen als Alternativen gekennzeichnet sein"),
    // What the kind of an experiment was concluded from.
    (P, "slice or projection of a two-dimensional measurement ({})", "Schnitt oder Projektion einer zweidimensionalen Messung ({})"),
    (P, "list of peaks, not a spectrum; {}", "Liste von Signalen, kein Spektrum; {}"),
    (P, "{}, with multiplicity editing", "{}, mit Unterscheidung der Multiplizität"),
    (P, "{}; this is the first of {} files", "{}; das ist die erste von {} Dateien"),
    (P, "no pulse sequence stated, taken as a simple {} spectrum because of the nucleus", "keine Pulsfolge angegeben, wegen des Kerns als einfaches {}-Spektrum angesehen"),
    (P, "{}: does not fit the nuclei {} and {} stated in the file", "{}: passt nicht zu den in der Datei genannten Kernen {} und {}"),
    (P, "pulse sequence {}: {}", "Pulsfolge {}: {}"),
    (P, "pulse sequence {}", "Pulsfolge {}"),
    (P, "no pulse sequence stated: {}", "keine Pulsfolge angegeben: {}"),
    (P, "no pulse sequence stated", "keine Pulsfolge angegeben"),
    (P, "DEPTQ, quaternary carbons included, signs as in an APT", "DEPTQ, mit quartären Kohlenstoffen, Vorzeichen wie im APT"),
    (P, "DEPT with an editing pulse of {}°", "DEPT mit einem Auswahlpuls von {}°"),
    (P, "DEPT, but the file does not say with which angle", "DEPT, aber die Datei nennt den Winkel nicht"),
    (P, "proton spectrum with water suppression", "Protonenspektrum mit Unterdrückung des Wassers"),
    (P, "selective TOCSY, shows one spin system only", "selektives TOCSY, zeigt nur ein Spinsystem"),
    (P, "NOE measurement, not a complete proton spectrum", "NOE-Messung, kein vollständiges Protonenspektrum"),
    (P, "selective ROESY, not a complete proton spectrum", "selektives ROESY, kein vollständiges Protonenspektrum"),
    (P, "selective COSY, not a complete proton spectrum", "selektives COSY, kein vollständiges Protonenspektrum"),
    (P, "homonuclear decoupling, multiplets are altered", "homonukleare Entkopplung, Multipletts sind verändert"),
    (P, "pure-shift spectrum, multiplets are collapsed", "Pure-Shift-Spektrum, Multipletts sind zusammengefallen"),
    (P, "INEPT, quaternary carbons are missing", "INEPT, quartäre Kohlenstoffe fehlen"),
    (P, "one-dimensional version of a correlation experiment", "eindimensionale Fassung eines Korrelationsexperiments"),
    (P, "relaxation measurement or filter, intensities are altered", "Relaxationsmessung oder -filter, Intensitäten sind verändert"),
    (P, "diffusion measurement, intensities are altered", "Diffusionsmessung, Intensitäten sind verändert"),
    (P, "diffusion measurement", "Diffusionsmessung"),
    (P, "calibration of the pulse length", "Eichung der Pulslänge"),
    (P, "solid-state measurement", "Festkörpermessung"),
    (P, "carbon spectrum without proton decoupling, the lines are split", "Kohlenstoffspektrum ohne Protonenentkopplung, die Linien sind aufgespalten"),
    (P, "selective excitation, not a complete spectrum", "selektive Anregung, kein vollständiges Spektrum"),
    (P, "the file does not name the nucleus", "die Datei nennt den Kern nicht"),
    (P, "sequence not known, taken as a simple {} spectrum because of the nucleus", "Pulsfolge unbekannt, wegen des Kerns als einfaches {}-Spektrum angesehen"),
    (P, "simple {} spectrum", "einfaches {}-Spektrum"),
    (P, "J-resolved spectrum, the indirect dimension shows couplings", "J-aufgelöstes Spektrum, die indirekte Dimension zeigt Kopplungen"),
    (P, "series of one-dimensional spectra", "Reihe eindimensionaler Spektren"),
    (P, "LR-HSQMBC, correlations over up to six bonds", "LR-HSQMBC, Korrelationen über bis zu sechs Bindungen"),
    (P, "HSQMBC, long-range correlations", "HSQMBC, weitreichende Korrelationen"),
    (P, "H2BC, correlations over two bonds only", "H2BC, nur Korrelationen über zwei Bindungen"),
    (P, "long-range version of an inverse correlation", "weitreichende Fassung einer inversen Korrelation"),
    (P, "inverse correlation by double INEPT", "inverse Korrelation über doppeltes INEPT"),
    (P, "inverse correlation by multiple quantum coherence", "inverse Korrelation über Mehrquantenkohärenz"),
    (P, "ADEQUATE, carbon-carbon correlations seen from protons", "ADEQUATE, Kohlenstoff-Kohlenstoff-Korrelationen, von Protonen aus gesehen"),
    (P, "carbon-detected correlation", "am Kohlenstoff beobachtete Korrelation"),
    (P, "optimised for small couplings, correlations over four and more bonds are likely", "auf kleine Kopplungen eingestellt, Korrelationen über vier und mehr Bindungen sind wahrscheinlich"),
    (P, "pure-shift spectrum recorded in pieces", "stückweise aufgenommenes Pure-Shift-Spektrum"),
    (P, "name not known, recognised by the comments in the pulse program", "Name unbekannt, an den Kommentaren im Pulsprogramm erkannt"),
    (P, "name not known, the pulse program describes a correlation by double INEPT", "Name unbekannt, das Pulsprogramm beschreibt eine Korrelation über doppeltes INEPT"),
    (P, "name not known, the pulse program describes long-range correlations", "Name unbekannt, das Pulsprogramm beschreibt weitreichende Korrelationen"),
    (P, "name not known, the pulse program describes a multiple quantum correlation", "Name unbekannt, das Pulsprogramm beschreibt eine Mehrquantenkorrelation"),
    (P, "name not known, the pulse program describes a homonuclear shift correlation", "Name unbekannt, das Pulsprogramm beschreibt eine homonukleare Verschiebungskorrelation"),
    (P, "sequence not known", "Pulsfolge unbekannt"),
    (P, "name or title of the file, which itself says {}", "Name oder Titel der Datei, die selbst {} nennt"),
    (P, "data type {}", "Datenart {}"),
    (P, "sum spectrum, {}", "Summenspektrum, {}"),
    (P, "base peak chromatogram, {}", "Basispeak-Chromatogramm, {}"),
    (P, "mzML file with {} spectra", "mzML-Datei mit {} Spektren"),
    (P, "mzML file", "mzML-Datei"),
    (P, "mzML, {}", "mzML, {}"),
];

/// The parts between the literal pieces of a pattern, or nothing if the sentence is another one.
fn parts<'a>(pattern: &str, sentence: &'a str) -> Option<Vec<&'a str>> {
    let mut pieces = pattern.split("{}");
    let mut rest = sentence.strip_prefix(pieces.next()?)?;
    let mut found = Vec::new();
    let mut pieces = pieces.peekable();
    while let Some(piece) = pieces.next() {
        let last = pieces.peek().is_none();
        let (part, after) = match (last, piece.is_empty()) {
            (true, _) => (rest.strip_suffix(piece)?, ""),
            (false, _) => rest.split_once(piece)?,
        };
        if part.is_empty() {
            return None;
        }
        found.push(part);
        rest = after;
    }
    rest.is_empty().then_some(found)
}

fn find(sentence: &str) -> Option<(Weight, String)> {
    if let Some((weight, _, german)) = WORDS.iter().find(|(_, en, _)| *en == sentence) {
        return Some((*weight, (*german).to_owned()));
    }
    WORDS.iter().filter(|(_, en, _)| en.contains("{}")).find_map(|(weight, en, german)| {
        let found = parts(en, sentence)?;
        let mut pieces = german.split("{}");
        let mut out = pieces.next().unwrap_or("").to_owned();
        for (part, piece) in found.iter().zip(pieces) {
            // A sentence within a sentence may have lost its full stop.
            let whole = || Some(find(&format!("{part}."))?.1.trim_end_matches('.').to_owned());
            let german = find(part).map(|(_, german)| german).or_else(whole);
            out.push_str(&german.unwrap_or_else(|| (*part).to_owned()));
            out.push_str(piece);
        }
        Some((*weight, out))
    })
}

/// A sentence of the readers in both languages. One without a translation stays English, which is better than nothing.
pub fn said(sentence: &str) -> Text {
    Text::new(sentence, find(sentence).map_or_else(|| sentence.to_owned(), |(_, german)| german))
}

/// A remark on a spectrum, with the weight it has.
pub fn remark(sentence: &str) -> Remark {
    let serious = find(sentence).is_some_and(|(weight, _)| weight == Weight::Serious);
    Remark { text: said(sentence), serious }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn german(sentence: &str) -> String {
        said(sentence).de
    }

    #[test]
    fn what_is_filled_in_comes_along() {
        assert_eq!(
            german("the file ends early: 80 bytes expected, 12 found"),
            "die Datei endet zu früh: 80 Bytes erwartet, 12 vorhanden"
        );
        // A sentence within a sentence, and one within that.
        assert_eq!(
            german("pulse sequence hsqcedetgpsisp2.3: inverse correlation by double INEPT, with multiplicity editing"),
            "Pulsfolge hsqcedetgpsisp2.3: inverse Korrelation über doppeltes INEPT, mit Unterscheidung der Multiplizität"
        );
        assert_eq!(
            german("The file is damaged (the file ends before its last spectrum); the sum covers what can be read."),
            "Die Datei ist beschädigt (die Datei endet vor ihrem letzten Spektrum); die Summe umfasst, was sich lesen lässt."
        );
        assert_eq!(german("something nobody has translated"), "something nobody has translated");
        assert!(remark("285 of 512 rows are in the file").serious);
        assert!(!remark("vertical axis: absorbance").serious);
    }

    #[test]
    fn every_entry_is_whole_and_found_by_itself() {
        for (i, (weight, en, german)) in WORDS.iter().enumerate() {
            assert_eq!(en.matches("{}").count(), german.matches("{}").count(), "{en}");
            assert!(WORDS.iter().skip(i + 1).all(|(_, other, _)| other != en), "{en} twice");
            assert!(
                !german.contains("Sie haben") && !german.contains(" Ihre "),
                "{german}: people are addressed with Du"
            );
            // A more general entry before it must not catch it. `7` stands for whatever is filled in.
            let filled = en.replace("{}", "7");
            assert_eq!(find(&filled), Some((*weight, german.replace("{}", "7"))), "{en}");
        }
    }

    /// Literals of the source without comments and tests, with `{}` for everything filled in.
    fn literals(source: &str) -> Vec<String> {
        let source = source.split("#[cfg(test)]").next().unwrap();
        let code: String =
            source.lines().filter(|l| !l.trim_start().starts_with("//")).fold(String::new(), |mut all, line| {
                all.push_str(line);
                all.push('\n');
                all
            });
        let mut found = Vec::new();
        let mut chars = code.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                // A quotation mark as a character is no string.
                '\'' => {
                    let ahead: String = chars.clone().take(3).collect();
                    if ahead.starts_with("\"'") {
                        chars.nth(1);
                    } else if ahead == "\\\"'" || ahead == "\\\\'" {
                        chars.nth(2);
                    }
                }
                '"' => {
                    let mut text = String::new();
                    while let Some(c) = chars.next().filter(|c| *c != '"') {
                        if c != '\\' {
                            text.push(c);
                            continue;
                        }
                        match chars.next() {
                            // The line goes on, without the indentation.
                            Some('\n') => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                            Some('n') => text.push('\n'),
                            Some(other) => text.push(other),
                            None => {}
                        }
                    }
                    let mut plain = String::new();
                    let mut depth = 0;
                    for c in text.chars() {
                        match c {
                            '{' => {
                                depth += 1;
                                if depth == 1 {
                                    plain.push_str("{}");
                                }
                            }
                            '}' => depth -= 1,
                            c if depth == 0 => plain.push(c),
                            _ => {}
                        }
                    }
                    found.push(plain);
                }
                _ => {}
            }
        }
        found
    }

    fn sources(folder: &Path, all: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, all);
            } else if path.extension().is_some_and(|e| e == "rs") {
                all.push(path);
            }
        }
    }

    /// Pieces of sentences that are put together from several literals, and literals that are no sentences.
    const NO_SENTENCES: &[&str] = &[
        // One and many, put together by the reader.
        "point is marked as missing and was",
        "points are marked as missing and were",
        "{} {} set to zero",
        // Looked for in pulse programs and parameters.
        "double inept transfer",
        "zero and double quantum coherence",
        "homonuclear shift correlation",
        // Heads of molfiles.
        "{}\n  AilsaDsk          {}\n\n",
        "{}{}  0  0{}  0  0  0  0  0999 V2000",
        // Put together: the whole sentences are in the list.
        "Not understood in {}: ",
        ", with multiplicity editing",
        ", {} changes from one to the next",
        "a series of {} one-dimensional spectra{}",
        ", on the scale of liquid ammonia",
        "the file states no valid reference for the indirect axis; it was calculated from the direct one{}",
        "the file contains no spectrum{}",
        "The file is damaged ({}): {}{} spectra can be read.",
        "base peak chromatogram",
        "NMReDATA record {}: {} assigned signals, lists of {} 1D and {} 2D spectra",
        "{} cannot be understood: “{}”",
        "there is no {}",
    ];

    #[test]
    fn everything_the_readers_say_is_translated() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut files = Vec::new();
        for name in ["spectro-io/src", "spectro-dsp/src"] {
            sources(&crates.join(name), &mut files);
        }
        let mut missing = Vec::new();
        let mut seen = 0;
        for path in files.iter().filter(|p| !p.ends_with("formats/vendor.rs")) {
            for literal in literals(&std::fs::read_to_string(path).unwrap()) {
                let is_word = |w: &&str| w.len() > 1 && w.chars().all(|c| c.is_ascii_lowercase());
                if literal.split_whitespace().filter(is_word).count() < 3 || NO_SENTENCES.contains(&literal.as_str()) {
                    continue;
                }
                seen += 1;
                if !WORDS.iter().any(|(_, en, _)| *en == literal) && find(&literal.replace("{}", "7")).is_none() {
                    missing.push(format!("{}: {literal}", path.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        assert!(seen > 200, "only {seen} sentences found: does the test still read the source?");
        assert!(missing.is_empty(), "without German:\n{}", missing.join("\n"));
    }
}
