# Decisions

What was decided, why, on what evidence, and what was rejected. An entry is replaced when the decision changes; history is
in git. Decisions that rest on something not yet tried say so.

## Architecture

**D-01 One command layer for people and AI.** Every action is a typed command that runs in a transaction and is appended
to a journal; the state is the folded journal. *Why:* common undo, a complete record, a live view, playback, crash recovery
and automated operation all follow from one mechanism instead of six. *Evidence:* property test over random sequences by
two actors (`crates/desk-core/tests/history.rs`); it found two real errors on its first day. *Rejected:* state snapshots with
a separate log (two truths that drift apart); inverse commands for undo (each command would need a second one that is
tested less).

**D-02 Shell: Electron, decided by experiment.** Tauri 2 and Electron were built with the same core and the same page and packaged
on all systems. Criteria in this order: the installed app can be operated and looked at by an agent on all three systems;
rendering is right and fluent everywhere; package, signature and update work; then size and start time. *Result:* the unchanged,
hardened Electron package can be operated with real input on all three systems. For Tauri on macOS that needs a special build
whose input consists of artificial events; dragging and sliders failed. Under Linux Tauri reported a graphics card that was not
there. Both can be updated without an Apple certificate with a signature of our own. *Price:* about 110 MB more.

**D-03 The core is a program of its own**, written in Rust, without a window, usable from the command line. *Why:* the
shell stays exchangeable, everything of substance is tested without a window, and the MCP bridge talks to the same core.

**D-04 Chemistry in a bundled Python process.** RDKit and shiftpred run in an isolated, relocatable Python that the app
brings along. *Why:* InChIKeys and predictions must be exactly those the field uses; a port would have to be proven equal
first. *Rejected for now:* a Rust cheminformatics library; PyInstaller one-file (slow start, virus scanners).

**D-05 Project file is SQLite.** Journal, source files, engine files and transcripts in one file. *Why:* atomic writes at
each step, readable for decades with common tools, one file to pass on. *Rejected:* a ZIP container (every save rewrites
everything, so crash safety needs a second mechanism); a folder (falls apart when mailed or synchronised).

**D-60 An old project opens by what it contains, not by what its commands were called.** The state follows from the changes of the steps; an
unknown command is kept as text and cannot be undone. Older formats are upgraded in the app's own copy, and the user's file gets a copy
beside it before it is replaced. A project of each format stays in the tests. *Why:* commands will change with every version, and a case
from years ago must open. *Rejected:* translating old commands (work with every change, and wrong the day one is forgotten); upgrading the
user's file when it is opened (looking at something must not change it).

**D-61 A damaged project is put together anew instead of being opened for reading up to the damage.** Each step has a checksum, and the app
reads the pages of the file itself where SQLite gives up. What was lost is said in the window and in the record; the damaged file stays
untouched. *Why:* steps after a damaged one are usually whole, and they contain the entities as they were. *Evidence:*
`crates/desk-core/tests/damaged_files.rs`: random faults never bring a step that says something else than before. *Rejected:* SQLite's own
`.recover`, which is part of its command line, not of the library, and knows nothing of steps and their checksums.

**D-62 Looking back replaces the state shown, not the project.** The core works out the entities after step n from the journal; the window
shows them in the same views, refuses every change in one place, and keeps the present aside while it goes on. What only the present
result can tell (number of structures, candidates, doubts) is left out and said to be. *Why:* the same views show the past as it looked,
and nothing has to be drawn twice. *Rejected:* a search for each step while playing (minutes for a long case); undoing step by step (it
would write into the record).

**D-63 The person's file is exchanged, not overwritten.** A complete copy is made in the app's own folder, written beside the file, and then
the two change places in one step (`renameat2`, `renamex_np`). Windows needs two: the old file aside, the new one in, neither over a name
that is in use. Only then the version that was there is looked at: if it is
not the one the app knew, it goes back and ours gets a name of its own. *Why:* looking first and replacing afterwards leaves a gap in which
a synchronisation loses its version without a word. The project is not held meanwhile, so nobody waits for a slow server. *Left over:*
sticks and most servers cannot exchange files. There the file is looked at directly before it is replaced; the gap is one call to the
system wide. *Rejected:* a lock file (synchronisations and other programs do not know it); writing into the existing file (half a file
after a crash); `ReplaceFile` of Windows (if another program comes in between, it puts the old file back over theirs, as a test in CI
showed).

**D-06 Some statements LSD cannot express are checked afterwards.** LSD has no way to say "this proton belongs to C-9 or
C-10", and its tolerance for long couplings (`ELIM`) applies to all correlations together. LSD receives the weaker
statement; the app removes candidates that violate the exact one and reports the number. *Evidence:* evaluation by hand:
the correlation 0.93/163.11 as a normal one gives no solution, left out it gives two, limited to four bonds it gives the one
right structure. *Rejected:* separate runs per alternative as the only way (multiplies runs; still used for open hydrogen
counts and hybridisations, which change the problem itself).

**D-39 What does not finish within two seconds is searched in parts, each with one more thing decided.** First which correlation is the
long one, then on which atom an ambiguous proton sits. The parts run side by side; each gets a share of the time, and what quick ones
leave goes to the slow ones, so a search says "time limit" only when the time is used up. *Evidence:* in a run with an AI a search
with one long coupling ended after 600 of 900 s, incomplete and called "rejected"; it is now complete after 8 s with 806 structures,
the same as from single exceptions called by hand. 60,000 random problems agree with an engine that tries everything. *Rejected:*
`ELIM` for longer (see `docs/dev/lsd-behaviour.md`); giving the whole half of the time as before.

