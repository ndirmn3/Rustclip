//! The larger preview opened with the edit (pencil) button: edit text and links (typing,
//! Base64, find & replace) or images (rotate, flip, crop, resize, PNG / JPEG / WebP).
//! Every change replaces the saved clip. A child module of ui.rs, so it reuses its helpers.

use super::*;
use crate::text::{self, Lang, Tok};
use eframe::egui::text::TextFormat;
use eframe::egui::Galley;
use std::ops::Range;

const I_EDIT: char = '\u{E70F}';
pub(super) const I_OPEN_LINK: char = '\u{E8A7}';
pub(super) const I_OPEN_PATH: char = '\u{E838}';
const I_ROTATE: char = '\u{E7AD}';
const I_FLIP: char = '\u{E8AB}';
const I_CROP: char = '\u{E7A8}';
const I_RESIZE: char = '\u{E740}';
const SAVE_DELAY: f64 = 0.5; // seconds after the last keystroke
const FORMATS: [&str; 3] = ["png", "jpg", "webp"];

pub(super) fn edit_icon() -> char {
    I_EDIT
}

// ---------------------------------------------------------------- code colors

fn tok_color(t: Tok) -> Color32 {
    match t {
        Tok::Plain => TEXT,
        Tok::Keyword => Color32::from_rgb(0x00, 0x00, 0xFF),
        Tok::Str => Color32::from_rgb(0xA3, 0x15, 0x15),
        Tok::Comment => Color32::from_rgb(0x00, 0x80, 0x00),
        Tok::Number => Color32::from_rgb(0x09, 0x86, 0x58),
        Tok::Func => Color32::from_rgb(0x79, 0x5E, 0x26),
        Tok::Type => Color32::from_rgb(0x26, 0x7F, 0x99),
        Tok::Tag => Color32::from_rgb(0x80, 0x00, 0x00),
        Tok::Attr => Color32::from_rgb(0xE5, 0x00, 0x00),
    }
}

