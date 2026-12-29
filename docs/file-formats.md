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
| **Varian / Agilent** VnmrJ | folder with `fid` and `procpar` | 1D and 2D raw data, DEPT series, series of spectra, measurements stopped early | 3D; processed data inside an open VnmrJ experiment |
| **JEOL** Delta | `.jdf` | 1D and 2D, raw and processed, non-uniform sampling with its list | more than two dimensions |
| **NMRPipe** | recognised by content: `.fid`, `.ft1`, `.ft2`, ... | 1D and 2D in one file, time or frequency domain | 3D and 4D |
| **nmrML** | `.nmrML` | 1D FIDs and spectra, 2D FIDs | processed 2D spectra: the format does not describe their axes |

A spectrum processed by the software of the spectrometer is shown first, because it is the one you know. Raw data can be
processed in the app as well; the result is marked as such.

**Series of spectra**, such as T1 measurements and diffusion, are shown one below the other with their numbers. They are not transformed
across the series.

**Non-uniformly sampled 2D data** are recognised and named. The app cannot reconstruct them. If your folder contains the
spectrum reconstructed by the vendor's software, it is used.

## Other spectra

Peaks you mark in them are shown as hints. The search for structures does not use them.

| Kind | Format | Files |
|---|---|---|
| Mass spectra | **mzML** 1.1, plain, indexed or compressed; JCAMP-DX | `.mzML`, `.mzML.gz`, `.jdx`, `.dx` |
| Infrared, Raman, UV/Vis | **JCAMP-DX**, also as Agilent ChemStation writes it | `.jdx`, `.dx`, `.txt` |

A spectrum whose file says "infrared" but whose name or title says "Raman" is taken for a Raman spectrum; you can correct it.

## Records: structure with assignment

**NMReDATA** 1.1, 2.0 and older drafts (`.sdf`, alone or with the spectra in a folder or ZIP) opens in a project without atoms. Shifts,
hydrogens and correlations become entries you can work with; formula and solvent are taken over. The structure is shown as
*Structure from the file*, with what the entries say about it. It is not a condition of the search and not a result. The app says
what it did not take over: cross-peaks without assignment, experiments the search does not use, further records of the same file.

A project can be saved as an NMReDATA record 1.1. An assignment belongs to one structure, so the record holds the structure of your
conclusion, or as long as you have drawn none, the one the opened record came with. Without either nothing is written.

## Files that are recognised but cannot be read

There is no free reader for these. The app recognises them by their content, names the program and says how to get the data out of it.

| Program | What helps |
|---|---|
| Mnova (`.mnova`) | Best open the folder the spectrometer wrote. Otherwise in Mnova: *File > Save As > JCAMP-DX* |
| MestReC (`.mrc`) | Best open the folder the spectrometer wrote. Otherwise Mnova reads it: *File > Save As > JCAMP-DX* |
| ACD/Labs (`.esp`, `.spectrus`) | *File > Export*, file type JCAMP, for 1D spectra; for 2D the folder the spectrometer wrote |
| Magritek Spinsolve | switch on JCAMP-DX under *System > Prefs > Setup > Global data storage*, then open the folder |
| NMRium (`.nmrium`) | *Save as (NMRium)* writes a `.nmrium.zip` with the original data, which can be opened |
| Thermo, Waters, Agilent, Bruker Compass, Sciex, Shimadzu (mass spectra) | convert to mzML with the free program MSConvert of [ProteoWizard](https://proteowizard.sourceforge.io) |
| Bruker OPUS, Thermo OMNIC, PerkinElmer Spectrum, GRAMS, JASCO, Shimadzu LabSolutions IR | save or export as JCAMP-DX |
| Tecmag TNMR, Agilent Cary WinUV, Shimadzu UVProbe | no way to export to a readable format is documented |

## Incomplete, damaged and empty files

- A file that is cut short is opened as far as it goes. A sign at the name of the spectrum and a sentence above it say what is missing.
- Check values in JCAMP-DX files are compared with the data; if they do not match, the same place says so.
- A file that cannot be read at all, an empty one for example, is named under *not read* with the reason. Everything else opens. That also
  holds if you open several files at once.
- Archives inside archives are not looked into, and links are not followed; both are named. An archive with names that lead out of it, or
  with a file that unpacks to more than 200 times its size, is not opened.

## How we know that files are read correctly

Every reader is compared with an independent one on real files of several laboratories: values with nmrglue, positions with an own
reading of the parameters, raw data after a transform with the vendor's processed spectrum. Where a file comes without a processed
spectrum the last comparison was not possible, and so a mirrored axis in raw data of two makers went unnoticed until a reviewer looked at the
shifts; now the axis is held against the usual shifts of the substance as well. The figures are in
[ACCEPTANCE.md](ACCEPTANCE.md#6-file-formats). The programs for that are in
[`tools/verify`](../tools/verify), the files and their sources in [`testdata`](../testdata/README.md). Damaged and hostile files are
part of the tests.

For some variants no real file was at hand:

- J-resolved spectra of JEOL;
- Varian data with 16-bit numbers, with non-uniform sampling, and J-resolved spectra;
- 2D raw data in nmrML;
- data of Varian, JEOL and NMRPipe recorded with TPPI.

The readers accept them, but check the shifts before you rely on them. NMRPipe files that are not transformed in the indirect
dimension do not say in which direction its axis runs; the app mentions that when it opens one.

If you have a file of these kinds, or one that is read wrongly or not at all,
[tell us](https://github.com/steinbeck/ailsa-desk/issues/new/choose). **Do not attach unpublished data**: an issue is public
for good. Often the first kilobytes of the parameter files are enough, without title and name.
