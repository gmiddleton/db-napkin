//! The window: toolbar, grid and status bar.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    self, text::CCursor, text::CCursorRange, Align, Align2, Button, Color32, CornerRadius, CursorIcon, Event,
    EventFilter, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Pos2,
    Modal, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Theme, Vec2, ViewportCommand, Visuals,
};

use crate::doc::{self, Doc, Session, Settings};
use crate::export::write_xlsx;
use crate::sheet::{cell_name, col_name, Pos, Rect, Sheet, COLS, ROWS, TABLE_COLORS};

// Sizes at 100% zoom, in points.
const ROW_H: f32 = 26.0;
const HEAD_H: f32 = 24.0;
const ROW_HEAD_W: f32 = 46.0;
const COL_W: f32 = 120.0;
const MIN_COL_W: f32 = 36.0;
const FONT: f32 = 13.5;
const HEAD_FONT: f32 = 11.5;
const PAD: f32 = 6.0;
const ZOOMS: [f32; 13] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
const UNDO_LIMIT: usize = 300;
/// Seconds of quiet before autosave writes.
const AUTOSAVE_DELAY: f64 = 0.8;
pub const APP_NAME: &str = "DB Napkin";

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Colours for one theme.
struct Palette {
    bg: Color32,
    cell: Color32,
    grid: Color32,
    line: Color32,
    head: Color32,
    head_fg: Color32,
    fg: Color32,
    muted: Color32,
    accent: Color32,
    on_accent: Color32,
    link: Color32,
}

impl Palette {
    fn get(dark: bool) -> Self {
        let hex = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        if dark {
            Palette {
                bg: hex(0x131715),
                cell: hex(0x1a1f1d),
                grid: hex(0x29302d),
                line: hex(0x343c38),
                head: hex(0x202623),
                head_fg: hex(0x8b9690),
                fg: hex(0xe3e9e6),
                muted: hex(0x8b9690),
                accent: hex(0x45b8a5),
                on_accent: hex(0x0d1a17),
                link: hex(0xb4c2bc),
            }
        } else {
            Palette {
                bg: hex(0xf3f5f4),
                cell: hex(0xffffff),
                grid: hex(0xe4e8e6),
                line: hex(0xd3d9d6),
                head: hex(0xeef1f0),
                head_fg: hex(0x6a7571),
                fg: hex(0x1c2320),
                muted: hex(0x6a7571),
                accent: hex(0x1f7a6d),
                on_accent: hex(0xffffff),
                link: hex(0x46524d),
            }
        }
    }

    fn accent_soft(&self) -> Color32 {
        let a = self.accent;
        Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 36)
    }
}

/// Linear mix: `amount` of `a`, the rest `b`.
fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 * amount + y as f32 * (1.0 - amount)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn table_color(i: usize) -> Color32 {
    let [r, g, b] = TABLE_COLORS[i % TABLE_COLORS.len()];
    Color32::from_rgb(r, g, b)
}

struct Edit {
    pos: Pos,
    text: String,
    /// Put the cursor at the end on the first frame.
    fresh: bool,
    /// Frames spent waiting for keyboard focus, and whether it arrived.
    focus_wait: u8,
    had_focus: bool,
}

enum Drag {
    Cells,
    Cols,
    Rows,
    Resize { col: usize, start_x: f32, start_w: f32 },
}

/// What is under the pointer in the grid.
enum Hit {
    Cell(Pos),
    ColHead(usize),
    RowHead(usize),
    ColEdge(usize),
    Corner,
}

/// An action waiting on the "unsaved changes" question.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    New,
    Open(PathBuf),
    Close,
}

/// The route of a line between two cells: out of the facing sides, with one
/// vertical run in between. Cells in overlapping columns are joined on the right.
fn link_path(a: egui::Rect, b: egui::Rect, gap: f32) -> Vec<Pos2> {
    let (ay, by) = (a.center().y, b.center().y);
    let (sx, ex, mx) = if b.min.x >= a.max.x {
        (a.max.x, b.min.x, (a.max.x + b.min.x) / 2.0)
    } else if b.max.x <= a.min.x {
        (a.min.x, b.max.x, (a.min.x + b.max.x) / 2.0)
    } else {
        (a.max.x, b.max.x, a.max.x.max(b.max.x) + gap)
    };
    vec![Pos2::new(sx, ay), Pos2::new(mx, ay), Pos2::new(mx, by), Pos2::new(ex, by)]
}

pub struct NapkinApp {
    sheet: Sheet,
    undo: Vec<Sheet>,
    redo: Vec<Sheet>,
    /// Column widths at 100% zoom.
    col_w: Vec<f32>,
    zoom: f32,
    /// The active cell, and the other corner of the selection.
    act: Pos,
    head: Pos,
    edit: Option<Edit>,
    drag: Option<Drag>,
    /// Scroll offset and visible size of the grid, from the last frame.
    scroll: Vec2,
    view: Vec2,
    pending_scroll: Option<Vec2>,
    flash: Option<(String, f64)>,
    clipboard: Option<arboard::Clipboard>,
    mod_key: &'static str,

    /// The file this napkin lives in; None until it is first saved.
    path: Option<PathBuf>,
    /// Bumped on every change; compared with the last write.
    revision: u64,
    saved_revision: u64,
    seen_revision: u64,
    last_change: f64,
    autosave: bool,
    save_error: Option<String>,
    /// Connect mode: the cell a new line starts from.
    connect_from: Option<Pos>,
    /// The last cell pressed and when, to spot a double-click on one cell.
    last_press: Option<(Pos, f64)>,
    /// A double-click opens the editor when the button comes back up.
    edit_on_release: Option<Pos>,
    pending: Option<Pending>,
    allow_close: bool,
    title: String,
}

