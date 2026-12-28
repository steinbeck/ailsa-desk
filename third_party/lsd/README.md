# LSD 3.5.3

LSD (Logic for Structure Determination) by Jean-Marc Nuzillard, CNRS and University of Reims, generates all
constitutions that fit atom types and 2D NMR correlations. Ailsa-Desk starts it as a separate program and talks to it
through files and the command line only.

|  |  |
|---|---|
| Home page | <https://nuzillard.github.io/LSD/> |
| Source | <https://github.com/nuzillard/LSD>, file `LSD-3.5.3.tar.gz`, commit `d75f1842573c98fe0aa34d05cfb5dc5af3b47a0b` |
| SHA-256 | `31cb9a11224f70487eae12f0e5fb062b081a939f38f4c21f35b1ef7ba3d26223` |
| Licence | GNU General Public License, version 2 or (at your option) any later version |
| Changes | none |

Contained in LSD: the InChI software 1.01 of IUPAC (`LsdSrc/Inchizer`), used to recognise duplicates. The file headers
name no licence; InChI releases of that time were published under the LGPL 2.1, which allows use under the GPL (LGPL 2.1,
section 3).

## How the programs are built

The source is compiled as it is. There is no patch. `tools/engines/engines.py` calls the C compiler directly, for
macOS and Linux with the equivalent of the following lines, run where the unpacked source folder is `$LSD_SOURCE`:

```sh
cd "$LSD_SOURCE"
flags="-std=gnu89 -O2 -fwrapv -fno-strict-aliasing -ffp-contract=off -w"
cc $flags -o lsd $(ls LsdSrc/*.c LsdSrc/Uniciter/*.c LsdSrc/Inchizer/*.c | grep -v demo.c) -lm
cc $flags -o outlsd OutlsdSrc/outlsd.c OutlsdSrc/smiles.c OutlsdSrc/jacobi.c OutlsdSrc/matutil.c -lm
printf 'MULT 1 C 3 3\nMULT 2 C 3 2\nMULT 3 O 3 1\nHSQC 1 1\nHSQC 2 2\nBOND 1 2\nEXIT\n' > ethanol.lsd
./lsd ethanol.lsd || test $? -eq 1   # 1 means: finished, solutions found
test "$(./outlsd 5 < ethanol.sol)" = CCO
```

Why these flags: upstream compiles without optimisation. With `-O2` LSD is about twice as fast and writes the same bytes.
`-std=gnu89` accepts the older C style on new compilers. `-fwrapv` and `-fno-strict-aliasing` keep the optimiser from
building on two spots of undefined behaviour in the source (a signed shift, an array index past the inner bound).

| Target | Compiler | Remarks |
|---|---|---|
| `macos-arm64` | Apple clang | runs on macOS 11 or later, needs only `libSystem` |
| `linux-x86_64` | GCC 10 in the pinned manylinux2014 container | needs glibc 2.17 or later (2012) and nothing else |
| `windows-x86_64` | pinned MinGW-w64 GCC 16, UCRT, static | needs only libraries of Windows 10 or later, no Cygwin |

The Windows programs additionally contain the two small files in `third_party/windows-compat/` (MIT): a manifest that
makes UTF-8 the code page for file names, and a start-up function that switches all streams to binary mode. With them
the Windows programs read and write the same bytes as the others.

To rebuild for the machine at hand, from a checkout of Ailsa-Desk or from the folder `recipe/` of the source archive:

```
tools/engines/build.sh <macos-arm64|windows-x86_64|linux-x86_64>
```

It needs Python 3.9 and a compiler on macOS, Docker on Linux, and Git Bash with 7-Zip on Windows.

## Distribution together with Ailsa-Desk

Ailsa-Desk itself is under the MIT licence, LSD stays under the GPL. Shipping both in one installer is what section 2 of
the GPL v2 calls mere aggregation: "mere aggregation of another work not based on the Program with the Program [...] on a
volume of a storage or distribution medium does not bring the other work under the scope of this License". The two are
separate programs that communicate through files, command-line arguments and an exit code; the FSF describes exactly these
as normal between separate programs (<https://www.gnu.org/licenses/old-licenses/gpl-2.0-faq.html#MereAggregation>). This
holds as long as no LSD code is linked into, copied into or translated for the application.

Every release that contains `lsd` or `outlsd` must come with:

1. the licence text, `licenses/LSD-GPL-2.0.txt` in the engine archive (sections 1 and 3);
2. the complete corresponding source, `lsd-3.5.3-corresponding-source.tar.gz`, offered for download in the same place as
   the installers. It holds the unchanged upstream archive, the Windows additions and the build scripts (section 3(a) and
   the last paragraph of section 3). A link to the upstream repository alone is not enough;
3. a visible notice, in the application and in the documentation, that LSD is included, who wrote it, that it is under
   the GPL without warranty, and where the source is (section 1);
4. on Windows, `licenses/mingw-w64-runtime.txt`, the notices of the start-up code that the compiler links in. We follow
   the usual reading that this code belongs to the compiler, whose source section 3 does not ask for; `SOURCES.json` names
   the exact compiler archive with address and checksum.

No term of the installer or of the application may restrict what the GPL allows for LSD (section 6), and LSD must remain a
replaceable file of its own, so that a user can put a modified build in its place.
