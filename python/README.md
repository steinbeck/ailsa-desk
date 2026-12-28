# Chemistry service

`ailsa_desk_chem` gives Ailsa-Desk access to RDKit and to shiftpred's prediction of 13C shifts. It runs as a separate
process and talks JSON-RPC over standard input and output; [PROTOCOL.md](PROTOCOL.md) describes the messages.

The application ships it as a self-contained runtime: a relocatable CPython with exactly the packages of `uv.lock`,
reduced to what the service needs. No Python installation is used or changed, and nothing is downloaded.

```bash
uv sync --project python --group build                                   # tools, from the repository's root
uv run --project python python -m pytest python                          # tests against the source tree
uv run --project python python tools/python-runtime/build.py --output dist
AILSA_DESK_CHEM_RUNTIME=$PWD/dist/ailsa-desk-chem-<target> \
  uv run --project python python -m pytest python                        # the same tests against the runtime
```

- `tools/python-runtime/runtime.toml` lists what stays in the runtime, what goes, and the allowed licences. The build stops
  at any library or licence that is not listed.
- The network of shiftpred's accurate tier runs in NumPy instead of PyTorch. Install the group `reference` to compare both
  (`tests/test_reference.py`).
- To update a package, change its pin in `pyproject.toml` and run `uv lock`. After an update of shiftpred, also check the
  checksums in `c13.py` and write a new `tests/data/reference.json` with `tools/chem-evaluation/reference.py`.
