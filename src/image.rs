//! The napkin as a picture: an SVG drawing of the tables, text and lines as
//! they look on screen (in the light theme, without the grid), and a PNG
//! rendered from it.

use eframe::egui::{Pos2, Rect as Area};

use crate::lines::{crow_foot, link_lines};
use crate::sheet::{Pos, Rect, Sheet, COLS, TABLE_COLORS};

pub const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
pub const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf");

// Sizes in points, as on screen at 100% zoom.
pub const ROW_H: f32 = 26.0;
pub const FONT: f32 = 13.5;
pub const PAD: f32 = 6.0;
/// How far lines stay from tables, and apart from each other.
pub const LINK_GAP: f32 = 10.0;
pub const LINK_SPACING: f32 = 6.0;
pub const LINK_WIDTH: f32 = 1.6;
pub const LINK_DOT: f32 = 3.2;
pub const CROW_FOOT: f32 = 9.0;
/// White space around the drawing.
const MARGIN: f32 = 24.0;

const INK: &str = "#1f1f1f";
const LINK: &str = "#4a4a4a";

/// `amount` of the colour mixed with white, as "#rrggbb".
fn tint(c: [u8; 3], amount: f32) -> String {
    let m = |v: u8| (v as f32 * amount + 255.0 * (1.0 - amount)).round() as u8;
    format!("#{:02x}{:02x}{:02x}", m(c[0]), m(c[1]), m(c[2]))
}

fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// A drawing and its size in points.
pub struct Svg {
    pub text: String,
    pub width: f32,
    pub height: f32,
}

