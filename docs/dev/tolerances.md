# Tolerances

Fixed on 2026-12-28, before the readers and the processing were written. They are not adjusted to make a test pass; if one
turns out to be wrong, the reason goes to `docs/DECISIONS.md`.

| Quantity | Tolerance |
|---|---|
| Values read from a file, compared with nmrglue or another independent reader | relative 1e-6 (exact for integers) |
| Axis position of a point, compared with an independent reader | half a point |
| 1D peak position, own processing against the vendor's | 0.002 ppm for 1H, 0.02 ppm for 13C, or one point of the vendor's spectrum if that is more |
| 2D cross-peak position, own processing against the vendor's | one measured point (not matrix point) in each dimension |
| Relative intensity of separated 1D lines, own processing against the vendor's | 10 % |
| Residual phase after automatic phasing, against the vendor's spectrum | 5 degrees at each of the strongest five lines |
| Mean of signal-free regions after baseline correction | below 0.5 standard deviations of the noise |
| Coupling constants of synthetic multiplets | 0.3 Hz |
| Drawn position of a peak | 1 CSS pixel |
| 13C predictions of a port against the original | 0.01 ppm |
| Contour drawn on the graphics card against the contour computed on the processor | 1 CSS pixel |
