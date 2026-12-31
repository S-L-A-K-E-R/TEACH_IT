# Teach It

Draw, zoom and use a board on your screen while you teach online, then hand
your students a summary of the class. Small, free and open source.

Inspired by [ZoomIt](https://learn.microsoft.com/sysinternals/downloads/zoomit).
For Windows 10 and 11. The name is provisional.

## Start

1. Download `Teach-It.exe` from the
   [releases](https://github.com/S-L-A-K-E-R/TEACH_IT/releases) and open it.
   There is nothing to install. Before the first release, take `teach-it` from
   the latest successful run on the
   [Actions page](https://github.com/S-L-A-K-E-R/TEACH_IT/actions/workflows/check.yml)
   instead (you need to be signed in to GitHub).
2. Windows may say that it does not know the app, because it is not signed
   yet. Choose **More info**, then **Run anyway**.
3. A small glass bar appears on the left. Drag it by its top to put it
   anywhere, on any screen. Click its top to fold it into one drop.

In Teams, share your **screen**, not a single window: drawings float above the
other apps, and a shared window shows only itself. Students see what you draw
but not the bar, unless you want them to.

## What it does

| | In the bar | Anywhere | While drawing |
|---|---|---|---|
| Use the mouse normally | arrow | | Esc |
| Draw on the screen | pencil | Ctrl+Shift+1 | P |
| Zoom, and draw there | magnifier | Ctrl+Shift+2 | wheel, right button to move |
| Board, dark or light | board | Ctrl+Shift+3 | |
| Pick a color from the screen | dropper in the colors | Ctrl+Shift+4 | I, or Alt+click |
| Copy the picture for the chat | two sheets | Ctrl+Shift+5 | Ctrl+C |
| Keep the picture for the summary | arrow into a tray | Ctrl+Shift+6 | Ctrl+S |
| Class summary | stacked pictures | | |
| Text | T | | T |
| Eraser | eraser | | E |
| Undo, redo, erase everything | arrows, bin | | Ctrl+Z, Ctrl+Y, Delete |
| Straight line | | | hold Shift |
| Thicker, thinner | | | wheel, + and - |

- **To the chat in two keys.** Ctrl+C, then Ctrl+V: Teach It steps aside and
  pastes the picture where you were writing.
- **Class summary.** Everything you copy or keep during a class is collected.
  At the end, click the pictures you do not want, then make one PDF, or WebP or
  PNG pictures. The result is ready to paste into the chat. The files are in
  *Pictures › Teach It*, one folder per class. After three hours without a
  picture, the next one starts a new class.
- **Smooth writing, perfect shapes.** Lines are steadied as you draw. A large
  rough circle, line, arrow, rectangle or triangle becomes a perfect one; for a
  small one, rest the pen for a moment before lifting it. Undo gives your own
  drawing back, and a switch turns this off.
- **Mouse first**, and pen tablets with pressure.

Everything stays on your computer. Teach It never uses the internet.

## For developers

Rust, no framework, no graphics card needed.

| Crate | Role |
|---|---|
| `crates/core` | Drawing engine: strokes, smoothing, shapes, documents, rendering, PDF. No system code. |
| `crates/ui` | The glass bar and panels, drawn into plain pictures and hit tested there. |
| `crates/app` | `session.rs` decides what every action does and only talks to the system through the `Host` trait in `host.rs`. `windows/` is the first host; Linux and macOS would be others. |

```
cargo test                                  # anywhere
cargo build --release                       # on Windows
cargo run --release --example drive -- target\release\teach-it.exe pictures
```

The last command uses the real app with a pretend mouse, keyboard and pen, and
checks what appears on the screen. It runs on every push. To look at the
interface without Windows, set `UI_SHEET` to a folder and run
`cargo test -p teach-ui`.

To change the name, edit `crates/app/src/brand.rs`.

[MIT license](LICENSE)
