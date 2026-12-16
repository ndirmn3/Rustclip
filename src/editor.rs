use super::*;
use crate::text::{self, Lang, Tok};
use eframe::egui::text::TextFormat;
use eframe::egui::Galley;
use std::ops::Range;

const I_EDIT: char = '\u{E70F}';
const I_RUN: char = '\u{E768}';
const I_DRAW: char = '\u{EE56}';
pub(super) const I_OPEN_LINK: char = '\u{E8A7}';
pub(super) const I_OPEN_PATH: char = '\u{E838}';
const I_ROTATE: char = '\u{E7AD}';
const I_FLIP: char = '\u{E8AB}';
const I_CROP: char = '\u{E7A8}';
const I_RESIZE: char = '\u{E740}';
const SAVE_DELAY: f64 = 0.5;
const FORMATS: [&str; 3] = ["png", "jpg", "webp"];

pub(super) fn edit_icon() -> char {
    I_EDIT
}

fn tok_color(t: Tok) -> Color32 {
    match t {
        Tok::Plain => TEXT(),
        Tok::Keyword => TOK_KEYWORD(),
        Tok::Str => TOK_STR(),
        Tok::Comment => TOK_COMMENT(),
        Tok::Number => TOK_NUMBER(),
        Tok::Func => TOK_FUNC(),
        Tok::Type => TOK_TYPE(),
        Tok::Tag => TOK_TAG(),
        Tok::Attr => TOK_ATTR(),
    }
}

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
        let background = if hit { FIND_HIT() } else { Color32::TRANSPARENT };
        job.append(&text[a..b], 0.0, TextFormat { font_id: font.clone(), color: tok_color(tok), background, ..Default::default() });
    }
    job
}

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
    focus: bool,
    msg: String,
    cache: Option<(u64, Arc<Galley>)>,
    show_preview: bool,
    split: f32,
    preview: Option<HtmlPreview>,
    preview_err: Option<String>,
}

/// A WebView2 child window over the editor, showing the HTML.
struct HtmlPreview {
    web: wry::WebView,
    _data: wry::WebContext, // must outlive the webview, so it's declared (and dropped) after it
    rect: Rect,
}

struct Parent(isize);

impl raw_window_handle::HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let h = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::Win32WindowHandle::new(h).into()) })
    }
}

fn physical(ctx: &egui::Context, r: Rect) -> wry::Rect {
    let p = ctx.pixels_per_point();
    wry::Rect {
        position: wry::dpi::PhysicalPosition::new((r.left() * p).round() as i32, (r.top() * p).round() as i32).into(),
        size: wry::dpi::PhysicalSize::new((r.width() * p).round().max(1.0) as u32, (r.height() * p).round().max(1.0) as u32).into(),
    }
}

impl HtmlPreview {
    // WebView2 takes at most ~2 MB of HTML this way.
    fn open(ctx: &egui::Context, html: &str, rect: Rect) -> Result<HtmlPreview, String> {
        let mut data = wry::WebContext::new(Some(std::env::temp_dir().join("Rustclip-WebView2")));
        let web = wry::WebViewBuilder::new_with_web_context(&mut data)
            .with_html(html)
            .with_bounds(physical(ctx, rect))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .build_as_child(&Parent(win::main_hwnd()))
            .map_err(|e| e.to_string())?;
        Ok(HtmlPreview { web, _data: data, rect })
    }
}

struct ImageState {
    img: image::DynamicImage,
    tex: TextureHandle,
    format: &'static str,
    cropping: bool,
    crop: Option<(egui::Pos2, egui::Pos2)>,
    crop_edge: Option<[bool; 4]>,
    crop_from: (egui::Pos2, egui::Pos2),
    size: (u32, u32),
    drawing: bool,
    tool: Tool,
    ink: Color32,
    hex: String,
    stroke: Vec<egui::Pos2>,
    picked: Option<(u32, u32)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Marker,
    Pen,
    Highlighter,
}

