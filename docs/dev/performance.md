# Performance

How fast the app is, measured with [`e2e/flows/06-speed.mjs`](../../e2e/flows/06-speed.mjs), which works through the example of the
app. The goals were fixed in the feature list (`quality-01` to `quality-04`) before anything was measured.

```sh
npm --prefix ui run build && npm --prefix desktop run build
node e2e/run.mjs --app <program> --out <folder> --only 06-speed      # figures in <folder>/06-speed/speed.json
```

## Figures

The packaged app of 28 December 2026 (commit `1020088`), working through the example. The first column is a laptop, three runs. The
others are the rented computers of the CI, one run each; they have no graphics card of their own.

| What | Goal | Apple M2, macOS 27.2 | macOS, 3 threads | Windows, 4 threads | Linux, 4 threads |
|---|---|---|---|---|---|
| start until the window can be used | < 2 s | 0.45 to 0.48 s | 1.23 s | 0.56 s | 0.41 s |
| **very first start after unpacking** | < 2 s | **2.6 to 3.5 s, missed** | not measured | not measured | not measured |
| 1D spectrum, click until visible | < 200 ms | 54 to 73 ms | 62 to 80 ms | 57 to 60 ms | 63 to 65 ms |
| 2D spectrum of the example, the same | none | 62 to 65 ms, see below | 57 to 80 ms | 49 to 120 ms | 63 to 64 ms |
| map of 2048 × 2048 points: zoom, move, level | 60 per second | 59.5 to 60 | 57 to 59 | 64 | 60 |
| size of that map on the screen, pixels | | 1464 × 1182 | 396 × 358 | 380 × 366 | 732 × 596 |
| longest block, import to conclusion | < 100 ms | 50 ms, see below | 51 ms | 91 ms | 58 ms |
| import of the example, six spectra | none | 0.24 to 0.34 s | 0.40 s | 1.37 s | 0.25 s |

**The first start** of a freshly unpacked app takes longer on the Mac. The page needs 0.2 s of it as always; the rest passes before our
program runs, most likely while macOS examines it. Three copies were tried; each second start took 0.43 to 0.52 s.

**The first map ever drawn** made the window stand still for 164 and 216 ms on two of three fresh copies, because the graphics card
translates the programs of the maps when they are first used. This is mended since (see below), and was checked with programs changed
in every run, so that no store could help: 205 to 222 ms before, nothing over 50 ms after, three runs each. That check used the
development shell; the packaged app has not been measured again on a fresh copy.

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
  first blocks the window for 120 ms on purpose and fails if that is not reported. It counts from the moment the window can be used.
- **Three rounds when a block is too long.** On the rented computers the limit is 300 ms instead of 100. If a part of the work exceeds it,
  everything is played twice more with a fresh app, and the middle one of the three values counts for this part. `speed.json` holds all
  values, and for each part how long the thread of the page was busy and how much of that it computed (`busy`, `computed`).

## Blocks on the Mac of the CI

On 2026-12-29 the flow failed there twice, with 326 and 339 ms, while an M2 with the same package showed nothing over 50 ms. Version 0.1.0 and
the state before 0.1.1 were therefore played in turns on four of these computers (Apple M1, virtual, 3 threads), 76 rounds each:

| | 0.1.0 | before 0.1.1 |
|---|---|---|
| longest block of a round, median | 60 ms | 56 ms |
| rounds with a block over 100 ms | 9 | 10 |
| rounds with a block over 300 ms | 3 | 1 |
| longest of all | 859 ms | 328 ms |

- It did not become more frequent, and it hits any part of the work: import, spectra, conclusion. The median of every part is 50 or 51 ms.
- The browser names no script for these blocks. In the four rounds over 300 ms the thread waited for 366 to 1104 ms in the part concerned
  and computed for 242 to 524 ms, which is between 0.8 and 1.5 times the usual. So there is nothing to divide. Whether it waited for the graphics or for the processor was not
  found out.
- In all four the two further rounds stayed at or below 112 ms.

## What was changed for it

- **Fetching ahead.** The first look at a 2D spectrum waited until the core had transformed the raw data: 180 ms for the COSY and 378 ms
  for the HMBC of the example. Spectra are now fetched one after the other while nothing else is to do (`fetchAhead` in
  `ui/src/spectrum/data.ts`), up to ten. Whoever opens a map in the first moment after an import still waits that long.
- **Programs of the maps.** A worker draws a map of four points right after the start (`ui/src/spectrum/warm.ts`). Doing the same in the
  window itself only moved the block to the start.

## What the figures do not say

- The movement is driven by events made in the page. How long a finger on a trackpad waits for its effect is not measured.
- One example with six spectra of ordinary size. Large projects, many spectra side by side and maps beyond 2048 × 2048 were not measured.
- Development builds of the page are slower: 64 to 93 ms for a change of view.
- On the rented computers of the CI the flow only fails when a goal is missed by a factor of three, because they share processors and
  have no graphics card. The figures of each run of *Packages* are in its artefact `e2e-<system>`.
