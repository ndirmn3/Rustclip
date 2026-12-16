# Rustclip

A fast clipboard manager for Windows 11, written in Rust. Press **Win + V** to open it.

## Using it

| Do this | To |
|---|---|
| **Win + V** | open Rustclip, or bring it to the front (changeable in Settings) |
| **Click** a row | copy it to the clipboard (window stays open) |
| Hover a row | see the full text or image in the preview pane |
| Checkbox, **Ctrl+click**, **Shift+click** | select items |
| **Delete** key / "Delete (N)" | delete selected items |
| Type right after opening, or **Ctrl+F** | search |
| **↑ ↓** then **Enter** | pick an item with the keyboard (**Space** selects) |
| **Esc** | clear search → clear selection → hide window |
| Right-click a row | Copy / Select / Protect / Delete |
| Select → **Protect** | lock important clips: Delete and Clear history skip them (🔒) |

The footer shows how many items are in the current view and how much disk space they use
(and the same for your selection). The sidebar's **Storage** line shows the total.

Closing the window only hides it: Rustclip keeps recording from the system tray
(right-click the tray icon → **Quit** to stop it). While Rustclip is quit nothing is recorded;
when it starts again it saves whatever is on the clipboard at that moment.

**Settings → Clear history automatically** deletes clips older than 1, 7, 30 or 90 days
(default: Never). Protected clips are always kept.

Your history lives in `%LOCALAPPDATA%\Rustclip` (`history.json`, `settings.json`, `images\`).
Images are saved as lossless PNG; previews of opaque images are small JPEGs.
If Rustclip ever crashes, the reason is written to `crash.log` in that folder.

## Project folders

```
Rustclip\
  github\      the source code: this is the git repository you commit and push to GitHub
  releases\    Rustclip.exe + a .zip, ready to upload on GitHub → Releases
```

## Building it yourself

Rust (`cargo`) and the Visual Studio C++ Build Tools are installed for your account.
Open a **new** PowerShell window in the `github` folder:

```powershell
cargo run                    # build a debug version and start it (shows a console with errors)
cargo test                   # run the tests in src/store.rs
.\release.ps1                # test, build the fast version, copy it to ..\releases, and start it
```

Before a new release, raise `version` in `Cargo.toml` and update `..\releases\notes.md`
(the release title, tag and label at the top, then what changed).

The desktop shortcut and "Start with Windows" run `releases\Rustclip.exe`, so `cargo run`
never fights with the copy you use every day (quit it from the tray first: only one
Rustclip runs at a time).

### Publishing to GitHub

```powershell
git add -A
git commit -m "Describe what you changed"
git push
```

(First time only: create an empty repository on github.com, then
`git remote add origin https://github.com/<you>/rustclip.git` and `git push -u origin main`.)
To publish a release: GitHub → your repo → **Releases → Draft a new release**, and drag in
the files from the `releases` folder.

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
   every key press first and swallows the shortcut. Windows only lets an app jump in front
   of other windows if it got the last input, so the hook then "presses" an invisible F24
   hotkey that Rustclip registered; that hotkey message is what opens the window.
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
- Auto-paste after picking an item (send Ctrl+V with `SendInput`, like `mask_modifier_release`).

## Known limits

- Win+V isn't caught while an app running **as administrator** is focused (Windows blocks
  low-level hooks from seeing elevated windows), so Windows' own panel opens instead.
  A shortcut without Win (e.g. Ctrl+Shift+V) works there too, because Rustclip can register it
  as a normal hotkey. Win+V can also work there if Windows' own Win+V is turned off: set the
  text value `DisabledHotkeys` = `V` in
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, then sign out and back in.
- Copied *files* (in File Explorer) aren't recorded — only text and images.
- History is one JSON file rewritten on each change; fine for thousands of items.