impl Tool {
    /// Line width in screen points, so it looks the same however much the image is zoomed.
    fn width(self) -> f32 {
        match self {
            Tool::Marker => 8.0,
            Tool::Pen => 3.0,
            Tool::Highlighter => 22.0,
        }
    }
    fn opacity(self) -> f32 {
        if self == Tool::Highlighter { 0.35 } else { 1.0 }
    }
}

const INKS: [(&str, u32); 12] = [
    ("Black", 0x000000),
    ("White", 0xFFFFFF),
    ("Gray", 0x808080),
    ("Brown", 0x8B4513),
    ("Red", 0xE53935),
    ("Orange", 0xFB8C00),
    ("Yellow", 0xFDD835),
    ("Green", 0x43A047),
    ("Blue", 0x1E88E5),
    ("Purple", 0x8E24AA),
    ("Pink", 0xEC407A),
    ("Cyan", 0x00ACC1),
];

fn hex_of(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    let s = match s.len() {
        3 => s.chars().flat_map(|c| [c, c]).collect(),
        6 => s.to_string(),
        _ => return None,
    };
    u32::from_str_radix(&s, 16).ok().map(rgb)
}

/// Paints a stroke (points in image pixels) onto a copy of `img`, with smooth edges.
fn draw_stroke(img: &image::DynamicImage, pts: &[egui::Pos2], radius: f32, color: Color32, opacity: f32) -> image::DynamicImage {
    let mut out = img.to_rgba8();
    let (w, h) = out.dimensions();
    let pad = radius + 1.0;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    let left = (x0 - pad).floor().max(0.0) as u32;
    let top = (y0 - pad).floor().max(0.0) as u32;
    let right = ((x1 + pad).ceil() as i64).clamp(0, w as i64 - 1) as u32;
    let bottom = ((y1 + pad).ceil() as i64).clamp(0, h as i64 - 1) as u32;
    if pts.is_empty() || left > right || top > bottom {
        return img.clone();
    }
    let bw = (right - left + 1) as usize;
    let mut cover = vec![0f32; bw * (bottom - top + 1) as usize];
    let mut stamp = |c: egui::Pos2| {
        let ys = (c.y - pad).floor().max(top as f32) as u32..=((c.y + pad).ceil().min(bottom as f32)) as u32;
        for y in ys {
            for x in (c.x - pad).floor().max(left as f32) as u32..=((c.x + pad).ceil().min(right as f32)) as u32 {
                let d = (pos2(x as f32 + 0.5, y as f32 + 0.5) - c).length();
                let a = (radius + 0.5 - d).clamp(0.0, 1.0);
                let i = (y - top) as usize * bw + (x - left) as usize;
                cover[i] = cover[i].max(a);
            }
        }
    };
    stamp(pts[0]);
    for seg in pts.windows(2) {
        let steps = ((seg[1] - seg[0]).length() / (radius * 0.5).max(0.5)).ceil().max(1.0) as usize;
        for i in 1..=steps {
            stamp(seg[0].lerp(seg[1], i as f32 / steps as f32));
        }
    }
    let ink = [color.r() as f32, color.g() as f32, color.b() as f32];
    for (i, a) in cover.iter().enumerate().filter(|(_, a)| **a > 0.0) {
        let a = a * opacity;
        let px = out.get_pixel_mut(left + (i % bw) as u32, top + (i / bw) as u32);
        for ch in 0..3 {
            px[ch] = (px[ch] as f32 * (1.0 - a) + ink[ch] * a).round() as u8;
        }
        px[3] = (a * 255.0 + px[3] as f32 * (1.0 - a)).round() as u8;
    }
    if img.color().has_alpha() {
        image::DynamicImage::ImageRgba8(out)
    } else {
        image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(out).to_rgb8())
    }
}

