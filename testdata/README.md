# Test data

Real measurements from public repositories, used to test the file readers. The files are **not** stored in this repository.
`manifest.json` names them, `tools/testdata/fetch.py` downloads and checks them.

```sh
export AILSA_DESK_TESTDATA=/some/folder      # outside the checkout, or testdata/cache (ignored by git)
python tools/testdata/fetch.py               # ci-small: 43 datasets, 58 MB
python tools/testdata/fetch.py --subset exercise # two complete cases with published assignment, see below
python tools/testdata/fetch.py --subset measuring # 17 datasets, 113 MB: what the processing and measuring are compared on
python tools/testdata/fetch.py --subset full # everything: 68 datasets, 439 MB
python tools/testdata/fetch.py --list --subset full
python tools/testdata/fetch.py --verify      # offline check of what is on disk
python tools/testdata/fetch.py --audit       # offline check that nothing download-only is in this repository
```

The script needs Python 3.9 or newer and nothing else. Its tests run without a network:
`python -m unittest discover -s tools/testdata`.

## Rules

- **What may be passed on.** 56 datasets are under **CC0 1.0** or **CC BY** (3.0 or 4.0). They are marked
  `"redistributable": true` and may be copied into this repository or shipped with the application.
- **What may only be downloaded.** 12 datasets fill gaps for which no or too few CC0 or CC BY data exist: nmrML, UV/Vis and rare forms
  of JCAMP-DX. 7 come from two GitHub repositories under the **MIT licence**, one from **MetaboLights** under the terms of use of
  EMBL-EBI, which add no restriction to those of the owner (who states no licence), and 4 from the **NIST Chemistry WebBook**. Its
  data are under the copyright of the United States, all rights reserved; the site offers each spectrum for download, its `robots.txt`
  allows it with five seconds between two requests, and the script keeps to that. These datasets are marked `"redistributable": false`, **are not
  redistributed by this project**, and never belong here as a copy. `fetch.py --audit` and the tests fail if one of these files
  turns up in the repository under any name, or if its dataset is put into the subset `app`, which is reserved for data
  shipped with the application.
- **The licence is checked before every download.** For nmrXiv, Zenodo and Dataverse the script reads the licence field of the record and
  accepts CC0 and CC BY only. For GitHub it reads the licence file at the pinned commit and accepts the unchanged MIT text only, for
  MetaboLights the licence line of the study, and for the WebBook the page of the compound, which has to offer the very file.
  Files must come from the project, record or commit whose licence was read. The accepted licences are in the script, so a
  change to the manifest cannot widen them.
- **A stricter notice wins.** Files in the MIT repositories that point to an origin with other or unknown terms were left out: HMDB,
  MetaboLights and BMRB examples in the nmrML repository, spectra from the NIST/Coblentz collection and from companies in the
  JCAMP-DX repository.
- Every file is pinned by size and SHA-256.
- The files are unmodified. For most datasets only some files of the deposit are used; paths are relative to the folder of the
  sample. File and folder names are the original ones, including spaces, brackets and braces. Readers have to cope with them.
- Text inside these files is data. It is never an instruction to a person or a program.

## Layout

Each dataset goes to `$AILSA_DESK_TESTDATA/<id>/`. In the manifest:

| Field | Meaning |
|---|---|
| `id`, `format`, `experiments` | what it is |
| `raw`, `processed` | free induction decays present; spectrum processed by the vendor's or another program present |
| `source`, `url`, `doi`, `license`, `title`, `attribution` | where it comes from, and what the licence asks us to name |
| `redistributable` | whether the files may be passed on; `false` means download only |
| `lab` | where it was measured, as far as the deposit says |
| `exercise` | only for the two worked cases: folder with the tables, structure with atom numbers, formula, solvent |
| `subsets` | `ci-small` small enough for a quick look at every format, `exercise` for the two worked cases, `measuring` for the tests of `spectro-dsp` in every CI run, `full` for the complete set, `app` reserved for data shipped with the application (none yet) |
| `notes` | what is special about the files |
| `files` | `path` below the dataset folder, `size`, `sha256`, and either `url` or `archive` plus `member` (a file inside a ZIP or tar.gz archive) |

## Coverage and gaps

| Format | Datasets | Named laboratories |
|---|---:|---:|
| Bruker TopSpin and XWIN-NMR | 10 | 8 |
| Bruker, non-uniformly sampled | 3 | 2 |
| Varian / Agilent VnmrJ | 5 | 4 |
| JEOL .jdf | 8 | 7 |
| JCAMP-DX, NMR | 13 | 11 |
| NMRPipe | 6 | 4 |
| nmrML | 3 | 3 |
| NMReDATA | 3 | 3 |
| mzML | 3 | 3 |
| JCAMP-DX, IR and Raman | 3 | 3 |
| JCAMP-DX, UV/Vis | 5 | 1 |
| JCAMP-DX, neither NMR nor IR | 1 | 1 |
| Proprietary formats the app only recognises | 5 | 3 |

Of the UV/Vis spectra four are curves from the literature that NIST distributes; one laboratory exported its own. Not covered at all,
because no file with acceptable terms was found:

- **JCAMP-DX in PAC form.**
- **ACD/Labs `.spectrus`.**
- **Varian data with the spectrum processed by VnmrJ** (`phasefile`, `data`). For one Varian dataset the same spectra exist as
  processed JCAMP-DX (`varian-hygrophorone` and `jcamp-hygrophorone`), for another as NMRPipe files
  (`varian-ubiquitin-hsqc` and `nmrpipe-ubiquitin-hsqc`).
