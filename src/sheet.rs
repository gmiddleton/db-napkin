//! The sheet's contents: cell text, bold cells and tables. No UI here.

use std::collections::{HashMap, HashSet};

pub const ROWS: usize = 200;
pub const COLS: usize = 26;

/// (row, column), both zero-based.
pub type Pos = (usize, usize);

/// Header colours for tables, cycled as tables are made.
pub const TABLE_COLORS: [[u8; 3]; 5] = [
    [0x1f, 0x7a, 0x6d], // teal
    [0x2f, 0x5f, 0xb3], // blue
    [0xb0, 0x65, 0x0f], // amber
    [0x8a, 0x3f, 0x7a], // plum
    [0x56, 0x60, 0x6b], // slate
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub r1: usize,
    pub c1: usize,
    pub r2: usize,
    pub c2: usize,
}

impl Rect {
    pub fn from_corners(a: Pos, b: Pos) -> Self {
        Rect { r1: a.0.min(b.0), c1: a.1.min(b.1), r2: a.0.max(b.0), c2: a.1.max(b.1) }
    }
    pub fn contains(&self, (r, c): Pos) -> bool {
        r >= self.r1 && r <= self.r2 && c >= self.c1 && c <= self.c2
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.r1 <= o.r2 && o.r1 <= self.r2 && self.c1 <= o.c2 && o.c1 <= self.c2
    }
    pub fn is_single(&self) -> bool {
        self.r1 == self.r2 && self.c1 == self.c2
    }
    pub fn rows(&self) -> usize {
        self.r2 - self.r1 + 1
    }
    pub fn cols(&self) -> usize {
        self.c2 - self.c1 + 1
    }
    pub fn positions(&self) -> impl Iterator<Item = Pos> + '_ {
        (self.r1..=self.r2).flat_map(move |r| (self.c1..=self.c2).map(move |c| (r, c)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub rect: Rect,
    /// Index into [`TABLE_COLORS`].
    pub color: usize,
}

/// A line between two cells, e.g. a foreign key and the column it references.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub a: Pos,
    pub b: Pos,
    /// Whether the `a` and `b` ends are "many" ends, drawn as a crow's foot.
    pub many: (bool, bool),
}

impl Link {
    pub fn new(a: Pos, b: Pos) -> Self {
        Link { a, b, many: (false, false) }
    }

    /// True if this line joins `a` and `b`, either way round.
    pub fn joins(&self, a: Pos, b: Pos) -> bool {
        (self.a == a && self.b == b) || (self.a == b && self.b == a)
    }
}

/// What Copy takes from the sheet, so that pasting inside Napkin brings the
/// bold, the table colours and the connections along with the text.
/// Positions are relative to the top-left corner of the copied range.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// The tab-separated text that went on the system clipboard.
    pub text: String,
    pub bold: Vec<Pos>,
    pub keys: Vec<Pos>,
    pub tables: Vec<Table>,
    pub links: Vec<Link>,
}

impl Clip {
    /// True if `text` (as it came back from the clipboard) is this clip's text.
    pub fn matches(&self, text: &str) -> bool {
        let norm = |t: &str| t.replace('\r', "").trim_end_matches('\n').to_string();
        norm(text) == norm(&self.text)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub cells: HashMap<Pos, String>,
    pub bold: HashSet<Pos>,
    pub tables: Vec<Table>,
    /// Header cells of the columns marked as (part of) their table's primary key.
    pub keys: HashSet<Pos>,
    /// Lines between two cells, e.g. a foreign key to the column it references.
    pub links: Vec<Link>,
    pub next_color: usize,
}

impl Sheet {
    pub fn get(&self, p: Pos) -> &str {
        self.cells.get(&p).map(String::as_str).unwrap_or("")
    }

    pub fn set(&mut self, p: Pos, value: &str) {
        if value.is_empty() {
            self.cells.remove(&p);
        } else {
            self.cells.insert(p, value.to_string());
        }
    }

    pub fn is_bold(&self, p: Pos) -> bool {
        self.bold.contains(&p)
    }

    pub fn table_index_at(&self, p: Pos) -> Option<usize> {
        self.tables.iter().rposition(|t| t.rect.contains(p))
    }

    pub fn table_at(&self, p: Pos) -> Option<&Table> {
        self.table_index_at(p).map(|i| &self.tables[i])
    }

    /// The header cell of the table column `p` is in, if it is in a table.
    pub fn column_header(&self, p: Pos) -> Option<Pos> {
        self.table_at(p).map(|t| (t.rect.r1, p.1))
    }

    /// The whole table column `p` is in, header to last row; just `p`
    /// when it is outside a table.
    pub fn column_rect(&self, p: Pos) -> Rect {
        match self.table_at(p) {
            Some(t) => Rect { r1: t.rect.r1, c1: p.1, r2: t.rect.r2, c2: p.1 },
            None => Rect { r1: p.0, c1: p.1, r2: p.0, c2: p.1 },
        }
    }

    /// True for the first row of a table, which is drawn as its header.
    pub fn is_header(&self, p: Pos) -> bool {
        self.table_at(p).is_some_and(|t| t.rect.r1 == p.0)
    }

    /// True for a column header marked as a primary key.
    pub fn is_key(&self, p: Pos) -> bool {
        self.keys.contains(&p) && self.is_header(p)
    }

