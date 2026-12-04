//! SQL in and out: "Copy as SQL" writes the tables as CREATE TABLE
//! statements, and opening a .sql file lays its tables out on a napkin.
//!
//! A column's type is whatever follows a colon in its header ("email: text");
//! without one, it is guessed from the example rows under the header.

use std::collections::{HashMap, HashSet};

use crate::names::{columns, table_names, unique, Column};
use crate::sheet::{Pos, Rect, Sheet, Table, COLS, ROWS, TABLE_COLORS};

// ---------- Out ----------

/// Words that can't be used as a name without quotes.
const RESERVED: &[&str] = &[
    "all", "and", "as", "asc", "between", "by", "case", "check", "column", "constraint", "create", "default",
    "delete", "desc", "distinct", "drop", "else", "end", "exists", "foreign", "from", "group", "having", "in",
    "index", "insert", "into", "is", "join", "key", "like", "limit", "not", "null", "on", "or", "order", "primary",
    "references", "select", "set", "table", "then", "to", "union", "unique", "update", "user", "values", "when",
    "where",
];

fn quoted(name: &str) -> String {
    if RESERVED.contains(&name.to_ascii_lowercase().as_str()) {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// A type that fits every example value: integer, bigint, numeric,
/// boolean, date or timestamp, else text. None when there are no examples.
fn guess_type(values: &[&str]) -> Option<&'static str> {
    if values.is_empty() {
        return None;
    }
    Some(guess(values))
}

fn guess(values: &[&str]) -> &'static str {
    let all = |f: &dyn Fn(&str) -> bool| values.iter().all(|v| f(v));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let unsigned = |s: &str| -> String { s.strip_prefix('-').unwrap_or(s).to_string() };
    if all(&|v| digits(&unsigned(v)) && unsigned(v).len() <= 18) {
        let big = values.iter().any(|v| v.parse::<i64>().is_ok_and(|n| n.abs() > i32::MAX as i64));
        return if big { "bigint" } else { "integer" };
    }
    if all(&|v| unsigned(v).split_once('.').is_some_and(|(i, f)| digits(i) && digits(f))
        || digits(&unsigned(v)))
    {
        return "numeric";
    }
    if all(&|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "false")) {
        return "boolean";
    }
    if all(&is_date) {
        return "date";
    }
    if all(&|v| v.len() >= 16 && is_date(&v[..10]) && matches!(v.as_bytes()[10], b' ' | b'T') && v.as_bytes()[13] == b':') {
        return "timestamp";
    }
    "text"
}

