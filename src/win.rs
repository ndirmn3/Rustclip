use crate::store::{self, Check, Content, FileRef, Item, Shortcut, Store};
use std::cell::Cell;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, CreateMutexW, GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static SHORTCUT: AtomicU32 = AtomicU32::new(0);
static RECORDING: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(true);
static JUST_SHOWN: AtomicBool = AtomicBool::new(false);
static IGNORE_SEQ: AtomicU32 = AtomicU32::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static STORE: OnceLock<Arc<Mutex<Store>>> = OnceLock::new();
static RECORDED: OnceLock<Mutex<Sender<Option<Shortcut>>>> = OnceLock::new();
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

static CLOAKED: AtomicBool = AtomicBool::new(true);
static PREV_FOREGROUND: AtomicIsize = AtomicIsize::new(0);

const WM_APP_OPEN: u32 = WM_APP + 2;
const TIMER_AUTO_CLEAR: usize = 1;
const WM_APP_TRAY: u32 = WM_APP + 3;
const WM_APP_COPY: u32 = WM_APP + 4;
const WM_APP_REHOOK: u32 = WM_APP + 6;
const MASK_KEY: u16 = 0xE8; // unassigned key, sent so Windows doesn't open Start after Win+<key>
const TRAY_CLASS: &str = "RustclipTray";
const THUMB_MAX: u32 = 400;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn repaint() {
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

pub fn init(store: Arc<Mutex<Store>>, recorded: Sender<Option<Shortcut>>) {
    let _ = STORE.set(store);
    let _ = RECORDED.set(Mutex::new(recorded));
}

pub fn set_ui(ctx: eframe::egui::Context, hwnd: isize) {
    let _ = CTX.set(ctx);
    MAIN_HWND.store(hwnd, SeqCst);
    unsafe {
        let pref = DWMWCP_ROUND;
        DwmSetWindowAttribute(hwnd as HWND, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const _ as _, 4);
        cloak(hwnd as HWND, true);
        set_in_taskbar(hwnd as HWND, false);
        ShowWindow(hwnd as HWND, SW_SHOWNOACTIVATE);
    }
}

pub fn already_running(show: bool) -> bool {
    unsafe {
        // The handle is kept open for the life of the process on purpose.
        CreateMutexW(null(), 0, wide(if cfg!(debug_assertions) { "Local\\Rustclip.Dev" } else { "Local\\Rustclip.SingleInstance" }).as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let h = FindWindowW(wide(TRAY_CLASS).as_ptr(), null());
        if show && !h.is_null() {
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(h, WM_APP_OPEN, 0, 0);
        }
        true
    }
}

pub fn set_run_at_login(on: bool) {
    if cfg!(debug_assertions) {
        return; // never register a dev build to run at login
    }
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = wide("Rustclip");
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let value = wide(&format!("\"{}\" --background", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr() as _, (value.len() * 2) as u32);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
}

pub fn is_hidden() -> bool {
    CLOAKED.load(SeqCst)
}

pub fn take_just_shown() -> bool {
    JUST_SHOWN.swap(false, SeqCst)
}

unsafe fn cloak(h: HWND, on: bool) {
    let v: BOOL = on as BOOL;
    DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, &v as *const _ as _, 4);
    CLOAKED.store(on, SeqCst);
}

/// A cloaked window keeps its taskbar button and Alt+Tab entry, so while closed Rustclip is a
/// tool window (it has neither). Windows only rereads that style when the window is shown.
unsafe fn set_in_taskbar(h: HWND, on: bool) {
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    let (add, remove) = if on { (WS_EX_APPWINDOW, WS_EX_TOOLWINDOW) } else { (WS_EX_TOOLWINDOW, WS_EX_APPWINDOW) };
    let new = (ex & !(remove as isize)) | add as isize;
    if new != ex {
        ShowWindow(h, SW_HIDE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, new);
        ShowWindow(h, SW_SHOWNA);
    }
}

/// Hides by cloaking (invisible, not clickable) instead of SW_HIDE: a truly hidden window
/// never gets WM_PAINT, so eframe spins at 100% CPU waiting for a frame.
pub fn main_hwnd() -> isize {
    MAIN_HWND.load(SeqCst)
}

pub fn hide_main() {
    let h = MAIN_HWND.load(SeqCst) as HWND;
    if h.is_null() || CLOAKED.load(SeqCst) {
        return;
    }
    unsafe {
        let had_focus = GetForegroundWindow() == h;
        cloak(h, true);
        if had_focus {
            let prev = PREV_FOREGROUND.load(SeqCst) as HWND;
            let back = if IsWindow(prev) != 0 && IsWindowVisible(prev) != 0 { prev } else { GetShellWindow() };
            SetForegroundWindow(back);
        }
        set_in_taskbar(h, false);
    }
}

pub fn show_main() {
    let h = MAIN_HWND.load(SeqCst) as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        if CLOAKED.load(SeqCst) && IsZoomed(h) == 0 {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            let (w, ht) = (r.right - r.left, r.bottom - r.top);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
            let wa = mi.rcWork;
            let x = (pt.x - w / 2).clamp(wa.left, (wa.right - w).max(wa.left));
            let y = (pt.y - 24).clamp(wa.top, (wa.bottom - ht).max(wa.top));
            SetWindowPos(h, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let fg = GetForegroundWindow();
        if fg != h {
            PREV_FOREGROUND.store(fg as isize, SeqCst);
        }
        if CLOAKED.load(SeqCst) {
            set_in_taskbar(h, true);
        }
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        cloak(h, false);
        // Windows only lets the app you're using change focus. Briefly joining its input
        // queue lets us take focus, so Win+V opens Rustclip in front, ready to type.
        let fg_thread = GetWindowThreadProcessId(fg, null_mut());
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if attached {
            AttachThreadInput(me, fg_thread, 0);
        }
        if GetForegroundWindow() != h {
            // Windows sometimes still refuses. A key press of our own counts as "recent
            // input", which Windows accepts as permission to take focus.
            tap_key(VK_MENU);
            BringWindowToTop(h);
            SetForegroundWindow(h);
        }
    }
    JUST_SHOWN.store(true, SeqCst);
    repaint();
}

pub fn quit() -> ! {
    unsafe {
        let h = TRAY_HWND.load(SeqCst) as HWND;
        if !h.is_null() {
            Shell_NotifyIconW(NIM_DELETE, &tray_data(h));
        }
    }
    std::process::exit(0);
}

fn pack(s: Shortcut) -> u32 {
    s.vk as u32 | (s.win as u32) << 16 | (s.ctrl as u32) << 17 | (s.alt as u32) << 18 | (s.shift as u32) << 19
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, SeqCst);
}

pub fn set_shortcut(s: Shortcut) {
    SHORTCUT.store(pack(s), SeqCst);
}

pub fn set_recording(on: bool) {
    RECORDING.store(on, SeqCst);
    if on {
        unsafe { PostThreadMessageW(HOOK_THREAD.load(SeqCst), WM_APP_REHOOK, 0, 0) };
    }
}

fn is_modifier(vk: u16) -> bool {
    matches!(
        vk,
        VK_LWIN | VK_RWIN | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU | VK_SHIFT | VK_LSHIFT | VK_RSHIFT
    )
}

unsafe fn held(vk: u16) -> bool {
    GetAsyncKeyState(vk as i32) < 0
}

unsafe fn pressed_with(vk: u16) -> Shortcut {
    Shortcut {
        win: held(VK_LWIN) || held(VK_RWIN),
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift: held(VK_SHIFT),
        vk,
    }
}

unsafe fn mask_modifier_release(s: Shortcut) {
    if s.win || s.alt {
        tap_key(MASK_KEY);
    }
}

unsafe fn tap_key(vk: u16) {
    let mut inputs: [INPUT; 2] = std::mem::zeroed();
    for (i, flags) in [0, KEYEVENTF_KEYUP].into_iter().enumerate() {
        inputs[i].r#type = INPUT_KEYBOARD;
        inputs[i].Anonymous.ki.wVk = vk;
        inputs[i].Anonymous.ki.dwFlags = flags;
    }
    SendInput(2, inputs.as_ptr(), size_of::<INPUT>() as i32);
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let vk = (*(lp as *const KBDLLHOOKSTRUCT)).vkCode as u16;
        let down = wp == WM_KEYDOWN as usize || wp == WM_SYSKEYDOWN as usize;
        let target = SHORTCUT.load(SeqCst);
        if down && vk != MASK_KEY && !is_modifier(vk) {
            let s = pressed_with(vk);
            let any_mod = s.win || s.ctrl || s.alt || s.shift;
            if RECORDING.load(SeqCst) {
                if any_mod || vk == VK_ESCAPE {
                    RECORDING.store(false, SeqCst);
                    mask_modifier_release(s);
                    if let Some(tx) = RECORDED.get() {
                        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(any_mod.then_some(s));
                    }
                    repaint();
                    return 1; // swallow it so Windows doesn't act on it
                }
            } else if any_mod && ENABLED.load(SeqCst) && pack(s) == target {
                // Every press (and auto-repeat) just opens / brings to front, which is harmless
                // to repeat. Don't track key-ups: the hook can miss them while focus moves to
                // Rustclip, which used to make the next press look like a repeat and do nothing.
                mask_modifier_release(s);
                PostMessageW(TRAY_HWND.load(SeqCst) as HWND, WM_APP_OPEN, 0, 0);
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

/// Low-level hooks don't see keys while an app running as administrator is focused
/// (Windows' UIPI rule). Fix if needed: sign the exe, install it under Program Files and add
/// uiAccess="true" to its manifest, which lets accessibility-style tools see those keys.
pub fn spawn_hook() {
    std::thread::spawn(|| unsafe {
        HOOK_THREAD.store(GetCurrentThreadId(), SeqCst);
        // Windows silently removes a low-level hook that answers too slowly (e.g. while the PC is
        // busy), after which no shortcut works. Run it at top priority, and reinstall it every
        // 10 minutes and whenever a new shortcut is being recorded.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let install = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), GetModuleHandleW(null()), 0);
        let mut hook = install();
        SetTimer(null_mut(), 0, 10 * 60 * 1000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER || msg.message == WM_APP_REHOOK {
                UnhookWindowsHookEx(hook);
                hook = install();
            }
        }
    });
}

pub fn shortcut_keys(s: Shortcut) -> Vec<String> {
    let mut keys: Vec<String> = [(s.win, "Win"), (s.ctrl, "Ctrl"), (s.alt, "Alt"), (s.shift, "Shift")]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| n.to_string())
        .collect();
    keys.push(key_name(s.vk));
    keys
}

fn key_name(vk: u16) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => (vk as u8 as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => unsafe {
            let mut scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as i32;
            if matches!(vk, VK_INSERT | VK_DELETE | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
                scan |= 0x100; // extended key, otherwise Windows names them after the numpad
            }
            let mut buf = [0u16; 32];
            let n = GetKeyNameTextW(scan << 16, buf.as_mut_ptr(), 32);
            if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { format!("Key {vk}") }
        },
    }
}

pub fn spawn_tray() {
    std::thread::spawn(|| unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide(TRAY_CLASS);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(tray_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        TRAY_HWND.store(h as isize, SeqCst);
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), SeqCst);
        add_tray_icon(h);
        AddClipboardFormatListener(h);
        capture();
        auto_clear();
        SetTimer(h, TIMER_AUTO_CLEAR, 60 * 60 * 1000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

unsafe extern "system" fn tray_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => capture(),
        WM_APP_OPEN => show_main(),
        WM_TIMER if wp == TIMER_AUTO_CLEAR => auto_clear(),
        WM_APP_COPY => copy_item(wp as u64),
        WM_APP_TRAY => match lp as u32 {
            WM_LBUTTONUP => show_main(),
            WM_RBUTTONUP => tray_menu(h),
            _ => {}
        },
        WM_COMMAND => match wp & 0xFFFF {
            1 => show_main(),
            2 => quit(),
            _ => {}
        },
        m if m != 0 && m == TASKBAR_CREATED.load(SeqCst) => add_tray_icon(h),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}

fn auto_clear() {
    if let Some(store) = STORE.get() {
        if lock(store).prune(chrono::Local::now().timestamp()) > 0 {
            repaint();
        }
    }
}

unsafe fn tray_data(h: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = h;
    n.uID = 1;
    n
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let max = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(max)) {
        *d = c;
    }
}

unsafe fn add_tray_icon(h: HWND) {
    let mut n = tray_data(h);
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_APP_TRAY;
    let size = GetSystemMetrics(SM_CXSMICON);
    n.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, size, size, 0) as HICON;
    copy_wide(&mut n.szTip, "Rustclip");
    Shell_NotifyIconW(NIM_ADD, &n);
}

unsafe fn tray_menu(h: HWND) {
    let m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, 1, wide("Open Rustclip").as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, 2, wide("Quit").as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(h);
    TrackPopupMenu(m, TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
    PostMessageW(h, WM_NULL, 0, 0);
    DestroyMenu(m);
}

fn notify(title: &str, text: &str) {
    unsafe {
        let h = TRAY_HWND.load(SeqCst) as HWND;
        let mut n = tray_data(h);
        n.uFlags = NIF_INFO;
        n.dwInfoFlags = NIIF_WARNING;
        copy_wide(&mut n.szInfoTitle, title);
        copy_wide(&mut n.szInfo, text);
        Shell_NotifyIconW(NIM_MODIFY, &n);
    }
}

/// Password managers mark secrets with these formats; we must not save them.
unsafe fn is_private() -> bool {
    let fmt = |name: &str| RegisterClipboardFormatW(wide(name).as_ptr());
    if IsClipboardFormatAvailable(fmt("ExcludeClipboardContentFromMonitorProcessing")) != 0
        || IsClipboardFormatAvailable(fmt("Clipboard Viewer Ignore")) != 0
    {
        return true;
    }
    let can = fmt("CanIncludeInClipboardHistory");
    if IsClipboardFormatAvailable(can) == 0 {
        return false;
    }
    if OpenClipboard(null_mut()) == 0 {
        return true;
    }
    let mut allowed = true;
    let data = GetClipboardData(can);
    if !data.is_null() {
        let p = GlobalLock(data) as *const u32;
        if !p.is_null() {
            allowed = *p != 0;
            GlobalUnlock(data);
        }
    }
    CloseClipboard();
    !allowed
}

thread_local! {
    static LAST_SEQ: Cell<u32> = const { Cell::new(0) };
    // Hash of the item we last put back on the clipboard. Some apps re-render the clipboard
    // after we write it (new sequence number, same content); this stops that being re-saved.
    static LAST_WRITE: Cell<u64> = const { Cell::new(0) };
}

fn is_own_write(hash: u64) -> bool {
    let own = LAST_WRITE.get() == hash;
    if !own {
        LAST_WRITE.set(0);
    }
    own
}

unsafe fn capture() {
    let seq = GetClipboardSequenceNumber();
    if seq == LAST_SEQ.get() || seq == IGNORE_SEQ.load(SeqCst) {
        return;
    }
    LAST_SEQ.set(seq);
    let Some(store) = STORE.get() else { return };
    if !ENABLED.load(SeqCst) {
        return;
    }
    if is_private() {
        return;
    }
    let Ok(mut cb) = arboard::Clipboard::new() else { return };
    let now = chrono::Local::now().timestamp();

    let full = |notify_user: bool| {
        if notify_user {
            let limit = lock(store).settings.limit;
            notify(
                "Rustclip is full",
                &format!("History reached {limit} items, so new copies aren't being saved. Delete some items or raise the limit in Settings."),
            );
        }
    };

    const CF_DIB: u32 = 8;
    let listed = if IsClipboardFormatAvailable(CF_DIB) != 0 { Vec::new() } else { cb.get().file_list().unwrap_or_default() };
    let files: Vec<FileRef> = listed.into_iter().map(|p| FileRef { dir: p.is_dir(), path: p.to_string_lossy().to_string() }).collect();
    if !files.is_empty() {
        let hash = store::files_hash(&files);
        if is_own_write(hash) {
            return;
        }
        let mut s = lock(store);
        match s.check(hash, now) {
            Check::New(id) => {
                let bytes = files.iter().map(|f| f.path.len() as u64).sum();
                s.insert(Item { id, hash, time: now, bytes, protected: false, content: Content::Files { files } });
            }
            Check::Full { notify } => {
                drop(s);
                full(notify);
            }
            Check::Moved => {}
        }
    } else if let Ok(text) = cb.get_text() {
        if text.trim().is_empty() {
            return;
        }
        let hash = store::hash(b'T', text.as_bytes());
        if is_own_write(hash) {
            return;
        }
        let mut s = lock(store);
        match s.check(hash, now) {
            Check::New(id) => {
                let bytes = text.len() as u64;
                s.insert(Item { id, hash, time: now, bytes, protected: false, content: Content::Text { text } });
            }
            Check::Full { notify } => {
                drop(s);
                full(notify);
            }
            Check::Moved => {}
        }
    } else if let Ok(img) = cb.get_image() {
        let (w, h) = (img.width as u32, img.height as u32);
        let hash = store::hash(b'I', &img.bytes) ^ ((w as u64) << 32 | h as u64);
        if is_own_write(hash) {
            return;
        }
        let check = lock(store).check(hash, now);
        match check {
            Check::New(id) => {
                let (full_path, thumb_path) = {
                    let s = lock(store);
                    (s.image_path(id), s.thumb_path(id))
                };
                if let Some(bytes) = save_image(img.bytes.into_owned(), w, h, &full_path, &thumb_path) {
                    lock(store).insert(Item { id, hash, time: now, bytes, protected: false, content: Content::Image { width: w, height: h } });
                }
            }
            Check::Full { notify } => full(notify),
            Check::Moved => {}
        }
    }
    repaint();
}

fn save_image(rgba: Vec<u8>, w: u32, h: u32, full: &Path, thumb_base: &Path) -> Option<u64> {
    write_image(image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, rgba)?), full, thumb_base)
}

fn write_image(img: image::DynamicImage, full: &Path, thumb_base: &Path) -> Option<u64> {
    use image::DynamicImage;
    let opaque = img.as_rgba8().map_or(!img.color().has_alpha(), |r| r.pixels().all(|p| p[3] == 255));
    let img = if opaque { DynamicImage::ImageRgb8(img.into_rgb8()) } else { img };
    match full.extension().and_then(|e| e.to_str()) {
        Some("jpg") => {
            let rgb = if opaque { img.to_rgb8() } else { flatten_on_white(&img) };
            let file = BufWriter::new(File::create(full).ok()?);
            rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(file, 90)).ok()?;
        }
        Some("webp") => {
            let file = BufWriter::new(File::create(full).ok()?);
            img.write_with_encoder(image::codecs::webp::WebPEncoder::new_lossless(file)).ok()?;
        }
        _ => write_png(&img, full)?,
    }

    let (w, h) = (img.width(), img.height());
    let small = if w.max(h) > THUMB_MAX { img.thumbnail(THUMB_MAX, THUMB_MAX) } else { img };
    let thumb = thumb_base.with_extension(if opaque { "jpg" } else { "png" });
    let _ = std::fs::remove_file(thumb_base.with_extension(if opaque { "png" } else { "jpg" }));
    if opaque {
        let file = BufWriter::new(File::create(&thumb).ok()?);
        small.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(file, 85)).ok()?;
    } else {
        write_png(&small, &thumb)?;
    }
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    Some(size(full) + size(&thumb))
}

