//! Names for tables and columns, shared by the Mermaid and SQL exports.

use std::collections::HashSet;

use crate::sheet::{Sheet, Table};

/// Letters, digits and underscores only; Mermaid and SQL are strict about names.
pub fn ident(s: &str, fallback: &str) -> String {
    let mut out: String =
        s.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    match out.chars().next() {
        None => fallback.to_string(),
        Some(c) if c.is_ascii_digit() => format!("_{out}"),
        _ => out,
    }
}

/// A table's name: the first thing written in the row above it.
pub fn table_title<'a>(sheet: &'a Sheet, t: &Table) -> Option<&'a str> {
    if t.rect.r1 == 0 {
        return None;
    }
    (t.rect.c1..=t.rect.c2).map(|c| sheet.get((t.rect.r1 - 1, c))).find(|v| !v.trim().is_empty())
}

/// A safe name for every table, made unique, in the order of `sheet.tables`.
pub fn table_names(sheet: &Sheet) -> Vec<String> {
    let mut used = HashSet::new();
    sheet
        .tables
        .iter()
        .enumerate()
        .map(|(i, t)| unique(&mut used, ident(table_title(sheet, t).unwrap_or(""), &format!("table_{}", i + 1))))
        .collect()
}

/// `base`, or `base_2`, `base_3`… if it is already in `used`.
pub fn unique(used: &mut HashSet<String>, base: String) -> String {
    let mut name = base.clone();
    let mut n = 2;
    while !used.insert(name.to_ascii_lowercase()) {
        name = format!("{base}_{n}");
        n += 1;
    }
    name
}

/// The data types offered in the column header menu: the usual SQL ones.
pub const COLUMN_TYPES: &[&str] =
    &["integer", "bigint", "text", "varchar(255)", "numeric(10, 2)", "boolean", "date", "timestamp", "uuid", "json"];

/// A header cell's column name and, if one is written after a colon, its
/// type: "email: text" is the column `email` of type `text`.
pub fn split_header(text: &str) -> (&str, Option<&str>) {
    match text.split_once(':') {
        Some((name, ty)) if !name.trim().is_empty() && !ty.trim().is_empty() => (name.trim(), Some(ty.trim())),
        _ => (text.trim(), None),
    }
}

/// A column of a table, read from its header cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// The sheet column it is in.
    pub col: usize,
    pub name: String,
    /// The type written after a colon in the header, if any.
    pub ty: Option<String>,
    pub key: bool,
}

/// The table's columns: its header cells that have something in them.
pub fn columns(sheet: &Sheet, t: &Table) -> Vec<Column> {
    (t.rect.c1..=t.rect.c2)
        .filter(|&c| !sheet.get((t.rect.r1, c)).trim().is_empty())
        .enumerate()
        .map(|(k, c)| {
            let (name, ty) = split_header(sheet.get((t.rect.r1, c)));
            Column {
                col: c,
                name: ident(name, &format!("column_{}", k + 1)),
                ty: ty.map(str::to_string),
                key: sheet.is_key((t.rect.r1, c)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_safe() {
        assert_eq!(ident("Order Items (v2)", "x"), "Order_Items_v2");
        assert_eq!(ident("2fa codes", "x"), "_2fa_codes");
        assert_eq!(ident("  ", "table_3"), "table_3");
    }

    #[test]
    fn a_type_goes_after_a_colon() {
        assert_eq!(split_header("email: text"), ("email", Some("text")));
        assert_eq!(split_header(" price :numeric(10, 2) "), ("price", Some("numeric(10, 2)")));
        assert_eq!(split_header("order date"), ("order date", None));
        assert_eq!(split_header("note:"), ("note:", None));
    }
}
