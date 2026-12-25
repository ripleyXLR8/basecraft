//! FileMaker's window chrome on Windows as measured (`docs/VISUAL.md`,
//! VIS-01 and VIS-02): the colours, and controls placed at fixed
//! rectangles (points from a bar's top-left corner, 1 pt = 1 px at 100 %).
//! Drawn by BaseCraft: no FileMaker artwork.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui};

/// The status toolbar's band; a 1 pt [`TOOLBAR_LINE`] follows.
pub const TOOLBAR: f32 = 58.0;
/// The layout bar's band; a 1 pt line follows.
pub const BAR: f32 = 24.0;

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const TOOLBAR_LINE: Color32 = rgb(0xDCDCDC);
pub const SEPARATOR: Color32 = rgb(0x8C8C8C);
pub const BAR_FILL: Color32 = rgb(0xF7F7F8);
pub const BAR_LINE: Color32 = rgb(0xB0B3B6);
/// Layout mode's layout bar.
pub const DARK_BAR: Color32 = rgb(0x666A6E);
pub const ICON: Color32 = rgb(0x4C4C4C);
pub const ICON_OFF: Color32 = rgb(0xA0A0A0);
pub const TEXT_OFF: Color32 = rgb(0x6D6D6D);
/// The record slider's thumb and the selected tab underline.
pub const BLUE: Color32 = rgb(0x007AD9);
pub const PANE: Color32 = rgb(0xF0F0F0);
pub const BOX_BORDER: Color32 = rgb(0xECECEC);

/// A button's fill, border and ink.
#[derive(Clone, Copy)]
pub struct Look {
    pub fill: Color32,
    pub border: Color32,
    pub ink: Color32,
}

/// Layout bar buttons and pop-up.
pub const BUTTON: Look = Look {
    fill: rgb(0xEEEEEE),
    border: rgb(0x777777),
    ink: Color32::BLACK,
};
/// The view button in use.
pub const BUTTON_ON: Look = Look {
    fill: rgb(0x888888),
    border: rgb(0x444444),
    ink: Color32::WHITE,
};
/// Layout mode's layout bar buttons.
pub const DARK_BUTTON: Look = Look {
    fill: rgb(0x555555),
    border: rgb(0x111111),
    ink: Color32::WHITE,
};
/// The record book's previous / next buttons.
pub const BOOK: Look = Look {
    fill: Color32::WHITE,
    border: rgb(0x555555),
    ink: Color32::BLACK,
};
pub const BOOK_OFF: Look = Look {
    fill: Color32::WHITE,
    border: rgb(0xCCCCCC),
    ink: rgb(0xCCCCCC),
};
/// Toolbar buttons: no frame.
pub const FLAT: Look = Look {
    fill: Color32::TRANSPARENT,
    border: Color32::TRANSPARENT,
    ink: ICON,
};

/// Windows draws its 11 px chrome text with whole-pixel advances: about
/// half a pixel wider per letter than egui's (VIS-01 captions).
pub const SPACING: f32 = 0.45;

/// `s` at `pos` (anchored by `align`) in the chrome's font with Windows'
/// spacing; where it went.
pub fn label(
    p: &egui::Painter,
    pos: Pos2,
    align: Align2,
    s: &str,
    px: f32,
    color: Color32,
) -> Rect {
    let job = egui::text::LayoutJob::single_section(
        s.to_owned(),
        egui::TextFormat {
            font_id: font(px),
            color,
            extra_letter_spacing: SPACING,
            ..Default::default()
        },
    );
    let g = p.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}

/// The chrome's font (Segoe UI where installed) at `px`.
pub fn font(px: f32) -> FontId {
    FontId::proportional(px)
}

/// `[x, y, w, h]` from `o`.
pub fn at(o: Pos2, [x, y, w, h]: [f32; 4]) -> Rect {
    Rect::from_min_size(o + egui::vec2(x, y), egui::vec2(w, h))
}

/// A line or separator: `r` filled.
pub fn line(ui: &Ui, r: Rect, color: Color32) {
    ui.painter().rect_filled(r, 0.0, color);
}

/// `s` in `rect`, vertically centred, a label for screen readers.
pub fn text(ui: &Ui, rect: Rect, s: &str, px: f32, color: Color32) -> Response {
    let id = ui
        .scope_id()
        .with(("bc_text", s, rect.min.x as i32, rect.min.y as i32));
    let r = ui.interact(rect, id, Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, s));
    label(
        ui.painter(),
        rect.left_center() - egui::vec2(0.0, 1.0),
        Align2::LEFT_CENTER,
        s,
        px,
        color,
    );
    crate::fonts::note(ui.ctx(), r.id, "Segoe UI", px);
    r
}