    /// The header cells of the table columns that `r` touches.
    pub fn headers_in(&self, r: &Rect) -> Vec<Pos> {
        let mut out = Vec::new();
        for t in self.tables.iter().filter(|t| t.rect.intersects(r)) {
            out.extend((t.rect.c1.max(r.c1)..=t.rect.c2.min(r.c2)).map(|c| (t.rect.r1, c)));
        }
        out
    }

    /// Marks or unmarks column headers as primary keys.
    pub fn set_keys(&mut self, headers: &[Pos], on: bool) {
        for &p in headers {
            if on && self.is_header(p) {
                self.keys.insert(p);
            } else {
                self.keys.remove(&p);
            }
        }
    }

    /// Writes a data type after a colon in the named column headers
    /// ("email" becomes "email: text"), or removes it when `ty` is None.
    /// Headers with no name are left alone.
    pub fn set_column_type(&mut self, headers: &[Pos], ty: Option<&str>) {
        for &p in headers {
            let text = self.get(p).to_string();
            let name = crate::names::split_header(&text).0.trim_end_matches(':').trim();
            if name.is_empty() {
                continue;
            }
            let new = match ty {
                Some(t) => format!("{name}: {t}"),
                None => name.to_string(),
            };
            self.set(p, &new);
        }
    }

    /// Drops key marks that are no longer on a column header.
    fn prune_keys(&mut self) {
        let stale: Vec<Pos> = self.keys.iter().copied().filter(|&p| !self.is_header(p)).collect();
        for p in stale {
            self.keys.remove(&p);
        }
    }

    /// The line ends attached to the columns that `r` touches, as
    /// (line number, true for its `b` end).
    pub fn link_ends_in(&self, r: &Rect) -> Vec<(usize, bool)> {
        let mut out = Vec::new();
        for (i, l) in self.links.iter().enumerate() {
            if self.column_rect(l.a).intersects(r) {
                out.push((i, false));
            }
            if self.column_rect(l.b).intersects(r) {
                out.push((i, true));
            }
        }
        out
    }

    pub fn is_many(&self, (i, b_end): (usize, bool)) -> bool {
        let m = self.links[i].many;
        if b_end { m.1 } else { m.0 }
    }

    pub fn set_many(&mut self, ends: &[(usize, bool)], on: bool) {
        for &(i, b_end) in ends {
            let m = &mut self.links[i].many;
            *(if b_end { &mut m.1 } else { &mut m.0 }) = on;
        }
    }

    /// Which end of a line is the foreign key and which the column it
    /// refers to, as (foreign key, referenced). A "many" end is the foreign
    /// key; otherwise a primary key is what is referred to; otherwise the
    /// line runs from the column it was drawn from.
    pub fn link_direction(&self, l: &Link) -> (Pos, Pos) {
        let header = |p: Pos| self.column_header(p).unwrap_or(p);
        let (a, b) = (header(l.a), header(l.b));
        match l.many {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ if self.is_key(a) && !self.is_key(b) => (b, a),
            _ => (a, b),
        }
    }

    pub fn all_bold(&self, r: &Rect) -> bool {
        r.positions().all(|p| self.bold.contains(&p))
    }

    pub fn set_bold(&mut self, r: &Rect, on: bool) {
        for p in r.positions() {
            if on {
                self.bold.insert(p);
            } else {
                self.bold.remove(&p);
            }
        }
    }

    pub fn has_text(&self, r: &Rect) -> bool {
        r.positions().any(|p| self.cells.contains_key(&p))
    }

    pub fn clear_text(&mut self, r: &Rect) {
        for p in r.positions() {
            self.cells.remove(&p);
        }
    }

    /// The tables selected whole by `r`: every cell of the table and, if
    /// it has one, its name in the row above.
    pub fn tables_within(&self, r: &Rect) -> impl Iterator<Item = usize> + '_ {
        let r = *r;
        (0..self.tables.len()).filter(move |&i| {
            let b = self.table_block(i);
            r.contains((b.r1, b.c1)) && r.contains((b.r2, b.c2))
        })
    }

    /// What Delete does to the range `r`: clears its text and removes every
    /// table it selects whole (see [`Sheet::tables_within`]), with that
    /// table's connections. Returns false
    /// if there was nothing to delete.
    pub fn delete_range(&mut self, r: &Rect) -> bool {
        let gone: Vec<Rect> = self.tables_within(r).map(|i| self.tables[i].rect).collect();
        if gone.is_empty() && !self.has_text(r) {
            return false;
        }
        self.clear_text(r);
        self.tables.retain(|t| !gone.contains(&t.rect));
        self.links.retain(|l| !gone.iter().any(|t| t.contains(l.a) || t.contains(l.b)));
        self.prune_keys();
        true
    }

    /// Copies the range `r`: its text, bold, the parts of tables whose
    /// header row it includes, and the connections between those.
    pub fn copy_clip(&self, r: &Rect) -> Clip {
        let rel = |(row, c): Pos| (row - r.r1, c - r.c1);
        let mut bold: Vec<Pos> = self.bold.iter().copied().filter(|p| r.contains(*p)).map(rel).collect();
        bold.sort();
        let tables = self
            .tables
            .iter()
            .filter(|t| t.rect.intersects(r) && t.rect.r1 >= r.r1 && t.rect.r1 <= r.r2)
            .map(|t| {
                let part = Rect {
                    r1: t.rect.r1,
                    c1: t.rect.c1.max(r.c1),
                    r2: t.rect.r2.min(r.r2),
                    c2: t.rect.c2.min(r.c2),
                };
                let (r1, c1) = rel((part.r1, part.c1));
                let (r2, c2) = rel((part.r2, part.c2));
                Table { rect: Rect { r1, c1, r2, c2 }, color: t.color }
            })
            .collect();
        let links = self
            .links
            .iter()
            .filter(|l| r.contains(l.a) && r.contains(l.b))
            .map(|l| Link { a: rel(l.a), b: rel(l.b), many: l.many })
            .collect();
        let mut keys: Vec<Pos> = self.keys.iter().copied().filter(|&p| r.contains(p) && self.is_key(p)).map(rel).collect();
        keys.sort();
        Clip { text: self.to_tsv(r), bold, keys, tables, links }
    }

