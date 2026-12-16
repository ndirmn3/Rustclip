# Rustclip

A fast clipboard manager for Windows 11, written in Rust. Press **Win + V** to open it.

## Using it

| Do this | To |
|---|---|
| **Win + V** | open / hide Rustclip (changeable in Settings) |
| **Click** a row | copy it to the clipboard (window stays open) |
| Hover a row | see the full text or image in the preview pane |
| Checkbox, **Ctrl+click**, **Shift+click** | select items |
| **Delete** key / "Delete (N)" | delete selected items |
| Type right after opening, or **Ctrl+F** | search |
| **↑ ↓** then **Enter** | pick an item with the keyboard (**Space** selects) |
| **Esc** | clear search → clear selection → hide window |
| Right-click a row | Copy / Select / Delete |

Closing the window only hides it: Rustclip keeps recording from the system tray
(right-click the tray icon → **Quit** to stop it).

Your history lives in `%LOCALAPPDATA%\Rustclip` (`history.json`, `settings.json`, `images\`).

## Building it yourself

You need Rust and the Visual Studio C++ Build Tools (already on this PC). Rust is installed
per Windows account; if `cargo --version` says "not recognized" in your PowerShell, install it once:

```powershell
Invoke-WebRequest https://win.rustup.rs/x86_64 -OutFile $env:TEMP\rustup-init.exe; & $env:TEMP\rustup-init.exe -y
```

Then open a **new** PowerShell window in this folder:

```powershell
cargo run                    # build a debug version and start it (shows a console with errors)
cargo test                   # run the tests in src/store.rs
cargo build --release        # build the fast version: target\release\rustclip.exe
```

The desktop shortcut points to `target\release\rustclip.exe`. **Quit Rustclip from the tray
before `cargo build --release`**, otherwise Windows won't let cargo replace the running .exe.

## How the code is organized

```
Cargo.toml        the project file: name + the libraries ("crates") we use
build.rs          runs before compiling; puts assets/rustclip.ico inside the .exe
assets/           the app icon
src/main.rs       starting point: loads data, starts background threads, opens the window
src/store.rs      the history and settings, saved as JSON (+ tests)
src/win.rs        everything that talks to Windows: clipboard, Win+V, tray icon, startup
src/ui.rs         the window you see, drawn with egui
```

### The big ideas, in the order things happen

1. **`main.rs`** checks Rustclip isn't already running (a named "mutex"), loads the
   `Store`, and starts two background threads from `win.rs`.
2. **Clipboard thread** (`win::spawn_tray`): makes an invisible window and asks Windows to
   send it `WM_CLIPBOARDUPDATE` every time anything is copied. `capture()` then reads the
   text or image (using the `arboard` crate), skips password-manager secrets, and saves it.
   Big images are written to PNG files *outside* the lock, so the UI never freezes.
3. **Keyboard thread** (`win::spawn_hook`): Windows reserves Win+V for its own panel, so the
   normal hotkey API can't have it. Instead we install a *low-level keyboard hook* that sees
   every key press first, swallows the shortcut, and tells the window to show itself.
4. **The window** (`ui.rs`) is redrawn only when something happens (mouse, keys, a new
   copy). egui is an "immediate mode" UI: each redraw, the code describes what the screen
   should look like. When hidden, it uses no CPU.

### Rust concepts you'll see

- `struct` / `enum` — data types. `Content` is an enum: an item is *either* text *or* an image.
- `Option<T>` — "maybe a value": `Some(x)` or `None`. Rust has no null.
- `Result<T, E>` — "worked or failed": `Ok(x)` or `Err(e)`. `?` means "return early if it failed".
- `&` / `&mut` — borrowing: read-only vs. editable access without copying.
- `Arc<Mutex<Store>>` — one `Store` shared safely between threads; `lock()` takes turns.
- `unsafe` — calls into the Windows C API, where Rust can't check memory safety for us.
- `#[derive(Serialize, Deserialize)]` — auto-generates JSON saving/loading (the `serde` crate).

### Ideas to try next

- Change a color at the top of `src/ui.rs` (e.g. `ACCENT`) and `cargo run`.
- Add a "Pin" feature: a `pinned: bool` on `Item` in `store.rs`, a button in `ui.rs`.
- Auto-paste after picking an item (send Ctrl+V with `SendInput`, like `mask_modifier_release`).

## Known limits

- Win+V isn't caught while an app running **as administrator** is focused (Windows blocks
  low-level hooks from seeing elevated windows).
- Copied *files* (in File Explorer) aren't recorded — only text and images.
- History is one JSON file rewritten on each change; fine for thousands of items.
