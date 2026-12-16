# Rustclip

A fast clipboard manager for Windows 11, written in Rust. Press **Win + V** to open it.

## Download

Get the latest version from the **[Releases](../../releases/latest)** page (Windows 10/11, 64-bit):

- **`Rustclip.exe`** (recommended): download it and double-click it. It asks whether to
  **install** it (Yes) or just **run this copy** (No). Installing is for your Windows account
  only (no admin password): it goes in `%LOCALAPPDATA%\Programs\Rustclip`, gets Start menu and
  desktop shortcuts, and appears in **Settings → Apps → Installed apps**, where you can
  uninstall it. Uninstalling asks whether to also delete your saved history.
- **`Rustclip-v<version>-windows-x64.zip`**: the same installer as a zip. Unzip it and
  double-click `install.cmd`.

Running Rustclip.exe again over an installed copy (for example a newer download) updates it.

Windows may show a "Windows protected your PC" warning because the app isn't signed: click
**More info → Run anyway**.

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
| Click a column name (Content, Copied, Type, Size) | sort by it; click again to reverse (default: Copied, newest first) |
| Right-click a row | Copy / Select / Protect / **Open File** / Delete |
| Select → **Protect** | lock important clips: Delete and Clear history skip them (🔒) |
| ✏️ in the preview | open the editor (see below) |
| ↗ in a link's preview | open the link in your default browser |
| 🗎 in any preview | **Open File** (same as right-click → Open File, see below) |
| 📁 in a Windows path's preview | open the folder or file (programs and scripts are only shown in File Explorer, never run) |

### Editing clips

The pencil button in the preview opens a larger editor. Every change replaces the saved clip:
typed text saves half a second after you stop, and when you close the editor or Rustclip.

- **Text and links:** type to edit; **Encode to Base64** / **Decode from Base64**; **Find**
  highlights matches (ignoring upper/lower case) and **Replace all** swaps them for the text
  in the box under it.
- **Images:** rotate, flip, crop (drag a box on the image, drag its sides or corners to resize it or drag inside it to move it, then **Apply crop**), resize
  (aspect ratio locked), and convert between **PNG**, **JPEG** and **WebP**. Converting deletes
  the old file. JPEG is smaller but loses a little quality and turns see-through parts white;
  WebP is saved lossless. Copying the clip back always gives apps a normal image.

Code is recognized and colored in the list, preview and editor: Python, Rust, JavaScript,
HTML, CSS, JSON, C / C++, Java, C#, Go, SQL, PowerShell and shell scripts. The language is a
guess from the text and is shown next to the character count.

CSS and JavaScript inside HTML `<style>` and `<script>` blocks get their own colors too.

For HTML, the editor has an **HTML preview** switch: the text slides left and the page appears
on the right, shown by Microsoft Edge WebView2 (built into Windows 10 and 11). The ▶ button
next to it reloads the preview with your latest edits.

The footer shows how many items are in the current view and how much disk space they use
(and the same for your selection). The sidebar's **Storage** line shows the total.

Closing the window only hides it (it also leaves the taskbar and Alt+Tab): Rustclip keeps recording from the system tray
(right-click the tray icon → **Quit** to stop it). While Rustclip is quit nothing is recorded;
when it starts again it saves whatever is on the clipboard at that moment.

**Open File** (right-click a clip) opens an image's file in your default image app, or opens
`history.json` for text and links. Visual Studio Code, Notepad++ and Sublime Text jump straight to
that clip's line; other apps just open the file.

**Settings → History limit**: 100, 500 (default), 1000, 5000 or Unlimited. When full, new copies
aren't saved and Windows shows a notification for each one. You can't pick a limit below the
number of clips you have.