/// The tables as CREATE TABLE statements, plus how many tables and
/// foreign keys they contain.
pub fn to_sql(sheet: &Sheet) -> (String, usize, usize) {
    let names: Vec<String> = table_names(sheet).iter().map(|n| quoted(n)).collect();
    // Each table's columns, with names made unique within the table.
    let cols: Vec<Vec<Column>> = sheet
        .tables
        .iter()
        .map(|t| {
            let mut used = HashSet::new();
            columns(sheet, t).into_iter().map(|c| Column { name: unique(&mut used, c.name), ..c }).collect()
        })
        .collect();
    // (table, column) numbers of the column a cell is in.
    let column_at = |p: Pos| -> Option<(usize, usize)> {
        let h = sheet.column_header(p)?;
        let t = sheet.table_index_at(h)?;
        cols[t].iter().position(|c| c.col == h.1).map(|k| (t, k))
    };
    // Types: written in the header, else guessed from the example rows.
    let mut types: Vec<Vec<Option<String>>> = sheet
        .tables
        .iter()
        .zip(&cols)
        .map(|(t, cols)| {
            cols.iter()
                .map(|c| {
                    let examples: Vec<&str> = (t.rect.r1 + 1..=t.rect.r2)
                        .map(|r| sheet.get((r, c.col)).trim())
                        .filter(|v| !v.is_empty())
                        .collect();
                    c.ty.clone().or_else(|| guess_type(&examples).map(str::to_string))
                })
                .collect()
        })
        .collect();

    // Foreign keys, by the table that holds them: (column, table referred to, its column).
    let mut fks: Vec<Vec<(String, usize, String)>> = vec![Vec::new(); sheet.tables.len()];
    let mut pairs = Vec::new();
    for l in &sheet.links {
        let (from, to) = sheet.link_direction(l);
        if let (Some((ft, fc)), Some((tt, tc))) = (column_at(from), column_at(to)) {
            fks[ft].push((quoted(&cols[ft][fc].name), tt, quoted(&cols[tt][tc].name)));
            pairs.push(((ft, fc), (tt, tc)));
        }
    }
    let count = fks.iter().map(Vec::len).sum();
    // A column with nothing to go on takes the type of the column it is
    // connected to (a serial key is referred to by a plain integer).
    for _ in 0..2 {
        for &(a, b) in &pairs {
            for (x, y) in [(a, b), (b, a)] {
                if types[x.0][x.1].is_none() {
                    types[x.0][x.1] = types[y.0][y.1].as_ref().map(|t| match t.to_ascii_lowercase().as_str() {
                        "serial" => "integer".to_string(),
                        "bigserial" => "bigint".to_string(),
                        "smallserial" => "smallint".to_string(),
                        _ => t.clone(),
                    });
                }
            }
        }
    }

    // Tables that others refer to come first, so the script runs as written.
    // Where tables refer to each other in a circle, the foreign key that
    // can't go first is added afterwards with ALTER TABLE.
    let n = sheet.tables.len();
    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        let ready = (0..n).find(|&i| !done[i] && fks[i].iter().all(|&(_, t, _)| t == i || done[t]));
        let next = ready.or_else(|| (0..n).find(|&i| !done[i])).unwrap();
        done[next] = true;
        order.push(next);
    }

    let mut out = String::new();
    let mut later = Vec::new();
    let mut written = vec![false; n];
    for &i in &order {
        let keys: Vec<&Column> = cols[i].iter().filter(|c| c.key).collect();
        let mut lines: Vec<String> = cols[i]
            .iter()
            .zip(&types[i])
            .map(|(c, ty)| {
                let key = if keys.len() == 1 && c.key { " PRIMARY KEY" } else { "" };
                format!("    {} {}{key}", quoted(&c.name), ty.as_deref().unwrap_or("text"))
            })
            .collect();
        if keys.len() > 1 {
            let list: Vec<String> = keys.iter().map(|c| quoted(&c.name)).collect();
            lines.push(format!("    PRIMARY KEY ({})", list.join(", ")));
        }
        written[i] = true;
        for (col, to, to_col) in &fks[i] {
            let fk = format!("FOREIGN KEY ({col}) REFERENCES {} ({to_col})", names[*to]);
            if written[*to] {
                lines.push(format!("    {fk}"));
            } else {
                later.push(format!("ALTER TABLE {} ADD {fk};\n", names[i]));
            }
        }
        if !out.is_empty() {
            out.push('\n');
        }
        if lines.is_empty() {
            out.push_str(&format!("CREATE TABLE {} ();\n", names[i]));
        } else {
            out.push_str(&format!("CREATE TABLE {} (\n{}\n);\n", names[i], lines.join(",\n")));
        }
    }
    if !later.is_empty() {
        out.push('\n');
        out.extend(later);
    }
    (out, n, count)
}

// ---------- In ----------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    /// A name or keyword; `quoted` names are never keywords.
    Word { text: String, quoted: bool },
    Punct(char),
    /// A quoted string, quotes included.
    Literal(String),
}

impl Tok {
    fn is(&self, keyword: &str) -> bool {
        matches!(self, Tok::Word { text, quoted: false } if text.eq_ignore_ascii_case(keyword))
    }
    fn word(&self) -> Option<&str> {
        match self {
            Tok::Word { text, .. } => Some(text),
            _ => None,
        }
    }
}