/// Text laid out with code colors (when `lang` is known) and yellow find matches.
pub(super) fn code_job(text: &str, lang: Option<Lang>, font: FontId, finds: &[Range<usize>]) -> LayoutJob {
    let spans = match lang {
        Some(l) if text.len() < 300_000 => text::spans(text, l),
        _ => Vec::new(),
    };
    let mut cuts = vec![0, text.len()];
    for r in spans.iter().map(|(r, _)| r).chain(finds) {
        cuts.extend([r.start, r.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut job = LayoutJob::default();
    let (mut si, mut fi) = (0, 0);
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        while si < spans.len() && spans[si].0.end <= a {
            si += 1;
        }
        while fi < finds.len() && finds[fi].end <= a {
            fi += 1;
        }
        let tok = spans.get(si).filter(|(r, _)| r.start <= a).map_or(Tok::Plain, |s| s.1);
        let hit = finds.get(fi).is_some_and(|r| r.start <= a);
        let background = if hit { Color32::from_rgb(0xFF, 0xE5, 0x6B) } else { Color32::TRANSPARENT };
        job.append(&text[a..b], 0.0, TextFormat { font_id: font.clone(), color: tok_color(tok), background, ..Default::default() });
    }
    job
}

// ---------------------------------------------------------------- state

pub(super) struct Editor {
    pub id: u64,
    kind: Kind,
}

enum Kind {
    Text(TextState),
    Image(ImageState),
}

struct TextState {
    text: String,
    lang: Option<Lang>,
    decodable: bool,
    dirty_since: Option<f64>,
    find: String,
    replace: String,
    matches: usize,
    focus: bool, // focus the text when the editor opens
    msg: String,
    cache: Option<(u64, Arc<Galley>)>,
}

struct ImageState {
    img: image::DynamicImage,
    tex: TextureHandle,
    format: &'static str,
    cropping: bool,
    crop: Option<(egui::Pos2, egui::Pos2)>, // in image pixels
    crop_edge: Option<[bool; 4]>,           // edges being dragged: left, top, right, bottom (none = moving it)
    crop_from: (egui::Pos2, egui::Pos2),    // the selection when that drag started
    size: (u32, u32), // resize fields
}

impl Editor {
    pub fn open(ctx: &egui::Context, s: &Store, id: u64) -> Option<Editor> {
        let it = s.items.iter().find(|i| i.id == id)?;
        let kind = match &it.content {
            Content::Text { text } => {
                let mut st = TextState {
                    text: text.clone(),
                    lang: None,
                    decodable: false,
                    dirty_since: None,
                    find: String::new(),
                    replace: String::new(),
                    matches: 0,
                    focus: true,
                    msg: String::new(),
                    cache: None,
                };
                st.analyze();
                Kind::Text(st)
            }
            Content::Image { .. } => {
                let path = s.image_path(id);
                let img = image::open(&path).ok()?;
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
                let format = FORMATS.into_iter().find(|f| *f == ext).unwrap_or("png");
                let tex = texture(ctx, &img);
                let size = (img.width(), img.height());
                Kind::Image(ImageState { img, tex, format, cropping: false, crop: None, crop_edge: None, crop_from: Default::default(), size })
            }
        };
        Some(Editor { id, kind })
    }

    /// Writes unsaved text now (on close, when Rustclip is hidden, or after a pause in typing).
    pub fn flush(&mut self, s: &mut Store) {
        if let Kind::Text(st) = &mut self.kind {
            if st.dirty_since.take().is_some() {
                s.set_text(self.id, st.text.clone());
            }
        }
    }

    /// Draws the editor over the window. Returns false once it has been closed (and saved).
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Store) -> bool {
        let Some(item) = s.items.iter().find(|i| i.id == self.id) else {
            return false; // deleted meanwhile (e.g. Clear history automatically)
        };
        let bytes = item.bytes;
        let mut open = !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let now = ctx.input(|i| i.time);

        let screen = ctx.screen_rect();
        let area = Rect::from_min_max(pos2(screen.left(), screen.top() + TITLE_H), screen.max);
        egui::Area::new(Id::new("editor")).order(egui::Order::Foreground).fixed_pos(area.min).show(ctx, |ui| {
            // Swallows clicks so the list underneath can't be used while editing.
            let _ = ui.allocate_rect(area, Sense::click_and_drag());
            ui.painter().rect_filled(area, 0, Color32::from_black_alpha(40));
            let panel = area.shrink(12.0);
            ui.painter().rect(panel, 8, CARD, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(panel.shrink2(vec2(18.0, 12.0))));
            let ui = &mut ui;

            // Header: title, status, open buttons, close.
            let head = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 40.0));
            let (title, glyph, color, target) = match &self.kind {
                Kind::Image(_) => ("Edit image", I_PHOTO, PINK, None),
                Kind::Text(st) => {
                    let link = st.text.trim();
                    let is_link = (link.starts_with("https://") || link.starts_with("http://")) && !link.contains(char::is_whitespace);
                    if is_link {
                        ("Edit link", I_LINK, GREEN, Some((I_OPEN_LINK, "Open in browser", link.to_string())))
                    } else {
                        let path = text::windows_path(&st.text).map(|p| (I_OPEN_PATH, "Open", p));
                        ("Edit text", I_DOC, BLUE, path)
                    }
                }
            };
            icon(ui, pos2(head.left() + 10.0, head.center().y - 8.0), glyph, 16.0, color);
            ui.painter().text(pos2(head.left() + 28.0, head.center().y - 8.0), Align2::LEFT_CENTER, title, semibold(15.0), TEXT);
            let status = match &self.kind {
                Kind::Text(st) => {
                    let saved = if st.dirty_since.is_some() { "Saving…" } else { "Saved" };
                    let lang = st.lang.map_or(String::new(), |l| format!("{}  ·  ", l.name()));
                    let msg = if st.msg.is_empty() { String::new() } else { format!("  ·  {}", st.msg) };
                    format!("{lang}{} characters  ·  {saved}{msg}", st.text.chars().count())
                }
                Kind::Image(st) => {
                    let saved = if win::saving() { "Saving…" } else { "Saved" };
                    format!("{} × {}  ·  {}  ·  {}  ·  {saved}", st.img.width(), st.img.height(), format_name(st.format), fmt_size(bytes))
                }
            };
            text_fit(ui, pos2(head.left(), head.center().y + 12.0), &status, font(12.5), SUBTLE, head.width() - 120.0);
            let close = Rect::from_center_size(pos2(head.right() - 16.0, head.center().y - 4.0), vec2(32.0, 32.0));
            if icon_button(ui, close, I_CLOSE, "Close (Esc)").clicked() {
                open = false;
            }
            if let Some((g, tip, t)) = target {
                let r = close.translate(vec2(-38.0, 0.0));
                if icon_button(ui, r, g, tip).clicked() {
                    win::open(&t);
                }
            }
            let body = Rect::from_min_max(pos2(ui.max_rect().left(), head.bottom() + 8.0), ui.max_rect().max);
            let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body));
            match &mut self.kind {
                Kind::Text(st) => st.ui(&mut body_ui, now),
                Kind::Image(st) => st.ui(&mut body_ui, self.id),
            }
        });

        if let Kind::Text(st) = &self.kind {
            if let Some(t) = st.dirty_since {
                if !open || now - t >= SAVE_DELAY {
                    self.flush(s);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(SAVE_DELAY - (now - t) + 0.01));
                }
            }
        }
        if win::saving() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200)); // update "Saving…"
        }
        open
    }
}

