//! Clipboard history + settings, saved as JSON in %LOCALAPPDATA%\Rustclip.
//! Images live next to it as PNG files: images\<id>.png (full) and <id>.thumb.png (preview).

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// A keyboard shortcut: modifier keys + one Windows virtual-key code.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub win: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u16,
}

impl Default for Shortcut {
    fn default() -> Self {
        Shortcut { win: true, ctrl: false, alt: false, shift: false, vk: b'V' as u16 }
    }
}

/// History limits offered in Settings. 0 means unlimited.
pub const LIMITS: [usize; 5] = [100, 500, 1000, 5000, 0];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)] // missing fields in an older settings.json fall back to defaults
pub struct Settings {
    pub ignore_duplicates: bool,
    pub start_at_login: bool,
    pub limit: usize,
    pub shortcut: Shortcut,
    pub show_preview: bool,
    pub auto_clear_days: i64, // 0 = never
    pub auto_update: bool,
}

/// "Clear history automatically" choices, in days. 0 means never.
pub const AUTO_CLEAR_DAYS: [i64; 5] = [0, 1, 7, 30, 90];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            ignore_duplicates: true,
            start_at_login: true,
            limit: 1000,
            shortcut: Shortcut::default(),
            show_preview: true,
            auto_clear_days: 0,
            auto_update: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Content {
    Text { text: String },
    Image { width: u32, height: u32 },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: u64,
    pub hash: u64,
    pub time: i64, // unix seconds
    pub bytes: u64, // size on disk: text length, or image + thumbnail files
    #[serde(default)]
    pub protected: bool, // protected items survive Delete and Clear history
    #[serde(flatten)]
    pub content: Content,
}

impl Item {
    pub fn text(&self) -> Option<&str> {
        match &self.content {
            Content::Text { text } => Some(text),
            Content::Image { .. } => None,
        }
    }
    pub fn is_link(&self) -> bool {
        self.text().is_some_and(|t| {
            let t = t.trim();
            (t.starts_with("https://") || t.starts_with("http://")) && !t.contains(char::is_whitespace)
        })
    }
}

/// What to do with a freshly copied piece of content.
#[derive(Debug, PartialEq)]
pub enum Check {
    /// Already saved: it was moved to the top.
    Moved,
    /// History is full; `first` is true only the first time, so we notify once.
    Full { first: bool },
    /// Save it under this new id.
    New(u64),
}

pub struct Store {
    pub dir: PathBuf,
    pub items: Vec<Item>, // newest first
    pub settings: Settings,
    pub version: u64, // bumps on every change so the UI knows to refresh
    next_id: u64,
    full_warned: bool,
}