    /// Pastes a clip with its top-left corner at `at`. Tables that would
    /// run off the sheet or overlap a table already there come in as plain
    /// text. Returns the range written, clipped to the sheet.
    pub fn paste_clip(&mut self, at: Pos, clip: &Clip) -> Option<Rect> {
        let area = self.paste_tsv(at, &clip.text)?;
        let to = |(r, c): Pos| (r + at.0, c + at.1);
        for p in area.positions() {
            self.bold.remove(&p);
            self.keys.remove(&p);
        }
        self.bold.extend(clip.bold.iter().map(|&p| to(p)).filter(|&p| area.contains(p)));
        for t in &clip.tables {
            let (r1, c1) = to((t.rect.r1, t.rect.c1));
            let (r2, c2) = to((t.rect.r2, t.rect.c2));
            let rect = Rect { r1, c1, r2, c2 };
            let fits = area.contains((r1, c1)) && area.contains((r2, c2));
            if fits && !self.tables.iter().any(|o| o.rect.intersects(&rect)) {
                self.tables.push(Table { rect, color: t.color });
            }
        }
        for l in &clip.links {
            let (a, b) = (to(l.a), to(l.b));
            if self.is_header(a) && self.is_header(b) && self.add_link(a, b) {
                self.links.last_mut().unwrap().many = l.many;
            }
        }
        self.keys.extend(clip.keys.iter().map(|&p| to(p)).filter(|&p| area.contains(p)));
        self.prune_keys();
        Some(area)
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.bold.is_empty() && self.tables.is_empty() && self.links.is_empty() && self.keys.is_empty()
    }

    fn any_text_in(&self, r1: isize, r2: isize, c1: isize, c2: isize) -> bool {
        let r1 = r1.max(0) as usize;
        let c1 = c1.max(0) as usize;
        let r2 = (r2.max(-1) as isize).min(ROWS as isize - 1);
        let c2 = (c2.max(-1) as isize).min(COLS as isize - 1);
        if r2 < r1 as isize || c2 < c1 as isize {
            return false;
        }
        let (r2, c2) = (r2 as usize, c2 as usize);
        (r1..=r2).any(|r| (c1..=c2).any(|c| self.cells.contains_key(&(r, c))))
    }

    /// The block of filled cells around `p`, like a spreadsheet's "current region".
    pub fn current_region(&self, p: Pos) -> Rect {
        let mut b = Rect { r1: p.0, c1: p.1, r2: p.0, c2: p.1 };
        loop {
            let (r1, c1, r2, c2) = (b.r1 as isize, b.c1 as isize, b.r2 as isize, b.c2 as isize);
            let mut grew = false;
            if b.r1 > 0 && self.any_text_in(r1 - 1, r1 - 1, c1 - 1, c2 + 1) {
                b.r1 -= 1;
                grew = true;
            }
            if b.r2 < ROWS - 1 && self.any_text_in(r2 + 1, r2 + 1, c1 - 1, c2 + 1) {
                b.r2 += 1;
                grew = true;
            }
            if b.c1 > 0 && self.any_text_in(r1 - 1, r2 + 1, c1 - 1, c1 - 1) {
                b.c1 -= 1;
                grew = true;
            }
            if b.c2 < COLS - 1 && self.any_text_in(r1 - 1, r2 + 1, c2 + 1, c2 + 1) {
                b.c2 += 1;
                grew = true;
            }
            if !grew {
                return b;
            }
        }
    }

    /// Turns `r` into a table, replacing any table it overlaps.
    pub fn make_table(&mut self, r: Rect) {
        self.tables.retain(|t| !t.rect.intersects(&r));
        // New tables start on blue (index 1) and cycle from there. The order
        // of TABLE_COLORS stays fixed because saved napkins store the index.
        self.tables.push(Table { rect: r, color: (self.next_color + 1) % TABLE_COLORS.len() });
        self.next_color += 1;
        self.prune_keys();
    }

    /// Removes the table under `p`. Returns false if there was none.
    pub fn remove_table_at(&mut self, p: Pos) -> bool {
        match self.table_index_at(p) {
            Some(i) => {
                self.tables.remove(i);
                self.prune_keys();
                true
            }
            None => false,
        }
    }

    /// Adds a line between two cells. Returns false for a cell linked to
    /// itself or a pair that is already linked (either way round).
    pub fn add_link(&mut self, a: Pos, b: Pos) -> bool {
        if a == b || self.links.iter().any(|l| l.joins(a, b)) {
            return false;
        }
        self.links.push(Link::new(a, b));
        true
    }

