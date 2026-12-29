# Processing and measuring spectra

How `crates/spectro-dsp` turns raw signals into spectra and what it measures in them, how each part was checked, and what it cannot
do. Limits for the comparisons are in [tolerances.md](tolerances.md); they were fixed before this code existed.

## From signal to spectrum

Order of the steps: weighting of the direct dimension, zero filling, transform, removal of the receiver delay, phase; then for each
column the same in the indirect dimension; then baselines (columns before rows).

- **Windows** have the meaning of `LB`, `GB` and `SSB` in Bruker software. Behind a digital filter the signal starts `GRPDLY` points
  late; the window starts there and is mirrored before it. (For a sine bell this start fits the vendor's spectra, a start at the first
  stored point does not: residual 0.002 against 0.040 for one HMBC.) `GM` with a positive `LB` leaves the exponential alone; a data set
  of 1994 that names such settings was in fact processed that way.
- **Receiver delay:** the spectrum is turned by `-360° · GRPDLY · position`, position 0 at the high-ppm edge. This is what TopSpin does,
  including the fraction of a point, so `PHC0` and `PHC1` can be used as they are. The points before the start stay in the signal; they
  are the other half of the filter response.
- **First point:** halved, except behind a digital filter and where the first point was taken half a step late (`PHC1` near ±180).
- **Phase:** `phase0 + phase1 · (position - pivot)`, sign as in Bruker software.
- **Linear prediction** (indirect dimension only, on request: `DimRecipe::predict`) after Burg, with a third as many coefficients as points, at most 32. The vendors'
  standard settings use it for nearly every 2D spectrum; without it, own spectra look coarser than those people know.

### Encodings of the indirect dimension

`r1`, `r2` are two consecutive rows after the transform of the direct dimension.

| Encoding | Bruker `FnMODE` | Cosine part | Sine part | Direction |
|---|---|---|---|---|
| QF | 1 | row, complex | – | mirrored: negative frequencies at high ppm |
| QSEQ | 2 | row, signs `+ + - -` | – | real transform, frequency 0 at the high-ppm edge |
| TPPI | 3 | row | – | real transform, frequency 0 at the high-ppm edge |
| States | 4 | `r1` | `r2` | positive frequencies at high ppm |
| States-TPPI | 5 | `±r1` | `±r2` | as States; sign changes with each pair |
| Echo/antiecho | 6 | `i (r1 + r2)` | `r2 - r1` | as States |

The sequential points of old instruments (`AQ_mod qseq`) in the direct dimension are treated like QSEQ. Data of a single detector
(`AQ_mod qf`) are refused: they do not say on which side of the carrier a line lies.

## Checks

**Step by step** against nmrglue 0.12 and NumPy (`tests/judge/steps.py`): raw values, zero filling, transform, exponential, Gauss, sine and
squared sine windows, first point, phase, delay, and the complete 2D chain for QF, TPPI, States-TPPI, echo/antiecho and sequential
acquisition. Largest relative deviation 6e-14.

**Against the spectrum of the vendor** in the same data set (`tests/judge/vendor.py`, vendor's settings; `tests/vendor.rs` with automatic phase
and baseline). The residual is the norm of the difference relative to the norm of the vendor's spectrum after a common factor. "Position"
is the largest deviation of the ten (2D) or twenty (1D) strongest lines, in *measured* points, F1 then F2.