fn tokens(sql: &str) -> Vec<Tok> {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let until = |from: usize, close: char| -> (String, usize) {
        // Reads to the closing quote; a doubled quote is the quote itself.
        let mut text = String::new();
        let mut j = from;
        while j < chars.len() {
            if chars[j] == close {
                if chars.get(j + 1) == Some(&close) {
                    text.push(close);
                    j += 2;
                    continue;
                }
                return (text, j + 1);
            }
            text.push(chars[j]);
            j += 1;
        }
        (text, j)
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            _ if c.is_whitespace() => i += 1,
            '-' if chars.get(i + 1) == Some(&'-') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '#' => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            '\'' => {
                let (text, next) = until(i + 1, '\'');
                out.push(Tok::Literal(format!("'{}'", text.replace('\'', "''"))));
                i = next;
            }
            '"' | '`' => {
                let (text, next) = until(i + 1, c);
                out.push(Tok::Word { text, quoted: true });
                i = next;
            }
            '[' => {
                let (text, next) = until(i + 1, ']');
                out.push(Tok::Word { text, quoted: true });
                i = next;
            }
            _ if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '$')) {
                    i += 1;
                }
                out.push(Tok::Word { text: chars[start..i].iter().collect(), quoted: false });
            }
            _ if c.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '.') {
                    i += 1;
                }
                // Kept as a word so that sizes survive in types: varchar(20).
                out.push(Tok::Word { text: chars[start..i].iter().collect(), quoted: true });
            }
            _ => {
                out.push(Tok::Punct(c));
                i += 1;
            }
        }
    }
    out
}

/// The tokens inside the brackets opening at `open`, and the index after
/// the closing one.
fn group(toks: &[Tok], open: usize) -> (&[Tok], usize) {
    let mut depth = 0;
    for (j, t) in toks.iter().enumerate().skip(open) {
        match t {
            Tok::Punct('(') => depth += 1,
            Tok::Punct(')') => {
                depth -= 1;
                if depth == 0 {
                    return (&toks[open + 1..j], j + 1);
                }
            }
            _ => {}
        }
    }
    (&toks[(open + 1).min(toks.len())..], toks.len())
}

/// Splits on commas that are not inside brackets.
fn split_commas(toks: &[Tok]) -> Vec<&[Tok]> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (j, t) in toks.iter().enumerate() {
        match t {
            Tok::Punct('(') => depth += 1,
            Tok::Punct(')') => depth -= 1,
            Tok::Punct(',') if depth == 0 => {
                parts.push(&toks[start..j]);
                start = j + 1;
            }
            _ => {}
        }
    }
    if start < toks.len() {
        parts.push(&toks[start..]);
    }
    parts
}

/// A possibly schema-qualified name starting at `i` (`public.users`): the
/// last part, and the index after it.
fn name_at(toks: &[Tok], mut i: usize) -> Option<(String, usize)> {
    let mut name = toks.get(i)?.word()?.to_string();
    i += 1;
    while toks.get(i) == Some(&Tok::Punct('.')) {
        name = toks.get(i + 1)?.word()?.to_string();
        i += 2;
    }
    Some((name, i))
}

/// The names in a bracketed list at `i`: `(a, b)`. Sizes and sort orders
/// (`name(20) DESC`) are ignored.
fn name_list(toks: &[Tok], i: usize) -> (Vec<String>, usize) {
    if toks.get(i) != Some(&Tok::Punct('(')) {
        return (Vec::new(), i);
    }
    let (inner, next) = group(toks, i);
    (split_commas(inner).iter().filter_map(|p| p.first()?.word().map(str::to_string)).collect(), next)
}

#[derive(Debug, Default)]
struct ParsedTable {
    name: String,
    /// (name, type)
    columns: Vec<(String, String)>,
    keys: Vec<String>,
}

/// A foreign key: (table, column) refers to (table, column or the other
/// table's primary key).
type ForeignKey = ((String, String), (String, Option<String>));

/// Reads `REFERENCES other [(columns)]` at `i`, pairing `from` columns
/// with the columns referred to.
fn references(toks: &[Tok], i: usize, table: &str, from: &[String], fks: &mut Vec<ForeignKey>) {
    let Some((other, next)) = name_at(toks, i + 1) else { return };
    let (to, _) = name_list(toks, next);
    for (k, col) in from.iter().enumerate() {
        fks.push(((table.to_string(), col.clone()), (other.clone(), to.get(k).cloned())));
    }
}

/// A table-level `PRIMARY KEY (…)` or `FOREIGN KEY (…) REFERENCES …`,
/// with any `CONSTRAINT name` in front already skipped.
fn constraint(toks: &[Tok], table: &mut ParsedTable, fks: &mut Vec<ForeignKey>) {
    if toks.first().is_some_and(|t| t.is("primary")) {
        let open = toks.iter().position(|t| *t == Tok::Punct('(')).unwrap_or(toks.len());
        table.keys.extend(name_list(toks, open).0);
    } else if toks.first().is_some_and(|t| t.is("foreign")) {
        let open = toks.iter().position(|t| *t == Tok::Punct('(')).unwrap_or(toks.len());
        let (from, next) = name_list(toks, open);
        if let Some(r) = (next..toks.len()).find(|&j| toks[j].is("references")) {
            references(toks, r, &table.name.clone(), &from, fks);
        }
    }
}