**D-44 A contradiction LSD finds while reading is an answer, not a refusal.** Ten error numbers mean "nothing can satisfy this". If
two entries are enough for it, the app names them, after trying that they really are enough and that neither can be left out. *Why:*
"the input was rejected" sounds like a fault of the program and hides the best explanation there is.

**D-120 "Why nothing fits" also opens the atoms, two at a time.** A wrong number of hydrogens never comes alone, because the formula
fixes the sum, and sp2 atoms come in pairs. So every pair of decided atoms is opened, and the answer names what they would have to be.
Two atoms simply taken for each other come first. If the time was not enough for all pairs, the app says so. *Why:* with two counts
exchanged and every correlation true, the app blamed only correlations, and offered to hold them back. *Evidence:* 17 of 17 exchanges
in three known structures are named, first or second in the list; before, none. *Not covered:* three atoms wrong at once.

**D-45 LSD is told apart equal heteroatoms where an entry names one of them.** By a correlation that says nothing, see
`docs/dev/lsd-behaviour.md`. *Why:* without it, a rule such as "this oxygen carries the methyl group" could lose the right structure
without a message. *Evidence:* found by comparing LSD with a program that tries everything on two million random inputs; ten of
690,000 complete runs had missed something, and none of 350,000 afterwards. A reviewer found the same fault independently with known
structures. `tests/engines/known/complete.txt` holds 1,280 problems with several equal heteroatoms and their complete answers, worked out
with Surge and RDKit and without any code of ours; 90,000 more of the kind agree as well. They also showed that "a proton on one of these
equivalent atoms" was told to LSD as "on each of them" where the symmetry moves the other end of the correlation, too. *Rejected:* giving the atom the symbol of another element (few to choose from, and
fragments and lists by element would no longer fit); leaving the rule to the check afterwards (LSD would not even list the structure).

**D-46 The number of bonds of S, N and P is an entry that can stay open.** Nobody has to know in advance that a sulfur is that of a
sulfone: with 2, 4 or 6 bonds allowed the search goes through the readings for which the formula has the oxygens and nitrogens, as it
does with hydrogens and hybridisation. A number other than the usual one stands for a group (S(IV) with one double bond to O or N,
S(VI) with two, N(V) and P(V) with one), and structures without that group are removed. Nitro groups and N-oxides are written with five
bonds and without charges for the search and drawn with them. *Why:* the app took N with three bonds, S with two, and did not say so. A
nitro compound entered with perfect data gave two wrong structures and no objection. *Evidence:* for 25 compounds with N and O, opening
the question took 1.2 to 1.8 times the combinations and hardly more time. For 122,000 random problems with such
atoms LSD and a program that tries everything found the same structures. *Rejected:* to open it always (caffeine: 7 combinations become
19, with 24 as the limit); a list of functional groups to tick (it is the same question in more words, and the list is never complete);
charges for nitro groups in the engine (two atoms would have to change together).

**D-47 What nobody has said is called an assumption.** A proposal leaves the number open for up to two atoms of an element. Beyond that, and
for atoms entered by hand, the usual number is used, and the next question, the doubts, the list of assumptions and the conclusion say
so until a person answers "I know that" or lets the others be searched. Charges are never guessed in silence: the charge of an ion
stands behind its formula, and without an atom that carries it nothing is searched.

**D-48 One guard ends what a killed core leaves running.** The core starts its own program a second time as `guard` and tells it over a
pipe which programs it starts: engines, the chemistry service, Claude Code. When the pipe closes, whatever the reason, the guard ends
what is left, and itself. The next start of the core puts away the folders of killed searches. *Why:* LSD went on for hours at full
load and filled the disk with 17 MB per second. *Evidence:* `crates/desk-app/tests/orphans.rs` kills the real program during a search, on all
three systems. *Rejected:* `PR_SET_PDEATHSIG` on Linux and a job object on Windows, because macOS has neither and three ways would have
to be tested; a guard for each program, because it doubles the time of a run that needs ten milliseconds.

## Interface

**D-07 A fixed frame with a changing middle.** Atoms on the left, what remains on the right, spectra, cross table,
comparison or report in the middle, the next question on top. *Why:* four concepts were tested against seven places where
an expert got stuck while solving a real case by hand. The light table loses held-back peaks from sight. The cross table
shows a methyl group with five partners at a glance but hides unexpected signals and line shapes. Questions help newcomers
and patronise experts. A case record is for reading, not for working. Together they cover all seven. *Not yet tested with
people.*

**D-08 The search runs along.** After every change the remaining structures are counted again in the background. *Why:* LSD
needs about a second for cases like the example, and most runs in the evaluation by hand were small probes. The expert had to
invent names for 25 rounds and lost track of them. *Risk:* large problems; hence an own short limit, and an outdated number
is never shown as current.

**D-09 The kind of line tells certainty.** Solid, dashed, dotted, struck through, hollow, the same on peaks, cells, links and
bonds. *Why:* doubt has to survive black-and-white printing and colour blindness, and has to look alike everywhere.

