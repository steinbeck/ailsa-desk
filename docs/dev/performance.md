# Performance

How fast the app is, measured with [`e2e/flows/06-speed.mjs`](../../e2e/flows/06-speed.mjs), which works through the example of the
app. The goals were fixed in the feature list (`quality-01` to `quality-04`) before anything was measured.

```sh
npm --prefix ui run build && npm --prefix desktop run build
node e2e/run.mjs --app <program> --out <folder> --only 06-speed      # figures in <folder>/06-speed/speed.json
```

## Figures

Apple M2 with 24 GB, macOS 27.2, 28 December 2026. Window of 1280 × 800 at two pixels per point. The page as it is shipped in the
Electron shell, with a development build of the core (our own crates without optimisation, except the case engine). Four runs one
after the other, while other programs were running.

| What | Goal | Measured |
|---|---|---|
| from the start of the program until the window can be used | < 2 s | 0.41 to 0.94 s; 1.36 s for the very first start after building |
| 1D spectrum, from the click on its name until it is on the screen | < 200 ms | 52 to 77 ms |
| 2D spectrum of the example, the same | none | 57 to 64 ms |
| map of 2048 × 2048 points while zooming, moving, changing the level | 60 frames per second | 59.5 to 60; at most 1 late frame of 120 |
| longest block of the window, import to conclusion | < 100 ms | none over 50 ms |
| import of the example, six spectra | none | 0.81 to 0.87 s, in the background |

## How it is measured

- **Start.** From just before the program is started until the page sets the mark `usable` (`ui/src/core/measure.ts`): the core has
  answered and the start screen accepts clicks. The chemistry service starts in the background and is not part of it.
- **Visible.** From the click until the frame after the one in which the plot was drawn (mark `drawn <spectrum>`). Two frames of
  waiting, 33 ms, are therefore in every figure.
- **Even movement.** The HMBC of the example is processed to 2048 × 2048 points, which the flow reads back from the panel. The panel
  itself offers no more than eight times the recorded points, 512 for the 128 rows of this spectrum, so the command is sent directly.
  One event of the wheel in every frame for two seconds; what counts is the time between frames. A frame is late
  if it takes more than 1.6 times as long as it should.
- **Blocks.** The browser reports frames that took longer than 50 ms (`long-animation-frame`), with the script responsible. The flow
  first blocks the window for 120 ms on purpose and fails if that is not reported, so "none" is a result and not a blind instrument.

## What was changed for it

The first look at a 2D spectrum waited until the core had transformed the raw data: 180 ms for the COSY and 378 ms for the HMBC of the
example. Spectra are now fetched one after the other while nothing else is to do (`fetchAhead` in `ui/src/spectrum/data.ts`), up to ten.
Whoever opens a map in the first moment after an import still waits that long.

## What the figures do not say

- The movement is driven by events made in the page. How long a finger on a trackpad waits for its effect is not measured.
- One example with six spectra of ordinary size. Large projects, many spectra side by side and maps beyond 2048 × 2048 were not measured.
- Development builds of the page are slower: 64 to 93 ms for a change of view.
- On the rented computers of the CI the flow only fails when a goal is missed by a factor of three, because they share processors and
  have no graphics card. Their figures are in the artefact `e2e-<system>` of each run of *Packages*.
