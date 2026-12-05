//! "Copy as Mermaid diagram": the tables and connections as plain boxes and
//! lines, exactly as sketched: nothing is guessed. Primary keys and "many"
//! ends appear only where they were marked.
//!
//! Mermaid's ER diagram needs a type for every column, so this uses its
//! class diagram instead: each table is a box listing its columns, and
//! each connection is a line labelled with the columns it joins. A column's
//! type is shown, in capitals, only where one is written in its header.

use crate::names::{columns, split_header, table_names};
use crate::sheet::{Pos, Sheet};

/// What the diagram is made of: the boxes and the lines between them.
/// Both the Mermaid text and the drawn preview come from this.
pub struct Model {
    pub tables: Vec<ModelTable>,
    pub links: Vec<ModelLink>,
}

pub struct ModelTable {
    pub name: String,
    /// One line per column, as it is written in the box ("id PK").
    pub members: Vec<String>,
}

pub struct ModelLink {
    /// The tables at the two ends, as the connection was drawn.
    pub a: usize,
    pub b: usize,
    /// The table holding the foreign key: `a` or `b`.
    pub child: usize,
    pub label: String,
    /// Whether each end is a "many" end.
    pub many: (bool, bool),
}

/// A type as the diagram shows it: capitals, with any size or other
/// punctuation Mermaid would misread taken off ("numeric(10, 2)" is NUMERIC).
fn shown_type(ty: &str) -> String {
    let base = ty.split('(').next().unwrap_or("");
    let clean: String = base.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_')).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

pub fn to_model(sheet: &Sheet) -> Model {
    let names = table_names(sheet);
    // A column reads "name TYPE PK". A size is left off the type, as Mermaid
    // reads brackets in it (numeric(10, 2)) as a method.
    let tables = sheet
        .tables
        .iter()
        .zip(names)
        .map(|(t, name)| ModelTable {
            name,
            members: columns(sheet, t)
                .into_iter()
                .map(|c| {
                    let mut member = c.name;
                    if let Some(ty) = c.ty.as_deref().map(shown_type).filter(|t| !t.is_empty()) {
                        member.push(' ');
                        member.push_str(&ty);
                    }
                    if c.key {
                        member.push_str(" PK");
                    }
                    member
                })
                .collect(),
        })
        .collect();

    // Connections between two table columns.
    let header = |p: Pos| sheet.column_header(p).map(|h| (sheet.table_index_at(h).unwrap(), h));
    let mut links = Vec::new();
    for l in &sheet.links {
        let (Some((ta, ha)), Some((tb, hb))) = (header(l.a), header(l.b)) else { continue };
        let (ca, cb) = (split_header(sheet.get(ha)).0, split_header(sheet.get(hb)).0);
        let label = if ca == cb { ca.to_string() } else { format!("{ca} = {cb}") };
        let label: String = label.chars().filter(|c| !c.is_control()).collect();
        let (fk, _) = sheet.link_direction(l);
        let child = sheet.table_index_at(fk).unwrap_or(ta);
        links.push(ModelLink { a: ta, b: tb, child, label, many: l.many });
    }
    Model { tables, links }
}

/// The diagram, plus how many tables and connections it contains.
pub fn to_mermaid(sheet: &Sheet) -> (String, usize, usize) {
    let model = to_model(sheet);
    let mut out = String::from("classDiagram\n");
    for t in &model.tables {
        if t.members.is_empty() {
            out.push_str(&format!("    class {}\n", t.name));
        } else {
            out.push_str(&format!("    class {} {{\n", t.name));
            for c in &t.members {
                out.push_str(&format!("        {c}\n"));
            }
            out.push_str("    }\n");
        }
    }
    for l in &model.links {
        // Only what was sketched: "many" ends show as "*" opposite "1".
        let ends = |many: bool| if many { "\"*\" " } else { "\"1\" " };
        let (ea, eb) = match l.many {
            (false, false) => (String::new(), String::new()),
            (ma, mb) => (ends(ma).to_string(), ends(mb).to_string()),
        };
        out.push_str(&format!("    {} {}-- {}{} : {}\n", model.tables[l.a].name, ea, eb, model.tables[l.b].name, l.label));
    }
    (out, model.tables.len(), model.links.len())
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
    fn types_are_in_capitals_without_sizes() {
        assert_eq!(shown_type("integer"), "INTEGER");
        assert_eq!(shown_type("numeric(10, 2)"), "NUMERIC");
        assert_eq!(shown_type("varchar (255)"), "VARCHAR");
        assert_eq!(shown_type("double  precision"), "DOUBLE PRECISION");
        assert_eq!(shown_type("integer[]"), "INTEGER");
    }

    #[test]
    fn names_are_made_unique() {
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

    #[test]
    fn keys_types_and_many_ends() {
        let mut s = Sheet::default();
        s.set((0, 0), "users");
        s.set((1, 0), "id: integer");
        s.set((0, 3), "orders");
        s.set((1, 3), "user_id: integer");
        s.make_table(Rect { r1: 1, c1: 0, r2: 1, c2: 0 });
        s.make_table(Rect { r1: 1, c1: 3, r2: 1, c2: 3 });
        s.set_keys(&[(1, 0)], true);
        s.add_link((1, 3), (1, 0));
        s.links[0].many = (true, false);
        let (text, _, _) = to_mermaid(&s);
        assert!(text.contains("class users {\n        id INTEGER PK\n    }"));
        assert!(text.contains("class orders {\n        user_id INTEGER\n    }"));
        assert!(text.contains("    orders \"*\" -- \"1\" users : user_id = id\n"));
    }
}