const TYPE_ENDS: &[&str] = &[
    "not", "null", "default", "primary", "references", "unique", "check", "constraint", "collate", "generated",
    "auto_increment", "autoincrement", "comment", "on", "as", "identity", "key",
];

/// One item of a CREATE TABLE's bracketed list: a column or a constraint.
fn item(toks: &[Tok], table: &mut ParsedTable, fks: &mut Vec<ForeignKey>) {
    let mut toks = toks;
    if toks.first().is_some_and(|t| t.is("constraint")) {
        toks = &toks[2.min(toks.len())..];
    }
    let Some(first) = toks.first() else { return };
    if first.is("primary") || first.is("foreign") {
        return constraint(toks, table, fks);
    }
    if ["unique", "check", "fulltext", "spatial", "exclude", "like"].iter().any(|k| first.is(k)) {
        return;
    }
    // MySQL's `KEY name (col)` and `INDEX (col)` are indexes, not columns.
    // A column called `key` has a type, and any brackets hold a size.
    let bracket = |j: usize| toks.get(j) == Some(&Tok::Punct('('));
    let size = |j: usize| toks.get(j).and_then(Tok::word).is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    if (first.is("key") || first.is("index")) && (bracket(1) || (bracket(2) && !size(3))) {
        return;
    }
    let Some(name) = first.word() else { return };
    let mut ty = String::new();
    let mut i = 1;
    while i < toks.len() {
        match &toks[i] {
            t if TYPE_ENDS.iter().any(|k| t.is(k)) => break,
            Tok::Punct('(') => {
                let (inner, next) = group(toks, i);
                let parts: Vec<&str> = inner
                    .iter()
                    .filter_map(|t| match t {
                        Tok::Literal(text) => Some(text.as_str()),
                        t => t.word(),
                    })
                    .collect();
                ty.push_str(&format!("({})", parts.join(", ")));
                i = next;
                continue;
            }
            Tok::Word { text, .. } if !text.is_empty() => {
                if !ty.is_empty() {
                    ty.push(' ');
                }
                ty.push_str(text);
            }
            _ => {}
        }
        i += 1;
    }
    table.columns.push((name.to_string(), ty));
    for j in i..toks.len() {
        if toks[j].is("primary") && toks.get(j + 1).is_some_and(|t| t.is("key")) {
            table.keys.push(name.to_string());
        }
        if toks[j].is("references") {
            references(toks, j, &table.name.clone(), &[name.to_string()], fks);
        }
    }
}

fn parse(sql: &str) -> (Vec<ParsedTable>, Vec<ForeignKey>) {
    let toks = tokens(sql);
    let mut tables: Vec<ParsedTable> = Vec::new();
    let mut fks = Vec::new();
    for stmt in toks.split(|t| *t == Tok::Punct(';')) {
        let is = |j: usize, k: &str| stmt.get(j).is_some_and(|t| t.is(k));
        if is(0, "create") {
            // CREATE [TEMPORARY…] TABLE [IF NOT EXISTS] name (…)
            let Some(mut i) = (1..stmt.len().min(4)).find(|&j| is(j, "table")) else { continue };
            i += 1;
            if is(i, "if") {
                i += 3;
            }
            let Some((name, next)) = name_at(stmt, i) else { continue };
            if stmt.get(next) != Some(&Tok::Punct('(')) {
                continue; // CREATE TABLE … AS SELECT
            }
            let mut table = ParsedTable { name, ..Default::default() };
            for part in split_commas(group(stmt, next).0) {
                item(part, &mut table, &mut fks);
            }
            tables.push(table);
        } else if is(0, "alter") && is(1, "table") {
            // ALTER TABLE [ONLY] [IF EXISTS] name ADD [CONSTRAINT x] PRIMARY|FOREIGN KEY …
            let mut i = 2;
            if is(i, "only") {
                i += 1;
            }
            if is(i, "if") {
                i += 2;
            }
            let Some((name, next)) = name_at(stmt, i) else { continue };
            let Some(add) = (next..stmt.len()).find(|&j| is(j, "add")) else { continue };
            let mut rest = &stmt[add + 1..];
            if rest.first().is_some_and(|t| t.is("constraint")) {
                rest = &rest[2.min(rest.len())..];
            }
            let mut found = ParsedTable { name: name.clone(), ..Default::default() };
            constraint(rest, &mut found, &mut fks);
            if let Some(t) = tables.iter_mut().find(|t| t.name.eq_ignore_ascii_case(&name)) {
                t.keys.extend(found.keys);
            }
        }
    }
    (tables, fks)
}