**D-10 No percentages for confidence.** The app states deviations, counts and what was not tried. *Why:* relative figures
such as DP4 distribute 100 % among the candidates presented; if the right one is missing they fail unavoidably (Marcarino et
al., Nat. Prod. Rep. 2022). In the evaluation by hand a single wrong candidate got a posterior of 1.0000.

**D-11 Wheel changes intensity or contour level, dragging zooms.** *Why:* Mnova, TopSpin and NMRium agree; only CcpNmr zooms
with the wheel and gets its own preset. *Evidence:* comparison of the public manuals, `docs/dev/interaction.md`.

**D-12 Vendor-processed spectra come first.** The spectrum the spectroscopist saw is the one shown first; own processing is
named as such. *Why:* a frequent complaint is that the same data look different in another program.

**D-98 A multiplet gets a name without doubt, or none.** Every line a pattern predicts has to be there, inside the stretch and beside it,
and no other pattern may fit as well. Otherwise it is `m` with the reason and, where the lines are evenly spaced, their distance.
*Why:* a nonet read as a septet costs two neighbours, and nobody looks again at a name. *Evidence:* published couplings and both ends
of each coupling, `crates/spectro-dsp/tests/literature.rs`. *Price:* below about fifty times the noise many patterns with more than four
neighbours stay without a name.

**D-99 A straight line is taken off below a signal where the spectrum is not at zero.** Only where the curve goes on evenly beside the
stretch and the line makes up more than 5 % of the area; it is drawn, and the number of protons is marked with ≈. *Why:* on the foot of
the water the sum gave sucrose 4.4 protons for one. *Rejected:* asking each time; taking it off always, which costs signals with narrow
limits their feet.

## Engines

**D-13 LSD unmodified, as a separate program**, called through files. GPL code is neither linked nor translated; its source is
part of each release.

**D-14 Surge as second engine**, to prove that the interface carries more than one. It counts isomers of small formulas and
says that it ignores 2D correlations.

**D-34 An LSD input written by hand stands apart.** While it is in place, the search takes this text and nothing else, runs only on
demand and in a folder of its own, and its structures are not checked against the entries. Panel, record and list of doubts say
so, no conclusion can be drawn from it, and one press returns to the generated input. An AI can neither write nor run it.
*Why:* a mixture of text and entries would leave nobody able to say what a result rests on. *Rejected:* checking the structures
against the entries all the same (whoever edits the text usually wants to get past one of them).

**D-35 LSD never writes outside the folder of its run.** `COUF` names a file that LSD overwrites; tried out, it replaced an existing
file without a word. A project may come from somebody else, and the search starts by itself when it is opened. So a path in `COUF` is
refused, in a text by hand as well as in lines added to the generated input. Reading elsewhere (`DEFF`, `PATH`, `STOF`) is allowed
and said.

**D-36 A drawing editor of our own** (`ui/src/molecule/Editor.tsx`, about 700 lines, no new dependency). *Why:* in a fragment most
things may stay open (hydrogens, hybridisation, element, bond), and an atom can be a signal of the spectrum; no editor for whole
molecules knows that. It has to work with keys alone, in both languages, in light, dark and contrast themes. *Rejected* after trying it
in the browser: OpenChemLib JS 9.26.0 (BSD-3-Clause, no dependencies, 2.4 MB), whose editor is two unlabelled canvases without
keyboard focus, always white and only in English; it stays the first choice should stereo drawing be wanted. *Rejected* by size and
interface: Ketcher (Apache-2.0, over 100 MB unpacked), Kekule.js (MIT, 42 MB), JSME (BSD, compiled from Java, look not adjustable).
*Price:* no stereo bonds and no import of drawn files; places in the plane come from RDKit ("Tidy up").

**D-37 "Aromatic" is counted ring by ring: six electrons in a flat ring of five to seven atoms.** LSD knows no aromatic bonds, so the app
decides after the search. *Evidence:* the same answer as RDKit in 63,352 comparisons (all isomers of C7H8O, C5H5NO, C6H6S and C8H6O without
rings of three and four, eight patterns). Two kinds are left out because the difference is meant: RDKit also calls rings with a C=C
pointing outwards aromatic (2,3-dimethylidene-2,3-dihydrofuran) and finds benzene in bicyclo[2.2.2]octatrienes. *Price:* systems that
are aromatic only as a whole, such as azulene, are not found; draw them with "any bond".

**D-49 A fragment with bond orders is in a structure if one drawing of the structure contains it as a whole.** *Why:* where the double
bonds of a benzene ring stand is a matter of the drawing, so the answer must not depend on it; but taking each bond by itself for single
or double found cyclohexane in benzene, and forbidding a saturated ring removed toluene. *Evidence:* 5,310 answers of RDKit about 52
structures in every way to draw them and 59 fragments (`tests/engines/known/fragments.txt`), 290 of them different before. *Price:* "C-C-C"
is in propenylbenzene but not in benzene, and cyclooctatetraene contains the chain of alternating bonds although its bonds do not
alternate at will; both follow from the same rule.

