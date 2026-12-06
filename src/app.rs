//! The window: toolbar, grid and status bar.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, CursorIcon, Event,
    EventFilter, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Pos2,
    Modal, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, Theme, Vec2, ViewportCommand, Visuals,
};
use crate::editor::LineEdit;
use crate::lines::{crow_foot, link_end, link_lines, link_path, LinkEnd};

use crate::doc::{self, Doc, Session, Settings};
use crate::export::write_xlsx;
use crate::image::{self, CROW_FOOT, FONT, LINK_DOT, LINK_GAP, LINK_SPACING, LINK_WIDTH, PAD, ROW_H};
use crate::diagram;
use crate::mermaid::{to_mermaid, to_model, Model};
use crate::names::{split_header, COLUMN_TYPES};
use crate::sheet::{cell_name, col_name, Clip, Link, Pos, Rect, Sheet, COLS, ROWS, TABLE_COLORS};
use crate::sql;
use crate::update::{self, Method, Release, State as UpdateState};

// Sizes at 100% zoom, in points. The cell sizes shared with the image
// export (ROW_H, FONT, PAD) live in image.rs.
const HEAD_H: f32 = 24.0;
const ROW_HEAD_W: f32 = 46.0;
const COL_W: f32 = 120.0;
const MIN_COL_W: f32 = 36.0;
const HEAD_FONT: f32 = 11.5;
/// Zoom levels, roughly 12% apart like LibreOffice's. Every way of zooming
/// moves between these, so text is only ever drawn at a few sizes.
const ZOOMS: [f32; 17] = [0.5, 0.55, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.4, 1.6, 1.8, 2.0, 2.25, 2.5, 2.8, 3.0];
/// How far a pinch or Ctrl+scroll has to go to move one zoom level.
const ZOOM_STEP_FACTOR: f32 = 1.06;
const UNDO_LIMIT: usize = 300;
/// Seconds of quiet before autosave writes.
const AUTOSAVE_DELAY: f64 = 0.8;
pub const APP_NAME: &str = "DB Napkin";
/// The desktop ID: the window's app ID, and the name of the .desktop file,
/// icon and AppStream metadata, as software centres and the Snap Store expect.
pub const APP_ID: &str = "io.github.gmiddleton.db-napkin";
/// How many recently opened napkins the Recent menu lists.
const RECENT_FILES: usize = 8;

fn grid_id() -> Id {
    Id::unique("napkin-grid")
}

/// Gives the grid keyboard focus, claiming Tab, arrows and Escape for it at
/// once. Without the claim, a Tab arriving in the same frame (fast typing)
/// would move egui's focus to a toolbar button and typing would stop.
fn focus_grid(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        m.request_focus(grid_id());
        m.set_focus_lock_filter(
            grid_id(),
            EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true },
        );
    });
}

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
                bg: hex(0x161616),
                cell: hex(0x1d1d1d),
                grid: hex(0x2d2d2d),
                line: hex(0x3a3a3a),
                head: hex(0x232323),
                head_fg: hex(0x8f8f8f),
                fg: hex(0xe6e6e6),
                muted: hex(0x8f8f8f),
                accent: hex(0xd0d0d0),
                on_accent: hex(0x161616),
                link: hex(0xb4b4b4),
            }
        } else {
            Palette {
                bg: hex(0xf4f4f4),
                cell: hex(0xffffff),
                grid: hex(0xe6e6e6),
                line: hex(0xd4d4d4),
                head: hex(0xefefef),
                head_fg: hex(0x6b6b6b),
                fg: hex(0x1f1f1f),
                muted: hex(0x6b6b6b),
                accent: hex(0x3a3a3a),
                on_accent: hex(0xffffff),
                link: hex(0x4a4a4a),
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

/// Text on a table's light body rows, in either theme.
const TABLE_INK: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);

/// Body rows of a table are light in both themes, like a printed table,
/// so tables stand out from the grid; every other row has a faint band.
fn table_row_fill(color: Color32, banded: bool) -> Color32 {
    mix(color, Color32::WHITE, if banded { 0.14 } else { 0.05 })
}

fn table_color(i: usize) -> Color32 {
    let [r, g, b] = TABLE_COLORS[i % TABLE_COLORS.len()];
    Color32::from_rgb(r, g, b)
}

/// The cell being typed into.
struct Edit {
    pos: Pos,
    line: LineEdit,
}

enum Drag {
    Cells,
    Cols,
    Rows,
    Resize { col: usize, start_x: f32, start_w: f32 },
    /// Moving table `index`: grabbed at cell `start`, now `offset` rows and columns away.
    Table { index: usize, start: Pos, offset: (isize, isize) },
}

/// What is under the pointer in the grid.
enum Hit {
    Cell(Pos),
    ColHead(usize),
    RowHead(usize),
    ColEdge(usize),
    Corner,
}

/// Something to do to the table under the cursor, from the Table menu or
/// a right-click in the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TableAct {
    Make,
    /// Insert columns: false for left of the selection, true for right.
    InsertCols(bool),
    /// Insert rows: false for above the selection, true for below.
    InsertRows(bool),
    DeleteCols,
    DeleteRows,
    Key,
    /// Sets the data type written after the colon in the selected column
    /// headers, or clears it.
    Type(Option<&'static str>),
    Remove,
}

/// What the Table menu shows about the selection.
struct TableMenu {
    /// How many rows and columns of the table under the cursor are
    /// selected, or None outside a table.
    selected: Option<(usize, usize)>,
    /// Whether every selected column is a primary key.
    is_key: bool,
    /// How many columns (with a name) are selected.
    columns: usize,
    /// The data type all those columns share, if they do.
    ty: Option<String>,
}

/// The items of the Table menu.
fn table_menu(ui: &mut egui::Ui, st: &TableMenu, m: &str) -> Option<TableAct> {
    let mut act = None;
    ui.set_min_width(230.0);
    let (selected, is_key) = (st.selected, st.is_key);
    let (rows, cols) = selected.unwrap_or((1, 1));
    let count = |n: usize, word: &str| if n == 1 { word.to_string() } else { format!("{n} {word}s") };
    if ui.add(Button::new("Make table").shortcut_text(format!("{m} T"))).clicked() {
        act = Some(TableAct::Make);
    }
    ui.separator();
    ui.add_enabled_ui(selected.is_some(), |ui| {
        let mut item = |ui: &mut egui::Ui, label: String, a: TableAct| {
            if ui.button(label).clicked() {
                act = Some(a);
            }
        };
        item(ui, format!("Insert {} left", count(cols, "column")), TableAct::InsertCols(false));
        item(ui, format!("Insert {} right", count(cols, "column")), TableAct::InsertCols(true));
        item(ui, format!("Insert {} above", count(rows, "row")), TableAct::InsertRows(false));
        item(ui, format!("Insert {} below", count(rows, "row")), TableAct::InsertRows(true));
        ui.separator();
        item(ui, format!("Delete {}", count(cols, "column")), TableAct::DeleteCols);
        item(ui, format!("Delete {}", count(rows, "row")), TableAct::DeleteRows);
        ui.separator();
        if ui
            .add(Button::new("Primary key").selected(is_key).shortcut_text(format!("{m} K")))
            .on_hover_text("Mark the selected columns as the table's primary key. Their names are underlined.")
            .clicked()
        {
            act = Some(TableAct::Key);
        }
        ui.add_enabled_ui(st.columns > 0, |ui| {
            ui.menu_button("Data type", |ui| {
                for &ty in COLUMN_TYPES {
                    let on = st.ty.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(ty));
                    if ui.add(Button::new(ty).selected(on)).clicked() {
                        act = Some(TableAct::Type(Some(ty)));
                    }
                }
                ui.separator();
                if ui.add_enabled(st.ty.is_some(), Button::new("No type")).clicked() {
                    act = Some(TableAct::Type(None));
                }
            })
            .response
            .on_hover_text("Writes the type after a colon in the column's name, like \"email: text\". It is used by Copy as SQL.");
        });
        if ui.button("Remove table").on_hover_text("Back to plain cells. The text stays.").clicked() {
            act = Some(TableAct::Remove);
        }
    });
    if act.is_some() {
        ui.close();
    }
    act
}