/// Paints a line number left of the first row of every line of `galley` (drawn at `origin`).
fn paint_line_numbers(ui: &Ui, galley: &Galley, origin: egui::Pos2, left_x: f32, size: f32) {
    let clip = ui.clip_rect();
    let mut line = 1;
    let mut starts_line = true;
    for row in &galley.rows {
        let y = origin.y + row.rect.center().y;
        if starts_line && y > clip.top() - 20.0 && y < clip.bottom() + 20.0 {
            ui.painter().text(pos2(left_x, y), Align2::LEFT_CENTER, line.to_string(), FontId::monospace(size), SUBTLE());
        }
        if starts_line {
            line += 1;
        }
        starts_line = row.ends_with_newline;
    }
}

/// Room for the line numbers of `text` plus a gap before the text, in points.
fn gutter_width(ui: &Ui, text: &str, size: f32) -> f32 {
    let digits = (text.matches('\n').count() + 1).to_string().len();
    let digit = ui.fonts(|f| f.glyph_width(&FontId::monospace(size), '0'));
    (digits as f32 * digit + 20.0).ceil()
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
                    show_preview: false,
                    split: 0.5,
                    preview: None,
                    preview_err: None,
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
                Kind::Image(ImageState {
                    img,
                    tex,
                    format,
                    cropping: false,
                    crop: None,
                    crop_edge: None,
                    crop_from: Default::default(),
                    size,
                    drawing: false,
                    tool: Tool::Marker,
                    ink: rgb(0xE53935),
                    hex: "#E53935".into(),
                    stroke: Vec::new(),
                    picked: None,
                })
            }
        };
        Some(Editor { id, kind })
    }

    pub fn flush(&mut self, s: &mut Store) {
        if let Kind::Text(st) = &mut self.kind {
            if st.dirty_since.take().is_some() {
                s.set_text(self.id, st.text.clone());
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, s: &mut Store) -> bool {
        let Some(item) = s.items.iter().find(|i| i.id == self.id) else {
            return false;
        };
        let bytes = item.bytes;
        let mut open = !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let now = ctx.input(|i| i.time);

        let screen = ctx.screen_rect();
        let area = Rect::from_min_max(pos2(screen.left(), screen.top() + TITLE_H), screen.max);
        egui::Area::new(Id::new("editor")).order(egui::Order::Foreground).fixed_pos(area.min).show(ctx, |ui| {
            let _ = ui.allocate_rect(area, Sense::click_and_drag());
            ui.painter().rect_filled(area, 0, Color32::from_black_alpha(40));
            let panel = area.shrink(12.0);
            ui.painter().rect(panel, 8, CARD(), Stroke::new(1.0_f32, BORDER()), StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(panel.shrink2(vec2(18.0, 12.0))));
            let ui = &mut ui;

            let head = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 40.0));
            let (title, glyph, color, target) = match &self.kind {
                Kind::Image(_) => ("Edit image", I_PHOTO, PINK(), None),
                Kind::Text(st) => {
                    let link = st.text.trim();
                    let is_link = (link.starts_with("https://") || link.starts_with("http://")) && !link.contains(char::is_whitespace);
                    if is_link {
                        ("Edit link", I_LINK, GREEN(), Some((I_OPEN_LINK, "Open in browser", link.to_string())))
                    } else {
                        let path = text::windows_path(&st.text).map(|p| (I_OPEN_PATH, "Open", p));
                        ("Edit text", I_DOC, BLUE(), path)
                    }
                }
            };
            icon(ui, pos2(head.left() + 10.0, head.center().y - 8.0), glyph, 16.0, color);
            ui.painter().text(pos2(head.left() + 28.0, head.center().y - 8.0), Align2::LEFT_CENTER, title, semibold(15.0), TEXT());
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
            text_fit(ui, pos2(head.left(), head.center().y + 12.0), &status, font(12.5), SUBTLE(), head.width() - 120.0);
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
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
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
    let shown = if img.width().max(img.height()) > 2048 { img.thumbnail(2048, 2048) } else { img.clone() };
    let rgba = shown.into_rgba8();
    ctx.load_texture("editor", ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba), TextureOptions::LINEAR)
}

pub(super) fn icon_button(ui: &mut Ui, rect: Rect, glyph: char, tip: &str) -> Response {
    let resp = ui.interact(rect, ui.id().with(("icon-btn", tip)), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4, NAV_HOVER());
    }
    icon(ui, rect.center(), glyph, 14.0, TEXT());
    label_info(&resp, WidgetType::Button, tip);
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn button_if(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    if enabled {
        return button(ui, label).clicked();
    }
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT()).size().x);
    let (rect, _) = ui.allocate_exact_size(vec2(tw + 24.0, 30.0), Sense::hover());
    ui.painter().rect(rect, 4, CONTROL_DOWN(), Stroke::new(1.0_f32, BORDER()), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font(13.5), STRONG_BORDER());
    false
}

