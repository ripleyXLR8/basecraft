//! Charts in Browse and Preview: the values from `fmstore::charts::series`
//! / `series_related` and the shapes from
//! `print::chart` (shared with the PDF output); this paints them with egui.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use fmp12::layouts::{Layout, LayoutObject};
use fmstore::charts::Chart;
use print::chart::Shape;

use crate::Doc;

/// Draws `o` if it is a chart: its values from `found` (the found set) or
/// from `record`. Returns `false` for other objects.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    _ctx: &egui::Context,
    painter: &egui::Painter,
    doc: &Doc,
    layout: &Layout,
    o: &LayoutObject,
    r: Rect,
    found: &[usize],
    record: Option<usize>,
) -> bool {
    if o.kind != 13 {
        return false;
    }
    // The layout's own copy: Layout mode's Chart Setup edits show at once.
    let Some(c) = o.chart.as_deref() else {
        return false;
    };
    let to = (layout.table_occurrence & 0xFFF) as u32;
    let d = print::chart::data(&doc.db, c, to, found, record);
    paint_in(painter, c, &d, r);
    true
}

/// Layout mode's chart: sample data (CHT-01 §2.1), drawn as in Browse mode.
pub fn draw_sample(painter: &egui::Painter, doc: &Doc, c: &Chart, to: u32, r: Rect) {
    paint_in(painter, c, &print::chart::sample(&doc.db, c, to), r);
    painter
        .with_clip_rect(r.intersect(painter.clip_rect()))
        .text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            crate::i18n::tr("SAMPLE DATA"),
            egui::FontId::proportional(16.0),
            Color32::from_gray(90),
        );
}

fn paint_in(painter: &egui::Painter, c: &Chart, d: &print::chart::Data, r: Rect) {
    let at = (
        r.left() as f64,
        r.top() as f64,
        r.width() as f64,
        r.height() as f64,
    );
    paint(
        &painter.with_clip_rect(r.intersect(painter.clip_rect())),
        &print::chart::shapes(c, d, at),
    );
}

fn color(c: [f32; 4]) -> Color32 {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(c[3]))
}

fn pos(p: (f64, f64)) -> Pos2 {
    Pos2::new(p.0 as f32, p.1 as f32)
}

pub fn paint(painter: &egui::Painter, shapes: &[Shape]) {
    for s in shapes {
        match s {
            Shape::Rect {
                x,
                y,
                w,
                h,
                fill,
                stroke,
            } => {
                let r = Rect::from_min_size(pos((*x, *y)), egui::vec2(*w as f32, *h as f32));
                painter.rect_filled(r, 0.0, color(*fill));
                if let Some(s) = stroke {
                    painter.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(0.75, color(*s)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            Shape::Line {
                a,
                b,
                width,
                color: c,
            } => {
                painter.line_segment([pos(*a), pos(*b)], Stroke::new(*width as f32, color(*c)));
            }
            Shape::Polygon { points, fill } => {
                // Star-shaped from the first point: a triangle fan.
                let mut mesh = egui::Mesh::default();
                for p in points {
                    mesh.colored_vertex(pos(*p), color(*fill));
                }
                for i in 1..points.len().saturating_sub(1) as u32 {
                    mesh.add_triangle(0, i, i + 1);
                }
                painter.add(mesh);
            }
            Shape::Circle { c, r, fill, stroke } => {
                painter.circle(
                    pos(*c),
                    *r as f32,
                    color(*fill),
                    Stroke::new(1.0, color(*stroke)),
                );
            }
            Shape::Text {
                x,
                y,
                angle,
                size,
                color: c,
                text,
            } => {
                // (x, y) is the baseline's start, and the turn's centre.
                let font = egui::FontId::proportional(*size);
                let g = painter.layout_no_wrap(text.clone(), font, color(*c));
                let turn = -angle.to_radians();
                let top = egui::vec2(0.0, *size * 0.22 - g.size().y);
                let at = pos((*x, *y)) + egui::emath::Rot2::from_angle(turn) * top;
                painter.add(egui::epaint::TextShape::new(at, g, color(*c)).with_angle(turn));
            }
        }
    }
}