/// Draws the diagram the way Mermaid's class diagrams look: lilac boxes with
/// the table name on top and its columns below, and plain lines between them.
fn draw_diagram(ui: &mut egui::Ui, model: &Model, width: f32) {
    /// The smallest the drawing is shrunk to fit the pane; below this it
    /// wraps onto more rows, and beyond that it scrolls.
    const SMALLEST: f32 = 0.65;
    let ink = Color32::from_rgb(0x33, 0x33, 0x33);
    let (fill, stroke) = (Color32::from_rgb(0xEC, 0xEC, 0xFF), Color32::from_rgb(0x93, 0x70, 0xDB));
    let (title_size, member_size, label_size) = (13.0, 12.0, 11.0);
    let (title_family, plain) = (bold_family(), FontFamily::Proportional);
    let measure = |s: &str, bold: bool| {
        let f = if bold { FontId::new(title_size, title_family.clone()) } else { FontId::new(member_size, plain.clone()) };
        ui.painter().layout_no_wrap(s.to_string(), f, ink).size().x
    };
    let layout = diagram::layout(model, &measure, width / SMALLEST);
    let scale = (width / layout.width).clamp(SMALLEST, 1.0);
    let size = Vec2::new(layout.width * scale, layout.height * scale);
    let (area, _) = ui.allocate_exact_size(Vec2::new(size.x.max(width), size.y), Sense::hover());
    let painter = ui.painter_at(area);
    let at = area.min + Vec2::new((area.width() - size.x) / 2.0, 0.0);
    let pt = |p: (f32, f32)| at + Vec2::new(p.0, p.1) * scale;
    let font = |size: f32, family: &FontFamily| FontId::new(size * scale, family.clone());

    // Lines first, so the boxes cover where they end.
    let line = Stroke::new(1.3 * scale, ink);
    for e in &layout.edges {
        let pts: Vec<Pos2> = e.points.iter().map(|&p| pt(p)).collect();
        painter.add(Shape::line(pts, line));
        let galley = painter.layout_no_wrap(e.label.clone(), font(label_size, &plain), ink);
        let rect = egui::Rect::from_center_size(pt(e.label_at), galley.size() + Vec2::new(8.0, 2.0) * scale);
        painter.rect_filled(rect, 3.0 * scale, Color32::from_white_alpha(235));
        painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
        for &(p, mark) in &e.ends {
            painter.text(pt(p), Align2::CENTER_CENTER, mark, font(12.0, &plain), ink);
        }
    }
    for (node, table) in layout.nodes.iter().zip(&model.tables) {
        let rect = egui::Rect::from_min_size(pt((node.x, node.y)), Vec2::new(node.w, node.h) * scale);
        painter.rect(rect, 0.0, fill, Stroke::new(1.3 * scale, stroke), StrokeKind::Inside);
        let title_h = diagram::TITLE_H * scale;
        painter.text(
            Pos2::new(rect.center().x, rect.min.y + title_h / 2.0),
            Align2::CENTER_CENTER,
            &table.name,
            font(title_size, &title_family),
            ink,
        );
        if !table.members.is_empty() {
            let divider = rect.min.y + title_h;
            painter.hline(rect.x_range(), divider, Stroke::new(1.3 * scale, stroke));
            for (k, m) in table.members.iter().enumerate() {
                painter.text(
                    Pos2::new(rect.min.x + diagram::PAD * scale, divider + (5.0 + (k as f32 + 0.5) * diagram::ROW_H) * scale),
                    Align2::LEFT_CENTER,
                    m,
                    font(member_size, &plain),
                    ink,
                );
            }
        }
    }
}

/// An action waiting on the "unsaved changes" question.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    New,
    Open(PathBuf),
    Close,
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
    /// Where the cell editor was drawn last frame, and where its text starts,
    /// for placing the cursor with a click.
    edit_rect: Option<(egui::Rect, f32)>,
    /// The grid's area on screen last frame, for zoom gestures.
    grid_rect: Option<egui::Rect>,
    /// Pinch / Ctrl+scroll so far, and when it last moved.
    zoom_gesture: f32,
    zoom_gesture_time: f64,
    flash: Option<(String, f64)>,
    /// A message from somewhere with no clock to hand; shown as the next flash.
    note: Option<String>,
    /// Recently opened napkins, newest first.
    recent: Vec<PathBuf>,
    clipboard: Option<arboard::Clipboard>,
    /// The last copy made here, so pasting it keeps colours, bold and lines.
    copied: Option<Clip>,
    mod_key: &'static str,

    /// The file this napkin lives in; None until it is first saved.
    path: Option<PathBuf>,
    /// Bumped on every change; compared with the last write.
    revision: u64,
    saved_revision: u64,
    seen_revision: u64,
    last_change: f64,
    autosave: bool,
    /// Whether the Mermaid preview pane is showing.
    preview: bool,
    /// The preview shows the Mermaid text instead of the drawn diagram.
    preview_text: bool,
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
    /// The update bar, filled in by the background check and the installer.
    update: Arc<Mutex<UpdateState>>,
    update_method: Method,
    /// Start the newly installed version once this one has closed.
    relaunch: bool,
}

