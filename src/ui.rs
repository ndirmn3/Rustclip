//! The window: title bar with search, sidebar, history list, preview pane, settings.
//! Visual language follows the Files-app reference: light gray chrome, a white content
//! card with a rounded top-left corner, Segoe UI text and Segoe Fluent icons.

#[path = "editor.rs"]
mod editor; // the larger preview: edit text and images

use crate::store::{Content, Item, Shortcut, Store, AUTO_CLEAR_DAYS, LIMITS};
use crate::text::{self as txt, Lang};
use crate::win::{self, lock};
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions,
    FontFamily, FontId, Id, Key, Layout, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, TextWrapMode,
    TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, ViewportCommand, WidgetInfo, WidgetType,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

// Colors sampled from the reference screenshot.
const BG: Color32 = Color32::from_rgb(0xF3, 0xF3, 0xF3);
const CARD: Color32 = Color32::from_rgb(0xFC, 0xFC, 0xFC);
const BORDER: Color32 = Color32::from_rgb(0xE5, 0xE5, 0xE5);
const SEARCH_BG: Color32 = Color32::from_rgb(0xE9, 0xE9, 0xE9);
const TEXT: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);
const SUBTLE: Color32 = Color32::from_rgb(0x5F, 0x5F, 0x5F);
const NAV_HOVER: Color32 = Color32::from_rgb(0xEA, 0xEA, 0xEA);
const NAV_SELECTED: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE6);
const ROW_HOVER: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF2);
const ROW_SELECTED: Color32 = Color32::from_rgb(0xE8, 0xE8, 0xE8);
const ACCENT: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);
const BLUE: Color32 = Color32::from_rgb(0x3A, 0x7B, 0xD5);
const PINK: Color32 = Color32::from_rgb(0xC2, 0x4F, 0xA3);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0x9A, 0x4E);
const AMBER: Color32 = Color32::from_rgb(0xE0, 0xA1, 0x1B);

// Segoe Fluent Icons code points.
const I_SEARCH: char = '\u{E721}';
const I_HOME: char = '\u{E80F}';
const I_PIN: char = '\u{E718}';
const I_DOC: char = '\u{E8A5}';
const I_PHOTO: char = '\u{EB9F}';
const I_LINK: char = '\u{E71B}';
const I_DRIVE: char = '\u{EDA2}';
const I_SETTINGS: char = '\u{E713}';
const I_DELETE: char = '\u{E74D}';
const I_SELECT_ALL: char = '\u{E8B3}';
const I_CLEAR_SEL: char = '\u{E8E6}';
const I_PANE: char = '\u{E8A0}';
const I_CHECK: char = '\u{E73E}';
const I_CHEVRON: char = '\u{E76C}';
const I_UP: char = '\u{E74A}';
const I_WARN: char = '\u{E7BA}';
const I_KEYBOARD: char = '\u{E765}';
const I_DUP: char = '\u{E8C8}';
const I_LIMIT: char = '\u{E9D9}';
const I_POWER: char = '\u{E7E8}';
const I_UPDATE: char = '\u{E895}'; // Sync
const I_FOLDER: char = '\u{E8B7}';
const I_QUIT: char = '\u{E711}';
const I_LOCK: char = '\u{E72E}';
const I_CLEAR_AUTO: char = '\u{E823}'; // Recent (clock)
const I_MIN: char = '\u{E921}';
const I_MAX: char = '\u{E922}';
const I_RESTORE: char = '\u{E923}';
const I_CLOSE: char = '\u{E8BB}';

const TITLE_H: f32 = 44.0;
const SIDEBAR_W: f32 = 228.0;
const PREVIEW_W: f32 = 270.0;
const ROW_H: f32 = 36.0;
const MAX_THUMBS: usize = 400;

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Text,
    Images,
    Links,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Filter::All => "All items",
            Filter::Text => "Text",
            Filter::Images => "Images",
            Filter::Links => "Links",
        }
    }
    fn matches(self, it: &Item) -> bool {
        match self {
            Filter::All => true,
            Filter::Text => it.text().is_some() && !it.is_link(),
            Filter::Images => it.text().is_none(),
            Filter::Links => it.is_link(),
        }
    }
}

pub struct App {
    store: Arc<Mutex<Store>>,
    recorded: Receiver<Option<Shortcut>>,
    settings_page: bool,
    filter: Filter,
    search: String,
    focus_search: bool,
    selected: HashSet<u64>,
    anchor: Option<u64>,
    cursor: Option<usize>, // keyboard position in `shown`
    preview: Option<u64>,
    shown: Vec<usize>, // indices into store.items that pass filter + search
    shown_key: (u64, String, u8),
    thumbs: HashMap<u64, (u64, Option<TextureHandle>)>, // id -> (item hash, texture)
    preview_tex: Option<(u64, TextureHandle)>,          // (item hash, texture)
    langs: HashMap<u64, (u64, Option<Lang>)>,            // id -> (item hash, detected code language)
    preview_path: Option<(u64, Option<String>)>,         // (item hash, Windows path in it)
    editor: Option<editor::Editor>,
    logo: TextureHandle,
    recording: bool,
    toast: Option<(String, f64)>,
    confirm_clear_until: f64,
    confirm_quit_until: f64,
    pending_delete: bool, // set by the right-click menu, applied after the list is drawn
    pending_protect: Option<u64>,
    scroll_to: Option<f32>,
    scroll_offset: f32,
    list_height: f32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, store: Arc<Mutex<Store>>, recorded: Receiver<Option<Shortcut>>, show: bool) -> App {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let ctx = &cc.egui_ctx;
        setup_style(ctx);
        let hwnd = match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        win::set_ui(ctx.clone(), hwnd);
        if show {
            win::show_main();
        }
        let logo = image::load_from_memory(include_bytes!("../assets/rustclip.png")).expect("bundled logo").into_rgba8();
        let logo = ctx.load_texture(
            "logo",
            ColorImage::from_rgba_unmultiplied([logo.width() as usize, logo.height() as usize], &logo),
            TextureOptions::LINEAR,
        );
        App {
            store,
            recorded,
            settings_page: false,
            filter: Filter::All,
            search: String::new(),
            focus_search: show,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            preview: None,
            shown: Vec::new(),
            shown_key: (0, String::new(), 0),
            thumbs: HashMap::new(),
            preview_tex: None,
            langs: HashMap::new(),
            preview_path: None,
            editor: None,
            logo,
            recording: false,
            toast: None,
            confirm_clear_until: 0.0,
            confirm_quit_until: 0.0,
            pending_delete: false,
            pending_protect: None,
            scroll_to: None,
            scroll_offset: 0.0,
            list_height: 0.0,
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            // Closing only hides: Rustclip keeps recording from the tray.
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            win::hide_main();
        }
        let store = self.store.clone();
        let mut s = lock(&store);

        while let Ok(rec) = self.recorded.try_recv() {
            self.recording = false;
            if let Some(sc) = rec {
                s.settings.shortcut = sc;
                s.save_settings();
                win::set_shortcut(sc);
            }
        }
        if win::take_just_shown() {
            self.search.clear();
            self.selected.clear();
            self.cursor = None;
            self.focus_search = true; // scroll position is kept on purpose
            if let Some(mut ed) = self.editor.take() {
                ed.flush(&mut s);
            }
        }
        self.refilter(&s);
        if self.editor.is_none() {
            self.keyboard(ctx, &mut s);
        }

        self.title_bar(ctx);
        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 6, right: 6, top: 4, bottom: 8 }))
            .show(ctx, |ui| self.sidebar(ui, &s));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ctx, |ui| {
            let card = ui.max_rect();
            ui.painter().rect(card, CornerRadius { nw: 8, ne: 0, sw: 0, se: 0 }, CARD, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(card.shrink(1.0)));
            if self.settings_page {
                self.settings(&mut ui, &mut s);
            } else {
                self.history(&mut ui, &mut s);
            }
        });
        if let Some(ed) = &mut self.editor {
            if !ed.show(ctx, &mut s) {
                self.editor = None;
            } else if win::is_hidden() {
                ed.flush(&mut s); // Rustclip was closed while editing: save now
            }
        }
        self.draw_toast(ctx);
    }
}