impl NapkinApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open_path: Option<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        install_fonts(ctx);
        for (theme, dark) in [(Theme::Light, false), (Theme::Dark, true)] {
            ctx.set_visuals_of(theme, visuals(dark));
        }
        ctx.style_mut(|s| {
            s.spacing.button_padding = Vec2::new(10.0, 5.0);
            s.spacing.item_spacing = Vec2::new(6.0, 6.0);
            s.spacing.interact_size.y = 28.0;
            for (style, id) in s.text_styles.iter_mut() {
                if matches!(style, egui::TextStyle::Body | egui::TextStyle::Button) {
                    id.size = 13.5;
                }
            }
        });
        // Ctrl/⌘ +/−/0 zoom the grid, not the whole window.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let mut app = NapkinApp {
            sheet: Sheet::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            col_w: vec![COL_W; COLS],
            zoom: 1.0,
            act: (0, 0),
            head: (0, 0),
            edit: None,
            drag: None,
            scroll: Vec2::ZERO,
            view: Vec2::new(800.0, 600.0),
            pending_scroll: None,
            flash: None,
            clipboard: None,
            mod_key: if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" },
            path: None,
            revision: 0,
            saved_revision: 0,
            seen_revision: 0,
            last_change: 0.0,
            autosave: Settings::load().autosave,
            save_error: None,
            connect_from: None,
            last_press: None,
            edit_on_release: None,
            pending: None,
            allow_close: false,
            title: String::new(),
        };

        // Reopen where you left off: a file named on the command line, else
        // the unsaved napkin from last time, else the last file.
        let session = Session::load();
        if let Some(path) = open_path {
            app.open_path(ctx, path);
        } else if let Some(untitled) = session.untitled {
            app.load_doc(Doc::from_file(untitled, COL_W), None);
        } else if let Some(path) = session.path.filter(|p| p.exists()) {
            app.open_path(ctx, path);
        }
        app
    }

    // ---------- Geometry (in zoomed points, content coordinates) ----------

    fn row_h(&self) -> f32 {
        (ROW_H * self.zoom).round()
    }
    fn head_h(&self) -> f32 {
        (HEAD_H * self.zoom).round()
    }
    fn row_head_w(&self) -> f32 {
        (ROW_HEAD_W * self.zoom).round()
    }
    /// Left edge of each column plus the right edge of the last one.
    fn col_xs(&self) -> Vec<f32> {
        let mut xs = Vec::with_capacity(COLS + 1);
        let mut x = self.row_head_w();
        xs.push(x);
        for w in &self.col_w {
            x += (w * self.zoom).round();
            xs.push(x);
        }
        xs
    }
    fn content_size(&self) -> Vec2 {
        Vec2::new(*self.col_xs().last().unwrap(), self.head_h() + ROWS as f32 * self.row_h())
    }
    fn cell_rect(&self, xs: &[f32], (r, c): Pos) -> egui::Rect {
        let y = self.head_h() + r as f32 * self.row_h();
        egui::Rect::from_min_max(Pos2::new(xs[c], y), Pos2::new(xs[c + 1], y + self.row_h()))
    }
    fn range_rect(&self, xs: &[f32], r: &Rect) -> egui::Rect {
        self.cell_rect(xs, (r.r1, r.c1)).union(self.cell_rect(xs, (r.r2, r.c2)))
    }

    /// Where a line attaches to a cell: the whole table row when the cell is
    /// in a table, so lines meet the table's border instead of crossing it.
    fn link_anchor(&self, xs: &[f32], p: Pos) -> egui::Rect {
        match self.sheet.table_at(p) {
            Some(t) => self.range_rect(xs, &Rect { r1: p.0, c1: t.rect.c1, r2: p.0, c2: t.rect.c2 }),
            None => self.cell_rect(xs, p),
        }
    }

    fn selection(&self) -> Rect {
        Rect::from_corners(self.act, self.head)
    }

    // ---------- State changes ----------

    fn checkpoint(&mut self) {
        self.revision += 1;
        self.undo.push(self.sheet.clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.revision += 1;
            self.redo.push(std::mem::replace(&mut self.sheet, prev));
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.revision += 1;
            self.undo.push(std::mem::replace(&mut self.sheet, next));
        }
    }

    fn flash(&mut self, ctx: &egui::Context, msg: impl Into<String>) {
        self.flash = Some((msg.into(), ctx.input(|i| i.time) + 4.0));
    }

    fn select(&mut self, act: Pos, head: Pos) {
        self.act = act;
        self.head = head;
    }

    fn move_by(&mut self, dr: isize, dc: isize, extend: bool) {
        let base = if extend { self.head } else { self.act };
        let r = (base.0 as isize + dr).clamp(0, ROWS as isize - 1) as usize;
        let c = (base.1 as isize + dc).clamp(0, COLS as isize - 1) as usize;
        if extend {
            self.head = (r, c);
        } else {
            self.select((r, c), (r, c));
        }
        self.ensure_visible((r, c));
    }

    /// Scrolls so the cell is clear of the sticky headers and the edges.
    fn ensure_visible(&mut self, p: Pos) {
        let xs = self.col_xs();
        let cell = self.cell_rect(&xs, p);
        let mut off = self.pending_scroll.unwrap_or(self.scroll);
        let (top, left) = (off.y + self.head_h(), off.x + self.row_head_w());
        if cell.min.y < top {
            off.y = cell.min.y - self.head_h();
        } else if cell.max.y > off.y + self.view.y {
            off.y = cell.max.y - self.view.y;
        }
        if cell.min.x < left {
            off.x = cell.min.x - self.row_head_w();
        } else if cell.max.x > off.x + self.view.x {
            off.x = (cell.max.x - self.view.x).min(cell.min.x - self.row_head_w());
        }
        off = off.max(Vec2::ZERO);
        if off != self.scroll {
            self.pending_scroll = Some(off);
        }
    }

    fn set_zoom(&mut self, z: f32, anchor: Option<Vec2>) {
        let z = (z * 1000.0).round() / 1000.0;
        let z = z.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        if (z - self.zoom).abs() < 1e-4 {
            return;
        }
        let k = z / self.zoom;
        let a = anchor.unwrap_or(Vec2::ZERO);
        let base = self.pending_scroll.unwrap_or(self.scroll);
        self.zoom = z;
        self.pending_scroll = Some(((base + a) * k - a).max(Vec2::ZERO));
    }

    fn zoom_step(&mut self, up: bool) {
        let next = if up {
            ZOOMS.iter().copied().find(|v| *v > self.zoom + 0.001)
        } else {
            ZOOMS.iter().rev().copied().find(|v| *v < self.zoom - 0.001)
        };
        if let Some(z) = next {
            self.set_zoom(z, None);
        }
    }

    fn start_edit(&mut self, keep: bool, initial: &str) {
        let text = if keep { self.sheet.get(self.act).to_string() } else { initial.to_string() };
        self.head = self.act;
        self.edit = Some(Edit { pos: self.act, text, fresh: true, focus_wait: 0, had_focus: false });
        self.ensure_visible(self.act);
    }

    fn commit_edit(&mut self) {
        if let Some(e) = self.edit.take() {
            if self.sheet.get(e.pos) != e.text {
                self.checkpoint();
                self.sheet.set(e.pos, &e.text);
            }
        }
    }

    fn toggle_bold(&mut self) {
        self.commit_edit();
        let r = self.selection();
        let on = !self.sheet.all_bold(&r);
        self.checkpoint();
        self.sheet.set_bold(&r, on);
    }

    fn clear_selection(&mut self) {
        let r = self.selection();
        if self.sheet.has_text(&r) {
            self.checkpoint();
            self.sheet.clear_text(&r);
        }
    }

    fn make_table(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let mut r = self.selection();
        if r.is_single() {
            r = self.sheet.current_region(self.act);
            if r.is_single() && self.sheet.get(self.act).is_empty() {
                self.flash(ctx, "Select the cells for the table first, or type the column names and try again.");
                return;
            }
        }
        self.checkpoint();
        self.sheet.make_table(r);
        self.select((r.r1, r.c1), (r.r2, r.c2));
    }

    fn remove_table(&mut self) {
        self.commit_edit();
        if self.sheet.table_at(self.act).is_some() {
            self.checkpoint();
            self.sheet.remove_table_at(self.act);
        }
    }

    fn set_table_color(&mut self, color: usize) {
        if let Some(i) = self.sheet.table_index_at(self.act) {
            if self.sheet.tables[i].color != color {
                self.checkpoint();
                self.sheet.tables[i].color = color;
            }
        }
    }

    fn connect(&mut self) {
        self.commit_edit();
        self.connect_from = match self.connect_from {
            Some(_) => None,
            None => Some(self.act),
        };
    }

    fn remove_links(&mut self) {
        self.commit_edit();
        let r = self.selection();
        if self.sheet.has_links_in(&r) {
            self.checkpoint();
            self.sheet.remove_links_in(&r);
        }
    }

    // ---------- Files ----------

    fn current_doc(&self) -> Doc {
        Doc { sheet: self.sheet.clone(), col_widths: self.col_w.clone(), zoom: self.zoom }
    }

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string())
    }

    /// True when the napkin has changes that are not in its file.
    fn unsaved(&self) -> bool {
        match self.path {
            Some(_) => self.revision != self.saved_revision || self.save_error.is_some(),
            None => !self.sheet.is_empty(),
        }
    }

    fn load_doc(&mut self, d: Doc, path: Option<PathBuf>) {
        self.sheet = d.sheet;
        self.col_w = d.col_widths;
        self.zoom = d.zoom;
        self.undo.clear();
        self.redo.clear();
        self.edit = None;
        self.connect_from = None;
        self.select((0, 0), (0, 0));
        self.pending_scroll = Some(Vec2::ZERO);
        self.path = path;
        self.save_error = None;
        self.revision += 1;
        self.saved_revision = self.revision;
        self.seen_revision = self.revision;
    }

    /// Remembers what to reopen next time.
    fn write_session(&self) {
        let untitled = (self.path.is_none() && self.autosave && !self.sheet.is_empty())
            .then(|| self.current_doc().to_file());
        Session { path: self.path.clone(), untitled }.save();
    }

    fn open_path(&mut self, ctx: &egui::Context, path: PathBuf) {
        match doc::load(&path, COL_W) {
            Ok(d) => {
                self.load_doc(d, Some(path));
                self.write_session();
            }
            Err(e) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.flash(ctx, format!("Couldn't open {name}: {e}."));
            }
        }
    }

    fn write_to(&mut self, ctx: &egui::Context, path: &std::path::Path) -> bool {
        match doc::save(&self.current_doc(), path) {
            Ok(()) => {
                self.saved_revision = self.revision;
                self.save_error = None;
                true
            }
            Err(e) => {
                let msg = format!("Couldn't save to {}: {e}", path.display());
                self.flash(ctx, msg.clone());
                self.save_error = Some(msg);
                false
            }
        }
    }

    fn save(&mut self, ctx: &egui::Context) -> bool {
        self.commit_edit();
        match self.path.clone() {
            Some(path) => {
                let ok = self.write_to(ctx, &path);
                if ok {
                    self.flash(ctx, "Saved");
                }
                ok
            }
            None => self.save_as(ctx),
        }
    }

    fn save_as(&mut self, ctx: &egui::Context) -> bool {
        self.commit_edit();
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save napkin")
            .set_file_name(format!("{}.{}", self.file_name(), doc::EXTENSION))
            .add_filter("Napkin", &[doc::EXTENSION]);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()).map(PathBuf::from).or_else(dirs::document_dir) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else { return false };
        let path = with_extension(path, doc::EXTENSION);
        if self.write_to(ctx, &path) {
            self.path = Some(path.clone());
            self.write_session();
            self.flash(ctx, format!("Saved to {}", path.display()));
            true
        } else {
            false
        }
    }

    /// Writes the napkin where autosave keeps it: its file, or for an
    /// unsaved napkin, the session that reopens it next time.
    fn flush(&mut self, ctx: &egui::Context) {
        if !self.autosave {
            return;
        }
        if let Some(path) = self.path.clone() {
            if self.revision != self.saved_revision {
                self.write_to(ctx, &path);
            }
        } else {
            self.write_session();
            self.saved_revision = self.revision;
        }
    }

    fn autosave_tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if self.revision != self.seen_revision {
            self.seen_revision = self.revision;
            self.last_change = now;
        }
        if !self.autosave || self.revision == self.saved_revision {
            return;
        }
        let wait = AUTOSAVE_DELAY - (now - self.last_change);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        } else {
            self.flush(ctx);
        }
    }

    fn set_autosave(&mut self, ctx: &egui::Context, on: bool) {
        self.autosave = on;
        Settings { autosave: on }.save();
        if on {
            self.saved_revision = self.saved_revision.wrapping_sub(1);
            self.flush(ctx);
        } else {
            self.write_session();
        }
    }

    /// Whether `action` would lose work and so must ask first.
    fn needs_prompt(&self, action: &Pending) -> bool {
        match self.path {
            Some(_) => !self.autosave && self.unsaved(),
            // An unsaved napkin survives closing when autosave keeps it.
            None => !self.sheet.is_empty() && !(self.autosave && *action == Pending::Close),
        }
    }

    fn request(&mut self, ctx: &egui::Context, action: Pending) {
        self.commit_edit();
        self.flush(ctx);
        if self.needs_prompt(&action) {
            self.pending = Some(action);
        } else {
            self.perform(ctx, action, false);
        }
    }

    fn perform(&mut self, ctx: &egui::Context, action: Pending, discard: bool) {
        match action {
            Pending::New => {
                self.load_doc(Doc { sheet: Sheet::default(), col_widths: vec![COL_W; COLS], zoom: self.zoom }, None);
                self.write_session();
            }
            Pending::Open(path) => self.open_path(ctx, path),
            Pending::Close => {
                if discard && self.path.is_none() {
                    Session { path: None, untitled: None }.save();
                } else {
                    self.write_session();
                }
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let mut dialog = rfd::FileDialog::new().set_title("Open napkin").add_filter("Napkin", &[doc::EXTENSION]);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()).map(PathBuf::from).or_else(dirs::document_dir) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.request(ctx, Pending::Open(path));
        }
    }

    fn unsaved_dialog(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(action) = self.pending.clone() else { return };
        let mut choice = None;
        let modal = Modal::new(Id::new("unsaved-changes")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            let heading = match self.path {
                Some(_) => format!("Save changes to {}?", self.file_name()),
                None => "Save this napkin?".to_string(),
            };
            ui.label(RichText::new(heading).family(bold_family()).size(16.0).color(pal.fg));
            ui.label(RichText::new("If you don't save, your changes will be lost.").color(pal.muted));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let save = Button::new(RichText::new("Save").color(pal.on_accent).family(bold_family())).fill(pal.accent);
                if ui.add(save).clicked() {
                    choice = Some(1);
                }
                if ui.button("Don't save").clicked() {
                    choice = Some(2);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(0);
                }
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some(0);
        }
        match choice {
            Some(1) => {
                self.pending = None;
                if self.save(ctx) {
                    self.perform(ctx, action, false);
                }
            }
            Some(2) => {
                self.pending = None;
                self.perform(ctx, action, true);
            }
            Some(_) => self.pending = None,
            None => {}
        }
    }

    fn copy(&mut self, ctx: &egui::Context, cut: bool) {
        let r = self.selection();
        let tsv = self.sheet.to_tsv(&r);
        let html = self.sheet.to_html(&r);
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let rich = self.clipboard.as_mut().is_some_and(|c| c.set_html(html.as_str(), Some(tsv.as_str())).is_ok());
        if !rich {
            ctx.copy_text(tsv);
        }
        if cut {
            self.clear_selection();
        }
    }

    fn paste(&mut self, text: &str) {
        let at = (self.selection().r1, self.selection().c1);
        let before = self.sheet.clone();
        if let Some(r) = self.sheet.paste_tsv(at, text) {
            self.undo.push(before);
            self.redo.clear();
            self.revision += 1;
            self.select((r.r1, r.c1), (r.r2, r.c2));
        }
    }

    fn export(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        if self.sheet.cells.is_empty() && self.sheet.tables.is_empty() {
            self.flash(ctx, "The sheet is empty. Type something first.");
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title("Export to Excel")
            .set_file_name(match self.path { Some(_) => format!("{}.xlsx", self.file_name()), None => format!("napkin-{}.xlsx", today()) })
            .add_filter("Excel Workbook", &["xlsx"]);
        if let Some(dir) = dirs::document_dir() {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut path) = dialog.save_file() else { return };
        if path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() != Some("xlsx") {
            let mut s = path.into_os_string();
            s.push(".xlsx");
            path = PathBuf::from(s);
        }
        match write_xlsx(&self.sheet, &self.col_w, &path) {
            Ok(()) => self.flash(ctx, format!("Exported to {}", path.display())),
            Err(e) => self.flash(ctx, format!("Export failed: {e}")),
        }
    }

    // ---------- Keyboard ----------

    /// Keys while the grid has focus (not editing). Returns true if handled.
    fn on_key(&mut self, ctx: &egui::Context, key: Key, m: Modifiers) -> bool {
        if m.command {
            match key {
                Key::B => self.toggle_bold(),
                Key::Z if m.shift => self.redo(),
                Key::Z => self.undo(),
                Key::Y => self.redo(),
                Key::A => self.select((0, 0), (ROWS - 1, COLS - 1)),
                Key::Equals | Key::Plus => self.zoom_step(true),
                Key::Minus => self.zoom_step(false),
                Key::Num0 => self.set_zoom(1.0, None),
                Key::E => self.export(ctx),
                Key::N => self.request(ctx, Pending::New),
                Key::O => self.open_dialog(ctx),
                Key::S if m.shift => {
                    self.save_as(ctx);
                }
                Key::S => {
                    self.save(ctx);
                }
                Key::L => self.connect(),
                _ => return false,
            }
            return true;
        }
        let page = ((self.view.y - self.head_h()) / self.row_h()).floor().max(1.0) as isize;
        match key {
            Key::ArrowUp => self.move_by(-1, 0, m.shift),
            Key::ArrowDown => self.move_by(1, 0, m.shift),
            Key::ArrowLeft => self.move_by(0, -1, m.shift),
            Key::ArrowRight => self.move_by(0, 1, m.shift),
            Key::PageUp => self.move_by(-page, 0, m.shift),
            Key::PageDown => self.move_by(page, 0, m.shift),
            Key::Tab => self.move_by(0, if m.shift { -1 } else { 1 }, false),
            Key::Enter => self.move_by(if m.shift { -1 } else { 1 }, 0, false),
            Key::F2 => self.start_edit(true, ""),
            Key::Delete | Key::Backspace => self.clear_selection(),
            Key::Escape => {
                self.connect_from = None;
                self.head = self.act;
            }
            _ => return false,
        }
        true
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        if self.edit.is_some() {
            // Bold still works mid-edit: keep the typed text, then toggle.
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::B)) {
                self.toggle_bold();
            }
            return;
        }
        // Keys belong to the grid unless another widget has keyboard focus.
        let focused = ctx.memory(|m| m.focused());
        if focused.is_some() && focused != Some(Id::new("napkin-grid")) {
            return;
        }
        let events = ctx.input_mut(|i| std::mem::take(&mut i.events));
        let mut keep = Vec::with_capacity(events.len());
        for ev in events {
            match &ev {
                Event::Text(t) => {
                    if let Some(e) = &mut self.edit {
                        e.text.push_str(t);
                    } else {
                        self.start_edit(false, t);
                    }
                }
                Event::Copy if self.edit.is_none() => self.copy(ctx, false),
                Event::Cut if self.edit.is_none() => self.copy(ctx, true),
                Event::Paste(t) if self.edit.is_none() => self.paste(t),
                Event::Key { key, pressed: true, modifiers, .. } if self.edit.is_none() => {
                    if !self.on_key(ctx, *key, *modifiers) {
                        keep.push(ev);
                    }
                }
                _ => keep.push(ev),
            }
        }
        ctx.input_mut(|i| i.events = keep);
    }

    // ---------- Grid ----------

    fn hit(&self, pos: Pos2, origin: Pos2, clip: egui::Rect, xs: &[f32]) -> Hit {
        let local = pos - clip.min;
        let content = pos - origin;
        let in_head = local.y < self.head_h();
        let in_row_head = local.x < self.row_head_w();
        let col = (0..COLS).find(|&c| content.x < xs[c + 1]).unwrap_or(COLS - 1);
        let row = (((content.y - self.head_h()) / self.row_h()).floor().max(0.0) as usize).min(ROWS - 1);
        match (in_head, in_row_head) {
            (true, true) => Hit::Corner,
            (true, false) => {
                let grab = 4.0;
                if (content.x - xs[col + 1]).abs() <= grab {
                    Hit::ColEdge(col)
                } else if col > 0 && (content.x - xs[col]).abs() <= grab {
                    Hit::ColEdge(col - 1)
                } else {
                    Hit::ColHead(col)
                }
            }
            (false, true) => Hit::RowHead(row),
            (false, false) => Hit::Cell((row, col)),
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let grid_id = Id::new("napkin-grid");
        let editor_id = Id::new("napkin-editor");
        let size = self.content_size();

        let mut area = ScrollArea::both().id_salt("grid-scroll").auto_shrink(false).drag_to_scroll(false);
        if let Some(off) = self.pending_scroll.take() {
            let max = (size - self.view).max(Vec2::ZERO);
            area = area.scroll_offset(off.min(max));
        }

        let out = area.show_viewport(ui, |ui, viewport| {
            ui.set_min_size(size);
            let clip = ui.clip_rect();
            let origin = ui.max_rect().min;
            let xs = self.col_xs();
            let (row_h, head_h, row_head_w) = (self.row_h(), self.head_h(), self.row_head_w());
            let to_screen = |r: egui::Rect| r.translate(origin.to_vec2());

            // ----- Pointer -----
            let resp = ui.interact(clip, grid_id, Sense::click_and_drag());
            let (pointer, pressed, down, shift) = ui.input(|i| {
                // Take Shift from the click itself: the key can be released
                // again before the frame that handles the click.
                let shift_click = i.events.iter().any(|e| {
                    matches!(e, Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, modifiers, .. } if modifiers.shift)
                });
                (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), shift_click || i.modifiers.shift)
            });

            if let Some(pos) = pointer.filter(|_| resp.hovered() && self.drag.is_none()) {
                match self.hit(pos, origin, clip, &xs) {
                    Hit::ColEdge(_) => ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal),
                    Hit::Cell(_) if self.connect_from.is_some() => ui.ctx().set_cursor_icon(CursorIcon::Crosshair),
                    Hit::Cell(_) => ui.ctx().set_cursor_icon(CursorIcon::Cell),
                    _ => {}
                }
            }

            if pressed && resp.hovered() {
                if let Some(pos) = pointer {
                    self.commit_edit();
                    resp.request_focus();
                    let hit = self.hit(pos, origin, clip, &xs);
                    if let Some(from) = self.connect_from.take() {
                        self.last_press = None;
                        if let Hit::Cell(to) = hit {
                            if to != from && !self.sheet.links.iter().any(|&(a, b)| (a, b) == (from, to) || (a, b) == (to, from)) {
                                self.checkpoint();
                                self.sheet.add_link(from, to);
                                let msg = format!("Connected {} to {}", cell_name(from), cell_name(to));
                                self.flash(ui.ctx(), msg);
                            }
                            self.select(to, to);
                        }
                    } else {
                    match hit {
                        Hit::Cell(p) => {
                            let now = ui.input(|i| i.time);
                            let double = !shift
                                && self.last_press.is_some_and(|(q, t)| q == p && now - t < 0.4);
                            self.last_press = if double { None } else { Some((p, now)) };
                            if shift {
                                self.head = p;
                            } else {
                                self.select(p, p);
                            }
                            if double {
                                self.edit_on_release = Some(p);
                            } else {
                                self.drag = Some(Drag::Cells);
                            }
                        }
                        Hit::ColHead(c) => {
                            let from = if shift { self.act.1 } else { c };
                            self.select((0, from), (ROWS - 1, c));
                            self.drag = Some(Drag::Cols);
                        }
                        Hit::RowHead(r) => {
                            let from = if shift { self.act.0 } else { r };
                            self.select((from, 0), (r, COLS - 1));
                            self.drag = Some(Drag::Rows);
                        }
                        Hit::ColEdge(c) => {
                            self.drag = Some(Drag::Resize { col: c, start_x: pos.x, start_w: self.col_w[c] });
                        }
                        Hit::Corner => self.select((0, 0), (ROWS - 1, COLS - 1)),
                    }
                    }
                }
            }

            if down {
                if let (Some(drag), Some(pos)) = (&self.drag, pointer) {
                    match drag {
                        Drag::Resize { col, start_x, start_w } => {
                            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                            let w = (start_w + (pos.x - start_x) / self.zoom).round().max(MIN_COL_W);
                            if w != self.col_w[*col] {
                                self.col_w[*col] = w;
                                self.revision += 1;
                            }
                        }
                        drag => {
                            // Scroll when dragging past an edge.
                            let mut nudge = Vec2::ZERO;
                            let inner = egui::Rect::from_min_max(clip.min + Vec2::new(row_head_w, head_h), clip.max);
                            if pos.y > inner.max.y - 8.0 {
                                nudge.y = 14.0;
                            } else if pos.y < inner.min.y {
                                nudge.y = -14.0;
                            }
                            if pos.x > inner.max.x - 8.0 {
                                nudge.x = 14.0;
                            } else if pos.x < inner.min.x {
                                nudge.x = -14.0;
                            }
                            if nudge != Vec2::ZERO {
                                self.pending_scroll = Some((viewport.min.to_vec2() + nudge).max(Vec2::ZERO));
                                ui.ctx().request_repaint();
                            }
                            let p = inner.clamp(pos);
                            if let Hit::Cell((r, c)) = self.hit(p, origin, clip, &xs) {
                                match drag {
                                    Drag::Cells => self.head = (r, c),
                                    Drag::Cols => self.head = (ROWS - 1, c),
                                    Drag::Rows => self.head = (r, COLS - 1),
                                    Drag::Resize { .. } => {}
                                }
                            }
                        }
                    }
                }
            } else {
                self.drag = None;
            }

            if !down {
                if let Some(p) = self.edit_on_release.take() {
                    self.select(p, p);
                    self.start_edit(true, "");
                }
            }

            // Ctrl/⌘ + scroll, or pinch, zooms around the pointer.
            let zoom_delta = ui.input(|i| i.zoom_delta());
            if zoom_delta != 1.0 && resp.hovered() {
                let anchor = pointer.map(|p| p - clip.min);
                self.set_zoom(self.zoom * zoom_delta, anchor);
            }

            if resp.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        grid_id,
                        EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true },
                    )
                });
            } else if self.edit.is_none() && ui.memory(|m| m.focused().is_none()) {
                resp.request_focus();
            }

            // ----- Paint -----
            let cells_clip = egui::Rect::from_min_max(clip.min + Vec2::new(row_head_w, head_h), clip.max);
            let painter = ui.painter().with_clip_rect(cells_clip);
            painter.rect_filled(cells_clip, CornerRadius::ZERO, pal.cell);

            let r0 = ((viewport.min.y) / row_h).floor().max(0.0) as usize;
            let r1 = (((viewport.max.y - head_h) / row_h).ceil().max(0.0) as usize).min(ROWS - 1);
            let visible_cols: Vec<usize> =
                (0..COLS).filter(|&c| xs[c + 1] > viewport.min.x + row_head_w && xs[c] < viewport.max.x).collect();
            let (c0, c1) = (*visible_cols.first().unwrap_or(&0), *visible_cols.last().unwrap_or(&0));
            let font = FontId::new(FONT * self.zoom, FontFamily::Proportional);
            let bold_font = FontId::new(FONT * self.zoom, bold_family());

            // Table fills.
            for t in &self.sheet.tables {
                let color = table_color(t.color);
                for r in t.rect.r1.max(r0)..=t.rect.r2.min(r1) {
                    let fill = if r == t.rect.r1 {
                        color
                    } else if (r - t.rect.r1) % 2 == 0 {
                        mix(color, pal.cell, 0.13)
                    } else {
                        mix(color, pal.cell, 0.05)
                    };
                    let row = self.range_rect(&xs, &Rect { r1: r, c1: t.rect.c1, r2: r, c2: t.rect.c2 });
                    painter.rect_filled(to_screen(row), CornerRadius::ZERO, fill);
                }
            }

            // Grid lines.
            let grid_stroke = Stroke::new(1.0_f32, pal.grid);
            let x_span = (origin.x + xs[c0]).max(cells_clip.min.x)..=(origin.x + xs[c1 + 1]).min(cells_clip.max.x);
            for r in r0..=r1 + 1 {
                let y = origin.y + head_h + r as f32 * row_h - 0.5;
                painter.hline(x_span.clone(), y, grid_stroke);
            }
            let y_span = cells_clip.min.y..=cells_clip.max.y;
            for c in c0..=c1 + 1 {
                painter.vline(origin.x + xs[c] - 0.5, y_span.clone(), grid_stroke);
            }

            // Table lines and outline.
            for t in &self.sheet.tables {
                let color = table_color(t.color);
                let outline = to_screen(self.range_rect(&xs, &t.rect));
                let inner_line = Stroke::new(1.0_f32, mix(color, pal.cell, 0.28));
                for r in t.rect.r1 + 1..=t.rect.r2 {
                    let y = outline.min.y + (r - t.rect.r1) as f32 * row_h - 0.5;
                    painter.hline(outline.min.x..=outline.max.x, y, inner_line);
                }
                let head_line = Stroke::new(1.0_f32, mix(color, Color32::WHITE, 0.7));
                for c in t.rect.c1 + 1..=t.rect.c2 {
                    let x = origin.x + xs[c] - 0.5;
                    painter.vline(x, outline.min.y + row_h..=outline.max.y, inner_line);
                    painter.vline(x, outline.min.y..=outline.min.y + row_h, head_line);
                }
                painter.rect_stroke(outline, CornerRadius::ZERO, Stroke::new(2.0_f32, color), StrokeKind::Inside);
            }

            // Text.
            for r in r0..=r1 {
                for &c in &visible_cols {
                    let p = (r, c);
                    let text = self.sheet.get(p);
                    if text.is_empty() || self.edit.as_ref().is_some_and(|e| e.pos == p) {
                        continue;
                    }
                    let header = self.sheet.is_header(p);
                    let f = if header || self.sheet.is_bold(p) { bold_font.clone() } else { font.clone() };
                    let color = if header { Color32::WHITE } else { pal.fg };
                    let rect = to_screen(self.cell_rect(&xs, p));
                    let galley = painter.layout_no_wrap(text.to_string(), f, color);
                    let pos = Pos2::new(rect.min.x + PAD * self.zoom, rect.center().y - galley.size().y / 2.0);
                    painter.with_clip_rect(rect.shrink2(Vec2::new(1.0, 0.0)).intersect(cells_clip)).galley(
                        pos,
                        galley,
                        color,
                    );
                }
            }

            // Lines between cells.
            let link_w = 1.6 * self.zoom.max(0.75);
            let link_stroke = Stroke::new(link_w, pal.link);
            for &(a, b) in &self.sheet.links {
                let ra = to_screen(self.link_anchor(&xs, a));
                let rb = to_screen(self.link_anchor(&xs, b));
                let pts = link_path(ra, rb, 16.0 * self.zoom);
                let (first, last) = (pts[0], pts[3]);
                painter.add(Shape::line(pts, link_stroke));
                painter.circle_filled(first, 3.2 * self.zoom, pal.link);
                painter.circle_filled(last, 3.2 * self.zoom, pal.link);
            }
            if let (Some(from), Some(pos)) = (self.connect_from, pointer) {
                let ra = to_screen(self.cell_rect(&xs, from));
                painter.rect_stroke(ra, CornerRadius::ZERO, Stroke::new(2.0_f32, pal.link), StrokeKind::Inside);
                if cells_clip.contains(pos) {
                    painter.add(Shape::dashed_line(&[ra.center(), pos], Stroke::new(link_w, pal.link), 6.0, 4.0));
                }
                ui.ctx().request_repaint();
            }

            // Selection.
            let sel = self.selection();
            if !sel.is_single() {
                let rect = to_screen(self.range_rect(&xs, &sel));
                painter.rect_filled(rect, CornerRadius::ZERO, pal.accent_soft());
                painter.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0_f32, pal.accent), StrokeKind::Inside);
            }
            if self.edit.is_none() {
                let rect = to_screen(self.cell_rect(&xs, self.act));
                painter.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(2.0_f32, pal.accent), StrokeKind::Inside);
            }

            // ----- Sticky headers -----
            let hp = ui.painter().with_clip_rect(clip);
            let head_font = FontId::new(HEAD_FONT * self.zoom, FontFamily::Monospace);
            let line = Stroke::new(1.0_f32, pal.line);
            let on_fill = mix(pal.accent, pal.head, 0.16);

            let col_band = egui::Rect::from_min_max(
                Pos2::new(clip.min.x + row_head_w, clip.min.y),
                Pos2::new(clip.max.x, clip.min.y + head_h),
            );
            let cp = hp.with_clip_rect(col_band);
            cp.rect_filled(col_band, CornerRadius::ZERO, pal.head);
            for &c in &visible_cols {
                let x0 = origin.x + xs[c];
                let x1 = origin.x + xs[c + 1];
                let cell = egui::Rect::from_min_max(Pos2::new(x0, col_band.min.y), Pos2::new(x1, col_band.max.y));
                let on = c >= sel.c1 && c <= sel.c2;
                if on {
                    cp.rect_filled(cell, CornerRadius::ZERO, on_fill);
                }
                cp.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    col_name(c),
                    head_font.clone(),
                    if on { pal.accent } else { pal.head_fg },
                );
                cp.vline(x1 - 0.5, col_band.y_range(), grid_stroke);
            }
            cp.hline(col_band.x_range(), col_band.max.y - 0.5, line);

            let row_band = egui::Rect::from_min_max(
                Pos2::new(clip.min.x, clip.min.y + head_h),
                Pos2::new(clip.min.x + row_head_w, clip.max.y),
            );
            let rp = hp.with_clip_rect(row_band);
            rp.rect_filled(row_band, CornerRadius::ZERO, pal.head);
            for r in r0..=r1 {
                let y0 = origin.y + head_h + r as f32 * row_h;
                let cell = egui::Rect::from_min_max(Pos2::new(row_band.min.x, y0), Pos2::new(row_band.max.x, y0 + row_h));
                let on = r >= sel.r1 && r <= sel.r2;
                if on {
                    rp.rect_filled(cell, CornerRadius::ZERO, on_fill);
                }
                rp.text(
                    Pos2::new(cell.max.x - 8.0 * self.zoom, cell.center().y),
                    Align2::RIGHT_CENTER,
                    (r + 1).to_string(),
                    head_font.clone(),
                    if on { pal.accent } else { pal.head_fg },
                );
                rp.hline(row_band.x_range(), cell.max.y - 0.5, grid_stroke);
            }
            rp.vline(row_band.max.x - 0.5, row_band.y_range(), line);

            let corner = egui::Rect::from_min_size(clip.min, Vec2::new(row_head_w, head_h));
            hp.rect_filled(corner, CornerRadius::ZERO, pal.head);
            hp.hline(corner.x_range(), corner.max.y - 0.5, line);
            hp.vline(corner.max.x - 0.5, corner.y_range(), line);

            // ----- Cell editor -----
            let edit_pos = self.edit.as_ref().map(|e| e.pos);
            if let Some(p) = edit_pos {
                let header = self.sheet.is_header(p);
                let f = if header || self.sheet.is_bold(p) { bold_font.clone() } else { font.clone() };
                let cell = to_screen(self.cell_rect(&xs, p));
                let zoom = self.zoom;
                let edit = self.edit.as_mut().unwrap();
                let text_w = ui.fonts(|fonts| fonts.layout_no_wrap(edit.text.clone(), f.clone(), pal.fg).size().x);
                let rect = egui::Rect::from_min_size(
                    cell.min,
                    Vec2::new(cell.width().max(text_w + 2.0 * PAD * zoom + 8.0), cell.height()),
                );
                let ep = ui.painter().with_clip_rect(cells_clip);
                ep.rect_filled(rect.expand(1.0), CornerRadius::ZERO, pal.cell);
                ep.rect_stroke(rect.expand(1.0), CornerRadius::ZERO, Stroke::new(2.0_f32, pal.accent), StrokeKind::Inside);

                // Keep asking for focus until it sticks: egui drops focus at the
                // end of a frame in which a click finishes (e.g. a double-click).
                if !edit.had_focus && !ui.memory(|m| m.has_focus(editor_id)) {
                    ui.memory_mut(|m| m.request_focus(editor_id));
                    edit.focus_wait += 1;
                    ui.ctx().request_repaint();
                }
                if edit.fresh {
                    edit.fresh = false;
                    let mut state = TextEdit::load_state(ui.ctx(), editor_id).unwrap_or_default();
                    let end = CCursor::new(edit.text.chars().count());
                    state.cursor.set_char_range(Some(CCursorRange::one(end)));
                    state.store(ui.ctx(), editor_id);
                }
                let pad = (PAD * zoom - 1.0).round() as i8;
                let te = TextEdit::singleline(&mut edit.text)
                    .id(editor_id)
                    .font(f)
                    .text_color(pal.fg)
                    .frame(false)
                    .margin(Margin::symmetric(pad, 0))
                    .vertical_align(Align::Center)
                    .lock_focus(true)
                    .desired_width(rect.width());
                let er = ui.put(rect, te);
                let (had_focus, gave_up) = {
                    let edit = self.edit.as_mut().unwrap();
                    if er.has_focus() {
                        edit.had_focus = true;
                    }
                    (edit.had_focus, !edit.had_focus && edit.focus_wait > 10)
                };

                let (enter, tab, esc, shift) = ui.input(|i| {
                    (i.key_pressed(Key::Enter), i.key_pressed(Key::Tab), i.key_pressed(Key::Escape), i.modifiers.shift)
                });
                if esc {
                    self.edit = None;
                    resp.request_focus();
                } else if enter || tab {
                    self.commit_edit();
                    resp.request_focus();
                    if enter {
                        self.move_by(if shift { -1 } else { 1 }, 0, false);
                    } else {
                        self.move_by(0, if shift { -1 } else { 1 }, false);
                    }
                } else if (had_focus && er.lost_focus()) || gave_up {
                    self.commit_edit();
                }
            }
        });

        self.scroll = out.state.offset;
        self.view = out.inner_rect.size();
    }

    // ---------- Panels ----------

    fn toolbar(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let mut acted = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            let (icon, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            let p = ui.painter();
            let st = Stroke::new(1.6_f32, pal.accent);
            p.rect_stroke(icon.shrink(1.0), CornerRadius::same(3), st, StrokeKind::Inside);
            p.hline(icon.x_range(), icon.min.y + 6.5, st);
            p.vline(icon.min.x + 6.5, icon.min.y + 6.5..=icon.max.y, st);
            ui.label(RichText::new(APP_NAME).family(bold_family()).size(15.0).color(pal.fg));
            ui.add_space(14.0);

            let m = self.mod_key;
            if ui.button("New").on_hover_text(format!("New napkin ({m} N)")).clicked() {
                self.request(ui.ctx(), Pending::New);
                acted = true;
            }
            if ui.button("Open…").on_hover_text(format!("Open a napkin ({m} O)")).clicked() {
                self.open_dialog(ui.ctx());
                acted = true;
            }
            if ui.button("Save").on_hover_text(format!("Save ({m} S). Save as: {m} Shift S")).clicked() {
                self.save(ui.ctx());
                acted = true;
            }
            separator(ui, pal);

            if ui.add(Button::new("−").min_size(Vec2::new(30.0, 28.0))).on_hover_text(format!("Zoom out ({m} −)")).clicked() {
                self.zoom_step(false);
                acted = true;
            }
            let pct = RichText::new(format!("{}%", (self.zoom * 100.0).round())).monospace();
            if ui.add(Button::new(pct).min_size(Vec2::new(58.0, 28.0))).on_hover_text(format!("Reset to 100% ({m} 0)")).clicked() {
                self.set_zoom(1.0, None);
                acted = true;
            }
            if ui.add(Button::new("+").min_size(Vec2::new(30.0, 28.0))).on_hover_text(format!("Zoom in ({m} +)")).clicked() {
                self.zoom_step(true);
                acted = true;
            }
            separator(ui, pal);

            let sel = self.selection();
            let all_bold = self.sheet.all_bold(&sel);
            let bold = Button::new(RichText::new("B").family(bold_family()).size(14.0)).selected(all_bold);
            if ui.add(bold.min_size(Vec2::new(30.0, 28.0))).on_hover_text(format!("Bold ({m} B)")).clicked() {
                self.toggle_bold();
                acted = true;
            }
            separator(ui, pal);

            if ui
                .button("Make table")
                .on_hover_text("Turn the selected cells into a table. The first row becomes the header. With one cell selected, the filled block around it is used.")
                .clicked()
            {
                self.make_table(ui.ctx());
                acted = true;
            }
            let in_table = self.sheet.table_index_at(self.act);
            if ui.add_enabled(in_table.is_some(), Button::new("Remove table")).clicked() {
                self.remove_table();
                acted = true;
            }
            if let Some(i) = in_table {
                let current = self.sheet.tables[i].color;
                for (ci, _) in TABLE_COLORS.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    let color = table_color(ci);
                    let p = ui.painter();
                    p.circle_filled(rect.center(), 10.0, color);
                    if ci == current {
                        p.circle_stroke(rect.center(), 7.0, Stroke::new(2.0_f32, pal.cell));
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.on_hover_text("Table colour").clicked() {
                        self.set_table_color(ci);
                        acted = true;
                    }
                }
            }
            separator(ui, pal);

            let connect = Button::new("Connect").selected(self.connect_from.is_some());
            if ui
                .add(connect)
                .on_hover_text(format!("Draw a line from the selected cell to the next cell you click ({m} L)"))
                .clicked()
            {
                self.connect();
                acted = true;
            }
            let has_links = self.sheet.has_links_in(&self.selection());
            if ui
                .add_enabled(has_links, Button::new("Remove links"))
                .on_hover_text("Remove the lines attached to the selected cells")
                .clicked()
            {
                self.remove_links();
                acted = true;
            }
            separator(ui, pal);

            if ui.add_enabled(!self.undo.is_empty(), Button::new("Undo")).on_hover_text(format!("Undo ({m} Z)")).clicked() {
                self.commit_edit();
                self.undo();
                acted = true;
            }
            if ui.add_enabled(!self.redo.is_empty(), Button::new("Redo")).on_hover_text(format!("Redo ({m} Shift Z)")).clicked() {
                self.commit_edit();
                self.redo();
                acted = true;
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let export = Button::new(RichText::new("Export .xlsx").color(pal.on_accent).family(bold_family()))
                    .fill(pal.accent)
                    .min_size(Vec2::new(0.0, 28.0));
                if ui.add(export).on_hover_text(format!("Export to an Excel file ({m} E)")).clicked() {
                    self.export(ui.ctx());
                    acted = true;
                }

            });
        });
        if acted && self.edit.is_none() {
            ui.memory_mut(|m| m.request_focus(Id::new("napkin-grid")));
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        ui.horizontal(|ui| {
            let sel = self.selection();
            let reference = if sel.is_single() {
                cell_name(self.act)
            } else {
                format!("{}:{}", cell_name((sel.r1, sel.c1)), cell_name((sel.r2, sel.c2)))
            };
            Frame::new()
                .fill(pal.cell)
                .stroke(Stroke::new(1.0_f32, pal.line))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 1))
                .show(ui, |ui| ui.label(RichText::new(reference).monospace().color(pal.fg)));

            let now = ui.input(|i| i.time);
            if let Some(from) = self.connect_from {
                ui.label(
                    RichText::new(format!("Click the cell to connect {} to. Esc cancels.", cell_name(from))).color(pal.accent),
                );
            } else {
            match &self.flash {
                Some((msg, until)) if now < *until => {
                    ui.label(RichText::new(msg).color(pal.accent));
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(until - now));
                }
                _ => {
                    self.flash = None;
                    if !sel.is_single() {
                        let (nr, nc) = (sel.rows(), sel.cols());
                        let txt = format!(
                            "{nr} {} × {nc} {}",
                            if nr == 1 { "row" } else { "rows" },
                            if nc == 1 { "column" } else { "columns" }
                        );
                        ui.label(RichText::new(txt).color(pal.muted));
                    }
                }
            }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let state = match (&self.path, self.autosave) {
                    (_, _) if self.save_error.is_some() => "Not saved: see the message on the left",
                    (Some(_), true) => "Saved automatically",
                    (Some(_), false) if self.unsaved() => "Unsaved changes",
                    (Some(_), false) => "Saved",
                    (None, true) if !self.sheet.is_empty() => "Not saved to a file yet · kept for next time",
                    (None, _) if !self.sheet.is_empty() => "Not saved",
                    (None, _) => "",
                };
                let name = format!("{}{}", self.file_name(), if self.path.is_some() { ".napkin" } else { "" });
                let label = if state.is_empty() { name } else { format!("{name} · {state}") };
                let m = self.mod_key;
                let mut autosave = self.autosave;
                if ui
                    .checkbox(&mut autosave, RichText::new("Autosave").size(12.0))
                    .on_hover_text("Save changes as you go. A napkin you haven't saved yet is kept and reopened next time.")
                    .changed()
                {
                    self.set_autosave(ui.ctx(), autosave);
                    ui.memory_mut(|m| m.request_focus(Id::new("napkin-grid")));
                }
                ui.add_space(8.0);
                ui.label(RichText::new(label).color(pal.fg).size(12.0))
                    .on_hover_text(self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("F2 edit · {m} B bold · {m} L connect · {m} + scroll zoom"))
                        .color(pal.muted)
                        .size(12.0),
                );
            });
        });
    }
}