/// Draws everything on the sheet. None if the sheet is empty.
pub fn to_svg(sheet: &Sheet, col_widths: &[f32]) -> Option<Svg> {
    let mut xs = vec![0.0_f32];
    for c in 0..COLS {
        xs.push(xs[c] + col_widths.get(c).copied().unwrap_or(120.0).round());
    }
    let cell = |(r, c): Pos| {
        Area::from_min_max(Pos2::new(xs[c], r as f32 * ROW_H), Pos2::new(xs[c + 1], (r + 1) as f32 * ROW_H))
    };
    let range = |r: &Rect| cell((r.r1, r.c1)).union(cell((r.r2, r.c2)));

    let lines = link_lines(sheet, cell, LINK_GAP, LINK_SPACING);

    // The area in use: text, tables and lines.
    let mut used: Option<Area> = None;
    let mut add = |a: Area| used = Some(used.map_or(a, |u| u.union(a)));
    for &p in sheet.cells.keys() {
        add(cell(p));
    }
    for t in &sheet.tables {
        add(range(&t.rect));
    }
    for l in &lines {
        for &p in &l.points {
            add(Area::from_center_size(p, eframe::egui::Vec2::splat(2.0 * CROW_FOOT)));
        }
    }
    let used = used?.expand(MARGIN);
    let (w, h) = (used.width().ceil(), used.height().ceil());

    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"{} {} {w} {h}\" \
         font-family=\"IBM Plex Sans, Segoe UI, Helvetica, Arial, sans-serif\" font-size=\"{FONT}\">\n",
        used.min.x, used.min.y
    );
    out.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n",
        used.min.x, used.min.y
    ));

    // Tables: fills, inner lines, outline.
    for t in &sheet.tables {
        let color = TABLE_COLORS[t.color % TABLE_COLORS.len()];
        let a = range(&t.rect);
        for r in t.rect.r1..=t.rect.r2 {
            let fill = if r == t.rect.r1 {
                tint(color, 1.0)
            } else {
                tint(color, if (r - t.rect.r1) % 2 == 0 { 0.14 } else { 0.05 })
            };
            let y = r as f32 * ROW_H;
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{y}\" width=\"{}\" height=\"{ROW_H}\" fill=\"{fill}\"/>\n",
                a.min.x,
                a.width()
            ));
        }
        let inner = tint(color, 0.3);
        for r in t.rect.r1 + 1..=t.rect.r2 {
            let y = r as f32 * ROW_H - 0.5;
            out.push_str(&format!(
                "<line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{inner}\"/>\n",
                a.min.x, a.max.x
            ));
        }
        for x in &xs[t.rect.c1 + 1..=t.rect.c2] {
            let x = x - 0.5;
            let under = a.min.y + ROW_H;
            out.push_str(&format!(
                "<line x1=\"{x}\" y1=\"{}\" x2=\"{x}\" y2=\"{under}\" stroke=\"{}\"/>\n",
                a.min.y,
                tint(color, 0.7)
            ));
            if t.rect.r2 > t.rect.r1 {
                out.push_str(&format!(
                    "<line x1=\"{x}\" y1=\"{under}\" x2=\"{x}\" y2=\"{}\" stroke=\"{inner}\"/>\n",
                    a.max.y
                ));
            }
        }
        out.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\n",
            a.min.x + 1.0,
            a.min.y + 1.0,
            a.width() - 2.0,
            a.height() - 2.0,
            tint(color, 1.0)
        ));
    }

    // Lines.
    for l in &lines {
        let points: Vec<String> = l.points.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
        out.push_str(&format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{LINK}\" stroke-width=\"{LINK_WIDTH}\"/>\n",
            points.join(" ")
        ));
    }

    // Text, cut off at its cell's edge as on screen.
    let mut cells: Vec<(&Pos, &String)> = sheet.cells.iter().collect();
    cells.sort();
    for (&p, text) in cells {
        let a = cell(p);
        let header = sheet.is_header(p);
        let in_table = sheet.table_at(p).is_some();
        let id = format!("c{}_{}", p.0, p.1);
        out.push_str(&format!(
            "<clipPath id=\"{id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{ROW_H}\"/></clipPath>\n",
            a.min.x + 1.0,
            a.min.y,
            (a.width() - 2.0).max(0.0)
        ));
        let mut style = String::new();
        if header || sheet.is_bold(p) {
            style.push_str(" font-weight=\"700\"");
        }
        if sheet.is_key(p) {
            style.push_str(" text-decoration=\"underline\"");
        }
        if !in_table {
            // A white edge, so lines pass behind labels such as table names.
            style.push_str(" stroke=\"#ffffff\" stroke-width=\"5\" stroke-linejoin=\"round\" paint-order=\"stroke\"");
        }
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" fill=\"{}\" clip-path=\"url(#{id})\"{style}>{}</text>\n",
            a.min.x + PAD,
            a.center().y + FONT * 0.35,
            if header { "#ffffff" } else { INK },
            escape(text)
        ));
    }
    // The ends of the lines, on top so a table's name can't hide them:
    // a dot, or for a "many" end a crow's foot.
    for l in &lines {
        let ends = [(l.points[0], l.many.0), (l.points[l.points.len() - 1], l.many.1)];
        for (p, many) in ends {
            if many {
                for [from, to] in crow_foot(p, CROW_FOOT) {
                    out.push_str(&format!(
                        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{LINK}\" stroke-width=\"{LINK_WIDTH}\"/>\n",
                        from.x, from.y, to.x, to.y
                    ));
                }
            } else {
                out.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"{LINK_DOT}\" fill=\"{LINK}\"/>\n", p.x, p.y));
            }
        }
    }
    out.push_str("</svg>\n");
    Some(Svg { text: out, width: w, height: h })
}

/// A rendered picture: straight RGBA bytes, row by row.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

