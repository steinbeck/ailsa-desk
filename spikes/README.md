# Shell comparison: Tauri 2 and Electron

Throwaway code. One Rust core (`core/`, JSON-RPC over stdio with binary frames) and one page (`ui/`, WebGL2) run inside both shells.
The packages are installed on fresh GitHub runners, driven, photographed and updated.

**Result: Electron.** Its unmodified, hardened package passed all 28 steps on macOS, Windows and Linux. Tauri needs a special build
with artificial input events on macOS, did not receive menu shortcuts on Windows, and hides the WebGL renderer on Linux.
The price is 70 to 115 MB per download (40 MB for the AppImage).

| Path | What |
|---|---|
| `ui/src/contours.ts` | contour lines of a 2D spectrum in two shader passes, with a max-abs mip pyramid |
| `electron/own-updater.mjs`, `ci/feed.py` | updates signed with Ed25519, independent of the code signature of the system |
| `e2e/run.mjs`, `e2e/drive.mjs` | the scenario and one driver interface for all shells |
| `e2e/peaks.py` | compares drawn peaks with positions computed from the data by nmrglue and NumPy |
| `e2e/desk.py` | real mouse, keyboard, native menus, dialogs, folder drops, screenshots |
| `e2e/update.mjs` | a real update from 0.0.1 to 0.0.2, and manipulated ones that must be refused |
| `ci/reuse-run.txt` | names a run whose packages are tested again without building |

A green job does not mean that every step passed. Look at `results.json` in the artifacts, or set `SPIKE_STRICT`.

Test data are fetched from nmrXiv and never committed: P166 (usnic acid, CC BY 4.0, doi:10.57992/nmrxiv.p166) and
P98 (steroid intermediate, CC0, doi:10.57992/nmrxiv.p98).
