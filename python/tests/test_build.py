"""The checks that stop the build of the runtime."""

from __future__ import annotations

import importlib.util

import pytest
from conftest import PROJECT

SPEC = importlib.util.spec_from_file_location(
    "build", PROJECT.parent / "tools" / "python-runtime" / "build.py"
)
build = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build)


@pytest.mark.parametrize(
    ("name", "licence", "allowed"),
    [
        ("anything", "MIT", True),
        ("anything", "BSD-3-Clause AND Zlib", True),
        ("anything", "BSD-3-Clause AND GPL-3.0-only", False),
        ("anything", "Sleepycat", False),
        ("expatpp", "MPL-1.0", True),
        ("another library", "MPL-1.0", False),
    ],
)
def test_licences(name, licence, allowed):
    if allowed:
        build.check_licence({"name": name, "licence": licence})
    else:
        with pytest.raises(SystemExit, match="not allowed"):
            build.check_licence({"name": name, "licence": licence})


def distribution(site, name, field):
    directory = site / f"{name}-1.0.dist-info"
    directory.mkdir()
    (directory / "METADATA").write_text(f"Metadata-Version: 2.4\nName: {name}\nVersion: 1.0\n{field}\n\ntext")


def test_a_changed_or_unknown_distribution_stops_the_build(tmp_path):
    expected = build.CONFIG["licences"]["distributions"]
    distribution(tmp_path, "numpy", f"License-Expression: {expected['numpy']}")
    distribution(tmp_path, "rdkit", f"License: {expected['rdkit']}")
    with pytest.raises(SystemExit, match="installed"):
        build.distributions(tmp_path)
    distribution(tmp_path, "shiftpred", f"License: {expected['shiftpred']}")
    assert build.distributions(tmp_path) == {"numpy": "1.0", "rdkit": "1.0", "shiftpred": "1.0"}
    distribution(tmp_path, "newcomer", "License: MIT")
    with pytest.raises(SystemExit, match="newcomer"):
        build.distributions(tmp_path)


def test_a_library_that_no_component_covers_stops_the_build(tmp_path):
    site = tmp_path / "lib" / "python3.14" / "site-packages"
    site.mkdir(parents=True)
    (site / "libunknown.so.1").write_bytes(b"\x7fELF")
    with pytest.raises(SystemExit, match="libunknown"):
        build.collect_licences(tmp_path, site, {})
