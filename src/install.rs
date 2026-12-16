//! Installing Rustclip from the downloaded .exe, and automatic updates from GitHub Releases.
//! Both run the installer scripts in installer\, which are built into the .exe.

use crate::store::Store;
use crate::win;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONQUESTION, MB_YESNO};

const REPO: &str = "ndirmn3/Rustclip";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NO_WINDOW: u32 = 0x0800_0000; // CREATE_NO_WINDOW: no console window flashes up
const DAY: i64 = 24 * 60 * 60;

static STATUS: Mutex<String> = Mutex::new(String::new());
static LAST_CHECK: AtomicI64 = AtomicI64::new(0);

fn install_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Rustclip")
}

fn is_installed() -> bool {
    let dir = install_dir().to_string_lossy().to_string();
    std::env::current_exe().is_ok_and(|e| e.parent().is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&dir)))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Run from anywhere but the install folder (e.g. Downloads): asks whether to install.
/// Returns true when the installer was started, so this copy should exit.
pub fn offer_install() -> bool {
    if cfg!(debug_assertions) || is_installed() {
        return false;
    }
    let text = format!(
        "Install Rustclip {VERSION} for your Windows account?\n\n\
         It goes in {} and appears in Settings > Installed apps, the Start menu and the desktop. \
         No admin rights needed.\n\nYes: install it.\nNo: just run this copy without installing.",
        install_dir().display()
    );
    let yes = unsafe { MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("Rustclip").as_ptr(), MB_YESNO | MB_ICONQUESTION) } == IDYES;
    yes && std::env::current_exe().is_ok_and(|exe| run_installer(&exe, false))
}

/// Puts `exe` and the installer scripts in a temp folder and starts install.ps1 from there.
/// install.ps1 closes the running Rustclip, copies the new one into place and starts it.
fn run_installer(exe: &Path, update: bool) -> bool {
    let dir = std::env::temp_dir().join("Rustclip-install");
    let ok = std::fs::create_dir_all(&dir).is_ok()
        && (exe == dir.join("Rustclip.exe") || std::fs::copy(exe, dir.join("Rustclip.exe")).is_ok())
        && std::fs::write(dir.join("install.ps1"), include_str!("../installer/install.ps1")).is_ok()
        && std::fs::write(dir.join("uninstall.ps1"), include_str!("../installer/uninstall.ps1")).is_ok();
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"]).arg(dir.join("install.ps1"));
    if update {
        cmd.arg("-Update");
    }
    ok && cmd.creation_flags(NO_WINDOW).spawn().is_ok()
}

// ---------------------------------------------------------------- automatic updates

/// What Settings shows under "Automatic updates".
pub fn status() -> String {
    if cfg!(debug_assertions) {
        "Off in development builds".into()
    } else if !is_installed() {
        "Only the installed copy updates itself".into()
    } else {
        STATUS.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

fn set_status(s: &str) {
    if let Ok(mut st) = STATUS.lock() {
        *st = s.to_string();
    }
}

/// Check within a minute (after the setting is turned on).
pub fn check_soon() {
    LAST_CHECK.store(0, SeqCst);
}

/// Once a day (first a minute after start), looks for a newer release on GitHub. A new version is downloaded
/// right away but installed only while the window is closed, then Rustclip restarts in the tray.
pub fn spawn_updater(store: Arc<Mutex<Store>>) {
    if cfg!(debug_assertions) || !is_installed() {
        return;
    }
    set_status(&format!("Rustclip v{VERSION}"));
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        let on = || win::lock(&store).settings.auto_update;
        let now = chrono::Local::now().timestamp();
        if !on() || now - LAST_CHECK.load(SeqCst) < DAY {
            continue;
        }
        LAST_CHECK.store(now, SeqCst);
        let Some(exe) = download_update() else { continue };
        while on() && (!win::is_hidden() || win::saving()) {
            std::thread::sleep(Duration::from_secs(5));
        }
        if on() && run_installer(&exe, true) {
            win::quit();
        }
    });
}

/// Downloads the latest release's Rustclip.exe if it's newer than this one.
fn download_update() -> Option<PathBuf> {
    set_status("Checking for updates…");
    let fail = |s: &str| {
        set_status(s);
        None
    };
    let Some(json) = curl(&[&format!("https://api.github.com/repos/{REPO}/releases/latest")]) else {
        return fail("Couldn't reach GitHub. Trying again tomorrow.");
    };
    let v: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
    let tag = v["tag_name"].as_str().unwrap_or_default();
    if !is_newer(tag, VERSION) {
        return fail(&format!("Up to date (v{VERSION})"));
    }
    let asset = v["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("Rustclip.exe"))));
    // Only ever download from this project's own releases.
    let Some(url) = asset.and_then(|a| a["browser_download_url"].as_str()).filter(|u| u.starts_with(&format!("https://github.com/{REPO}/releases/download/")))
    else {
        return fail(&format!("{tag} is out, but has no Rustclip.exe to download"));
    };
    set_status(&format!("Downloading {tag}…"));
    let dir = std::env::temp_dir().join("Rustclip-install");
    let exe = dir.join("Rustclip.exe");
    let ok = std::fs::create_dir_all(&dir).is_ok()
        && curl(&["-o", &exe.to_string_lossy(), url]).is_some()
        && std::fs::read(&exe).is_ok_and(|b| b.len() > 500_000 && b.starts_with(b"MZ")); // a real Windows program
    if !ok {
        return fail("Download failed. Trying again tomorrow.");
    }
    set_status(&format!("{tag} installs the next time you close Rustclip"));
    Some(exe)
}

/// Runs Windows' own curl.exe (built into Windows 10 and 11) and returns what it printed.
fn curl(args: &[&str]) -> Option<Vec<u8>> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("curl.exe");
    let out = Command::new(curl)
        .args(["-fsSL", "--max-time", "300", "-A", &format!("Rustclip/{VERSION}")])
        .args(args)
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// "v0.5.1" vs "0.5.0". Tags that aren't plain numbers (like "v1.0-beta") never count as newer.
fn is_newer(tag: &str, current: &str) -> bool {
    let parse = |s: &str| s.trim_start_matches(['v', 'V']).split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>();
    matches!((parse(tag), parse(current)), (Some(t), Some(c)) if t > c)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.5.1", "0.5.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.9.0"));
        assert!(!is_newer("v0.5.0", "0.5.0"));
        assert!(!is_newer("v0.4.9", "0.5.0"));
        assert!(!is_newer("v0.6.0-beta", "0.5.0"));
        assert!(!is_newer("", "0.5.0"));
    }
}
