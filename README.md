# Rustclip

A fast clipboard manager for Windows 11, written in Rust. Press Win + V to open it.

## Download

Get the latest version from the [Releases](../../releases/latest) page (Windows 10/11, 64-bit):

- `Rustclip.exe` (recommended): download it and double-click it. It asks whether to install
  it (Yes) or just run this copy (No). Installing is for your Windows account only, with no
  admin password: it goes in `%LOCALAPPDATA%\Programs\Rustclip`, gets Start menu and desktop
  shortcuts, and appears in Settings > Apps > Installed apps, where you can uninstall it.
  Uninstalling asks whether to also delete your saved history.
- `Rustclip-v<version>-windows-x64.zip`: the same installer as a zip. Unzip it and
  double-click `install.cmd`.

Running Rustclip.exe again over an installed copy (for example a newer download) updates it.

The app isn't signed, so Windows may show a "Windows protected your PC" warning. Click
More info, then Run anyway.

## Using it

| Do this | To |
|---|---|
| Win + V | open Rustclip, or bring it to the front (changeable in Settings) |
| Click a row | copy it to the clipboard (the window stays open) |
| Hover a row | see the full text or image in the preview pane |
| Checkbox or Ctrl+click | select or unselect one item at a time, anywhere in the list |
| Shift+click (on the row or its checkbox), or Shift+Up / Down | select every item between the last one you clicked and this one (Ctrl+Shift+click adds the range to what's already selected) |
| Delete key, or "Delete (N)" | delete selected items |
| Type right after opening, or Ctrl+F | search |
| Up / Down, then Enter | pick an item with the keyboard (Space selects) |
| Esc | clear the search, then the selection, then hide the window |
| Click a column name (Content, Copied, Type, Size) | sort by it; click again to reverse (default: Copied, newest first) |
| Right-click a row | Copy, Select, Protect, Open File or Delete |
| Select, then Protect | lock important clips so Delete and Clear history skip them (they show a lock) |
| Pencil button in the preview | open the editor (see below) |
| Arrow button in a link's preview | open the link in your default browser |
| QR button in a link's preview | show a QR code for the link, which you can copy as an image |
| File button in any preview | Open File (same as in the right-click menu, see below) |
| Folder button in a Windows path's preview | open the folder or file (programs and scripts are only shown in File Explorer, never run) |
| Right-click an image in the preview | copy the hex color of that exact pixel |
| Copy files or folders in File Explorer (or any app that copies them) | save them as a clip; click the row to copy them again and paste them anywhere |
| Files and Folders in the sidebar | show only copied files and folders |
| Hover a folder clip | list the files and folders inside it |
| Open original button in a file or folder clip's preview | open the file or folder where it was copied from (also in the right-click menu) |

Text, code and links show line numbers in the editor.

A file or folder clip saves only its location, not a copy. If the original is moved or
deleted, copying it again or opening it won't work, and the preview says so.

Lists, settings and previews stretch a little and spring back when you scroll past the top or
bottom. This follows the Windows "Animation effects" setting.

### Editing clips

The pencil button in the preview opens a larger editor. Every change replaces the saved clip.
Typed text saves half a second after you stop, and when you close the editor or Rustclip.

- Text and links: type to edit, Encode to Base64 or Decode from Base64, and Find, which
  highlights matches (ignoring upper and lower case). Replace all swaps them for the text in
  the box under it.
- Images: rotate, flip, crop, resize (aspect ratio locked), draw, and convert between PNG,
  JPEG and WebP. To crop, drag a box on the image, adjust it by dragging its sides or corners
  or move it by dragging inside it, then click Apply crop. Converting deletes the old file.
  JPEG is smaller but loses a little quality and turns see-through parts white; WebP is saved
  lossless. Copying the clip back always gives apps a normal image.
- Draw: turn it on with the Draw button. Pick Marker (the default), Pen or Highlighter, then a
  preset color or a hex code like `#1E88E5`. Each line is saved as soon as you let go of the
  mouse.
- Right-click the image to copy the hex code of the pixel under the mouse, or to draw with
  that color.

Code is recognized and colored in the list, preview and editor: Python, Rust, JavaScript,
HTML, CSS, JSON, C / C++, Java, C#, Go, SQL, PowerShell and shell scripts. The language is a
guess from the text and is shown next to the character count. CSS and JavaScript inside HTML
`<style>` and `<script>` blocks get their own colors too.

For HTML, the editor has an HTML preview switch. The text slides left and the page appears on
the right, shown by Microsoft Edge WebView2 (built into Windows 10 and 11). Drag the gap
between the two to change their widths. The Run button next to the switch reloads the preview
with your latest edits.

The footer shows how many items are in the current view and how much disk space they use,
and the same for your selection. The sidebar's Storage line shows the total.

Closing the window only hides it, and it leaves the taskbar and Alt+Tab. Rustclip keeps
recording from the system tray; right-click the tray icon and choose Quit to stop it. While
Rustclip is quit nothing is recorded. When it starts again, it saves whatever is on the
clipboard at that moment.

Open File opens an image's file in your default image app. For text and links it opens
`history.json`: Visual Studio Code, Notepad++ and Sublime Text jump to that clip's line, and
other apps just open the file.

### Settings

- Enable Rustclip (on by default): turn it off to pause Rustclip. Copies aren't saved and the
  shortcut doesn't open it (Windows' own Win + V panel opens instead). You can still open it
  from the tray icon.
