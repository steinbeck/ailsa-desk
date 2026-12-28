# Surge 2.0 with nauty 2.9.3

Surge lists all constitutional isomers of a molecular formula. It knows nothing about spectra.

|  | Surge | nauty and Traces |
|---|---|---|
| Authors | Brendan D. McKay, Mehmet Aziz Yirik, Christoph Steinbeck | Brendan D. McKay, Adolfo Piperno and others |
| Source | <https://github.com/StructureGenerator/surge>, tag `v2.0`, commit `3f8ad4c9ce96f6eef22ff5f25c30bfbdacc09911` | <https://users.cecs.anu.edu.au/~bdm/nauty/nauty2_9_3.tar.gz> |
| SHA-256 | `d06144420b8586e9cc733a86f344b4ed2631ea457c6e62922adead3de2c53d14` | `9fc4edae04f88a0f5883985be3b39cf7f898fd6cc96e96b9ee25452743cc1b5b` |
| Licence | Apache-2.0 (file `COPYRIGHT`) | Apache-2.0 (file `COPYRIGHT`; since version 2.6) |
| Changes | none | none |

The planarity code in both packages belongs to the Magma project and is under the same licence. To pass on: the text of
the Apache licence and both `COPYRIGHT` files; the engine archives have them in `licenses/`.

The build leaves out zlib, so the option `-z` (compressed output) is not available. It uses no processor-specific
instructions (`-march=native` in the upstream Makefile), so that the program runs on every x86-64 or arm64 machine. The
pinned versions and the flags are in `third_party/engines.lock.json` and `tools/engines/engines.py`; on Windows the two files
of `third_party/windows-compat/` are linked in, as for LSD.