// ---------------------------------------------------------------- setup

fn setup_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let mut add = |key: &str, file: &str| {
        let data = std::fs::read(format!("{dir}{file}")).ok()?;
        fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(data)));
        Some(key.to_string())
    };
    let regular = add("segoe", "segoeui.ttf");
    let semibold = add("segoe-sb", "seguisb.ttf");
    let icons = add("icons", "SegoeIcons.ttf").or_else(|| add("icons", "segmdl2.ttf"));
    let defaults = fonts.families[&FontFamily::Proportional].clone();
    let family = |first: [Option<String>; 2]| first.into_iter().flatten().chain(defaults.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, family([regular.clone(), None]));
    fonts.families.insert(FontFamily::Name("semibold".into()), family([semibold, regular]));
    fonts.families.insert(FontFamily::Name("icons".into()), family([icons, None]));
    ctx.set_fonts(fonts);

    ctx.style_mut(|style| {
        let v = &mut style.visuals;
        *v = egui::Visuals::light();
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(0xF6, 0xD4, 0xCF);
        v.selection.stroke = Stroke::new(1.5_f32, ACCENT);
        v.window_corner_radius = CornerRadius::same(8);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.menu_corner_radius = CornerRadius::same(8);
        v.widgets.hovered.bg_fill = ROW_HOVER;
        v.widgets.hovered.weak_bg_fill = ROW_HOVER;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = ROW_SELECTED;
        style.spacing.item_spacing = vec2(8.0, 4.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.interaction.selectable_labels = false;
        style.text_styles.insert(egui::TextStyle::Body, font(14.0));
        style.text_styles.insert(egui::TextStyle::Button, font(14.0));
    });
}

fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

// ---------------------------------------------------------------- drawing helpers

fn icon(ui: &Ui, center: egui::Pos2, glyph: char, size: f32, color: Color32) {
    ui.painter().text(center, Align2::CENTER_CENTER, glyph, icon_font(size), color);
}

/// Single-line text that ends in "…" when it doesn't fit.
fn text_fit(ui: &Ui, left_center: egui::Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    if max_w <= 4.0 {
        return 0.0;
    }
    text_fit_job(ui, left_center, LayoutJob::simple_singleline(text.to_owned(), font, color), max_w)
}

/// Like text_fit, for text that already has its colors (code).
fn text_fit_job(ui: &Ui, left_center: egui::Pos2, mut job: LayoutJob, max_w: f32) -> f32 {
    if max_w <= 4.0 {
        return 0.0;
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = ui.fonts(|f| f.layout_job(job));
    let w = galley.size().x;
    ui.painter().galley(pos2(left_center.x, left_center.y - galley.size().y / 2.0), galley, TEXT);
    w
}

fn text_right(ui: &Ui, right_center: egui::Pos2, text: &str, font: FontId, color: Color32) {
    ui.painter().text(right_center, Align2::RIGHT_CENTER, text, font, color);
}

fn label_info(resp: &Response, kind: WidgetType, label: &str) {
    let label = label.to_owned();
    resp.widget_info(move || WidgetInfo::labeled(kind, true, &label));
}

/// Flat toolbar button: icon + label, gray hover, like "Paste" / "New folder" in the reference.
fn tool_button(ui: &mut Ui, glyph: char, label: &str, color: Color32) -> Response {
    let galley_w = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT).size().x);
    let w = if label.is_empty() { 32.0 } else { 40.0 + galley_w };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4, NAV_HOVER);
    }
    if label.is_empty() {
        icon(ui, rect.center(), glyph, 15.0, color);
    } else {
        icon(ui, pos2(rect.left() + 18.0, rect.center().y), glyph, 15.0, color);
        ui.painter().text(pos2(rect.left() + 32.0, rect.center().y), Align2::LEFT_CENTER, label, font(13.5), TEXT);
    }
    label_info(&resp, WidgetType::Button, if label.is_empty() { "Toggle preview pane" } else { label });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Standard bordered button (Windows 11 style).
fn button(ui: &mut Ui, label: &str) -> Response {
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 24.0, 30.0), Sense::click());
    let fill = if resp.is_pointer_button_down_on() {
        Color32::from_rgb(0xF5, 0xF5, 0xF5)
    } else if resp.hovered() {
        Color32::from_rgb(0xF9, 0xF9, 0xF9)
    } else {
        Color32::WHITE
    };
    ui.painter().rect(rect, 4, fill, Stroke::new(1.0_f32, Color32::from_rgb(0xDE, 0xDE, 0xDE)), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font(13.5), TEXT);
    label_info(&resp, WidgetType::Button, label);
    resp
}

/// Windows 11 toggle switch.
fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    if *on {
        p.rect_filled(rect, 10, ACCENT);
    } else {
        p.rect(rect, 10, Color32::from_rgb(0xF6, 0xF6, 0xF6), Stroke::new(1.0_f32, Color32::from_rgb(0x86, 0x86, 0x86)), StrokeKind::Inside);
    }
    let r = if resp.hovered() { 7.0 } else { 6.0 };
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    p.circle_filled(pos2(x, rect.center().y), r, if *on { Color32::WHITE } else { Color32::from_rgb(0x5D, 0x5D, 0x5D) });
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, ""));
    resp
}