**Settings → Appearance**: System (default, follows Windows' light or dark mode), Light or Dark.

**Settings → Reset to default** puts every setting back (after you confirm). Your clips are kept.
It's unavailable while you have more clips than the default limit of 500.

**Settings → Clear history automatically** deletes clips older than 1, 7, 30 or 90 days
(default: Never). Protected clips are always kept.

**Settings → Automatic updates** (on by default): once a day the installed copy asks GitHub
for the latest release of this project. If it's newer, Rustclip downloads `Rustclip.exe` in the
background and installs it the next time you close the window, then keeps running in the tray.
Pre-releases are never installed automatically. Settings shows the last result ("You're up to date",
"Downloading…"). Click **Check for updates** to check right away (this works even with automatic
updates off); if there's a newer version, the button becomes **Update to vX**, which installs it
now and reopens Rustclip. A copy that isn't installed never updates itself.

Your history lives in `%LOCALAPPDATA%\Rustclip` (`history.json`, `settings.json`, `images\`).
Images are saved as lossless PNG (or JPEG / WebP if you convert them); previews of opaque images are small JPEGs.
If Rustclip ever crashes, the reason is written to `crash.log` in that folder.

## Privacy

- Everything Rustclip saves stays on your computer, in `%LOCALAPPDATA%\Rustclip`. Nothing is
  uploaded, and there's no tracking or analytics.
- Clips are stored **unencrypted**. Anything you copy is saved, including passwords you copy by
  hand (secrets copied from password managers that mark them as private are skipped). Delete
  clips you don't want kept, or use **Clear history automatically**.
- The **HTML preview** in the editor works like a web page: if the HTML links to pictures,
  fonts or scripts on the internet, the preview loads them (and runs the page's JavaScript).
  It can't open new windows or download files, and it's only shown while you have it on.
- Rustclip's own internet connection is **Automatic updates**: once a day it asks
  `api.github.com` for the latest release and, when there's a new one, downloads it from
  `github.com`. GitHub sees your IP address and the Rustclip version, like any download. Turn
  it off in Settings, and keep the HTML preview off, to make Rustclip never connect to the internet.

Rustclip is free software under the [MIT License](LICENSE): it comes as is, without warranty.

## Project folders

```
Rustclip\
  github\      the source code: this is the git repository you commit and push to GitHub
  releases\    Rustclip.exe + a .zip, ready to upload on GitHub → Releases
```

## Building it yourself

You need Rust (`cargo`, from rustup.rs) and the Visual Studio C++ Build Tools.
Open a **new** PowerShell window in the `github` folder:

```powershell
cargo run                    # build a debug version and start it (shows a console with errors)
cargo test                   # run the tests in src/store.rs
.\release.ps1                # test, build the fast version, zip it into ..\releases, and install it
```

Before a new release, raise `version` in `Cargo.toml` and update `..\releases\notes.md`
(the release title, tag and label at the top, then what changed).

The shortcuts and "Start with Windows" run the installed copy in
`%LOCALAPPDATA%\Programs\Rustclip`, so `cargo run`
never fights with the copy you use every day (quit it from the tray first: only one
Rustclip runs at a time).

### Publishing to GitHub

```powershell
git add -A
git commit -m "Describe what you changed"
git push
```

(First time only: `git remote add origin https://github.com/ndirmn3/Rustclip.git` and
`git push -u origin main`.)
To publish a release: GitHub → your repo → **Releases → Draft a new release**, then:

| From `releases\` | What to do |
|---|---|
| `Rustclip.exe` | upload, **always with this exact name**: the main download, and what automatic updates download |
| `Rustclip-v<version>-windows-x64.zip` | upload: the same installer as a zip |
| `notes.md` | don't upload: copy its title and tag into the form, tick **Set as a pre-release** if its label says so, and paste the text below `---` into the description |
| `install.cmd`, `install.ps1`, `uninstall.ps1` | don't upload: they're already in the zip |

GitHub adds "Source code" downloads to every release by itself. The `releases` folder is
outside the git repository on purpose, so `git push` never uploads it.

Publishing a normal (not pre-) release is what installs it on everyone's computer within a
day, through automatic updates. Keep two-step sign-in on for your GitHub account: whoever
controls it controls what gets installed.

## How the code is organized

```
Cargo.toml        the project file: name + the libraries ("crates") we use
build.rs          runs before compiling; puts the icon and version number inside the .exe
assets/           the app icon
src/main.rs       starting point: loads data, starts background threads, opens the window
src/store.rs      the history and settings, saved as JSON (+ tests)
src/win.rs        everything that talks to Windows: clipboard, Win+V, tray icon, startup
src/ui.rs         the window you see, drawn with egui
src/editor.rs     the larger preview: text and image editing (a part of ui.rs)
src/text.rs       code language detection + colors, Base64, find/replace, Windows paths (+ tests)
src/install.rs    installing from the downloaded .exe, and automatic updates from GitHub (+ tests)
installer/        install.cmd / install.ps1 / uninstall.ps1 (per-user install, Installed apps entry; built into the .exe too)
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
   every key press first, swallows the shortcut and tells the clipboard thread to open the
   window. Windows only lets the app you're using hand over focus, so `show_main` briefly
   joins that app's input queue (`AttachThreadInput`) to bring Rustclip to the front.
4. **The window** (`ui.rs`) is redrawn only when something happens (mouse, keys, a new
   copy). egui is an "immediate mode" UI: each redraw, the code describes what the screen
   should look like. "Hiding" the window actually *cloaks* it (invisible, click-through)
   and turns it into a tool window, so it leaves the taskbar and Alt+Tab: a truly hidden
   window never gets paint messages, and eframe would spin the CPU waiting for one.
   Cloaked, it simply sits idle and uses no CPU.

### Rust concepts you'll see

- `struct` / `enum` — data types. `Content` is an enum: an item is *either* text *or* an image.
- `Option<T>` — "maybe a value": `Some(x)` or `None`. Rust has no null.
- `Result<T, E>` — "worked or failed": `Ok(x)` or `Err(e)`. `?` means "return early if it failed".
- `&` / `&mut` — borrowing: read-only vs. editable access without copying.
- `Arc<Mutex<Store>>` — one `Store` shared safely between threads; `lock()` takes turns.
- `unsafe` — calls into the Windows C API, where Rust can't check memory safety for us.
- `#[derive(Serialize, Deserialize)]` — auto-generates JSON saving/loading (the `serde` crate).

## Known limits

- The shortcut isn't caught while an app running **as administrator** is in front: Windows
  hides keys typed into elevated windows from normal apps (neither hooks nor `RegisterHotKey`
  see them), so Windows' own panel opens instead. The fix would be a signed build with
  `uiAccess="true"` installed under Program Files.
- Copied *files* (in File Explorer) aren't recorded — only text and images.
- History is one JSON file rewritten on each change; fine for thousands of items.
