//! The drawn Mermaid diagram for the preview pane: boxes for tables,
//! lines for connections, placed in layers with the tables that are
//! referenced above the ones that refer to them.
//!
//! This is a plain re-drawing in Mermaid's class diagram style, not
//! Mermaid itself, so spacing and line routes differ a little from what
//! Mermaid's own renderer would make of the same text.

use crate::mermaid::Model;

pub const PAD: f32 = 10.0;
pub const TITLE_H: f32 = 28.0;
pub const ROW_H: f32 = 18.0;
const MIN_W: f32 = 90.0;
const GAP_X: f32 = 24.0;
const GAP_Y: f32 = 56.0;
const MARGIN: f32 = 16.0;
/// Room on the right of the diagram for lines from a table to itself.
const LOOP: f32 = 30.0;
const PARALLEL: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Node {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Where the way out of the box from `inside` towards `to` crosses its edge.
    fn exit(&self, inside: (f32, f32), to: (f32, f32)) -> (f32, f32) {
        let (dx, dy) = (to.0 - inside.0, to.1 - inside.1);
        let tx = if dx > 0.0 {
            (self.x + self.w - inside.0) / dx
        } else if dx < 0.0 {
            (self.x - inside.0) / dx
        } else {
            f32::INFINITY
        };
        let ty = if dy > 0.0 {
            (self.y + self.h - inside.1) / dy
        } else if dy < 0.0 {
            (self.y - inside.1) / dy
        } else {
            f32::INFINITY
        };
        let t = tx.min(ty).clamp(0.0, 1.0);
        (inside.0 + dx * t, inside.1 + dy * t)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub points: Vec<(f32, f32)>,
    pub label: String,
    pub label_at: (f32, f32),
    /// "1" or "*" next to each end, where the ends were marked.
    pub ends: Vec<((f32, f32), &'static str)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub width: f32,
    pub height: f32,
}

/// Places the diagram. `measure(text, bold)` gives a text's width, and
/// `max_width` is how wide a row of boxes may get before it wraps.
pub fn layout(model: &Model, measure: &dyn Fn(&str, bool) -> f32, max_width: f32) -> Layout {
    let n = model.tables.len();
    if n == 0 {
        return Layout::default();
    }

    // Box sizes.
    let sizes: Vec<(f32, f32)> = model
        .tables
        .iter()
        .map(|t| {
            let widest = t.members.iter().map(|m| measure(m, false)).fold(measure(&t.name, true), f32::max);
            let h = TITLE_H + if t.members.is_empty() { 0.0 } else { t.members.len() as f32 * ROW_H + 10.0 };
            ((widest + 2.0 * PAD).max(MIN_W), h)
        })
        .collect();

    // Layers: a table sits below the tables it refers to.
    let refs: Vec<(usize, usize)> =
        model.links.iter().filter(|l| l.a != l.b).map(|l| (if l.child == l.a { l.b } else { l.a }, l.child)).collect();
    let mut layer = vec![0usize; n];
    for _ in 0..n {
        let mut moved = false;
        for &(parent, child) in &refs {
            if layer[child] <= layer[parent] && layer[parent] + 1 < n {
                layer[child] = layer[parent] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let mut used: Vec<usize> = layer.clone();
    used.sort_unstable();
    used.dedup();
    for l in layer.iter_mut() {
        *l = used.binary_search(l).unwrap();
    }
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); used.len()];
    for i in 0..n {
        layers[layer[i]].push(i);
    }

    // Order within layers: nearer their neighbours' average position.
    let neighbours = |i: usize| -> Vec<usize> {
        refs.iter().filter_map(|&(p, c)| if p == i { Some(c) } else if c == i { Some(p) } else { None }).collect()
    };
    for _ in 0..4 {
        for li in 0..layers.len() {
            let mut position = vec![0.0f32; n];
            for row in &layers {
                for (k, &i) in row.iter().enumerate() {
                    position[i] = k as f32;
                }
            }
            let key = |i: usize| -> f32 {
                let around: Vec<f32> = neighbours(i).into_iter().filter(|&o| layer[o] != li).map(|o| position[o]).collect();
                if around.is_empty() {
                    position[i]
                } else {
                    around.iter().sum::<f32>() / around.len() as f32
                }
            };
            let mut row = layers[li].clone();
            row.sort_by(|&a, &b| key(a).total_cmp(&key(b)));
            layers[li] = row;
        }
    }

    // Rows: a layer wider than max_width wraps onto further rows.
    let widest_box = sizes.iter().map(|s| s.0).fold(0.0, f32::max);
    let limit = max_width.max(widest_box + 2.0 * MARGIN) - 2.0 * MARGIN;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for row in &layers {
        let mut current: Vec<usize> = Vec::new();
        let mut used_w = 0.0;
        for &i in row {
            let add = sizes[i].0 + if current.is_empty() { 0.0 } else { GAP_X };
            if !current.is_empty() && used_w + add > limit {
                rows.push(std::mem::take(&mut current));
                used_w = 0.0;
            }
            used_w += sizes[i].0 + if current.is_empty() { 0.0 } else { GAP_X };
            current.push(i);
        }
        rows.push(current);
    }
    let row_width = |r: &Vec<usize>| r.iter().map(|&i| sizes[i].0).sum::<f32>() + GAP_X * r.len().saturating_sub(1) as f32;
    let inner = rows.iter().map(row_width).fold(0.0, f32::max);
    let has_loop = model.links.iter().any(|l| l.a == l.b);

    let mut nodes = vec![Node { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }; n];
    let mut y = MARGIN;
    for r in &rows {
        let mut x = MARGIN + (inner - row_width(r)) / 2.0;
        let tallest = r.iter().map(|&i| sizes[i].1).fold(0.0, f32::max);
        for &i in r {
            nodes[i] = Node { x, y, w: sizes[i].0, h: sizes[i].1 };
            x += sizes[i].0 + GAP_X;
        }
        y += tallest + GAP_Y;
    }
    let height = y - GAP_Y + MARGIN;
    let width = inner + 2.0 * MARGIN + if has_loop { LOOP } else { 0.0 };

    // Lines. Several between the same two tables are spread apart.
    let mut edges = Vec::new();
    let mut seen: Vec<(usize, usize)> = Vec::new();
    for l in &model.links {
        let key = (l.a.min(l.b), l.a.max(l.b));
        let nth = seen.iter().filter(|&&k| k == key).count();
        let of = model.links.iter().filter(|o| (o.a.min(o.b), o.a.max(o.b)) == key).count();
        seen.push(key);
        let marked = l.many.0 || l.many.1;
        let mark = |many: bool| if many { "*" } else { "1" };
        let (na, nb) = (&nodes[l.a], &nodes[l.b]);

        if l.a == l.b {
            let grow = 10.0 * nth as f32;
            let (top, bottom) = (na.y + na.h * 0.3, na.y + na.h * 0.7);
            let out = na.x + na.w + 18.0 + grow;
            let points = vec![(na.x + na.w, top), (out, top), (out, bottom), (na.x + na.w, bottom)];
            let ends = if marked {
                vec![((na.x + na.w + 8.0, top - 7.0), mark(l.many.0)), ((na.x + na.w + 8.0, bottom + 8.0), mark(l.many.1))]
            } else {
                Vec::new()
            };
            edges.push(Edge { points, label: l.label.clone(), label_at: (out + 4.0, (top + bottom) / 2.0), ends });
            continue;
        }

        let (mut ca, mut cb) = (na.center(), nb.center());
        let (dx, dy) = (cb.0 - ca.0, cb.1 - ca.1);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let off = (nth as f32 - (of as f32 - 1.0) / 2.0) * PARALLEL;
        let (px, py) = (-dy / len * off, dx / len * off);
        let limit_a = (na.w.min(na.h) / 2.0 - 2.0).max(0.0);
        let limit_b = (nb.w.min(nb.h) / 2.0 - 2.0).max(0.0);
        ca = (ca.0 + px.clamp(-limit_a, limit_a), ca.1 + py.clamp(-limit_a, limit_a));
        cb = (cb.0 + px.clamp(-limit_b, limit_b), cb.1 + py.clamp(-limit_b, limit_b));
        let (pa, pb) = (na.exit(ca, cb), nb.exit(cb, ca));
        let (ux, uy) = ((pb.0 - pa.0) / len, (pb.1 - pa.1) / len);
        let near = |p: (f32, f32), s: f32| (p.0 + ux * 14.0 * s - uy * 9.0, p.1 + uy * 14.0 * s + ux * 9.0);
        let ends = if marked { vec![(near(pa, 1.0), mark(l.many.0)), (near(pb, -1.0), mark(l.many.1))] } else { Vec::new() };
        let label_at = ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0);
        edges.push(Edge { points: vec![pa, pb], label: l.label.clone(), label_at, ends });
    }

    Layout { nodes, edges, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::{ModelLink, ModelTable};

    fn table(name: &str, members: &[&str]) -> ModelTable {
        ModelTable { name: name.to_string(), members: members.iter().map(|m| m.to_string()).collect() }
    }

    fn link(a: usize, b: usize, child: usize, many: (bool, bool)) -> ModelLink {
        ModelLink { a, b, child, label: "k".into(), many }
    }

    /// Every character is 7 points wide.
    fn measure(s: &str, _bold: bool) -> f32 {
        s.chars().count() as f32 * 7.0
    }

    #[test]
    fn referenced_tables_sit_above_the_ones_that_refer_to_them() {
        let model = Model {
            tables: vec![table("orders", &["id", "user_id"]), table("users", &["id"]), table("items", &["order_id"])],
            // orders -> users, items -> orders
            links: vec![link(0, 1, 0, (true, false)), link(2, 0, 2, (true, false))],
        };
        let l = layout(&model, &measure, 800.0);
        let (orders, users, items) = (&l.nodes[0], &l.nodes[1], &l.nodes[2]);
        assert!(users.y < orders.y && orders.y < items.y);
        assert_eq!(l.edges.len(), 2);
        // Marked ends are written as 1 and *.
        let marks: Vec<&str> = l.edges[0].ends.iter().map(|e| e.1).collect();
        assert_eq!(marks, ["*", "1"]);
        // The line leaves each box at its edge.
        let top = l.edges[0].points[0];
        assert!((top.1 - orders.y).abs() < 0.01 || (top.1 - (orders.y + orders.h)).abs() < 0.01);
    }

    #[test]
    fn tables_with_no_connections_wrap_into_rows() {
        let model = Model { tables: (0..6).map(|i| table(&format!("t{i}"), &["id"])).collect(), links: vec![] };
        let wide = layout(&model, &measure, 2000.0);
        let narrow = layout(&model, &measure, 260.0);
        assert!(wide.height < narrow.height);
        assert!(narrow.width < wide.width);
        // Nothing overlaps.
        for (i, a) in narrow.nodes.iter().enumerate() {
            for b in &narrow.nodes[i + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y);
            }
        }
    }

    #[test]
    fn cycles_and_self_links_do_not_hang() {
        let model = Model {
            tables: vec![table("a", &["id"]), table("b", &["id"])],
            links: vec![link(0, 1, 0, (false, false)), link(1, 0, 1, (false, false)), link(0, 0, 0, (true, false))],
        };
        let l = layout(&model, &measure, 800.0);
        assert_eq!(l.edges.len(), 3);
        assert_eq!(l.edges[2].points.len(), 4);
        // The loop stays inside the drawing.
        assert!(l.edges[2].points.iter().all(|p| p.0 <= l.width));
    }
}
