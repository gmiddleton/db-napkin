//! Where the lines between columns run. Pure geometry, shared by the grid
//! on screen and the image export.

use eframe::egui::{Pos2, Rect};

use crate::sheet::{Pos, Sheet};

/// One end of a line: a column header cell, the table it heads, and the
/// highest point the table occupies (its name row, if it has one).
#[derive(Clone, Copy, Debug)]
pub struct LinkEnd {
    pub header: Rect,
    pub table: Rect,
    pub top: f32,
}

impl LinkEnd {
    /// Lines meet a header in the middle.
    pub fn x(&self) -> f32 {
        self.header.center().x
    }
}

/// Which way a line goes, and the group it shares lanes with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Route {
    /// Up and over two side-by-side tables; the y of the higher top.
    Over(f32),
    /// From the upper table's header round its side and down into the lower
    /// header; the top-left corners of the upper and lower tables.
    Around((f32, f32), (f32, f32)),
}

pub fn link_route(a: &LinkEnd, b: &LinkEnd) -> Route {
    let corner = |e: &LinkEnd| (e.table.min.x, e.table.min.y);
    if a.table.max.y <= b.top {
        Route::Around(corner(a), corner(b))
    } else if b.table.max.y <= a.top {
        Route::Around(corner(b), corner(a))
    } else {
        Route::Over(a.top.min(b.top))
    }
}

/// The line from header `a` to header `b`, entering each from above.
/// Lanes (0, 1, 2…) move runs outwards so lines sharing a table stay apart:
/// `lanes.0` for runs at the upper (or only) table, `lanes.1` at the lower one.
pub fn link_path(a: &LinkEnd, b: &LinkEnd, gap: f32, spacing: f32, lanes: (usize, usize)) -> Vec<Pos2> {
    let (ax, bx) = (a.x(), b.x());
    let off = lanes.0 as f32 * spacing;
    let off_lower = lanes.1 as f32 * spacing;
    match link_route(a, b) {
        Route::Over(top) => {
            let y = top - gap - off;
            vec![Pos2::new(ax, a.header.min.y), Pos2::new(ax, y), Pos2::new(bx, y), Pos2::new(bx, b.header.min.y)]
        }
        Route::Around(..) => {
            let (upper, lower, flipped) = if a.table.max.y <= b.top { (a, b, false) } else { (b, a, true) };
            let (ux, lx) = if flipped { (bx, ax) } else { (ax, bx) };
            let ya = upper.top - gap - off;
            let yb = lower.top - gap - off_lower;
            let xs = if lx >= upper.table.center().x {
                upper.table.max.x + gap + off
            } else {
                upper.table.min.x - gap - off
            };
            let mut pts = vec![
                Pos2::new(ux, upper.header.min.y),
                Pos2::new(ux, ya),
                Pos2::new(xs, ya),
                Pos2::new(xs, yb),
                Pos2::new(lx, yb),
                Pos2::new(lx, lower.header.min.y),
            ];
            if flipped {
                pts.reverse();
            }
            pts
        }
    }
}

/// Gives each line its lanes: how many earlier lines run along the same
/// upper table, and how many come down into the same lower table.
pub fn link_lanes(routes: &[Route]) -> Vec<(usize, usize)> {
    let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;
    routes
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let before = &routes[..i];
            match r {
                Route::Over(top) => {
                    (before.iter().filter(|o| matches!(o, Route::Over(t) if (t - top).abs() < 0.5)).count(), 0)
                }
                Route::Around(u, l) => (
                    before.iter().filter(|o| matches!(o, Route::Around(ou, _) if near(*ou, *u))).count(),
                    before.iter().filter(|o| matches!(o, Route::Around(_, ol) if near(*ol, *l))).count(),
                ),
            }
        })
        .collect()
}

/// Where a line attaches to the column `p` is in; `cell` gives a cell's
/// rectangle in whatever coordinates the line is to be drawn in.
pub fn link_end(sheet: &Sheet, cell: impl Fn(Pos) -> Rect, p: Pos) -> LinkEnd {
    match sheet.table_at(p) {
        Some(t) => {
            let t = t.rect;
            let table = cell((t.r1, t.c1)).union(cell((t.r2, t.c2)));
            let header = cell((t.r1, p.1));
            // A name written in the row above counts as part of the table.
            let named = t.r1 > 0 && (t.c1..=t.c2).any(|c| !sheet.get((t.r1 - 1, c)).is_empty());
            LinkEnd { header, table, top: if named { table.min.y - header.height() } else { table.min.y } }
        }
        None => {
            let cell = cell(p);
            LinkEnd { header: cell, table: cell, top: cell.min.y }
        }
    }
}

