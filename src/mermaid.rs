//! "Copy Mermaid": the tables and their connections as a Mermaid ER diagram.
//!
//! Each table becomes an entity named after the title above it, with its
//! header cells as attributes. A connection is drawn from the column it was
//! made from (marked FK) to the column it points at (marked PK), as many-to-one.

use std::collections::{HashMap, HashSet};

use crate::sheet::{Pos, Sheet, Table};

/// Letters, digits and underscores only; Mermaid is strict about names.
fn ident(s: &str, fallback: &str) -> String {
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

/// Guesses a column's type from its example values.
fn infer_type(values: &[&str]) -> &'static str {
    let is_int = |v: &str| {
        let d = v.strip_prefix('-').unwrap_or(v);
        !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
    };
    let is_decimal = |v: &str| v.parse::<f64>().is_ok() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b'-');
    let is_date = |v: &str| {
        let b = v.as_bytes();
        b.len() == 10
            && b[4] == b'-'
            && b[7] == b'-'
            && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    };
    let is_bool = |v: &str| matches!(v.to_ascii_lowercase().as_str(), "true" | "false");
    if values.is_empty() {
        "string"
    } else if values.iter().all(|v| is_int(v)) {
        "int"
    } else if values.iter().all(|v| is_decimal(v)) {
        "decimal"
    } else if values.iter().all(|v| is_date(v)) {
        "date"
    } else if values.iter().all(|v| is_bool(v)) {
        "boolean"
    } else {
        "string"
    }
}

fn title<'a>(sheet: &'a Sheet, t: &Table) -> Option<&'a str> {
    if t.rect.r1 == 0 {
        return None;
    }
    (t.rect.c1..=t.rect.c2).map(|c| sheet.get((t.rect.r1 - 1, c))).find(|v| !v.trim().is_empty())
}

/// The diagram, plus how many tables and connections it contains.
pub fn to_mermaid(sheet: &Sheet) -> (String, usize, usize) {
    // Entity names, made unique.
    let mut used = HashSet::new();
    let names: Vec<String> = sheet
        .tables
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let base = ident(title(sheet, t).unwrap_or(""), &format!("table_{}", i + 1));
            let mut name = base.clone();
            let mut n = 2;
            while !used.insert(name.clone()) {
                name = format!("{base}_{n}");
                n += 1;
            }
            name
        })
        .collect();

    // Connections between two table columns, as (from, to) header cells.
    let header = |p: Pos| sheet.column_header(p).map(|h| (sheet.table_index_at(h).unwrap(), h));
    let links: Vec<((usize, Pos), (usize, Pos))> =
        sheet.links.iter().filter_map(|&(a, b)| Some((header(a)?, header(b)?))).collect();
    let mut keys: HashMap<Pos, (bool, bool)> = HashMap::new(); // (PK, FK)
    for ((_, from), (_, to)) in &links {
        keys.entry(*to).or_default().0 = true;
        keys.entry(*from).or_default().1 = true;
    }

    let mut out = String::from("erDiagram\n");
    for (i, t) in sheet.tables.iter().enumerate() {
        out.push_str(&format!("    {} {{\n", names[i]));
        let mut seen = HashSet::new();
        for c in t.rect.c1..=t.rect.c2 {
            let h = (t.rect.r1, c);
            let label = sheet.get(h);
            if label.trim().is_empty() {
                continue;
            }
            let mut attr = ident(label, &format!("column_{}", c + 1));
            let base = attr.clone();
            let mut n = 2;
            while !seen.insert(attr.clone()) {
                attr = format!("{base}_{n}");
                n += 1;
            }
            let values: Vec<&str> =
                (t.rect.r1 + 1..=t.rect.r2).map(|r| sheet.get((r, c)).trim()).filter(|v| !v.is_empty()).collect();
            let key = match keys.get(&h) {
                Some((true, true)) => " PK, FK",
                Some((true, false)) => " PK",
                Some((false, true)) => " FK",
                _ => "",
            };
            out.push_str(&format!("        {} {}{}\n", infer_type(&values), attr, key));
        }
        out.push_str("    }\n");
    }
    for ((ti, from), (tj, to)) in &links {
        let (f, t) = (sheet.get(*from).trim(), sheet.get(*to).trim());
        let label = if f == t { f.to_string() } else { format!("{f} to {t}") };
        out.push_str(&format!(
            "    {} ||--o{{ {} : \"{}\"\n",
            names[*tj],
            names[*ti],
            label.replace('"', "'")
        ));
    }
    (out, sheet.tables.len(), links.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Rect;

    #[test]
    fn star_schema() {
        let mut s = Sheet::default();
        let put = |s: &mut Sheet, r: usize, c: usize, vals: &[&str]| {
            for (i, v) in vals.iter().enumerate() {
                s.set((r, c + i), v);
            }
        };
        put(&mut s, 1, 0, &["dim date"]);
        put(&mut s, 2, 0, &["date_key", "date"]);
        put(&mut s, 3, 0, &["20250101", "2025-01-01"]);
        s.make_table(Rect { r1: 2, c1: 0, r2: 3, c2: 1 });
        put(&mut s, 8, 3, &["fact_sales"]);
        put(&mut s, 9, 3, &["sale id", "date_key", "amount", "paid"]);
        put(&mut s, 10, 3, &["1", "20250101", "2.50", "true"]);
        s.make_table(Rect { r1: 9, c1: 3, r2: 10, c2: 6 });
        s.add_link((10, 4), (3, 0)); // from a fact cell to a dim cell: snaps to headers

        let (text, tables, links) = to_mermaid(&s);
        assert_eq!((tables, links), (2, 1));
        assert_eq!(
            text,
            "erDiagram
    dim_date {
        int date_key PK
        date date
    }
    fact_sales {
        int sale_id
        int date_key FK
        decimal amount
        boolean paid
    }
    dim_date ||--o{ fact_sales : \"date_key\"
"
        );
    }

    #[test]
    fn names_are_made_safe_and_unique() {
        assert_eq!(ident("Order Items (v2)", "x"), "Order_Items_v2");
        assert_eq!(ident("2fa codes", "x"), "_2fa_codes");
        assert_eq!(ident("  ", "table_3"), "table_3");
        let mut s = Sheet::default();
        s.set((0, 0), "id");
        s.set((0, 1), "id");
        s.make_table(Rect { r1: 0, c1: 0, r2: 0, c2: 1 });
        s.make_table(Rect { r1: 5, c1: 0, r2: 5, c2: 0 });
        let (text, _, _) = to_mermaid(&s);
        assert!(text.contains("table_1 {\n        string id\n        string id_2\n    }"));
        assert!(text.contains("table_2 {\n    }"));
    }
}
