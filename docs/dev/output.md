# Output: pictures, report, tables

## Pictures

`crates/desk-render` draws spectra and structures without a window. It knows nothing about projects; the caller says what to
draw. `desk_app::picture` puts the picture together from the open project.

| Who | Way |
|---|---|
| AI | `desk_app::picture::render_spectrum(&app, &wish)` gives PNG (at most 2000 px) and what it shows in words |
| Interface | request `picture` with `{ wish, format: "png" \| "svg" }` |
| Report | `picture::draw`, as SVG |

What can be asked for is `PictureWish`: section, lowest contour, height, further traces below (a slice of the HMBC under the
1H spectrum), names (shifts, or shifts with ids so that they can be used in commands), atoms as lines, emphasis, size.

- **Kinds of line** as in the interface: solid = used, dashed = held back, dotted = may span more bonds, struck through =
  rejected, a cross = marked but not interpreted. The legend lists those that occur.
- **Contours** come from `spectro-dsp`, start at the same level and have the same ratio as on the screen. Positive ones are
  filled, negative ones are not, so that they can be told apart in print without colour.
- **Lines of the solvent are cut off** at the top if everything else would vanish beside them, unless a height is given.
- **Fonts** (Source Sans 3, Source Serif 4, OFL) are part of the crate; fonts of the computer are never used. In SVG, text
  stays text, so that it can be edited.
- **What does not fit is said**: names without room, contours left out because they run through the noise.

`AILSA_DESK_LOOK=<folder> cargo test -p desk-app --test pictures` writes the pictures of the example into a folder.

## Report

`desk_app::output::report` puts the report together: one structure, `Report`, for the view in the window and for the PDF. It
takes the conclusion that counts; without one it shows the first candidate and says that nobody has concluded anything. Every
claim, check and row carries the ids it rests on. The view leads from there to the peak in its spectrum (a small picture from
`picture`), to the correlation, and to the line the engine was given for it (`engine.record`).

**PDF.** The core makes one HTML document (`output/html.rs`, request `report.html`): style for paper with page numbers and
rules for page breaks, fonts and drawings inside, no script, no address, and a policy that forbids both. The window prints it
without script and network (`savePdf` in `ui/src/core/transport.ts`). There is no typesetter of our own: Chromium is on board
anyway, and typst would have needed exceptions for known vulnerabilities in what it depends on. Everything that comes from
people, files or an AI goes through one function; a test puts markup into every such place, and `check_output.py` looks at the
result with an HTML parser. To look at the pages without the window:

    node ui/dev/report-pdf.mjs report.html report.pdf

`e2e/flows/03-solve.mjs` goes the whole way in the installed app: solves the example, draws the conclusion, follows a statement
to its peak and saves the PDF through the dialog of the system. The PDF is kept with the pictures of the run.

**Every sentence has to be true.** Whoever judges a structure often has nothing but the report. So:

- It shows the entries its conclusion was drawn from. If they were changed later, the journal gives them back and the head says so.
  All other outputs do the same: `signals::gather` is the only way to a case, and `Case::later` is the sentence for whoever saves a
  file. `tests/one_state.rs` compares every output before and after a change; a new kind of output has to be entered there.
  Integrals, multiplets, names and references without effect on a carbon are those of today and are no change (`Concluded` in
  `output/signals.rs`, decision D-91). Whoever adds something an engine or a ranking gets adds it to `SETTLED`.