/// A napkin made from SQL.
#[derive(Debug)]
pub struct Imported {
    pub sheet: Sheet,
    /// Widths for the columns that shouldn't keep the default, by sheet column.
    pub col_widths: HashMap<usize, f32>,
    pub tables: usize,
    pub links: usize,
    /// Tables that would not fit on the sheet.
    pub left_out: usize,
}

/// Lays out the tables of CREATE TABLE statements on a new sheet, in rows
/// from the top, with primary keys marked and foreign keys connected.
pub fn from_sql(sql: &str) -> Result<Imported, String> {
    let (tables, fks) = parse(sql);
    if tables.is_empty() {
        return Err("it has no CREATE TABLE statements".to_string());
    }
    // Rows between one row of tables and the next: room for the lines.
    const GAP_ROWS: usize = 3;
    // Start a new row of tables once the row is about as wide as a window.
    // A wider table gets a row to itself.
    const WRAP_WIDTH: f32 = 1150.0;
    const COL_WIDTH: f32 = 120.0;
    // Roughly the width of a header in bold, so its text isn't cut off.
    let text_width = |text: &str| (text.chars().count() as f32 * 7.8 + 16.0).min(320.0);
    let header = |(name, ty): &(String, String)| if ty.is_empty() { name.clone() } else { format!("{name}: {ty}") };
    let mut sheet = Sheet::default();
    let mut col_widths: HashMap<usize, f32> = HashMap::new();
    // Where each table's columns ended up: table name → column name → header cell.
    let mut placed: HashMap<String, HashMap<String, Pos>> = HashMap::new();
    let mut keys_of: HashMap<String, Vec<String>> = HashMap::new();
    // Column A is left empty and narrow: lines that go round the left of a
    // table run through it.
    const FIRST_COL: usize = 1;
    col_widths.insert(0, 48.0);
    let (mut row, mut col, mut left_out) = (1, FIRST_COL, 0);
    let mut used_width = 0.0;
    for (i, t) in tables.iter().enumerate() {
        let width = t.columns.len().clamp(1, COLS - FIRST_COL);
        let table_width: f32 = t.columns.iter().take(width).map(|c| text_width(&header(c)).max(COL_WIDTH)).sum();
        if col > FIRST_COL && (col + width > COLS || used_width + table_width > WRAP_WIDTH) {
            col = FIRST_COL;
            used_width = 0.0;
            row += 2 + GAP_ROWS;
        }
        used_width += table_width + COL_WIDTH;
        if row + 1 >= ROWS {
            left_out = tables.len() - i;
            break;
        }
        sheet.set((row, col), &t.name);
        sheet.bold.insert((row, col));
        let head_row = row + 1;
        let mut cells = HashMap::new();
        for (k, column) in t.columns.iter().take(width).enumerate() {
            let text = header(column);
            let w = col_widths.entry(col + k).or_insert(COL_WIDTH);
            *w = w.max(text_width(&text));
            sheet.set((head_row, col + k), &text);
            cells.insert(column.0.to_ascii_lowercase(), (head_row, col + k));
        }
        sheet.tables.push(Table {
            rect: Rect { r1: head_row, c1: col, r2: head_row, c2: col + width - 1 },
            color: (sheet.next_color + 1) % TABLE_COLORS.len(),
        });
        sheet.next_color += 1;
        for key in &t.keys {
            if let Some(&p) = cells.get(&key.to_ascii_lowercase()) {
                sheet.keys.insert(p);
            }
        }
        keys_of.insert(t.name.to_ascii_lowercase(), t.keys.clone());
        placed.insert(t.name.to_ascii_lowercase(), cells);
        col += width + 1;
    }
    for ((table, column), (other, other_column)) in fks {
        // `REFERENCES other` alone means the other table's primary key.
        let other_column = other_column.or_else(|| match keys_of.get(&other.to_ascii_lowercase())?.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        });
        let cell = |t: &str, c: &str| placed.get(&t.to_ascii_lowercase())?.get(&c.to_ascii_lowercase()).copied();
        if let (Some(from), Some(to)) = (cell(&table, &column), other_column.and_then(|c| cell(&other, &c))) {
            if sheet.add_link(from, to) {
                // A foreign key is the "many" side of the line.
                sheet.links.last_mut().unwrap().many = (true, false);
            }
        }
    }
    Ok(Imported { tables: sheet.tables.len(), links: sheet.links.len(), sheet, col_widths, left_out })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Link;

    fn put(s: &mut Sheet, r: usize, c: usize, vals: &[&str]) {
        for (i, v) in vals.iter().enumerate() {
            s.set((r, c + i), v);
        }
    }

    #[test]
    fn types_are_guessed_from_the_examples() {
        assert_eq!(guess(&["1", "-20", "003"]), "integer");
        assert_eq!(guess(&["20250101", "9999999999"]), "bigint");
        assert_eq!(guess(&["2.50", "3"]), "numeric");
        assert_eq!(guess(&["2025-01-01"]), "date");
        assert_eq!(guess(&["2025-01-01 09:30", "2025-01-02T10:00:00"]), "timestamp");
        assert_eq!(guess(&["true", "FALSE"]), "boolean");
        assert_eq!(guess(&["Ada", "1"]), "text");
        assert_eq!(guess_type(&[]), None);
    }

    #[test]
    fn tables_keys_and_foreign_keys_as_sql() {
        let mut s = Sheet::default();
        // The table with the foreign key is drawn first, but must come second.
        put(&mut s, 1, 0, &["order"]);
        put(&mut s, 2, 0, &["id", "user id", "total: numeric(10, 2)", "placed"]);
        put(&mut s, 3, 0, &["1", "7", "2.50", "2025-01-01"]);
        s.make_table(Rect { r1: 2, c1: 0, r2: 3, c2: 3 });
        put(&mut s, 1, 6, &["users"]);
        put(&mut s, 2, 6, &["id", "email"]);
        s.make_table(Rect { r1: 2, c1: 6, r2: 2, c2: 7 });
        s.set_keys(&[(2, 0), (2, 6)], true);
        s.add_link((2, 1), (2, 6));

        let (sql, tables, fks) = to_sql(&s);
        assert_eq!((tables, fks), (2, 1));
        assert_eq!(
            sql,
            "CREATE TABLE users (
    id integer PRIMARY KEY,
    email text
);

CREATE TABLE \"order\" (
    id integer PRIMARY KEY,
    user_id integer,
    total numeric(10, 2),
    placed date,
    FOREIGN KEY (user_id) REFERENCES users (id)
);
"
        );
    }

    #[test]
    fn tables_that_refer_to_each_other_use_alter_table() {
        let mut s = Sheet::default();
        put(&mut s, 0, 0, &["a"]);
        put(&mut s, 1, 0, &["id", "b_id"]);
        s.make_table(Rect { r1: 1, c1: 0, r2: 1, c2: 1 });
        put(&mut s, 0, 4, &["b"]);
        put(&mut s, 1, 4, &["id", "a_id"]);
        s.make_table(Rect { r1: 1, c1: 4, r2: 1, c2: 5 });
        s.set_keys(&[(1, 0), (1, 1), (1, 4)], true);
        s.add_link((1, 1), (1, 4));
        s.add_link((1, 5), (1, 0));
        s.links[1].many = (true, false);
        let (sql, _, fks) = to_sql(&s);
        assert_eq!(fks, 2);
        assert!(sql.contains("    PRIMARY KEY (id, b_id)\n);"));
        assert!(sql.contains("    FOREIGN KEY (a_id) REFERENCES a (id)\n);"));
        assert!(sql.ends_with("\nALTER TABLE a ADD FOREIGN KEY (b_id) REFERENCES b (id);\n"));
    }

    #[test]
    fn reads_create_table_statements() {
        let sql = r#"
            -- a comment; with a semicolon
            CREATE TABLE IF NOT EXISTS public.users (
                id BIGSERIAL PRIMARY KEY,
                "e-mail" varchar(255) NOT NULL DEFAULT 'a,b);' UNIQUE,
                balance numeric(10, 2) DEFAULT 0, /* money */
                CONSTRAINT email_ok CHECK (position('@' in "e-mail") > 0)
            );
            CREATE TABLE `orders` (
                id int NOT NULL AUTO_INCREMENT,
                `key` varchar(8),
                kind enum('a', 'b''c') DEFAULT 'a',
                user_id bigint REFERENCES users,
                item_id int,
                placed timestamp with time zone,
                PRIMARY KEY (id),
                KEY idx_user (user_id),
                CONSTRAINT fk_item FOREIGN KEY (item_id) REFERENCES items (id) ON DELETE CASCADE
            ) ENGINE=InnoDB;
            CREATE TABLE items (id int, name text);
            ALTER TABLE ONLY items ADD CONSTRAINT items_pkey PRIMARY KEY (id);
            CREATE INDEX nothing ON items (name);
        "#;
        let got = from_sql(sql).unwrap();
        assert_eq!((got.tables, got.links, got.left_out), (3, 2, 0));
        let s = &got.sheet;
        assert_eq!(s.get((1, 1)), "users");
        assert!(s.is_bold((1, 1)));
        assert_eq!(s.to_tsv(&Rect { r1: 2, c1: 1, r2: 2, c2: 3 }), "id: BIGSERIAL\te-mail: varchar(255)\tbalance: numeric(10, 2)");
        assert_eq!(s.tables[0].rect, Rect { r1: 2, c1: 1, r2: 2, c2: 3 });
        // Too wide to sit beside the first: each table starts a new row of tables.
        assert_eq!(s.get((6, 1)), "orders");
        assert_eq!(
            s.to_tsv(&Rect { r1: 7, c1: 1, r2: 7, c2: 6 }),
            "id: int\tkey: varchar(8)\tkind: enum('a', 'b''c')\tuser_id: bigint\titem_id: int\tplaced: timestamp with time zone"
        );
        assert_eq!(s.get((11, 1)), "items");
        assert!(s.is_key((2, 1)) && s.is_key((7, 1)) && s.is_key((12, 1)) && !s.is_key((7, 4)));
        // `REFERENCES users` alone finds the primary key.
        assert_eq!(s.links[0], Link { a: (7, 4), b: (2, 1), many: (true, false) });
        assert_eq!(s.links[1], Link { a: (7, 5), b: (12, 1), many: (true, false) });
        // Wide enough for the longest header; column A is a narrow margin.
        assert!(got.col_widths[&2] > 150.0);
        assert_eq!((got.col_widths[&0], got.col_widths[&1]), (48.0, 120.0));
        assert!(from_sql("select 1;").is_err());
    }

    #[test]
    fn wide_schemas_wrap_onto_new_rows() {
        let sql: String = (0..7).map(|i| format!("create table t{i} (a int, b int, c int, d int);")).collect();
        let got = from_sql(&sql).unwrap();
        // Two tables of four columns (plus the gap) to a row.
        assert_eq!(got.sheet.get((1, 6)), "t1");
        assert_eq!(got.sheet.get((6, 1)), "t2");
        assert_eq!(got.sheet.tables[2].rect, Rect { r1: 7, c1: 1, r2: 7, c2: 4 });
        assert_eq!(got.sheet.tables[6].rect, Rect { r1: 17, c1: 1, r2: 17, c2: 4 });
        // A table wider than a row of tables still gets all its columns.
        let wide = format!("create table w ({});", (0..20).map(|i| format!("c{i} int")).collect::<Vec<_>>().join(", "));
        assert_eq!(from_sql(&wide).unwrap().sheet.tables[0].rect.cols(), 20);
        assert_ne!(got.sheet.tables[0].color, got.sheet.tables[1].color);
    }

    #[test]
    fn what_goes_out_comes_back() {
        let sql = "CREATE TABLE users (\n    id integer PRIMARY KEY,\n    email text\n);\n\nCREATE TABLE orders (\n    id integer PRIMARY KEY,\n    user_id integer,\n    FOREIGN KEY (user_id) REFERENCES users (id)\n);\n";
        let got = from_sql(sql).unwrap();
        assert_eq!(to_sql(&got.sheet).0, sql);
    }
}
