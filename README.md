# traw

Fast, GPU-accelerated hybrid drawing app prototype in Rust with **zero runtime config parsing**, native Wayland + `zwp_tablet_v2` stylus support (pressure, tilt, barrel buttons, eraser-tip hook), sparse infinite canvas, and a single custom `.traw` binary format.

## Build & Run

```bash
cargo build --release --offline
./target/release/traw                            # Blank infinite canvas
./target/release/traw ~/.local/share/twm/sketch.png  # Import transparent PNG + export-region overlay
./target/release/traw drawing.traw               # Open saved .traw project
```

## Camera & Navigation
| Input | Action |
|---|---|
| `Space` + Drag (or Middle Mouse / `H`) | Pan canvas |
| `Space` + `Ctrl` + Drag | Zoom / Scale canvas |
| `Space` + `Shift` + Drag (or `R` + Drag) | Rotate canvas |
| Scroll Wheel | Zoom toward cursor |
| `Shift` + Scroll Wheel | Rotate canvas |
| `Shift` + `R` | Snap rotate +90° |
| `0` | Reset view (or fit Export Region if visible) |
| `Tab` | Toggle UI rails (zen drawing mode) |

## Tools & Shortcuts
| Key | Action |
|---|---|
| `B` | Brush (pressure & tilt sensitive) |
| `E` | Eraser |
| `P` | Vector Pen (click points, `Enter` commits, `Shift+Enter` closes loop, `Esc` cancels) |
| `S` | Shapes (press `S` again to cycle: `RECT` / `OVAL` / `LINE` / `ARR`) |
| `F` | Toggle shape fill |
| `G` | Flood fill (bucket) |
| `V` | Move active layer |
| `I` / Right-Click / Barrel Btn 2 | Eyedropper |
| `Barrel Btn 1` | Pan canvas |
| `[` / `]` | Brush size down / up |
| `1`–`4` | Quick colors (cream, cyan, green, pink) |
| `N` / `Shift+N` | New raster / vector layer |
| `O` | Toggle optional Export Region overlay |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / Redo |
| `Ctrl+S` | Save `.traw` binary project |
| `Ctrl+E` | Quick export transparent PNG |
| `Ctrl+Shift+E` | Export PNG options modal (region/full, 1x/2x/4x, bg, path) |
| `Ctrl+Q` | Quit |
