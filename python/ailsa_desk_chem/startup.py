"""Loading of the chemistry libraries in the background of a server that already answers."""

from __future__ import annotations

import ctypes
import os
import sys
from importlib.util import find_spec
from pathlib import Path


def load_methods() -> dict:
    # RDKit would take its data directory from the user's own RDKit installation.
    os.environ.pop("RDBASE", None)
    # The matrices are small: more threads cost start-up time and memory without gaining speed.
    threads = str(min(4, os.cpu_count() or 1))
    for name in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "VECLIB_MAXIMUM_THREADS"):
        os.environ[name] = threads
    _load_libraries()
    from . import methods

    methods.warm_up()
    return methods.METHODS


def _load_libraries() -> None:
    """Load the compiled libraries once without holding Python's global lock.

    At the first start after installation the operating system checks every library, which can take
    seconds. ``import`` holds the lock while it waits and would silence the main thread; a call through
    ctypes does not. The later imports find the libraries in memory. Failures are left to them, because
    their messages are better.
    """
    for package, patterns in {
        "numpy": ["_core/_multiarray_umath.*"],
        "rdkit": ["rdBase.*", "Chem/rd*.*"],
    }.items():
        spec = find_spec(package)
        if spec is None or not spec.submodule_search_locations:
            continue
        directory = Path(spec.submodule_search_locations[0])
        modules = [p for pattern in patterns for p in directory.glob(pattern) if p.suffix in (".so", ".pyd")]
        if sys.platform == "win32":
            libraries = directory.with_name(package + ".libs")
            added = os.add_dll_directory(libraries) if libraries.is_dir() else None
            for module in modules:
                try:
                    ctypes.WinDLL(str(module))
                except OSError:
                    pass
            if added:
                added.close()
        else:
            dlopen = ctypes.CDLL(None).dlopen
            dlopen.argtypes, dlopen.restype = [ctypes.c_char_p, ctypes.c_int], ctypes.c_void_p
            for module in modules:
                dlopen(os.fsencode(module), os.RTLD_NOW | os.RTLD_LOCAL)