/// Segmented picker (like the view switcher in the reference). Returns the newly picked value.
fn segmented<T: PartialEq + Copy>(ui: &mut Ui, id: &str, options: &[(T, String)], current: T) -> Option<T> {
    let (r, _) = ui.allocate_exact_size(vec2(300.0, 32.0), Sense::hover());
    ui.painter().rect_filled(r, 6, BG);
    let seg_w = r.width() / options.len() as f32;
    let mut picked = None;
    for (i, (value, label)) in options.iter().enumerate() {
        let sr = Rect::from_min_size(pos2(r.left() + i as f32 * seg_w, r.top()), vec2(seg_w, r.height())).shrink(3.0);
        let resp = ui.interact(sr, Id::new((id, i)), Sense::click());
        let on = *value == current;
        if on {
            ui.painter().rect(sr, 4, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_rgb(0xDA, 0xDA, 0xDA)), StrokeKind::Inside);
        } else if resp.hovered() {
            ui.painter().rect_filled(sr, 4, NAV_HOVER);
        }
        ui.painter().text(sr.center(), Align2::CENTER_CENTER, label, if on { semibold(13.0) } else { font(13.0) }, TEXT);
        resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, label));
        if resp.clicked() && !on {
            picked = Some(*value);
        }
    }
    picked
}

fn checkbox_mark(ui: &Ui, rect: Rect, checked: bool) {
    let p = ui.painter();
    if checked {
        p.rect_filled(rect, 3, ACCENT);
        icon(ui, rect.center(), I_CHECK, 11.0, Color32::WHITE);
    } else {
        p.rect(rect, 3, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_rgb(0x8A, 0x8A, 0x8A)), StrokeKind::Inside);
    }
}

fn keycap(ui: &mut Ui, label: &str) {
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), semibold(12.5), TEXT).size().x);
    let (rect, _) = ui.allocate_exact_size(vec2((tw + 16.0).max(28.0), 26.0), Sense::hover());
    ui.painter().rect(rect, 4, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_rgb(0xD5, 0xD5, 0xD5)), StrokeKind::Inside);
    ui.painter().line_segment(
        [pos2(rect.left() + 3.0, rect.bottom() - 0.5), pos2(rect.right() - 3.0, rect.bottom() - 0.5)],
        Stroke::new(1.5_f32, Color32::from_rgb(0xC4, 0xC4, 0xC4)),
    );
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, semibold(12.5), TEXT);
}

// ---------------------------------------------------------------- formatting

fn fmt_time(ts: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let Some(t) = Local.timestamp_opt(ts, 0).single() else { return String::new() };
    let today = Local::now().date_naive();
    if t.date_naive() == today {
        format!("Today {}", t.format("%-I:%M %p"))
    } else if today.pred_opt() == Some(t.date_naive()) {
        format!("Yesterday {}", t.format("%-I:%M %p"))
    } else if t.year() == today.year() {
        t.format("%-m/%-d").to_string()
    } else {
        t.format("%-m/%-d/%Y").to_string()
    }
}

fn fmt_size(b: u64) -> String {
    match b {
        0..1024 => format!("{b} B"),
        1024..1_048_576 => format!("{:.1} KB", b as f64 / 1024.0),
        _ => format!("{:.1} MB", b as f64 / 1_048_576.0),
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.chars().take(300).map(|c| if c == '\t' { ' ' } else { c }).collect()
}

fn kind_of(it: &Item) -> (&'static str, char, Color32) {
    match it.content {
        Content::Image { .. } => ("Image", I_PHOTO, PINK),
        Content::Text { .. } if it.is_link() => ("Link", I_LINK, GREEN),
        Content::Text { .. } => ("Text", I_DOC, BLUE),
    }
}

fn load_png(path: &std::path::Path, max: u32) -> Option<ColorImage> {
    let img = image::open(path).ok()?;
    let img = if img.width().max(img.height()) > max { img.thumbnail(max, max) } else { img };
    let img = img.into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img))
}

// ---------------------------------------------------------------- state helpers

impl App {
    fn refilter(&mut self, s: &Store) {
        let key = (s.version, self.search.clone(), self.filter as u8);
        if key == self.shown_key {
            return;
        }
        if key.0 != self.shown_key.0 {
            // Items changed: forget selections/thumbnails of deleted ones.
            let alive: HashSet<u64> = s.items.iter().map(|i| i.id).collect();
            self.selected.retain(|id| alive.contains(id));
            self.thumbs.retain(|id, _| alive.contains(id));
            self.langs.retain(|id, _| alive.contains(id));
        }
        let q = self.search.to_lowercase();
        self.shown = s
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| self.filter.matches(it))
            .filter(|(_, it)| q.is_empty() || it.text().is_some_and(|t| t.to_lowercase().contains(&q)))
            .map(|(i, _)| i)
            .collect();
        self.shown_key = key;
        if self.cursor.is_some_and(|c| c >= self.shown.len()) {
            self.cursor = self.shown.len().checked_sub(1);
        }
    }

    fn copy(&mut self, ctx: &egui::Context, id: u64) {
        win::request_copy(id);
        self.toast = Some(("Copied to clipboard".into(), ctx.input(|i| i.time)));
    }

    fn delete_selected(&mut self, s: &mut Store) {
        let deleted = s.delete(&self.selected);
        let kept = self.selected.len() - deleted;
        self.selected.clear();
        // Rebuild the visible list right away: the rest of this frame must not
        // use positions of items that no longer exist (that used to crash the app).
        self.refilter(s);
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut msg = format!("Deleted {deleted} item{}", plural(deleted));
        if kept > 0 {
            msg += &format!(" · kept {kept} protected");
        }
        self.toast = Some((msg, 0.0));
    }

    fn toggle_protected(&mut self, s: &mut Store, ids: &HashSet<u64>) {
        let on = !ids.iter().all(|id| s.items.iter().any(|i| i.id == *id && i.protected));
        s.set_protected(ids, on);
        let n = ids.len();
        self.toast = Some((format!("{} {n} item{}", if on { "Protected" } else { "Unprotected" }, if n == 1 { "" } else { "s" }), 0.0));
    }

    fn select_range(&mut self, s: &Store, to: usize) {
        let from = self.anchor.and_then(|a| self.shown.iter().position(|&i| s.items[i].id == a)).unwrap_or(to);
        for &i in &self.shown[from.min(to)..=from.max(to)] {
            self.selected.insert(s.items[i].id);
        }
    }

    fn toggle_selected(&mut self, id: u64) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.anchor = Some(id);
    }

    /// Code language of a text clip, remembered until the clip changes.
    fn lang_of(&mut self, it: &Item) -> Option<Lang> {
        match self.langs.get(&it.id) {
            Some((h, lang)) if *h == it.hash => *lang,
            _ => {
                let lang = it.text().filter(|_| !it.is_link()).and_then(txt::detect);
                self.langs.insert(it.id, (it.hash, lang));
                lang
            }
        }
    }

    fn row_thumb(&mut self, ctx: &egui::Context, s: &Store, id: u64, hash: u64, budget: &mut u32) -> Option<egui::TextureId> {
        // An edited image has a new hash, so its old thumbnail is reloaded.
        if let Some((_, t)) = self.thumbs.get(&id).filter(|(h, _)| *h == hash) {
            return t.as_ref().map(|t| t.id());
        }
        if *budget == 0 {
            ctx.request_repaint(); // load the rest next frame, keeps scrolling smooth
            return None;
        }
        *budget -= 1;
        if self.thumbs.len() > MAX_THUMBS {
            self.thumbs.clear(); // shortcut: crude cache bound; fine for a list that reloads lazily
        }
        let tex = load_png(&s.thumb_path(id), 64).map(|img| ctx.load_texture(format!("t{id}"), img, TextureOptions::LINEAR));
        let out = tex.as_ref().map(|t| t.id());
        self.thumbs.insert(id, (hash, tex));
        out
    }

    fn keyboard(&mut self, ctx: &egui::Context, s: &mut Store) {
        if self.recording {
            return; // the keyboard hook is capturing keys
        }
        let search_focused = ctx.memory(|m| m.has_focus(Id::new("search")));
        let (ctrl_f, esc, down, up, enter, del, ctrl_a, space) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::F),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.key_pressed(Key::Enter),
                !search_focused && i.consume_key(Modifiers::NONE, Key::Delete),
                !search_focused && i.consume_key(Modifiers::COMMAND, Key::A),
                !search_focused && i.consume_key(Modifiers::NONE, Key::Space),
            )
        });
        if ctrl_f {
            self.focus_search = true;
        }
        if esc {
            if self.settings_page {
                self.settings_page = false;
            } else if !self.search.is_empty() {
                self.search.clear();
            } else if !self.selected.is_empty() {
                self.selected.clear();
            } else {
                win::hide_main();
            }
        }
        if self.settings_page || self.shown.is_empty() {
            return;
        }
        if down || up {
            let last = self.shown.len() - 1;
            let c = match (self.cursor, down) {
                (None, _) => 0,
                (Some(c), true) => (c + 1).min(last),
                (Some(c), false) => c.saturating_sub(1),
            };
            self.cursor = Some(c);
            self.preview = Some(s.items[self.shown[c]].id);
            let y = c as f32 * ROW_H;
            if y < self.scroll_offset {
                self.scroll_to = Some(y);
            } else if y + ROW_H > self.scroll_offset + self.list_height {
                self.scroll_to = Some(y + ROW_H - self.list_height);
            }
        }
        let cursor_id = self.cursor.map(|c| s.items[self.shown[c]].id);
        if enter {
            if let Some(id) = cursor_id.or_else(|| s.items.get(self.shown[0]).map(|i| i.id)) {
                self.copy(ctx, id);
            }
        }
        if space {
            if let Some(id) = cursor_id {
                self.toggle_selected(id);
            }
        }
        if ctrl_a {
            self.selected.extend(self.shown.iter().map(|&i| s.items[i].id));
        }
        if del && !self.selected.is_empty() {
            self.delete_selected(s);
        }
    }
}