fn format_name(f: &str) -> &'static str {
    match f {
        "jpg" => "JPEG",
        "webp" => "WebP",
        _ => "PNG",
    }
}

fn texture(ctx: &egui::Context, img: &image::DynamicImage) -> TextureHandle {
    // Big photos are shown scaled down; edits always use the full image.
    let shown = if img.width().max(img.height()) > 2048 { img.thumbnail(2048, 2048) } else { img.clone() };
    let rgba = shown.into_rgba8();
    ctx.load_texture("editor", ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba), TextureOptions::LINEAR)
}

/// Square icon-only button with a tooltip.
pub(super) fn icon_button(ui: &mut Ui, rect: Rect, glyph: char, tip: &str) -> Response {
    // The preview pane and the editor both have "Open" buttons, so the id includes the parent ui's.
    let resp = ui.interact(rect, ui.id().with(("icon-btn", tip)), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4, NAV_HOVER);
    }
    icon(ui, rect.center(), glyph, 14.0, TEXT);
    label_info(&resp, WidgetType::Button, tip);
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A bordered button that can be greyed out. Returns true when clicked.
fn button_if(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    if enabled {
        return button(ui, label).clicked();
    }
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT).size().x);
    let (rect, _) = ui.allocate_exact_size(vec2(tw + 24.0, 30.0), Sense::hover());
    ui.painter().rect(rect, 4, Color32::from_rgb(0xF7, 0xF7, 0xF7), Stroke::new(1.0_f32, Color32::from_rgb(0xE6, 0xE6, 0xE6)), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font(13.5), Color32::from_rgb(0xA0, 0xA0, 0xA0));
    false
}

fn search_box(ui: &mut Ui, value: &mut String, hint: &str, id: &str, width: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    ui.painter().rect_filled(rect, 6, SEARCH_BG);
    let edit = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
    ui.put(
        edit,
        TextEdit::singleline(value)
            .id(Id::new(id))
            .frame(false)
            .font(font(13.5))
            .vertical_align(Align::Center)
            .margin(vec2(0.0, 0.0))
            .hint_text(egui::RichText::new(hint).color(SUBTLE)),
    )
}

// ---------------------------------------------------------------- text

impl TextState {
    /// Recomputes what depends on the text: language, Base64 check, find matches.
    fn analyze(&mut self) {
        self.lang = text::detect(&self.text);
        self.decodable = self.text.len() < 5_000_000 && text::base64_decode_text(&self.text).is_some();
        self.matches = text::find_all(&self.text, &self.find).len();
    }

    fn changed(&mut self, now: f64) {
        self.analyze();
        self.dirty_since = Some(now);
    }