fn flatten_on_white(img: &image::DynamicImage) -> image::RgbImage {
    let rgba = img.to_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        let a = p[3] as u32;
        image::Rgb([0, 1, 2].map(|c| ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8))
    })
}

static SAVE_LOCK: Mutex<()> = Mutex::new(());
static SAVE_GEN: AtomicU32 = AtomicU32::new(0);

pub fn save_edited(id: u64, img: image::DynamicImage, format: &'static str) {
    let gen = SAVE_GEN.fetch_add(1, SeqCst) + 1;
    std::thread::spawn(move || {
        let _one_at_a_time = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Some(store) = STORE.get() else { return };
        if SAVE_GEN.load(SeqCst) != gen {
            return;
        }
        let (images, thumb) = {
            let s = lock(store);
            (s.dir.join("images"), s.thumb_path(id))
        };
        let full = images.join(format!("{id}.{format}"));
        let Some(bytes) = write_image(img, &full, &thumb) else { return };
        for ext in store::IMAGE_EXTS.iter().filter(|e| **e != format) {
            let _ = std::fs::remove_file(images.join(format!("{id}.{ext}")));
        }
        let Ok(saved) = image::open(&full).map(|i| i.into_rgba8()) else { return };
        let (w, h) = saved.dimensions();
        let hash = store::hash(b'I', saved.as_raw()) ^ ((w as u64) << 32 | h as u64);
        lock(store).set_image(id, w, h, hash, bytes);
        repaint();
    });
}

