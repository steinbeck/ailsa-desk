"""Properties of the finished runtime; skipped when the tests run against the source tree."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from conftest import Service, runtime_directory

pytestmark = pytest.mark.skipif(runtime_directory() is None, reason="AILSA_DESK_CHEM_RUNTIME is not set")


@pytest.fixture(scope="module")
def moved(tmp_path_factory) -> Path:
    """A copy at another place, with blanks and umlauts in its path."""
    target = tmp_path_factory.mktemp("Prüf ordner") / "Ailsa Desk Ärzte & Söhne"
    return Path(shutil.copytree(runtime_directory(), target))


def snapshot(directory: Path) -> set[tuple[str, int, int]]:
    files = (p for p in directory.rglob("*") if p.is_file())
    return {(str(p), p.stat().st_size, p.stat().st_mtime_ns) for p in files}


def python(runtime: Path) -> str:
    return str(runtime / json.loads((runtime / "runtime.json").read_text(encoding="utf-8"))["executable"])


def test_works_anywhere_and_ignores_the_environment(moved, tmp_path):
    """Moved, started in a hostile directory with hostile variables, and without writing anything."""
    trap = tmp_path / "trap"
    for name in ("json", "numpy", "rdkit", "ailsa_desk_chem", "sitecustomize", "usercustomize"):
        module = trap / name / "__init__.py" if name != "json" else trap / "json.py"
        module.parent.mkdir(parents=True, exist_ok=True)
        module.write_text("raise SystemExit('loaded a module from the environment of the user')")
    home = tmp_path / "home"
    for version in (
        "lib/python3.14/site-packages",
        "Python/Python314/site-packages",
        "lib/python/site-packages",
    ):
        shutil.copytree(trap, home / version)
    environment = {
        **os.environ,
        "PYTHONHOME": str(trap),
        "PYTHONPATH": str(trap),
        "PYTHONSTARTUP": str(trap / "json.py"),
        "PYTHONUSERBASE": str(home),
        "PYTHONIOENCODING": "latin-1",
        "PYTHONPLATLIBDIR": "nowhere",
        "RDBASE": str(trap),
        "LC_ALL": "C",
        "LANG": "C",
    }
    before = snapshot(moved)
    service = Service(moved, cwd=trap, env=environment)
    text = service.call("mol.from_smiles", smiles="CCO")
    assert text["inchikey"] == "LFQSCWFLJHTTHZ-UHFFFAOYSA-N"
    shifts = service.call("predict.c13", mols=[{"smiles": "CCO"}])["predictions"][0]
    assert [a["shift"] for a in shifts] == pytest.approx([18.4, 58.3], abs=1)
    assert service.close() == 0
    assert snapshot(moved) == before


def test_the_original_does_not_work_with_these_variables_unless_it_is_isolated(moved, tmp_path):
    """Counter-check: without the arguments of runtime.json the same variables do break Python."""
    environment = {**os.environ, "PYTHONHOME": str(tmp_path), "PYTHONPATH": str(tmp_path)}
    result = subprocess.run([python(moved), "-c", "import json"], env=environment, capture_output=True)
    assert result.returncode != 0


def test_contents():
    runtime = runtime_directory()
    names = {p.relative_to(runtime).as_posix() for p in runtime.rglob("*")}
    assert not [
        n for n in names if n.endswith((".h", ".pyi", ".a", ".lib")) or "/tests/" in n or "/test/" in n
    ]
    assert not any(p.is_symlink() for p in runtime.rglob("*"))
    for name in ("runtime.json", "THIRD-PARTY-LICENSES.txt"):
        assert name in names
    manifest = json.loads((runtime / "runtime.json").read_text(encoding="utf-8"))
    components = {c["name"]: c["licence"] for c in manifest["components"]}
    assert components["RDKit"] == "BSD-3-Clause"
    texts = (runtime / "THIRD-PARTY-LICENSES.txt").read_text(encoding="utf-8")
    assert all(f"\n{name}" in texts for name in components)


@pytest.mark.parametrize(
    "module", ["socket", "ssl", "sqlite3", "_dbm", "tkinter", "pip", "PIL", "torch", "scipy"]
)
def test_absent_modules(module):
    """No network from Python, no Berkeley DB, no packages that the licence list does not mention."""
    code = f"import importlib.util, sys; sys.exit(importlib.util.find_spec({module!r}) is not None)"
    if module == "socket":
        code = "import sys\ntry:\n import socket\nexcept ImportError:\n sys.exit(0)\nsys.exit(1)"
    assert subprocess.run([python(runtime_directory()), "-I", "-c", code]).returncode == 0


@pytest.mark.skipif(sys.platform == "win32", reason="Windows has no permission bits")
def test_the_runtime_may_be_read_only(moved):
    for path in [moved, *moved.rglob("*")]:
        path.chmod(path.stat().st_mode & ~0o222)
    try:
        service = Service(moved)
        assert service.call("mol.from_smiles", smiles="C")["formula"] == "CH4"
        assert service.close() == 0
    finally:
        for path in [moved, *moved.rglob("*")]:
            path.chmod(path.stat().st_mode | 0o200)