fn search_box(ui: &mut Ui, value: &mut String, hint: &str, id: &str, width: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    ui.painter().rect_filled(rect, 6, SEARCH_BG());
    let edit = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
    ui.put(
        edit,
        TextEdit::singleline(value)
            .id(Id::new(id))
            .frame(false)
            .font(font(13.5))
            .vertical_align(Align::Center)
            .margin(vec2(0.0, 0.0))
            .hint_text(egui::RichText::new(hint).color(SUBTLE())),
    )
}

impl TextState {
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
        let row = Rect::from_min_size(full.min, vec2(full.width(), 30.0));
        let mut r = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
        if button_if(&mut r, "Encode to Base64", !self.text.is_empty()) {
            self.text = text::base64_encode(self.text.as_bytes());
            self.msg = "Encoded to Base64".into();
            self.changed(now - SAVE_DELAY);
        }
        if button_if(&mut r, "Decode from Base64", self.decodable) {
            if let Some(t) = text::base64_decode_text(&self.text) {
                self.text = t;
                self.msg = "Decoded from Base64".into();
                self.changed(now - SAVE_DELAY);
            }
        }
        if self.lang != Some(Lang::Html) {
            self.show_preview = false;
        } else {
            let mut rt = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
            if self.preview.is_some() {
                let (rr, _) = rt.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                if icon_button(&mut rt, rr, I_RUN, "Run (reload the preview)").clicked() {
                    if let Some(p) = &self.preview {
                        let _ = p.web.load_html(&self.text);
                    }
                }
                rt.add_space(6.0);
            }
            toggle(&mut rt, &mut self.show_preview);
            rt.label(egui::RichText::new("HTML preview").font(font(13.5)).color(TEXT()));
        }

        let find_row = Rect::from_min_size(pos2(full.left(), row.bottom() + 10.0), vec2(full.width(), 30.0));
        let mut f = ui.new_child(UiBuilder::new().max_rect(find_row).layout(Layout::left_to_right(Align::Center)));
        icon(&f, pos2(find_row.left() + 8.0, find_row.center().y), I_SEARCH, 13.0, SUBTLE());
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
            f.label(egui::RichText::new(format!("{n} match{}", if n == 1 { "" } else { "es" })).font(font(12.5)).color(SUBTLE()));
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