/// A line ready to draw: its corners from the `a` end to the `b` end, and
/// which of the two ends are "many" ends.
pub struct Line {
    pub points: Vec<Pos2>,
    pub many: (bool, bool),
}

/// Every line on the sheet. `gap` is how far lines stay from tables and
/// `spacing` how far apart lines sharing a table run.
pub fn link_lines(sheet: &Sheet, cell: impl Fn(Pos) -> Rect, gap: f32, spacing: f32) -> Vec<Line> {
    let ends: Vec<(LinkEnd, LinkEnd)> =
        sheet.links.iter().map(|l| (link_end(sheet, &cell, l.a), link_end(sheet, &cell, l.b))).collect();
    let routes: Vec<Route> = ends.iter().map(|(a, b)| link_route(a, b)).collect();
    ends.iter()
        .zip(link_lanes(&routes))
        .zip(&sheet.links)
        .map(|(((a, b), lanes), l)| Line { points: link_path(a, b, gap, spacing, lanes), many: l.many })
        .collect()
}

/// The two outer prongs of a crow's foot on a line that comes straight
/// down into a column header at `tip`: the mark of a "many" end.
pub fn crow_foot(tip: Pos2, size: f32) -> [[Pos2; 2]; 2] {
    let stem = Pos2::new(tip.x, tip.y - size);
    [[stem, Pos2::new(tip.x - size * 0.6, tip.y)], [stem, Pos2::new(tip.x + size * 0.6, tip.y)]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
    }

    /// A table at (x, y), 3 columns of 100 and 4 rows of 20; `col`'s header.
    fn end(x: f32, y: f32, col: f32, titled: bool) -> LinkEnd {
        let table = r(x, y, x + 300.0, y + 80.0);
        let header = r(x + col * 100.0, y, x + col * 100.0 + 100.0, y + 20.0);
        LinkEnd { header, table, top: if titled { y - 20.0 } else { y } }
    }

    #[test]
    fn both_ends_are_on_the_headers() {
        let a = end(0.0, 0.0, 0.0, true);
        let b = end(400.0, 300.0, 1.0, true);
        let pts = link_path(&a, &b, 10.0, 6.0, (0, 0));
        assert_eq!(pts.first().unwrap().y, a.header.min.y);
        assert_eq!(pts.last().unwrap().y, b.header.min.y);
        assert!(pts.first().unwrap().x > a.header.min.x && pts.first().unwrap().x < a.header.max.x);
        assert!(pts.last().unwrap().x > b.header.min.x && pts.last().unwrap().x < b.header.max.x);
        // Same route drawn from the other end.
        let back = link_path(&b, &a, 10.0, 6.0, (0, 0));
        assert_eq!(back.first(), pts.last());
        assert_eq!(back.last(), pts.first());
    }

    #[test]
    fn stacked_tables_go_round_the_upper_one_above_its_name() {
        let a = end(0.0, 20.0, 0.0, true); // name row from y = 0
        let b = end(100.0, 300.0, 1.0, true);
        let pts = link_path(&a, &b, 10.0, 6.0, (0, 0));
        assert_eq!(pts.len(), 6);
        assert_eq!(pts[1].y, -10.0); // above the name row
        assert_eq!(pts[2].x, 310.0); // past the upper table's right side
        assert_eq!(pts[4].y, 270.0); // above the lower table's name row
    }

    #[test]
    fn side_by_side_goes_over_the_top() {
        let a = end(0.0, 0.0, 2.0, false);
        let b = end(500.0, 40.0, 0.0, false);
        let pts = link_path(&a, &b, 10.0, 6.0, (0, 0));
        assert_eq!(pts.len(), 4);
        assert_eq!(pts[1].y, -10.0);
    }

    #[test]
    fn lines_sharing_a_table_get_separate_lanes() {
        let (d1, d2, fact) = ((0.0, 0.0), (400.0, 0.0), (100.0, 300.0));
        let routes = [
            Route::Around(d1, fact),
            Route::Around(d1, fact),
            Route::Around(d2, fact),
            Route::Over(5.0),
            Route::Over(5.0),
        ];
        assert_eq!(link_lanes(&routes), vec![(0, 0), (1, 1), (0, 2), (0, 0), (1, 0)]);
        let a = end(0.0, 20.0, 0.0, true);
        let b = end(0.0, 300.0, 1.0, true);
        let l0 = link_path(&a, &b, 10.0, 6.0, (0, 0));
        let l1 = link_path(&a, &b, 10.0, 6.0, (1, 2));
        assert_eq!(l1[1].y, l0[1].y - 6.0);
        assert_eq!(l1[2].x, l0[2].x + 6.0);
        assert_eq!(l1[4].y, l0[4].y - 12.0);
    }
}