/// Names `r` for screen readers, as its caption does without the colon.
pub fn named(r: Response, name: &str) -> Response {
    let name = name.trim_end_matches([':', ' ', '\u{a0}']).to_owned();
    r.ctx.accesskit_node_builder(r.id, |n| n.set_label(name));
    r
}

/// A button over `rect`: `look`'s fill and 1 pt border, then `paint`
/// with the ink colour. Lighter while hovered.
pub fn button(
    ui: &Ui,
    rect: Rect,
    label: &str,
    enabled: bool,
    look: Look,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let r = ui.interact(rect, ui.scope_id().with(("bc_button", label)), sense);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
    let mut fill = look.fill;
    if enabled && r.hovered() {
        fill = if fill == Color32::TRANSPARENT {
            rgb(0xE5F1FB)
        } else {
            fill.lerp_to_gamma(Color32::WHITE, 0.35)
        };
    }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, fill);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, look.border),
        egui::StrokeKind::Inside,
    );
    paint(p, rect, look.ink);
    r
}

/// A button with `label` centred in 11 pt.
pub fn text_button(ui: &Ui, rect: Rect, label: &str, enabled: bool, look: Look) -> Response {
    let r = button(ui, rect, label, enabled, look, |p, r, c| {
        let c = if enabled { c } else { TEXT_OFF };
        self::label(p, r.center(), Align2::CENTER_CENTER, label, 11.0, c);
    });
    crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
    r
}

