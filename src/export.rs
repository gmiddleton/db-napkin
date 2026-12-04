//! Excel export.

use std::collections::BTreeSet;
use std::path::Path;

use rust_xlsxwriter::{Color, Format, FormatBorder, FormatUnderline, Workbook, XlsxError};

use crate::sheet::{Pos, Sheet, TABLE_COLORS};

fn rgb([r, g, b]: [u8; 3]) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// Mixes a colour with white; `amount` is the share of the colour (0–1).
fn tint(c: [u8; 3], amount: f32) -> u32 {
    let mix = |v: u8| (v as f32 * amount + 255.0 * (1.0 - amount)).round() as u8;
    rgb([mix(c[0]), mix(c[1]), mix(c[2])])
}

enum Value {
    Number(f64),
    Text(String),
}

/// Plain numbers become numbers so Excel doesn't flag "number stored as text".
/// Leading zeros (IDs, codes) and anything longer than Excel's 15-digit
/// precision stay text.
fn to_value(s: &str) -> Value {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = match digits.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (digits, None),
    };
    let int_ok = !int.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && (int == "0" || !int.starts_with('0'))
        && int.len() <= 15;
    let frac_ok = frac.map_or(true, |f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()));
    if int_ok && frac_ok {
        if let Ok(n) = s.parse::<f64>() {
            return Value::Number(n);
        }
    }
    Value::Text(s.to_string())
}

/// Writes the sheet to an .xlsx file, keeping bold, table colours and
/// column widths (`col_widths` in screen pixels at 100% zoom).
pub fn write_xlsx(sheet: &Sheet, col_widths: &[f32], path: &Path) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    let ws = workbook.add_worksheet();
    ws.set_name("Sheet1")?;

    for (c, w) in col_widths.iter().enumerate() {
        ws.set_column_width(c as u16, (*w as f64 / 7.0).round().max(4.0))?;
    }

    let mut positions: BTreeSet<Pos> = sheet.cells.keys().copied().collect();
    positions.extend(sheet.bold.iter().copied());
    for t in &sheet.tables {
        positions.extend(t.rect.positions());
    }

    for p in positions {
        let (r, c) = p;
        let mut f = Format::new().set_font_name("Calibri").set_font_size(11);
        let table = sheet.table_at(p);
        let header = table.is_some_and(|t| t.rect.r1 == r);
        if sheet.is_bold(p) || header {
            f = f.set_bold();
        }
        if sheet.is_key(p) {
            // A primary key column's name is underlined, as on screen.
            f = f.set_underline(FormatUnderline::Single);
        }
        if let Some(t) = table {
            let color = TABLE_COLORS[t.color];
            let edge = Color::RGB(rgb(color));
            let line = Color::RGB(tint(color, 0.3));
            if header {
                f = f.set_font_color(Color::White).set_background_color(edge);
            } else {
                let banded = (r - t.rect.r1) % 2 == 0;
                f = f.set_background_color(Color::RGB(tint(color, if banded { 0.13 } else { 0.05 })));
            }
            let side = |outer: bool| if outer { (FormatBorder::Medium, edge) } else { (FormatBorder::Thin, line) };
            let (top, top_c) = side(r == t.rect.r1);
            let (bottom, bottom_c) = side(r == t.rect.r2);
            let (left, left_c) = side(c == t.rect.c1);
            let (right, right_c) = side(c == t.rect.c2);
            f = f
                .set_border_top(top)
                .set_border_top_color(top_c)
                .set_border_bottom(bottom)
                .set_border_bottom_color(bottom_c)
                .set_border_left(left)
                .set_border_left_color(left_c)
                .set_border_right(right)
                .set_border_right_color(right_c);
        }

        let (row, col) = (r as u32, c as u16);
        match sheet.cells.get(&p).map(|s| to_value(s)) {
            Some(Value::Number(n)) => {
                ws.write_number_with_format(row, col, n, &f)?;
            }
            Some(Value::Text(s)) => {
                ws.write_string_with_format(row, col, &s, &f)?;
            }
            None => {
                ws.write_blank(row, col, &f)?;
            }
        }
    }

    workbook.save(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_codes() {
        assert!(matches!(to_value("42"), Value::Number(n) if n == 42.0));
        assert!(matches!(to_value("-3.5"), Value::Number(n) if n == -3.5));
        assert!(matches!(to_value("0.25"), Value::Number(_)));
        for text in ["007", "1.", ".5", "1e5", "varchar(255)", "1234567890123456", "-", ""] {
            assert!(matches!(to_value(text), Value::Text(_)), "{text} should stay text");
        }
    }

    #[test]
    fn tint_mixes_with_white() {
        assert_eq!(tint([0, 0, 0], 0.0), 0xFFFFFF);
        assert_eq!(tint([0x1f, 0x7a, 0x6d], 1.0), 0x1F7A6D);
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use crate::sheet::Rect;

    /// Writes a sample workbook. Set NAPKIN_XLSX_OUT to keep it for inspection.
    #[test]
    fn writes_a_workbook() {
        let mut s = Sheet::default();
        for (p, v) in [((1, 1), "users"), ((2, 1), "column"), ((2, 2), "type"), ((3, 1), "id"), ((3, 2), "bigint"), ((4, 1), "code"), ((4, 2), "007"), ((5, 1), "n"), ((5, 2), "42")] {
            s.set(p, v);
        }
        s.bold.insert((1, 1));
        s.make_table(Rect { r1: 2, c1: 1, r2: 5, c2: 2 });
        let path = std::env::var_os("NAPKIN_XLSX_OUT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join(format!("napkin-{}.xlsx", std::process::id())));
        write_xlsx(&s, &vec![120.0; crate::sheet::COLS], &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        if std::env::var_os("NAPKIN_XLSX_OUT").is_none() {
            std::fs::remove_file(&path).unwrap();
        }
    }
}
