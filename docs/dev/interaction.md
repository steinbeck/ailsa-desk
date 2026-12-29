# Handling spectra

What wheel, drag and keys do. It follows what Mnova, TopSpin and NMRium have in common, so that experts feel at home; where
they disagree the reason is given. Source: comparison of the public manuals (Mnova 14.2, TopSpin 4.2, NMRium help, CcpNmr
Analysis V3).

| Action | 1D | 2D |
|---|---|---|
| Wheel | intensity | contour level |
| Ctrl/Cmd + wheel, pinch | zoom at the pointer | zoom at the pointer |
| Wheel over a trace | – | height of the trace |
| Alt + drag | distance in ppm and Hz | the same, in both directions |
| Wheel over an axis | zoom this axis | zoom this axis |
| Two-finger swipe on a trackpad | sideways: pan; up and down: intensity | pan |
| Alt + two-finger swipe | intensity | contour level |
| Drag, basic tool | zoom into the range | zoom into the box |
| Shift + drag, any other tool | zoom | zoom |
| Drag with middle or right button, space + drag | pan | pan |
| Arrow keys | pan (Shift: larger steps) | pan |
| Double-click, any tool | one zoom step back | one zoom step back |
| `F` | show everything | show everything |
| `Z`, Shift + `Z` | zoom in, out, around the middle | the same |
| `B` | a stretch with the keys: arrows (Shift: far, Alt: one pixel), Enter, arrows, Enter. The tool decides what becomes of it, as with a drag; twice Enter at one place is a click | a box, the same way |
| `+` / `-` | intensity up / down | contour level lower / higher |
| `×2`, `÷2` buttons | intensity | contour level |

| Key | Tool |
|---|---|
| `Esc` | back to the basic tool (zoom), from anywhere |
| `K` | peaks: click = top of the nearest signal within 12 pixels, Shift + click = exactly here, drag = all maxima in the box |
| `I` | integral or range: drag |
| `J` | multiplet: drag, or click an integral. Over a signal that has its integral, dragging moves the limits of that one |
| `R` | reference: click a peak, type its value |
| `A` | assign: click a peak or an integral, then an atom, or the other way round |
| `C` | crosshair: on, mirrored at the diagonal (only where there is one), off |
| `S` | slice: row and column under the pointer beside the 1D traces; click or `Enter` keeps them, arrows go on by one row or column. While a phase is turned a click adds a line to phase by |
| `Enter` | peaks: picks what the threshold shows |
| `Delete`, `Backspace` | remove what is selected |
| `U`, `H`, `X` | selected correlation: use, hold back, reject; in the table, in the list and in a spectrum, where the cross-peak stands for it |

- A click in the peak tool never sets a signal in the noise. If nothing stands out near it, a line at the top says so; with Shift the
  signal is set all the same and carries a note.
- While there is a zoom step to go back to, a click with a tool waits 280 ms for a second one, or the first half of a double-click would
  already have set a signal.
- The crosshair is linked across all spectra with the same nucleus.
- In the peak tool a peak can be dragged (it finds the next top, with Shift it stays exactly there) and pushed with the arrow
  keys; many small steps are one step in the record.
- What is only tried out (threshold, settings of the processing) is drawn with broken lines and is no step in the record.
- Several spectra: Cmd, Ctrl or Shift + click on a name. With the same axes they can lie on top of each other or be stacked; each has
  its own kind of line. The tools act on the one chosen in the legend.
- Outside NMR the threshold is a share of the largest signal, and only zoom and peaks are offered.
- Phase: the pivot starts at the largest peak, is a vertical line, can be dragged and set from the context menu. Buttons PH0
  and PH1 are held and dragged; number fields and ±90/180 do the same without dragging.
- Single-letter keys work only while a spectrum has the focus, are named in the tooltip, can be changed and switched off
  (WCAG 2.1.4). Everything that can be dragged can also be typed (WCAG 2.5.7).
- Shifts increase to the left, 1H is horizontal in heteronuclear spectra. This cannot be changed.
- The head of an HSQC says whether it is edited, and if so which kind of line stands for CH and CH3 and which for CH2. That is read
  from the spectrum itself, so a map that is upside down is labelled rightly and nothing has to be swapped. Negative
  contours are drawn as broken lines in addition to their colour.
- The preset "like CcpNmr" makes the wheel zoom and Shift + wheel change the contour level.
- No event says whether a wheel or a trackpad sent it. In 1D nobody has to know: up and down is the intensity, sideways moves. A
  map has to guess (`ui/src/spectrum/wheel.ts`): whole notches are a wheel, and so are parts of a notch unless their relation to the
  pixels is that of a trackpad. Under Linux a fine wheel looks exactly like a trackpad; there the map moves instead of changing its
  contour level.