fn separator(ui: &mut egui::Ui, pal: &Palette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, pal.line);
    ui.add_space(6.0);
}

impl eframe::App for NapkinApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = Palette::get(ctx.style().visuals.dark_mode);
        if self.pending.is_none() {
            self.handle_input(ctx);
        }
        self.autosave_tick(ctx);

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            self.commit_edit();
            self.flush(ctx);
            if self.needs_prompt(&Pending::Close) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.pending = Some(Pending::Close);
            } else {
                self.write_session();
            }
        }

        let title = format!(
            "{}{} — {APP_NAME}",
            self.file_name(),
            if self.path.is_some() && !self.autosave && self.unsaved() { " •" } else { "" }
        );
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        egui::TopBottomPanel::top("toolbar")
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 8 }))
            .show_separator_line(false)
            .show(ctx, |ui| self.toolbar(ui, &pal));

        egui::TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 6, bottom: 8 }))
            .show_separator_line(false)
            .show(ctx, |ui| self.status_bar(ui, &pal));

        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 0, bottom: 0 }))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(pal.cell)
                    .stroke(Stroke::new(1.0_f32, pal.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(1))
                    .show(ui, |ui| self.grid(ui, &pal));
            });

        self.unsaved_dialog(ctx, &pal);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Last chance to keep work, e.g. when quitting from the macOS menu.
        if self.autosave {
            if let Some(path) = &self.path {
                if self.revision != self.saved_revision {
                    let _ = doc::save(&self.current_doc(), path);
                }
            }
        }
        if !self.allow_close {
            self.write_session();
        }
    }
}