    /// Moves what is in every cell that `to` gives a new place: its text,
    /// bold, key mark and any line ends. Nothing else is touched, so the
    /// places moved to should be empty or be moving too.
    fn relocate(&mut self, to: impl Fn(Pos) -> Option<Pos>) {
        let moved: Vec<(Pos, Pos, String)> =
            self.cells.iter().filter_map(|(p, v)| to(*p).map(|n| (*p, n, v.clone()))).collect();
        for (p, _, _) in &moved {
            self.cells.remove(p);
        }
        for (_, n, v) in moved {
            self.cells.insert(n, v);
        }
        for set in [&mut self.bold, &mut self.keys] {
            let moved: Vec<(Pos, Pos)> = set.iter().filter_map(|p| to(*p).map(|n| (*p, n))).collect();
            for (p, _) in &moved {
                set.remove(p);
            }
            set.extend(moved.into_iter().map(|(_, n)| n));
        }
        for l in &mut self.links {
            l.a = to(l.a).unwrap_or(l.a);
            l.b = to(l.b).unwrap_or(l.b);
        }
    }

    /// True if nothing is in `strip` that table `i` could not grow over:
    /// no text, and no other table or table name.
    fn room_for(&self, i: usize, strip: &Rect) -> bool {
        !self.cells.keys().any(|p| strip.contains(*p)) && !self.other_table_in(i, strip)
    }

    fn other_table_in(&self, i: usize, r: &Rect) -> bool {
        (0..self.tables.len()).any(|j| j != i && self.table_block(j).intersects(r))
    }

    /// Typing next to a table extends it: if `p` is just right of a table
    /// or just below it, the table grows by that column or row. Returns
    /// true if a table grew.
    pub fn grow_table_to(&mut self, p: Pos) -> bool {
        if self.table_at(p).is_some() {
            return false;
        }
        for i in 0..self.tables.len() {
            let t = self.tables[i].rect;
            let grown = if p.1 == t.c2 + 1 && p.0 >= t.r1 && p.0 <= t.r2 {
                Rect { c2: p.1, ..t }
            } else if p.0 == t.r2 + 1 && p.1 >= t.c1 && p.1 <= t.c2 {
                Rect { r2: p.0, ..t }
            } else {
                continue;
            };
            if !self.other_table_in(i, &grown) {
                self.tables[i].rect = grown;
                return true;
            }
        }
        false
    }