- History limit: 100, 500 (default), 1000, 5000 or Unlimited. When the history is full, new
  copies aren't saved and Windows shows a notification for each one. You can't pick a limit
  below the number of clips you have.
- Clear history automatically deletes clips older than 1, 7, 30 or 90 days (default: Never).
  Protected clips are always kept.
- Appearance: System (default, follows Windows' light or dark mode), Light or Dark.
- Automatic updates (on by default): once a day the installed copy asks GitHub for the latest
  release of this project. If it's newer, Rustclip downloads `Rustclip.exe` in the background
  and installs it the next time you close the window, then keeps running in the tray.
  Pre-releases are never installed automatically. Settings shows the last result, such as
  "You're up to date" or "Downloading…". Check for updates checks right away, even with
  automatic updates off. If there's a newer version, the button becomes Update to vX, which
  installs it now and reopens Rustclip. A copy that isn't installed never updates itself.
- Reset to default puts every setting back after you confirm. Your clips are kept. It's
  unavailable while you have more clips than the default limit of 500.

Your history lives in `%LOCALAPPDATA%\Rustclip` (`history.json`, `settings.json`, `images\`).
Images are saved as lossless PNG, or JPEG / WebP if you convert them. Previews of opaque images
are small JPEGs. If Rustclip ever crashes, the reason is written to `crash.log` in that folder.

## Privacy

- Everything Rustclip saves stays on your computer, in `%LOCALAPPDATA%\Rustclip`. Nothing is
  uploaded, and there's no tracking or analytics.
- Clips are stored unencrypted. Anything you copy is saved, including passwords you copy by
  hand. Secrets copied from password managers that mark them as private are skipped. Delete
  clips you don't want kept, or use Clear history automatically.
- The HTML preview in the editor behaves like a web page: if the HTML links to pictures, fonts
  or scripts on the internet, the preview loads them and runs the page's JavaScript. It can't
  open new windows or download files, and it only runs while the switch is on.
- Rustclip's own internet connection is automatic updates. Once a day it asks `api.github.com`
  for the latest release and, when there's a new one, downloads it from `github.com`. GitHub
  sees your IP address and the Rustclip version, as with any download. Turn automatic updates
  off and leave the HTML preview off, and Rustclip never connects to the internet.

Rustclip is free software under the [MIT License](LICENSE). It comes as is, without warranty.

## Building it yourself

You need Rust (`cargo`, from rustup.rs) and the Visual Studio C++ Build Tools.
Open a new PowerShell window in the repository folder:

```powershell
cargo run                    # build a debug version and start it (shows a console with errors)
cargo test                   # run the tests
.\release.ps1                # test, build the fast version, zip it into ..\releases, and install it
```

`release.ps1` writes the release files to a `releases` folder next to the repository, outside
git. Before a new release, raise `version` in `Cargo.toml` and update `..\releases\notes.md`
(the release title, tag and label at the top, then what changed).

The shortcut and Start with Windows use the installed copy in
`%LOCALAPPDATA%\Programs\Rustclip`. A debug build from `cargo run` can run next to it, but it
records the same clipboard, so quit the installed copy from the tray while testing.

### Publishing a release

On GitHub, open Releases and click Draft a new release, then:

| From `releases\` | What to do |
|---|---|
| `Rustclip.exe` | upload it, always with this exact name: it's the main download, and what automatic updates download |
| `Rustclip-v<version>-windows-x64.zip` | upload it: the same installer as a zip |
| `notes.md` | don't upload it: copy its title and tag into the form, tick Set as a pre-release if its label says so, and paste the text below `---` into the description |
| `install.cmd`, `install.ps1`, `uninstall.ps1` | don't upload them: they're already in the zip |

GitHub adds "Source code" downloads to every release by itself.

A normal (not pre-) release reaches everyone's computer within a day through automatic
updates, so whoever controls the GitHub account controls what gets installed. Keep two-step
sign-in on.

## How the code is organized

```
Cargo.toml        the project file: name + the libraries ("crates") we use
build.rs          runs before compiling; puts the icon and version number inside the .exe
assets/           the app icon
src/main.rs       starting point: loads data, starts background threads, opens the window
src/store.rs      the history and settings, saved as JSON (+ tests)
src/win.rs        everything that talks to Windows: clipboard, Win+V, tray icon, startup
src/ui.rs         the window you see, drawn with egui (+ tests)
src/editor.rs     the larger preview: text, image editing, drawing and the HTML preview (+ tests)
src/text.rs       code language detection + colors, Base64, find/replace, Windows paths (+ tests)
src/install.rs    installing from the downloaded .exe, and automatic updates from GitHub (+ tests)
installer/        install.cmd / install.ps1 / uninstall.ps1 (per-user install, Installed apps entry; built into the .exe too)
```

### How it works

1. `main.rs` checks that Rustclip isn't already running (a named mutex), loads the `Store`,
   and starts two background threads from `win.rs`.
2. The clipboard thread (`win::spawn_tray`) makes an invisible window and asks Windows to send
   it `WM_CLIPBOARDUPDATE` every time anything is copied. `capture()` then reads the text or
   image with the `arboard` crate, skips password-manager secrets, and saves it. Big images are
   written to PNG files outside the lock, so the UI never freezes.
3. The keyboard thread (`win::spawn_hook`) handles the shortcut. Windows reserves Win+V for its
   own panel, so the normal hotkey API can't register it. Rustclip installs a low-level
   keyboard hook instead, which sees every key press first, swallows the shortcut and tells
   the clipboard thread to open the window. Windows only lets the app you're using hand over
   focus, so `show_main` briefly joins that app's input queue (`AttachThreadInput`) to bring
   Rustclip to the front.
4. The window (`ui.rs`) is redrawn only when something happens: mouse, keys, or a new copy.
   egui is an immediate-mode UI, so each redraw the code describes what the screen should look
   like. Hiding the window cloaks it (invisible and click-through) and turns it into a tool
   window, so it leaves the taskbar and Alt+Tab. A truly hidden window never gets paint
   messages, and eframe would spin the CPU waiting for one; a cloaked one sits idle.

## Known limits

- The shortcut isn't caught while an app running as administrator is in front. Windows hides
  keys typed into elevated windows from normal apps (neither hooks nor `RegisterHotKey` see
  them), so Windows' own panel opens instead. The fix would be a signed build with
  `uiAccess="true"` installed under Program Files.
- The history is one JSON file rewritten on each change, which is fine for thousands of items.
