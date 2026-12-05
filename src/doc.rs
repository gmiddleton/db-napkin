//! Saving and opening napkins, plus the settings and the session that let
//! Napkin reopen where you left off.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::sheet::{Link, Pos, Rect, Sheet, Table, COLS, ROWS, TABLE_COLORS};

pub const EXTENSION: &str = "napkin";
/// Version 2 added primary keys and "many" ends. A napkin that uses neither
/// is still written as version 1, so older versions of Napkin can open it.
const FORMAT_VERSION: u32 = 2;

/// A napkin as stored on disk (JSON).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct DocFile {
    /// File format version.
    pub napkin: u32,
    #[serde(default)]
    pub cells: Vec<(usize, usize, String)>,
    #[serde(default)]
    pub bold: Vec<(usize, usize)>,
    #[serde(default)]
    pub tables: Vec<TableFile>,
    #[serde(default)]
    pub links: Vec<[(usize, usize); 2]>,
    /// For each line, whether its two ends are "many" ends. Empty when none are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub many: Vec<[bool; 2]>,
    /// Header cells of primary key columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<(usize, usize)>,
    #[serde(default)]
    pub col_widths: Vec<f32>,
    #[serde(default)]
    pub zoom: Option<f32>,
    #[serde(default)]
    pub next_color: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TableFile {
    pub r1: usize,
    pub c1: usize,
    pub r2: usize,
    pub c2: usize,
    pub color: usize,
}

/// Everything that makes up an open napkin.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub sheet: Sheet,
    pub col_widths: Vec<f32>,
    pub zoom: f32,
}

fn in_sheet((r, c): Pos) -> bool {
    r < ROWS && c < COLS
}

impl Doc {
    pub fn to_file(&self) -> DocFile {
        let mut cells: Vec<_> = self.sheet.cells.iter().map(|(&(r, c), v)| (r, c, v.clone())).collect();
        cells.sort();
        let mut bold: Vec<_> = self.sheet.bold.iter().copied().collect();
        bold.sort();
        let mut keys: Vec<_> = self.sheet.keys.iter().copied().filter(|&p| self.sheet.is_key(p)).collect();
        keys.sort();
        let many: Vec<[bool; 2]> = if self.sheet.links.iter().any(|l| l.many != (false, false)) {
            self.sheet.links.iter().map(|l| [l.many.0, l.many.1]).collect()
        } else {
            Vec::new()
        };
        DocFile {
            napkin: if keys.is_empty() && many.is_empty() { 1 } else { FORMAT_VERSION },
            cells,
            bold,
            tables: self
                .sheet
                .tables
                .iter()
                .map(|t| TableFile { r1: t.rect.r1, c1: t.rect.c1, r2: t.rect.r2, c2: t.rect.c2, color: t.color })
                .collect(),
            links: self.sheet.links.iter().map(|l| [l.a, l.b]).collect(),
            many,
            keys,
            col_widths: self.col_widths.clone(),
            zoom: Some(self.zoom),
            next_color: self.sheet.next_color,
        }
    }

    /// Builds a napkin from a file, dropping anything outside the sheet.
    pub fn from_file(f: DocFile, default_col_width: f32) -> Doc {
        let mut sheet = Sheet::default();
        for (r, c, v) in f.cells {
            if in_sheet((r, c)) {
                sheet.set((r, c), &v);
            }
        }
        sheet.bold = f.bold.into_iter().filter(|&p| in_sheet(p)).collect();
        sheet.tables = f
            .tables
            .into_iter()
            .filter(|t| t.r1 <= t.r2 && t.c1 <= t.c2 && in_sheet((t.r2, t.c2)))
            .map(|t| Table { rect: Rect { r1: t.r1, c1: t.c1, r2: t.r2, c2: t.c2 }, color: t.color % TABLE_COLORS.len() })
            .collect();
        let many = f.many;
        sheet.links = f
            .links
            .into_iter()
            .enumerate()
            .filter(|(_, [a, b])| in_sheet(*a) && in_sheet(*b) && a != b)
            .map(|(i, [a, b])| Link { a, b, many: many.get(i).map_or((false, false), |m| (m[0], m[1])) })
            .collect();
        sheet.keys = f.keys.into_iter().filter(|&p| sheet.is_header(p)).collect();
        sheet.next_color = f.next_color;
        let mut col_widths: Vec<f32> =
            f.col_widths.into_iter().map(|w| if w.is_finite() { w.clamp(36.0, 2000.0) } else { default_col_width }).collect();
        col_widths.resize(COLS, default_col_width);
        let zoom = f.zoom.filter(|z| z.is_finite()).unwrap_or(1.0).clamp(0.5, 3.0);
        Doc { sheet, col_widths, zoom }
    }
}