    fn ui(&mut self, ui: &mut Ui, now: f64) {
        let full = ui.max_rect();
        // Row 1: Base64.
        let row = Rect::from_min_size(full.min, vec2(full.width(), 30.0));
        let mut r = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
        if button_if(&mut r, "Encode to Base64", !self.text.is_empty()) {
            self.text = text::base64_encode(self.text.as_bytes());
            self.msg = "Encoded to Base64".into();
            self.changed(now - SAVE_DELAY); // buttons save right away
        }
        if button_if(&mut r, "Decode from Base64", self.decodable) {
            if let Some(t) = text::base64_decode_text(&self.text) {
                self.text = t;
                self.msg = "Decoded from Base64".into();
                self.changed(now - SAVE_DELAY);
            }
        }

        // Rows 2-3: find, and replace right under it.
        let find_row = Rect::from_min_size(pos2(full.left(), row.bottom() + 10.0), vec2(full.width(), 30.0));
        let mut f = ui.new_child(UiBuilder::new().max_rect(find_row).layout(Layout::left_to_right(Align::Center)));
        icon(&f, pos2(find_row.left() + 8.0, find_row.center().y), I_SEARCH, 13.0, SUBTLE);
        f.add_space(22.0);
        let find_resp = search_box(&mut f, &mut self.find, "Find (Ctrl+F)", "editor-find", 320.0);
        if find_resp.changed() {
            self.matches = text::find_all(&self.text, &self.find).len();
            self.msg.clear();
        }
        if ui.ctx().input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            find_resp.request_focus();
        }
        if !self.find.is_empty() {
            let n = self.matches;
            f.add_space(6.0);
            f.label(egui::RichText::new(format!("{n} match{}", if n == 1 { "" } else { "es" })).font(font(12.5)).color(SUBTLE));
        }
        let rep_row = find_row.translate(vec2(0.0, 36.0));
        let mut rr = ui.new_child(UiBuilder::new().max_rect(rep_row).layout(Layout::left_to_right(Align::Center)));
        rr.add_space(22.0);
        search_box(&mut rr, &mut self.replace, "Replace with", "editor-replace", 320.0);
        if button_if(&mut rr, "Replace all", self.matches > 0) {
            let (t, n) = text::replace_all(&self.text, &self.find, &self.replace);
            self.text = t;
            self.msg = format!("Replaced {n}");
            self.changed(now - SAVE_DELAY);
        }

        // The text itself.
        let body = Rect::from_min_max(pos2(full.left(), rep_row.bottom() + 12.0), full.max);
        ui.painter().rect(body, 6, Color32::WHITE, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        let mut inner = ui.new_child(UiBuilder::new().max_rect(body.shrink(10.0)));
        let font_id = if self.lang.is_some() { FontId::monospace(13.5) } else { font(14.0) };
        let TextState { text, lang, find, cache, focus, .. } = self;
        let lang = *lang;
        let mut layouter = |ui: &Ui, s: &str, wrap: f32| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (s, wrap.to_bits(), find.as_str(), lang.map(|l| l.name())).hash(&mut h);
            let key = h.finish();
            if let Some((k, g)) = cache.as_ref() {
                if *k == key {
                    return g.clone();
                }
            }
            let mut job = code_job(s, lang, font_id.clone(), &text::find_all(s, find));
            job.wrap.max_width = wrap;
            let g = ui.fonts(|f| f.layout_job(job));
            *cache = Some((key, g.clone()));
            g
        };
        let mut changed = false;
        egui::ScrollArea::vertical().id_salt("editor-text").auto_shrink([false, false]).show(&mut inner, |ui| {
            let resp = ui.add(
                TextEdit::multiline(text)
                    .id(Id::new("editor-text"))
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(((body.height() - 20.0) / 18.0).max(1.0) as usize)
                    .lock_focus(lang.is_some()) // Tab indents code
                    .layouter(&mut layouter),
            );
            changed = resp.changed();
            if std::mem::take(focus) {
                resp.request_focus();
            }
        });
        if changed {
            self.msg.clear();
            self.changed(now);
        }
    }
}

// ---------------------------------------------------------------- image

impl ImageState {
    fn apply(&mut self, ctx: &egui::Context, id: u64, img: image::DynamicImage) {
        self.img = img;
        self.tex = texture(ctx, &self.img);
        self.size = (self.img.width(), self.img.height());
        self.crop = None;
        self.crop_edge = None;
        self.cropping = false;
        win::save_edited(id, self.img.clone(), self.format);
    }

    fn ui(&mut self, ui: &mut Ui, id: u64) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        let row = Rect::from_min_size(full.min, vec2(full.width(), 34.0));
        let mut r = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
        if tool_button(&mut r, I_ROTATE, "Rotate left", TEXT).clicked() {
            let img = self.img.rotate270();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_ROTATE, "Rotate right", TEXT).clicked() {
            let img = self.img.rotate90();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_FLIP, "Flip horizontal", TEXT).clicked() {
            let img = self.img.fliph();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_FLIP, "Flip vertical", TEXT).clicked() {
            let img = self.img.flipv();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_CROP, if self.cropping { "Cancel crop" } else { "Crop" }, if self.cropping { ACCENT } else { TEXT }).clicked() {
            self.cropping = !self.cropping;
            self.crop = None;
        }
        let selection = self.crop.map(|(a, b)| Rect::from_two_pos(a, b)).filter(|c| c.width() >= 2.0 && c.height() >= 2.0);
        if self.cropping {
            if button_if(&mut r, "Apply crop", selection.is_some()) {
                if let Some(c) = selection {
                    let img = self.img.crop_imm(c.left() as u32, c.top() as u32, c.width() as u32, c.height() as u32);
                    self.apply(&ctx, id, img);
                }
            }
        }