// ---------------------------------------------------------------- title bar

impl App {
    fn title_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("title")
            .exact_height(TITLE_H)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                // Drag area first, so the widgets added after it sit on top.
                let drag = ui.interact(bar, Id::new("drag"), Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }

                let logo = Rect::from_center_size(pos2(bar.left() + 24.0, bar.center().y), vec2(18.0, 18.0));
                ui.painter().image(self.logo.id(), logo, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                ui.painter().text(pos2(bar.left() + 42.0, bar.center().y), Align2::LEFT_CENTER, "Rustclip", font(12.5), SUBTLE);

                // Caption buttons.
                let mut x = bar.right();
                for (glyph, label) in [(I_CLOSE, "Close"), (if maximized { I_RESTORE } else { I_MAX }, "Maximize"), (I_MIN, "Minimize")] {
                    let r = Rect::from_min_max(pos2(x - 46.0, bar.top()), pos2(x, bar.top() + 34.0));
                    x -= 46.0;
                    let resp = ui.interact(r, Id::new(label), Sense::click());
                    let close = glyph == I_CLOSE;
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 0, if close { ACCENT } else { NAV_HOVER });
                    }
                    icon(ui, r.center(), glyph, 10.0, if close && resp.hovered() { Color32::WHITE } else { TEXT });
                    label_info(&resp, WidgetType::Button, label);
                    if resp.clicked() {
                        match label {
                            "Maximize" => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                            // Minimize hides too: a minimized window never repaints, which makes
                            // eframe spin the CPU (see win::hide_main). Win+V brings it back.
                            _ => win::hide_main(),
                        }
                    }
                }

                // Search box, centered like the reference.
                let w = (bar.width() - 2.0 * 160.0).clamp(160.0, 640.0);
                let sr = Rect::from_center_size(pos2(bar.center().x, bar.center().y), vec2(w, 32.0));
                ui.painter().rect_filled(sr, 6, SEARCH_BG);
                icon(ui, pos2(sr.left() + 18.0, sr.center().y), I_SEARCH, 13.0, SUBTLE);
                let edit_rect = Rect::from_min_max(pos2(sr.left() + 36.0, sr.top()), pos2(sr.right() - 10.0, sr.bottom()));
                let resp = ui.put(
                    edit_rect,
                    TextEdit::singleline(&mut self.search)
                        .id(Id::new("search"))
                        .frame(false)
                        .font(font(14.0))
                        .text_color(TEXT)
                        .vertical_align(Align::Center)
                        .margin(vec2(0.0, 0.0))
                        .hint_text(egui::RichText::new("Search clipboard (Ctrl+F)").color(SUBTLE)),
                );
                if resp.changed() {
                    self.settings_page = false;
                    self.cursor = None;
                    self.scroll_to = Some(0.0);
                }
                if std::mem::take(&mut self.focus_search) {
                    resp.request_focus();
                }
            });
    }

    // ------------------------------------------------------------ sidebar

    fn nav_row(&self, ui: &mut Ui, rect: Rect, glyph: char, color: Color32, label: &str, trailing: &str, selected: bool) -> Response {
        let resp = ui.interact(rect, Id::new(("nav", label)), Sense::click());
        let bg = if selected {
            NAV_SELECTED
        } else if resp.hovered() {
            NAV_HOVER
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4, bg);
        icon(ui, pos2(rect.left() + 20.0, rect.center().y), glyph, 15.0, color);
        ui.painter().text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, label, font(14.0), TEXT);
        if !trailing.is_empty() {
            text_right(ui, pos2(rect.right() - 10.0, rect.center().y), trailing, font(12.5), SUBTLE);
        }
        label_info(&resp, WidgetType::Button, label);
        resp
    }

    fn sidebar(&mut self, ui: &mut Ui, s: &Store) {
        let full = ui.max_rect();
        let left = full.left();
        let w = full.width();
        let mut y = full.top() + 2.0;
        let mut row = |h: f32| {
            let r = Rect::from_min_size(pos2(left, y), vec2(w, h));
            y += h;
            r
        };

        let all = row(36.0);
        if self.nav_row(ui, all, I_HOME, TEXT, "All items", &s.items.len().to_string(), !self.settings_page && self.filter == Filter::All).clicked() {
            self.set_filter(Filter::All);
        }

        let sep = |ui: &Ui, r: Rect| {
            ui.painter().hline(r.left() + 8.0..=r.right() - 8.0, r.center().y, Stroke::new(1.0_f32, BORDER));
        };
        sep(ui, row(14.0));

        let head = row(34.0);
        icon(ui, pos2(head.left() + 20.0, head.center().y), I_PIN, 14.0, SUBTLE);
        ui.painter().text(pos2(head.left() + 42.0, head.center().y), Align2::LEFT_CENTER, "Filters", semibold(14.0), TEXT);

        let tiles = row(64.0);
        let tile_w = tiles.width() / 3.0;
        for (i, (f, glyph, color)) in [(Filter::Text, I_DOC, BLUE), (Filter::Images, I_PHOTO, PINK), (Filter::Links, I_LINK, GREEN)].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(tiles.left() + i as f32 * tile_w, tiles.top()), vec2(tile_w, tiles.height())).shrink(2.0);
            let resp = ui.interact(r, Id::new(("tile", i)), Sense::click());
            let selected = !self.settings_page && self.filter == f;
            if selected || resp.hovered() {
                ui.painter().rect_filled(r, 6, if selected { NAV_SELECTED } else { NAV_HOVER });
            }
            icon(ui, pos2(r.center().x, r.top() + 22.0), glyph, 20.0, color);
            ui.painter().text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, f.name(), font(13.0), TEXT);
            label_info(&resp, WidgetType::Button, f.name());
            if resp.clicked() {
                self.set_filter(f);
            }
        }

        sep(ui, row(18.0));
        let head = row(34.0);
        icon(ui, pos2(head.left() + 20.0, head.center().y), I_DRIVE, 14.0, SUBTLE);
        ui.painter().text(pos2(head.left() + 42.0, head.center().y), Align2::LEFT_CENTER, "Storage", semibold(14.0), TEXT);
        // Total space used in %LOCALAPPDATA%\Rustclip.
        text_right(ui, pos2(head.right() - 10.0, head.center().y), &fmt_size(Store::size_of(s.items.iter())), font(12.5), SUBTLE);

        let r = row(40.0);
        let limit = s.settings.limit;
        let usage = if limit == 0 { format!("{}", s.items.len()) } else { format!("{} / {}", s.items.len(), limit) };
        if self.nav_row(ui, r, I_DRIVE, AMBER, "History", &usage, false).clicked() {
            self.settings_page = true;
        }
        if limit != 0 {
            // Usage bar, like the drive bar under "Windows-SSD (C:)".
            let bar = Rect::from_min_size(pos2(r.left() + 42.0, r.bottom() - 6.0), vec2(r.width() - 52.0, 2.5));
            ui.painter().rect_filled(bar, 1, Color32::from_rgb(0xD6, 0xD6, 0xD6));
            let frac = (s.items.len() as f32 / limit as f32).min(1.0);
            let mut fill = bar;
            fill.set_width(bar.width() * frac);
            ui.painter().rect_filled(fill, 1, ACCENT);
        }

        let settings = Rect::from_min_size(pos2(left, full.bottom() - 36.0), vec2(w, 36.0));
        ui.painter().hline(settings.left() + 8.0..=settings.right() - 8.0, settings.top() - 6.0, Stroke::new(1.0_f32, BORDER));
        if self.nav_row(ui, settings, I_SETTINGS, TEXT, "Settings", "", self.settings_page).clicked() {
            self.settings_page = true;
        }
    }

    fn set_filter(&mut self, f: Filter) {
        self.filter = f;
        self.settings_page = false;
        self.cursor = None; // each filter remembers its own scroll position
    }

    // ------------------------------------------------------------ shared header

    fn breadcrumb(&self, ui: &Ui, rect: Rect, page: &str) {
        let up = Rect::from_min_size(rect.min, vec2(32.0, rect.height()));
        icon(ui, up.center(), I_UP, 14.0, SUBTLE);
        let field = Rect::from_min_max(pos2(up.right() + 6.0, rect.top()), rect.max);
        ui.painter().rect_filled(field, 6, BG);
        let mut x = field.left() + 14.0;
        for part in ["Rustclip", page] {
            icon(ui, pos2(x, field.center().y), I_CHEVRON, 9.0, SUBTLE);
            x += 14.0;
            x += text_fit(ui, pos2(x, field.center().y), part, font(14.0), TEXT, field.right() - x - 10.0) + 14.0;
        }
        icon(ui, pos2(x, field.center().y), I_CHEVRON, 9.0, SUBTLE);
    }

    // ------------------------------------------------------------ history page

    fn history(&mut self, ui: &mut Ui, s: &mut Store) {
        let ctx = ui.ctx().clone();
        let card = ui.max_rect();
        let show_preview = s.settings.show_preview && card.width() > 760.0;
        let list_area = if show_preview { Rect::from_min_max(card.min, pos2(card.right() - PREVIEW_W, card.bottom())) } else { card };

        // Toolbar: breadcrumb on the left, actions on the right.
        let bar = Rect::from_min_size(card.min + vec2(12.0, 10.0), vec2(card.width() - 24.0, 34.0));
        let mut tools = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)));
        let pane = tool_button(&mut tools, I_PANE, "", if s.settings.show_preview { ACCENT } else { TEXT });
        if s.settings.show_preview {
            tools.painter().rect_stroke(pane.rect, 4, Stroke::new(1.0_f32, Color32::from_rgb(0xDA, 0xDA, 0xDA)), StrokeKind::Inside);
        }
        if pane.clicked() {
            s.settings.show_preview = !s.settings.show_preview;
            s.save_settings();
        }
        tools.add_space(4.0);
        let now = ctx.input(|i| i.time);
        if self.selected.is_empty() {
            let confirming = now < self.confirm_clear_until;
            let any_protected = s.items.iter().any(|i| i.protected);
            let label = match (confirming, any_protected) {
                (false, _) => "Clear history",
                (true, false) => "Click again to clear all",
                (true, true) => "Click again (protected items stay)",
            };
            if !s.items.is_empty() && tool_button(&mut tools, I_DELETE, label, if confirming { ACCENT } else { TEXT }).clicked() {
                if confirming {
                    self.selected = s.items.iter().map(|i| i.id).collect();
                    self.delete_selected(s);
                    self.confirm_clear_until = 0.0;
                } else {
                    self.confirm_clear_until = now + 3.0;
                    ctx.request_repaint_after(std::time::Duration::from_secs(3));
                }
            }
            if !self.shown.is_empty() && tool_button(&mut tools, I_SELECT_ALL, "Select all", TEXT).clicked() {
                self.selected.extend(self.shown.iter().map(|&i| s.items[i].id));
            }
        } else {
            if tool_button(&mut tools, I_CLEAR_SEL, "Clear selection", TEXT).clicked() {
                self.selected.clear();
            }
            let all_protected = self.selected.iter().all(|id| s.items.iter().any(|i| i.id == *id && i.protected));
            if tool_button(&mut tools, I_LOCK, if all_protected { "Unprotect" } else { "Protect" }, TEXT).clicked() {
                let ids = self.selected.clone();
                self.toggle_protected(s, &ids);
            }
            if tool_button(&mut tools, I_DELETE, &format!("Delete ({})", self.selected.len()), ACCENT).clicked() {
                self.delete_selected(s);
            }
        }
        let crumb_right = tools.min_rect().left() - 12.0;
        self.breadcrumb(ui, Rect::from_min_max(bar.min, pos2(crumb_right.max(bar.left() + 120.0), bar.bottom())), self.filter.name());

        let mut y = bar.bottom() + 8.0;
        if s.is_full() {
            let banner = Rect::from_min_size(pos2(card.left() + 12.0, y), vec2(card.width() - 24.0, 38.0));
            ui.painter().rect(banner, 6, Color32::from_rgb(0xFD, 0xE7, 0xE9), Stroke::new(1.0_f32, Color32::from_rgb(0xF4, 0xC6, 0xCA)), StrokeKind::Inside);
            icon(ui, pos2(banner.left() + 20.0, banner.center().y), I_WARN, 14.0, ACCENT);
            let msg = format!("History is full ({0}/{0}). New copies aren't being saved — delete items or raise the limit.", s.settings.limit);
            text_fit(ui, pos2(banner.left() + 40.0, banner.center().y), &msg, font(13.0), Color32::from_rgb(0x5C, 0x12, 0x0B), banner.width() - 150.0);
            let link = Rect::from_min_max(pos2(banner.right() - 100.0, banner.top()), banner.max);
            let resp = ui.interact(link, Id::new("banner-settings"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            text_right(ui, pos2(link.right() - 14.0, link.center().y), "Open Settings", semibold(13.0), ACCENT);
            if resp.clicked() {
                self.settings_page = true;
            }
            y = banner.bottom() + 6.0;
        }

        // Column layout (right-aligned columns, like Date modified / Type / Size).
        let lx = list_area.left();
        let lw = list_area.width();
        let size_r = list_area.right() - 24.0;
        let type_x = size_r - 110.0;
        let date_x = type_x - (if lw > 430.0 { 120.0 } else { 0.0 }); // hide "Copied" when too narrow
        let name_x = lx + 72.0;

        let header = Rect::from_min_max(pos2(lx, y), pos2(list_area.right(), y + 30.0));
        let hy = header.center().y;
        ui.painter().text(pos2(name_x, hy), Align2::LEFT_CENTER, "Content", semibold(13.0), TEXT);
        if date_x < type_x {
            ui.painter().text(pos2(date_x, hy), Align2::LEFT_CENTER, "Copied", font(13.0), SUBTLE);
        }
        ui.painter().text(pos2(type_x, hy), Align2::LEFT_CENTER, "Type", font(13.0), SUBTLE);
        text_right(ui, pos2(size_r, hy), "Size", font(13.0), SUBTLE);

        let footer_h = 30.0;
        let list_rect = Rect::from_min_max(pos2(lx, header.bottom() + 2.0), pos2(list_area.right(), card.bottom() - footer_h));
        self.list_height = list_rect.height();

        if self.shown.is_empty() {
            let msg = if !self.search.is_empty() {
                "No matches"
            } else if s.items.is_empty() {
                "Copy something and it will show up here"
            } else {
                "Nothing here yet"
            };
            ui.painter().text(list_rect.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, msg, font(14.0), SUBTLE);
        } else {
            let mut list_ui = ui.new_child(UiBuilder::new().max_rect(list_rect));
            list_ui.spacing_mut().item_spacing.y = 0.0;
            // One scroll position per filter (and one for search results), kept while hidden.
            let id = ("list", self.filter as u8, self.search.is_empty());
            let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
            if let Some(off) = self.scroll_to.take() {
                area = area.vertical_scroll_offset(off);
            }
            let mut budget = 4u32; // thumbnails decoded per frame
            let modifiers = ctx.input(|i| i.modifiers);
            let out = area.show_rows(&mut list_ui, ROW_H, self.shown.len(), |ui, range| {
                for pos in range {
                    self.row(ui, s, pos, modifiers, (name_x, date_x, type_x, size_r), &mut budget);
                }
            });
            self.scroll_offset = out.state.offset.y;
        }
        if std::mem::take(&mut self.pending_delete) {
            self.delete_selected(s);
        }
        if let Some(id) = self.pending_protect.take() {
            self.toggle_protected(s, &HashSet::from([id]));
        }

        // Footer: "4 items · 15.2 KB  ·  2 selected · 8.1 KB" (sizes = space used on disk).
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let shown_size = Store::size_of(self.shown.iter().map(|&i| &s.items[i]));
        let mut status = format!("{} item{} · {}", self.shown.len(), plural(self.shown.len()), fmt_size(shown_size));
        if self.shown.len() != s.items.len() {
            status += &format!("  ·  {} total", s.items.len());
        }
        if !self.selected.is_empty() {
            let sel_size = Store::size_of(s.items.iter().filter(|i| self.selected.contains(&i.id)));
            status += &format!("  ·  {} selected · {}", self.selected.len(), fmt_size(sel_size));
        }
        ui.painter().text(pos2(card.left() + 16.0, card.bottom() - footer_h / 2.0), Align2::LEFT_CENTER, status, font(12.5), SUBTLE);

        if show_preview {
            let pane = Rect::from_min_max(pos2(list_area.right(), bar.bottom() + 8.0), card.max);
            ui.painter().vline(pane.left(), pane.top()..=pane.bottom() - 8.0, Stroke::new(1.0_f32, BORDER));
            let mut pane_ui = ui.new_child(UiBuilder::new().max_rect(pane.shrink2(vec2(16.0, 6.0))));
            self.preview_pane(&mut pane_ui, s);
        }
    }

    fn row(&mut self, ui: &mut Ui, s: &Store, pos: usize, mods: Modifiers, cols: (f32, f32, f32, f32), budget: &mut u32) {
        let (name_x, date_x, type_x, size_r) = cols;
        let idx = self.shown[pos];
        let it = &s.items[idx];
        let id = it.id;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let selected = self.selected.contains(&id);
        let hovered = resp.hovered();
        if hovered {
            self.preview = Some(id);
        }

        let bg_rect = rect.shrink2(vec2(6.0, 1.0));
        let bg = if selected {
            ROW_SELECTED
        } else if hovered {
            ROW_HOVER
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(bg_rect, 4, bg);
        if self.cursor == Some(pos) {
            ui.painter().rect_stroke(bg_rect, 4, Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
        }

        // Checkbox appears on hover, or whenever something is selected.
        let cb_hit = Rect::from_min_max(rect.min, pos2(rect.left() + 38.0, rect.bottom()));
        let cb = ui.interact(cb_hit, Id::new(("cb", id)), Sense::click());
        if hovered || cb.hovered() || !self.selected.is_empty() {
            checkbox_mark(ui, Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(16.0, 16.0)), selected);
        }
        let (kind, glyph, color) = kind_of(it);
        let icon_c = pos2(rect.left() + 52.0, rect.center().y);
        let label = match &it.content {
            Content::Image { width, height } => {
                match self.row_thumb(ui.ctx(), s, id, it.hash, budget) {
                    Some(tex) => {
                        let size = self.thumbs[&id].1.as_ref().map_or(Vec2::splat(22.0), |t| t.size_vec2());
                        let scale = 24.0 / size.x.max(size.y);
                        let r = Rect::from_center_size(icon_c, size * scale);
                        ui.painter().image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        ui.painter().rect_stroke(r, 2, Stroke::new(1.0_f32, BORDER), StrokeKind::Outside);
                    }
                    None => icon(ui, icon_c, glyph, 17.0, color),
                }
                format!("Image  {width} × {height}")
            }
            Content::Text { text } => {
                icon(ui, icon_c, glyph, 17.0, color);
                first_line(text)
            }
        };
        let mut name_x = name_x;
        let mut name_w = (if date_x < type_x { date_x } else { type_x }) - name_x - 16.0;
        let protected = it.protected;
        if protected {
            icon(ui, pos2(name_x + 7.0, rect.center().y), I_LOCK, 12.0, AMBER);
            name_x += 20.0;
            name_w -= 20.0;
        }
        match self.lang_of(it) {
            Some(lang) => text_fit_job(ui, pos2(name_x, rect.center().y), editor::code_job(&label, Some(lang), font(14.0), &[]), name_w),
            None => text_fit(ui, pos2(name_x, rect.center().y), &label, font(14.0), TEXT, name_w),
        };
        if date_x < type_x {
            text_fit(ui, pos2(date_x, rect.center().y), &fmt_time(it.time), font(13.0), SUBTLE, type_x - date_x - 10.0);
        }
        ui.painter().text(pos2(type_x, rect.center().y), Align2::LEFT_CENTER, kind, font(13.0), SUBTLE);
        text_right(ui, pos2(size_r, rect.center().y), &fmt_size(it.bytes), font(13.0), SUBTLE);

        label_info(&resp, WidgetType::Button, &format!("{kind}: {label}. Click to copy."));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

        if cb.clicked() {
            self.toggle_selected(id);
        } else if resp.clicked() {
            if mods.shift {
                self.select_range(s, pos);
            } else if mods.command {
                self.toggle_selected(id);
            } else {
                self.copy(ui.ctx(), id);
            }
            self.cursor = Some(pos);
        }
        resp.context_menu(|ui| {
            if ui.button("Copy").clicked() {
                self.copy(ui.ctx(), id);
                ui.close_menu();
            }
            if ui.button(if selected { "Unselect" } else { "Select" }).clicked() {
                self.toggle_selected(id);
                ui.close_menu();
            }
            if ui.button(if protected { "Unprotect" } else { "Protect from deletion" }).clicked() {
                self.pending_protect = Some(id);
                ui.close_menu();
            }
            if !protected && ui.button("Delete").clicked() {
                self.selected = HashSet::from([id]);
                self.pending_delete = true;
                ui.close_menu();
            }
        });
    }

    fn preview_pane(&mut self, ui: &mut Ui, s: &Store) {
        let area = ui.max_rect();
        let Some(it) = self.preview.and_then(|id| s.items.iter().find(|i| i.id == id)) else {
            ui.painter().text(area.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, "Hover over an item to preview it", font(13.5), SUBTLE);
            return;
        };
        let (kind, glyph, color) = kind_of(it);
        let lang = self.lang_of(it);
        let mut y = area.top() + 18.0;
        icon(ui, pos2(area.left() + 10.0, y), glyph, 16.0, color);
        ui.painter().text(pos2(area.left() + 28.0, y), Align2::LEFT_CENTER, kind, semibold(15.0), TEXT);

        // Buttons on the right: edit, plus open-in-browser for links / open for Windows paths.
        if self.preview_path.as_ref().is_none_or(|(h, _)| *h != it.hash) {
            self.preview_path = Some((it.hash, it.text().filter(|_| !it.is_link()).and_then(txt::windows_path)));
        }
        let path = self.preview_path.as_ref().and_then(|(_, p)| p.clone());
        let mut bx = area.right() - 14.0;
        let mut btn = |ui: &mut Ui, glyph: char, tip: &str| {
            let r = Rect::from_center_size(pos2(bx, y), vec2(28.0, 28.0));
            bx -= 32.0;
            editor::icon_button(ui, r, glyph, tip).clicked()
        };
        if btn(ui, editor::edit_icon(), "Edit") {
            self.editor = editor::Editor::open(ui.ctx(), s, it.id);
        }
        if it.is_link() && btn(ui, editor::I_OPEN_LINK, "Open in browser") {
            win::open(it.text().unwrap_or("").trim());
        }
        if let Some(p) = &path {
            if btn(ui, editor::I_OPEN_PATH, "Open") {
                win::open(p);
            }
        }
        y += 22.0;
        let meta = match &it.content {
            Content::Image { width, height } => format!("{width} × {height}  ·  {}  ·  {}", fmt_size(it.bytes), fmt_time(it.time)),
            Content::Text { text } => {
                let what = lang.map(|l| l.name()).or(path.as_ref().map(|_| "Windows path"));
                let what = what.map_or(String::new(), |w| format!("{w}  ·  "));
                format!("{what}{} characters  ·  {}", text.chars().count(), fmt_time(it.time))
            }
        };
        text_fit(ui, pos2(area.left(), y), &meta, font(12.5), SUBTLE, area.width());
        y += 18.0;
        let body = Rect::from_min_max(pos2(area.left(), y), area.max - vec2(0.0, 12.0));

        match &it.content {
            Content::Image { .. } => {
                if self.preview_tex.as_ref().map(|(h, _)| *h) != Some(it.hash) {
                    self.preview_tex = load_png(&s.thumb_path(it.id), 480).map(|img| (it.hash, ui.ctx().load_texture("preview", img, TextureOptions::LINEAR)));
                }
                if let Some((_, tex)) = &self.preview_tex {
                    let size = tex.size_vec2();
                    let scale = (body.width() / size.x).min(body.height() / size.y).min(2.0);
                    let r = Rect::from_min_size(body.min, size * scale);
                    ui.painter().rect_filled(r.expand(1.0), 4, BORDER);
                    ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
            }
            Content::Text { text } => {
                ui.painter().rect(body, 6, Color32::WHITE, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
                let mut inner = ui.new_child(UiBuilder::new().max_rect(body.shrink(10.0)));
                egui::ScrollArea::vertical().id_salt(("preview", it.id)).auto_shrink([false, false]).show(&mut inner, |ui| {
                    // Cap what we lay out so a huge paste can't stall the UI.
                    let shown: String = text.chars().take(20_000).collect();
                    let font_id = if lang.is_some() { FontId::monospace(12.5) } else { font(13.5) };
                    let mut job = editor::code_job(&shown, lang, font_id, &[]);
                    job.wrap.max_width = ui.available_width();
                    ui.add(egui::Label::new(job).wrap_mode(TextWrapMode::Wrap));
                });
            }
        }
    }

    // ------------------------------------------------------------ settings page

    fn setting_row(&self, ui: &mut Ui, glyph: char, title: &str, desc: &str, control_w: f32, control: impl FnOnce(&mut Ui)) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        if resp.hovered() {
            ui.painter().rect_filled(rect.shrink2(vec2(6.0, 1.0)), 4, ROW_HOVER);
        }
        icon(ui, pos2(rect.left() + 28.0, rect.center().y), glyph, 17.0, TEXT);
        let tx = rect.left() + 56.0;
        text_fit(ui, pos2(tx, rect.center().y - 10.0), title, font(14.0), TEXT, rect.width() - control_w - 70.0);
        text_fit(ui, pos2(tx, rect.center().y + 10.0), desc, font(12.5), SUBTLE, rect.width() - control_w - 70.0);
        let ctrl = Rect::from_min_max(pos2(rect.right() - control_w, rect.top()), pos2(rect.right() - 20.0, rect.bottom()));
        let mut cui = ui.new_child(UiBuilder::new().max_rect(ctrl).layout(Layout::right_to_left(Align::Center)));
        control(&mut cui);
    }

    fn settings(&mut self, ui: &mut Ui, s: &mut Store) {
        let card = ui.max_rect();
        let bar = Rect::from_min_size(card.min + vec2(12.0, 10.0), vec2(card.width() - 24.0, 34.0));
        self.breadcrumb(ui, bar, "Settings");
        let body = Rect::from_min_max(pos2(card.left(), bar.bottom() + 14.0), card.max);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(body));
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt("settings").auto_shrink([false, false]).show(&mut ui, |ui| {
            let mut save = false;
            let mut set = s.settings.clone();

            self.setting_row(ui, I_DUP, "Ignore Duplicates", "Copying something already saved moves it to the top instead of adding it again", 80.0, |ui| {
                save |= toggle(ui, &mut set.ignore_duplicates).changed();
            });

            let recording = self.recording;
            let mut start_rec = false;
            let mut cancel_rec = false;
            let mut reset = false;
            self.setting_row(ui, I_KEYBOARD, "Keyboard shortcut", "Opens Rustclip from anywhere. Must include Win, Ctrl, Alt or Shift.", 280.0, |ui| {
                if recording {
                    if button(ui, "Cancel").clicked() {
                        cancel_rec = true;
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Press a shortcut…").color(ACCENT).font(semibold(13.5)));
                } else {
                    if button(ui, "Change").clicked() {
                        start_rec = true;
                    }
                    if set.shortcut != Shortcut::default() && button(ui, "Reset").clicked() {
                        reset = true;
                    }
                    ui.add_space(8.0);
                    for k in win::shortcut_keys(set.shortcut).iter().rev() {
                        keycap(ui, k);
                    }
                }
            });
            if cancel_rec {
                self.recording = false;
                win::set_recording(false);
            }
            if start_rec {
                self.recording = true;
                win::set_recording(true);
            }
            if reset {
                set.shortcut = Shortcut::default();
                win::set_shortcut(set.shortcut);
                save = true;
            }

            self.setting_row(ui, I_LIMIT, "History limit", "When full, new copies aren't saved until you delete some", 330.0, |ui| {
                let options: Vec<_> = LIMITS.iter().map(|&l| (l, if l == 0 { "Unlimited".to_string() } else { l.to_string() })).collect();
                if let Some(limit) = segmented(ui, "limit", &options, set.limit) {
                    set.limit = limit;
                    save = true;
                }
            });

            let mut pruned = false;
            self.setting_row(ui, I_CLEAR_AUTO, "Clear history automatically", "Deletes clips older than this. Protected clips are kept.", 330.0, |ui| {
                let options: Vec<_> =
                    AUTO_CLEAR_DAYS.iter().map(|&d| (d, match d { 0 => "Never".to_string(), 1 => "1 day".to_string(), _ => format!("{d} days") })).collect();
                if let Some(days) = segmented(ui, "auto-clear", &options, set.auto_clear_days) {
                    set.auto_clear_days = days;
                    save = true;
                    pruned = true;
                }
            });

            self.setting_row(ui, I_POWER, "Start with Windows", "Runs quietly in the tray at sign-in so Win + V always opens Rustclip", 80.0, |ui| {
                if toggle(ui, &mut set.start_at_login).changed() {
                    win::set_run_at_login(set.start_at_login);
                    save = true;
                }
            });

            let status = crate::install::status();
            let desc = if status.is_empty() { "Checks GitHub once a day and installs new versions while Rustclip is closed".to_string() } else { status };
            self.setting_row(ui, I_UPDATE, "Automatic updates", &desc, 80.0, |ui| {
                if toggle(ui, &mut set.auto_update).changed() {
                    save = true;
                    crate::install::check_soon();
                }
            });

            let dir = s.dir.clone();
            self.setting_row(ui, I_FOLDER, "Storage location", &dir.display().to_string(), 150.0, |ui| {
                if button(ui, "Open folder").clicked() {
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
            });

            let now = ui.input(|i| i.time);
            let confirming = now < self.confirm_quit_until;
            let mut quit_clicked = false;
            self.setting_row(
                ui,
                I_QUIT,
                "Quit Rustclip",
                "Copies made while it's closed aren't saved. To just hide the window, press Esc.",
                170.0,
                |ui| quit_clicked = button(ui, if confirming { "Click again to quit" } else { "Quit" }).clicked(),
            );
            if quit_clicked {
                if confirming {
                    win::quit();
                }
                self.confirm_quit_until = now + 3.0;
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
            }

            if save {
                s.settings = set;
                s.save_settings();
            }
            if pruned {
                s.prune(chrono::Local::now().timestamp());
                self.refilter(s);
            }
        });
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some((msg, start)) = &mut self.toast else { return };
        let now = ctx.input(|i| i.time);
        if *start == 0.0 {
            *start = now;
        }
        let left = 1.4 - (now - *start);
        if left <= 0.0 {
            self.toast = None;
            return;
        }
        let msg = msg.clone();
        egui::Area::new(Id::new("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(SIDEBAR_W / 2.0, -44.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x2B, 0x2B, 0x2B))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(I_CHECK.to_string()).font(icon_font(12.0)).color(Color32::WHITE));
                            ui.label(egui::RichText::new(msg).font(font(13.0)).color(Color32::WHITE));
                        });
                    });
            });
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
}