**D-121 Whether a nitro group is written with charges is a matter of the drawing too.** A fragment holds no charges. Typed N⁺–O⁻, S⁺–O⁻
and P⁺–O⁻ become double bonds, as the search writes them (D-46); any other charge is refused, because leaving it out would change what
the fragment says. In a structure N=O of a nitrogen with five bonds counts as N–O as well, one for each nitrogen, because the app draws
it so. S=O and P=O do so only if the charges are on the atoms of the project: a forbidden C–S–O must not take the sulfoxides away. *Why:*
`C[N+](=O)[O-]`, the way the app itself writes it, was read as C–N(=O)–O. Required, it removed every nitro compound; forbidden, none.
*Evidence:* 3,498 answers of RDKit about 30 structures and 53 fragments, each with and without charges where that is possible
(`tests/engines/known/charged.txt`), 276 of them different before. *Price:* a forbidden N–O bond excludes nitro compounds.

**D-38 The skeletons that come with LSD are read where LSD is installed.** 481 terpene skeletons by Jean-Marc Nuzillard, offered by
name. *Why:* the files are part of LSD (GPL) and stay in its package; the app reads them like any other data and copies nothing into
its own source. The 42 building blocks beside them are ours.

**D-15 Long-range couplings are tried in steps, not asked for.** *Why:* every CASE program asks for the maximum number of long
couplings, which nobody knows. The app runs 0, 1 and 2 and shows whether the first candidate stays first. *Evidence:*
dichomitol: strict and with one long coupling the wrong structure is first, with two the right one (Elyashberg et al.,
Molecules 2023, 28, 3796).

**D-23 No ring size is forbidden by default.** Excluding three- and four-membered rings is common practice and cuts the
example from 45 to 15 structures. It is an assumption about chemistry, wrong for every epoxide and cyclopropane, and a default
would hide it. The app offers it when there are many solutions, with its effect, and keeps it as an entry like any other.

**D-24 Only the accurate tier of shiftpred, computed without PyTorch.** On 1,400 unassigned published peak lists it puts the right
structure first in 67.6 % of the cases, the fast tier in 31.6 %; on 1,348 assigned spectra 83.5 % against 79.2 %. Its network is
evaluated in NumPy (largest difference to PyTorch 7.6e-5 ppm over 78,520 carbons), so the runtime needs 37 MB (macOS, packed)
instead of several hundred.

**D-25 A proposal holds weak correlations back.** A cross-peak below 40 % of the strongest correlation of the same proton starts as
*held back*. *Why:* couplings over four bonds are usually weaker than those over two and three, and a wrong hard condition
excludes the right structure for good, while a held one only leaves more candidates. *Evidence:* on the example this holds back all
six correlations over four bonds and three of 33 ordinary ones. One data set; to be checked on the development sets. *Checked on
2026-12-28:* 40 % stays for CH3; sp2 CH now 30 %, other CH and CH2 25 % (`docs/dev/proposals.md`).

**D-97 The solvent: first the person, then the lines, then the file.** What a person or an AI enters for the sample counts for all spectra.
Otherwise a 13C spectrum decides by number and spacing of its lines, and only then what the file of the spectrum says. *Why:* parameter
files keep the solvent of an earlier measurement. In the published APT of anethole the file says D2O and the lines say CDCl3; the three lines
at 77 ppm became three carbons, and two real ones were dropped, even after the solvent had been entered. *Evidence:*
`crates/desk-app/tests/published.rs`. *Limits:* the septet or triplet of a solvent nobody named is looked for within 1.5 ppm of its usual
place; a 1H spectrum has no pattern to go by and follows its file.

**D-26 A person's own idea can be tested.** The expert draws or pastes a structure and learns whether it is among the candidates
and, if not, which entries exclude it. *Why:* missing from the first plan; it is the question experts ask first and the best
protection against an error of the app.

## AI

**D-16 The user's own Claude Code, unmodified, as a subprocess**, with only the app's tools. Sign-in stays in Claude Code; the
app never reads credentials, shows the command instead of offering a sign-in button, and does not close any way to sign in.
`--bare` is therefore not used (it cannot use a subscription). *Evidence:* Anthropic's legal page, read on 2026-12-28; isolation
tested with decoys (hooks, instructions, skills, foreign servers). *Open:* confirmation by Anthropic; agreement to the
commercial terms by the person responsible.

**D-17 No silent change of model.** Claude Code switches the model after a refusal by default; this is switched off, and the
model named in each answer is compared with the one chosen.

**D-18 The AI gets no names.** Titles, comments, paths and file names of the data are withheld unless the user allows it.
*Why:* they often name the compound (four parameter files of the example did), which would turn elucidation into recall, and
they are the easiest way to smuggle in instructions. Every other text of a data file (solvent, nucleus, name of a processing folder,
element in a drawing, message of a reader) passes only if it is one of a few known forms. *Evidence:* `crates/desk-app/tests/ai_words.rs`.

**D-19 The run is told by the app, not by the provider.** Journal and transcript in the project are the record; the session
kept by a provider is only a shortcut for continuing.

**D-27 Own small clients for the AI services instead of SDKs.** We need one streamed endpoint of each service, both share the
reading of the stream, and the conversation has to be kept byte for byte. *Why not Anthropic's Rust SDK:* it is two weeks old, had
five versions in its first week, each allowed to break things, and would still leave the second service to write. *Evidence:* all endings and broken
streams in `crates/desk-ai-check`; a real run on Ollama over both interfaces.