/// A small ▾ centred at `c`, `w` wide.
pub fn arrow(p: &egui::Painter, c: Pos2, w: f32, color: Color32) {
    let h = w / 2.0;
    p.add(egui::Shape::convex_polygon(
        vec![
            c + egui::vec2(-w / 2.0, -h / 2.0),
            c + egui::vec2(w / 2.0, -h / 2.0),
            c + egui::vec2(0.0, h / 2.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// A `<` or `>` chevron in `r`.
pub fn chevron(p: &egui::Painter, r: Rect, right: bool, color: Color32) {
    let c = r.center();
    let d = if right { 1.0 } else { -1.0 };
    let s = Stroke::new(1.6, color);
    let tip = c + egui::vec2(3.0 * d, 0.0);
    p.line_segment([c + egui::vec2(-3.0 * d, -6.0), tip], s);
    p.line_segment([tip, c + egui::vec2(-3.0 * d, 6.0)], s);
}

/// A magnifying glass in `r` (its lens in the top-left part).
pub fn glass(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.3, color);
    let rad = r.width().min(r.height()) * 0.36;
    let c = r.min + egui::vec2(rad + 1.0, rad + 1.0);
    p.circle_stroke(c, rad, s);
    let k = std::f32::consts::FRAC_1_SQRT_2;
    p.line_segment(
        [
            c + egui::vec2(rad * k, rad * k),
            r.max - egui::vec2(1.0, 1.0),
        ],
        s,
    );
}

/// A drop-down that looks like the chrome's pop-ups: `look` over `rect`,
/// `current` and a ▾, named `name`; the menu lists `items`. The index
/// picked, if any.
pub fn popup(
    ui: &mut Ui,
    rect: Rect,
    (id, name): (&str, &str),
    current: &str,
    look: Look,
    items: &[(usize, &str, bool)],
) -> Option<usize> {
    let mut picked = None;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    {
        let st = child.style_mut();
        st.spacing.interact_size.y = rect.height();
        st.spacing.button_padding = egui::vec2(4.0, 0.0);
        st.override_font_id = Some(font(11.0));
        let w = &mut st.visuals.widgets;
        for (i, v) in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open]
            .into_iter()
            .enumerate()
        {
            v.bg_fill = if i == 1 {
                look.fill.lerp_to_gamma(Color32::WHITE, 0.35)
            } else {
                look.fill
            };
            v.weak_bg_fill = v.bg_fill;
            v.bg_stroke = Stroke::new(1.0, look.border);
            v.fg_stroke.color = look.ink;
            v.corner_radius = egui::CornerRadius::ZERO;
            v.expansion = 0.0;
        }
    }
    let ink = look.ink;
    let r = egui::ComboBox::from_id_salt(id)
        .width(rect.width())
        .height(400.0)
        .icon(move |ui, r, _, _| arrow(ui.painter(), r.center(), 7.0, ink))
        .selected_text(
            egui::RichText::new(current)
                .color(look.ink)
                .extra_letter_spacing(SPACING),
        )
        .show_ui(&mut child, |ui| {
            for &(i, name, on) in items {
                if ui.selectable_label(on, name).clicked() {
                    picked = Some(i);
                }
            }
        });
    crate::fonts::note(ui.ctx(), r.response.id, "Segoe UI", 11.0);
    named(r.response, name);
    picked
}

/// A layout object for screen readers and the visual tests: a text object
/// as a label, a field by its occurrence and name, a portal by its
/// occurrence (`r`: where it is drawn).
pub fn object_node(
    ui: &Ui,
    doc: &crate::Doc,
    o: &fmp12::layouts::LayoutObject,
    lk: &crate::look::Look,
    r: Rect,
) {
    use fmp12::layouts::kind;
    let occurrence = |to: u64| {
        let to = (to & 0xFFF) as u32;
        let name = doc.db.occurrences.iter().find(|x| x.id == to)?.name.clone();
        Some((to, name))
    };
    let (role, label) = match o.kind {
        kind::TEXT => (
            egui::Role::GenericContainer,
            o.text.clone().filter(|t| !t.contains("<<")),
        ),
        kind::FIELD => (
            egui::Role::GenericContainer,
            o.field.and_then(|(to, f, _)| {
                let (to, name) = occurrence(to)?;
                let field = doc.db.table_of(to)?.field(f as u32)?;
                Some(format!("{name}::{}", field.name))
            }),
        ),
        kind::PORTAL => (
            egui::Role::Group,
            o.portal.and_then(|(to, ..)| Some(occurrence(to)?.1)),
        ),
        _ => return,
    };
    let Some(label) = label else { return };
    let id = ui
        .scope_id()
        .with(("bc_object", o.id, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, Sense::hover());
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(role, true, &label);
        if o.kind == kind::TEXT {
            // A text object's words as its value, not a name: the field
            // it labels already has that name.
            info.label = None;
            info.current_text_value = Some(label.clone());
        }
        info
    });
    let family = lk.family.as_deref().and_then(|f| f.split(',').next());
    crate::fonts::note(ui.ctx(), id, family.unwrap_or("Segoe UI"), lk.font_size);
}

/// A painted region named for screen readers and the visual tests.
pub fn region(ui: &Ui, rect: Rect, label: &str) {
    let r = ui.interact(
        rect,
        ui.scope_id().with(("bc_region", label)),
        Sense::hover(),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, label));
    crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
}

/// LAY-02 v1.13 §2.11 (X20): a field's vertical scroll bar at the right
/// of `r`, drawn as [`portal_bar`]'s arrows on Windows' 17-point track
/// (LAY-06's scroll bar width). 🔸 *Pendant le défilement* is not stored
/// yet: always shown.
pub fn field_bar(p: &egui::Painter, r: Rect) {
    let w = fmstore::layouts::SCROLL_BAR as f32;
    let col = Rect::from_x_y_ranges((r.right() - w)..=r.right(), r.top()..=r.bottom());
    p.rect_filled(col, 0.0, rgb(0xF0F0F0));
    let s = Stroke::new(1.0, rgb(0x606060));
    let c = col.center_top() + egui::vec2(0.0, 6.0);
    p.line_segment([c + egui::vec2(-3.0, 1.5), c + egui::vec2(0.0, -1.5)], s);
    p.line_segment([c + egui::vec2(0.0, -1.5), c + egui::vec2(3.0, 1.5)], s);
    let c = col.center_bottom() - egui::vec2(0.0, 6.0);
    p.line_segment([c + egui::vec2(-3.0, -1.5), c + egui::vec2(0.0, 1.5)], s);
    p.line_segment([c + egui::vec2(0.0, 1.5), c + egui::vec2(3.0, -1.5)], s);
}

/// A portal's scroll column as FileMaker draws it on Windows (VIS-01 §6):
/// 30 pt inside the border at the right, ˄ and ˅ in light grey. Returns
/// where the rows end. Nothing without the scroll bar option.
pub fn portal_bar(
    p: &egui::Painter,
    o: &fmp12::layouts::LayoutObject,
    r: Rect,
    border: f32,
) -> f32 {
    use fmp12::layouts::portal_flags as pf;
    let f = o.portal_flags;
    if f & pf::SCROLL_BAR == 0 || f & pf::WHEN_SCROLLING != 0 {
        return r.right() - border;
    }
    let col = Rect::from_x_y_ranges(
        (r.right() - border - 30.0)..=(r.right() - border),
        (r.top() + border)..=(r.bottom() - border),
    );
    p.rect_filled(col, 0.0, Color32::WHITE);
    let s = Stroke::new(1.0, rgb(0xC0C0C0));
    let c = col.center_top() + egui::vec2(0.0, 15.0);
    p.line_segment([c + egui::vec2(-5.0, 2.5), c + egui::vec2(0.0, -2.5)], s);
    p.line_segment([c + egui::vec2(0.0, -2.5), c + egui::vec2(5.0, 2.5)], s);
    let c = col.center_bottom() - egui::vec2(0.0, 15.0);
    p.line_segment([c + egui::vec2(-5.0, -2.5), c + egui::vec2(0.0, 2.5)], s);
    p.line_segment([c + egui::vec2(0.0, 2.5), c + egui::vec2(5.0, -2.5)], s);
    col.left()
}
