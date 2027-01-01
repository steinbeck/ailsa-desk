/** Every visible text. Larger areas have a file of their own; a key belongs to exactly one of them. */
import { define } from "./define";
import { aiTexts } from "./texts.ai";
import { accessTexts } from "./texts.ai-settings";
import { around } from "./texts.around";
import { conditionTexts } from "./texts.conditions";
import { doubtTexts } from "./texts.doubts";
import { insightTexts } from "./texts.insight";
import { lookup } from "./texts.lookup";
import { outsideTexts } from "./texts.outside";
import { recordTexts } from "./texts.record";
import { reportTexts } from "./texts.report";
import { spectraTexts } from "./texts.spectra";
import { stepTexts } from "./texts.steps";
import { tour } from "./texts.tour";
import { update } from "./texts.update";

const main = define({
  "sample.solvent": { en: "Solvent", de: "Lösungsmittel" },
  "sample.in": { en: "in {solvent}", de: "in {solvent}" },
  "sample.noSolvent": { en: "Solvent unknown", de: "Lösungsmittel unbekannt" },
  "sample.solventChange": { en: "{shown}, change the solvent", de: "{shown}, Lösungsmittel ändern" },
  "sample.solventHint": {
    en: "It decides which lines are struck out as solvent, and shifts are predicted for it. Lines already picked keep their role.",
    de: "Davon hängt ab, welche Linien als Lösungsmittel gestrichen werden, und die Vorhersage der Verschiebungen richtet sich danach. Schon ausgewählte Linien behalten ihre Rolle.",
  },
  "sample.solventInFiles": {
    en: "The files say “{text}”. Please choose what that means.",
    de: "In den Dateien steht „{text}“. Bitte wähle, was damit gemeint ist.",
  },
  "sample.acetone": { en: "Acetone-d6", de: "Aceton-d6" },
  "sample.pyridine": { en: "Pyridine-d5", de: "Pyridin-d5" },
  "sample.solventOther": { en: "Other", de: "Anderes" },
  "save.as": { en: "Save as…", de: "Sichern als…" },
  "save.unnamed": {
    en: "Not named yet. Every step is kept, even if the app ends.",
    de: "Noch ohne Namen. Jeder Schritt bleibt erhalten, auch wenn die App endet.",
  },
  "save.untitled": { en: "Untitled", de: "Ohne Titel" },
  "save.done": { en: "Saved", de: "Gesichert" },
  "save.pending": { en: "Saving…", de: "Wird gesichert…" },
  "save.failed": { en: "Not saved", de: "Nicht gesichert" },
  "save.damaged": { en: "Damaged file", de: "Beschädigte Datei" },
  "save.replace": { en: "Replace", de: "Ersetzen" },
  "save.replaceProtected": { en: "Replace all the same", de: "Trotzdem ersetzen" },
  "start.title": { en: "Which structure fits your spectra?", de: "Welche Struktur passt zu Deinen Spektren?" },
  "start.lead": {
    en: "Drop the folder from the spectrometer here. Nothing leaves this computer.",
    de: "Zieh den Ordner vom Spektrometer hierher. Nichts verlässt diesen Rechner.",
  },
  "start.openFolder": { en: "Open spectra…", de: "Spektren öffnen…" },
  "start.openDirectory": { en: "Open folder…", de: "Ordner öffnen…" },
  "start.openFiles": { en: "Open files…", de: "Dateien öffnen…" },
  "start.openProject": { en: "Open project…", de: "Projekt öffnen…" },
  "start.example": { en: "Try the example", de: "Beispiel ausprobieren" },
  "start.exampleText": {
    en: "A real natural product, C₁₄H₁₈O₂. The tour leads to its structure in about ten minutes.",
    de: "Ein echter Naturstoff, C₁₄H₁₈O₂. Die Tour führt in etwa zehn Minuten zur Struktur.",
  },
  "start.empty": { en: "Start without spectra", de: "Ohne Spektren beginnen" },

  "lost.title": { en: "The core of the app has ended", de: "Der Kern der App wurde beendet" },
  "lost.text": {
    en: "Everything up to the last step is saved. Restart the app to continue.",
    de: "Alles bis zum letzten Schritt ist gespeichert. Starte die App neu, um weiterzuarbeiten.",
  },
  "lost.restart": { en: "Restart", de: "Neu starten" },

  "sample.formula": { en: "Molecular formula", de: "Summenformel" },
  "sample.formulaHint": { en: "Formula, e.g. C14H18O2", de: "Formel, z. B. C14H18O2" },
  "sample.formulaIon": {
    en: "For a salt the ion alone, its charge at the end: C5H14NO+",
    de: "Bei einem Salz nur das Ion, die Ladung am Ende: C5H14NO+",
  },

  "offer.title": { en: "Formula in a file", de: "Summenformel in einer Datei" },
  "offer.file": { en: "in the file “{file}”", de: "in der Datei „{file}“" },
  "offer.structure": { en: "from the structure {file}", de: "aus der Struktur {file}" },
  "offer.beside": { en: "{file} beside the opened data", de: "{file} neben den geöffneten Daten" },
  "offer.more": { en: "and {n} more", de: "und {n} weitere" },
  "offer.take": { en: "Take it", de: "Übernehmen" },
  "offer.takeThis": { en: "Take {formula}", de: "{formula} übernehmen" },
  "offer.no": { en: "Not this one", de: "Nicht diese" },
  "offer.none": { en: "None of them", de: "Keine davon" },
  "offer.keep": { en: "Keep {formula}", de: "{formula} behalten" },
  "offer.several": {
    en: "The files state different formulas. Which one is right?",
    de: "Die Dateien nennen verschiedene Formeln. Welche stimmt?",
  },
  "offer.other": {
    en: "{formula} is entered, but a file says something else.",
    de: "Eingetragen ist {formula}, in einer Datei steht etwas anderes.",
  },
  "offer.from": { en: "from the file “{file}”", de: "aus der Datei „{file}“" },

  "atoms.title": { en: "Atoms", de: "Atome" },
  "atoms.add": { en: "Add atom", de: "Atom hinzufügen" },
  "atoms.none": {
    en: "Enter the molecular formula and pick the ¹³C peaks; the app then proposes an atom list.",
    de: "Gib die Summenformel ein und wähle die ¹³C-Signale aus; dann schlägt die App eine Atomliste vor.",
  },
  "atoms.noneFormula": {
    en: "Enter the molecular formula; the app then proposes an atom list.",
    de: "Gib die Summenformel ein; dann schlägt die App eine Atomliste vor.",
  },
  "atoms.nonePeaks": {
    en: "Pick the ¹³C peaks; the app then proposes an atom list.",
    de: "Wähle die ¹³C-Signale aus; dann schlägt die App eine Atomliste vor.",
  },
  "atoms.noneReady": {
    en: "Formula and ¹³C peaks are there. Have the atom list proposed, or add atoms yourself.",
    de: "Formel und ¹³C-Signale sind da. Lass die Atomliste vorschlagen, oder trag Atome selbst ein.",
  },
  "atoms.name": { en: "Name", de: "Name" },
  "atoms.shift": { en: "Shift in ppm", de: "Verschiebung in ppm" },
  "atoms.partners": { en: "Partners", de: "Partner" },
  "atoms.partnersText": {
    en: "{n} HMBC partners",
    de: "{n} HMBC-Partner",
    one: { en: "1 HMBC partner", de: "1 HMBC-Partner" },
  },
  "atoms.balanceFine": {
    en: "Atoms and hydrogens match the formula.",
    de: "Atome und Wasserstoffe passen zur Formel.",
  },
  "atoms.tooMany": {
    en: "a methyl group can have at most 4: at least {n} ⟨reaches further or is none|reach further or are none⟩",
    de: "eine Methylgruppe kann höchstens 4 haben: Mindestens {n} ⟨reicht weiter oder ist keiner|reichen weiter oder sind keine⟩",
  },
  "atoms.tooManyMark": {
    en: "! More HMBC partners than a methyl group can have (4): what is beyond that reaches further or is none.",
    de: "! Mehr HMBC-Partner, als eine Methylgruppe haben kann (4): Was darüber ist, reicht weiter oder ist keiner.",
  },
  "atoms.doubtful": { en: "{n} ⟨doubtful one|doubtful ones⟩ besides", de: "dazu {n} ⟨zweifelhafter|zweifelhafte⟩" },
  "atoms.doubtfulMark": {
    en: "After the +: doubtful partners, held back as noise or for less than a tenth of the strongest signal.",
    de: "Nach dem +: zweifelhafte Partner, zurückgehalten als Rauschen oder mit weniger als einem Zehntel des stärksten Signals.",
  },
  "atoms.isOpen": { en: "left open", de: "offen gelassen" },
  "atoms.missing": { en: "{what} missing", de: "{what} zu wenig" },
  "atoms.surplus": { en: "{what} too many", de: "{what} zu viel" },
  "atoms.dbe": {
    en: "{n} ⟨double bond equivalent|double bond equivalents⟩",
    de: "{n} ⟨Doppelbindungsäquivalent|Doppelbindungsäquivalente⟩",
  },
  "atoms.edit": { en: "Edit {label}", de: "{label} bearbeiten" },
  "atoms.hydrogens": { en: "Hydrogens", de: "Wasserstoffe" },
  "atoms.hybrid": { en: "Hybridisation", de: "Hybridisierung" },
  "atoms.notANumber": { en: "“{text}” is not a number.", de: "„{text}“ ist keine Zahl." },
  "atoms.equivalents": { en: "Equivalent atoms", de: "Gleichwertige Atome" },
  "atoms.equivalentsMany": {
    en: "{n} atoms with one signal; what you change here holds for all of them",
    de: "{n} Atome mit einem Signal; was Du hier änderst, gilt für alle",
  },
  "atoms.bonds": { en: "Bonds", de: "Bindungen" },
  "atoms.bondsAssumed": {
    en: "Assumed, because nobody has said so: {what}.",
    de: "Angenommen, weil es niemand gesagt hat: {what}.",
  },
  "atoms.bondsKnown": { en: "I know that", de: "Das weiß ich" },
  "atoms.hybridOfGroup": {
    en: "follows from the number of bonds",
    de: "folgt aus der Zahl der Bindungen",
  },
  "atoms.charge": { en: "Charge", de: "Ladung" },
  "atoms.dbeMade": {
    en: ": {doubles} from double bonds, {rings} from rings",
    de: ": {doubles} aus Doppelbindungen, {rings} aus Ringen",
  },
  "atoms.dbeBeyond": {
    en: "; {n} ⟨double bond|double bonds⟩ at {what} the formula does not count",
    de: "; {n} ⟨Doppelbindung|Doppelbindungen⟩ an {what} zählt die Formel nicht mit",
  },
  "atoms.tooManyDoubles": {
    en: "The hybridisations ask for {n} ⟨double bond|double bonds⟩; the formula allows {m} for double bonds and rings together.",
    de: "Die Hybridisierungen verlangen {n} ⟨Doppelbindung|Doppelbindungen⟩; die Formel lässt für Doppelbindungen und Ringe zusammen {m} zu.",
  },
  "atoms.oddDoubles": {
    en: "The number of sp² atoms is odd: one of them has no partner for its double bond.",
    de: "Die Zahl der sp²-Atome ist ungerade: Einem fehlt der Partner für die Doppelbindung.",
  },
  "bonds.outS": { en: "no sulfoxide, no sulfone", de: "kein Sulfoxid, kein Sulfon" },
  "bonds.outN": { en: "no nitro group, no N-oxide", de: "keine Nitrogruppe, kein N-Oxid" },
  "bonds.outP": { en: "no phosphate, no phosphine oxide", de: "kein Phosphat, kein Phosphanoxid" },
  "bonds.othersS": { en: "sulfoxide and sulfone", de: "Sulfoxid und Sulfon" },
  "bonds.othersN": { en: "nitro group and N-oxide", de: "Nitrogruppe und N-Oxid" },
  "bonds.othersP": { en: "phosphate and phosphine oxide", de: "Phosphat und Phosphanoxid" },
  "bonds.S2": { en: "thiol, thioether, thiophene", de: "Thiol, Thioether, Thiophen" },
  "bonds.S4": { en: "sulfoxide", de: "Sulfoxid" },
  "bonds.S6": { en: "sulfone, sulfonamide, sulfate", de: "Sulfon, Sulfonamid, Sulfat" },
  "bonds.N3": { en: "amine, amide, imine, pyridine", de: "Amin, Amid, Imin, Pyridin" },
  "bonds.N5": { en: "nitro group, N-oxide", de: "Nitrogruppe, N-Oxid" },
  "bonds.P3": { en: "phosphine, phosphite", de: "Phosphan, Phosphit" },
  "bonds.P5": { en: "phosphate, phosphonate, phosphine oxide", de: "Phosphat, Phosphonat, Phosphanoxid" },
  "atoms.severalHint": {
    en: "Choose more than one to leave the question open. Every combination that fits the formula is searched.",
    de: "Wähle mehrere aus, um die Frage offenzulassen. Durchsucht wird jede Kombination, die zur Formel passt.",
  },
  "atoms.remove": { en: "Remove atom", de: "Atom entfernen" },
  "atoms.why": { en: "Why", de: "Warum" },

  "remains.title": { en: "What remains", de: "Was übrig bleibt" },
  "remains.idle": { en: "Nothing to search yet", de: "Noch nichts zu suchen" },
  "remains.searching": { en: "Searching…", de: "Suche läuft…" },
  "remains.structures": {
    en: "{n} structures",
    de: "{n} Strukturen",
    one: { en: "1 structure", de: "1 Struktur" },
  },
  "remains.assignments": {
    en: "{n} assignments of the signals",
    de: "{n} Zuordnungen der Signale",
    one: { en: "1 assignment of the signals", de: "1 Zuordnung der Signale" },
  },
  "remains.none": { en: "No structure fits", de: "Keine Struktur passt" },
  "remains.noneText": {
    en: "At least one entry must be wrong, or a coupling reaches further than assumed.",
    de: "Mindestens ein Eintrag muss falsch sein, oder eine Kopplung reicht weiter als angenommen.",
  },
  "remains.time": {
    en: "At least {n} ⟨structure|structures⟩; time ran out after {s} s",
    de: "Mindestens {n} ⟨Struktur|Strukturen⟩; nach {s} s war die Zeit um",
  },
  "remains.timeNoneText": {
    en: "That does not mean that nothing fits. More correlations make the search faster; the time it may take is in the settings.",
    de: "Das heißt nicht, dass nichts passt. Mehr Korrelationen machen die Suche schneller; wie lange sie dauern darf, steht in den Einstellungen.",
  },
  "remains.timeNone": {
    en: "Nothing found yet; time ran out after {s} s",
    de: "Noch nichts gefunden; nach {s} s war die Zeit um",
  },
  "remains.limit": {
    en: "At least {n} ⟨structure|structures⟩; the limit of assignments was reached",
    de: "Mindestens {n} ⟨Struktur|Strukturen⟩; die Grenze der Zuordnungen war erreicht",
  },
  "remains.limitNone": {
    en: "Nothing found so far; the limit of assignments was reached",
    de: "Bisher nichts gefunden; die Grenze der Zuordnungen war erreicht",
  },
  "remains.incomplete": {
    en: "The search was cut short, so this says nothing about what else fits. More entries make it complete.",
    de: "Die Suche wurde vorzeitig beendet und sagt nichts darüber, was sonst noch passt. Mehr Einträge machen sie vollständig.",
  },
  "remains.combinations": {
    en: "{n} ⟨structure|structures⟩ so far; not every combination was searched",
    de: "Bisher {n} ⟨Struktur|Strukturen⟩; nicht jede Kombination durchsucht",
  },
  "remains.cannot": { en: "This cannot be searched", de: "Das lässt sich nicht durchsuchen" },
  "remains.refused": { en: "The entries contradict each other", de: "Die Einträge widersprechen sich" },
  "remains.refusedText": {
    en: "Hydrogens, hybridisation and fixed bonds leave no way to join these atoms. Often the number of sp² atoms is odd, or a bond is one too many.",
    de: "Wasserstoffe, Hybridisierung und feste Bindungen lassen keinen Weg, diese Atome zu verbinden. Oft ist die Zahl der sp²-Atome ungerade, oder eine Bindung ist zu viel.",
  },
  "remains.failed": { en: "The search failed", de: "Die Suche ist fehlgeschlagen" },
  "remains.notRun": { en: "The engine is missing", de: "Die Engine fehlt" },
  "remains.cancelled": {
    en: "Stopped; {n} ⟨structure|structures⟩ until then",
    de: "Angehalten; bis dahin {n} ⟨Struktur|Strukturen⟩",
  },
  "remains.single": {
    en: "One structure is no proof. Look at its deviations and at what was left out.",
    de: "Eine einzige Struktur ist kein Beweis. Sieh Dir die Abweichungen an und das, was weggelassen wurde.",
  },

  "candidates.mean": { en: "{mean} ppm mean deviation", de: "{mean} ppm mittlere Abweichung" },
  "candidates.largest": { en: "largest {largest} ppm at {at}", de: "größte {largest} ppm bei {at}" },
  "candidates.outside": {
    en: "{n} of {m} carbons outside the usual range",
    de: "{n} von {m} Kohlenstoffen außerhalb des üblichen Bereichs",
    one: {
      en: "1 of {m} carbons outside the usual range",
      de: "1 von {m} Kohlenstoffen außerhalb des üblichen Bereichs",
    },
  },
  "candidates.tied": {
    en: "Shifts do not separate it from the first",
    de: "Verschiebungen trennen es nicht vom ersten",
  },
  "candidates.ordered": {
    en: "Ordered by all ¹³C shifts together, not by the mean alone; distance in powers of ten, below 1 they do not decide",
    de: "Geordnet nach allen ¹³C-Verschiebungen zusammen, nicht nur nach dem Mittel; Abstand in Zehnerpotenzen, unter 1 entscheiden sie nicht",
  },
  "candidates.behind": { en: "all shifts together: {n} behind", de: "alle Verschiebungen zusammen: {n} dahinter" },
  "candidates.average": { en: "{mean} ppm on average", de: "{mean} ppm im Mittel" },
  "candidates.compare": { en: "Compare", de: "Vergleichen" },
  "candidates.name": { en: "Candidate {n}: {smiles}", de: "Kandidat {n}: {smiles}" },
  "candidates.more": { en: "{n} more", de: "{n} weitere" },
  "candidates.chooseTwo": {
    en: "Choose two or three candidates on the right to put them side by side.",
    de: "Wähle rechts zwei oder drei Kandidaten aus, um sie nebeneinanderzustellen.",
  },
  "compare.observed": { en: "Observed", de: "Gemessen" },
  "compare.predicted": { en: "Predicted, deviation", de: "Vorhersage, Abweichung" },
  "compare.differs": {
    en: "Rows in which the candidates differ most stand first.",
    de: "Zuoberst stehen die Zeilen, in denen sich die Kandidaten am meisten unterscheiden.",
  },

  "stage.spectra": { en: "Spectra", de: "Spektren" },
  "stage.links": { en: "Correlations", de: "Korrelationen" },
  "stage.compare": { en: "Compare", de: "Vergleich" },
  "stage.report": { en: "Report", de: "Bericht" },
  "stage.views": { en: "Views", de: "Ansichten" },

  "spectra.none": {
    en: "No spectra yet. Drop a folder, a ZIP archive or a file from the spectrometer on this window.",
    de: "Noch keine Spektren. Zieh einen Ordner, ein ZIP-Archiv oder eine Datei vom Spektrometer auf dieses Fenster.",
  },
  "spectra.edited": { en: "edited", de: "editiert" },
  "spectra.editedHow": {
    en: "Edited: solid lines are {solid}, broken lines are {broken}.",
    de: "Editiert: Durchgezogene Linien sind {solid}, gestrichelte {broken}.",
  },
  "spectra.editedUnsure": {
    en: "Edited: CH and CH₃ point one way, CH₂ the other. Which is which is not clear from the signals.",
    de: "Editiert: CH und CH₃ zeigen in die eine Richtung, CH₂ in die andere. Welche welche ist, geht aus den Signalen nicht hervor.",
  },
  "spectra.notEdited": { en: "not edited", de: "nicht editiert" },
  "spectra.notEditedWhy": {
    en: "The pulse sequence does not tell CH₂ from CH and CH₃ by the sign. Negative lines are side lobes, folded signals or a wrong phase.",
    de: "Die Pulsfolge unterscheidet CH₂ nicht am Vorzeichen von CH und CH₃. Negative Linien sind Nebenmaxima, eingefaltete Signale oder eine falsche Phase.",
  },
  "spectra.editedUnknown": { en: "editing unknown", de: "Editierung unbekannt" },
  "spectra.editedUnknownWhy": {
    en: "The file does not say whether the sign tells CH₂ from CH and CH₃.",
    de: "Die Datei sagt nicht, ob das Vorzeichen CH₂ von CH und CH₃ unterscheidet.",
  },
  "about.editing": { en: "Editing", de: "Editierung" },
  "spectra.computed": {
    en: "Drawn without the graphics card, which cannot show this spectrum: a little coarser.",
    de: "Ohne Grafikkarte gezeichnet, denn sie kann dieses Spektrum nicht zeigen: etwas gröber.",
  },
  "spectra.level": { en: "from {n} × noise", de: "ab {n} × Rauschen" },
  "spectra.levelName": { en: "Lowest contour", de: "Unterste Höhenlinie" },
  "spectra.gain": { en: "Intensity", de: "Intensität" },
  "spectra.all": { en: "Show all", de: "Alles zeigen" },
  "tools.title": { en: "Tools", de: "Werkzeuge" },
  "tools.zoom": { en: "Zoom", de: "Zoom" },
  "tools.peak": { en: "Peaks", de: "Signale" },
  "peak.snr": { en: "{n} × noise", de: "{n} × Rauschen" },

  "links.none": {
    en: "Correlations appear here once atoms and cross-peaks are there. Rows are carbons, columns are protons.",
    de: "Hier erscheinen die Korrelationen, sobald Atome und Kreuzsignale da sind. Zeilen sind Kohlenstoffe, Spalten Protonen.",
  },
  "links.used": { en: "used", de: "verwendet" },
  "links.held": { en: "held back", de: "zurückgehalten" },
  "links.rejected": { en: "rejected", de: "verworfen" },
  "links.further": { en: "may span up to {n} bonds", de: "darf bis zu {n} Bindungen reichen" },
  "links.either": { en: "one of several atoms", de: "eines von mehreren Atomen" },
  "links.use": { en: "Use", de: "Verwenden" },
  "links.hold": { en: "Hold back", de: "Zurückhalten" },
  "links.reject": { en: "Reject", de: "Verwerfen" },
  "links.reachFour": { en: "Allow four bonds", de: "Vier Bindungen zulassen" },
  "links.reachUsual": { en: "Usual reach", de: "Übliche Reichweite" },
  "links.add": { en: "Add HMBC correlation", de: "HMBC-Korrelation hinzufügen" },
  "links.as": { en: "Show correlations as", de: "Korrelationen zeigen als" },
  "links.asTable": { en: "Table", de: "Tabelle" },
  "links.asList": { en: "List", de: "Liste" },
  "links.kinds": { en: "Which correlations", de: "Welche Korrelationen" },
  "links.all": { en: "All", de: "Alle" },
  "links.listLabel": { en: "List of correlations", de: "Liste der Korrelationen" },
  "links.column.kind": { en: "From", de: "Aus" },
  "links.column.signal": { en: "Signal in ppm", de: "Signal in ppm" },
  "links.column.snr": { en: "S/N", de: "S/N" },
  "links.column.atoms": { en: "Atoms", de: "Atome" },
  "links.column.status": { en: "State", de: "Zustand" },
  "links.column.origin": { en: "Origin, reason", de: "Herkunft, Grund" },
  "links.upTo": { en: "up to {n} bonds", de: "bis {n} Bindungen" },
  "links.noPeak": { en: "without a signal", de: "ohne Signal" },
  "links.by.human": { en: "Person", de: "Mensch" },
  "links.by.ai": { en: "AI", de: "KI" },
  "links.by.app": { en: "App", de: "App" },
  "links.by.file": { en: "File", de: "Datei" },
  "links.chosen": { en: "Chosen correlations", de: "Gewählte Korrelationen" },
  "links.many": {
    en: "{n} correlations chosen",
    de: "{n} Korrelationen gewählt",
  },
  "links.because": { en: "Reason: {reason}", de: "Grund: {reason}" },
  "links.measured": { en: "Measured: {what}", de: "Gemessen: {what}" },
  "links.why": { en: "Reason (optional)", de: "Grund (freiwillig)" },
  "links.onlyWhy": { en: "Only the reason", de: "Nur den Grund" },
  "links.do.used": { en: "Use this correlation", de: "Diese Korrelation verwenden" },
  "links.do.held": { en: "Hold it back", de: "Sie zurückhalten" },
  "links.do.rejected": { en: "Reject it", de: "Sie verwerfen" },
  "links.judge": { en: "With a reason…", de: "Mit einem Grund…" },
  "links.tableLabel": {
    en: "Correlations between carbons and protons",
    de: "Korrelationen zwischen Kohlenstoffen und Protonen",
  },

  "guide.title": { en: "Next question", de: "Nächste Frage" },
  "guide.aside": { en: "Not now", de: "Jetzt nicht" },
  "guide.enter": { en: "Enter it", de: "Eingeben" },
  "guide.look": { en: "Look at them", de: "Ansehen" },
  "guide.spectra": { en: "Which spectra belong to the substance?", de: "Welche Spektren gehören zur Substanz?" },
  "guide.formula": { en: "What is the molecular formula?", de: "Wie lautet die Summenformel?" },
  "guide.formulaWhy": {
    en: "Everything is counted against it, and only structures with this formula are searched.",
    de: "An ihr wird alles nachgezählt, und gesucht werden nur Strukturen mit dieser Formel.",
  },
  "guide.offer": { en: "Is {formula} the molecular formula?", de: "Ist {formula} die Summenformel?" },
  "guide.offerWhy": { en: "It stands {file}.", de: "Sie steht {file}." },
  "guide.offerDrawn": { en: "Worked out {file}.", de: "Berechnet {file}." },
  "guide.offers": { en: "Which molecular formula is right?", de: "Welche Summenformel stimmt?" },
  "guide.offersWhy": { en: "The files state different ones.", de: "Die Dateien nennen verschiedene." },
  "guide.offerOther": {
    en: "A file states another formula: {formula}. Which one is right?",
    de: "Eine Datei nennt eine andere Summenformel: {formula}. Welche stimmt?",
  },
  "guide.another": { en: "Enter another", de: "Andere eingeben" },
  "guide.pick": {
    en: "Which lines of the {spectrum} spectrum are signals?",
    de: "Welche Linien im {spectrum}-Spektrum sind Signale?",
  },
  "guide.pickDo": { en: "Pick above 8 × noise", de: "Ab 8 × Rauschen auswählen" },
  "guide.surplus": {
    en: "{n} ⟨signal|signals⟩ for {m} ⟨carbon|carbons⟩. Which do not belong to the substance?",
    de: "{n} ⟨Signal|Signale⟩ für {m} ⟨Kohlenstoff|Kohlenstoffe⟩. Welche gehören nicht zur Substanz?",
  },
  "guide.surplusWhy": {
    en: "Weak lines may be impurity, but carbons without hydrogen are weak as well. The weakest: {list} ppm.",
    de: "Schwache Linien können Verunreinigung sein, aber auch Kohlenstoffe ohne Wasserstoff sind schwach. Die schwächsten: {list} ppm.",
  },
  "guide.surplusMany": {
    en: "Look for the solvent first: several lines at even distances. Weak lines may well be carbons without hydrogen.",
    de: "Meist ist es das Lösungsmittel: Linien in gleichen Abständen. Schwache Linien können auch C ohne H sein.",
  },
  "guide.surplusList": { en: "Open the list of signals", de: "Signalliste öffnen" },
  "guide.missing": {
    en: "The atoms have {what} fewer than the formula.",
    de: "Die Atome haben {what} weniger als die Summenformel.",
  },
  "guide.tooMany": {
    en: "The atoms have {what} more than the formula.",
    de: "Die Atome haben {what} mehr als die Summenformel.",
  },
  "guide.balanceWhy": {
    en: "Until both agree there is nothing to search. Which number of hydrogens is wrong, or which signal belongs to something else?",
    de: "Solange beides nicht übereinstimmt, gibt es nichts zu suchen. Welche Wasserstoffzahl ist falsch, oder welches Signal gehört zu etwas anderem?",
  },
  "guide.heteroWhy": {
    en: "Hydrogens on oxygen or nitrogen do not show in the carbon spectra. Or does a carbon carry more than entered?",
    de: "Wasserstoff an O oder N zeigen die Kohlenstoffspektren nicht. Oder trägt ein Kohlenstoff mehr als eingetragen?",
  },
  "guide.heteroDo": { en: "{list} may carry H", de: "{list}: H möglich" },
  "guide.charge": { en: "Which atom carries the charge {charge}?", de: "Welches Atom trägt die Ladung {charge}?" },
  "guide.chargeWhy": {
    en: "In cations it is mostly a nitrogen with four bonds, in anions an oxygen with one.",
    de: "In Kationen ist es meist ein Stickstoff mit vier Bindungen, in Anionen ein Sauerstoff mit einer.",
  },
  "guide.bonds": {
    en: "{list}: taken with {n} bonds, {what}. Is that so?",
    de: "{list}: mit {n} Bindungen angenommen, {what}. Stimmt das?",
  },
  "guide.bondsWhy": {
    en: "The formula would allow it, and the NMR spectra do not show it.",
    de: "Die Formel ließe es zu, und die NMR-Spektren zeigen es nicht.",
  },
  "guide.bondsDo": { en: "Search {what} as well", de: "Auch {what} suchen" },
  "guide.bondsKnown": { en: "Yes, I know that", de: "Ja, das weiß ich" },
  "guide.bondsReason": { en: "the formula leaves it open", de: "die Formel lässt es offen" },
  "guide.left": { en: "{n} ⟨structure is|structures are⟩ left.", de: "Übrig: {n} ⟨Struktur|Strukturen⟩." },
  "guide.leftOne": {
    en: "One structure is no proof. See what speaks against it before you write down what you claim.",
    de: "Eine einzige ist kein Beweis. Sieh Dir an, was dagegen spricht, bevor Du festhältst, was Du behauptest.",
  },
  "guide.leftSome": {
    en: "The predicted shifts show where they differ. Then see what speaks against the best one.",
    de: "Die vorhergesagten Verschiebungen zeigen, worin sie sich unterscheiden. Sieh dann, was gegen die beste spricht.",
  },
  "guide.nothing": { en: "No structure fits all entries.", de: "Keine Struktur passt zu allen Einträgen." },
  "guide.nothingWhy": {
    en: "At least one of them is wrong, or a coupling reaches further than assumed. The app looks for the suspects.",
    de: "Mindestens einer davon ist falsch, oder eine Kopplung reicht weiter als angenommen. Die App sucht die Verdächtigen.",
  },
  "guide.toWhy": { en: "See why", de: "Nachsehen, warum" },
  "guide.toDoubts": { en: "See the doubts", de: "Zweifel ansehen" },
  "guide.toCompare": { en: "Compare them", de: "Vergleichen" },
  "guide.toAtoms": { en: "Go to the atoms", de: "Zu den Atomen" },
  "guide.surplusDo": { en: "{list} is impurity", de: "{list} ist Verunreinigung" },
  "guide.atoms": {
    en: "{n} ⟨signal|signals⟩ for {m} ⟨carbon|carbons⟩. What kind of carbon is each?",
    de: "{n} ⟨Signal|Signale⟩ für {m} ⟨Kohlenstoff|Kohlenstoffe⟩. Was für ein Kohlenstoff ist jeder?",
  },
  "guide.atomsWhy": {
    en: "DEPT, HSQC and the integrals tell. What they leave open stays open.",
    de: "Das sagen DEPT, HSQC und die Integrale. Was sie offenlassen, bleibt offen.",
  },
  "guide.atomsDo": { en: "Propose atoms", de: "Atome vorschlagen" },
  "guide.cosy": { en: "Which protons are neighbours?", de: "Welche Protonen sind Nachbarn?" },
  "guide.cosyWhy": {
    en: "Weak cross-peaks are held back, because they may span four bonds.",
    de: "Schwache Kreuzsignale werden zurückgehalten, denn sie können über vier Bindungen gehen.",
  },
  "guide.hmbc": {
    en: "Which carbons lie two or three bonds from which protons?",
    de: "Welche Kohlenstoffe liegen zwei oder drei Bindungen von welchen Protonen?",
  },
  "guide.hmbcWhy": {
    en: "Weak ones are held back, satellites are struck out. You can change each of them.",
    de: "Schwache werden zurückgehalten, Satelliten gestrichen. Du kannst jede einzelne ändern.",
  },
  "guide.linksDo": { en: "Propose correlations from {spectrum}", de: "Korrelationen aus {spectrum} vorschlagen" },
  "guide.carbonyl": { en: "Is {shift} ppm a C=O?", de: "Ist {shift} ppm ein C=O?" },
  "guide.carbonylWhy": {
    en: "The search does not know shifts. Said once, this often removes most of the candidates.",
    de: "Die Suche kennt keine Verschiebungen. Einmal gesagt, fallen dadurch oft die meisten Kandidaten weg.",
  },
  "guide.carbonylDo": { en: "Yes, bond it to {label}", de: "Ja, mit {label} verbinden" },
  "guide.carbonylReason": { en: "{shift} ppm is typical of C=O", de: "{shift} ppm ist typisch für C=O" },

  undo: { en: "Undo", de: "Rückgängig" },
  redo: { en: "Redo", de: "Wiederholen" },
  undoWhat: { en: "Undo: {what}", de: "Rückgängig: {what}" },
  redoWhat: { en: "Redo: {what}", de: "Wiederholen: {what}" },
  close: { en: "Close", de: "Schließen" },
  apply: { en: "Apply", de: "Übernehmen" },
});

export const texts = {
  ...main,
  ...accessTexts,
  ...outsideTexts,
  ...doubtTexts,
  ...insightTexts,
  ...aiTexts,
  ...spectraTexts,
  ...around,
  ...reportTexts,
  ...lookup,
  ...recordTexts,
  ...stepTexts,
  ...tour,
  ...update,
  ...conditionTexts,
};