**D-28 The Model Context Protocol is written out, not taken from a library.** A server with tools needs five methods. Two
generations of the protocol have to be spoken on the same connection, and the bridge has to survive the app. *Evidence:* messages
checked against the official schemas; used by the real Claude Code. *Rejected:* `rmcp`, which would be small enough but releases
new versions weekly.

**D-29 Bridge over standard input and a local socket, no open port.** Every client can start a program, no port can be reached
from a web page, and a held tool call has no time limit. *Rejected for now:* HTTP on the loopback address (needs a token in
every client, 60 seconds until the first answer).

**D-30 Asynchronous code stays inside `desk-ai`.** Stopping has to close a connection at once, which needs it; the app calls plain
functions.

**D-40 Agreement to send is part of the project** and names recipient, address and each kind of data. Another service, another
address or a kind of data added in a later version is asked for again. *Why:* the data belong to the case, not to the app, and one
general “yes” says nothing. Nobody is asked for a model that runs on this computer, because nothing leaves it. That holds only for
Ollama, LM Studio and vLLM at a local address: Ollama passes models with “cloud” in their tag on to its maker
(<https://docs.ollama.com/cloud>), and any other local program may be a gateway.

**D-41 An AI is told, then it knows, then it may act.** The core refuses a command that rests on an outdated picture; news count
as known only when the model begins its next answer. *Why:* models call several tools at once, and the second call was decided
before the result of the first was read.

**D-42 A program from outside is asked about in each project, not once for all.** *Why:* the plan had one permission per program,
but the next project may be confidential, and the program sends what it reads to a service we do not know. Off by default.

**D-43 The reviewer does not see why an AI made an entry.** It sees who made it and what people wrote. *Why:* reasons lead along
the same path; what can be checked is in the data.

**D-86 A person is asked about a change, not about a command.** The question names the signal by its shifts, what it is now, what it
would be, and the reason of the AI, in the language of the window; the core works this out from the change it refused. *Why:*
"The user decided this. May I change it?" can only be answered by somebody who looks up what `l38` is.

**D-123 What a person decided about a correlation is a decision about the two atoms.** It holds against every other correlation between
them: a new one, one that is narrowed down to them, one that is turned towards them. What claims less than before needs no question.
An atom a person described is not doubled unasked, because all they said would then hold twice. *Why:* an AI that meant well took the
way round and undid what a person had set aside, without either of them noticing.

**D-124 What a person removed stays removed, wherever it would come from.** A new signal or atom has a new id, so it is recognised by its
place: signals of a spectrum within 2.5 points or the width of the line, cross-peaks and atoms within the distance the proposals use
themselves. A single one is refused and asked about. A search or proposal is carried out without these places and names them, because
refusing all of it would punish the AI for a hundred things nobody objected to. It ends when the person takes the removal back, puts
something there or lets the AI do so. A routine that replaces its own proposals removes nothing in this sense.

**D-125 Integrals are recognised by their stretch, atoms without a shift by their number.** Two integrals are the same if they share half of
the shorter one, so that other limits are no way around a removal. Atoms without a shift look all alike: whoever removes an oxygen has
said how many there are, and an AI has to ask before there are more. For other elements than carbon that holds with a shift as well,
because a shift made up for an oxygen would be a way around. Of carbon only those without a shift are counted: one with a signal of its
own is news. Another molecular formula ends the counting. *Price:* a person who removes the placeholder of a nitrogen is asked when an AI
finds its shift.

**D-126 The file says which way bands point.** The unit of the vertical axis (`YUNITS`) is a field of the data set, and one function
(`marks::direction`) answers for search, click, drawing and labels. Down for transmittance and reflectance, up for absorbance, extinction,
epsilon and Kubelka-Munk, always up for Raman and mass. Where the file leaves it open, UV/Vis points up, infrared is judged by its values as
before, and the app says what it assumed. *Why:* the distribution of the values decided alone, and in three of four curves of the NIST
WebBook it took the valleys for bands. Heights in such curves count from where least is absorbed, and in UV/Vis the noise is how far
a point lies off its neighbours: the bands are so broad that the usual measure took their shape for noise.

**D-127 One formula beside the data counts without a question.** Beside the measured data often lies a text file with the molecular
formula. If all files that hold nothing but a formula agree, the import takes it, as a step of the app that can be taken back by itself;
the field names the file, and writing another formula over it or removing it needs no more than that. An entered formula is never replaced.
A person is asked, once and with all possibilities, where files disagree with each other or with the entry, where somebody turned this formula
down before, and where the file may mean another sample: it lies beside what was opened and other data lie there too (numbered measurements
beside a numbered one are of the same sample, and so are folders called after methods, `NMR` beside `MS`), or several things were
opened and it speaks for only some of them: everything opened needs a formula within it, beside it or handed over with it. Also if it is the formula of
a common solvent in a file whose name promises nothing. And always where it comes from a structure (`.mol`, `.sdf`): the structure
would be the solution, so nothing of it is used but the formula, and an AI does not hear of it. The text
of a file is data: it counts only if a formula is all it holds, and nothing else of it is kept or shown. The name of the file an AI never
hears, because that may be the name of the compound. Whoever types a formula has answered for all files. *Why:* this replaces "a
formula in a file is offered, never taken" (29 December 2026 to 2 January 2027). Whoever puts the formula beside the spectra has said it;
asking again cost a click each time and, worse, led to two questions about the same thing, one of the app and one of the AI. The risk, a
wrong file nobody looks at, is met by naming the source at the field, in the record and in the report, and by asking where the file
may mean another sample. *Rejected:* taking it from a structure as well, because such a file is often a guess.

**D-128 Doing it in the app answers a question in words.** A question of the AI usually asks for a step only a person may take: the
molecular formula, a peak, a decision. Whoever takes that step in the app has answered, and the run goes on with what was done instead of
an answer in words. An agreement to a command is not given this way: there only a clear yes or no counts, because working on says nothing
about the command that waits. The AI's own steps never answer its question. *Why:* on Linux the AI asked for the formula and
pointed at the offer; the formula was taken and the run stood still, because only `ai.say` filled the answer.

**D-129 Never two questions at once, and what the data say is not asked.** Everything that waits for a person has one place and one turn;
the first keeps its place until it is answered (`docs/dev/questions.md` lists them all). No AI begins while the app asks which formula is right, and
if the dispute arises during a run, the question of the AI is held back in the core and not put at all once the person has answered: it was
mostly the same one. Solvent and kinds of experiments count as the data state them. Once a molecular formula is entered, an AI cannot change it, not
even with agreement: it says which signals speak against it and why, and a person changes it. That holds for one it entered itself as well,
because that may be what the person told it, and naming a formula once more does not make it the AI's own. *Why:* in 0.1.3 the offer of the app and the question of the AI stood there together, about the same formula. An
instruction alone would not do, because an AI may not follow it. *Rejected:* keeping the wish to change a formula as a question with yes and no;
everything rests on the formula, and a click on "yes" is given too easily for that.

**D-130 The AILSA skill is the source of the strategy.** What the AI is told about the chemistry comes from the skill (version 0.3.6), rule by rule
in `docs/dev/skill-comparison.md`: taken over, already there, enforced by the core, or left out with the reason. Where the two contradict each
other the page says both sides and what was decided; in all twelve cases the reading of the app stayed, in six of them with an addition
from the skill. `tools/skill.py` reports every week, and before a release, when the skill has moved on. On five development cases the new
instructions were as good as the old ones, with a bar set before (`docs/dev/strategy-comparison.md`): five of five right on both sides, a quarter of the hard
conditions, more structures left, more time. *Why:* the specification had called
it useful material only, and so an AI here worked without what had been learned there. *Rejected:* copying its text, which speaks to a team of agents that
write files; and making it part of the app, because then a change there would change results here without a look.

**D-131 What the core can see, the instructions do not ask for.** Three findings of the skill became checks: carbons without hydrogen that no used
correlation reaches, no aromatic ring although six or more carbons lie at 110 to 160 ppm and even the first candidate fits badly, and O–O bonds or
rings of three and four atoms in the structure spoken of. The second one rests on the fit because polyenes and quinones have such carbons and no
aromatic ring; a reviewer found three right structures accused of lacking one. They are cautions with a place to look at, no verdicts, and people see them as well. And an AI hears once, from 80 % of its
limit on, that the run will end: one that is cut off has declared nothing, however far it was.

**D-122 A conclusion says whether a second AI has checked it, and one that was refuted does not look like one that holds.** The gravest
verdict counts, whichever came last. The conclusion stays until a person withdraws it: an AI refutes, it does not decide.

**D-87 One count for the limit and the display, and a limit that can be reached.** Counted are tokens read anew or written. Where
no answer has a known price, a run stops after 1,000,000 tokens unless somebody says otherwise, because a limit in dollars
would never be reached. Free is only what runs in Ollama, LM Studio or vLLM on this computer. *Rejected:* treating every local
address as free; a gateway to a paid service has one too.

**D-84 An agreement belongs to a person at a computer, not to the project.** The project records who agreed to what; it counts only if
the app holds a note about it: a random mark, and a seal over the journal up to that step. *Why:* a project is passed on, and with
it whoever sent it could agree for whoever opens it. *Rejected:* a note with only the number of the project, because an entry can be
copied from one project into another. *Price:* people who work on two computers are asked on both. If somebody else goes on with a
project and gives it back, the earlier agreement still counts. Projects from before ask once more.

**D-85 Claude Code keeps no conversation of its own.** *Why:* its transcripts lay in plain text beside the project for weeks, and the
path of each picture, with the name of the account, went to the model. *Price:* a run that goes on after the app was closed gets the
story from our transcript, with long results cut, instead of every word. *Evidence:* the installed Claude Code 2.1.355 against a
stand-in of the service, `crates/desk-ai-check/tests/claude_code_itself.rs`.

## Known compounds

**D-31 Looking up known compounds is no part of elucidation, and the project says when somebody looked.** The search is not a
command, no AI can call it, attempts are refused and recorded, and nothing found is written into the project, because an AI
reads the project. *Why:* an elucidation is worth something only if it was not steered by a known answer; and whoever looked
first should be able to say so, not have to remember it. *Rejected:* forbidding the search while a project is open, which people would
get around in a browser, without a trace.

**D-32 The database is downloaded in the one version the app was tested with.** Address, size and checksum are compiled in. *Why:* what
is unpacked is known in advance, and no service is asked what is new. *Price:* a new version of the database needs a new version
of the app. *Rejected:* asking figshare for the newest file and its checksum, as AILSA does: whoever answers could then give both.

**D-33 Order of the results as in AILSA, but size is no excuse without a formula.** With a formula the results are those of
`ailsa dereplicate`, line by line. Without one, AILSA's allowance for coinciding signals puts the largest molecules first, so every
distinct shift counts. *Evidence:* four spectra derived from known compounds: with the allowance the example of the tour was answered
with a molecule of 83 carbon atoms, without it each of the four came first among 1.1 million (`docs/dev/lookup.md`).

## Report

**D-91 Every output shows the entries its conclusion was drawn from.** If somebody changes a correlation afterwards, the report still
shows the earlier entries and says at its head that there are later ones. The text for journals, the table of shifts, SDF, SMILES,
NMReDATA and the drawing hold the same entries; the window says so beside the text and when a file is saved. *Why:* a conclusion
states facts about its entries ("satisfies all 42 correlations used"); beside newer entries such sentences are false, and nobody who
has only the report can see that. *Rejected:* showing the newest entries with a warning; withdrawing a conclusion with every change,
which would take a person's judgement away; files with the newest entries, as in 0.1.0: a reviewer got a table with a correlation the
structure of the conclusion contradicts. *Price:* whoever wants the newest entries in a file has to conclude again or withdraw the
conclusion, and a CSV or SMILES file does not say itself that there are later entries. Pictures of spectra show the stage, not a
conclusion. *What does not count:* integrals and multiplets, peaks of the 1H spectrum and of other methods, names, notes, and a new
reference that moves no carbon. No structure follows from them, and the text for journals asks for integrals and names when the
conclusion is drawn already; they are always those of today. If a carbon has another shift, the earlier one stays, because the order of the
candidates rests on it. Numbers the app gives belong to its list of atoms, so with another list the earlier ones stay as well. Sentences
of the conclusion are not rewritten; the report says behind them which atoms were renamed.

**D-92 Every sentence of a report is checked against its project, and an unknown one is an error.** `tools/verify/check_report.py`
reads the project with its own code. *Why:* a reviewer found that the report named wrong protons, left out lines written by hand and
passed the choices of the app off as those of a person, while all tests were green. They had compared files, not sentences.
*Price:* a new sentence needs a rule in both languages.

## Data and rules

**D-20 Repository data are CC0 or CC-BY only.** Test files under the MIT licence may be downloaded by script with a fixed
commit and checksum, are marked as not redistributable and never enter the repository. Since 2026-12-29 the same holds for two sources
that offer their files for download without a free licence: studies in MetaboLights (terms of use of EMBL-EBI) and UV/Vis spectra of the
NIST Chemistry WebBook (all rights reserved). They fill gaps for which nothing free was found, and no automatic run loads them.

**D-21 NMRium components are not used**, although their package says MIT, because parts they depend on are CC-BY-NC-SA.

**D-22 The example is `S3041` from nmrXiv** (C14H18O2, CC-BY-4.0, doi:10.57992/nmrxiv.p232.s3041). *Why:* all 14 carbon lines
are resolved, the case needs judgement (a long-range coupling as strong as the normal ones, overlapping protons, weak peaks that
contradict each other), and it was solved by hand without knowledge of the answer, so every stage has a reference value.

## The project on GitHub

**D-50 The website is built by a script of our own** (`site/build.py`, one Markdown package). *Why:* installation, help and developer
documentation are the files people already read on GitHub and in the app; the script only gives them addresses, a frame and working links,
and stops if a link leads nowhere. *Rejected:* MkDocs, mdBook and Hugo: each wants the documents in its own folder or with its own headers,
and brings a theme that would have to be undone first. *Price:* about 300 lines to look after, no search.

**D-51 No scripts, fonts or counters from elsewhere on the website.** *Why:* what the app promises about privacy has to hold for its site.
A content policy in every page enforces it.

**D-80 Updates are signed with a key of our own and checked by code of our own.** A small signed file names version, size and SHA-512
of each package; the app knows the key in use and a reserve. *Why:* it works on all three systems without a certificate. Tried: the
usual way (Squirrel.Mac) refuses an app without a lasting signature, and electron-updater believes an unsigned description of
the package. *Evidence:* `e2e/flows/09-update.mjs` updates the untouched app in every run and offers it a changed package first.
*Rejected:* a self-signed certificate; Squirrel accepts it, but macOS asks for the login password after an update all the same.

**D-81 The network is a question.** The app asks once whether it may look for new versions and stays off the network until then.
*Why:* unpublished compounds are the normal case; whoever measures the traffic of the app should find none.

**D-82 What is tested is what people get.** The end-to-end tests install the package on a fresh machine and operate it as it is, with a
debugging port opened on the command line. There is no build for tests. *Price:* the fuses of Electron are closed, so nothing of
the shell itself can be reached from a test; what it does is read from its log and its effects.

**D-83 FFmpeg is the one library under the LGPL that is shipped.** Electron does not start without it. It is a file of its own,
unchanged and replaceable, its licence text is part of every package, and `desktop/chromium-licences.txt` names its source. The app
plays no sound and no film. *Rejected:* building Electron without it, which would mean maintaining a browser.

**D-93 What the readers say is translated by a table.** `spectro-io` and `spectro-dsp` know nothing about the app and speak English; the
project keeps their sentence. `desk-app/src/words.rs` holds the German for each, with what is filled in, and says which ones have to stand
at the spectrum itself. A test reads the source of both crates and fails if a sentence is missing. *Rejected:* `Text` in the readers
(they would depend on the core); both languages in the project file (old projects would stay English for good).

**D-94 The structure of an opened record is neither a result nor a condition.** It is shown beside the candidates with what the entries say
about it, and it is the one written back as long as nobody has concluded another one. Without a conclusion the first candidate is never
written into a record: a foreign structure with somebody's assignment is an error that no reader of the file could notice.

**D-95 "Two to three bonds" is no promise.** The usual reach of a correlation, chosen by a button, and no reach at all are the same: the
correlation is an ordinary one, and a search with long-range couplings may stretch it. The usual reach is therefore never written
down, and read as none in projects that have it. Any other reach is a statement: it holds in every search, and stability, doubts
and conclusion name it. *Why:* a reviewer pressed "2–3 bonds" at the misleading peak of the example; the stability test then left
that correlation out without a word and reported "the same" for a wrong structure. *Price:* nobody can state "certainly at most
three"; no one asked for it, and it could be added as a visible statement of its own.

**D-89 The doubts are about the structure somebody concluded on.** Without a conclusion they are about the first candidate. A conclusion
on another one is compared with its own shifts, its own path lengths and its own bonds, and that it is not the first is an
objection. *Why:* all entries were worked out for the first candidate and printed below the other structure.

**D-90 What was tried is counted from the record.** Switching a correlation counts, taking it back is said, and so is how often the
entries searched with changed, because the search that follows each change is how people try things out. *Why:* counting only the
searches started on purpose gave "0 searches" after dozens.

**D-96 A strong cross-peak without a carbon is kept.** When correlations are proposed from an HMBC, cross-peaks of a known proton at a
place without a carbon become signals of the spectrum if they would be used at once with a carbon there: 15 × noise or more, strong
beside the other correlations of the proton, no streak, side lobe or foot. The doubts name them by the carbon shift they agree on. No atom and no correlation is made of them. *Why:* a quaternary
carbon that is too weak, or was taken for an impurity, left no trace, and the search went on with a carbon about which nothing is known.

**D-100 A candidate is named by InChIKey and SMILES.** Written with a space between them, everywhere one is picked: conclusion, judgement,
comparison, export, tools of the AI. The InChIKey alone is taken as long as only one candidate has it; if several do, the app refuses
and lists the names. *Why:* the standard InChI merges some tautomers, 2-pyridone and 2-hydroxypyridine for one. They are two
structures with different shifts, and whoever picked the second one got a conclusion on the first. Conclusions and judgements have
always stored the SMILES as well, so older projects need no change.

**D-101 A conclusion rests on the search of the present entries.** Every kind of it: that several structures fit, or that none does,
is a statement about a search as well, so the core refuses it without one and writes down which one it is. Only that the data do not
suffice can be said without a search, and then the report says that there is none. No report, export or answer to an AI falls back on
whichever search was made last; without one of these entries there is no structure and no number. Not on the last one that has the candidate: searches with further
long-range couplings test a result and hold the same structures and more. Place, number, assignment and completeness come from that
search. Another one can be named (`run`), and has to be if only it has the candidate. A search that merely allowed more couplings does
not count as made with other entries. *Why:* after the test the report said "no. 1 of 35" and that entries had been changed.

## Review of the plan

A reviewer who knew only the assignment and the plan raised 8 severe and 15 further objections on 2026-12-28. Taken over:
completeness of checked results; proof of the LSD input with known structures; refusal of commands based on an outdated view and
protection of human decisions; working copy instead of a database in a synchronised folder; frozen protocol of the blind test;
budget of AI runs; testing one's own idea (D-26); "correlation" instead of "link" in the interface; "I don't know" as a full
answer; cross-peaks that fit no carbon are reported as a doubt; raw LSD text only from people, never from an AI. Not taken over:
splitting ambiguous protons into separate runs from the start (D-06 stays; it is done when a limit is reached). Already in place
when the review arrived: searches and their results outside undo, equivalent atoms, charges, sp atoms and protons on O and N.

## Changes to the feature list

- 2026-12-28: 13 entries added after the evaluation by hand and the comparison of programs (slices, real resolution, cross-peaks at
  known positions, familiar handling, what-if, live search, single reach, stability, counts, assumptions, rounds, units of
  counts, single candidate). Nothing removed.
- 2026-12-28, after the review of the plan: pass marks fixed for open-07, process-18 and solve-23, and solve-08 checked at the set of
  solutions instead of the input file, because LSD cannot express ambiguous protons. 14 entries added (own idea, incomplete
  after checking, proof of the input, unexplained cross-peaks, variants tried, human decisions protected, outdated view, narrow
  window, working copy, reference pictures, other spectra as hints, expert review, blind test, project on GitHub).
- 2026-12-29: the data for process-18 are named in `docs/dev/processing.md`: the example, anethole, galanthamine and ibuprofen, because these are
  public and their structures known. The wording, "the example and the four development sets", stays; with the example
  counted among them these are four sets and not five.
- 2027-01-02: three entries added for 0.1.4 (formula beside the data, one question at a time, seen at a glance). Nothing else changed.