    /// Inserts `n` empty columns into table `i` in front of sheet column
    /// `at`; the columns from there on move right and the table widens.
    pub fn insert_table_cols(&mut self, i: usize, at: usize, n: usize) -> Result<(), &'static str> {
        let t = self.tables[i].rect;
        if t.c2 + n >= COLS {
            return Err("There is no room: the table would go off the edge of the sheet.");
        }
        if !self.room_for(i, &Rect { c1: t.c2 + 1, c2: t.c2 + n, ..t }) {
            return Err("Something is in the way to the right of the table. Move it or the table first.");
        }
        let at = at.clamp(t.c1, t.c2 + 1);
        self.relocate(|(r, c)| (t.contains((r, c)) && c >= at).then_some((r, c + n)));
        self.tables[i].rect.c2 += n;
        Ok(())
    }

    /// Inserts `n` empty rows into table `i` above sheet row `at`; the rows
    /// from there on move down and the table gets longer. The header row
    /// stays on top, so the earliest place is just under it.
    pub fn insert_table_rows(&mut self, i: usize, at: usize, n: usize) -> Result<(), &'static str> {
        let t = self.tables[i].rect;
        if t.r2 + n >= ROWS {
            return Err("There is no room: the table would go off the edge of the sheet.");
        }
        if !self.room_for(i, &Rect { r1: t.r2 + 1, r2: t.r2 + n, ..t }) {
            return Err("Something is in the way below the table. Move it or the table first.");
        }
        let at = at.clamp(t.r1 + 1, t.r2 + 1);
        self.relocate(|(r, c)| (t.contains((r, c)) && r >= at).then_some((r + n, c)));
        self.tables[i].rect.r2 += n;
        Ok(())
    }

    /// Removes table `i` and everything in it: text, bold, keys and lines.
    fn remove_table_and_contents(&mut self, i: usize) {
        let t = self.tables.remove(i).rect;
        self.clear_text(&t);
        self.bold.retain(|p| !t.contains(*p));
        self.links.retain(|l| !t.contains(l.a) && !t.contains(l.b));
        self.prune_keys();
    }

    /// Deletes sheet columns `from..=to` from table `i`, with their lines;
    /// the columns after them move left. Deleting every column removes the
    /// table. Returns true if the table is gone.
    pub fn delete_table_cols(&mut self, i: usize, from: usize, to: usize) -> bool {
        let t = self.tables[i].rect;
        let (from, to) = (from.max(t.c1), to.min(t.c2));
        if from > to {
            return false;
        }
        if from == t.c1 && to == t.c2 {
            self.remove_table_and_contents(i);
            return true;
        }
        let gone = Rect { c1: from, c2: to, ..t };
        self.clear_text(&gone);
        self.bold.retain(|p| !gone.contains(*p));
        self.keys.retain(|p| !gone.contains(*p));
        self.links.retain(|l| !gone.contains(l.a) && !gone.contains(l.b));
        let n = to - from + 1;
        self.relocate(|(r, c)| (t.contains((r, c)) && c > to).then(|| (r, c - n)));
        self.tables[i].rect.c2 -= n;
        false
    }

    /// Deletes sheet rows `from..=to` from table `i`; the rows after them
    /// move up. Lines and keys belong to columns, so they stay, even when
    /// the header row goes and the next row takes its place. Deleting every
    /// row removes the table. Returns true if the table is gone.
    pub fn delete_table_rows(&mut self, i: usize, from: usize, to: usize) -> bool {
        let t = self.tables[i].rect;
        let (from, to) = (from.max(t.r1), to.min(t.r2));
        if from > to {
            return false;
        }
        if from == t.r1 && to == t.r2 {
            self.remove_table_and_contents(i);
            return true;
        }
        // Lines attach to columns: hold them on the header row while rows move.
        for l in &mut self.links {
            for end in [&mut l.a, &mut l.b] {
                if t.contains(*end) {
                    end.0 = t.r1;
                }
            }
        }
        let gone = Rect { r1: from, r2: to, ..t };
        self.clear_text(&gone);
        self.bold.retain(|p| !gone.contains(*p));
        let n = to - from + 1;
        self.relocate(|(r, c)| (t.contains((r, c)) && r > to).then(|| (r - n, c)));
        self.tables[i].rect.r2 -= n;
        false
    }

    /// The cells that move with table `i`: the table itself plus its name,
    /// if one is written in the row above it.
    pub fn table_block(&self, i: usize) -> Rect {
        let t = self.tables[i].rect;
        let named = t.r1 > 0 && (t.c1..=t.c2).any(|c| self.cells.contains_key(&(t.r1 - 1, c)));
        Rect { r1: if named { t.r1 - 1 } else { t.r1 }, ..t }
    }

    /// Where table `i` would land if moved by (dr, dc), or why it can't go.
    pub fn table_destination(&self, i: usize, dr: isize, dc: isize) -> Result<Rect, &'static str> {
        let b = self.table_block(i);
        let shift = |v: usize, d: isize, max: usize| {
            let n = v as isize + d;
            (n >= 0 && (n as usize) < max).then_some(n as usize)
        };
        let (Some(r1), Some(r2), Some(c1), Some(c2)) =
            (shift(b.r1, dr, ROWS), shift(b.r2, dr, ROWS), shift(b.c1, dc, COLS), shift(b.c2, dc, COLS))
        else {
            return Err("The table would go off the edge of the sheet.");
        };
        let dest = Rect { r1, c1, r2, c2 };
        let other_table = |j: usize, r: &Rect| j != i && (r.intersects(&dest) || self.table_block(j).intersects(&dest));
        if self.tables.iter().enumerate().any(|(j, t)| other_table(j, &t.rect)) {
            return Err("Another table is in the way there.");
        }
        let occupied = |p: &Pos| !b.contains(*p) && dest.contains(*p);
        if self.cells.keys().any(occupied) || self.bold.iter().any(occupied) {
            return Err("Something is in the way there.");
        }
        Ok(dest)
    }

    /// Moves table `i` by (dr, dc) rows and columns, with its name, text,
    /// bold and the ends of its connections.
    pub fn move_table(&mut self, i: usize, dr: isize, dc: isize) -> Result<(), &'static str> {
        self.table_destination(i, dr, dc)?;
        let block = self.table_block(i);
        let to = |(r, c): Pos| ((r as isize + dr) as usize, (c as isize + dc) as usize);

        self.relocate(|p| block.contains(p).then(|| to(p)));
        let t = &mut self.tables[i].rect;
        (t.r1, t.c1) = to((t.r1, t.c1));
        (t.r2, t.c2) = to((t.r2, t.c2));
        Ok(())
    }

    pub fn to_tsv(&self, r: &Rect) -> String {
        (r.r1..=r.r2)
            .map(|row| (r.c1..=r.c2).map(|c| self.get((row, c))).collect::<Vec<_>>().join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// An HTML table of the range, for pasting into documents and chat.
    pub fn to_html(&self, r: &Rect) -> String {
        let mut s = String::from("<table border=\"1\" cellpadding=\"4\" style=\"border-collapse:collapse\">");
        for row in r.r1..=r.r2 {
            s.push_str("<tr>");
            for c in r.c1..=r.c2 {
                let p = (row, c);
                let bold = self.is_bold(p) || self.is_header(p);
                match self.table_at(p) {
                    Some(t) if t.rect.r1 == row => {
                        let [r, g, b] = TABLE_COLORS[t.color % TABLE_COLORS.len()];
                        s.push_str(&format!("<td style=\"background-color:#{r:02x}{g:02x}{b:02x};color:#ffffff\">"));
                    }
                    _ => s.push_str("<td>"),
                }
                if bold {
                    s.push_str("<b>");
                }
                s.push_str(&escape_html(self.get(p)));
                if bold {
                    s.push_str("</b>");
                }
                s.push_str("</td>");
            }
            s.push_str("</tr>");
        }
        s.push_str("</table>");
        s
    }

    /// Writes tab-separated text with its top-left corner at `at`.
    /// Returns the range written, clipped to the sheet.
    pub fn paste_tsv(&mut self, at: Pos, text: &str) -> Option<Rect> {
        let text = text.replace('\r', "");
        let mut lines: Vec<&str> = text.split('\n').collect();
        if lines.len() > 1 && lines.last() == Some(&"") {
            lines.pop();
        }
        if lines.is_empty() || (lines.len() == 1 && lines[0].is_empty()) {
            return None;
        }
        let mut max_c = 0;
        let mut max_r = 0;
        for (i, line) in lines.iter().enumerate() {
            let r = at.0 + i;
            if r >= ROWS {
                break;
            }
            max_r = i;
            for (j, value) in line.split('\t').enumerate() {
                let c = at.1 + j;
                if c >= COLS {
                    break;
                }
                self.set((r, c), value);
                max_c = max_c.max(j);
            }
        }
        Some(Rect { r1: at.0, c1: at.1, r2: at.0 + max_r, c2: (at.1 + max_c).min(COLS - 1) })
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn col_name(c: usize) -> String {
    ((b'A' + c as u8) as char).to_string()
}

pub fn cell_name((r, c): Pos) -> String {
    format!("{}{}", col_name(c), r + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet_with(cells: &[(Pos, &str)]) -> Sheet {
        let mut s = Sheet::default();
        for (p, v) in cells {
            s.set(*p, v);
        }
        s
    }

    #[test]
    fn column_types_are_written_after_a_colon() {
        let mut s = sheet_with(&[((0, 0), "users"), ((1, 0), "id: integer"), ((1, 1), "email"), ((2, 0), "1")]);
        s.make_table(Rect { r1: 1, c1: 0, r2: 2, c2: 2 });
        let headers = s.headers_in(&Rect { r1: 1, c1: 0, r2: 2, c2: 2 });
        s.set_column_type(&headers, Some("text"));
        // Replaced, added, and the unnamed third column left alone.
        assert_eq!((s.get((1, 0)), s.get((1, 1)), s.get((1, 2))), ("id: text", "email: text", ""));
        s.set_column_type(&headers, None);
        assert_eq!((s.get((1, 0)), s.get((1, 1))), ("id", "email"));
        assert_eq!(s.get((2, 0)), "1");
    }

    #[test]
    fn current_region_finds_the_filled_block() {
        let s = sheet_with(&[((1, 1), "users"), ((2, 1), "id"), ((2, 2), "email"), ((3, 1), "bigint")]);
        assert_eq!(s.current_region((2, 2)), Rect { r1: 1, c1: 1, r2: 3, c2: 2 });
        // An empty cell next to the block still finds it.
        assert_eq!(s.current_region((4, 2)), Rect { r1: 1, c1: 1, r2: 4, c2: 2 });
        // A lone empty cell stays a single cell.
        assert!(s.current_region((50, 20)).is_single());
    }

    #[test]
    fn new_table_replaces_overlapping_ones_and_cycles_colours() {
        let mut s = Sheet::default();
        s.make_table(Rect { r1: 0, c1: 0, r2: 2, c2: 2 });
        s.make_table(Rect { r1: 5, c1: 5, r2: 6, c2: 6 });
        s.make_table(Rect { r1: 1, c1: 1, r2: 3, c2: 3 });
        assert_eq!(s.tables.len(), 2);
        assert_eq!(s.tables.iter().map(|t| t.color).collect::<Vec<_>>(), vec![2, 3]);
        assert!(s.is_header((1, 2)));
        assert!(!s.is_header((2, 2)));
    }

    #[test]
    fn column_helpers_snap_to_the_header() {
        let mut s = Sheet::default();
        s.make_table(Rect { r1: 2, c1: 1, r2: 5, c2: 3 });
        assert_eq!(s.column_header((4, 2)), Some((2, 2)));
        assert_eq!(s.column_header((9, 9)), None);
        assert_eq!(s.column_rect((3, 3)), Rect { r1: 2, c1: 3, r2: 5, c2: 3 });
        assert!(s.column_rect((9, 9)).is_single());
    }

    #[test]
    fn moving_a_table_takes_its_name_text_bold_and_links() {
        let mut s = sheet_with(&[((1, 1), "users"), ((2, 1), "id"), ((2, 2), "email"), ((3, 1), "1")]);
        s.bold.insert((1, 1));
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.set((10, 5), "orders");
        s.make_table(Rect { r1: 10, c1: 5, r2: 11, c2: 6 });
        s.add_link((2, 1), (10, 5));
        assert_eq!(s.table_block(0), Rect { r1: 1, c1: 1, r2: 3, c2: 2 });

        s.move_table(0, 4, 1).unwrap();
        assert_eq!(s.tables[0].rect, Rect { r1: 6, c1: 2, r2: 7, c2: 3 });
        assert_eq!(s.get((5, 2)), "users");
        assert_eq!(s.get((6, 2)), "id");
        assert_eq!(s.get((7, 2)), "1");
        assert_eq!(s.get((1, 1)), "");
        assert!(s.is_bold((5, 2)) && !s.is_bold((1, 1)));
        assert_eq!(s.links, vec![Link::new((6, 2), (10, 5))]);
    }

    #[test]
    fn a_table_will_not_move_onto_other_things() {
        let mut s = sheet_with(&[((2, 1), "id"), ((5, 1), "note")]);
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.make_table(Rect { r1: 2, c1: 6, r2: 3, c2: 7 });
        assert!(s.move_table(0, 2, 0).is_err()); // onto "note"
        assert!(s.move_table(0, 0, 4).is_err()); // onto the other table
        assert!(s.move_table(0, -3, 0).is_err()); // off the top
        assert!(s.move_table(0, 1, 0).is_ok()); // overlapping its old place is fine
        assert_eq!(s.get((3, 1)), "id");
    }

    #[test]
    fn links_are_unique_either_way_round() {
        let mut s = Sheet::default();
        assert!(s.add_link((0, 1), (9, 2)));
        assert!(!s.add_link((9, 2), (0, 1)));
        assert!(!s.add_link((3, 3), (3, 3)));
        assert!(s.add_link((0, 1), (4, 4)));
        assert_eq!(s.links, vec![Link::new((0, 1), (9, 2)), Link::new((0, 1), (4, 4))]);
    }

    #[test]
    fn paste_round_trips_tsv() {
        let mut s = Sheet::default();
        let r = s.paste_tsv((3, 2), "id\temail\r\n1\ta@b.c\n").unwrap();
        assert_eq!(r, Rect { r1: 3, c1: 2, r2: 4, c2: 3 });
        assert_eq!(s.to_tsv(&r), "id\temail\n1\ta@b.c");
    }

    #[test]
    fn paste_is_clipped_to_the_sheet() {
        let mut s = Sheet::default();
        let r = s.paste_tsv((ROWS - 1, COLS - 1), "a\tb\nc\td").unwrap();
        assert_eq!(r, Rect { r1: ROWS - 1, c1: COLS - 1, r2: ROWS - 1, c2: COLS - 1 });
        assert_eq!(s.get((ROWS - 1, COLS - 1)), "a");
    }

    #[test]
    fn delete_removes_tables_wholly_selected_with_their_links() {
        let mut s = sheet_with(&[((1, 1), "users"), ((2, 1), "id"), ((10, 5), "user_id"), ((20, 0), "note")]);
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.make_table(Rect { r1: 10, c1: 5, r2: 11, c2: 6 });
        s.add_link((2, 1), (10, 5));
        // Part of a table: only its text goes.
        assert!(s.delete_range(&Rect { r1: 2, c1: 1, r2: 2, c2: 2 }));
        assert_eq!(s.tables.len(), 2);
        // Every cell of a named table but not its name: the table stays.
        s.set((2, 1), "id");
        assert!(s.delete_range(&Rect { r1: 2, c1: 1, r2: 3, c2: 2 }));
        assert_eq!(s.tables.len(), 2);
        assert_eq!(s.get((1, 1)), "users");
        // The table and its name: it goes, and so does its connection.
        assert!(s.delete_range(&Rect { r1: 1, c1: 1, r2: 3, c2: 2 }));
        assert_eq!(s.tables.len(), 1);
        assert!(s.links.is_empty());
        // An empty table still counts as something to delete.
        assert!(s.delete_range(&Rect { r1: 10, c1: 5, r2: 11, c2: 6 }));
        assert!(s.tables.is_empty());
        assert!(!s.delete_range(&Rect { r1: 0, c1: 0, r2: 5, c2: 5 }));
        assert_eq!(s.get((20, 0)), "note");
    }

    #[test]
    fn paste_keeps_colour_bold_and_links() {
        let mut s = sheet_with(&[((2, 1), "id"), ((2, 2), "email"), ((3, 1), "1"), ((2, 5), "user_id")]);
        s.bold.insert((3, 1));
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.make_table(Rect { r1: 2, c1: 5, r2: 3, c2: 5 });
        s.tables[1].color = 4;
        s.add_link((2, 5), (2, 1));
        s.links[0].many = (true, false);
        s.set_keys(&[(2, 1)], true);

        let clip = s.copy_clip(&Rect { r1: 2, c1: 0, r2: 3, c2: 6 });
        let r = s.paste_clip((10, 0), &clip).unwrap();
        assert_eq!(r, Rect { r1: 10, c1: 0, r2: 11, c2: 6 });
        assert_eq!(s.get((10, 1)), "id");
        assert!(s.is_bold((11, 1)));
        assert_eq!(s.tables[2], Table { rect: Rect { r1: 10, c1: 1, r2: 11, c2: 2 }, color: s.tables[0].color });
        assert_eq!(s.tables[3], Table { rect: Rect { r1: 10, c1: 5, r2: 11, c2: 5 }, color: 4 });
        assert!(s.links.contains(&Link { a: (10, 5), b: (10, 1), many: (true, false) }));
        assert!(s.is_key((10, 1)) && !s.is_key((10, 2)));

        // One coloured header cell pastes as a coloured cell.
        let one = s.copy_clip(&Rect { r1: 2, c1: 5, r2: 2, c2: 5 });
        s.paste_clip((30, 8), &one).unwrap();
        assert_eq!(s.table_at((30, 8)).map(|t| t.color), Some(4));
        assert!(s.is_header((30, 8)));

        // Body cells alone have no header to carry the colour.
        let body = s.copy_clip(&Rect { r1: 3, c1: 1, r2: 3, c2: 2 });
        assert!(body.tables.is_empty());

        // Onto another table: the text lands, the existing table stays.
        let before = s.tables.len();
        s.paste_clip((11, 1), &one).unwrap();
        assert_eq!(s.tables.len(), before);
        assert_eq!(s.get((11, 1)), "user_id");
        assert!(clip.matches(&(clip.text.replace('\n', "\r\n") + "\r\n")));
    }

    #[test]
    fn typing_beside_or_below_a_table_grows_it() {
        let mut s = sheet_with(&[((1, 1), "users"), ((2, 1), "id"), ((6, 1), "orders")]);
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.make_table(Rect { r1: 7, c1: 1, r2: 8, c2: 2 });
        assert!(s.grow_table_to((3, 3))); // just right of it
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 3, c2: 3 });
        assert!(s.grow_table_to((4, 2))); // just below it
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 4, c2: 3 });
        assert!(s.grow_table_to((5, 1)));
        // Not onto the next table's name, not diagonally, not from a gap away.
        assert!(!s.grow_table_to((6, 1)));
        assert!(!s.grow_table_to((6, 4)));
        assert!(!s.grow_table_to((2, 6)));
        assert!(!s.grow_table_to((1, 1)));
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 5, c2: 3 });
    }

    #[test]
    fn inserting_and_deleting_table_columns() {
        let mut s = sheet_with(&[((2, 1), "id"), ((2, 2), "email"), ((2, 3), "name"), ((3, 2), "a@b.c"), ((2, 6), "user_id")]);
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 3 });
        s.make_table(Rect { r1: 2, c1: 6, r2: 3, c2: 6 });
        s.set_keys(&[(2, 1)], true);
        s.bold.insert((3, 2));
        s.add_link((2, 6), (2, 1));
        s.add_link((2, 6), (2, 3));

        s.insert_table_cols(0, 2, 1).unwrap();
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 3, c2: 4 });
        assert_eq!((s.get((2, 2)), s.get((2, 3)), s.get((2, 4)), s.get((3, 3))), ("", "email", "name", "a@b.c"));
        assert!(s.is_bold((3, 3)) && !s.is_bold((3, 2)));
        assert_eq!(s.links[1], Link::new((2, 6), (2, 4)));
        // No room: the next table is one column away.
        assert!(s.insert_table_cols(0, 2, 1).is_ok());
        assert!(s.insert_table_cols(0, 2, 1).is_err());

        // Delete the two empty columns, then "name" with its line.
        assert!(!s.delete_table_cols(0, 2, 3));
        assert_eq!((s.get((2, 2)), s.get((2, 3))), ("email", "name"));
        assert!(!s.delete_table_cols(0, 3, 3));
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        assert_eq!(s.links, vec![Link::new((2, 6), (2, 1))]);
        assert_eq!(s.get((2, 3)), "");
        // Deleting the key column drops the key; deleting them all drops the table.
        assert!(s.is_key((2, 1)));
        assert!(!s.delete_table_cols(0, 1, 1));
        assert!(s.keys.is_empty() && s.links.is_empty());
        assert_eq!(s.get((2, 1)), "email");
        assert!(s.delete_table_cols(0, 0, 9));
        assert_eq!(s.tables.len(), 1);
        assert_eq!(s.get((2, 1)), "");
    }

    #[test]
    fn inserting_and_deleting_table_rows() {
        let mut s = sheet_with(&[((2, 1), "id"), ((3, 1), "1"), ((4, 1), "2"), ((9, 1), "ref")]);
        s.make_table(Rect { r1: 2, c1: 1, r2: 4, c2: 2 });
        s.make_table(Rect { r1: 9, c1: 1, r2: 9, c2: 1 });
        s.set_keys(&[(2, 1)], true);
        s.links.push(Link::new((9, 1), (4, 1))); // an old file may attach to a body cell

        // Asking for a row above the header puts it just under the header.
        s.insert_table_rows(0, 2, 2).unwrap();
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 6, c2: 2 });
        assert_eq!((s.get((2, 1)), s.get((3, 1)), s.get((5, 1)), s.get((6, 1))), ("id", "", "1", "2"));
        // Rows 7 and 8 are free; the other table's row 9 is not.
        assert!(s.insert_table_rows(0, 7, 3).is_err());

        assert!(!s.delete_table_rows(0, 3, 5));
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        assert_eq!((s.get((2, 1)), s.get((3, 1)), s.get((4, 1))), ("id", "2", ""));
        assert_eq!(s.links, vec![Link::new((9, 1), (2, 1))]);
        // Deleting the header row: the next row becomes the header, keys and lines stay.
        assert!(!s.delete_table_rows(0, 2, 2));
        assert_eq!(s.get((2, 1)), "2");
        assert!(s.is_key((2, 1)));
        assert_eq!(s.links.len(), 1);
        assert!(s.delete_table_rows(0, 2, 2));
        assert!(s.links.is_empty() && s.keys.is_empty());
    }

    #[test]
    fn keys_and_many_ends() {
        let mut s = sheet_with(&[((2, 1), "id"), ((2, 5), "user_id")]);
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.make_table(Rect { r1: 2, c1: 5, r2: 3, c2: 5 });
        assert_eq!(s.headers_in(&Rect { r1: 3, c1: 2, r2: 3, c2: 5 }), vec![(2, 2), (2, 5)]);
        s.set_keys(&[(2, 1), (3, 1)], true);
        assert!(s.is_key((2, 1)) && !s.is_key((3, 1)));
        s.add_link((2, 1), (2, 5));
        // Unmarked: the key is what the other column refers to.
        assert_eq!(s.link_direction(&s.links[0]), ((2, 5), (2, 1)));
        let ends = s.link_ends_in(&Rect { r1: 3, c1: 1, r2: 3, c2: 1 });
        assert_eq!(ends, vec![(0, false)]);
        s.set_many(&ends, true);
        assert!(s.is_many((0, false)) && !s.is_many((0, true)));
        assert_eq!(s.link_direction(&s.links[0]), ((2, 1), (2, 5)));
        // Keys go when their table does, and move with it.
        s.move_table(0, 5, 0).unwrap();
        assert!(s.is_key((7, 1)));
        s.remove_table_at((7, 1));
        assert!(s.keys.is_empty());
    }

    #[test]
    fn html_marks_bold_and_header_cells() {
        let mut s = sheet_with(&[((0, 0), "a<b"), ((1, 0), "x")]);
        s.make_table(Rect { r1: 0, c1: 0, r2: 1, c2: 0 });
        let html = s.to_html(&Rect { r1: 0, c1: 0, r2: 1, c2: 0 });
        assert!(html.contains("<td style=\"background-color:#2f5fb3;color:#ffffff\"><b>a&lt;b</b></td>"));
        assert!(html.contains("<td>x</td>"));
    }
}