/// Renders the drawing at `scale` pixels per point (less if it would be huge).
pub fn to_picture(svg: &Svg, scale: f32) -> Result<Picture, String> {
    use resvg::{tiny_skia, usvg};

    let options = usvg::Options { font_family: "IBM Plex Sans".to_string(), ..Default::default() };
    let fonts = usvg::FontdbResolver::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_font_data(FONT_REGULAR.to_vec());
        fonts.load_font_data(FONT_BOLD.to_vec());
        fonts
    });
    let resolvers = usvg::Resolvers { font: &fonts, ..Default::default() };
    let tree = usvg::Tree::from_str(&svg.text, &options, &resolvers).map_err(|e| e.to_string())?;

    const MAX_SIDE: f32 = 12_000.0;
    let scale = scale.min(MAX_SIDE / svg.width.max(svg.height)).max(0.1);
    let (width, height) = ((svg.width * scale).ceil() as u32, (svg.height * scale).ceil() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("the picture would be empty")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let png = pixmap.encode_png().map_err(|e| e.to_string())?;
    // The background is solid white, so premultiplied and straight alpha agree.
    Ok(Picture { width: width as usize, height: height as usize, rgba: pixmap.take(), png })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sketch() -> Sheet {
        let mut s = Sheet::default();
        for (p, v) in [((1, 1), "users"), ((2, 1), "id"), ((2, 2), "e<mail"), ((3, 1), "1"), ((1, 5), "orders"), ((2, 5), "user_id")] {
            s.set(p, v);
        }
        s.make_table(Rect { r1: 2, c1: 1, r2: 3, c2: 2 });
        s.make_table(Rect { r1: 2, c1: 5, r2: 2, c2: 5 });
        s.set_keys(&[(2, 1)], true);
        s.add_link((2, 5), (2, 1));
        s.links[0].many = (true, false);
        s
    }

    #[test]
    fn draws_tables_text_and_lines() {
        assert!(to_svg(&Sheet::default(), &[]).is_none());
        let svg = to_svg(&sketch(), &[120.0; COLS]).unwrap();
        // Columns B to F and rows 1 to 4 (the line runs through row 1), plus margins.
        assert_eq!(svg.width, 5.0 * 120.0 + 2.0 * MARGIN);
        assert!(svg.height >= 3.0 * ROW_H + 2.0 * MARGIN && svg.height < 5.0 * ROW_H + 2.0 * MARGIN);
        let t = &svg.text;
        assert!(t.contains("fill=\"#2f5fb3\""));
        assert!(t.contains(">e&lt;mail</text>"));
        assert!(t.contains("text-decoration=\"underline\">id</text>"));
        assert_eq!(t.matches("<polyline").count(), 1);
        // One "many" end (two prongs) and one plain end (a dot).
        assert_eq!(t.matches("<circle").count(), 1);
        assert_eq!(t.matches(&format!("stroke=\"{LINK}\" stroke-width")).count(), 3);
    }

    #[test]
    fn renders_a_png_with_the_text_drawn() {
        let svg = to_svg(&sketch(), &[120.0; COLS]).unwrap();
        let pic = to_picture(&svg, 2.0).unwrap();
        assert_eq!((pic.width, pic.height), ((svg.width * 2.0) as usize, (svg.height * 2.0) as usize));
        assert_eq!(pic.rgba.len(), pic.width * pic.height * 4);
        assert_eq!(&pic.png[1..4], b"PNG");
        // The corner is the white margin; the header cell has white text on blue.
        assert_eq!(&pic.rgba[..4], &[255, 255, 255, 255]);
        let pixel = |x: f32, y: f32| {
            let i = ((y * 2.0) as usize * pic.width + (x * 2.0) as usize) * 4;
            [pic.rgba[i], pic.rgba[i + 1], pic.rgba[i + 2]]
        };
        // Inside the "id" header cell: blue background somewhere, white glyph pixels somewhere.
        let (x0, y0) = (MARGIN, MARGIN + ROW_H);
        let mut blue = 0;
        let mut white = 0;
        for dy in 0..ROW_H as usize {
            for dx in 0..40 {
                match pixel(x0 + dx as f32, y0 + dy as f32) {
                    [0x2f, 0x5f, 0xb3] => blue += 1,
                    [255, 255, 255] => white += 1,
                    _ => {}
                }
            }
        }
        assert!(blue > 200, "header fill missing");
        assert!(white > 5, "header text missing: the font did not load");
    }
}