        let area = Rect::from_min_max(pos2(full.left(), rep_row.bottom() + 12.0), full.max);
        let t = ui.ctx().animate_bool_with_time(Id::new("html-preview-slide"), self.show_preview, 0.25);
        let split = area.left() + area.width() * (1.0 - (1.0 - self.split) * t);
        let body = Rect::from_min_max(area.min, pos2(split - 6.0 * t, area.bottom()));
        let pane = Rect::from_min_max(pos2(split + 6.0 * t, area.top()), area.max);
        if self.show_preview && t >= 1.0 {
            let handle = Rect::from_min_max(pos2(split - 6.0, area.top()), pos2(split + 6.0, area.bottom()));
            let resp = ui.interact(handle, Id::new("html-preview-divider"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if resp.hovered() || resp.dragged() {
                ui.painter().rect_filled(Rect::from_center_size(handle.center(), vec2(3.0, 40.0)), 2, STRONG_BORDER());
            }
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                self.split = ((p.x - area.left()) / area.width()).clamp(0.15, 0.85);
            }
        }
        if t > 0.0 {
            ui.painter().rect(pane, 6, PAPER(), Stroke::new(1.0_f32, BORDER()), StrokeKind::Inside);
        }
        if self.show_preview {
            let inner = pane.shrink(1.0);
            match &mut self.preview {
                Some(p) if p.rect != inner => {
                    let _ = p.web.set_bounds(physical(ui.ctx(), inner));
                    p.rect = inner;
                }
                Some(_) => {}
                None if self.preview_err.is_none() => match HtmlPreview::open(ui.ctx(), &self.text, inner) {
                    Ok(p) => self.preview = Some(p),
                    Err(e) => self.preview_err = Some(e),
                },
                None => {}
            }
            if let Some(p) = &self.preview {
                // Clicking back into Rustclip must take keyboard focus back from the webview.
                if ui.input(|i| i.pointer.any_pressed()) {
                    let _ = p.web.focus_parent();
                }
            }
            if let Some(e) = &self.preview_err {
                let msg = format!("Couldn't start the preview: {e}");
                text_fit(ui, pos2(pane.left() + 14.0, pane.top() + 20.0), &msg, font(13.0), SUBTLE(), pane.width() - 28.0);
            }
        } else {
            self.preview = None;
            self.preview_err = None;
        }
        ui.painter().rect(body, 6, PAPER(), Stroke::new(1.0_f32, BORDER()), StrokeKind::Inside);
        let mut inner = ui.new_child(UiBuilder::new().max_rect(body.shrink2(vec2(6.0, 10.0))));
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
            let gutter = gutter_width(ui, text, 12.5);
            let out = TextEdit::multiline(text)
                .id(Id::new("editor-text"))
                .frame(false)
                .desired_width(f32::INFINITY)
                .desired_rows(((body.height() - 20.0) / 18.0).max(1.0) as usize)
                .lock_focus(lang.is_some())
                .margin(egui::Margin { left: gutter as i8, ..Default::default() })
                .layouter(&mut layouter)
                .show(ui);
            paint_line_numbers(ui, &out.galley, out.galley_pos, out.response.rect.left(), 12.5);
            let resp = out.response;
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
        if tool_button(&mut r, I_ROTATE, "Rotate left", TEXT()).clicked() {
            let img = self.img.rotate270();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_ROTATE, "Rotate right", TEXT()).clicked() {
            let img = self.img.rotate90();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_FLIP, "Flip horizontal", TEXT()).clicked() {
            let img = self.img.fliph();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_FLIP, "Flip vertical", TEXT()).clicked() {
            let img = self.img.flipv();
            self.apply(&ctx, id, img);
        }
        if tool_button(&mut r, I_CROP, if self.cropping { "Cancel crop" } else { "Crop" }, if self.cropping { ACCENT() } else { TEXT() }).clicked() {
            self.cropping = !self.cropping;
            self.crop = None;
            self.drawing = false;
        }
        if tool_button(&mut r, I_DRAW, if self.drawing { "Stop drawing" } else { "Draw" }, if self.drawing { ACCENT() } else { TEXT() }).clicked() {
            self.drawing = !self.drawing;
            self.cropping = false;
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

        let row2 = row.translate(vec2(0.0, 40.0));
        let mut r2 = ui.new_child(UiBuilder::new().max_rect(row2).layout(Layout::left_to_right(Align::Center)));
        let (w0, h0) = (self.img.width() as f64, self.img.height() as f64);
        if self.drawing {
            let tools = [(Tool::Marker, "Marker".to_string()), (Tool::Pen, "Pen".to_string()), (Tool::Highlighter, "Highlighter".to_string())];
            if let Some(t) = segmented(&mut r2, "editor-tool", &tools, self.tool, |_| true) {
                self.tool = t;
            }
            r2.add_space(16.0);
            for (name, c) in INKS {
                let c = rgb(c);
                let (sr, resp) = r2.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                if self.ink == c {
                    r2.painter().circle_stroke(sr.center(), 10.5, Stroke::new(2.0_f32, ACCENT()));
                }
                r2.painter().circle(sr.center(), 7.5, c, Stroke::new(1.0_f32, STRONG_BORDER()));
                label_info(&resp, WidgetType::Button, name);
                if resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.ink = c;
                    self.hex = hex_of(c);
                }
            }
            r2.add_space(10.0);
            if search_box(&mut r2, &mut self.hex, "#RRGGBB", "editor-hex", 96.0).changed() {
                if let Some(c) = parse_hex(&self.hex) {
                    self.ink = c;
                }
            }
            let (sr, _) = r2.allocate_exact_size(vec2(26.0, 22.0), Sense::hover());
            r2.painter().rect(sr.shrink2(vec2(3.0, 0.0)), 4, self.ink, Stroke::new(1.0_f32, STRONG_BORDER()), StrokeKind::Inside);
            return self.canvas(ui, id, row2);
        }
        icon(&r2, pos2(row2.left() + 12.0, row2.center().y), I_RESIZE, 14.0, TEXT());
        r2.add_space(28.0);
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
        if let Some(fmt) = segmented(&mut r2, "editor-format", &options, self.format, |_| true) {
            self.format = fmt;
            let img = self.img.clone();
            self.apply(&ctx, id, img);
        }
        if self.format == "jpg" && self.img.color().has_alpha() {
            r2.label(egui::RichText::new("JPEG has no transparency: see-through parts become white").font(font(12.0)).color(SUBTLE()));
        }

        self.canvas(ui, id, row2);
    }

