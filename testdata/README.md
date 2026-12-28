# Test data

Real measurements from public repositories, used to test the file readers. The files are **not** stored in this repository.
`manifest.json` names them, `tools/testdata/fetch.py` downloads and checks them.

```sh
export AILSA_DESK_TESTDATA=/some/folder      # outside the checkout, or testdata/cache (ignored by git)
python tools/testdata/fetch.py               # ci-small: 31 datasets, 48 MB
python tools/testdata/fetch.py --subset full # everything: 48 datasets, 358 MB
python tools/testdata/fetch.py --list --subset full
python tools/testdata/fetch.py --verify      # offline check of what is on disk
```

The script needs Python 3.9 or newer and nothing else. Its tests run without a network:
`python -m unittest discover -s tools/testdata`.

## Rules

- Only data under **CC0 1.0** or **CC BY** (3.0 or 4.0). The script asks nmrXiv or Zenodo for the licence before it stores
  anything and stops if the answer is a different one, or none. The list of accepted licences is in the script, so that a
  change to the manifest cannot widen it.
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
| `source`, `url`, `doi`, `license`, `title`, `attribution` | where it comes from, and what CC BY asks us to name |
| `lab` | where it was measured, as far as the deposit says |
| `subsets` | `ci-small` for every CI run, `full` for the complete set |
| `notes` | what is special about the files |
| `files` | `path` below the dataset folder, `size`, `sha256`, and either `url` or `archive` plus `member` (a file inside a ZIP archive) |

## Coverage and gaps

| Format | Datasets | Laboratories |
|---|---:|---:|
| Bruker TopSpin and XWIN-NMR | 8 | 8 |
| Bruker, non-uniformly sampled | 3 | 2 |
| Varian / Agilent VnmrJ | 4 | 4 |
| JEOL .jdf | 7 | 6 |
| JCAMP-DX, NMR | 8 | 8 |
| NMRPipe | 3 | 3 |
| NMReDATA | 3 | 3 |
| mzML | 3 | 3 |
| JCAMP-DX, IR and Raman | 3 | 3 |
| JCAMP-DX, neither NMR nor IR | 1 | 1 |
| Proprietary formats the app only recognises | 5 | 4 |

Not covered, because no file under an accepted licence was found:

- **nmrML.** The real examples known to us are in the format's own repository (MIT licence).
- **UV/Vis as JCAMP-DX.**
- **JCAMP-DX in PAC form.** The NMR files use DIF, SQZ and DUP, or plain AFFN numbers.
- **NMRPipe time-domain files and one-dimensional `.ft1`.**
- **ACD/Labs `.spectrus`.**
- **Varian data with the spectrum processed by VnmrJ** (`phasefile`, `data`). For one Varian dataset the same spectra exist as
  processed JCAMP-DX (`varian-hygrophorone` and `jcamp-hygrophorone`).
- **Big-endian JEOL files.**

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

### Bruker, non-uniformly sampled