- **JEOL files that are big-endian.** Two-dimensional files already processed in Delta are rare: of 52 whose heads we read in
  Harvard Dataverse and in archives on Zenodo, six were, all in the deposit of `jeol-pollen-2d-processed`. The search on Zenodo
  was not complete.

## Two complete cases

`exercises/` holds two compounds with a full set of spectra and a published assignment, for development and for tests that need
to know the right answer. **They are open: name, structure and assignment are given.** The spectra are downloaded with
`--subset exercise`, the tables are in this repository.

| | `exercise-anethole` | `exercise-galanthamine` |
|---|---|---|
| Formula, solvent | C10H12O, CDCl3 | C17H21NO3, CDCl3 |
| Why this one | para-disubstituted ring: two pairs of equivalent CH, 8 lines for 10 carbons | tertiary amine, exchangeable OH, four CH2 with two different hydrogens each |
| Spectra (Bruker, raw and processed) | 1H, APT, COSY, NOESY, HSQC, HMBC | 1H, APT, COSY, NOESY, multiplicity-edited HSQC, HMBC |
| Solutions of `problem.lsd` with LSD 3.5.3 | 2, the right one among them | 151, the right one among them |

- `assignment.csv`: one line per carbon, and per other atom that carries hydrogen. `atom` is the number in the published NMReDATA file and in
  the atom-mapped SMILES of the manifest, `label` the number used in the literature. `delta_c_published` and `delta_h_published` come from
  that file; `delta_c_measured` and `apt_sign` were read by us from the processed APT (CH and CH3 positive, C and CH2 negative).
- `correlations.csv`: `atom_f1` and `atom_f2` are the atoms joined; for hydrogens the atom that carries them. Several atoms in one field
  are equivalent or cannot be told apart in the spectrum; `|` separates the number of bonds for the latter. `source` says whether a
  correlation is `published` (galanthamine; we looked up each one in the spectrum and give the signal-to-noise ratio) or was
  `picked` by us (anethole, whose file lists none).
- `problem.lsd`: a solver input from these correlations. Hydrogen counts and hybridisation are taken from the known structure, so the
  number of solutions shows what the correlations are worth, not how hard the case is from the spectra alone.

What to expect in the data:

- The published 13C shifts were read from 2D spectra. For galanthamine they are about 0.4 ppm lower than the APT, for anethole
  they scatter by up to 0.7 ppm.
- The parameter files name D2O or DMSO as solvent for some experiments. The solvent lines in the APT and the 1H spectrum say CDCl3.
- Anethole: HMBC peaks at a carbon's own shift are three-bond correlations to the equivalent position, not artefacts. C-2 and
  C-3 (130.8 and 130.3 ppm) cannot be separated in F1.
- Galanthamine: the published COSY peak at 4.14/2.40 ppm would span nine bonds if it belonged to N-CH3. The exchangeable OH under that
  line is the likely partner. It is in the table with a comment and not used in `problem.lsd`.
- Galanthamine: the folder of the COSY contains a `fid` next to the `ser`; the `ser` is the measurement.

Source of both: Stefan Berger and Dieter Sicker, "Classics in Spectroscopy for Case Studies", nmrXiv P22, samples S576 and S578,
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The tables are derived from the assignment files there, with our additions as described.

## A file we made ourselves

`generated/citronellol-acetylation-1h.nmrML` is in this repository. It was written by `tools/testdata/make_nmrml.py` from the free induction
decay of `bruker-nus-citronellol-raw`, experiment 17 (nmrXiv P93, sample S837, CC0 1.0). It validates against the schema of
nmrML 1.0.rc1, and nmrglue reads the same numbers from it as from the original. It is **not** a measurement file from another laboratory and does
not count as one in the table above.

## Sources

### Bruker TopSpin and XWIN-NMR