    /// The image itself: right-click for its color, drag to draw or crop.
    fn canvas(&mut self, ui: &mut Ui, id: u64, row2: Rect) {
        let full = ui.max_rect();
        let (w0, h0) = (self.img.width() as f64, self.img.height() as f64);
        let body = Rect::from_min_max(pos2(full.left(), row2.bottom() + 12.0), full.max);
        let size = self.tex.size_vec2();
        let scale = (body.width() / size.x).min(body.height() / size.y).min(4.0);
        let shown = Rect::from_center_size(body.center(), size * scale);
        ui.painter().rect_filled(shown.expand(1.0), 2, BORDER());
        ui.painter().image(self.tex.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

        let to_img = |p: egui::Pos2| pos2((p.x - shown.left()) / shown.width() * w0 as f32, (p.y - shown.top()) / shown.height() * h0 as f32);
        let to_screen = |p: egui::Pos2| pos2(shown.left() + p.x / w0 as f32 * shown.width(), shown.top() + p.y / h0 as f32 * shown.height());
        let sense = if self.drawing { Sense::click_and_drag() } else { Sense::click() };
        let resp = ui.interact(shown, Id::new("editor-image"), sense);
        if resp.secondary_clicked() {
            self.picked = resp.interact_pointer_pos().map(|p| {
                let q = to_img(p);
                ((q.x.max(0.0) as u32).min(self.img.width() - 1), (q.y.max(0.0) as u32).min(self.img.height() - 1))
            });
        }
        resp.context_menu(|ui| {
            let Some((x, y)) = self.picked else { return };
            use image::GenericImageView;
            let p = self.img.get_pixel(x, y);
            let c = Color32::from_rgb(p[0], p[1], p[2]);
            let hex = hex_of(c);
            ui.horizontal(|ui| {
                let (sr, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                ui.painter().rect(sr, 3, c, Stroke::new(1.0_f32, STRONG_BORDER()), StrokeKind::Inside);
                ui.label(egui::RichText::new(&hex).font(FontId::monospace(13.0)).color(TEXT()));
            });
            if ui.button(format!("Copy color {hex}")).clicked() {
                ui.ctx().copy_text(hex.clone());
                ui.close_menu();
            }
            if ui.button("Draw with this color").clicked() {
                (self.ink, self.hex, self.drawing, self.cropping) = (c, hex, true, false);
                ui.close_menu();
            }
        });
        if self.drawing {
            let resp = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
            let held = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
            if held {
                if let Some(q) = resp.interact_pointer_pos().map(to_img) {
                    if self.stroke.last() != Some(&q) {
                        self.stroke.push(q);
                    }
                }
            }
            let ink = self.ink.gamma_multiply(self.tool.opacity());
            let pts: Vec<_> = self.stroke.iter().map(|p| to_screen(*p)).collect();
            match pts.len() {
                0 => {}
                1 => {
                    ui.painter().circle_filled(pts[0], self.tool.width() / 2.0, ink);
                }
                _ => {
                    ui.painter().add(egui::Shape::line(pts, Stroke::new(self.tool.width(), ink)));
                }
            }
            if !held && !self.stroke.is_empty() {
                let radius = self.tool.width() / 2.0 * w0 as f32 / shown.width();
                let img = draw_stroke(&self.img, &std::mem::take(&mut self.stroke), radius, self.ink, self.tool.opacity());
                self.apply(&ui.ctx().clone(), id, img);
            }
        }
        if self.cropping {
            let to_px = |p: egui::Pos2| {
                let p = shown.clamp(p);
                pos2(((p.x - shown.left()) / shown.width() * w0 as f32).round(), ((p.y - shown.top()) / shown.height() * h0 as f32).round())
            };
            let to_screen = |p: egui::Pos2| pos2(shown.left() + p.x / w0 as f32 * shown.width(), shown.top() + p.y / h0 as f32 * shown.height());
            let sel = self.crop.map(|(a, b)| Rect::from_two_pos(to_screen(a), to_screen(b)));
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
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                if resp.drag_started() {
                    let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    self.crop_edge = grab(start);
                    match (self.crop_edge, self.crop) {
                        (Some(_), Some((a, b))) => {
                            self.crop = Some((a.min(b), a.max(b)));
                            self.crop_from = (a.min(b), a.max(b));
                        }
                        _ => self.crop = Some((to_px(start), to_px(p))),
                    }
                }
                let q = to_px(p);
                match (self.crop_edge, self.crop.as_mut()) {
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
                let dim = Color32::from_black_alpha(110);
                let p = ui.painter();
                p.rect_filled(Rect::from_min_max(shown.min, pos2(shown.right(), sel.top())), 0, dim);
                p.rect_filled(Rect::from_min_max(pos2(shown.left(), sel.bottom()), shown.max), 0, dim);
                p.rect_filled(Rect::from_min_max(pos2(shown.left(), sel.top()), pos2(sel.left(), sel.bottom())), 0, dim);
                p.rect_filled(Rect::from_min_max(pos2(sel.right(), sel.top()), pos2(shown.right(), sel.bottom())), 0, dim);
                p.rect_stroke(sel, 0, Stroke::new(1.5_f32, Color32::WHITE), StrokeKind::Outside);
                for (x, y) in [(sel.left(), sel.top()), (sel.center().x, sel.top()), (sel.right(), sel.top()), (sel.right(), sel.center().y), (sel.right(), sel.bottom()), (sel.center().x, sel.bottom()), (sel.left(), sel.bottom()), (sel.left(), sel.center().y)] {
                    let hr = Rect::from_center_size(pos2(x, y), vec2(9.0, 9.0));
                    p.rect(hr, 1, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_gray(90)), StrokeKind::Inside);
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_hex("#1E88E5"), Some(rgb(0x1E88E5)));
        assert_eq!(parse_hex("f00"), Some(rgb(0xFF0000)));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#GGGGGG"), None);
        assert_eq!(hex_of(rgb(0x0A0B0C)), "#0A0B0C");
    }

    #[test]
    fn strokes_paint_only_along_the_line() {
        let white = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(20, 20, image::Rgb([255, 255, 255])));
        let out = draw_stroke(&white, &[pos2(2.0, 10.0), pos2(18.0, 10.0)], 2.0, rgb(0x000000), 1.0).into_rgb8();
        assert_eq!(out.get_pixel(10, 9).0, [0, 0, 0]);
        assert_eq!(out.get_pixel(10, 2).0, [255, 255, 255]);
        let faint = draw_stroke(&white, &[pos2(10.0, 10.0)], 3.0, rgb(0x000000), 0.35).into_rgb8();
        assert_eq!(faint.get_pixel(10, 10).0, [166, 166, 166]);
    }
}