pub fn saving() -> bool {
    SAVE_LOCK.try_lock().is_err()
}

pub fn open(target: &str) {
    const RUNNABLE: [&str; 13] = ["exe", "bat", "cmd", "com", "ps1", "vbs", "vbe", "js", "jse", "wsf", "msi", "scr", "lnk"];
    let ext = Path::new(target).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let is_link = target.starts_with("http://") || target.starts_with("https://");
    unsafe {
        if !is_link && RUNNABLE.contains(&ext.as_str()) {
            reveal(target);
        } else {
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
    }
}

pub fn held_ctrl_shift() -> (bool, bool) {
    let down = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
    (down(VK_CONTROL), down(VK_SHIFT))
}

pub fn reveal(path: &str) {
    let args = wide(&format!("/select,\"{path}\""));
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), args.as_ptr(), null(), SW_SHOWNORMAL) };
}

pub fn animations_on() -> bool {
    let mut on: BOOL = 1;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut BOOL as *mut _, 0) };
    on != 0
}

pub fn open_at_line(path: &Path, line: usize) {
    let file = path.to_string_lossy().to_string();
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let hr = unsafe { AssocQueryStringW(0, ASSOCSTR_EXECUTABLE, wide(".json").as_ptr(), wide("open").as_ptr(), buf.as_mut_ptr(), &mut len) };
    let app = (hr == 0).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize])));
    let name = app.as_ref().and_then(|a| a.file_name()).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let args = match name.as_str() {
        "code.exe" | "code - insiders.exe" | "vscodium.exe" | "cursor.exe" | "windsurf.exe" => vec!["-g".to_string(), format!("{file}:{line}")],
        "notepad++.exe" => vec![format!("-n{line}"), file.clone()],
        "sublime_text.exe" => vec![format!("{file}:{line}")],
        "" => return drop(std::process::Command::new("notepad.exe").arg(&file).spawn()),
        _ => return open(&file),
    };
    if let Some(app) = app {
        let _ = std::process::Command::new(app).args(args).spawn();
    }
}