/// Stable 64-bit FNV-1a hash (std's hasher may change between Rust versions,
/// which would break duplicate detection for saved items).
pub fn hash(kind: u8, data: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in std::iter::once(&kind).chain(data) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(dir.join("images"));
        let mut items: Vec<Item> = read_json(&dir.join("history.json")).unwrap_or_default();
        let images = dir.join("images");
        for it in items.iter_mut().filter(|it| it.text().is_none()) {
            it.bytes = image_files(&images, it.id).filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum();
        }
        let settings = read_json(&dir.join("settings.json")).unwrap_or_default();
        let next_id = items.iter().map(|i| i.id).max().map_or(1, |m| m + 1);
        Store { dir, items, settings, version: 1, next_id, full_warned: false }
    }

    /// The full image: PNG unless it was converted to JPEG or WebP in the editor.
    pub fn image_path(&self, id: u64) -> PathBuf {
        let images = self.dir.join("images");
        IMAGE_EXTS.iter().map(|ext| images.join(format!("{id}.{ext}"))).find(|p| p.exists()).unwrap_or_else(|| images.join(format!("{id}.png")))
    }

    /// Edits a text clip in place (it keeps its position in the list).
    pub fn set_text(&mut self, id: u64, text: String) {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.hash = hash(b'T', text.as_bytes());
            it.bytes = text.len() as u64;
            it.content = Content::Text { text };
            self.changed();
        }
    }

    /// Records an edited image (its files are already written).
    pub fn set_image(&mut self, id: u64, width: u32, height: u32, hash: u64, bytes: u64) {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.hash = hash;
            it.bytes = bytes;
            it.content = Content::Image { width, height };
            self.changed();
        }
    }
    /// Thumbnails are JPEG for opaque images (much smaller), PNG when there is transparency.
    pub fn thumb_path(&self, id: u64) -> PathBuf {
        let jpg = self.dir.join("images").join(format!("{id}.thumb.jpg"));
        if jpg.exists() { jpg } else { self.dir.join("images").join(format!("{id}.thumb.png")) }
    }

    /// Total size on disk of these items.
    pub fn size_of<'a>(items: impl Iterator<Item = &'a Item>) -> u64 {
        items.map(|i| i.bytes).sum()
    }

    pub fn set_protected(&mut self, ids: &HashSet<u64>, on: bool) {
        for it in self.items.iter_mut().filter(|it| ids.contains(&it.id)) {
            it.protected = on;
        }
        self.changed();
    }

    pub fn is_full(&self) -> bool {
        self.settings.limit != 0 && self.items.len() >= self.settings.limit
    }

    /// Step 1 of saving a copy: handle duplicates and the limit, or reserve an id.
    pub fn check(&mut self, hash: u64, now: i64) -> Check {
        // Copying the newest item again never adds a duplicate, even with duplicates allowed
        // (apps that announce one copy twice, or Rustclip re-reading the clipboard at start).
        if self.items.first().is_some_and(|it| it.hash == hash) {
            self.items[0].time = now;
            self.changed();
            return Check::Moved;
        }
        if self.settings.ignore_duplicates {
            if let Some(i) = self.items.iter().position(|it| it.hash == hash) {
                let mut it = self.items.remove(i);
                it.time = now;
                self.items.insert(0, it);
                self.changed();
                return Check::Moved;
            }
        }
        if self.is_full() {
            let first = !self.full_warned;
            self.full_warned = true;
            return Check::Full { first };
        }
        self.full_warned = false;
        self.next_id += 1;
        Check::New(self.next_id - 1)
    }

    /// Step 2: add the item (images are written to disk between step 1 and 2,
    /// outside the lock, so the UI never waits on PNG encoding).
    pub fn insert(&mut self, item: Item) {
        self.items.insert(0, item);
        self.changed();
    }

    /// "Clear history automatically": deletes unprotected items older than the setting.
    pub fn prune(&mut self, now: i64) -> usize {
        let days = self.settings.auto_clear_days;
        if days <= 0 {
            return 0;
        }
        let cutoff = now - days * 86_400;
        let old: HashSet<u64> = self.items.iter().filter(|it| it.time < cutoff).map(|it| it.id).collect();
        if old.is_empty() { 0 } else { self.delete(&old) }
    }

    /// Deletes the given items except protected ones. Returns how many were deleted.
    pub fn delete(&mut self, ids: &HashSet<u64>) -> usize {
        let doomed = |it: &Item| ids.contains(&it.id) && !it.protected;
        let images = self.dir.join("images");
        for it in self.items.iter().filter(|it| doomed(it)) {
            for p in image_files(&images, it.id) {
                let _ = fs::remove_file(p);
            }
        }
        let before = self.items.len();
        self.items.retain(|it| !doomed(it));
        self.changed();
        before - self.items.len()
    }

    pub fn save_settings(&mut self) {
        write_json(&self.dir.join("settings.json"), &self.settings);
        self.version += 1;
    }

    fn changed(&mut self) {
        self.version += 1;
        // shortcut: rewrites the whole file on each change; fine up to a few thousand items,
        // switch to SQLite if histories get much bigger.
        write_json(&self.dir.join("history.json"), &self.items);
    }
}

pub const IMAGE_EXTS: [&str; 3] = ["png", "jpg", "webp"];

fn image_files(images: &Path, id: u64) -> impl Iterator<Item = PathBuf> + '_ {
    IMAGE_EXTS.into_iter().chain(["thumb.png", "thumb.jpg"]).map(move |ext| images.join(format!("{id}.{ext}")))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let data = fs::read(path).ok()?;
    match serde_json::from_slice(&data) {
        Ok(v) => Some(v),
        Err(_) => {
            // Keep the unreadable file instead of overwriting it.
            let _ = fs::rename(path, path.with_extension("json.bak"));
            None
        }
    }
}