| Laboratory, instrument | Experiment | Encoding | Residual | Position |
|---|---|---|---|---|
| Tucumán, 300 MHz | 1H; 13C; DEPT-135 | – | 0.002; 0.000; 0.000 | 0.00 |
| | HSQC | echo/antiecho | 0.009 | 0.00 0.00 |
| | HMBC | QF | 0.10 | 0.07 0.04 |
| | COSY (symmetrised by the vendor) | QF | 0.61 | 0.81 0.41 |
| Tucumán, 400 MHz | 1H; 13C | – | 0.000; 0.000 | 0.00 |
| | edited HSQC | echo/antiecho | 0.05 | 0.01 0.01 |
| | HMBC; COSY | QF | 0.12; 0.04 | 0.11 0.26 |
| | NOESY | TPPI | 0.015 | 0.00 0.00 |
| Leipzig, DRX | 1H; 13C | – | 0.05; 0.001 | 0.14; 0.00 |
| | NOESY | States-TPPI | 0.05 | 0.01 0.06 |
| | HSQC; HMQC (15N) | echo/antiecho | 0.15; 0.05 | 0.01 0.11 |
| Duisburg-Essen, 500 MHz | 13C; DEPT-135; DEPT-90 | – | 0.002 | 0.00 |
| | HMQC; HMBC | QF | 0.006; 0.002 | 0.00 0.01 |
| | COSY (100 coefficients in the vendor's prediction) | QF | 0.30 | 0.41 0.10 |
| Bonn, AMX 500 (1994) | 1H; 13C | sequential | 0.10; 0.001 | 0.07; 0.00 |
| | HMQC | TPPI, sequential | 0.35 | 0.32 0.09 |
| | HMBC | QF, sequential | 0.78 | 0.66 0.10 |
| Kiel, 400 MHz | COSY (baselines subtracted by the vendor) | QF | 0.28 | 0.00 0.02 |

**Data of other vendors** (usual settings and automatic phases; positions within one measured point in each dimension):

| Data | Encoding | Compared with | Result |
|---|---|---|---|
| Varian INOVA, 1H-15N HSQC of ubiquitin | echo/antiecho | NMRPipe spectrum of the laboratory | 12 of 12 strongest cross-peaks; correlation of the matrices 0.996 |
| JEOL 400 MHz, COSY of limonene; COSY of quercetin | QF | MestReNova | 12 of 12; 12 of 12 |
| Varian, NOESY of a peptide | States | its own diagonal | 15 of 15 strongest peaks on it, none at the mirrored place |
| JEOL, NOESY | States | its own diagonal | 11 of 15 on it, none at the mirrored place |

For the ubiquitin spectrum the carriers differ by 0.03 ppm (1H), because the laboratory entered its own; the comparison allows for that.

Where the vendor's software did nothing but transform, residuals are zero within the rounding of its integers. Larger ones have a named
cause: baselines (`abs`, `abs1`), symmetrisation, another prediction, another table value for the delay (DRX). For the AMX data the window
settings that belong to the spectra are not certain; two DEPT spectra (residual 0.8 and 1.0) and the 13C spectrum of
`bruker-spirocyclobutane` (0.99) do not match the parameters stored beside them and prove nothing.

**Automatic phase.** Deviation from the vendor's phase at the strongest five lines, with the usual settings of the app, for 33 phase-sensitive
spectra whose stored phase belongs to the spectrum: within 5° at all five lines for 24. `tests/limits.rs` measures it in every CI run
and names the others one by one, with the reason; a new miss is an error there, and so is an entry that is no longer needed.

| Spectrum | Largest deviation | Remark |
|---|---|---|
| HSQC of anethole | 42° | a real error: the methyl group is dispersive in the indirect dimension |
| COSY with double quantum filter, galanthamine | 53° | antiphase lines have no common phase; the result is called doubtful |
| NOESY of galanthamine | 16° | 4° at the strongest lines |
| HSQC, HMQC Leipzig | 15°; 9° | five and three lines in all; phased by hand with `PHC1` 0 |
| 13C, HMQC of 1994 | 11°; 5.3° | phased by hand then |
| 13C isoflavone | 8° | one line of five |
| DEPT-135 of the example | 7° | 4° with the broadening the vendor used |

**When the phase is uncertain.** `AutoPhase` tells how much worse the lines would look a quarter turn further (`contrast`). In 171 measurements (all public
data and the development cases of the proposals) this was above 0.33 or below 0.25; five of the six below have a phase of the vendor as well,
and in each the automatic one was wrong, by 36 to 85 degrees. Below 0.3 it is called uncertain. The app (`crates/desk-app/src/phase.rs`) then
takes the phase stored by the vendor's software if it suits the lines about as well; if there is none, the spectrum carries a notice until
somebody has looked at the phase. The HSQC of anethole is such a case: its lines ask for phases up to 90 degrees apart in the indirect dimension,
in the vendor's spectrum too, and no straight line suits them all.

A phase that looks certain can still miss single lines. Where the vendor's software stored one, the app compares both at the five strongest signals
of the vendor's spectrum, each dimension for itself, and names the worst place if it is more than 5° away. Of the 33 spectra above it says so
for the misses of the table that are not uncertain anyway, and for no other (`crates/desk-app/tests/phase.rs`, in every CI run as far as its data
are fetched there). Which of the two is right it does not say: several of these phases were turned by hand. The COSY with double quantum filter
takes the vendor's phase: in a dimension whose lines ask for no common phase, none can be refused for not suiting them.
The table and `tests/limits.rs` add up the errors of both dimensions, the notice does not; for 2D spectra the two numbers therefore differ.

Which lines of an APT point up is a convention, so the app keeps the side the vendor's spectrum has them on. Without one it says that the
spectrum may be upside down.

An HMBC with echo/antiecho has no common phase in the direct dimension (long-range couplings turn each line differently); use the
magnitude there.

**Baseline.** Mean of the signal-free regions after correction, in standard deviations of the noise, for 35 1D spectra of several laboratories with the
usual polynomial of fifth order (`tests/limits.rs`, `tests/judge/flat.py`): below 0.1 for all 13C and DEPT spectra, below 0.5 for 1H except five: eugenol
0.70, anethole 0.52, isoflavone 0.52, galanthamine 0.87, and the peptide coprisamide 4.3. What is left there lies between the strong lines of the
aliphatic protons, 4 to 8 deviations high; the smooth curve brings eugenol, anethole and galanthamine below 0.15. For coprisamide, with hardly
a gap between its lines, no method is below 1.6. The outermost 3 % on each side, bent by the receiver filter, are not corrected. In sucrose in water the
foot of the solvent leaves no point without signal, so nothing can be said.

**HMBC evaluated by hand.** Of the example `porella-07` a list of 40 correlations exists that was made by eye. At the crossings of its 14
carbons and 12 protons:

| Matrix | Listed correlations proposed | Further proposals | of these with a warning | Other maxima, not proposed |
|---|---|---|---|---|
| own, without prediction | 40 of 40 | 35 | 16 | 203 |
| own, predicted to 256 rows | 40 of 40 | 49 | 22 | 999 |
| vendor | 40 of 40 | 42 | 17 | 443 |

Among the further ones are six of the proton at 2.66 ppm, which the list gives only for its partner at 2.85, and weak ones that are
probably real.
Both satellites that coincide with other methyl signals (0.87/19.7 and 1.07/14.6) carry the warning; none of the 40 does as its only
reading. The splittings come out as 128 and 119 to 131 Hz, and as 201 to 209 Hz for the furan CH beside oxygen.
The rules were developed on this example. How they do elsewhere is measured on the data of the next paragraph.

**Cross-peaks of known compounds.** Four public data sets with a known structure are the reference for the search in 2D (`process-18` in
`features.json`): the example `porella-07`, `exercise-anethole`, `exercise-galanthamine` and `bruker-ibuprofen-xwinnmr`. Counted are the places
of the HMBC where structure and assignment expect a correlation over two or three bonds and the spectrum reaches ten times the
noise. The peaks come from `peaks.pick` with the same threshold. A reviewer measured this on 2026-12-28 with a script outside the
repository; no test repeats it.

| Data | Found, vendor's spectrum | Found, own transform | Further peaks without a warning |
|---|---|---|---|
| example | 50 of 51 | 48 of 50 | 57 |
| anethole | 14 of 14 | 13 of 14 | 2 |
| galanthamine | 50 of 54 | 51 of 53 | 15 |
| ibuprofen | 26 of 26 | 26 of 27 | 60 |

That is 93 to 100 % in the vendor's spectra and 93 to 96 % in the own ones. What the further peaks are has not been sorted out: some may be
real correlations over four bonds.

The reviewer measured again on 2026-12-29 (`0d40838`), in the version the app shows first, and added a fifth set, caffeine: 8 of 8 found, 8 of 9
in the own transform, 3 further peaks. The example gave 48 of 50 with 33 further peaks; the other three were as in the table.

**COSY evaluated by hand.** The list for the same example has 13 pairs of protons, from the strong neighbours to couplings over five bonds.
`guided_pairs` proposes all of them, each on both sides of the diagonal. In the own spectrum there are 25 further pairs: 20 one-sided or
with a warning, 4 with other readings (1.83 and 1.76 ppm overlap), one without any reservation (1.21/0.86). Three pairs of protons lie too
close to the diagonal to say anything and are named. The matrix of the vendor was symmetrised, which is recognised and reported: there
both sides are always present and prove nothing.

**Multiplets.** Twenty-two synthetic patterns from `s` to `ddt` and up to nine equal neighbours, with and without roof effect, give the right pattern and
couplings within 0.3 Hz. In noise, from ten times its height up, a pattern gets its own name or none, never another one.

Against published values (`tests/literature.rs`, measured spectra of three laboratories, limit 0.3 Hz): twelve of twelve.

| Signal | Published | Found |
|---|---|---|
| sucrose H-1; H-3'; H-4'; H-2 | d 3.8; d 9.0; dd 9.0, 8.3; dd 10.1, 3.8 ([GISSMO](https://doi.org/10.1021/acs.analchem.7b02884)) | d 3.9; d 8.8; t 8.6; dd 10.0, 3.9 |
| ibuprofen, five signals | d 6.6; d 7.2; nonet 6.8; d 7.0; q 7.2 ([its benzylamide](https://doi.org/10.1021/jo400509n)) | d 6.6; d 7.2; nonet 6.8; d 7.2; q 7.2 |
| anethole, side chain | dq 15.7, 1.6; dq 15.7, 6.6; dd 6.6, 1.6 ([isoeugenol](https://doi.org/10.3390/foods13050720)) | dq 15.8, 1.7; dq 15.7, 6.6; dd 6.6, 1.7 |

The same coupling read at both of its ends agrees within 0.15 Hz in all eight pairs tested, among them H-2/H-3 (10.0) and H-3/H-4 (9.1) of
sucrose. Until 2026-12-28 this page called the CH of ibuprofen a correct septet. It has eight neighbours; the patterns ended at six then, and a septet
leaves only 9 % of the curve of a nonet unexplained.

## Methods worth knowing

- **Phase:** for each line the sum of the absolute real part around it is smallest in pure absorption, whatever its sign. This needs no
  positive spectrum, so DEPT and edited HSQC need no special case. Every line has the same vote; a solvent line does not decide. The mean
  of both ends is taken as local zero, otherwise a raised baseline shifts the answer by up to 10°. In the indirect dimension the
  phase is known up to small deviations (0/0, 90/-180, ...); some echo/antiecho sequences add a quarter turn, which is tried as well.
  `AutoPhase::is_doubtful` says when the lines gave too little to go by. The sign is decided last and says on what grounds (`SignBasis`).
- **Noise:** median deviation in the quietest pieces. In 2D also per row and column; a peak that does not stand out from its own column is
  marked as a streak of t1 noise.
- **Guided cross-peaks:** a maximum belongs to the nearest crossing within 0.6 of a measured point (F1) or about a line width (F2) plus the
  extent of the multiplet. Other crossings within reach are listed, not decided.
- **Pairs in homonuclear spectra:** both sides of the diagonal are read together, so each proton is read in the direct dimension. A side is
  *seen*, *missing* although it should be visible, or *buried* in the noise of its own row or column, which speaks neither for nor against.
- **Satellites:** two lines of similar height, symmetrical around a proton at its own carbon, with a splitting usual for the shift of the
  carbon. Every line of a multiplet needs its own partner on the other side; a line without one is taken for something real. Without the pairs from the HSQC many real correlations get the warning as well; pass them.
- **Multiplets:** candidates from the distances between lines, then a fit of the curve on a straight line of its own. Named only if less than 10 % of
  the curve is left over (noise not counted), every line is explained, every line of the pattern is where it should be, inside the stretch and beside
  it, and no other pattern of the same complexity does as well. Two patterns count as equal if their difference may come from noise or
  from the shape of the lines. A stretch that ends on a line, or beside a line that seems to belong to it, gets no name but says
  so. Outer lines lost in the noise are counted in a remark. `m` comes with the distance of the lines where it is the same everywhere.
- **Integrals:** the plain sum, except where the spectrum goes on evenly beside the stretch at a level that matters (5 % of the area): on the foot of a
  solvent line or on a rolling baseline. Then a straight line is taken off, drawn, and the number of protons marked with ≈. Six signals of
  sucrose in water give 0.9, 1.0, 1.1, 2.0, 1.1 and 1 protons that way, where 1, 1, 1, 2, 1 and 1 are expected; the plain sums said 4.4, 5.4, 3.2, 1.3,
  1.1 and 1. The foot is bent and the line is not, so a few per cent stay uncertain. A limit on the flank of the signal itself, or in the valley
  before the next one, is left alone.
- **A place somebody points at** (`summit`): the search widens in steps up to 12 pixels of the picture, because in a whole 13C spectrum a pixel covers
  sixty points. A top has to be higher than noise reaches among as many points, otherwise nothing is set.

## Speed

Criterion, `cargo bench -p spectro-dsp`, Apple M2 (loaded machine):

| | Time | Goal |
|---|---|---|
| 1D, 64k points: transform, phase, baseline | 4 ms | 20 ms |
| 1D, automatic phase | 60 ms | – |
| 2D, 2048 × 2048 from 512 × 2048 points: magnitude; phase-sensitive; the same with prediction; with baselines | 14; 18; 45; 173 ms | 300 ms |
| 2D, 2048 × 2048: phases turned without a new transform | 7 ms | – |
| Contours, 2048 × 2048, 2 × 12 levels from 6 σ; from 3 σ (187 000 points) | 2; 6 ms | 150 ms |
| Cross-peaks at 15 × 15 crossings | 6 ms | – |

## Not covered

- Non-uniform sampling: refused with a message of its own (`Error::NonUniform`), not reconstructed.
- QSEQ in the indirect dimension is not checked at all; no public data were found. States is checked with synthetic data and on the diagonal of
  two NOESY spectra, but not against a spectrum of the vendor.
- One-bond satellites of cyclopropanes (160 Hz below 55 ppm) are not recognised.
- Second-order multiplets are recognised as such only by not fitting.
- Shoulders without a maximum of their own are not found in 1D spectra.
- Varian and JEOL: positions are compared, intensities and phases only for one spectrum.