fn with_extension(path: PathBuf, ext: &str) -> PathBuf {
    if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        path
    } else {
        let mut s = path.into_os_string();
        s.push(".");
        s.push(ext);
        PathBuf::from(s)
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "plex", include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"));
    add(&mut fonts, "plex-bold", include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf"));
    add(&mut fonts, "plex-mono", include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"));

    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "plex".to_owned());
    let fallbacks: Vec<String> = proportional[1..].to_vec();
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "plex-mono".to_owned());
    let mut bold = vec!["plex-bold".to_owned()];
    bold.extend(fallbacks);
    fonts.families.insert(bold_family(), bold);
    ctx.set_fonts(fonts);
}

fn visuals(dark: bool) -> Visuals {
    let pal = Palette::get(dark);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = pal.bg;
    v.window_fill = pal.cell;
    v.extreme_bg_color = pal.cell;
    v.override_text_color = Some(pal.fg);
    v.selection.bg_fill = pal.accent;
    v.selection.stroke = Stroke::new(1.0_f32, pal.on_accent);
    v.hyperlink_color = pal.accent;
    let radius = CornerRadius::same(6);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = radius;
    }
    v.widgets.inactive.weak_bg_fill = pal.cell;
    v.widgets.inactive.bg_fill = pal.cell;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.line);
    v.widgets.hovered.weak_bg_fill = pal.cell;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    v.widgets.active.weak_bg_fill = mix(pal.accent, pal.cell, 0.12);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    v
}

/// Today's date as YYYY-MM-DD (UTC), for the default export file name.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}
