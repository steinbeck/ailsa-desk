---
title: Looking at spectra
order: 3
places: spectra
words: zoom, wheel, contour, intensity, phase, .ph, apk, abs, baseline, reference, peak picking, solvent, slice, processing, crosshair
---
Choose a spectrum with the buttons above. With Ctrl, Cmd or Shift held, a second one is shown beside it. The crosshair runs through all spectra with the same nucleus.

| To | do |
|---|---|
| enlarge | drag a box |
| go one step back | double-click |
| see everything | `F` |
| make weak signals visible | wheel, or `+` and `-` |
| zoom at the pointer | Ctrl or Cmd and wheel, or pinch |
| zoom without a mouse | `Z`, with Shift back out |
| move | drag with the right button, two fingers sideways, or arrow keys |

If you are used to CcpNmr, let the wheel zoom instead: [Mouse and keys](action:keys).

## Saving a picture

**Picture…** at the head of a spectrum saves it as it stands there: the same section, the same contours or magnification, with axes and marks. SVG stays sharp at any size and can be edited; PNG is 3000 pixels wide. Spectra on top of each other are drawn one below the other. All spectra are also under **Save…** in the [report](report.md).

## Signals

With the tool **Peaks** (`K`) a click sets the nearest maximum, with Shift exactly where you click; dragging picks everything in the box. Lines of the solvent are recognised and struck through. They stay visible and do not count.

The number beside a peak says how many times the noise it is high. Below about 10 it deserves distrust, but a high number does not make a correlation right either.

In 2D spectra solid circles are used correlations, dashed ones are held back, dotted ones may reach further. See [Correlations](correlations.md).

## Processing

First you see the spectrum as it was processed at the spectrometer. **Details** opens the processing beside it: another version from the folder, or your own from the raw data with window, phase and baseline. The raw data stay as they are.

With **Reference** (`R`) you click a signal and enter where it should lie. All spectra with this nucleus can follow.

## Real resolution

A 2D spectrum usually has far fewer measured points in ¹³C than its picture suggests. Carbons closer together than about 1 to 2 ppm often cannot be told apart in HMBC. The app then says that a correlation fits several atoms instead of choosing one.