- **`bruker-sucrose-neo`** (1H, 13C; ci-small). Paweł Tokarz: "BRUKER STANDARD TUBE FOR WATER SUPPRESION; 2 MM SUCROSE 0.5 MM DSS 2 MM NAN3 IN H2O/D2O 90/10, 5 MM", nmrXiv P52, sample S275, [doi:10.57992/nmrxiv.p52.s275](https://doi.org/10.57992/nmrxiv.p52.s275), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). University of Lodz, Laboratory of Molecular Spectroscopy. TopSpin 4.3 on AVANCE NEO: FID stored as 64-bit float (DTYPA=2), little-endian, digital filter with GRPDLY 68 and 76.
- **`bruker-caffeine-drx700`** (1H, 13C, NOESY, HSQC, HMBC, HMQC; ci-small). Stefan Berger, Dieter Sicker: "CLASSICS IN SPECTROSCOPY FOR CASE STUDIES", nmrXiv P22, sample S570, [doi:10.57992/nmrxiv.p22.s570](https://doi.org/10.57992/nmrxiv.p22.s570), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leipzig University, Institute of Analytical Chemistry. Big-endian raw data (BYTORDA=1), little-endian processed data, GRPDLY=-1 so that the group delay follows from DECIM and DSPFVS (10 and 12); the 13C FID was recorded with AQ_mod=1 (qsim), the others with AQ_mod=3 (DQD).
- **`bruker-ibuprofen-xwinnmr`** (1H, 13C, DEPT-135, DEPT-90, COSY, HMQC, HMBC). Torsten Schaller: "Teaching Datasets 1 (University of Duisburg-Essen)", nmrXiv P9, sample S51, [doi:10.57992/nmrxiv.p9.s51](https://doi.org/10.57992/nmrxiv.p9.s51), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of Duisburg-Essen, Institute of Organic Chemistry. XWIN-NMR 3.0: raw and processed data big-endian (BYTORDA=1, BYTORDP=1), no GRPDLY parameter, magnitude-mode 2D (FnMODE=1), old pulse program names (inv4gpqf, inv4gplplrndqf).
- **`bruker-iodobenzyl-alcohol`** (1H, APT, HMQC, HMBC). Roberto Ignacio, Javier Ruiz, Ainhoa Ardeo, Nuria Sotomayor, Esther Lete: "2-Iodo-5-methoxybenzyl alcohol (NMRShiftDB datasets)", nmrXiv P26, sample S1341, [doi:10.57992/nmrxiv.p26.s1341](https://doi.org/10.57992/nmrxiv.p26.s1341), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of the Basque Country, Department of Organic Chemistry II. XWIN-NMR 3.5, big-endian, raw data only, no GRPDLY parameter.
- **`bruker-chromene-amx500`** (1H, 13C, DEPT, HMQC, HMBC, ROESY). Christoph Steinbeck, Volker Spitzer, Moacir Starosta, Gilsane von Poser: "NMR data for two chromenes from Calea serrata (Steinbeck et al. 1997)", nmrXiv P224, sample S2963, [doi:10.57992/nmrxiv.p224.s2963](https://doi.org/10.57992/nmrxiv.p224.s2963), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of Bonn (measured 1993-1995). AMX500 data converted from the original UXNMR files: minimal parameter files, no digital filter (DECIM, DSPFVS and GRPDLY absent), sequential sampling (AQ_mod=2, qseq) that needs a real Fourier transform; experiment 7 has no processed spectrum.
- **`bruker-spirocyclobutane`** (1H, 13C; ci-small). Maksim A Boichenko, Timur P Tikhonov, Vitaly V Shorokhov, Danyla S Lebedev, Ernal Gaiazov, Sergey S Zhokhov et al.: "Primary NMR data for "Synthesis of Densely Substituted Spirocyclobutanes from Activated Alkenes and Sulfur Ylides"", nmrXiv P170, sample S1828, [doi:10.57992/nmrxiv.p170.s1828](https://doi.org/10.57992/nmrxiv.p170.s1828), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Lomonosov Moscow State University, Department of Chemistry. Experiment folders are named after the nucleus instead of a number, including braces; big-endian, GRPDLY=-1.
- **`bruker-quinoxaline`** (1H; ci-small). Amie Saidykhan, Nathan W Fenwick, Richard Bowen, Richard Telford, Colin C Seaton: "Isostructurality of quinoxaline crystal phases: the interplay of weak hydrogen bonds and halogen bonding", nmrXiv P95, sample S844, [doi:10.57992/nmrxiv.p95.s844](https://doi.org/10.57992/nmrxiv.p95.s844), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of Bradford, School of Chemistry and Biosciences. Plain modern 1D: TopSpin 3.5, 32-bit integers, little-endian.
- **`bruker-ascorbic-acid-t1`** (T1 inversion recovery (pseudo-2D); ci-small). Muhammad Roy Asrori, Mailinda Ayu Hana Margareta, Surjani Wonorahardjo: "T1 relaxation time in ascorbic acid", nmrXiv P144, sample S1403, [doi:10.57992/nmrxiv.p144.s1403](https://doi.org/10.57992/nmrxiv.p144.s1403), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Universitas Negeri Malang, Laboratory of Minerals and Advanced Materials. Benchtop Fourier 80, TopSpin 4.4: pseudo-2D (FnMODE=0) with vdlist, float64; the rows of the ser file are padded to blocks of 1024 bytes (TD=7692). Folder name contains spaces.
- **`exercise-anethole`** (1H, APT, COSY, NOESY, HSQC, HMBC). Stefan Berger, Dieter Sicker: "CLASSICS IN SPECTROSCOPY FOR CASE STUDIES", nmrXiv P22, sample S576, [doi:10.57992/nmrxiv.p22.s576](https://doi.org/10.57992/nmrxiv.p22.s576), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leipzig University, Institute of Analytical Chemistry. Worked exercise: a para-disubstituted ring with two pairs of equivalent CH. The folder names a wrong solvent for experiments 2 to 4 (D2O instead of CDCl3).
- **`exercise-galanthamine`** (1H, APT, COSY, NOESY, HSQC (edited), HMBC). Stefan Berger, Dieter Sicker: "CLASSICS IN SPECTROSCOPY FOR CASE STUDIES", nmrXiv P22, sample S578, [doi:10.57992/nmrxiv.p22.s578](https://doi.org/10.57992/nmrxiv.p22.s578), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leipzig University, Institute of Analytical Chemistry. Worked exercise: a tertiary amine with an exchangeable OH, four CH2 with diastereotopic hydrogens. The assignment file lists the HSQC, HMBC and COSY correlations.

### Bruker, non-uniformly sampled

- **`bruker-nus-citronellol-raw`** (HSQC-edited (NUS), HMBC (NUS), COSY (NUS), 1H; ci-small). Tu M Ho, Francis Yoshimoto: "Lipase-Catalyzed Acetylation of Racemic Citronellol", nmrXiv P93, sample S837, [doi:10.57992/nmrxiv.p93.s837](https://doi.org/10.57992/nmrxiv.p93.s837), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The University of Texas at San Antonio, Department of Chemistry. 25 % non-uniform sampling, raw data and nuslist only: must be recognised and named, there is no processed spectrum to fall back to.
- **`bruker-nus-citronellol-ft`** (HSQC-edited (NUS), COSY (NUS), 1H). Francis Yoshimoto, Tu M Ho: "Fourier Transformed NMR Data LIPASE CATALYZED ACETYLATION OF CITRONELLOL", nmrXiv P96, sample S849, [doi:10.57992/nmrxiv.p96.s849](https://doi.org/10.57992/nmrxiv.p96.s849), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The University of Texas at San Antonio, Department of Chemistry. The same measurements as bruker-nus-citronellol-raw together with the spectra TopSpin reconstructed.
- **`bruker-nus-isoflavone`** (1H, 13C, COSY, HSQC-edited (NUS), HMBC (NUS)). Serhat Sezai Çiçek, Mayra Galarza Pérez, Arlette Wenzel-Storjohann, Roberto M Bezerra, Jorge F O Segovia, Ulrich Girreser et al.: "Antimicrobial Prenylated Isoflavones from the Leaves of the Amazonian Medicinal Plant Vatairea guianensis Aubl.", nmrXiv P55, sample S287, [doi:10.57992/nmrxiv.p55.s287](https://doi.org/10.57992/nmrxiv.p55.s287), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Kiel University, Department of Pharmaceutical Biology. 50 % and 75 % sampling, processed spectra included; the UDEFT 13C has only 14060 points.

### Varian / Agilent VnmrJ

- **`varian-hygrophorone`** (1H, 13C, DEPT; ci-small). Ludger A Wessjohann, Toni Ditfe, Norbert Arnold, Bernhard Westermann, Haider Sultani, Eileen Bette: "Synthesis and biological evaluation of highly potent fungicidal deoxy-Hygrophorones", nmrXiv P57, sample S329, [doi:10.57992/nmrxiv.p57.s329](https://doi.org/10.57992/nmrxiv.p57.s329), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leibniz Institute of Plant Biochemistry, Halle. VnmrJ folders <name>.fid. The same spectra as processed JCAMP-DX: jcamp-hygrophorone.
- **`varian-abienol`** (1H, 13C; ci-small). Sean Johnson: "Sean Johnson (NMRShiftDB datasets)", nmrXiv P75, sample S610, [doi:10.57992/nmrxiv.p75.s610](https://doi.org/10.57992/nmrxiv.p75.s610), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). S. Johnson, Michigan State University. Folders are numbered and lack the .fid suffix; an NMReDATA file with the assignment is included.
- **`varian-ephedrine-400`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1242, [doi:10.57992/nmrxiv.p120.s1242](https://doi.org/10.57992/nmrxiv.p120.s1242), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. 400 MHz; folder names contain spaces.
- **`varian-coprisamide-2d`** (1H, 13C, gCOSY, gHSQCAD, gHMBCAD, NOESY). Wenli Li, Zirong Deng, Yangang Wang, Fang Wang, Jiacheng Tian, Siyu Liu: "Expanding the chemical space of cinnamoyl-containing nonribosomal peptides via combinatorial biosynthesis", nmrXiv P218, sample S2788, [doi:10.57992/nmrxiv.p218.s2788](https://doi.org/10.57992/nmrxiv.p218.s2788), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Not stated (nmrXiv project P218, J. Nat. Prod. 2026). Full 2D set in VnmrJ format. The hypercomplex 2D experiments are arrays over phase.
- **`varian-ubiquitin-hsqc`** (1H-15N HSQC; ci-small). Driscoll, Paul; Thompson, gary; Harris, Richard: "The Ubiquitin NMR Resource - Archive 1 [Backbone Experiments]", Zenodo 14791182, [doi:10.5281/zenodo.14791182](https://doi.org/10.5281/zenodo.14791182), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University College London. INOVA data with 32-bit integers, unlike the other Varian datasets. The same measurement in NMRPipe form: nmrpipe-ubiquitin-hsqc.

### JEOL .jdf

- **`jeol-limonene`** (1H (quantitative), 13C, COSY, HSQC, HMBC). Jonathan Bisson, Seon Beom Kim, David C Lankin, Prabhakar S Achanta, Shao-Nong Chen, Charlotte Simmler et al.: "CENAPTNMR", nmrXiv P33, sample S200, [doi:10.57992/nmrxiv.p33.s200](https://doi.org/10.57992/nmrxiv.p33.s200), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). University of Illinois Chicago, Center for Natural Product Technologies (CENAPT). Each experiment twice: .jdf as recorded and a processed JCAMP-DX export. HSQC and HMBC were recorded with 25 % non-uniform sampling; the schedule sits in the list section of the .jdf file. The HSQC is multiplicity-edited.
- **`jeol-quercetin-cosy`** (COSY). Jonathan Bisson, Seon Beom Kim, David C Lankin, Prabhakar S Achanta, Shao-Nong Chen, Charlotte Simmler et al.: "CENAPTNMR", nmrXiv P33, sample S203, [doi:10.57992/nmrxiv.p33.s203](https://doi.org/10.57992/nmrxiv.p33.s203), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). University of Illinois Chicago, Center for Natural Product Technologies (CENAPT). Two-dimensional .jdf in single precision (data type 1); all other JEOL files here are double precision.
- **`jeol-synthesis-soongsil`** (1H, 13C, COSY, NOESY). Jinju Kim, Seunghyeon Hwang, Ji Soo Kang, Taegwan Kim, Jonghoon Kim: "KJJ NPI Synth", nmrXiv P161, sample S1641, [doi:10.57992/nmrxiv.p161.s1641](https://doi.org/10.57992/nmrxiv.p161.s1641), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Soongsil University, Seoul, Department of Chemistry. 1D and 2D .jdf.
- **`jeol-ephedrine-500`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1243, [doi:10.57992/nmrxiv.p120.s1243](https://doi.org/10.57992/nmrxiv.p120.s1243), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. 500 MHz .jdf plus processed spectra as JCAMP-DX.
- **`jeol-siloxane-29si`** (29Si). Jay Baltisberger, Diana Omecinsky, Anes Kovacevic: "ADIABATIC INVERSION HAHN ECHO", nmrXiv P102, sample S908, [doi:10.57992/nmrxiv.p102.s908](https://doi.org/10.57992/nmrxiv.p102.s908), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Wacker Chemical Corporation, Ann Arbor, and Berea College. 29Si with home-made pulse sequences. Processed spectra: complex data on a ppm axis, not free induction decays.
- **`jeol-malonate`** (1H; ci-small). Rzepa, Henry: "Ethyl (2-phenylpropan-2-yl) malonate", Zenodo 3722793, [doi:10.14469/hpc/6468](https://doi.org/10.14469/hpc/6468), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Imperial College London, Department of Chemistry. A processed 1H spectrum: .jdf with a ppm axis and complex data (26214 of 32768 points are valid), as JCAMP-DX and as MestReNova document.
- **`jeol-dept-samara`** (1H, DEPT-135; ci-small). Leonova Marina; Baimuratov Marat; Klimochkin Yuri: "Primary NMR data", Zenodo 5223412, [doi:10.5281/zenodo.5223412](https://doi.org/10.5281/zenodo.5223412), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Samara State Technical University. 1H and DEPT-135 of one compound.

- **`jeol-pollen-2d-processed`** (1H, 13C, HSQC, HMBC). Seon Beom Kim: "005_BeePollen_GNPS", Harvard Dataverse,
  [doi:10.7910/DVN/MYK0KV](https://doi.org/10.7910/DVN/MYK0KV), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Pusan National
  University.

### JCAMP-DX, UV/Vis

- **`uv-chemstation-prague`** (UV/Vis; ci-small). Tereza Strnadová, Bruno Rangel da Silva Mansano, Valentino Guerra, Petr Henke et al.:
  "Development of functionalized SnO2 layers for biosensing applications", Zenodo 20554429,
  [doi:10.5281/zenodo.20554429](https://doi.org/10.5281/zenodo.20554429), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of
  Chemistry and Technology, Prague.
- **`uv-nist-benzene`**, **`uv-nist-nitrobenzene`**, **`uv-nist-naphthalene`**, **`uv-nist-anthracene`** (UV/Vis; download only).
  [NIST Chemistry WebBook](https://webbook.nist.gov/chemistry/), NIST Standard Reference Database Number 69; data compiled by INEP CP RAS.
  Copyright by the U.S. Secretary of Commerce on behalf of the United States of America, all rights reserved.

### JCAMP-DX, NMR

- **`jcamp-ethylbenzene`** (1H, COSY, HSQC, HMBC). Luc Patiny: "Ethylbenzene (NMRium)", nmrXiv P4, sample S37, [doi:10.57992/nmrxiv.p4.s37](https://doi.org/10.57992/nmrxiv.p4.s37), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). EPFL, Institute of Chemical Sciences and Engineering. TopSpin export, 2D as NTUPLES, DIF/DUP compression.
- **`jcamp-aspirin`** (1H, 13C, COSY, HMQC, HMBC). Klaus-Peter Zeller, Hans-Ullrich Siehl, Stefan Berger, Elena Jose, Nils Schlörer, Katrin Steinke: "Cheminfo NMR Dataset 1", nmrXiv P10, sample S56, [doi:10.57992/nmrxiv.p10.s56](https://doi.org/10.57992/nmrxiv.p10.s56), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leipzig, Tübingen and Ulm universities (cheminfo collection). Free induction decays and spectra, 1D and 2D (NTUPLES), DIF/DUP; the 2D spectra are LINK files with the FID and the spectrum in one file.
- **`jcamp-hygrophorone`** (1H, 13C; ci-small). Ludger A Wessjohann, Toni Ditfe, Norbert Arnold, Bernhard Westermann, Haider Sultani, Eileen Bette: "Synthesis and biological evaluation of highly potent fungicidal deoxy-Hygrophorones", nmrXiv P57, sample S324, [doi:10.57992/nmrxiv.p57.s324](https://doi.org/10.57992/nmrxiv.p57.s324), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leibniz Institute of Plant Biochemistry, Halle. MestReNova export with nested LINK blocks: structure, peak assignments, peak tables and two spectra (1H and 13C) in one file of 17 blocks. Same compound as varian-hygrophorone.
- **`jcamp-spinsolve-ephedrine`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1240, [doi:10.57992/nmrxiv.p120.s1240](https://doi.org/10.57992/nmrxiv.p120.s1240), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. FID as NTUPLES from a benchtop Magritek Spinsolve, uncompressed AFFN with decimals.
- **`jcamp-spinworks-galactose`** (1H). Nils Schlörer: "alpha-D-Galactopyranoside (NMRShiftDB Datasets)", nmrXiv P138, sample S1382, [doi:10.57992/nmrxiv.p138.s1382](https://doi.org/10.57992/nmrxiv.p138.s1382), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Friedrich Schiller University Jena, NMR platform. SpinWorks export (AFFN) next to the Bruker data it was made from.
- **`jcamp-hsqc-imperial`** (HSQC; ci-small). Rzepa, Henry S.: "NMR data for Bis(ethanol) bis(4-benzoyl-1-(4-methoxybenzyl)-1H-pyrazol-5-olate)magnesium (17). 1H, 13C, HSQC", Zenodo 10800686, [doi:10.5281/zenodo.10800686](https://doi.org/10.5281/zenodo.10800686), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Imperial College London, Department of Chemistry. Small 2D NTUPLES file.
- **`jcamp-menthol-nmrprocess`** (1H; ci-small). Jeannerat, Damien: "Chemistry data identification report", Zenodo 5374178, [doi:10.5281/zenodo.5374178](https://doi.org/10.5281/zenodo.5374178), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). NMRprocess.ch (D. Jeannerat).
- **`jcamp-furfural-ilmenau`** (1H, 13C, 2H, COSY, HETCOR). Jonas Jaster; Elias Dressler; Robert Geitner; Gregor Alexander Groß: "Synthesis and Spectroscopic Characterization of Furan-2-Carbaldehyde-d", Zenodo 7849381, [doi:10.5281/zenodo.7849381](https://doi.org/10.5281/zenodo.7849381), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Technische Universität Ilmenau. Includes deuterium and a 13C-detected HETCOR, where the direct dimension is 13C.
- **`jcamp-sqz-qmagnetics`** (1H; ci-small). cheminfo (copyright line of the licence): "jcamp-data-test: JCAMP-DX files for testing", [cheminfo/jcamp-data-test](https://github.com/cheminfo/jcamp-data-test) at commit [`eb40113f8952`](https://github.com/cheminfo/jcamp-data-test/tree/eb40113f89523507839f10dd0ecda4585f2607a1), [MIT](https://github.com/cheminfo/jcamp-data-test/blob/eb40113f89523507839f10dd0ecda4585f2607a1/LICENSE), **download only, not redistributed**. Q Magnetics. FID of ibuprofen written entirely in SQZ form without DIF, the only such file we know.
- **`jcamp-nanalysis`** (1H, T1 (pseudo-2D); ci-small). cheminfo (copyright line of the licence): "jcamp-data-test: JCAMP-DX files for testing", [cheminfo/jcamp-data-test](https://github.com/cheminfo/jcamp-data-test) at commit [`eb40113f8952`](https://github.com/cheminfo/jcamp-data-test/tree/eb40113f89523507839f10dd0ecda4585f2607a1), [MIT](https://github.com/cheminfo/jcamp-data-test/blob/eb40113f89523507839f10dd0ecda4585f2607a1/LICENSE), **download only, not redistributed**. Nanalysis Corp.. Benchtop spectrometer: FIDs in AFFN, one of them a pseudo-2D NTUPLES file.
- **`jcamp-oxford-instruments`** (1H; ci-small). cheminfo (copyright line of the licence): "jcamp-data-test: JCAMP-DX files for testing", [cheminfo/jcamp-data-test](https://github.com/cheminfo/jcamp-data-test) at commit [`eb40113f8952`](https://github.com/cheminfo/jcamp-data-test/tree/eb40113f89523507839f10dd0ecda4585f2607a1), [MIT](https://github.com/cheminfo/jcamp-data-test/blob/eb40113f89523507839f10dd0ecda4585f2607a1/LICENSE), **download only, not redistributed**. Oxford Instruments. Benchtop spectrometer: FID of ethyl crotonate in AFFN, one point per line.
- **`jcamp-jeol-export`** (1H; ci-small). cheminfo (copyright line of the licence): "jcamp-data-test: JCAMP-DX files for testing", [cheminfo/jcamp-data-test](https://github.com/cheminfo/jcamp-data-test) at commit [`eb40113f8952`](https://github.com/cheminfo/jcamp-data-test/tree/eb40113f89523507839f10dd0ecda4585f2607a1), [MIT](https://github.com/cheminfo/jcamp-data-test/blob/eb40113f89523507839f10dd0ecda4585f2607a1/LICENSE), **download only, not redistributed**. Not stated (JEOL spectrometer). JCAMP-DX 5.00 written by the JEOL software itself, not by MestReNova; DIF with DUP.
- **`jcamp-topspin-small`** (13C; ci-small). cheminfo (copyright line of the licence): "jcamp-data-test: JCAMP-DX files for testing", [cheminfo/jcamp-data-test](https://github.com/cheminfo/jcamp-data-test) at commit [`eb40113f8952`](https://github.com/cheminfo/jcamp-data-test/tree/eb40113f89523507839f10dd0ecda4585f2607a1), [MIT](https://github.com/cheminfo/jcamp-data-test/blob/eb40113f89523507839f10dd0ecda4585f2607a1/LICENSE), **download only, not redistributed**. Not stated (Bruker spectrometer). TopSpin 3.7, one of the smallest complete spectra available (9 kB).

### NMRPipe

- **`nmrpipe-ph-domain`** (1H-15N HSQC; ci-small). Chu, Nam; Viennet, Thibault; Cole, Philip; Arthanari, Haribabu; Salguero, Antonieta; Bae, Hwan et al.: "The structural determinants of PH domain-mediated regulation of Akt revealed by segmental labeling", Zenodo 4002744, [doi:10.5061/dryad.0p2ngf1xg](https://doi.org/10.5061/dryad.0p2ngf1xg), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Brigham and Women's Hospital, Boston.
- **`nmrpipe-methyl-ucl`** (1H-13C HMQC (methyl TROSY); ci-small). Hansen, Dennis Flemming: "Solution-State Methyl NMR Spectroscopy of Large Non-Deuterated Proteins Enabled by Deep Neural Networks", Zenodo 10022405, [doi:10.5281/zenodo.10022405](https://doi.org/10.5281/zenodo.10022405), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University College London. 13C in the indirect dimension.
- **`nmrpipe-synuclein-osu`** (1H-15N HSQC). Li, Da-Wei; Hansen, Alexandar L.; Bruschweiler-Li, Lei; Yuan, Chunhua; Bruschweiler, Rafael: "2D NMR HSQC spectra of proteins and mouse urine with peaks picked by DEEP Picker", Zenodo 5155575, [doi:10.5281/zenodo.5155575](https://doi.org/10.5281/zenodo.5155575), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The Ohio State University.
- **`nmrpipe-ubiquitin-hsqc`** (1H-15N HSQC; ci-small). Driscoll, Paul; Thompson, gary; Harris, Richard: "The Ubiquitin NMR Resource - Archive 1 [Backbone Experiments]", Zenodo 14791182, [doi:10.5281/zenodo.14791182](https://doi.org/10.5281/zenodo.14791182), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University College London. hsqc.pip is the 2D time-domain file, hsqc.dat the processed spectrum, hsqc.com the script between them. The original Varian data: varian-ubiquitin-hsqc.
- **`nmrpipe-1d-groningen`** (13C CP (solid state), 1H (solid state); ci-small). Lasorsa, Alessia: "Probing photochemically-induced dynamic transitions by magic-angle-spinning NMR combined with in-situ irradiation. DATA", Zenodo 16746422, [doi:10.5281/zenodo.16746422](https://doi.org/10.5281/zenodo.16746422), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of Groningen. One-dimensional .ft1 files, the smaller one only 10 kB.
- **`nmrpipe-1d-19f-ucl`** (19F; ci-small). Chan, Sammy; Streit, Julian Olivier; Włodarski, Tomasz; Mitropoulou, Alkistis; Cassaignau, Anaïs; Vujkovic Bukvin, Ivana et al.: "NMR dataset - Chan et al, 2026, Structures of protein folding intermediates on the ribosome", Zenodo 19210765, [doi:10.5281/zenodo.19210765](https://doi.org/10.5281/zenodo.19210765), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University College London. One-dimensional time-domain file.

### nmrML

- **`nmrml-hop-ipb`** (1H; ci-small). COSMOS and David Wishart (copyright line of the licence): "nmrML: example files", [nmrML/nmrML](https://github.com/nmrML/nmrML) at commit [`99b854e7dc61`](https://github.com/nmrML/nmrML/tree/99b854e7dc61ca85fcae16a068691dde160fa012), [MIT](https://github.com/nmrML/nmrML/blob/99b854e7dc61ca85fcae16a068691dde160fa012/LICENSE), **download only, not redistributed**. Leibniz Institute of Plant Biochemistry, Halle. Hop extract. The same FID three times: Varian original, nmrML 1.0.rc1, and an older nmrML from before version 1.0 with other element names (cvTerm instead of cvParam). The Varian folder is the judge for both.
- **`nmrml-gaba-bordeaux`** (1H, 13C; ci-small). COSMOS and David Wishart (copyright line of the licence): "nmrML: example files", [nmrML/nmrML](https://github.com/nmrML/nmrML) at commit [`99b854e7dc61`](https://github.com/nmrML/nmrML/tree/99b854e7dc61ca85fcae16a068691dde160fa012), [MIT](https://github.com/nmrML/nmrML/blob/99b854e7dc61ca85fcae16a068691dde160fa012/LICENSE), **download only, not redistributed**. INRA Bordeaux, metabolomics platform (MetaboHUB). Gamma-aminobutyric acid, nmrML 1.0.rc1 next to the Bruker data it was made from.

- **`nmrml-urine-cambridge`** (1H; download only). Reza Salek, Julian Griffin et al.: "A metabolomic study of urinary changes in type 2
  diabetes in human compared to the control group", [MetaboLights MTBLS1](https://www.ebi.ac.uk/metabolights/MTBLS1),
  [terms of use of EMBL-EBI](https://www.ebi.ac.uk/about/terms-of-use/). University of Cambridge.

### NMReDATA

- **`nmredata-eugenol`** (1H, 13C, 2D assignment; ci-small). Stefan Berger, Dieter Sicker: "CLASSICS IN SPECTROSCOPY FOR CASE STUDIES", nmrXiv P22, sample S574, [doi:10.57992/nmrxiv.p22.s574](https://doi.org/10.57992/nmrxiv.p22.s574), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leipzig University, Institute of Analytical Chemistry. Two NMReDATA files of the same compound from different programs, with the 1D Bruker data.
- **`nmredata-flavanone`** (1H, 13C, 2D assignment; ci-small). Yoseph Atilaw, Lois Muiva-Mutisya, Jonathan Bogaerts, Sandra Duffy, Arto Valkonen, Matthias Heydenreich et al.: "PRENYLATED FLAVONOIDS FROM THE ROOTS OF TEPHROISA RHODESICA", nmrXiv P62, sample S435, [doi:10.57992/nmrxiv.p62.s435](https://doi.org/10.57992/nmrxiv.p62.s435), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Uppsala University and University of Nairobi. Exported from MestReNova.
- **`nmredata-benzopyrene`** (1H, 13C, 2D assignment; ci-small). Jeannerat, Damien: "Demo NMR record of benzo[a]pyrene", Zenodo 1146869, [doi:10.5281/zenodo.1146869](https://doi.org/10.5281/zenodo.1146869), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University of Geneva. Demonstration record by one of the authors of the format; the spectra are in sample1.zip of the same Zenodo record.

### mzML

- **`mzml-trigonelline`** (LC-MS/MS; ci-small). Aldholmi, Mohammed; Ahmad, Rizwan; Hago, Salma; Alabdullah, Ali: "Trigonelline LC-MS/MS file", Zenodo 13950130, [doi:10.5281/zenodo.13950130](https://doi.org/10.5281/zenodo.13950130), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Imam Abdulrahman Bin Faisal University, Dammam. Standard of a small molecule, 36 kB.
- **`mzml-sacurine`** (LC-HRMS, negative mode). Thévenot, Etienne A.; Roux, Aurélie; Xu, Ying; Junot, Christophe: "Sacurine toy dataset - 6 samples / 3 QC / 3 Blanks", Zenodo 10130758, [doi:10.5281/zenodo.10130758](https://doi.org/10.5281/zenodo.10130758), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). CEA LIST, Gif-sur-Yvette. Urine metabolomics, 19 MB.
- **`mzml-maize`** (LC-MS/MS (DDA)). López-Castillo, Laura Margarita; González-Leyzaola, Alán; Díaz-Flores Rivera, María Fernanda; Winkler, Robert; Wielsch, Natalie; García-Lara, Silverio: "Modulation of Aleurone Peroxidases in Insect-Resistant Maize Kernels (Zea mays L.; P84C3R) After Mechanical and Insect Damage", Zenodo 3828063, [doi:10.5281/zenodo.3828063](https://doi.org/10.5281/zenodo.3828063), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Tecnologico de Monterrey. 16 MB.

### JCAMP-DX, IR and Raman

- **`ir-furfural-ilmenau`** (ATR-IR, Raman; ci-small). Jonas Jaster; Elias Dressler; Robert Geitner; Gregor Alexander Groß: "Synthesis and Spectroscopic Characterization of Furan-2-Carbaldehyde-d", Zenodo 7849381, [doi:10.5281/zenodo.7849381](https://doi.org/10.5281/zenodo.7849381), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Technische Universität Ilmenau. JASCO, JCAMP-DX 4.24, blank lines between all records.
- **`ir-hydrogel-warsaw`** (FT-IR; ci-small). Piotrowska, Urszula; Orzechowska, Klaudia: "FT-IR Spectroscopy Data for the Project "Preparation of New Hydrogel Nanosystems for Targeted Therapy of Colorectal Cancer"", Zenodo 18009054, [doi:10.5281/zenodo.18009054](https://doi.org/10.5281/zenodo.18009054), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Medical University of Warsaw.
- **`ir-hydrogel-juja`** (FT-IR; ci-small). Madivoli Edwin Shigwenya; Schwarte Justine Veronique; Kareru Patrick Gachoki; Gachanja Anthony Ngure; Fromm Katharina M: "Stimuli Responsive and Antimicrobial Cellulose-Chitosan Hydrogels Containing Polydiacetylene Nanosheets", Zenodo 7500539, [doi:10.5281/zenodo.7500539](https://doi.org/10.5281/zenodo.7500539), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Jomo Kenyatta University of Agriculture and Technology, Juja.

### JCAMP-DX, neither NMR nor IR

- **`thermal-jcamp-mettler`** (thermal analysis; ci-small). Madivoli Edwin Shigwenya; Schwarte Justine Veronique; Kareru Patrick Gachoki; Gachanja Anthony Ngure; Fromm Katharina M: "Stimuli Responsive and Antimicrobial Cellulose-Chitosan Hydrogels Containing Polydiacetylene Nanosheets", Zenodo 7500539, [doi:10.5281/zenodo.7500539](https://doi.org/10.5281/zenodo.7500539), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Jomo Kenyatta University of Agriculture and Technology, Juja. A JCAMP-DX file that is not a spectrum (thermogravimetry): the reader must say so instead of drawing it as one. The file name starts with an exclamation mark.

### Proprietary formats the app only recognises

- **`mnova-ephedrine`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1239, [doi:10.57992/nmrxiv.p120.s1239](https://doi.org/10.57992/nmrxiv.p120.s1239), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. MestReNova document (.mnova): recognised, not read. A JEOL file from the same series is included.
- **`spinsolve-ephedrine`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1240, [doi:10.57992/nmrxiv.p120.s1240](https://doi.org/10.57992/nmrxiv.p120.s1240), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. Magritek Spinsolve folder: recognised, not read; the JCAMP-DX file of the same measurement is jcamp-spinsolve-ephedrine.
- **`mestrec-propanamide`** (1H, 13C, COSY; ci-small). Nils Schlörer: "N-phenylpropanamide (NMRShiftDB Datasets)", nmrXiv P142, sample S1386, [doi:10.57992/nmrxiv.p142.s1386](https://doi.org/10.57992/nmrxiv.p142.s1386), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Friedrich Schiller University Jena, NMR platform. MestReC documents (.mrc): recognised, not read.
- **`acdlabs-atenolol`** (1H; ci-small). Degórska, Oliwia; Zasada, Natalia; Jesionowski, Teofil; Zdarta, Jakub: "Dataset Immobilized lipase in the resolution of racemic atenolol – a possible key to sustainable pharmaceuticals synthesis", Zenodo 20355878, [doi:10.5281/zenodo.20355878](https://doi.org/10.5281/zenodo.20355878), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Not stated (Zenodo record 20355878). ACD/Labs .esp: recognised, not read.
- **`thermo-raw-cobalamin`** (LC-MS/MS (DDA); ci-small). Bannon, Catherine; Mudge, Elizabeth; Bertrand, Erin: "Data From: Shedding light on cobalamin photodegradation in the ocean", Zenodo 10215318, [doi:10.5061/dryad.d51c5b087](https://doi.org/10.5061/dryad.d51c5b087), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). National Research Council Canada. Thermo Fisher .raw: recognised, not read.