        // Second row: resize (aspect ratio locked) and file format.
        let row2 = row.translate(vec2(0.0, 40.0));
        let mut r2 = ui.new_child(UiBuilder::new().max_rect(row2).layout(Layout::left_to_right(Align::Center)));
        icon(&r2, pos2(row2.left() + 12.0, row2.center().y), I_RESIZE, 14.0, TEXT);
        r2.add_space(28.0);
        let (w0, h0) = (self.img.width() as f64, self.img.height() as f64);
        let (mut w, mut h) = self.size;
        r2.label("Width");
        if r2.add(egui::DragValue::new(&mut w).range(1..=20_000)).changed() {
            self.size = (w, ((w as f64 * h0 / w0).round() as u32).max(1));
        }
        r2.label("Height");
        if r2.add(egui::DragValue::new(&mut h).range(1..=20_000)).changed() {
            self.size = (((h as f64 * w0 / h0).round() as u32).max(1), h);
        }
        let new_size = self.size != (self.img.width(), self.img.height());
        if button_if(&mut r2, "Resize", new_size) {
            let img = self.img.resize_exact(self.size.0, self.size.1, image::imageops::FilterType::Lanczos3);
            self.apply(&ctx, id, img);
        }
        r2.add_space(24.0);
        r2.label("Format");
        let options: Vec<(&'static str, String)> = FORMATS.iter().map(|f| (*f, format_name(f).to_string())).collect();
        if let Some(fmt) = segmented(&mut r2, "editor-format", &options, self.format) {
            self.format = fmt;
            let img = self.img.clone();
            self.apply(&ctx, id, img);
        }
        if self.format == "jpg" && self.img.color().has_alpha() {
            r2.label(egui::RichText::new("JPEG has no transparency: see-through parts become white").font(font(12.0)).color(SUBTLE));
        }

        // The image, fitted; drag on it to choose the crop area.
        let body = Rect::from_min_max(pos2(full.left(), row2.bottom() + 12.0), full.max);
        let size = self.tex.size_vec2();
        let scale = (body.width() / size.x).min(body.height() / size.y).min(4.0);
        let shown = Rect::from_center_size(body.center(), size * scale);
        ui.painter().rect_filled(shown.expand(1.0), 2, BORDER);
        ui.painter().image(self.tex.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        if self.cropping {
            let to_px = |p: egui::Pos2| {
                let p = shown.clamp(p);
                pos2(((p.x - shown.left()) / shown.width() * w0 as f32).round(), ((p.y - shown.top()) / shown.height() * h0 as f32).round())
            };
            let to_screen = |p: egui::Pos2| pos2(shown.left() + p.x / w0 as f32 * shown.width(), shown.top() + p.y / h0 as f32 * shown.height());
            let sel = self.crop.map(|(a, b)| Rect::from_two_pos(to_screen(a), to_screen(b)));
            // What a press at `p` grabs: the edges/corner within 8 screen pixels, all false = inside (moves the
            // whole selection), None = outside (starts a new one).
            let grab = |p: egui::Pos2| -> Option<[bool; 4]> {
                let s = sel?;
                if !s.expand(8.0).contains(p) {
                    return None;
                }
                let near = |a: f32, b: f32| (a - b).abs() <= 8.0;
                let e = [near(p.x, s.left()), near(p.y, s.top()), near(p.x, s.right()), near(p.y, s.bottom())];
                (e.iter().any(|x| *x) || s.contains(p)).then_some(e)
            };
            let cursor = |e: [bool; 4]| match e {
                [false, false, false, false] => egui::CursorIcon::Move,
                [true, true, ..] | [_, _, true, true] => egui::CursorIcon::ResizeNwSe,
                [true, _, _, true] | [_, true, true, _] => egui::CursorIcon::ResizeNeSw,
                [true, ..] | [_, _, true, _] => egui::CursorIcon::ResizeHorizontal,
                _ => egui::CursorIcon::ResizeVertical,
            };
            let resp = ui.interact(shown.expand(8.0), Id::new("crop"), Sense::drag());
            let hover_edge = resp.hover_pos().and_then(grab).or(self.crop_edge);
            let resp = resp.on_hover_cursor(hover_edge.map_or(egui::CursorIcon::Crosshair, cursor));
            // Only while really dragging: a press alone must not move the selection.
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                if resp.drag_started() {
                    // Start where the button went down, not where the drag was first noticed.
                    let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    self.crop_edge = grab(start);
                    match (self.crop_edge, self.crop) {
                        // Grabbed an edge or corner: keep the selection, normalized to (top-left, bottom-right).
                        (Some(_), Some((a, b))) => {
                            self.crop = Some((a.min(b), a.max(b)));
                            self.crop_from = (a.min(b), a.max(b));
                        }
                        _ => self.crop = Some((to_px(start), to_px(p))),
                    }
                }
                let q = to_px(p);
                match (self.crop_edge, self.crop.as_mut()) {
                    // Inside: move the whole selection with the cursor, kept within the image.
                    (Some([false, false, false, false]), Some((a, b))) => {
                        let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                        let (a0, b0) = self.crop_from;
                        let d = (p - start) * vec2(w0 as f32 / shown.width(), h0 as f32 / shown.height());
                        let d = vec2(d.x.clamp(-a0.x, w0 as f32 - b0.x), d.y.clamp(-a0.y, h0 as f32 - b0.y)).round();
                        (*a, *b) = (a0 + d, b0 + d);
                    }
                    (Some([l, t, r, btm]), Some((a, b))) => {
                        if l {
                            a.x = q.x;
                        }
                        if t {
                            a.y = q.y;
                        }
                        if r {
                            b.x = q.x;
                        }
                        if btm {
                            b.y = q.y;
                        }
                    }
                    (None, Some((_, b))) => *b = q,
                    _ => {}
                }
            }
            if resp.drag_stopped() {
                self.crop_edge = None;
            }
            if let Some(c) = self.crop.map(|(a, b)| Rect::from_two_pos(a, b)) {
                let sel = Rect::from_min_max(to_screen(c.min), to_screen(c.max));
                // Dim everything outside the selection.
                let dim = Color32::from_black_alpha(110);
                let p = ui.painter();
                p.rect_filled(Rect::from_min_max(shown.min, pos2(shown.right(), sel.top())), 0, dim);
                p.rect_filled(Rect::from_min_max(pos2(shown.left(), sel.bottom()), shown.max), 0, dim);
                p.rect_filled(Rect::from_min_max(pos2(shown.left(), sel.top()), pos2(sel.left(), sel.bottom())), 0, dim);
                p.rect_filled(Rect::from_min_max(pos2(sel.right(), sel.top()), pos2(shown.right(), sel.bottom())), 0, dim);
                p.rect_stroke(sel, 0, Stroke::new(1.5_f32, Color32::WHITE), StrokeKind::Outside);
                // Handles on the corners and edge middles: drag them to adjust the selection.
                for (x, y) in [(sel.left(), sel.top()), (sel.center().x, sel.top()), (sel.right(), sel.top()), (sel.right(), sel.center().y), (sel.right(), sel.bottom()), (sel.center().x, sel.bottom()), (sel.left(), sel.bottom()), (sel.left(), sel.center().y)] {
                    let hr = Rect::from_center_size(pos2(x, y), vec2(9.0, 9.0));
                    p.rect(hr, 1, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_gray(90)), StrokeKind::Inside);
                }
                // Size label above the box, or just inside it when the box touches the image's top.
                let label_y = if sel.top() - 18.0 < shown.top() { 12.0 } else { -10.0 };
                p.text(sel.left_top() + vec2(4.0, label_y), Align2::LEFT_CENTER, format!("{} × {}", c.width(), c.height()), font(12.0), Color32::WHITE);
            } else {
                let g = ui.fonts(|f| f.layout_no_wrap("Drag to choose the area to keep".into(), font(14.0), Color32::WHITE));
                let pill = Rect::from_center_size(shown.center(), g.size() + vec2(24.0, 12.0));
                ui.painter().rect_filled(pill, 6, Color32::from_black_alpha(170));
                ui.painter().galley(pill.center() - g.size() / 2.0, g, Color32::WHITE);
            }
        }
    }
}
