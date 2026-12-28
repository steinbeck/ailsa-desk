#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Check LSD, outlsd and Surge on this machine and record what they do.

    check_engines.py --bin FOLDER --results FILE      run all checks, compare with expected/
    check_engines.py --bin FOLDER --write-expected    rewrite expected/ (only from the upstream build, see README)

The results file has two parts: "facts" must be the same on every system (compare_results.py checks that),
"measured" holds times and sizes that differ. Needs RDKit for canonical SMILES.
"""
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from collections import Counter
from pathlib import Path

from rdkit import Chem, RDLogger

RDLogger.DisableLog("rdApp.*")
HERE = Path(__file__).resolve().parent
CASES = json.loads((HERE / "cases.json").read_text(encoding="utf-8"))
WINDOWS = os.name == "nt"
EXE = ".exe" if WINDOWS else ""
ERROR = 255 if not WINDOWS else 4294967295  # exit(-1)
NOT_A_FILE = "outlsd: This is not a file for OUTLSD."

RING3 = "SSTR S1 A (1 2 3) (0 1 2)\nSSTR S2 A (1 2 3) (0 1 2)\nSSTR S3 A (1 2 3) (0 1 2)\nLINK S1 S2\nLINK S2 S3\nLINK S3 S1\n"
RING4 = (
    "SSTR S1 A (1 2 3) (0 1 2)\nSSTR S2 A (1 2 3) (0 1 2)\nSSTR S3 A (1 2 3) (0 1 2)\nSSTR S4 A (1 2 3) (0 1 2)\n"
    "LINK S1 S2\nLINK S2 S3\nLINK S3 S4\nLINK S4 S1\n"
)
ETHANOL = "MULT 1 C 3 3\nMULT 2 C 3 2\nMULT 3 O 3 1\nHSQC 1 1\nHSQC 2 2\nBOND 1 2\n"


def canonical(smiles):
    molecule = Chem.MolFromSmiles(smiles)
    return Chem.MolToSmiles(molecule) if molecule else None


def digest(data):
    return hashlib.sha256(data if isinstance(data, bytes) else data.encode()).hexdigest()


class Checks:
    def __init__(self, folder):
        self.lsd, self.outlsd, self.surge = (folder / f"{name}{EXE}" for name in ("lsd", "outlsd", "surge"))
        self.skeletons = folder.parent / "share/lsd/Filters"
        self.facts, self.measured, self.failures = {}, {}, []

    def expect(self, name, value, wanted):
        """Record a fact and compare it with the documented value."""
        self.facts[name] = value
        good = value == wanted
        print(("ok    " if good else "FAIL  ") + name + ("" if good else f": {value!r}, expected {wanted!r}"), flush=True)
        if not good:
            self.failures.append(name)
        return good

    def note(self, name, value):
        self.measured[name] = value
        print(f"      {name}: {value}", flush=True)

    # -- running the programs --------------------------------------------------------------------------------------

    def run_lsd(self, folder, argument, timeout=120):
        return subprocess.run([str(self.lsd), str(argument)], cwd=folder, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)

    def start_lsd(self, folder, argument, **options):
        """Start LSD with its output in files, so that a full pipe can never hold it up."""
        with open(folder / "out.txt", "wb") as out, open(folder / "err.txt", "wb") as err:
            return subprocess.Popen([str(self.lsd), str(argument)], cwd=folder, stdin=subprocess.DEVNULL,
                                    stdout=out, stderr=err, **options)

    def run_outlsd(self, solution_file, mode="5", timeout=300):
        with open(solution_file, "rb") as handle:
            return subprocess.run([str(self.outlsd), str(mode)], stdin=handle, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, timeout=timeout)

    def smiles(self, solution_file):
        reply = self.run_outlsd(solution_file)
        text = reply.stdout.decode("ascii")
        return [] if text.strip() == NOT_A_FILE else text.split()

    # -- known molecules ------------------------------------------------------------------------------------------

    def known_molecules(self, folder, write):
        found = {}
        for name, case in CASES.items():
            shutil.copy(HERE / "lsd" / f"{name}.lsd", folder)
            reply = self.run_lsd(folder, f"{name}.lsd")
            solution_file = folder / f"{name}.sol"
            smiles = self.smiles(solution_file)
            structures = sorted({canonical(s) or f"unreadable {s}" for s in smiles})
            found[name] = set(structures)
            expected_file = HERE / "expected" / f"{name}.smi"
            if write:
                expected_file.write_text("".join(f"{s}\n" for s in structures), encoding="ascii", newline="\n")
            expected = expected_file.read_text(encoding="ascii").split()
            self.expect(f"{name}: return code", reply.returncode, case["return_code"])
            self.expect(f"{name}: status line", self.status(reply.stderr, case["return_code"]), case["status"])
            number = int(case["status"].split()[0]) if case["return_code"] else 0
            self.expect(f"{name}: solncounter", (folder / "solncounter").read_bytes().decode(), f"{number}\n")
            self.expect(f"{name}: lines of SMILES", len(smiles), number)
            self.expect(f"{name}: distinct structures", digest("\n".join(structures)), digest("\n".join(expected)))
            self.facts[f"{name}: solution file"] = digest(solution_file.read_bytes().replace(b"\r\n", b"\n"))
            if case["truth"]:
                self.expect(f"{name}: contains the known structure", canonical(case["truth"]) in found[name], True)
        return found

    @staticmethod
    def status(stderr, return_code=1):
        """The line that tells how the run ended (the last one, or "No solution found." before LSD's advice)."""
        lines = stderr.decode("utf-8", "replace").splitlines()
        if return_code == 0 and "No solution found." in lines:
            return "No solution found."
        return lines[-1] if lines else ""

    # -- filters and paths ----------------------------------------------------------------------------------------

    def ring_filter(self, base, unfiltered):
        """DEFF/FEXP with the fragment files in a folder with a space and an umlaut in its name.

        The name also has a Polish and a Greek letter: no old Windows code page holds all three, so
        this only works if the programs really use UTF-8."""
        name = "Pr\u00fcf ordner \u0141\u03b2"
        folder = base / name
        folder.mkdir()
        (folder / "ring 3.txt").write_text(RING3, newline="\n")
        (folder / "ring 4.txt").write_text(RING4.replace("\n", "\r\n"), newline="")
        text = (HERE / "lsd/carvone.lsd").read_text(encoding="utf-8")
        wanted = sorted(
            s for s in unfiltered
            if not any(len(ring) < 5 for ring in Chem.GetSymmSSSR(Chem.MolFromSmiles(s)))
        )
        places = {
            "relative": (base, f"{name}/"),
            "relative to a working folder with an umlaut": (folder, ""),
            "absolute": (base, folder.as_posix() + "/"),
        }
        if WINDOWS:
            places["absolute with backslashes"] = (base, str(folder) + "\\")
        for label, (working, prefix) in places.items():
            head = f'DEFF F1 "{prefix}ring 3.txt"\nDEFF F2 "{prefix}ring 4.txt"\nFEXP "NOT F1 AND NOT F2"\n'
            source = working / "gefiltert \u00e4\u0142.lsd"
            source.write_text(head + text, encoding="utf-8", newline="\n")
            reply = self.run_lsd(working, source.name)
            structures = sorted({canonical(s) for s in self.smiles(source.with_suffix(".sol"))})
            good = reply.returncode == 1 and structures == wanted
            if label.endswith("backslashes"):
                self.note(f"filter path {label}", good)
                if not good:
                    self.failures.append(label)
            else:
                self.expect(f"filter path {label}: exactly the isomers without small rings", good, True)
        self.facts["ring filter: distinct structures"] = [len(unfiltered), len(wanted)]

        no_bond = base / "one-atom.txt"
        no_bond.write_text("SSTR S1 Cl 3 0\n")
        (base / "one-atom.lsd").write_text('DEFF F1 "one-atom.txt"\nFEXP "F1"\n' + ETHANOL, newline="\n")
        self.expect("a fragment without LINK matches every structure, even with an absent element",
                    self.run_lsd(base, "one-atom.lsd").returncode, 1)

    def skeleton_library(self, base):
        """SKEL with PATH pointing to the library in the engine archive: camphor is a bornane, not a pinane."""
        if not self.skeletons.exists():
            print("no skeleton library next to this folder, its check is skipped")
            return
        text = (HERE / "lsd/camphor.lsd").read_text(encoding="utf-8")
        for name, code in (("BORNANE", 1), ("PINANE", 0)):
            head = f'PATH "{self.skeletons.as_posix()}"\nSKEL F1 "{name}"\nFEXP "F1"\n'
            (base / "skeleton.lsd").write_text(head + text, encoding="utf-8", newline="\n")
            self.expect(f"SKEL {name} on camphor: return code", self.run_lsd(base, "skeleton.lsd").returncode, code)

    def paths(self, base):
        folder = base / "paths"
        elsewhere = base / "elsewhere"
        folder.mkdir()
        elsewhere.mkdir()
        source = folder / "eth\u00e4nol.lsd"
        source.write_text(ETHANOL, newline="\n")
        self.run_lsd(elsewhere, source)
        self.expect("absolute input path: files next to the input", sorted(p.name for p in folder.iterdir() if p != source),
                    ["eth\u00e4nol.sol"])
        self.expect("absolute input path: files in the working folder", [p.name for p in elsewhere.iterdir()], ["solncounter"])
        first = source.with_suffix(".sol").read_bytes().decode("utf-8").splitlines()[0]
        self.expect("first line of a solution file", first.replace(str(source), "<input>"), "# From file: <input>.")

        counter, stop = folder / "z\u00e4hler", folder / "halt \u00e4"
        source.write_text(f'COUF "{counter.as_posix()}"\nSTOF "{stop.as_posix()}"\n' + ETHANOL, encoding="utf-8", newline="\n")
        self.run_lsd(folder, source.name)
        self.expect("COUF with an absolute path", counter.exists() and counter.read_text(), "1\n")
        stop.touch()
        self.expect("STOF: a stop file left over from before", self.status(self.run_lsd(folder, source.name).stderr)
                    .replace(stop.as_posix(), "<stop file>"), "Please remove the <stop file> file.")

        length = 0
        deep = base
        while len(str(deep)) < 300:
            deep = deep / ("d" * 40)
        try:
            deep.mkdir(parents=True)
            (deep / "long.lsd").write_text(ETHANOL, newline="\n")
            self.run_lsd(base, deep / "long.lsd")
            length = len(str(deep)) if (deep / "long.sol").exists() else 0
        except OSError as problem:
            self.note("path of 300 characters", f"cannot be created here: {problem.__class__.__name__}")
        self.note("path longer than 300 characters works", bool(length))

    # -- errors ---------------------------------------------------------------------------------------------------

    def errors(self, base):
        folder = base / "errors"
        folder.mkdir()
        open_ethanol = ETHANOL.replace("BOND 1 2\n", "")
        wrong = {
            "unknown command": ("MULT 1 C 3 3\nFORM C2H6O\n", ["error 102 - 2 commands read", "Unknown command name: FORM"]),
            "odd valence sum": ("MULT 1 C 3 3\nMULT 2 O 3 0\n", ["error 391 - 2 commands read", "Odd total sum of valences (is 9)."]),
            "missing fragment file": (ETHANOL + 'DEFF F1 "none"\nFEXP "F1"\n',
                                      ["error 401 - 7 commands read", "Cannot open file none that defines fragment F1."]),
            "byte order mark": ("\ufeff" + ETHANOL, ["error 100 - 0 commands read", "Bad first character in command name."]),
            "no molecule": ("; nothing\n", ["error 199 - 0 commands read", "Try again, but this time with a molecule!"]),
            "atom number 100": ("MULT 100 C 3 3\n", ["error 211 - 1 commands read", "The atom indexes are limited to 99 (is 100)."]),
            "301 commands": (ETHANOL + "BRUL 1\n" * 295, ["error 117 - 300 commands read", "The number of commands is limited to 300."]),
            "list number 20": (ETHANOL + "LIST L20 1\nEXIT\n", ["error 112 - 7 commands read", "List index 20 is too high."]),
            "forced fragments": (ETHANOL.replace("BOND 1 2", "BOND 1 3"),
                                 ["error 420 - 6 commands read", "Attempting to bind atoms 1 and 3 leads to non-connected solutions."]),
            # Contradictions: the input is well formed and has no solution. The app relies on these numbers.
            "two lengths for the same atoms": (open_ethanol + "HMBC 2 1 3 3\nCOSY 2 1\n",
                ["error 258 - 6 commands read", "Correlation H-2 H-1 [3-3] is already defined with conflicting coupling path lengths."]),
            "correlation against a bond": (ETHANOL + "HMBC 2 1 3 3\nEXIT\n",
                ["error 259 - 7 commands read", "Correlation 2 H-1 [3-3] is conflicting with bond 1-2."]),
            "correlation against two bonds": (ETHANOL + "BOND 2 3\nHMBC 3 1 4 4\nELIM 1 4\n",
                ["error 290 - 8 commands read", "Correlation 3 H-1 [4-4] is not valid because 1 and 3 are separated by two bonds."]),
            "too many neighbours": (ETHANOL + "BOND 1 3\n",
                ["error 283 - 7 commands read",
                 "Attempting to bind atoms 1 and 3 but 1 has already reached the maximum number of neighbors (is 1)."]),
            "a rule for more neighbours than there are": (ETHANOL + "LIST L1 2 3\nPROP 1 2 L1\n",
                ["error 331 - 8 commands read", "The requested number of neighbors (2) in the PROP command of atom 1 and "
                 "list L1 is not compatible with the exact number of neighbors (1)."]),
            "a rule for other neighbours": (ETHANOL + "LIST L1 3\nPROP 1 1 L1\n",
                ["error 340 - 6 commands read", "Cannot bind atoms 1 and 2."]),
            "one sp2 atom": ("MULT 1 C 2 2\nMULT 2 C 3 3\nMULT 3 C 3 2\n",
                ["error 390 - 3 commands read", "Odd number of sp2 atoms (is 1)."]),
            # No contradiction: LSD does not take this range, although protons three bonds apart satisfy it.
            "COSY from two bonds": (ETHANOL + "COSY 1 2 2 3\n",
                ["error 242 - 7 commands read", "Minimal coupling path length of a COSY correlation cannot be 2."]),
        }
        # Found after reading, when the counter is there already.
        later = ["odd valence sum", "two lengths for the same atoms", "correlation against a bond",
                 "correlation against two bonds", "one sp2 atom"]
        for name, (text, lines) in wrong.items():
            (folder / "wrong.lsd").write_text(text, encoding="utf-8", newline="\n")
            (folder / "solncounter").unlink(missing_ok=True)
            reply = self.run_lsd(folder, "wrong.lsd")
            self.expect(f"error, {name}: first lines of stdout", reply.stdout.decode("utf-8").splitlines()[:2], lines)
            self.expect(f"error, {name}: returns -1", reply.returncode == ERROR, True)
            counter = folder / "solncounter"
            self.expect(f"error, {name}: solncounter", counter.exists() and counter.read_text(), "0\n" if name in later else False)
            outcome = self.run_outlsd(folder / "wrong.sol")
            self.expect(f"error, {name}: outlsd refuses the file", [outcome.returncode, outcome.stdout.decode().strip()], [1, NOT_A_FILE])
        reply = self.run_lsd(folder, "missing.lsd")
        self.expect("missing input: returns -1, message on stdout", [reply.returncode == ERROR, reply.stdout.decode()],
                    [True, "Cannot open file: missing.lsd\n"])

        (folder / "hash.lsd").write_text("; rank #1\n" + ETHANOL, newline="\n")
        self.expect("a # in a comment: LSD solves", self.run_lsd(folder, "hash.lsd").returncode, 1)
        outcome = self.run_outlsd(folder / "hash.sol")
        self.expect("a # in a comment: outlsd refuses the file", [outcome.returncode, outcome.stdout.decode().strip()], [1, NOT_A_FILE])

        (folder / "list.lsd").write_text(ETHANOL + "MAXT 1\nLIST L1 1 2\n", newline="\n")
        try:
            self.run_lsd(folder, "list.lsd", timeout=4)
            hangs = False
        except subprocess.TimeoutExpired:
            hangs = True
        self.expect("LIST as the last command without EXIT never ends", hangs, True)
        (folder / "list.lsd").write_text(ETHANOL + "MAXT 1\nLIST L1 1 2\nEXIT\n", newline="\n")
        self.expect("LIST followed by EXIT", self.run_lsd(folder, "list.lsd").returncode, 1)

    # -- traps ------------------------------------------------------------------------------------------------------

    def traps(self, base):
        """Well-formed inputs whose answer is incomplete or too strict. The app writes its input so that they cannot occur; if LSD changes
        here, `crates/case-engine/src/lsd/input.rs` can do without."""
        folder = base / "traps"
        folder.mkdir()
        # CH3, CH2, CH2, two ether oxygens, CH3.
        ether = ("MULT 1 C 3 3\nMULT 2 C 3 2\nMULT 3 C 3 2\nMULT 4 O 3 0\nMULT 5 O 3 0\nMULT 6 C 3 3\nHSQC 1 1\nDUPL 1\n")
        first, second = "LIST L1 4\nPROP 1 1 L1\n", "LIST L1 5\nPROP 1 1 L1\n"
        nothing = "HMBC 5 1 2 7\nELIM 1 7\n"
        (folder / "forbidden").write_text("SSTR S1 C 3 1\nSSTR S2 C (2 3) (0 1 2 3)\nLINK S1 S2\nASGN S1 2\n", newline="\n")
        cases = {
            "C1 has O4": (first, 6),
            "C1 has O5, an equal atom: nothing is found": (second, 0),
            "C1 has O5, told apart by a correlation that says nothing": (nothing + second, 6),
            "nothing said": ("", 13),
            "a forbidden fragment with a CH as atom 2, which is a CH2, forbids its bonds to carbon":
                ('DEFF F1 "forbidden"\nFEXP "NOT F1"\n', 3),
        }
        for name, (text, count) in cases.items():
            (folder / "trap.lsd").write_text(ether + text + "EXIT\n", newline="\n")
            closing = self.run_lsd(folder, "trap.lsd").stderr.decode("utf-8")
            found = 0 if "No solution found." in closing else int(re.search(r"(\d+) solutions? found", closing).group(1))
            self.expect(f"trap, {name}: solutions", found, count)

    # -- limits, stopping, progress ---------------------------------------------------------------------------------

    def limits(self, base):
        folder = base / "limits"
        folder.mkdir()
        text = (HERE / "lsd/artemisinin-open.lsd").read_text(encoding="utf-8")

        def write(name, head=""):
            (folder / f"{name}.lsd").write_text(head + text, encoding="utf-8", newline="\n")
            (folder / "solncounter").unlink(missing_ok=True)

        write("maxs", "MAXS 20000\n")
        start = time.monotonic()
        reply = self.run_lsd(folder, "maxs.lsd")
        self.note("20000 solutions, seconds", round(time.monotonic() - start, 2))
        self.expect("MAXS: status line and return code", [self.status(reply.stderr), reply.returncode],
                    ["Aborted by user (too many solutions) after 20000 solutions.", 0])
        size = (folder / "maxs.sol").stat().st_size
        self.note("20000 solutions, bytes in the solution file", size)
        self.facts["MAXS: solution file"] = digest((folder / "maxs.sol").read_bytes().replace(b"\r\n", b"\n"))
        complete = self.smiles(folder / "maxs.sol")
        self.expect("MAXS: lines of SMILES", len(complete), 20000)
        self.facts["MAXS: SMILES as written by outlsd"] = digest("\n".join(complete))
        write("few", "MAXS 500\n")
        self.run_lsd(folder, "few.lsd")
        # Modes 6 to 9 compute coordinates and are a hundred times slower than SMILES.
        for mode, name, count in ((5, "maxs", 20000), (10, "maxs", 20000), (6, "few", 500), (7, "few", 500), (8, "few", 500), (9, "few", 500)):
            start = time.monotonic()
            reply = self.run_outlsd(folder / f"{name}.sol", mode)
            self.note(f"outlsd {mode}: milliseconds per solution", round((time.monotonic() - start) * 1000 / count, 3))
            records = reply.stdout.count(b"$$$$") if mode >= 7 else reply.stdout.count(b"\n") if mode == 5 else count
            self.expect(f"outlsd {mode} on {count} solutions: return code and records", [reply.returncode, records], [0, count])
            if mode == 10:
                self.facts["outlsd 10: output"] = digest(reply.stdout.replace(b"\r\n", b"\n"))
            elif mode >= 6:
                self.measured[f"outlsd {mode} on {count} solutions: output"] = digest(reply.stdout.replace(b"\r\n", b"\n"))

        # A limit that equals the number of solutions looks like an abort; one more shows that the list is complete.
        vanillin = (HERE / "lsd/vanillin.lsd").read_text(encoding="utf-8")
        for limit, closing in ((43, "Aborted by user (too many solutions) after 43 solutions."), (44, "43 solutions found.")):
            (folder / "exact.lsd").write_text(f"MAXS {limit}\n" + vanillin, encoding="utf-8", newline="\n")
            self.expect(f"MAXS {limit} with 43 solutions: closing line", self.status(self.run_lsd(folder, "exact.lsd").stderr), closing)

        write("maxt", "MAXT 2\n")
        start = time.monotonic()
        reply = self.run_lsd(folder, "maxt.lsd")
        self.note("MAXT 2 ended after seconds", round(time.monotonic() - start, 2))
        status = self.status(reply.stderr)
        number = int(re.sub(r"\D", "", status.split("after")[-1]) or -1)
        self.expect("MAXT: status line and return code", [re.sub(r"\d+", "N", status), reply.returncode],
                    ["Aborted by user (time limit) after N solutions.", 0])
        partial = self.smiles(folder / "maxt.sol")
        self.expect("MAXT: counter, status line and SMILES agree",
                    int((folder / "solncounter").read_text()) == number == len(partial), True)
        shared = min(len(partial), len(complete))
        self.expect("MAXT: the structures come in the same order as without a limit", partial[:shared] == complete[:shared], True)

        # Progress: poll the counter while LSD runs, then stop with the stop file.
        write("stop")
        run = self.start_lsd(folder, "stop.lsd")
        seen, unreadable, problems, end = [], 0, Counter(), time.monotonic() + 2.5
        while time.monotonic() < end:
            try:
                content = (folder / "solncounter").read_text()
                seen.append(int(content))
            except ValueError:
                unreadable += 1
            except OSError as problem:
                problems[problem.__class__.__name__] += 1
            time.sleep(0.0005)
        flushed = (folder / "stop.sol").stat().st_size
        start = time.monotonic()
        (folder / "stoplsd").touch()
        run.wait(timeout=30)
        self.note("stop file: seconds until LSD ended", round(time.monotonic() - start, 3))
        self.note("polling solncounter", {"reads": len(seen), "empty": unreadable, **problems})
        self.note("solutions per second", round(max(seen) / 2.5))
        self.note("solncounter: different values seen per second", round(len(set(seen)) / 2.5))
        self.expect("solncounter only ever grows", seen == sorted(seen) and seen[-1] > 100, True)
        self.note("solution file while running, bytes (a multiple of the buffer size)", flushed)
        status = self.status((folder / "err.txt").read_bytes())
        number = int(re.sub(r"\D", "", status.split("after")[-1]) or -1)
        self.expect("stop file: status line and return code", [re.sub(r"\d+", "N", status), run.returncode],
                    ["Aborted by user (STOP file detected) after N solutions.", 0])
        self.expect("stop file: every solution is in the file", len(self.smiles(folder / "stop.sol")), number)
        self.facts["stop file: every solution is in the file"] = True
        self.expect("stop file: LSD leaves it behind", (folder / "stoplsd").exists(), True)
        reply = self.run_lsd(folder, "stop.lsd")
        self.expect("left-over stop file: LSD refuses to start", [self.status(reply.stderr), reply.returncode],
                    ["Please remove the stoplsd file.", 0])
        (folder / "stoplsd").unlink()

        # A run that never finds anything must still react to the stop file.
        (folder / "chlorine.txt").write_text("SSTR S1 Cl 3 0\nSSTR S2 C (1 2 3) (0 1 2 3)\nLINK S1 S2\n")
        write("barren", 'DEFF F1 "chlorine.txt"\nFEXP "F1"\n')
        run = self.start_lsd(folder, "barren.lsd")
        time.sleep(1.5)
        self.expect("a run without solutions: solncounter", (folder / "solncounter").read_text(), "0\n")
        start = time.monotonic()
        (folder / "stoplsd").touch()
        run.wait(timeout=30)
        self.note("stop file without solutions: seconds until LSD ended", round(time.monotonic() - start, 3))
        (folder / "stoplsd").unlink()

        # Killing the process: whatever was still in the buffer is lost.
        write("kill")
        run = self.start_lsd(folder, "kill.lsd")
        time.sleep(2)
        run.kill()
        run.wait(timeout=30)
        number = int((folder / "solncounter").read_text() or -1)
        outcome = self.run_outlsd(folder / "kill.sol")
        partial = outcome.stdout.decode().split()
        self.note("killed: solutions counted and recovered", [number, len(partial)])
        shared = min(len(partial), len(complete))
        self.expect("killed: outlsd still converts the whole solutions in the file",
                    [outcome.returncode, partial[:shared] == complete[:shared], len(partial) > number - 40], [0, True, True])
        self.note("killed: return code", run.returncode)

        if not WINDOWS:
            # LSD handles SIGINT, but loses it now and then: the upstream build does so as well.
            write("interrupt")
            lost = 0
            for attempt in range(20):
                run = self.start_lsd(folder, "interrupt.lsd")
                time.sleep(0.1 + 0.007 * attempt)
                run.send_signal(signal.SIGINT)
                try:
                    run.wait(timeout=0.5)
                except subprocess.TimeoutExpired:
                    lost += 1
                    run.kill()
                    run.wait()
            self.note("SIGINT ignored, of 20 attempts", lost)

    def output_modes(self, base):
        folder = base / "modes"
        folder.mkdir()
        (folder / "ethanol.lsd").write_text(ETHANOL, newline="\n")
        reply = self.run_lsd(folder, "ethanol.lsd")
        self.expect("LSD writes LF line ends", b"\r" in reply.stdout + reply.stderr + (folder / "ethanol.sol").read_bytes(), False)
        self.expect("summary on stdout", reply.stdout.decode().splitlines()[0].strip(), "C 2 O 1 H 6")
        self.expect("banner on stderr", reply.stderr.decode().splitlines()[0], "LSD-3.5.3")
        for mode, code in (("1", 0), ("5", 0), ("6", 0), ("7", 0), ("8", 0), ("9", 0), ("10", 0), ("2", 0), ("0", 1), ("11", 1)):
            reply = self.run_outlsd(folder / "ethanol.sol", mode)
            self.expect(f"outlsd {mode}: return code", reply.returncode, code)
            self.measured[f"outlsd {mode}: output"] = digest(reply.stdout)
        reply = self.run_outlsd(folder / "ethanol.sol", 5)
        self.expect("outlsd 5: SMILES", reply.stdout, b"CCO\n")
        self.facts["outlsd 5: SMILES"] = "CCO\n"
        with open(folder / "ethanol.lsd", "rb") as handle:
            reply = subprocess.run([str(self.lsd)], cwd=folder, stdin=handle, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30)
        self.expect("input on stdin: solutions on stdout", [reply.returncode, b"\nOUTLSD\n" in reply.stdout], [1, True])

    # -- Surge ------------------------------------------------------------------------------------------------------

    def surge_counts(self):
        # Alkanes: OEIS A000602. Alkyl radicals: OEIS A000598; a saturated acyclic C(n)H(2n+2)O is an alcohol (one
        # radical) or an ether (an unordered pair of radicals). C6H6 and C10H16O: Surge article and manual.
        alkanes = {4: 2, 5: 3, 7: 9, 10: 75, 12: 355, 15: 4347}
        radicals = [1, 1, 1, 2, 4, 8, 17, 39, 89, 211, 507]
        wanted = {f"C{n}H{2 * n + 2}": count for n, count in alkanes.items()}
        for n in (5, 8, 10):
            pairs = sum(radicals[a] * radicals[n - a] for a in range(1, (n + 1) // 2))
            if n % 2 == 0:
                pairs += radicals[n // 2] * (radicals[n // 2] + 1) // 2
            wanted[f"C{n}H{2 * n + 2}O"] = radicals[n] + pairs
        wanted.update({"C6H6": 217, "C10H16O": 452458})
        for formula, count in wanted.items():
            reply = subprocess.run([str(self.surge), "-u", formula], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120)
            text = reply.stderr.decode()
            match = re.search(r"-> (\d+) in ", text)
            self.expect(f"Surge {formula}: isomers", int(match.group(1)) if match else text, count)
            self.expect(f"Surge {formula}: return code", reply.returncode, 0)
        lines = subprocess.run([str(self.surge), "-S", "C10H16O"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120).stdout
        self.expect("Surge writes one SMILES per isomer, LF line ends", [lines.count(b"\n"), lines.count(b"\r")], [452458, 0])
        self.facts["Surge C10H16O: SMILES"] = digest(b"\n".join(sorted(lines.split())))

    def surge_against_lsd(self, lsd_structures):
        """Two independent programs must agree: all C8H14O isomers with the atom types given to LSD."""
        def atom_types(molecule):
            types = []
            for atom in molecule.GetAtoms():
                doubles = sum(b.GetBondTypeAsDouble() == 2 for b in atom.GetBonds())
                triples = sum(b.GetBondTypeAsDouble() == 3 for b in atom.GetBonds())
                hybridisation = 1 if triples or doubles == 2 else 2 if doubles else 3
                types.append((atom.GetSymbol(), hybridisation, atom.GetTotalNumHs()))
            return sorted(types)

        given = [line.split()[2:5] for line in (HERE / "lsd/c8h14o-free.lsd").read_text().splitlines() if line.startswith("MULT")]
        wanted = sorted((symbol, int(hybridisation), int(hydrogens)) for symbol, hybridisation, hydrogens in given)
        reply = subprocess.run([str(self.surge), "-S", "C8H14O"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120)
        molecules = [Chem.MolFromSmiles(s) for s in reply.stdout.decode().split()]
        chosen = {Chem.MolToSmiles(m) for m in molecules if atom_types(m) == wanted}
        self.note("Surge C8H14O: isomers, of these with the given atom types", [len(molecules), len(chosen)])
        self.expect("Surge and LSD find the same C8H14O isomers", chosen == lsd_structures, True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bin", type=Path, required=True)
    parser.add_argument("--results", type=Path)
    parser.add_argument("--write-expected", action="store_true")
    args = parser.parse_args()
    checks = Checks(args.bin.resolve())
    start = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="engines-") as name:
        base = Path(name).resolve()
        known = base / "known"
        known.mkdir()
        found = checks.known_molecules(known, args.write_expected)
        checks.ring_filter(base, found["carvone"])
        checks.skeleton_library(base)
        checks.paths(base)
        checks.errors(base)
        checks.traps(base)
        checks.output_modes(base)
        checks.limits(base)
        if checks.surge.exists():
            checks.surge_counts()
            checks.surge_against_lsd(found["c8h14o-free"])
        else:
            print("no surge in this folder, its checks are skipped")
    checks.note("all checks, seconds", round(time.monotonic() - start))
    if args.results:
        args.results.parent.mkdir(parents=True, exist_ok=True)
        args.results.write_text(json.dumps({"system": f"{platform.system()} {platform.machine()}", "failures": checks.failures,
                                            "facts": checks.facts, "measured": checks.measured}, indent=1) + "\n", encoding="utf-8")
    if checks.failures:
        print(f"{len(checks.failures)} checks failed: " + "; ".join(checks.failures))
    return 1 if checks.failures else 0


if __name__ == "__main__":
    sys.exit(main())