/// Write to a temp file then rename, so a crash mid-write never corrupts the history.
fn write_json<T: Serialize>(path: &Path, value: &T) {
    let tmp = path.with_extension("tmp");
    if let Ok(data) = serde_json::to_vec(value) {
        if fs::write(&tmp, data).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("rustclip-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store::open(dir)
    }

    fn add_text(s: &mut Store, text: &str) -> Check {
        let h = hash(b'T', text.as_bytes());
        let c = s.check(h, 0);
        if let Check::New(id) = c {
            s.insert(Item { id, hash: h, time: 0, bytes: 1, protected: false, content: Content::Text { text: text.into() } });
        }
        c
    }

    #[test]
    fn duplicates_move_to_top_when_ignored() {
        let mut s = temp_store("dup");
        add_text(&mut s, "a");
        add_text(&mut s, "b");
        assert_eq!(add_text(&mut s, "a"), Check::Moved);
        assert_eq!(s.items.len(), 2);
        assert_eq!(s.items[0].text(), Some("a"));

        s.settings.ignore_duplicates = false;
        assert!(matches!(add_text(&mut s, "b"), Check::New(_)));
        assert_eq!(s.items.len(), 3);
        // ...but re-copying the newest item never duplicates it.
        assert_eq!(add_text(&mut s, "b"), Check::Moved);
        assert_eq!(s.items.len(), 3);
    }

    #[test]
    fn auto_clear_removes_old_unprotected_items() {
        let mut s = temp_store("prune");
        add_text(&mut s, "old");
        add_text(&mut s, "old-protected");
        add_text(&mut s, "new");
        s.items[0].time = 10 * 86_400; // "new" copied on day 10, the others on day 0
        s.items[1].protected = true;
        assert_eq!(s.prune(10 * 86_400), 0); // Never by default
        s.settings.auto_clear_days = 7;
        assert_eq!(s.prune(10 * 86_400), 1);
        let left: Vec<_> = s.items.iter().filter_map(|i| i.text()).collect();
        assert_eq!(left, ["new", "old-protected"]);
    }

    #[test]
    fn full_history_blocks_new_items_and_warns_once() {
        let mut s = temp_store("full");
        s.settings.limit = 2;
        add_text(&mut s, "a");
        add_text(&mut s, "b");
        assert_eq!(add_text(&mut s, "c"), Check::Full { first: true });
        assert_eq!(add_text(&mut s, "d"), Check::Full { first: false });
        assert_eq!(add_text(&mut s, "a"), Check::Moved); // duplicates still work when full
        s.settings.limit = 0;
        assert!(matches!(add_text(&mut s, "c"), Check::New(_)));
    }

    #[test]
    fn protected_items_survive_delete() {
        let mut s = temp_store("protect");
        add_text(&mut s, "keep");
        add_text(&mut s, "drop");
        let keep = s.items[1].id;
        s.set_protected(&HashSet::from([keep]), true);
        let all: HashSet<u64> = s.items.iter().map(|i| i.id).collect();
        assert_eq!(s.delete(&all), 1);
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].text(), Some("keep"));
        assert!(Store::open(s.dir.clone()).items[0].protected); // saved to disk
    }

    #[test]
    fn edited_text_keeps_its_place_and_is_saved() {
        let mut s = temp_store("edit");
        add_text(&mut s, "first");
        add_text(&mut s, "second");
        let id = s.items[1].id;
        s.set_text(id, "edited".into());
        assert_eq!(s.items[1].text(), Some("edited"));
        assert_eq!(s.items[1].hash, hash(b'T', b"edited"));
        assert_eq!(Store::open(s.dir.clone()).items[1].text(), Some("edited"));
        // Copying the edited text again counts as a duplicate of it.
        assert_eq!(add_text(&mut s, "edited"), Check::Moved);
    }

    #[test]
    fn history_survives_reopen() {
        let mut s = temp_store("reopen");
        add_text(&mut s, "hello");
        let s2 = Store::open(s.dir.clone());
        assert_eq!(s2.items[0].text(), Some("hello"));
        assert!(matches!(add_text(&mut temp_store("x"), "y"), Check::New(1)));
    }
}