/// Writes via a temporary file, so a crash mid-save never leaves a half-written napkin.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".saving");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

pub fn save(doc: &Doc, path: &Path) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(&doc.to_file()).map_err(io::Error::other)?;
    write_atomic(path, &json)
}

pub fn load(path: &Path, default_col_width: f32) -> Result<Doc, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let file: DocFile = serde_json::from_slice(&bytes).map_err(|_| "it isn't a napkin file".to_string())?;
    if file.napkin > FORMAT_VERSION {
        return Err("it was saved by a newer version of Napkin".to_string());
    }
    Ok(Doc::from_file(file, default_col_width))
}

// ---------- Settings and session ----------

fn data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("db-napkin"))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    #[serde(default = "yes")]
    pub autosave: bool,
    /// Look for a newer release on startup.
    #[serde(default = "yes")]
    pub check_updates: bool,
    /// Napkins opened or saved lately, newest first, for the Recent menu.
    #[serde(default)]
    pub recent: Vec<PathBuf>,
    /// Show the Mermaid preview pane beside the grid.
    #[serde(default = "yes")]
    pub preview: bool,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings { autosave: true, check_updates: true, recent: Vec::new(), preview: true }
    }
}

impl Settings {
    pub fn load() -> Settings {
        data_dir()
            .and_then(|d| fs::read(d.join("settings.json")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let (Some(d), Ok(json)) = (data_dir(), serde_json::to_vec_pretty(self)) {
            let _ = write_atomic(&d.join("settings.json"), &json);
        }
    }
}

/// What to reopen next time: the last file, or the unsaved napkin itself.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Session {
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub untitled: Option<DocFile>,
}

impl Session {
    pub fn load() -> Session {
        data_dir()
            .and_then(|d| fs::read(d.join("session.json")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let (Some(d), Ok(json)) = (data_dir(), serde_json::to_vec(self)) {
            let _ = write_atomic(&d.join("session.json"), &json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_a_file() {
        let mut sheet = Sheet::default();
        sheet.set((1, 1), "users");
        sheet.set((2, 1), "id");
        sheet.bold.insert((1, 1));
        sheet.make_table(Rect { r1: 2, c1: 1, r2: 4, c2: 3 });
        sheet.add_link((2, 1), (9, 5));
        assert_eq!(Doc { sheet: sheet.clone(), col_widths: vec![], zoom: 1.0 }.to_file().napkin, 1);
        sheet.links[0].many = (false, true);
        sheet.set_keys(&[(2, 1)], true);
        let mut col_widths = vec![120.0; COLS];
        col_widths[1] = 180.0;
        let doc = Doc { sheet, col_widths, zoom: 1.25 };

        let path = std::env::temp_dir().join(format!("napkin-test-{}.napkin", std::process::id()));
        save(&doc, &path).unwrap();
        let back = load(&path, 120.0).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(back, doc);
        assert_eq!(doc.to_file().napkin, 2);
    }

    #[test]
    fn the_example_napkin_opens() {
        let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/examples/star-schema.napkin"));
        let doc = load(path, 120.0).unwrap();
        assert_eq!(doc.sheet.tables.len(), 5);
        assert_eq!(doc.sheet.links.len(), 4);
        assert_eq!(doc.sheet.get((9, 3)), "sale_id");
    }

    #[test]
    fn rejects_other_files_and_drops_out_of_range_data() {
        let path = std::env::temp_dir().join(format!("napkin-bad-{}.napkin", std::process::id()));
        std::fs::write(&path, b"not json").unwrap();
        assert!(load(&path, 120.0).is_err());
        std::fs::write(
            &path,
            br#"{"napkin":1,"cells":[[0,0,"ok"],[999,0,"gone"]],"links":[[[0,0],[0,0]],[[0,0],[1,1]]],"col_widths":[50]}"#,
        )
        .unwrap();
        let doc = load(&path, 120.0).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(doc.sheet.cells.len(), 1);
        assert_eq!(doc.sheet.links, vec![Link::new((0, 0), (1, 1))]);
        assert_eq!(doc.col_widths.len(), COLS);
        assert_eq!(doc.col_widths[0], 50.0);
        assert_eq!(doc.zoom, 1.0);
    }
}