fn write_png(img: &image::DynamicImage, path: &Path) -> Option<()> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let file = BufWriter::new(File::create(path).ok()?);
    img.write_with_encoder(PngEncoder::new_with_quality(file, CompressionType::Default, FilterType::Adaptive)).ok()
}

pub fn request_copy(id: u64) {
    unsafe { PostMessageW(TRAY_HWND.load(SeqCst) as HWND, WM_APP_COPY, id as usize, 0) };
}

unsafe fn copy_item(id: u64) {
    let Some(store) = STORE.get() else { return };
    let (content, hash, path) = {
        let s = lock(store);
        let Some(it) = s.items.iter().find(|i| i.id == id) else { return };
        (it.content.clone(), it.hash, s.image_path(id))
    };
    let Ok(mut cb) = arboard::Clipboard::new() else { return };
    let ok = match content {
        Content::Text { text } => cb.set_text(text).is_ok(),
        Content::Image { .. } => image::open(&path).map(|i| i.into_rgba8()).is_ok_and(|i| {
            let (width, height) = (i.width() as usize, i.height() as usize);
            cb.set_image(arboard::ImageData { width, height, bytes: i.into_raw().into() }).is_ok()
        }),
        Content::Files { files } => cb.set().file_list(&files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>()).is_ok(),
    };
    if ok {
        // Our own write triggers WM_CLIPBOARDUPDATE; remember it so it isn't saved again.
        IGNORE_SEQ.store(GetClipboardSequenceNumber(), SeqCst);
        LAST_WRITE.set(hash);
    }
}

