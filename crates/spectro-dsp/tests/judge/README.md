# Independent checks

Python scripts that compare `spectro-dsp` with other programs. They are not part of `cargo test`; they need NumPy, SciPy and nmrglue
and the test data (`testdata/README.md`).

```sh
cargo build --release -p spectro-dsp --examples
python steps.py  target/release/examples/arrays /tmp/work <1D experiment> <2D experiment> ...
python vendor.py target/release/examples/arrays /tmp/work <experiment> ...
python flat.py   target/release/examples/arrays /tmp/work <1D experiment> ...
```

| Script | Question | Other side |
|---|---|---|
| `steps.py` | Is each step calculated correctly? | nmrglue and NumPy, number by number |
| `vendor.py` | Is the whole chain what the spectrometer software does, including direction, axis and phase of every encoding? | the processed spectrum beside the raw data |
| `flat.py` | Is the baseline flat after correction? | regions without signal, found by another method |

`bruker.py` reads the files without the readers of this project, so that an error there cannot hide one here. Results are in
[`docs/dev/processing.md`](../../../../docs/dev/processing.md).
