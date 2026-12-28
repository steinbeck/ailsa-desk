# File formats

What Ailsa-Desk reads, what it does not, and what you can do then. You can drop a folder, a ZIP archive or a single file on the
window; everything found in it is listed. The files are copied into the project and never changed.

The kind of an experiment (HMBC, COSY, ...) is concluded from pulse sequence and nuclei, not from the title. The app says what it
concluded it from, and you can correct it.

## NMR spectra

| Format | Files | Read | Not read |
|---|---|---|---|
| **Bruker** TopSpin, XWIN-NMR, converted UXNMR | folder with `acqus`; `fid` or `ser`; `pdata/1`, `pdata/2`, ... | 1D and 2D, raw and processed, all processed versions; digital filter; non-uniform sampling is recognised | 3D and more |
| **JCAMP-DX** 4.24 to 6.0 | `.jdx`, `.dx`, `.jcamp` | 1D and 2D spectra and FIDs, all forms of compression, several blocks in one file | |
| **Varian / Agilent** VnmrJ | folder with `fid` and `procpar` | 1D and 2D raw data, DEPT series, arrays, measurements stopped early | 3D; processed data inside an open VnmrJ experiment |
| **JEOL** Delta | `.jdf` | 1D and 2D, raw and processed, non-uniform sampling with its list | more than two dimensions |
| **NMRPipe** | recognised by content: `.fid`, `.ft1`, `.ft2`, ... | 1D and 2D in one file, time or frequency domain | 3D and 4D |
| **nmrML** | `.nmrML` | 1D FIDs and spectra, 2D FIDs | processed 2D spectra: the format does not describe their axes |

A spectrum processed by the software of the spectrometer is shown first, because it is the one you know. Raw data can be
processed in the app as well; the result is marked as such.

**Non-uniformly sampled 2D data** are recognised and named. The app cannot reconstruct them. If your folder contains the
spectrum reconstructed by the vendor's software, it is used.

## Other spectra

Peaks you mark in them are shown as hints. The search for structures does not use them.

| Kind | Format | Files |
|---|---|---|
| Mass spectra | **mzML** 1.1, plain, indexed or compressed; JCAMP-DX | `.mzML`, `.mzML.gz`, `.jdx`, `.dx` |
| Infrared, Raman, UV/Vis | **JCAMP-DX** | `.jdx`, `.dx` |

## Records of assigned spectra

**NMReDATA** 1.1, 2.0 and older drafts (`.sdf`, alone or with the spectra in a ZIP) hold a structure with its assignment, shifts and
correlations. The app takes over shifts and labelled correlations as atoms and correlations of a new case. The structure itself is put
aside as a fragment that is switched off (*Further conditions*), so that it does not decide the search. Signals without an assignment are
left out. A solved case can be saved as such a record; for that the project should contain the spectra and a conclusion.

## Files that are recognised but cannot be read

There is no free reader for these. The app recognises them by their content, names the program and says how to get the data out of it.

| Program | What helps |
|---|---|
| Mnova (`.mnova`) | Best open the folder the spectrometer wrote. Otherwise in Mnova: *File > Save As > JCAMP-DX* |
| ACD/Labs (`.esp`, `.spectrus`) | *File > Export*, file type JCAMP, for 1D spectra; for 2D the folder the spectrometer wrote |
| Magritek Spinsolve | switch on JCAMP-DX under *System > Prefs > Setup > Global data storage*, then open the folder |
| NMRium (`.nmrium`) | *Save as (NMRium)* writes a `.nmrium.zip` with the original data, which can be opened |
| Thermo, Waters, Agilent, Bruker Compass, Sciex, Shimadzu (mass spectra) | convert to mzML with the free program MSConvert of [ProteoWizard](https://proteowizard.sourceforge.io) |
| Bruker OPUS, Thermo OMNIC, PerkinElmer Spectrum, GRAMS, JASCO, Shimadzu LabSolutions IR | save or export as JCAMP-DX |
| Tecmag TNMR, Agilent Cary WinUV, Shimadzu UVProbe | no way to export to a readable format is documented |

Documents of MestReC (`.mrc`) are neither read nor recognised.

## Known errors

Found by reviewers on 2026-12-28 (commit `f800788`) and being mended. Until an entry is gone from this list, reckon with it.

- **Mirrored axis.** Raw data in JCAMP-DX that state `##$REVERSE= yes` are shown with left and right exchanged, without a remark. This
  concerns Magritek Spinsolve (`nmr_fid.dx`), and Oxford Instruments, where the axis is ten times too wide as well.
- **2D spectra that stay empty.** Processed 2D spectra whose number of points is not a power of two are read, but the window does not draw them
  and says that the graphics card refused them. This concerns JCAMP-DX exports of MestReNova and sections in NMRPipe files.
- **Incomplete files look complete.** If a file ends early, the part that is there is shown; that something is missing stands only under
  *Details > About*. Emptied JCAMP-DX, nmrML, NMReDATA and NMRPipe files are not mentioned at all.
- **Several files at once.** The first one that cannot be read stops the others after it.
- **Windows and Linux.** *File > Open* offers folders only. Drop single files and ZIP archives on the window instead.
- **NMReDATA.** Without spectra in the project, a record is written without lists and correlations; without a conclusion it holds the first
  candidate. The app does not say so.
- **Raman** spectra are called infrared, and their bands are explained as such.

## How we know that files are read correctly

Every reader is compared with an independent one on real files of several laboratories: values with nmrglue, positions with an own
reading of the parameters, raw data after a transform with the vendor's processed spectrum. Where a file comes without a processed
spectrum the last comparison is not possible, and that is how the mirrored axes above went unnoticed. The figures are in
[ACCEPTANCE.md](ACCEPTANCE.md#6-file-formats). The programs for that are in
[`tools/verify`](../tools/verify), the files and their sources in [`testdata`](../testdata/README.md). Damaged and hostile files are
part of the tests.

For some variants no real file was at hand:

- processed 2D data and J-resolved spectra of JEOL;
- Varian data with 16-bit numbers, with non-uniform sampling, and J-resolved spectra;
- 2D raw data in nmrML;
- data of Varian, JEOL and NMRPipe recorded with TPPI.

The readers accept them, but check the shifts before you rely on them. NMRPipe files that are not transformed in the indirect
dimension do not say in which direction its axis runs; the app mentions that when it opens one.

If you have a file of these kinds, or one that is read wrongly or not at all,
[tell us](https://github.com/steinbeck/ailsa-desk/issues/new/choose). **Do not attach unpublished data**: an issue is public
for good. Often the first kilobytes of the parameter files are enough, without title and name.
