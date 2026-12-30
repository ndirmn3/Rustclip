use crate::store::Store;
use crate::win;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONQUESTION, MB_YESNO};

const REPO: &str = "ndirmn3/Rustclip";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NO_WINDOW: u32 = 0x0800_0000;
const DAY: i64 = 24 * 60 * 60;

static STATUS: Mutex<String> = Mutex::new(String::new());
static LAST_CHECK: AtomicI64 = AtomicI64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static AVAILABLE: Mutex<Option<(String, String)>> = Mutex::new(None);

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
    win::repaint();
}

pub fn can_update() -> bool {
    !cfg!(debug_assertions) && is_installed()
}

pub fn busy() -> bool {
    BUSY.load(SeqCst)
}

pub fn available() -> Option<String> {
    AVAILABLE.lock().ok()?.as_ref().map(|(tag, _)| tag.clone())
}

pub fn check_now() {
    in_background(|| {
        latest();
    });
}

pub fn update_now() {
    in_background(|| {
        let found = AVAILABLE.lock().ok().and_then(|a| a.clone()).or_else(latest);
        let Some(exe) = found.and_then(|(tag, url)| download(&tag, &url)) else { return };
        set_status("Installing…");
        if run_installer(&exe, false) {
            win::quit();
        }
        set_status("Couldn't start the installer");
    });
}

fn in_background(f: impl FnOnce() + Send + 'static) {
    if BUSY.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        f();
        BUSY.store(false, SeqCst);
        win::repaint();
    });
}

pub fn check_soon() {
    LAST_CHECK.store(0, SeqCst);
}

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
        if BUSY.swap(true, SeqCst) {
            continue;
        }
        let exe = latest().and_then(|(tag, url)| download(&tag, &url).map(|exe| (tag, exe)));
        BUSY.store(false, SeqCst);
        let Some((tag, exe)) = exe else { continue };
        set_status(&format!("{tag} installs the next time you close Rustclip"));
        while on() && (!win::is_hidden() || win::saving() || busy()) {
            std::thread::sleep(Duration::from_secs(5));
        }
        if on() && !BUSY.swap(true, SeqCst) {
            if run_installer(&exe, true) {
                win::quit();
            }
            BUSY.store(false, SeqCst);
        }
    });
}

fn latest() -> Option<(String, String)> {
    set_status("Checking for updates…");
    let fail = |s: &str| {
        set_status(s);
        None
    };
    let Some(json) = curl(&[&format!("https://api.github.com/repos/{REPO}/releases/latest")]) else {
        return fail("Couldn't reach GitHub. Check your internet connection.");
    };
    let v: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
    let tag = v["tag_name"].as_str().unwrap_or_default();
    if !is_newer(tag, VERSION) {
        return fail(&format!("You're up to date (v{VERSION})"));
    }
    let asset = v["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("Rustclip.exe"))));
    // Only ever download from this project's own releases.
    let Some(url) = asset.and_then(|a| a["browser_download_url"].as_str()).filter(|u| u.starts_with(&format!("https://github.com/{REPO}/releases/download/")))
    else {
        return fail(&format!("{tag} is out, but has no Rustclip.exe to download"));
    };
    let found = (tag.to_string(), url.to_string());
    if let Ok(mut a) = AVAILABLE.lock() {
        *a = Some(found.clone());
    }
    set_status(&format!("{tag} is available (you have v{VERSION})"));
    Some(found)
}

fn download(tag: &str, url: &str) -> Option<PathBuf> {
    set_status(&format!("Downloading {tag}…"));
    let dir = std::env::temp_dir().join("Rustclip-install");
    let exe = dir.join("Rustclip.exe");
    let part = dir.join("Rustclip.part");
    let ok = std::fs::create_dir_all(&dir).is_ok()
        && curl(&["-o", &part.to_string_lossy(), url]).is_some()
        && std::fs::read(&part).is_ok_and(|b| b.len() > 500_000 && b.starts_with(b"MZ"))
        && std::fs::rename(&part, &exe).is_ok();
    if !ok {
        set_status("Download failed. Check your internet connection.");
        return None;
    }
    Some(exe)
}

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