impl NapkinApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open_path: Option<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        install_fonts(ctx);
        for (theme, dark) in [(Theme::Light, false), (Theme::Dark, true)] {
            ctx.set_visuals_of(theme, visuals(dark));
        }
        ctx.all_styles_mut(|s| {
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
            edit_rect: None,
            grid_rect: None,
            zoom_gesture: 1.0,
            zoom_gesture_time: 0.0,
            flash: None,
            note: None,
            recent: Settings::load().recent,
            clipboard: None,
            copied: None,
            mod_key: if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" },
            path: None,
            revision: 0,
            saved_revision: 0,
            seen_revision: 0,
            last_change: 0.0,
            autosave: Settings::load().autosave,
            preview: Settings::load().preview,
            preview_text: false,
            save_error: None,
            connect_from: None,
            last_press: None,
            edit_on_release: None,
            pending: None,
            allow_close: false,
            title: String::new(),
            update: Arc::new(Mutex::new(UpdateState::Idle)),
            update_method: update::install_method(),
            relaunch: false,
        };

        // Look for a newer release in the background; the bar appears if
        // there is one. DB_NAPKIN_UPDATE_URL points the check elsewhere (for
        // testing); DB_NAPKIN_NO_UPDATE_CHECK or the setting turns it off.
        // Flatpaks and snaps are updated by their store instead.
        let store = app.update_method == Method::Store;
        if !store && Settings::load().check_updates && std::env::var_os("DB_NAPKIN_NO_UPDATE_CHECK").is_none() {
            let (state, ctx) = (app.update.clone(), ctx.clone());
            let api = std::env::var("DB_NAPKIN_UPDATE_URL").unwrap_or_else(|_| update::RELEASES_API.to_string());
            std::thread::spawn(move || {
                if let Ok(Some(release)) = update::check(&api) {
                    *state.lock().unwrap() = UpdateState::Available(release);
                    ctx.request_repaint();
                }
            });
        }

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

    /// Where a line attaches to the column `p` is in (content coordinates).
    fn link_end(&self, xs: &[f32], p: Pos) -> LinkEnd {
        link_end(&self.sheet, |p| self.cell_rect(xs, p), p)
    }

    /// A column's name for messages: its header text, else its cell name.
    fn column_label(&self, p: Pos) -> String {
        match self.sheet.get(p) {
            "" => cell_name(p),
            name => name.to_string(),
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

    /// Jumps to a cell, or with `extend` stretches the selection to it.
    fn go_to(&mut self, p: Pos, extend: bool) {
        if extend {
            self.head = p;
        } else {
            self.select(p, p);
        }
        self.ensure_visible(p);
    }

    /// The bottom-right corner of everything on the sheet.
    fn last_used_cell(&self) -> Pos {
        let mut end = (0, 0);
        let mut grow = |(r, c): Pos| end = (end.0.max(r), end.1.max(c));
        self.sheet.cells.keys().copied().for_each(&mut grow);
        self.sheet.tables.iter().for_each(|t| grow((t.rect.r2, t.rect.c2)));
        end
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

    /// Changes the zoom keeping the top-left visible cell where it is, as
    /// LibreOffice Calc does.
    fn set_zoom(&mut self, z: f32) {
        let z = z.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        if (z - self.zoom).abs() < 1e-4 {
            return;
        }
        // Where the top-left of the visible cells is, in rows and columns.
        let base = self.pending_scroll.unwrap_or(self.scroll);
        let rows = base.y / self.row_h();
        let xs = self.col_xs();
        let left = base.x + self.row_head_w();
        let col = (0..COLS).find(|&c| left < xs[c + 1]).unwrap_or(COLS - 1);
        let frac = ((left - xs[col]) / (xs[col + 1] - xs[col])).clamp(0.0, 1.0);

        self.zoom = z;
        let xs = self.col_xs();
        let x = xs[col] + frac * (xs[col + 1] - xs[col]) - self.row_head_w();
        let y = rows * self.row_h();
        self.pending_scroll = Some(Vec2::new(x, y).max(Vec2::ZERO));
    }

    /// Ctrl/⌘ + scroll and pinch over the grid. A mouse wheel moves one zoom
    /// level per frame (a notch can arrive as more than one event); trackpad
    /// scrolling and pinching add up until they reach the next level. Read
    /// from the raw events, because egui smooths wheel input over frames.
    fn handle_zoom_gesture(&mut self, ctx: &egui::Context) {
        let (events, pos, now) = ctx.input(|i| (i.events.clone(), i.pointer.hover_pos(), i.time));
        if !self.grid_rect.is_some_and(|r| pos.is_some_and(|p| r.contains(p))) {
            return;
        }
        let mut wheel = 0.0;
        for e in events {
            let factor = match e {
                Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.command || modifiers.ctrl => match unit {
                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                        wheel += delta.y;
                        continue;
                    }
                    // Trackpad scrolling, in points: about 40 points per level.
                    egui::MouseWheelUnit::Point => ZOOM_STEP_FACTOR.powf(delta.y / 40.0),
                },
                Event::Zoom(f) => f,
                _ => continue,
            };
            if now - self.zoom_gesture_time > 0.4 {
                self.zoom_gesture = 1.0;
            }
            self.zoom_gesture_time = now;
            self.zoom_gesture *= factor;
            if self.zoom_gesture >= ZOOM_STEP_FACTOR {
                self.zoom_step(true);
                self.zoom_gesture = 1.0;
            } else if self.zoom_gesture <= 1.0 / ZOOM_STEP_FACTOR {
                self.zoom_step(false);
                self.zoom_gesture = 1.0;
            }
        }
        if wheel != 0.0 {
            self.zoom_step(wheel > 0.0);
        }
    }

    fn zoom_step(&mut self, up: bool) {
        let next = if up {
            ZOOMS.iter().copied().find(|v| *v > self.zoom + 0.001)
        } else {
            ZOOMS.iter().rev().copied().find(|v| *v < self.zoom - 0.001)
        };
        if let Some(z) = next {
            self.set_zoom(z);
        }
    }

    fn start_edit(&mut self, keep: bool, initial: &str) {
        let text = if keep { self.sheet.get(self.act).to_string() } else { initial.to_string() };
        self.head = self.act;
        self.edit = Some(Edit { pos: self.act, line: LineEdit::new(&text) });
        self.ensure_visible(self.act);
    }

    fn commit_edit(&mut self) {
        if let Some(e) = self.edit.take() {
            if self.sheet.get(e.pos) != e.line.text {
                self.checkpoint();
                self.sheet.set(e.pos, &e.line.text);
                // Typing just right of or below a table extends it. That is
                // its own undo step, so one undo puts the table back as it was.
                let mut grown = self.sheet.clone();
                if !e.line.text.is_empty() && grown.grow_table_to(e.pos) {
                    self.checkpoint();
                    self.sheet = grown;
                    self.note = Some("Added to the table. Undo to keep it separate.".to_string());
                }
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

    /// Delete: clears the selected text and removes any table selected whole.
    fn clear_selection(&mut self) {
        let r = self.selection();
        if self.sheet.has_text(&r) || self.sheet.tables_within(&r).next().is_some() {
            self.checkpoint();
            self.sheet.delete_range(&r);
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

    /// The table under the cursor and the part of it that is selected.
    fn selected_in_table(&self) -> Option<(usize, Rect)> {
        let i = self.sheet.table_index_at(self.act)?;
        let (t, s) = (self.sheet.tables[i].rect, self.selection());
        Some((i, Rect { r1: s.r1.max(t.r1), c1: s.c1.max(t.c1), r2: s.r2.min(t.r2), c2: s.c2.min(t.c2) }))
    }

    /// Inserts as many columns (or rows) as are selected into the table
    /// under the cursor, before the selection or `after` it.
    fn insert_in_table(&mut self, ctx: &egui::Context, cols: bool, after: bool) {
        self.commit_edit();
        let Some((i, sel)) = self.selected_in_table() else {
            return self.flash(ctx, "Select a cell in a table first.");
        };
        let mut sheet = self.sheet.clone();
        let done = if cols {
            sheet.insert_table_cols(i, if after { sel.c2 + 1 } else { sel.c1 }, sel.cols())
        } else {
            sheet.insert_table_rows(i, if after { sel.r2 + 1 } else { sel.r1 }, sel.rows())
        };
        if let Err(why) = done {
            return self.flash(ctx, why);
        }
        self.checkpoint();
        self.sheet = sheet;
        // Put the cursor in the new, empty cells, ready to type.
        let t = self.sheet.tables[i].rect;
        if cols {
            let c = if after { sel.c2 + 1 } else { sel.c1 };
            self.select((t.r1, c), (t.r1, c + sel.cols() - 1));
        } else {
            let r = if after { sel.r2 + 1 } else { sel.r1.max(t.r1 + 1) };
            self.select((r, self.act.1), (r + sel.rows() - 1, self.act.1));
        }
        self.ensure_visible(self.head);
        self.ensure_visible(self.act);
    }

    /// Deletes the selected columns (or rows) of the table under the cursor.
    fn delete_from_table(&mut self, ctx: &egui::Context, cols: bool) {
        self.commit_edit();
        let Some((i, sel)) = self.selected_in_table() else {
            return self.flash(ctx, "Select a cell in a table first.");
        };
        self.checkpoint();
        let gone = if cols {
            self.sheet.delete_table_cols(i, sel.c1, sel.c2)
        } else {
            self.sheet.delete_table_rows(i, sel.r1, sel.r2)
        };
        if gone {
            self.select(self.act, self.act);
            return;
        }
        let t = self.sheet.tables[i].rect;
        let p = (self.act.0.min(t.r2), self.act.1.min(t.c2));
        self.select(p, p);
    }

    fn do_table(&mut self, ctx: &egui::Context, act: TableAct) {
        match act {
            TableAct::Make => self.make_table(ctx),
            TableAct::InsertCols(after) => self.insert_in_table(ctx, true, after),
            TableAct::InsertRows(after) => self.insert_in_table(ctx, false, after),
            TableAct::DeleteCols => self.delete_from_table(ctx, true),
            TableAct::DeleteRows => self.delete_from_table(ctx, false),
            TableAct::Key => self.toggle_key(ctx),
            TableAct::Type(ty) => self.set_column_type(ctx, ty),
            TableAct::Remove => self.remove_table(),
        }
    }

    /// What the Table menu needs to know: how much of the table under the
    /// cursor is selected, and whether all the selected columns are keys.
    fn table_menu_state(&self) -> TableMenu {
        let headers = self.sheet.headers_in(&self.selection());
        let is_key = !headers.is_empty() && headers.iter().all(|&p| self.sheet.is_key(p));
        let named: Vec<Pos> = headers.into_iter().filter(|&p| !self.sheet.get(p).trim().is_empty()).collect();
        let ty = named.first().and_then(|&p| split_header(self.sheet.get(p)).1).filter(|first| {
            named.iter().all(|&p| split_header(self.sheet.get(p)).1.is_some_and(|t| t.eq_ignore_ascii_case(first)))
        });
        TableMenu {
            selected: self.selected_in_table().map(|(_, r)| (r.rows(), r.cols())),
            is_key,
            columns: named.len(),
            ty: ty.map(str::to_string),
        }
    }

    /// Sets the data type of the selected columns: "email" becomes "email: text".
    fn set_column_type(&mut self, ctx: &egui::Context, ty: Option<&str>) {
        self.commit_edit();
        let headers = self.sheet.headers_in(&self.selection());
        let mut changed = self.sheet.clone();
        changed.set_column_type(&headers, ty);
        if changed.cells == self.sheet.cells {
            return self.flash(ctx, "Select a named column in a table first.");
        }
        self.checkpoint();
        self.sheet = changed;
    }

    /// Marks the selected columns as their table's primary key, or unmarks them.
    fn toggle_key(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let headers = self.sheet.headers_in(&self.selection());
        if headers.is_empty() {
            return self.flash(ctx, "Select a column in a table first, then Key.");
        }
        let on = !headers.iter().all(|&p| self.sheet.is_key(p));
        self.checkpoint();
        self.sheet.set_keys(&headers, on);
    }

    /// Makes the ends of the lines at the selected columns "many" ends, or plain again.
    fn toggle_many(&mut self) {
        self.commit_edit();
        let ends = self.sheet.link_ends_in(&self.selection());
        if ends.is_empty() {
            return;
        }
        let on = !ends.iter().all(|&e| self.sheet.is_many(e));
        self.checkpoint();
        self.sheet.set_many(&ends, on);
    }

    fn set_table_color(&mut self, color: usize) {
        if let Some(i) = self.sheet.table_index_at(self.act) {
            if self.sheet.tables[i].color != color {
                self.checkpoint();
                self.sheet.tables[i].color = color;
            }
        }
    }

    /// Starts (or cancels) connecting the selected column to another one.
    fn connect(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        if self.connect_from.take().is_some() {
            return;
        }
        match self.sheet.column_header(self.act) {
            Some(header) => self.connect_from = Some(header),
            None => self.flash(ctx, "Select a column in a table first, then Connect."),
        }
    }

    /// Finishes connect mode on the clicked cell.
    fn connect_to(&mut self, ctx: &egui::Context, from: Pos, clicked: Pos) {
        let Some(to) = self.sheet.column_header(clicked) else {
            // Not a table column: keep waiting for one.
            self.connect_from = Some(from);
            self.flash(ctx, "Click a column in a table to connect it to.");
            return;
        };
        self.select(to, to);
        if to == from || self.sheet.links.iter().any(|l| l.joins(from, to)) {
            return;
        }
        self.checkpoint();
        self.sheet.add_link(from, to);
        let msg = format!("Connected {} to {}", self.column_label(from), self.column_label(to));
        self.flash(ctx, msg);
    }

    /// True if a line ends on a column that overlaps `r`.
    fn link_touches(&self, l: &Link, r: &Rect) -> bool {
        self.sheet.column_rect(l.a).intersects(r) || self.sheet.column_rect(l.b).intersects(r)
    }

    fn has_links_in_selection(&self) -> bool {
        let r = self.selection();
        self.sheet.links.iter().any(|l| self.link_touches(l, &r))
    }

    fn remove_links(&mut self) {
        self.commit_edit();
        if !self.has_links_in_selection() {
            return;
        }
        let r = self.selection();
        let keep: Vec<Link> = self.sheet.links.iter().copied().filter(|l| !self.link_touches(l, &r)).collect();
        self.checkpoint();
        self.sheet.links = keep;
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

    /// Puts `path` at the top of the Recent menu.
    fn remember(&mut self, path: &std::path::Path) {
        let mut settings = Settings::load();
        settings.recent.retain(|p| p != path);
        settings.recent.insert(0, path.to_path_buf());
        settings.recent.truncate(RECENT_FILES);
        self.recent = settings.recent.clone();
        settings.save();
    }

    /// Opens a .sql file as a new, unsaved napkin of its tables.
    fn import_sql(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let read = std::fs::read(path).map_err(|e| e.to_string());
        match read.and_then(|bytes| sql::from_sql(&String::from_utf8_lossy(&bytes))) {
            Ok(got) => {
                let mut col_widths = vec![COL_W; COLS];
                for (&c, &w) in &got.col_widths {
                    col_widths[c] = w.max(MIN_COL_W);
                }
                self.load_doc(Doc { sheet: got.sheet, col_widths, zoom: self.zoom }, None);
                // Unlike a napkin just opened, this one has never been saved.
                self.revision += 1;
                self.write_session();
                let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
                let mut msg =
                    format!("Made {} and {} from {name}.", plural(got.tables, "table"), plural(got.links, "connection"));
                if got.left_out > 0 {
                    msg.push_str(&format!(" {} more didn't fit on the sheet.", plural(got.left_out, "table")));
                }
                self.flash(ctx, msg);
            }
            Err(e) => self.flash(ctx, format!("Couldn't open {name}: {e}.")),
        }
    }

    fn open_path(&mut self, ctx: &egui::Context, path: PathBuf) {
        if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("sql")) {
            return self.import_sql(ctx, &path);
        }
        match doc::load(&path, COL_W) {
            Ok(d) => {
                self.remember(&path);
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
            self.remember(&path);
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

    fn set_preview(&mut self, on: bool) {
        self.preview = on;
        Settings { preview: on, ..Settings::load() }.save();
    }

    fn set_autosave(&mut self, ctx: &egui::Context, on: bool) {
        self.autosave = on;
        Settings { autosave: on, ..Settings::load() }.save();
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
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open a napkin or a SQL file")
            .add_filter("Napkins and SQL", &[doc::EXTENSION, "sql"])
            .add_filter("Napkin", &[doc::EXTENSION])
            .add_filter("SQL (CREATE TABLE statements)", &["sql"]);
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
        let modal = Modal::new(Id::unique("unsaved-changes")).show(ctx, |ui| {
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
            Some(_) => {
                self.pending = None;
                self.relaunch = false;
            }
            None => {}
        }
    }

    fn copy(&mut self, ctx: &egui::Context, cut: bool) {
        let r = self.selection();
        let clip = self.sheet.copy_clip(&r);
        let tsv = clip.text.clone();
        self.copied = Some(clip);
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
        let pasted = match self.copied.as_ref().filter(|c| c.matches(text)) {
            Some(clip) => self.sheet.paste_clip(at, clip),
            None => self.sheet.paste_tsv(at, text),
        };
        if let Some(r) = pasted {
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
            .set_file_name(self.export_name("xlsx"))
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

    /// The file name to offer for an export: the napkin's name, or today's date.
    fn export_name(&self, ext: &str) -> String {
        match self.path {
            Some(_) => format!("{}.{ext}", self.file_name()),
            None => format!("napkin-{}.{ext}", today()),
        }
    }

    /// Saves the napkin as a picture: "png" or "svg".
    fn export_image(&mut self, ctx: &egui::Context, ext: &str) {
        self.commit_edit();
        let Some(svg) = image::to_svg(&self.sheet, &self.col_w) else {
            return self.flash(ctx, "The sheet is empty. Type something first.");
        };
        let (title, filter) = if ext == "svg" { ("Export as SVG", "SVG image") } else { ("Export as PNG", "PNG image") };
        let mut dialog = rfd::FileDialog::new().set_title(title).set_file_name(self.export_name(ext)).add_filter(filter, &[ext]);
        if let Some(dir) = dirs::picture_dir().or_else(dirs::document_dir) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else { return };
        let path = with_extension(path, ext);
        let bytes = if ext == "svg" { Ok(svg.text.into_bytes()) } else { image::to_picture(&svg, 2.0).map(|p| p.png) };
        match bytes.and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
            Ok(()) => self.flash(ctx, format!("Exported to {}", path.display())),
            Err(e) => self.flash(ctx, format!("Export failed: {e}")),
        }
    }

    /// Puts a picture of the napkin on the clipboard, to paste into a
    /// document, chat or slide.
    fn copy_image(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let Some(svg) = image::to_svg(&self.sheet, &self.col_w) else {
            return self.flash(ctx, "The sheet is empty. Type something first.");
        };
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let copied = image::to_picture(&svg, 2.0).and_then(|pic| {
            let data = arboard::ImageData { width: pic.width, height: pic.height, bytes: pic.rgba.into() };
            let clipboard = self.clipboard.as_mut().ok_or("the clipboard isn't available")?;
            clipboard.set_image(data).map_err(|e| e.to_string())
        });
        match copied {
            Ok(()) => {
                self.copied = None;
                self.flash(ctx, "Copied as an image.");
            }
            Err(e) => self.flash(ctx, format!("Couldn't copy the image: {e}")),
        }
    }

    /// Copies the tables as CREATE TABLE statements.
    fn copy_sql(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let (text, tables, keys) = sql::to_sql(&self.sheet);
        if tables == 0 {
            self.flash(ctx, "There are no tables to copy yet. Make one with Make table first.");
            return;
        }
        ctx.copy_text(text);
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        self.flash(ctx, format!("Copied {} and {} as SQL.", plural(tables, "table"), plural(keys, "foreign key")));
    }

    /// Copies the tables and connections as a Mermaid ER diagram.
    fn copy_mermaid(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let (text, tables, links) = to_mermaid(&self.sheet);
        if tables == 0 {
            self.flash(ctx, "There are no tables to copy yet. Make one with Make table first.");
            return;
        }
        ctx.copy_text(text);
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        self.flash(
            ctx,
            format!("Copied {} and {} as a Mermaid diagram.", plural(tables, "table"), plural(links, "connection")),
        );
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
                Key::Num0 => self.set_zoom(1.0),
                Key::E => self.export(ctx),
                Key::N => self.request(ctx, Pending::New),
                Key::O => self.open_dialog(ctx),
                Key::S if m.shift => {
                    self.save_as(ctx);
                }
                Key::S => {
                    self.save(ctx);
                }
                Key::L => self.connect(ctx),
                Key::K => self.toggle_key(ctx),
                Key::T => self.make_table(ctx),
                Key::M if m.shift => self.copy_mermaid(ctx),
                Key::P if m.shift => self.set_preview(!self.preview),
                Key::Home => self.go_to((0, 0), m.shift),
                Key::End => self.go_to(self.last_used_cell(), m.shift),
                _ => return false,
            }
            return true;
        }
        if m.alt {
            let (dr, dc) = match key {
                Key::ArrowUp => (-1, 0),
                Key::ArrowDown => (1, 0),
                Key::ArrowLeft => (0, -1),
                Key::ArrowRight => (0, 1),
                _ => return false,
            };
            self.nudge_table(ctx, dr, dc);
            return true;
        }
        let page = ((self.view.y - self.head_h()) / self.row_h()).floor().max(1.0) as isize;
        match key {
            Key::ArrowUp => self.move_by(-1, 0, m.shift),
            Key::ArrowDown => self.move_by(1, 0, m.shift),
            Key::ArrowLeft => self.move_by(0, -1, m.shift),
            Key::ArrowRight => self.move_by(0, 1, m.shift),
            // Home goes to column A, and from column A to A1.
            Key::Home => {
                let from = if m.shift { self.head } else { self.act };
                let to = if from.1 == 0 { (0, 0) } else { (from.0, 0) };
                self.go_to(to, m.shift);
            }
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

    /// The font a cell's text is drawn in.
    fn cell_font(&self, p: Pos) -> FontId {
        let family = if self.sheet.is_header(p) || self.sheet.is_bold(p) { bold_family() } else { FontFamily::Proportional };
        FontId::new(FONT * self.zoom, family)
    }

    /// A key while a cell is being edited. Returns false if the grid should
    /// handle it instead (after the edit has been committed).
    fn edit_key(&mut self, ctx: &egui::Context, key: Key, m: Modifiers) -> bool {
        let Some(e) = self.edit.as_mut() else { return false };
        let line = &mut e.line;
        if m.command {
            match key {
                Key::A => line.select_all(),
                // Undo while typing puts the cell back as it was.
                Key::Z => {
                    let original = self.sheet.get(e.pos).to_string();
                    *line = LineEdit::new(&original);
                }
                // Copy, cut and paste arrive as their own events.
                Key::C | Key::X | Key::V => {}
                // Anything else (bold, save, zoom…) applies to the cell.
                _ => {
                    self.commit_edit();
                    return false;
                }
            }
            return true;
        }
        match key {
            Key::Backspace => line.backspace(),
            Key::Delete => line.delete(),
            Key::ArrowLeft => line.left(m.shift),
            Key::ArrowRight => line.right(m.shift),
            Key::Home => line.home(m.shift),
            Key::End => line.end(m.shift),
            Key::Escape => self.edit = None,
            Key::Enter | Key::Tab | Key::ArrowUp | Key::ArrowDown => {
                self.commit_edit();
                match key {
                    Key::Enter => self.move_by(if m.shift { -1 } else { 1 }, 0, false),
                    Key::Tab => self.move_by(0, if m.shift { -1 } else { 1 }, false),
                    Key::ArrowUp => self.move_by(-1, 0, false),
                    _ => self.move_by(1, 0, false),
                }
            }
            // Letters and digits arrive as text.
            _ => {}
        }
        let _ = ctx;
        true
    }

    /// All keyboard input, in the order it was typed. The grid and the cell
    /// editor share one stream, so a fast typist's keys always land in the
    /// right cell: everything after an Enter or Tab goes to the next one.
    fn handle_input(&mut self, ctx: &egui::Context) {
        if ctx.memory(|m| m.focused()) != Some(grid_id()) {
            focus_grid(ctx);
        }
        let events = ctx.input_mut(|i| std::mem::take(&mut i.events));
        let mut keep = Vec::with_capacity(events.len());
        for ev in events {
            match &ev {
                Event::Text(t) | Event::Ime(egui::ImeEvent::Commit(t)) => match &mut self.edit {
                    Some(e) => e.line.insert(t),
                    None if !t.trim().is_empty() || t == " " => self.start_edit(false, t),
                    None => {}
                },
                Event::Copy | Event::Cut => match &mut self.edit {
                    Some(e) => {
                        let text = if e.line.has_selection() { e.line.selected_text().to_string() } else { e.line.text.clone() };
                        if matches!(ev, Event::Cut) {
                            if e.line.has_selection() {
                                e.line.backspace();
                            } else {
                                e.line = LineEdit::new("");
                            }
                        }
                        ctx.copy_text(text);
                    }
                    None => self.copy(ctx, matches!(ev, Event::Cut)),
                },
                Event::Paste(t) => match &mut self.edit {
                    Some(e) => e.line.insert(t),
                    None => self.paste(t),
                },
                Event::Key { key, pressed: true, modifiers, .. } => {
                    let handled = self.edit_key(ctx, *key, *modifiers) || self.on_key(ctx, *key, *modifiers);
                    if !handled {
                        keep.push(ev);
                    }
                }
                _ => keep.push(ev),
            }
        }
        ctx.input_mut(|i| i.events = keep);
    }

    // ---------- Grid ----------

    /// The table whose outer border is under the pointer: the grip for moving it.
    fn table_edge_at(&self, pos: Pos2, origin: Pos2, xs: &[f32]) -> Option<usize> {
        let p = Pos2::new(pos.x - origin.x, pos.y - origin.y);
        self.sheet.tables.iter().enumerate().rev().find_map(|(i, t)| {
            let r = self.range_rect(xs, &t.rect);
            (r.expand(3.0).contains(p) && !r.shrink(4.0).contains(p)).then_some(i)
        })
    }

    /// Moves table `i` by (dr, dc), or says why it can't go there.
    fn move_table(&mut self, ctx: &egui::Context, i: usize, dr: isize, dc: isize) {
        if let Err(why) = self.sheet.table_destination(i, dr, dc) {
            self.flash(ctx, why);
            return;
        }
        self.checkpoint();
        let _ = self.sheet.move_table(i, dr, dc);
        let t = self.sheet.tables[i].rect;
        self.select((t.r1, t.c1), (t.r2, t.c2));
        self.ensure_visible((t.r2, t.c2));
        self.ensure_visible((t.r1, t.c1));
    }

    /// Alt/Option + arrows: nudge the table under the cursor one cell.
    fn nudge_table(&mut self, ctx: &egui::Context, dr: isize, dc: isize) {
        let (act, head) = (self.act, self.head);
        match self.sheet.table_index_at(act) {
            Some(i) => {
                self.move_table(ctx, i, dr, dc);
                // Keep the cursor on the same cell of the table.
                if self.act != act {
                    let shift = |(r, c): Pos| ((r as isize + dr) as usize, (c as isize + dc) as usize);
                    self.select(shift(act), shift(head));
                }
            }
            None => self.flash(ctx, "Select a cell in a table to move it."),
        }
    }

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
        let grid_id = grid_id();
        let size = self.content_size();

        let mut area = ScrollArea::both().id_salt("grid-scroll").auto_shrink(false).scroll_source(egui::scroll_area::ScrollSource {
            drag: egui::scroll_area::DragScroll::Never,
            ..egui::scroll_area::ScrollSource::ALL
        });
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
            let (pointer, pressed, down, shift, alt) = ui.input(|i| {
                // Take Shift and Alt from the click itself: the key can be
                // released again before the frame that handles the click.
                let click_mod = |m: fn(&Modifiers) -> bool| {
                    i.events.iter().any(|e| {
                        matches!(e, Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, modifiers, .. } if m(&modifiers))
                    })
                };
                (
                    i.pointer.interact_pos(),
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    click_mod(|m| m.shift) || i.modifiers.shift,
                    click_mod(|m| m.alt) || i.modifiers.alt,
                )
            });

            // Right-click: the Table menu for the cell under the pointer.
            if resp.secondary_clicked() && self.connect_from.is_none() {
                if let Some(Hit::Cell(p)) = pointer.map(|pos| self.hit(pos, origin, clip, &xs)) {
                    self.commit_edit();
                    if !self.selection().contains(p) {
                        self.select(p, p);
                    }
                }
            }
            let menu = self.table_menu_state();
            let mut table_act = None;
            resp.context_menu(|ui| table_act = table_menu(ui, &menu, self.mod_key));
            if let Some(act) = table_act {
                self.do_table(ui.ctx(), act);
                focus_grid(ui.ctx());
            }

            // A table can be picked up by its border, or anywhere (including
            // its name) while Alt/Option is held.
            let table_grip = |app: &Self, pos: Pos2| -> Option<usize> {
                if app.connect_from.is_some() {
                    return None;
                }
                let Hit::Cell(cell) = app.hit(pos, origin, clip, &xs) else { return None };
                app.table_edge_at(pos, origin, &xs).or_else(|| {
                    alt.then(|| (0..app.sheet.tables.len()).rev().find(|&i| app.sheet.table_block(i).contains(cell))).flatten()
                })
            };
            if let Some(pos) = pointer.filter(|_| resp.hovered() && self.drag.is_none()) {
                if table_grip(self, pos).is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                } else {
                match self.hit(pos, origin, clip, &xs) {
                    Hit::ColEdge(_) => ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal),
                    Hit::Cell(_) if self.connect_from.is_some() => ui.ctx().set_cursor_icon(CursorIcon::Crosshair),
                    Hit::Cell(_) => ui.ctx().set_cursor_icon(CursorIcon::Cell),
                    _ => {}
                }
                }
            }

            // A click inside the cell being edited moves the cursor.
            let in_editor = pressed
                && self.edit.is_some()
                && pointer.is_some_and(|p| self.edit_rect.is_some_and(|(r, _)| r.contains(p)));
            if in_editor {
                if let (Some(pos), Some((_, text_x)), Some(p)) = (pointer, self.edit_rect, self.edit.as_ref().map(|e| e.pos)) {
                    let f = self.cell_font(p);
                    let line = &self.edit.as_ref().unwrap().line;
                    let n = line.text.chars().count();
                    let width = |i: usize| ui.painter().layout_no_wrap(line.prefix(i).to_string(), f.clone(), pal.fg).size().x;
                    let target = pos.x - text_x;
                    let i = (0..=n).min_by(|&a, &b| (width(a) - target).abs().total_cmp(&(width(b) - target).abs())).unwrap_or(n);
                    self.edit.as_mut().unwrap().line.place(i);
                }
            } else if pressed && resp.hovered() {
                if let Some(pos) = pointer {
                    self.commit_edit();
                    focus_grid(ui.ctx());
                    let hit = self.hit(pos, origin, clip, &xs);
                    if let Some(from) = self.connect_from.take() {
                        self.last_press = None;
                        if let Hit::Cell(clicked) = hit {
                            self.connect_to(ui.ctx(), from, clicked);
                        }
                    } else if let (Some(index), Hit::Cell(p)) = (table_grip(self, pos), &hit) {
                        self.drag = Some(Drag::Table { index, start: *p, offset: (0, 0) });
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
                                    Drag::Table { index, start, .. } => {
                                        let offset = (r as isize - start.0 as isize, c as isize - start.1 as isize);
                                        self.drag = Some(Drag::Table { index: *index, start: *start, offset });
                                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                    }
                                    Drag::Resize { .. } => {}
                                }
                            }
                        }
                    }
                }
            } else {
                if let Some(Drag::Table { index, offset: (dr, dc), .. }) = self.drag {
                    if (dr, dc) != (0, 0) {
                        self.move_table(ui.ctx(), index, dr, dc);
                    }
                }
                self.drag = None;
            }

            if !down {
                if let Some(p) = self.edit_on_release.take() {
                    self.select(p, p);
                    self.start_edit(true, "");
                }
            }

            self.grid_rect = Some(clip);

            if resp.has_focus() || (self.edit.is_none() && ui.memory(|m| m.focused().is_none())) {
                focus_grid(ui.ctx());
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
                    } else {
                        table_row_fill(color, (r - t.rect.r1) % 2 == 0)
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
                let inner_line = Stroke::new(1.0_f32, mix(color, Color32::WHITE, 0.3));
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

            // Lines between cells.
            let link_w = LINK_WIDTH * self.zoom.max(0.75);
            let link_stroke = Stroke::new(link_w, pal.link);
            let shift = |e: LinkEnd| LinkEnd {
                header: to_screen(e.header),
                table: to_screen(e.table),
                top: e.top + origin.y,
            };
            let (gap, spacing) = (LINK_GAP * self.zoom, LINK_SPACING * self.zoom);
            // The ends are drawn after the text, so a table's name can't hide them.
            let mut line_ends = Vec::new();
            for line in link_lines(&self.sheet, |p| to_screen(self.cell_rect(&xs, p)), gap, spacing) {
                line_ends.push((line.points[0], line.many.0));
                line_ends.push((line.points[line.points.len() - 1], line.many.1));
                painter.add(Shape::line(line.points, link_stroke));
            }
            if let (Some(from), Some(pos)) = (self.connect_from, pointer) {
                let from_end = shift(self.link_end(&xs, from));
                let column = to_screen(self.range_rect(&xs, &self.sheet.column_rect(from)));
                painter.rect_stroke(from_end.header, CornerRadius::ZERO, Stroke::new(2.0_f32, pal.link), StrokeKind::Inside);
                // Preview: snap to the column under the pointer, if any.
                let target = match self.hit(pos, origin, clip, &xs) {
                    Hit::Cell(p) => self.sheet.column_header(p).filter(|&h| h != from),
                    _ => None,
                };
                match target {
                    Some(to) => {
                        let to_end = shift(self.link_end(&xs, to));
                        painter.rect_stroke(to_end.header, CornerRadius::ZERO, Stroke::new(2.0_f32, pal.link), StrokeKind::Inside);
                        let pts = link_path(&from_end, &to_end, gap, spacing, (0, 0));
                        painter.add(Shape::dashed_line(&pts, Stroke::new(link_w, pal.link), 6.0, 4.0));
                    }
                    None if cells_clip.contains(pos) => {
                        painter.add(Shape::dashed_line(&[column.center_top(), pos], Stroke::new(link_w, pal.link), 6.0, 4.0));
                    }
                    None => {}
                }
                ui.ctx().request_repaint();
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
                    let in_table = self.sheet.table_at(p).is_some();
                    let color = match () {
                        _ if header => Color32::WHITE,
                        _ if in_table => TABLE_INK,
                        _ => pal.fg,
                    };
                    let rect = to_screen(self.cell_rect(&xs, p));
                    let galley = painter.layout_no_wrap(text.to_string(), f, color);
                    let pos = Pos2::new(rect.min.x + PAD * self.zoom, rect.center().y - galley.size().y / 2.0);
                    if !in_table {
                        // Lines pass behind labels such as table names, not through them.
                        let halo = egui::Rect::from_min_size(pos, galley.size()).expand2(Vec2::new(3.0, 0.0));
                        painter.with_clip_rect(rect.intersect(cells_clip)).rect_filled(halo, CornerRadius::same(2), pal.cell);
                    }
                    let text_clip = rect.shrink2(Vec2::new(1.0, 0.0)).intersect(cells_clip);
                    if self.sheet.is_key(p) {
                        // A primary key column has its name underlined.
                        let y = pos.y + galley.size().y - 1.0 * self.zoom;
                        painter.with_clip_rect(text_clip).hline(
                            pos.x..=pos.x + galley.size().x,
                            y,
                            Stroke::new(1.2 * self.zoom.max(0.75), color),
                        );
                    }
                    painter.with_clip_rect(text_clip).galley(pos, galley, color);
                }
            }

            // A dot where a line meets a column; a crow's foot at a "many" end.
            for (end, many) in line_ends {
                if many {
                    for prong in crow_foot(end, CROW_FOOT * self.zoom) {
                        painter.line_segment(prong, link_stroke);
                    }
                } else {
                    painter.circle_filled(end, LINK_DOT * self.zoom, pal.link);
                }
            }

            // Where a table being dragged will land.
            if let Some(Drag::Table { index, offset: (dr, dc), .. }) = self.drag {
                let (dest, ok) = match self.sheet.table_destination(index, dr, dc) {
                    Ok(dest) => (Some(dest), true),
                    Err(_) => {
                        // Show where it would go, clipped to the sheet, in red.
                        let b = self.sheet.table_block(index);
                        let clamp = |v: usize, d: isize, max: usize| (v as isize + d).clamp(0, max as isize - 1) as usize;
                        let r = Rect { r1: clamp(b.r1, dr, ROWS), c1: clamp(b.c1, dc, COLS), r2: clamp(b.r2, dr, ROWS), c2: clamp(b.c2, dc, COLS) };
                        (Some(r), false)
                    }
                };
                if let Some(dest) = dest.filter(|_| (dr, dc) != (0, 0)) {
                    let r = to_screen(self.range_rect(&xs, &dest)).shrink(1.0);
                    let color = if ok { pal.accent } else { Color32::from_rgb(0xd9, 0x48, 0x3b) };
                    painter.rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28));
                    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                    painter.add(Shape::dashed_line(&corners, Stroke::new(2.0_f32, color), 7.0, 4.0));
                }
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
            self.edit_rect = None;
            let edit_pos = self.edit.as_ref().map(|e| e.pos);
            if let Some(p) = edit_pos {
                let header = self.sheet.is_header(p);
                let f = self.cell_font(p);
                let cell = to_screen(self.cell_rect(&xs, p));
                // The editor takes the look of the cell it is over.
                let (edit_fill, edit_ink) = match self.sheet.table_at(p) {
                    Some(t) if header => (table_color(t.color), Color32::WHITE),
                    Some(t) => (table_row_fill(table_color(t.color), (p.0 - t.rect.r1) % 2 == 0), TABLE_INK),
                    None => (pal.cell, pal.fg),
                };
                let line = &self.edit.as_ref().unwrap().line;
                let measure = |s: &str| ui.painter().layout_no_wrap(s.to_string(), f.clone(), edit_ink).size().x;
                let pad = PAD * self.zoom;
                let rect = egui::Rect::from_min_size(
                    cell.min,
                    Vec2::new(cell.width().max(measure(&line.text) + 2.0 * pad + 8.0), cell.height()),
                );
                let ep = ui.painter().with_clip_rect(cells_clip);
                ep.rect_filled(rect.expand(1.0), CornerRadius::ZERO, edit_fill);
                ep.rect_stroke(rect.expand(1.0), CornerRadius::ZERO, Stroke::new(2.0_f32, pal.accent), StrokeKind::Inside);

                let galley = ep.layout_no_wrap(line.text.clone(), f.clone(), edit_ink);
                let text_pos = Pos2::new(rect.min.x + pad, rect.center().y - galley.size().y / 2.0);
                let (a, b) = line.selection();
                if a != b {
                    let x0 = text_pos.x + measure(line.prefix(a));
                    let x1 = text_pos.x + measure(line.prefix(b));
                    let sel = egui::Rect::from_min_max(
                        Pos2::new(x0, text_pos.y),
                        Pos2::new(x1, text_pos.y + galley.size().y),
                    );
                    ep.rect_filled(sel, CornerRadius::ZERO, mix(pal.accent, edit_fill, 0.35));
                }
                ep.galley(text_pos, galley.clone(), edit_ink);
                let caret_x = text_pos.x + measure(line.prefix(line.cursor));
                let caret = egui::Rect::from_min_max(
                    Pos2::new(caret_x, text_pos.y),
                    Pos2::new(caret_x + 1.5, text_pos.y + galley.size().y.max(FONT * self.zoom)),
                );
                ep.rect_filled(caret, CornerRadius::ZERO, edit_ink);
                self.edit_rect = Some((rect, text_pos.x));
                // Lets input methods (e.g. for Chinese or Japanese) place their window.
                ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput {
                    purpose: Default::default(),
                    rect,
                    cursor_rect: caret,
                    should_interrupt_composition: false,
                }));
            } else if resp.has_focus() {
                let rect = to_screen(self.cell_rect(&xs, self.act));
                ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput {
                    purpose: Default::default(),
                    rect,
                    cursor_rect: rect,
                    should_interrupt_composition: false,
                }));
            }
        });

        self.scroll = out.state.clamped_offset();
        self.view = out.inner_rect.size();
    }

    // ---------- Updates ----------

    /// "Update now": download and install where possible, else open the release page.
    fn start_update(&mut self, ctx: &egui::Context, release: Release) {
        let Some(url) = release.asset.clone().filter(|_| self.update_method != Method::Browser) else {
            update::open_url(&release.page);
            *self.update.lock().unwrap() = UpdateState::Idle;
            return;
        };
        let (state, ctx, method) = (self.update.clone(), ctx.clone(), self.update_method.clone());
        *state.lock().unwrap() = UpdateState::Downloading { release: release.clone(), done: 0, total: None };
        std::thread::spawn(move || {
            let set = |s: UpdateState| {
                *state.lock().unwrap() = s;
                ctx.request_repaint();
            };
            let dir = std::env::temp_dir().join(format!("db-napkin-update-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let file = dir.join(url.rsplit('/').next().unwrap_or("db-napkin-update"));
            let mut shown = 0;
            let result = update::download(&url, &file, |done, total| {
                if done - shown >= 256 * 1024 || Some(done) == total {
                    shown = done;
                    set(UpdateState::Downloading { release: release.clone(), done, total });
                }
            })
            .and_then(|()| {
                set(UpdateState::Installing(release.clone()));
                match &method {
                    Method::Deb => update::install_deb(&file),
                    Method::MacApp(bundle) => update::install_mac(&file, bundle),
                    Method::Store | Method::Browser => Ok(()),
                }
            });
            let _ = std::fs::remove_dir_all(&dir);
            set(match result {
                Ok(()) => UpdateState::Installed(release),
                Err(message) => UpdateState::Failed { release, message },
            });
        });
    }

    /// The bar above the toolbar while an update is available or installing.
    fn update_bar(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        enum Act {
            Update(Release),
            Restart,
            Page(String),
            Dismiss,
        }
        let state = self.update.lock().unwrap().clone();
        let mut act = None;
        let primary = |text: &str| {
            Button::new(RichText::new(text).color(pal.on_accent).family(bold_family())).fill(pal.accent)
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let text = |ui: &mut egui::Ui, t: String| ui.label(RichText::new(t).color(pal.fg));
            match &state {
                UpdateState::Idle => {}
                UpdateState::Available(r) => {
                    text(ui, format!("DB Napkin {} is available. You have {}.", r.version, update::CURRENT));
                    if ui.add(primary("Update now")).clicked() {
                        act = Some(Act::Update(r.clone()));
                    }
                    if ui.button("Later").clicked() {
                        act = Some(Act::Dismiss);
                    }
                }
                UpdateState::Downloading { release, done, total } => {
                    ui.add(egui::Spinner::new());
                    text(
                        ui,
                        match total {
                            Some(t) if *t > 0 => format!("Downloading DB Napkin {}… {}%", release.version, done * 100 / t),
                            _ => format!("Downloading DB Napkin {}… {:.1} MB", release.version, *done as f64 / 1e6),
                        },
                    );
                }
                UpdateState::Installing(r) => {
                    ui.add(egui::Spinner::new());
                    text(ui, format!("Installing DB Napkin {}… Your computer may ask for your password.", r.version));
                }
                UpdateState::Installed(r) => {
                    text(ui, format!("DB Napkin {} is installed. Restart to start using it; your work is kept.", r.version));
                    if ui.add(primary("Restart now")).clicked() {
                        act = Some(Act::Restart);
                    }
                    if ui.button("Later").clicked() {
                        act = Some(Act::Dismiss);
                    }
                }
                UpdateState::Failed { release, message } => {
                    text(ui, format!("Couldn't update to {}: {message}.", release.version));
                    if ui.add(primary("Open download page")).clicked() {
                        act = Some(Act::Page(release.page.clone()));
                    }
                    if ui.button("Dismiss").clicked() {
                        act = Some(Act::Dismiss);
                    }
                }
            }
        });
        if act.is_some() {
            focus_grid(ui.ctx());
        }
        match act {
            Some(Act::Update(r)) => self.start_update(ui.ctx(), r),
            Some(Act::Restart) => {
                self.relaunch = true;
                self.request(ui.ctx(), Pending::Close);
            }
            Some(Act::Page(url)) => {
                update::open_url(&url);
                *self.update.lock().unwrap() = UpdateState::Idle;
            }
            Some(Act::Dismiss) => *self.update.lock().unwrap() = UpdateState::Idle,
            None => {}
        }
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
            // Open… and the napkins opened lately share one menu.
            let (mut browse, mut reopen) = (false, None);
            ui.menu_button("Open", |ui| {
                ui.set_min_width(240.0);
                if ui
                    .add(Button::new("Open a file…").shortcut_text(format!("{m} O")))
                    .on_hover_text("A napkin, or a .sql file of CREATE TABLE statements")
                    .clicked()
                {
                    browse = true;
                    ui.close();
                }
                let recent: Vec<&PathBuf> = self.recent.iter().filter(|p| p.exists()).collect();
                if !recent.is_empty() {
                    ui.separator();
                }
                for path in recent {
                    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if ui.button(name).on_hover_text(path.display().to_string()).clicked() {
                        reopen = Some(path.clone());
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(format!("Open a napkin or a SQL file ({m} O), or one you had open lately"));
            if browse {
                self.open_dialog(ui.ctx());
                acted = true;
            }
            if let Some(path) = reopen {
                self.request(ui.ctx(), Pending::Open(path));
                acted = true;
            }
            if ui.button("Save").on_hover_text(format!("Save ({m} S). Save as: {m} Shift S")).clicked() {
                self.save(ui.ctx());
                acted = true;
            }
            ui.add_space(4.0);
            let mut autosave = self.autosave;
            if ui
                .checkbox(&mut autosave, "Autosave")
                .on_hover_text("Save changes as you go. A napkin you haven't saved to a file yet is kept and reopened next time.")
                .changed()
            {
                self.set_autosave(ui.ctx(), autosave);
                acted = true;
            }
            separator(ui, pal);

            if ui.add(Button::new("−").min_size(Vec2::new(30.0, 28.0))).on_hover_text(format!("Zoom out ({m} −)")).clicked() {
                self.zoom_step(false);
                acted = true;
            }
            let pct = RichText::new(format!("{}%", (self.zoom * 100.0).round())).monospace();
            if ui.add(Button::new(pct).min_size(Vec2::new(58.0, 28.0))).on_hover_text(format!("Reset to 100% ({m} 0)")).clicked() {
                self.set_zoom(1.0);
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
                .on_hover_text(format!("Turn the selected cells into a table ({m} T). The first row holds the column names. With one cell selected, the filled block around it is used."))
                .clicked()
            {
                self.make_table(ui.ctx());
                acted = true;
            }
            let in_table = self.sheet.table_index_at(self.act);
            let menu = self.table_menu_state();
            let mut table_act = None;
            ui.menu_button("Table", |ui| table_act = table_menu(ui, &menu, m))
                .response
                .on_hover_text("Insert or delete columns and rows, mark the primary key, or remove the table");
            if let Some(act) = table_act {
                self.do_table(ui.ctx(), act);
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
                .on_hover_text(format!(
                    "Link the selected column to a column in another table, e.g. a foreign key ({m} L)"
                ))
                .clicked()
            {
                self.connect(ui.ctx());
                acted = true;
            }
            let ends = self.sheet.link_ends_in(&self.selection());
            let all_many = !ends.is_empty() && ends.iter().all(|&e| self.sheet.is_many(e));
            let (mut many, mut unlink) = (false, false);
            ui.add_enabled_ui(!ends.is_empty(), |ui| {
                ui.menu_button("Links", |ui| {
                    ui.set_min_width(230.0);
                    if ui
                        .add(Button::new("Many on this side").selected(all_many))
                        .on_hover_text("Each row at the other end can have many rows here: the line ends in a crow's foot at the selected columns")
                        .clicked()
                    {
                        many = true;
                        ui.close();
                    }
                    if ui.button("Remove links").on_hover_text("Remove the lines attached to the selected columns").clicked() {
                        unlink = true;
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Change or remove the lines attached to the selected columns")
                .on_disabled_hover_text("Select a column that has a line attached");
            });
            if many {
                self.toggle_many();
                acted = true;
            }
            if unlink {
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
            separator(ui, pal);

            // Export and Copy Mermaid share one menu to keep the toolbar on one line.
            let mut export_xlsx = false;
            let mut mermaid = false;
            let mut toggle_preview = false;
            let preview = self.preview;
            let (mut png, mut svg, mut copy_image, mut copy_sql) = (false, false, false, false);
            ui.scope(|ui| {
                let w = &mut ui.visuals_mut().widgets;
                for v in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                    v.weak_bg_fill = pal.accent;
                    v.bg_fill = pal.accent;
                    v.fg_stroke.color = pal.on_accent;
                }
                ui.menu_button(RichText::new("Export…").family(bold_family()).color(pal.on_accent), |ui| {
                    ui.reset_style();
                    ui.set_min_width(260.0);
                    if ui
                        .button("Image (.png)…")
                        .on_hover_text("A picture of the napkin: tables, text and lines, without the grid")
                        .clicked()
                    {
                        png = true;
                        ui.close();
                    }
                    if ui.button("Image (.svg)…").on_hover_text("The same picture as a drawing that stays sharp at any size").clicked() {
                        svg = true;
                        ui.close();
                    }
                    if ui
                        .button("Copy as image")
                        .on_hover_text("Puts the picture on the clipboard, to paste into a document, chat or slide")
                        .clicked()
                    {
                        copy_image = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add(Button::new("Excel file (.xlsx)…").shortcut_text(format!("{m} E")))
                        .on_hover_text("With the bold text, table colours and column widths")
                        .clicked()
                    {
                        export_xlsx = true;
                        ui.close();
                    }
                    if ui
                        .add(Button::new("Copy as Mermaid diagram").shortcut_text(format!("{m} Shift M")))
                        .on_hover_text("The tables, their columns and connections as a Mermaid diagram, to paste into GitHub, GitLab, Notion or docs")
                        .clicked()
                    {
                        mermaid = true;
                        ui.close();
                    }
                    if ui
                        .add(Button::new("Mermaid preview").selected(preview).shortcut_text(format!("{m} Shift P")))
                        .on_hover_text("Show or hide the Mermaid diagram text beside the grid, updated as you work")
                        .clicked()
                    {
                        toggle_preview = true;
                        ui.close();
                    }
                    if ui
                        .button("Copy as SQL")
                        .on_hover_text("The tables as CREATE TABLE statements, with primary and foreign keys. A column's type is what follows a colon in its header (email: text), else it is guessed from the example rows.")
                        .clicked()
                    {
                        copy_sql = true;
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Export as an image or to Excel, or copy as SQL or a Mermaid diagram");
            });
            if png || svg {
                self.export_image(ui.ctx(), if svg { "svg" } else { "png" });
                acted = true;
            }
            if copy_image {
                self.copy_image(ui.ctx());
                acted = true;
            }
            if copy_sql {
                self.copy_sql(ui.ctx());
                acted = true;
            }
            if export_xlsx {
                self.export(ui.ctx());
                acted = true;
            }
            if mermaid {
                self.copy_mermaid(ui.ctx());
                acted = true;
            }
            if toggle_preview {
                self.set_preview(!self.preview);
                acted = true;
            }
        });
        if acted && self.edit.is_none() {
            focus_grid(ui.ctx());
        }
    }

    /// The pane on the right: the Mermaid diagram for the tables as
    /// sketched, drawn, or as the text that is copied.
    fn preview_pane(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let (text, tables, _) = to_mermaid(&self.sheet);
        let (mut copy, mut close) = (false, false);
        ui.horizontal(|ui| {
            for (label, text_view) in [("Diagram", false), ("Text", true)] {
                let on = self.preview_text == text_view;
                let button = Button::new(RichText::new(label).color(if on { pal.on_accent } else { pal.fg }))
                    .fill(if on { pal.accent } else { Color32::TRANSPARENT });
                if ui.add(button).clicked() {
                    self.preview_text = text_view;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui
                    .add(Button::new("✕").frame(false))
                    .on_hover_text(format!("Hide the preview ({} Shift P, or Export → Mermaid preview)", self.mod_key))
                    .clicked();
                copy = ui
                    .add_enabled(tables > 0, Button::new("Copy as Mermaid"))
                    .on_hover_text("Copy the Mermaid text to paste into GitHub, GitLab, Notion or docs")
                    .clicked();
            });
        });
        ui.add_space(6.0);
        let drawn = !self.preview_text;
        Frame::new()
            .fill(if drawn && tables > 0 { Color32::WHITE } else { pal.cell })
            .stroke(Stroke::new(1.0_f32, pal.line))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(if drawn && tables > 0 { 0 } else { 10 }))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                let width = ui.available_width();
                ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    if tables == 0 {
                        ui.label(RichText::new("Make a table and its Mermaid diagram shows up here.").color(pal.muted));
                    } else if drawn {
                        draw_diagram(ui, &to_model(&self.sheet), width);
                    } else {
                        ui.add(
                            egui::Label::new(RichText::new(text).monospace().size(12.5).color(pal.fg))
                                .wrap_mode(egui::TextWrapMode::Extend)
                                .selectable(true),
                        );
                    }
                });
            });
        if copy {
            self.copy_mermaid(ui.ctx());
        }
        if close {
            self.set_preview(false);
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
            if let Some(note) = self.note.take() {
                self.flash = Some((note, now + 4.0));
            }
            if let Some(from) = self.connect_from {
                ui.label(
                    RichText::new(format!("Click the column to connect {} to. Esc cancels.", self.column_label(from)))
                        .color(pal.accent),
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
                ui.label(RichText::new(label).color(pal.fg).size(12.0))
                    .on_hover_text(self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("F2 edit · {m} B bold · {m} K key · {m} L connect · {m} + scroll zoom"))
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
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        let pal = Palette::get(ctx.theme() == Theme::Dark);
        if self.pending.is_none() {
            self.handle_input(ctx);
            self.handle_zoom_gesture(ctx);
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
            "{}{} — {APP_NAME} {}",
            self.file_name(),
            if self.path.is_some() && !self.autosave && self.unsaved() { " •" } else { "" },
            update::CURRENT
        );
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        if *self.update.lock().unwrap() != UpdateState::Idle {
            egui::Panel::top("update")
                .frame(Frame::new().fill(pal.head).inner_margin(Margin { left: 14, right: 14, top: 7, bottom: 7 }))
                .show_separator_line(false)
                .show(root, |ui| self.update_bar(ui, &pal));
        }

        egui::Panel::top("toolbar")
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 8 }))
            .show_separator_line(false)
            .show(root, |ui| self.toolbar(ui, &pal));

        egui::Panel::bottom("status")
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 6, bottom: 8 }))
            .show_separator_line(false)
            .show(root, |ui| self.status_bar(ui, &pal));

        if self.preview {
            egui::Panel::right("preview")
                .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 0, right: 14, top: 0, bottom: 0 }))
                .show_separator_line(false)
                .resizable(true)
                .default_size(380.0)
                .min_size(220.0)
                .show(root, |ui| self.preview_pane(ui, &pal));
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 0, bottom: 0 }))
            .show(root, |ui| {
                Frame::new()
                    .fill(pal.cell)
                    .stroke(Stroke::new(1.0_f32, pal.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(1))
                    .show(ui, |ui| self.grid(ui, &pal));
            });

        self.unsaved_dialog(ctx, &pal);
    }

    fn on_exit(&mut self) {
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
        // After an update: start the new version, which reopens this work.
        if self.relaunch {
            update::relaunch(&self.update_method, self.path.as_deref());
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
    add(&mut fonts, "plex", image::FONT_REGULAR);
    add(&mut fonts, "plex-bold", image::FONT_BOLD);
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
