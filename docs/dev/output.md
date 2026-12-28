# Output: pictures, report, tables

## Pictures

`crates/desk-render` draws spectra and structures without a window. It knows nothing about projects; the caller says what to
draw. `desk_app::picture` puts the picture together from the open project.

| Who | Way |
|---|---|
| AI | `desk_app::picture::render_spectrum(&app, &wish)` gives PNG (at most 2000 px) and what it shows in words |
| Interface | request `picture` with `{ wish, format: "png" \| "svg" }` |
| Report | `picture::draw`, as SVG |

What can be asked for is `PictureWish`: section, lowest contour, height, further traces below (a slice of the HMBC under the
1H spectrum), names (shifts, or shifts with ids so that they can be used in commands), atoms as lines, emphasis, size.

- **Kinds of line** as in the interface: solid = used, dashed = held back, dotted = may span more bonds, struck through =
  rejected, a cross = marked but not interpreted. The legend lists those that occur.
- **Contours** come from `spectro-dsp`, start at the same level and have the same ratio as on the screen. Positive ones are
  filled, negative ones are not, so that they can be told apart in print without colour.
- **Lines of the solvent are cut off** at the top if everything else would vanish beside them, unless a height is given.
- **Fonts** (Source Sans 3, Source Serif 4, OFL) are part of the crate; fonts of the computer are never used. In SVG, text
  stays text, so that it can be edited.
- **What does not fit is said**: names without room, contours left out because they run through the noise.

`AILSA_DESK_LOOK=<folder> cargo test -p desk-app --test pictures` writes the pictures of the example into a folder.