- `output/inputs.rs` says what went into the search and who decided it. What the app proposed (hydrogens, hybridisation, the choice
  of correlations, Bredt's rule) is told as a choice of the app; what a person or an AI entered, changed or confirmed has a line of
  its own with the reason and with what the app had proposed. Whoever adds something to `desk_core::problem_of::pose` adds it here.
- Which proton a correlation means is decided in one place, `ends.rs`. The sides of a COSY say nothing about the axes of its peak.
- Numbers of bonds are counted in the structure and the assignment that is drawn, in tables and doubts alike. Where a correlation
  fits several atoms, the shortest way counts. A structure often allows several assignments; what another one would shorten is said.
- Shifts are rounded by `desk_core::text::ppm` and nowhere else. Proton shifts are those of the atom list; only the text for journals
  and the lists of NMReDATA take them from the 1H spectrum.
- Sentences the app offers for a conclusion are kept in both languages (`Conclusion::both`). What somebody wrote stays as it is.

`tools/verify/check_report.py <folder>` takes the reports of `cargo test -p desk-app --test truth` apart. Each sentence has a rule in
`report_rules.py` that works it out again from the journal of the project; a sentence without a rule is an error, and so is a
decision the report does not name. A new sentence needs a new rule. CI runs it after the tests on Linux.

## Pictures of spectra from the window

`ui/src/spectrum/picture.ts` turns what the stage shows into a `PictureWish`: section, lowest contour or magnification, stacked traces and
the shape of the frame. The core draws it, in the colours for paper. Traces laid over each other are drawn one below the other.
`ui/dev/check-pictures.mjs` saves pictures by hand and compares them with the stage. While processing is tried out, or an earlier step is
looked at, no picture is offered: the file would show something else than the stage.

## Text for journals

`output/journal.rs`. The patterns come from author guidelines and published articles:

| Style | Source |
|---|---|
| ACS | author guidelines of J. Org. Chem. and Org. Lett. |
| RSC | Org. Biomol. Chem. 2025, doi:10.1039/d5ob01429h |
| Wiley | Eur. J. Org. Chem. 2021, doi:10.1002/ejoc.202100323 |
| J. Nat. Prod. | author guidelines; table as in doi:10.1021/acs.jnatprod.3c00051 |

- Which proton belongs to which integral is decided in one place, `signals::Stretch`; list, table and NMReDATA use it. A signal alone in
  its stretch has the shift of its multiplet if that was analysed, else the one of the atom list. The middle of a stretch is the shift
  of nothing. Several signals in one stretch are written with its limits, `m` and all their positions, and as `ovl` in the table. Two
  stretches with a signal in the gap between them are the lines of that signal.
- 1H with two digits, 13C with one; two where two signals would otherwise read the same.
- A multiplet that cannot be resolved is written with its limits, a signal below another one as `ovl`.
- The calculated mass is that of the ion, without the electron it lacks.
- Nothing predicted enters the text. What does not add up (sum of protons, integrals that are no whole number, missing
  multiplicities) is returned beside it as `notes`.
- Ionisation and analyser are not known to the app; the note says so.

## Tables and structures

CSV (RFC 4180, decimal point, several values in a field separated by semicolons), SDF (V2000, with a tag `ASSIGNMENT`), SMILES
(tab-separated; in the last column the atom maps are the numbers of the positions).

## NMReDATA

`output/nmredata.rs` and `output/original.rs` on top of `spectro_io::formats::nmredata`. A record that is opened gives atoms, correlations,
formula and solvent, all marked as imported. Its structure becomes a fragment that is switched off, and the window shows it as
"Structure from the file". Correlations over more than the usual number of bonds in it are held back.

Which structure is written: the one asked for, the one concluded, otherwise the one from the opened record as long as every atom of
the project is one of its atoms. If there is none of these, nothing is written (`no_conclusion`); the first candidate is an order and
no result, and the assignment would belong to another structure.

Written are structure, assignment, multiplets and the correlations in use. Correlations held back or rejected are left out, because the
format cannot say that they are doubtful; those held back only because they are long in the very structure that is written stay. If the
project began with a record, its lists are the starting point: labels are renamed, correlations removed since are taken out, new ones are
added, and lists of experiments the search does not use stay as they are. The structure
of the record is written as it stood in the file, with wedges, drawn hydrogens, SMILES and InChI, because the project knows only the
constitution. What the file cannot hold is the answer of `export`.

## A copy to pass on

`output/clean.rs`. The copy has no transcripts of AI runs, no titles, comments, user names and paths from the files of the
spectrometer, and no names of folders and files. Every spectrum of the copy is read again and compared number by number before
the file is written. What people wrote themselves stays (title of the project, notes, reasons), and so do the steps of an AI.
Files of JEOL, NMRPipe, nmrML, mzML and NMReDATA are not changed; the answer says so.

`tools/verify/check_output.py <folder>` reads all of it with RDKit and the standard modules of Python, compares InChIKeys,
assignment, sums and the positions of the marks in the SVG. The files come from
`AILSA_DESK_LOOK=<folder> cargo test -p desk-app --test output --test pictures --test truth`, which needs LSD and the chemistry
runtime. CI runs it as well.

A double bond that could be cis or trans is marked as unknown in SDF and NMReDATA. Without that mark other programs read the
geometry from the drawing, and nobody determined it.