- **`bruker-nus-citronellol-raw`** (HSQC-edited (NUS), HMBC (NUS), COSY (NUS), 1H; ci-small). Tu M Ho, Francis Yoshimoto: "Lipase-Catalyzed Acetylation of Racemic Citronellol", nmrXiv P93, sample S837, [doi:10.57992/nmrxiv.p93.s837](https://doi.org/10.57992/nmrxiv.p93.s837), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The University of Texas at San Antonio, Department of Chemistry. 25 % non-uniform sampling, raw data and nuslist only: must be recognised and named, there is no processed spectrum to fall back to.
- **`bruker-nus-citronellol-ft`** (HSQC-edited (NUS), COSY (NUS), 1H). Francis Yoshimoto, Tu M Ho: "Fourier Transformed NMR Data LIPASE CATALYZED ACETYLATION OF CITRONELLOL", nmrXiv P96, sample S849, [doi:10.57992/nmrxiv.p96.s849](https://doi.org/10.57992/nmrxiv.p96.s849), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The University of Texas at San Antonio, Department of Chemistry. The same measurements as bruker-nus-citronellol-raw together with the spectra TopSpin reconstructed.
- **`bruker-nus-isoflavone`** (1H, 13C, COSY, HSQC-edited (NUS), HMBC (NUS)). Serhat Sezai Çiçek, Mayra Galarza Pérez, Arlette Wenzel-Storjohann, Roberto M Bezerra, Jorge F O Segovia, Ulrich Girreser et al.: "Antimicrobial Prenylated Isoflavones from the Leaves of the Amazonian Medicinal Plant Vatairea guianensis Aubl.", nmrXiv P55, sample S287, [doi:10.57992/nmrxiv.p55.s287](https://doi.org/10.57992/nmrxiv.p55.s287), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Kiel University, Department of Pharmaceutical Biology. 50 % and 75 % sampling, processed spectra included; the UDEFT 13C has only 14060 points.

### Varian / Agilent VnmrJ

- **`varian-hygrophorone`** (1H, 13C, DEPT; ci-small). Ludger A Wessjohann, Toni Ditfe, Norbert Arnold, Bernhard Westermann, Haider Sultani, Eileen Bette: "Synthesis and biological evaluation of highly potent fungicidal deoxy-Hygrophorones", nmrXiv P57, sample S329, [doi:10.57992/nmrxiv.p57.s329](https://doi.org/10.57992/nmrxiv.p57.s329), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leibniz Institute of Plant Biochemistry, Halle. VnmrJ folders <name>.fid. The same spectra as processed JCAMP-DX: jcamp-hygrophorone.
- **`varian-abienol`** (1H, 13C; ci-small). Sean Johnson: "Sean Johnson (NMRShiftDB datasets)", nmrXiv P75, sample S610, [doi:10.57992/nmrxiv.p75.s610](https://doi.org/10.57992/nmrxiv.p75.s610), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). S. Johnson, Michigan State University. Folders are numbered and lack the .fid suffix; an NMReDATA file with the assignment is included.
- **`varian-ephedrine-400`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1242, [doi:10.57992/nmrxiv.p120.s1242](https://doi.org/10.57992/nmrxiv.p120.s1242), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. 400 MHz; folder names contain spaces.
- **`varian-coprisamide-2d`** (1H, 13C, gCOSY, gHSQCAD, gHMBCAD, NOESY). Wenli Li, Zirong Deng, Yangang Wang, Fang Wang, Jiacheng Tian, Siyu Liu: "Expanding the chemical space of cinnamoyl-containing nonribosomal peptides via combinatorial biosynthesis", nmrXiv P218, sample S2788, [doi:10.57992/nmrxiv.p218.s2788](https://doi.org/10.57992/nmrxiv.p218.s2788), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Not stated (nmrXiv project P218, J. Nat. Prod. 2026). Full 2D set in VnmrJ format. The hypercomplex 2D experiments are arrays over phase.

### JEOL .jdf

- **`jeol-limonene`** (1H (quantitative), 13C, COSY, HSQC, HMBC). Jonathan Bisson, Seon Beom Kim, David C Lankin, Prabhakar S Achanta, Shao-Nong Chen, Charlotte Simmler et al.: "CENAPTNMR", nmrXiv P33, sample S200, [doi:10.57992/nmrxiv.p33.s200](https://doi.org/10.57992/nmrxiv.p33.s200), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). University of Illinois Chicago, Center for Natural Product Technologies (CENAPT). Each experiment twice: .jdf as recorded and a processed JCAMP-DX export. HSQC and HMBC were recorded with 25 % non-uniform sampling; the schedule sits in the list section of the .jdf file. The HSQC is multiplicity-edited.
- **`jeol-quercetin-cosy`** (COSY). Jonathan Bisson, Seon Beom Kim, David C Lankin, Prabhakar S Achanta, Shao-Nong Chen, Charlotte Simmler et al.: "CENAPTNMR", nmrXiv P33, sample S203, [doi:10.57992/nmrxiv.p33.s203](https://doi.org/10.57992/nmrxiv.p33.s203), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). University of Illinois Chicago, Center for Natural Product Technologies (CENAPT). Two-dimensional .jdf in single precision (data type 1); all other JEOL files here are double precision.
- **`jeol-synthesis-soongsil`** (1H, 13C, COSY, NOESY). Jinju Kim, Seunghyeon Hwang, Ji Soo Kang, Taegwan Kim, Jonghoon Kim: "KJJ NPI Synth", nmrXiv P161, sample S1641, [doi:10.57992/nmrxiv.p161.s1641](https://doi.org/10.57992/nmrxiv.p161.s1641), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Soongsil University, Seoul, Department of Chemistry. 1D and 2D .jdf.
- **`jeol-ephedrine-500`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1243, [doi:10.57992/nmrxiv.p120.s1243](https://doi.org/10.57992/nmrxiv.p120.s1243), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. 500 MHz .jdf plus processed spectra as JCAMP-DX.
- **`jeol-siloxane-29si`** (29Si). Jay Baltisberger, Diana Omecinsky, Anes Kovacevic: "ADIABATIC INVERSION HAHN ECHO", nmrXiv P102, sample S908, [doi:10.57992/nmrxiv.p102.s908](https://doi.org/10.57992/nmrxiv.p102.s908), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Wacker Chemical Corporation, Ann Arbor, and Berea College. 29Si with home-made pulse sequences.
- **`jeol-malonate`** (1H; ci-small). Rzepa, Henry: "Ethyl (2-phenylpropan-2-yl) malonate", Zenodo 3722793, [doi:10.14469/hpc/6468](https://doi.org/10.14469/hpc/6468), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Imperial College London, Department of Chemistry. The same 1H spectrum as .jdf, as JCAMP-DX and as MestReNova document.
- **`jeol-dept-samara`** (1H, DEPT-135; ci-small). Leonova Marina; Baimuratov Marat; Klimochkin Yuri: "Primary NMR data", Zenodo 5223412, [doi:10.5281/zenodo.5223412](https://doi.org/10.5281/zenodo.5223412), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Samara State Technical University. 1H and DEPT-135 of one compound.

### JCAMP-DX, NMR

- **`jcamp-ethylbenzene`** (1H, COSY, HSQC, HMBC). Luc Patiny: "Ethylbenzene (NMRium)", nmrXiv P4, sample S37, [doi:10.57992/nmrxiv.p4.s37](https://doi.org/10.57992/nmrxiv.p4.s37), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). EPFL, Institute of Chemical Sciences and Engineering. TopSpin export, 2D as NTUPLES, DIF/DUP compression.
- **`jcamp-aspirin`** (1H, 13C, COSY, HMQC, HMBC). Klaus-Peter Zeller, Hans-Ullrich Siehl, Stefan Berger, Elena Jose, Nils Schlörer, Katrin Steinke: "Cheminfo NMR Dataset 1", nmrXiv P10, sample S56, [doi:10.57992/nmrxiv.p10.s56](https://doi.org/10.57992/nmrxiv.p10.s56), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leipzig, Tübingen and Ulm universities (cheminfo collection). Free induction decays and spectra, 1D and 2D (NTUPLES), DIF/DUP; the 2D spectra are LINK files with the FID and the spectrum in one file.
- **`jcamp-hygrophorone`** (1H, 13C; ci-small). Ludger A Wessjohann, Toni Ditfe, Norbert Arnold, Bernhard Westermann, Haider Sultani, Eileen Bette: "Synthesis and biological evaluation of highly potent fungicidal deoxy-Hygrophorones", nmrXiv P57, sample S324, [doi:10.57992/nmrxiv.p57.s324](https://doi.org/10.57992/nmrxiv.p57.s324), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Leibniz Institute of Plant Biochemistry, Halle. MestReNova export with nested LINK blocks: structure, peak assignments, peak tables and two spectra (1H and 13C) in one file of 17 blocks. Same compound as varian-hygrophorone.
- **`jcamp-spinsolve-ephedrine`** (1H; ci-small). Yu Tang: "Open Digital Reference Materials Unchain Controlled Substance Analysis", nmrXiv P120, sample S1240, [doi:10.57992/nmrxiv.p120.s1240](https://doi.org/10.57992/nmrxiv.p120.s1240), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Zhejiang University, Hangzhou. FID as NTUPLES from a benchtop Magritek Spinsolve, uncompressed AFFN with decimals.
- **`jcamp-spinworks-galactose`** (1H). Nils Schlörer: "alpha-D-Galactopyranoside (NMRShiftDB Datasets)", nmrXiv P138, sample S1382, [doi:10.57992/nmrxiv.p138.s1382](https://doi.org/10.57992/nmrxiv.p138.s1382), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Friedrich Schiller University Jena, NMR platform. SpinWorks export (AFFN) next to the Bruker data it was made from.
- **`jcamp-hsqc-imperial`** (HSQC; ci-small). Rzepa, Henry S.: "NMR data for Bis(ethanol) bis(4-benzoyl-1-(4-methoxybenzyl)-1H-pyrazol-5-olate)magnesium (17). 1H, 13C, HSQC", Zenodo 10800686, [doi:10.5281/zenodo.10800686](https://doi.org/10.5281/zenodo.10800686), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Imperial College London, Department of Chemistry. Small 2D NTUPLES file.
- **`jcamp-menthol-nmrprocess`** (1H; ci-small). Jeannerat, Damien: "Chemistry data identification report", Zenodo 5374178, [doi:10.5281/zenodo.5374178](https://doi.org/10.5281/zenodo.5374178), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). NMRprocess.ch (D. Jeannerat).
- **`jcamp-furfural-ilmenau`** (1H, 13C, 2H, COSY, HETCOR). Jonas Jaster; Elias Dressler; Robert Geitner; Gregor Alexander Groß: "Synthesis and Spectroscopic Characterization of Furan-2-Carbaldehyde-d", Zenodo 7849381, [doi:10.5281/zenodo.7849381](https://doi.org/10.5281/zenodo.7849381), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Technische Universität Ilmenau. Includes deuterium and a 13C-detected HETCOR, where the direct dimension is 13C.

### NMRPipe

- **`nmrpipe-ph-domain`** (1H-15N HSQC; ci-small). Chu, Nam; Viennet, Thibault; Cole, Philip; Arthanari, Haribabu; Salguero, Antonieta; Bae, Hwan et al.: "The structural determinants of PH domain-mediated regulation of Akt revealed by segmental labeling", Zenodo 4002744, [doi:10.5061/dryad.0p2ngf1xg](https://doi.org/10.5061/dryad.0p2ngf1xg), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Brigham and Women's Hospital, Boston.
- **`nmrpipe-methyl-ucl`** (1H-13C HMQC (methyl TROSY); ci-small). Hansen, Dennis Flemming: "Solution-State Methyl NMR Spectroscopy of Large Non-Deuterated Proteins Enabled by Deep Neural Networks", Zenodo 10022405, [doi:10.5281/zenodo.10022405](https://doi.org/10.5281/zenodo.10022405), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). University College London. 13C in the indirect dimension.
- **`nmrpipe-synuclein-osu`** (1H-15N HSQC). Li, Da-Wei; Hansen, Alexandar L.; Bruschweiler-Li, Lei; Yuan, Chunhua; Bruschweiler, Rafael: "2D NMR HSQC spectra of proteins and mouse urine with peaks picked by DEEP Picker", Zenodo 5155575, [doi:10.5281/zenodo.5155575](https://doi.org/10.5281/zenodo.5155575), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The Ohio State University.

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
