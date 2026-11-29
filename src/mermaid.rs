//! "Copy as Mermaid diagram": the tables and connections as plain boxes and
//! lines, exactly as sketched: no guessed types or keys.
//!
//! Mermaid's ER diagram needs a type for every column, so this uses its
//! class diagram instead: each table is a box listing its column names, and
//! each connection is a line labelled with the columns it joins.

use std::collections::HashSet;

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

fn title<'a>(sheet: &'a Sheet, t: &Table) -> Option<&'a str> {
    if t.rect.r1 == 0 {
        return None;
    }
    (t.rect.c1..=t.rect.c2).map(|c| sheet.get((t.rect.r1 - 1, c))).find(|v| !v.trim().is_empty())
}

/// The diagram, plus how many tables and connections it contains.
pub fn to_mermaid(sheet: &Sheet) -> (String, usize, usize) {
    // Table names, made unique.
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

    let mut out = String::from("classDiagram\n");
    for (i, t) in sheet.tables.iter().enumerate() {
        let columns: Vec<String> = (t.rect.c1..=t.rect.c2)
            .map(|c| sheet.get((t.rect.r1, c)))
            .filter(|v| !v.trim().is_empty())
            .enumerate()
            .map(|(k, v)| ident(v, &format!("column_{}", k + 1)))
            .collect();
        if columns.is_empty() {
            out.push_str(&format!("    class {}\n", names[i]));
        } else {
            out.push_str(&format!("    class {} {{\n", names[i]));
            for c in columns {
                out.push_str(&format!("        {c}\n"));
            }
            out.push_str("    }\n");
        }
    }

    // Connections between two table columns.
    let header = |p: Pos| sheet.column_header(p).map(|h| (sheet.table_index_at(h).unwrap(), h));
    let mut links = 0;
    for &(a, b) in &sheet.links {
        let (Some((ta, ha)), Some((tb, hb))) = (header(a), header(b)) else { continue };
        let (ca, cb) = (sheet.get(ha).trim(), sheet.get(hb).trim());
        let label = if ca == cb { ca.to_string() } else { format!("{ca} = {cb}") };
        let label: String = label.chars().filter(|c| !c.is_control()).collect();
        out.push_str(&format!("    {} -- {} : {}\n", names[ta], names[tb], label));
        links += 1;
    }
    (out, sheet.tables.len(), links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Rect;

    #[test]
    fn tables_and_connections_as_sketched() {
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
        put(&mut s, 9, 3, &["sale id", "date_key", "amount"]);
        put(&mut s, 10, 3, &["1", "20250101", "2.50"]);
        s.make_table(Rect { r1: 9, c1: 3, r2: 10, c2: 5 });
        s.add_link((10, 4), (3, 0)); // cells snap to their column headers
        s.add_link((9, 3), (2, 1)); // differently named columns

        let (text, tables, links) = to_mermaid(&s);
        assert_eq!((tables, links), (2, 2));
        assert_eq!(
            text,
            "classDiagram
    class dim_date {
        date_key
        date
    }
    class fact_sales {
        sale_id
        date_key
        amount
    }
    fact_sales -- dim_date : date_key
    fact_sales -- dim_date : sale id = date
"
        );
    }

    #[test]
    fn names_are_made_safe_and_unique() {
        assert_eq!(ident("Order Items (v2)", "x"), "Order_Items_v2");
        assert_eq!(ident("2fa codes", "x"), "_2fa_codes");
        assert_eq!(ident("  ", "table_3"), "table_3");
        let mut s = Sheet::default();
        s.set((0, 0), "users");
        s.set((0, 4), "users");
        s.set((1, 0), "id");
        s.make_table(Rect { r1: 1, c1: 0, r2: 2, c2: 0 });
        s.make_table(Rect { r1: 1, c1: 4, r2: 2, c2: 4 });
        let (text, _, _) = to_mermaid(&s);
        assert!(text.contains("class users {\n        id\n    }"));
        assert!(text.contains("class users_2\n"));
    }
}
