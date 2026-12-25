//! FileMaker's WPF dialogs on Windows as measured (`docs/VISUAL.md`,
//! VIS-03 to VIS-05): a dialog window titled by the OS, its controls at
//! the sheets' rectangles (capture pixels, 1 pt = 1 px at 100 %) in
//! Segoe UI 12 px. Drawn by BaseCraft: no FileMaker artwork.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Response, Role, Sense, Stroke, Ui, vec2};

use crate::chrome::{font, rgb};

pub const BG: Color32 = rgb(0xF0F0F0);
pub const INK: Color32 = Color32::BLACK;
pub const INK_OFF: Color32 = rgb(0x838383);
/// List rows' text.
pub const ROW_INK: Color32 = rgb(0x042271);
pub const TAB_LINE: Color32 = rgb(0xACACAC);
pub const PX: f32 = 12.0;
/// The client area's origin in the sheets' captures (Windows' frame and
/// title bar above and left of it).
pub const CLIENT: egui::Vec2 = vec2(1.0, 31.0);

/// A modal dialog titled `title` with a `size` client area. On the desktop
/// it is its own OS window (an egui viewport) and the main window waits
/// behind it; where viewports are embedded (the browser, the tests) it is
/// drawn in the main window under a title strip. `add` gets the client
/// area. Whether the window's close box was clicked.
pub fn dialog(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    add: impl FnMut(&mut Ui),
) -> bool {
    dialog_with(ctx, key, title, size, [false, true, true, false], add)
}

/// [`dialog`] without the title bar's close box (VIS-53, VIS-54).
pub fn dialog_no_close(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    add: impl FnMut(&mut Ui),
) {
    dialog_with(ctx, key, title, size, [false, true, false, false], add);
}

/// [`dialog`] without the main window waiting behind it (Find/Replace,
/// VIS-18: the records stay editable).
pub fn modeless_dialog(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    add: impl FnMut(&mut Ui),
) -> bool {
    dialog_with(ctx, key, title, size, [false, false, true, false], add)
}

/// A resizable modal dialog (only a close box; VIS-31, VIS-52): as
/// [`dialog`], `size` its smallest client area. Draw [`grip`] in it.
pub fn sizable_dialog(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    add: impl FnMut(&mut Ui),
) -> bool {
    dialog_with(ctx, key, title, size, [true, true, true, false], add)
}

/// A resizable, modeless window (minimise and maximise boxes; VIS-06):
/// as [`dialog`], `size` its smallest client area; `add` gets the client
/// area at its current size.
pub fn window(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    add: impl FnMut(&mut Ui),
) -> bool {
    dialog_with(ctx, key, title, size, [true, false, true, false], add)
}

fn dialog_with(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    [resizable, modal, close_box, centred]: [bool; 4],
    mut add: impl FnMut(&mut Ui),
) -> bool {
    let id = egui::Id::NULL.with(key);
    let mut closed = false;
    // Escape closes a modal dialog as its close box does.
    let mut add = |ui: &mut Ui| {
        // (Asked first: a menu open in it closes itself with the key.)
        let front = in_front(ui);
        add(ui);
        close_box
            && modal
            && front
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    };
    // (The browser draws every dialog at its size, centred.)
    #[cfg(target_arch = "wasm32")]
    let _ = (resizable, centred);
    #[cfg(not(target_arch = "wasm32"))]
    if !ctx.embed_viewports() {
        if modal {
            egui::Modal::new(id)
                .frame(egui::Frame::NONE)
                .backdrop_color(Color32::TRANSPARENT)
                .show(ctx, |_| {});
        }
        let mut b = egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size(size)
            .with_resizable(resizable)
            .with_minimize_button(resizable && !modal)
            .with_maximize_button(resizable && !modal)
            .with_close_button(close_box)
            .with_app_id("basecraft");
        if let Some(i) = crate::icon() {
            b = b.with_icon(i);
        }
        // Centred on the window it was opened from, frame included.
        if let Some(w) = ctx.input(|i| i.viewport().outer_rect).filter(|_| centred) {
            let outer = vec2(size[0] + 2.0 * CLIENT.x, size[1] + CLIENT.y + CLIENT.x);
            b = b.with_position((w.min + (w.size() - outer) / 2.0).round());
        }
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(key), b, |ui, _| {
            closed = ui.input(|i| i.viewport().close_requested());
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(BG))
                .show(ui, |ui| closed |= add(ui));
        });
        return closed;
    }
    let body = |ui: &mut Ui| {
        let outer = vec2(size[0] + 2.0 * CLIENT.x, size[1] + CLIENT.y + CLIENT.x);
        let (outer, _) = ui.allocate_exact_size(outer, Sense::hover());
        let client = Rect::from_min_size(outer.min + CLIENT, size.into());
        let p = ui.painter();
        p.rect_filled(outer, 0.0, Color32::WHITE);
        p.rect_stroke(
            outer,
            0.0,
            Stroke::new(1.0, rgb(0x8C8C8C)),
            egui::StrokeKind::Inside,
        );
        let t = p.text(
            outer.min + vec2(12.0, CLIENT.y / 2.0),
            Align2::LEFT_CENTER,
            title,
            font(PX),
            INK,
        );
        // Named, as the OS names the window.
        ui.interact(t, id.with("title"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, title));
        let x = Rect::from_min_size(
            egui::pos2(outer.right() - 46.0, outer.top() + 1.0),
            vec2(45.0, CLIENT.y - 1.0),
        );
        if close_box {
            let xr = ui.interact(x, id.with("close"), Sense::click());
            // Named as egui names a window's close button.
            xr.widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, "Close window"));
            if xr.hovered() {
                p.rect_filled(x, 0.0, rgb(0xE81123));
            }
            let (c, s) = (x.center(), Stroke::new(1.0, INK));
            p.line_segment([c - vec2(5.0, 5.0), c + vec2(5.0, 5.0)], s);
            p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s);
            closed = xr.clicked();
        }
        p.rect_filled(client, 0.0, BG);
        ui.ctx()
            .data_mut(|d| d.insert_temp(id.with("client"), client));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(client));
        closed |= add(&mut child);
    };
    if !modal {
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, body);
    } else {
        egui::Modal::new(id)
            .frame(egui::Frame::NONE)
            .show(ctx, body);
    }
    closed
}

/// A tool window (not modal) titled `title` with a `size` client area: on
/// the desktop its own resizable OS window; where viewports are embedded
/// (the browser, the tests) an egui window with no margin around the
/// client area. `add` gets the client area; `open` goes false when the
/// window's close box is clicked.
pub fn tool_window(
    ctx: &egui::Context,
    key: &'static str,
    title: &str,
    size: [f32; 2],
    open: &mut bool,
    mut add: impl FnMut(&mut Ui),
) {
    let id = egui::Id::NULL.with(key);
    #[cfg(not(target_arch = "wasm32"))]
    if !ctx.embed_viewports() {
        let mut b = egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size([size[0].min(640.0), size[1].min(400.0)])
            .with_app_id("basecraft");
        if let Some(i) = crate::icon() {
            b = b.with_icon(i);
        }
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(key), b, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                *open = false;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(BG))
                .show(ui, |ui| add(ui));
        });
        return;
    }
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(0);
    egui::Window::new(title)
        .id(id)
        .open(open)
        .frame(frame)
        .default_pos([8.0, 24.0])
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            let (client, _) = ui.allocate_exact_size(size.into(), Sense::hover());
            ui.ctx()
                .data_mut(|d| d.insert_temp(id.with("client"), client));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(client));
            child.set_clip_rect(client);
            add(&mut child);
        });
}

/// A Win32 dialog's font over these helpers until [`plain_face`]: the
/// font its controls report (`name`, noted for the visual tests) drawn
/// in the installed `family` at `px` px (VIS-101: « MS Shell Dlg » 11 px,
/// which Windows draws in Microsoft Sans Serif).
pub fn set_face(ctx: &egui::Context, name: &'static str, family: &str, px: f32) {
    let fam = crate::fonts::family(Some(family), false, false).0;
    let f = egui::FontId::new(px, fam);
    ctx.data_mut(|d| d.insert_temp(face_id(), (name, f)));
}

/// Back to the WPF dialogs' Segoe UI 12 px.
pub fn plain_face(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<(&'static str, egui::FontId)>(face_id()));
}

fn face_id() -> egui::Id {
    egui::Id::NULL.with("wpf_face")
}

/// The helpers' font: [`set_face`]'s, else Segoe UI 12 px.
fn face(ctx: &egui::Context) -> egui::FontId {
    ctx.data(|d| d.get_temp::<(&'static str, egui::FontId)>(face_id()))
        .map_or_else(|| font(PX), |f| f.1)
}

/// Notes [`set_face`]'s font for widget `id` (the visual tests).
fn note_face(ctx: &egui::Context, id: egui::Id) {
    if let Some((name, f)) = ctx.data(|d| d.get_temp::<(&'static str, egui::FontId)>(face_id())) {
        crate::fonts::note(ctx, id, name, f.size);
    }
}

/// The sheets' capture origin for a dialog's client `ui`.
pub fn origin(ui: &Ui) -> Pos2 {
    ui.max_rect().min - CLIENT
}

/// `[x, y, w, h]` in capture pixels from origin `o`.
pub fn at(o: Pos2, r: [f32; 4]) -> Rect {
    crate::chrome::at(o, r)
}

/// `s` laid out as Windows draws the dialogs' text: whole-pixel advances
/// (hinted Segoe UI: each glyph's advance rounded), no kerning; wrapped at
/// `wrap` if given; lines `line_h` apart if given.
fn layout(
    ui: &Ui,
    s: &str,
    ink: Color32,
    wrap: Option<f32>,
    line_h: Option<f32>,
) -> std::sync::Arc<egui::Galley> {
    layout_in(ui.ctx(), s, ink, wrap, line_h)
}

fn layout_in(
    ctx: &egui::Context,
    s: &str,
    ink: Color32,
    wrap: Option<f32>,
    line_h: Option<f32>,
) -> std::sync::Arc<egui::Galley> {
    let fid = face(ctx);
    let mut job = egui::text::LayoutJob::default();
    ctx.fonts_mut(|f| {
        let mut buf = [0; 4];
        for c in s.chars() {
            let adv = f.glyph_width(&fid, c);
            let fmt = egui::TextFormat {
                font_id: fid.clone(),
                color: ink,
                extra_letter_spacing: adv.round() - adv,
                line_height: line_h,
                ..Default::default()
            };
            job.append(c.encode_utf8(&mut buf), 0.0, fmt);
        }
    });
    if let Some(w) = wrap {
        job.wrap.max_width = w;
    }
    ctx.fonts_mut(|f| f.layout_job(job))
}

fn galley(ui: &Ui, s: &str, ink: Color32) -> std::sync::Arc<egui::Galley> {
    layout(ui, s, ink, None, None)
}

/// `s` centred on `c`.
fn centred(ui: &Ui, c: Pos2, s: &str, ink: Color32) {
    let g = galley(ui, s, ink);
    let at = Align2::CENTER_CENTER.anchor_size(c, g.size()).min.round();
    ui.painter().galley(at, g, ink);
}

/// The width of `s` in the dialogs' font.
pub fn width(ui: &Ui, s: &str) -> f32 {
    text_width(ui.ctx(), s)
}

fn text_width(ctx: &egui::Context, s: &str) -> f32 {
    layout_in(ctx, s, INK, None, None).size().x.round()
}

/// The widest line of `msg` wrapped at word boundaries below `limit` px,
/// as [`alert`] wraps it (LAY-03 v1.14 V76).
pub fn wrapped_width(ctx: &egui::Context, msg: &str, limit: f32) -> f32 {
    breaks(ctx, msg, limit)
        .lines()
        .map(|l| text_width(ctx, l))
        .fold(0.0, f32::max)
}

/// The height of `s` wrapped at `width` px, as [`para`] draws it.
pub fn wrapped_height(ctx: &egui::Context, s: &str, width: f32) -> f32 {
    layout_in(ctx, s, INK, Some(width + 2.0), None)
        .size()
        .y
        .round()
}

/// `s` with its top-left at `(x, y)`: a 15 px high text box; clicks reach it.
pub fn text(ui: &Ui, o: Pos2, x: f32, y: f32, s: &str, ink: Color32) -> Response {
    let r = at(o, [x, y, width(ui, s), 15.0]);
    text_in(ui, r, s, s, ink)
}

/// [`text`] that takes no click (hover only): a caption drawn over a
/// button, still named for the measurements; a click on it is the
/// button's.
pub fn caption(ui: &Ui, o: Pos2, x: f32, y: f32, s: &str, ink: Color32) {
    let r = at(o, [x, y, width(ui, s), 15.0]);
    let id = ui.scope_id().with(("wpf_caption", s, r.min.x as i32));
    let resp = ui.interact(r, id, Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    note_face(ui.ctx(), resp.id);
    ui.painter()
        .galley(r.min - vec2(0.0, 1.0), galley(ui, s, ink), ink);
}

/// `s` painted with its top-left at `(x, y)`, no widget: a caption
/// FileMaker does not expose (a column header's, a drop-down's label).
pub fn ink(ui: &Ui, o: Pos2, x: f32, y: f32, s: &str, ink: Color32) {
    let g = galley(ui, s, ink);
    ui.painter().galley(o + vec2(x, y - 1.0), g, ink);
}

/// [`ink`] ending at `right`.
pub fn ink_right(ui: &Ui, o: Pos2, right: f32, y: f32, s: &str) {
    ink(ui, o, right - width(ui, s), y, s, INK);
}

/// `s` ending at `right`.
pub fn text_right(ui: &Ui, o: Pos2, right: f32, y: f32, s: &str) -> Response {
    let w = width(ui, s);
    text(ui, o, right - w, y, s, INK)
}

/// `shown` (cut to `r` with « ... » if longer) in `r`, named `s`.
pub fn text_in(ui: &Ui, r: Rect, s: &str, shown: &str, ink: Color32) -> Response {
    cut_in(ui, r, s, shown, ink, "...")
}

/// [`cell`] cut with « ... » as the WPF lists cut (VIS-90), its
/// rectangle the text shown.
pub fn cell_dots(ui: &Ui, r: Rect, width: f32, s: &str, ink: Color32) -> Response {
    let mut shown = s.to_owned();
    let mut base = s.to_owned();
    while self::width(ui, &shown) > width && base.pop().is_some() {
        shown = format!("{}...", base.trim_end());
    }
    let r = Rect::from_min_size(r.min, vec2(self::width(ui, &shown), r.height()));
    cut_in(ui, r, s, &shown, ink, "...")
}

/// A list cell: `s` from `r`'s left, cut with « … » to `width`, named
/// `s`; its rectangle is the text's, at most `width`.
pub fn cell(ui: &Ui, r: Rect, width: f32, s: &str, ink: Color32) -> Response {
    let r = Rect::from_min_size(r.min, vec2(self::width(ui, s).min(width), r.height()));
    cut_in(ui, r, s, s, ink, "…")
}

/// A list cell of column `column`: `s` cut with « … » to `width`, the
/// cell named after its column with `s` as its value (VIS-60); its
/// rectangle is the text shown.
pub fn column_cell(ui: &Ui, r: Rect, width: f32, column: &str, s: &str, ink: Color32) -> Response {
    let mut shown = s.to_owned();
    let mut g = galley(ui, &shown, ink);
    while g.size().x > width && shown.pop().is_some() {
        g = galley(ui, &format!("{}…", shown.trim_end()), ink);
    }
    let r = Rect::from_min_size(r.min, vec2(g.size().x.round(), r.height()));
    let id = ui
        .scope_id()
        .with(("wpf_cell", column, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| {
        // (A label's name would be its value: a cell keeps both.)
        let mut i = egui::WidgetInfo::labeled(Role::Cell, true, column);
        i.current_text_value = Some(s.to_owned());
        i
    });
    ui.painter().galley(r.min - vec2(0.0, 1.0), g, ink);
    resp
}

fn cut_in(ui: &Ui, r: Rect, s: &str, shown: &str, ink: Color32, dots: &str) -> Response {
    let id = ui
        .scope_id()
        .with(("wpf_text", s, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    note_face(ui.ctx(), resp.id);
    let mut shown = shown.to_owned();
    let mut g = galley(ui, &shown, ink);
    while g.size().x > r.width() + 2.0 && shown.pop().is_some() {
        g = galley(ui, &format!("{}{dots}", shown.trim_end()), ink);
    }
    ui.painter().galley(r.min - vec2(0.0, 1.0), g, ink);
    resp
}

/// `s` wrapped in `r`, named `s`.
pub fn para(ui: &Ui, r: Rect, s: &str) {
    para_named(ui, r, s, s);
}

/// `shown` wrapped in `r`, named `s`.
pub fn para_named(ui: &Ui, r: Rect, s: &str, shown: &str) {
    let resp = ui.interact(r, ui.scope_id().with(("wpf_para", s)), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    note_face(ui.ctx(), resp.id);
    // (egui counts a little more than the advances when wrapping.)
    let g = layout(ui, shown, INK, Some(r.width() + 2.0), None);
    ui.painter().galley(r.min - vec2(0.0, 1.0), g, INK);
}

/// `shown` (the sheets' measured line breaks, VIS-21) in `r`, named `s`;
/// `s` wrapped at `r`'s width instead when a line of `shown` does not fit
/// (another font): forced breaks and wrapping are never mixed.
pub fn para_lines(ui: &Ui, r: Rect, s: &str, shown: &str) -> Response {
    let resp = ui.interact(r, ui.scope_id().with(("wpf_para", s)), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    let fits = shown.lines().all(|x| width(ui, x) <= r.width() + 2.0);
    let shown = if fits { shown } else { s };
    let g = layout(ui, shown, INK, Some(r.width() + 2.0), Some(15.0));
    ui.painter().galley(r.min - vec2(0.0, 1.0), g, INK);
    resp
}

/// A check box over `r` whose caption `shown` takes several lines (its own
/// breaks, else wrapped): the box beside the first line; named `label`.
pub fn check_lines(
    ui: &Ui,
    r: Rect,
    label: &str,
    shown: &str,
    on: &mut bool,
    enabled: bool,
) -> Response {
    let resp = toggle(ui, r, label, *on, enabled, Role::CheckBox, false);
    let b = Rect::from_min_size(r.min + vec2(0.0, 1.0), vec2(13.0, 13.0));
    check_box(ui.painter(), b, *on, enabled);
    let ink = if enabled { INK } else { rgb(0x6D6D6D) };
    let g = layout(ui, shown, ink, Some(r.width() - 19.0 + 2.0), Some(15.0));
    ui.painter().galley(r.min + vec2(19.0, -1.0), g, ink);
    if resp.clicked() {
        *on = !*on;
    }
    resp
}

/// `s` in the installed Segoe UI's `bold` and/or `italic` face, 12 px.
fn styled_galley(
    ui: &Ui,
    s: &str,
    ink: Color32,
    [bold, italic]: [bool; 2],
    wrap: f32,
) -> std::sync::Arc<egui::Galley> {
    let (fam, ..) = crate::fonts::family(Some("Segoe UI"), bold, italic);
    let fid = egui::FontId::new(PX, fam);
    ui.painter().layout(s.to_owned(), fid, ink, wrap)
}

/// The width of `s` in [`styled`]'s face.
pub fn styled_width(ui: &Ui, s: &str, face: [bool; 2]) -> f32 {
    styled_galley(ui, s, INK, face, f32::INFINITY)
        .size()
        .x
        .round()
}

/// `s` in Segoe UI `[bold, italic]`, wrapped in `r`, named `s`; clicks
/// reach it.
pub fn styled(ui: &Ui, r: Rect, s: &str, ink: Color32, face: [bool; 2]) -> Response {
    let id = ui
        .scope_id()
        .with(("wpf_styled", s, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    let g = styled_galley(ui, s, ink, face, r.width() + 2.0);
    ui.painter().galley(r.min - vec2(0.0, 1.0), g, ink);
    resp
}

/// A push button: fill and 1 px border; the default button's border blue.
pub fn button(ui: &Ui, r: Rect, label: &str, enabled: bool, default: bool) -> Response {
    let (resp, ink) = button_face(ui, r, label, enabled, default);
    centred(ui, r.center(), label, ink);
    resp
}

/// A push button named `label` with no caption (an icon drawn over it).
pub fn bare_button(ui: &Ui, r: Rect, label: &str, enabled: bool) -> Response {
    button_face(ui, r, label, enabled, false).0
}

/// A push button with a 16 px icon (`icon` paints it in its square)
/// `inset` px in, its caption centred on the rest less `right` px.
pub fn icon_button(
    ui: &Ui,
    r: Rect,
    label: &str,
    enabled: bool,
    [inset, right]: [f32; 2],
    icon: impl FnOnce(&egui::Painter, Rect),
) -> Response {
    let (resp, ink) = button_face(ui, r, label, enabled, false);
    let sq = Rect::from_min_size(r.min + vec2(inset, 3.0), vec2(16.0, 16.0));
    icon(ui.painter(), sq);
    let rest = r.with_min_x(sq.right()).with_max_x(r.right() - right);
    centred(ui, rest.center(), label, ink);
    resp
}

/// `ui` is the front dialog's, with no menu open over it: the keys are for
/// it. (On the desktop a dialog is its own OS window.)
fn in_front(ui: &Ui) -> bool {
    let ctx = ui.ctx();
    !egui::Popup::is_any_open(ctx)
        && match ctx.memory(|m| m.top_modal_layer()) {
            Some(l) => l == ui.layer_id(),
            None => ctx.viewport_id() != egui::ViewportId::ROOT,
        }
}

/// A button's fill and border; its response and caption colour.
/// Enter presses the default one of the front dialog, unless a control has
/// the keyboard (a multi-line box, or a button Enter presses itself; a
/// one-line box gives it up on Enter).
fn button_face(ui: &Ui, r: Rect, label: &str, enabled: bool, default: bool) -> (Response, Color32) {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui
        .scope_id()
        .with(("wpf_button", label, r.min.x as i32, r.min.y as i32));
    let mut resp = ui.interact(r, id, sense);
    if default
        && enabled
        && ui.is_enabled()
        && in_front(ui)
        && ui.memory(|m| m.focused().is_none())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        resp.flags |= egui::response::Flags::FAKE_PRIMARY_CLICKED;
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, label));
    note_face(ui.ctx(), resp.id);
    let hot = enabled && resp.hovered();
    let (fill, border, ink) = match (enabled, hot, default) {
        (false, ..) => (rgb(0xF4F4F4), rgb(0xADB2B5), INK_OFF),
        (true, true, _) => (rgb(0xBEE6FD), rgb(0x3C7FB1), INK),
        (true, false, true) => (rgb(0xDDDDDD), rgb(0x0078D7), INK),
        (true, false, false) => (rgb(0xDDDDDD), rgb(0x707070), INK),
    };
    let p = ui.painter();
    p.rect_filled(r, 0.0, fill);
    p.rect_stroke(r, 0.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    (resp, ink)
}

/// A text box over `r` named `label` (its caption beside it).
pub fn text_box(ui: &mut Ui, r: Rect, s: &mut String, label: &str, enabled: bool) -> Response {
    let id = ui.scope_id().with(("wpf_box", label));
    let focused = ui.memory(|m| m.has_focus(id));
    let border = match (enabled, focused) {
        (false, _) => rgb(0xD0D1D4),
        (true, true) => rgb(0x569DE5),
        (true, false) => rgb(0xABADB3),
    };
    let multiline = r.height() > 30.0;
    let edit = if multiline {
        egui::TextEdit::multiline(s).desired_rows(1)
    } else {
        egui::TextEdit::singleline(s)
    };
    let edit = edit
        .id(id)
        .font(face(ui.ctx()))
        .text_color(INK)
        .frame(
            egui::Frame::NONE
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, border))
                .inner_margin(egui::Margin::symmetric(3, 2)),
        )
        .desired_width(r.width())
        .min_size(r.size());
    let resp = ui
        .add_enabled_ui(enabled, |ui| {
            ui.visuals_mut().selection.bg_fill = rgb(0x99C9EF);
            ui.visuals_mut().selection.stroke.color = INK;
            ui.put(r, edit)
        })
        .inner;
    // [`select_all`]: focused once it is drawn, its text selected again
    // until it has the focus.
    if ui.data(|d| d.get_temp::<bool>(id.with("select"))).is_some() {
        use egui::text::{CCursor, CCursorRange};
        if resp.has_focus() {
            ui.data_mut(|d| d.remove_temp::<bool>(id.with("select")));
        }
        resp.request_focus();
        let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        let n = s.chars().count();
        st.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(n))));
        st.store(ui.ctx(), id);
    }
    let name = label.to_owned();
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(name));
    note_face(ui.ctx(), resp.id);
    resp
}

/// Focuses [`text_box`] `label` (in the same `ui`) with its text `s`
/// selected, as the dialogs open.
pub fn select_all(ui: &Ui, label: &str) {
    let id = ui.scope_id().with(("wpf_box", label));
    ui.data_mut(|d| d.insert_temp(id.with("select"), true));
}

/// `s` at `px` px (whole-pixel advances, as [`text`]) centred across
/// `r`, from its top; named `s` (VIS-31's 9 px captions).
pub fn small_text(ui: &Ui, r: Rect, s: &str, px: f32, ink: Color32) -> Response {
    let fid = font(px);
    let mut job = egui::text::LayoutJob::default();
    ui.ctx().fonts_mut(|f| {
        let mut buf = [0; 4];
        for c in s.chars() {
            let adv = f.glyph_width(&fid, c);
            let fmt = egui::TextFormat {
                font_id: fid.clone(),
                color: ink,
                extra_letter_spacing: adv.round() - adv,
                ..Default::default()
            };
            job.append(c.encode_utf8(&mut buf), 0.0, fmt);
        }
    });
    let g = ui.painter().layout_job(job);
    let w = g.size().x.round();
    let x = (r.center().x - w / 2.0).round();
    let tr = Rect::from_min_size(egui::pos2(x, r.min.y), vec2(w, r.height()));
    let id = ui.scope_id().with(("wpf_small", s, r.min.x as i32));
    let resp = ui.interact(tr, id, Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", px);
    ui.painter().galley(tr.min - vec2(0.0, 1.0), g, ink);
    resp
}

/// A grey italic hint `s` in text box `r` (« pt », VIS-31).
pub fn hint(ui: &Ui, r: Rect, s: &str) {
    let ink = rgb(0xA0A0A0);
    let g = styled_galley(ui, s, ink, [false, true], f32::INFINITY);
    let at = egui::pos2(r.min.x + 4.0, (r.center().y - g.size().y / 2.0).round());
    ui.painter().galley(at, g, ink);
}

/// A resizable window's grip: six #B2B2B2 dots in the client area's
/// bottom-right 8 × 8 px, 1 px in from its edges.
pub fn grip(ui: &Ui) {
    let r = ui.max_rect();
    let p = ui.painter();
    for (i, j) in [(2, 0), (1, 1), (2, 1), (0, 2), (1, 2), (2, 2)] {
        let m = r.max - vec2(9.0 - 3.0 * i as f32, 9.0 - 3.0 * j as f32);
        p.rect_filled(Rect::from_min_size(m, vec2(2.0, 2.0)), 0.0, rgb(0xB2B2B2));
    }
}

/// A 1 px #A0A0A0 separator line over `r`'s top.
pub fn separator(ui: &Ui, r: Rect) {
    ui.painter()
        .rect_filled(r.with_max_y(r.min.y + 1.0), 0.0, rgb(0xA0A0A0));
}

/// A vertical gradient over `r`.
pub fn gradient(p: &egui::Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = egui::Mesh::default();
    for (pos, c) in [
        (r.left_top(), top),
        (r.right_top(), top),
        (r.left_bottom(), bottom),
        (r.right_bottom(), bottom),
    ] {
        m.colored_vertex(pos, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(m);
}

/// A ⌄ chevron centred at `c`.
fn chevron(p: &egui::Painter, c: Pos2, ink: Color32) {
    let s = Stroke::new(1.0, ink);
    p.line_segment([c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0)], s);
    p.line_segment([c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], s);
}

/// A drop-down list over `r` showing `current`; the menu lists `items`
/// (value, name, ticked). The value picked, if any.
pub fn combo<T: Copy>(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    current: &str,
    enabled: bool,
    items: &[(T, &str, bool)],
) -> Option<T> {
    combo_look(ui, r, id, current, enabled, items, false)
}

/// [`combo`] with the editable look (`white`): a white box with a text
/// box's border (#ABADB3, greyed #BFBFBF) instead of the grey gradient.
pub fn combo_look<T: Copy>(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    current: &str,
    enabled: bool,
    items: &[(T, &str, bool)],
    white: bool,
) -> Option<T> {
    let line = match (white, enabled) {
        (false, _) => TAB_LINE,
        (true, true) => rgb(0xABADB3),
        (true, false) => rgb(0xBFBFBF),
    };
    if white {
        ui.painter().rect_filled(r, 0.0, Color32::WHITE);
    } else {
        gradient(ui.painter(), r, rgb(0xEFEFEF), rgb(0xE6E6E6));
    }
    let mut picked = None;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    if !enabled {
        child.disable();
    }
    {
        let st = child.style_mut();
        st.spacing.interact_size.y = r.height();
        st.spacing.button_padding = vec2(5.0, 0.0);
        st.override_font_id = Some(face(ui.ctx()));
        let w = &mut st.visuals.widgets;
        for (i, v) in [
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
            &mut w.noninteractive,
        ]
        .into_iter()
        .enumerate()
        {
            v.bg_fill = if i == 1 {
                rgb(0xE5F1FB)
            } else {
                Color32::TRANSPARENT
            };
            v.weak_bg_fill = v.bg_fill;
            v.bg_stroke = Stroke::new(1.0, if i == 1 { rgb(0x7EB4EA) } else { line });
            v.fg_stroke.color = INK;
            v.corner_radius = egui::CornerRadius::ZERO;
            v.expansion = 0.0;
        }
    }
    egui::ComboBox::from_id_salt(id)
        .width(r.width())
        .truncate()
        .height(400.0)
        .icon(|ui, r, _, _| chevron(ui.painter(), r.center(), rgb(0x606060)))
        .selected_text(current)
        .show_ui(&mut child, |ui| {
            for &(v, name, on) in items {
                if ui.selectable_label(on, name).clicked() {
                    picked = Some(v);
                }
            }
        });
    picked
}

/// A check box at `(x, y)`: the 13 px box, then its caption 18 px in.
pub fn check(
    ui: &Ui,
    o: Pos2,
    x: f32,
    y: f32,
    label: &str,
    on: &mut bool,
    enabled: bool,
) -> Response {
    let r = at(o, [x, y, 20.0 + width(ui, label), 15.0]);
    check_in(ui, r, label, true, on, enabled)
}

/// A check box over `r`: its 13 px box at the left, then its caption
/// (`caption`), else the box alone centred in `r`.
pub fn check_in(
    ui: &Ui,
    r: Rect,
    label: &str,
    caption: bool,
    on: &mut bool,
    enabled: bool,
) -> Response {
    let resp = toggle(ui, r, label, *on, enabled, Role::CheckBox, caption);
    let left = if caption {
        r.min.x
    } else {
        (r.center().x - 6.5).floor()
    };
    check_box_at(ui, resp, left, r, on, enabled)
}

/// A check box over `r` named `name`, its box at the left and no caption
/// (drawn apart, as VIS-19's are).
pub fn check_bare(ui: &Ui, r: Rect, name: &str, on: &mut bool, enabled: bool) -> Response {
    let resp = toggle(ui, r, name, *on, enabled, Role::CheckBox, false);
    check_box_at(ui, resp, r.min.x, r, on, enabled)
}

fn check_box_at(
    ui: &Ui,
    mut resp: Response,
    left: f32,
    r: Rect,
    on: &mut bool,
    enabled: bool,
) -> Response {
    let b = Rect::from_min_size(
        egui::pos2(left, (r.center().y - 6.5).floor()),
        vec2(13.0, 13.0),
    );
    check_box(ui.painter(), b, *on, enabled);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp
}

/// A check box's 13 px box `b`, ticked if `on`.
fn check_box(p: &egui::Painter, b: Rect, on: bool, enabled: bool) {
    p.rect_filled(
        b,
        0.0,
        if enabled {
            Color32::WHITE
        } else {
            rgb(0xE6E6E6)
        },
    );
    let line = if enabled {
        rgb(0x707070)
    } else {
        rgb(0xBCBCBC)
    };
    p.rect_stroke(b, 0.0, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    if on {
        let ink = if enabled {
            rgb(0x212121)
        } else {
            rgb(0x707070)
        };
        let m = b.min;
        p.add(egui::Shape::line(
            vec![m + vec2(3.0, 6.5), m + vec2(5.5, 9.0), m + vec2(10.0, 3.5)],
            Stroke::new(1.5, ink),
        ));
    }
}

/// A radio button at `(x, y)`, 14 px high; true when clicked.
pub fn radio(ui: &Ui, o: Pos2, x: f32, y: f32, label: &str, on: bool, enabled: bool) -> bool {
    let r = at(o, [x, y, 19.0 + width(ui, label), 14.0]);
    radio_in(ui, r, label, on, enabled)
}

/// A radio button over `r` (its button at the left, vertically centred).
pub fn radio_in(ui: &Ui, r: Rect, label: &str, on: bool, enabled: bool) -> bool {
    radio_with(ui, r, label, on, enabled, true)
}

/// [`radio_in`] named `name` with no caption (drawn apart).
pub fn radio_bare(ui: &Ui, r: Rect, name: &str, on: bool, enabled: bool) -> bool {
    radio_with(ui, r, name, on, enabled, false)
}

fn radio_with(ui: &Ui, r: Rect, label: &str, on: bool, enabled: bool, caption: bool) -> bool {
    let resp = toggle(ui, r, label, on, enabled, Role::RadioButton, caption);
    let c = egui::pos2(r.min.x + 6.5, (r.center().y).floor());
    let p = ui.painter();
    let (fill, line, dot) = if enabled {
        (Color32::WHITE, rgb(0x707070), rgb(0x212121))
    } else {
        (rgb(0xE6E6E6), rgb(0xBCBCBC), rgb(0x707070))
    };
    p.circle(c, 6.0, fill, Stroke::new(1.0, line));
    if on {
        p.circle_filled(c, 3.5, dot);
    }
    resp.clicked()
}

fn toggle(
    ui: &Ui,
    r: Rect,
    label: &str,
    on: bool,
    enabled: bool,
    role: Role,
    caption: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui
        .scope_id()
        .with(("wpf_toggle", label, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| egui::WidgetInfo::selected(role, enabled, on, label));
    note_face(ui.ctx(), resp.id);
    let ink = if enabled { INK } else { rgb(0x6D6D6D) };
    if caption {
        // Centred on a row taller than the caption (VIS-11's 22 px rows).
        let dy = ((r.height() - 15.0) / 2.0).max(0.0).floor() - 1.0;
        ui.painter()
            .galley(r.min + vec2(19.0, dy), galley(ui, label, ink), ink);
    }
    resp
}

/// A tab control: its tabs from `(x, y)` (each its caption plus 6 px a
/// side; the selected one 2 px larger all round but the bottom) over the
/// white page `page`. The tab clicked, if any.
pub fn tabs(
    ui: &Ui,
    o: Pos2,
    x: f32,
    y: f32,
    labels: &[&str],
    sel: usize,
    page: Rect,
) -> Option<usize> {
    let p = ui.painter();
    let line = Stroke::new(1.0, TAB_LINE);
    p.rect_filled(page, 0.0, Color32::WHITE);
    p.rect_stroke(page, 0.0, line, egui::StrokeKind::Inside);
    let mut picked = None;
    let mut left = x;
    for (i, s) in labels.iter().enumerate() {
        let w = width(ui, s) + 12.0;
        let on = i == sel;
        let r = if on {
            at(o, [left - 2.0, y, w + 4.0, 21.0])
        } else {
            at(o, [left, y + 2.0, w, 19.0])
        };
        left += w;
        let id = ui.scope_id().with(("wpf_tab", *s));
        let resp = ui.interact(r, id, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(Role::Tab, true, on, *s));
        // Down to the page's top line (the selected tab over it).
        let fill_r = r.with_max_y(page.top() + 1.0);
        let fill = match (on, resp.hovered()) {
            (true, _) => Color32::WHITE,
            (false, true) => rgb(0xDCECFC),
            (false, false) => rgb(0xEEEEEE),
        };
        p.rect_filled(fill_r, 0.0, fill);
        let (a, b) = (fill_r.left_bottom(), fill_r.right_bottom());
        p.line_segment(
            [a + vec2(0.5, 0.0), fill_r.left_top() + vec2(0.5, 0.0)],
            line,
        );
        p.line_segment(
            [fill_r.left_top(), fill_r.right_top()].map(|q| q + vec2(0.0, 0.5)),
            line,
        );
        p.line_segment(
            [b - vec2(0.5, 0.0), fill_r.right_top() - vec2(0.5, 0.0)],
            line,
        );
        if !on {
            p.line_segment([a, b].map(|q| q - vec2(0.0, 0.5)), line);
        }
        centred(
            ui,
            r.center() - vec2(0.0, if on { 1.0 } else { 0.0 }),
            s,
            INK,
        );
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked
}

/// The captions of [`tabs`]' tabs as their own text boxes (as WPF exposes
/// them; hover only, the tabs take the clicks). Call before [`tabs`].
pub fn tab_captions(ui: &Ui, o: Pos2, x: f32, y: f32, labels: &[&str], sel: usize) {
    let mut left = x;
    for (i, s) in labels.iter().enumerate() {
        let w = width(ui, s);
        let dy = if i == sel { 3.0 } else { 4.0 };
        let r = at(o, [left + 6.0, y + dy, w, 15.0]);
        let resp = ui.interact(
            r,
            ui.scope_id().with(("wpf_tab_caption", *s)),
            Sense::hover(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, *s));
        left += w + 12.0;
    }
}

/// A list box's frame: white with a 1 px border.
pub fn list_box(ui: &Ui, r: Rect, border: Color32) {
    let p = ui.painter();
    p.rect_filled(r, 0.0, Color32::WHITE);
    p.rect_stroke(r, 0.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
}

/// A group box over `r` (capture pixels from `o`) on a `bg` surface: a
/// #D5DFE5 frame with a white line inside it from the title's middle
/// down, the title on the frame 9 px in.
pub fn group(ui: &Ui, o: Pos2, r: [f32; 4], title: &str, bg: Color32) -> Response {
    let [x, y, w, h] = r;
    let frame = at(o, [x, y + 7.0, w, h - 7.0]);
    let p = ui.painter();
    p.rect_stroke(
        frame.shrink(1.0),
        2.0,
        Stroke::new(1.0, Color32::WHITE),
        egui::StrokeKind::Inside,
    );
    p.rect_stroke(
        frame,
        2.0,
        Stroke::new(1.0, rgb(0xD5DFE5)),
        egui::StrokeKind::Inside,
    );
    let tw = width(ui, title);
    p.rect_filled(at(o, [x + 7.0, y, tw + 4.0, 15.0]), 0.0, bg);
    text(ui, o, x + 9.0, y + 1.0, title, INK)
}

/// A list's column header cell named `name`: its 1 px separator on the right.
pub fn header_cell(ui: &Ui, r: Rect, name: &str) {
    crate::chrome::region(ui, r, name);
    let p = ui.painter();
    let x = r.right() - 0.5;
    p.line_segment(
        [egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
        Stroke::new(1.0, rgb(0xE5E5E5)),
    );
}

/// The ⬍ handle that reorders a list row, in its 16 px square at `r`.
pub fn handle(ui: &Ui, r: Rect, ink: Color32) {
    let c = r.center();
    let p = ui.painter();
    for d in [-1.0, 1.0] {
        p.add(egui::Shape::convex_polygon(
            vec![
                c + vec2(0.0, 4.0 * d),
                c + vec2(-2.5, 1.0 * d),
                c + vec2(2.5, 1.0 * d),
            ],
            ink,
            Stroke::NONE,
        ));
    }
}

/// A list row: clicks anywhere on it.
pub fn row(ui: &Ui, r: Rect, salt: impl std::hash::Hash + std::fmt::Debug) -> Response {
    ui.interact(r, ui.scope_id().with(("wpf_row", salt)), Sense::click())
}

/// [`row`] named `name`, as WPF names a list's rows (its cells' texts).
pub fn named_row(ui: &Ui, r: Rect, name: &str) -> Response {
    let resp = row(ui, r, name);
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::ListItem, true, name));
    resp
}

/// A list's header: the region `en-tête` over `r`, then a column per
/// `(x, w, title)` (capture pixels from `o`), each a region named
/// `title` with its caption painted 3 px in, cut to the column.
pub fn header(ui: &Ui, o: Pos2, r: [f32; 4], columns: &[(f32, f32, &str)]) {
    crate::chrome::region(ui, at(o, r), "en-tête");
    for &(x, w, title) in columns {
        let c = at(o, [x, r[1], w, r[3]]);
        header_cell(ui, c, title);
        let mut shown = title.to_owned();
        let mut g = galley(ui, &shown, INK);
        while g.size().x > w - 6.0 && shown.pop().is_some() {
            g = galley(ui, &format!("{}...", shown.trim_end()), INK);
        }
        ui.painter()
            .with_clip_rect(c)
            .galley(c.min + vec2(3.0, 1.0), g, INK);
    }
}

/// A toolbar button named `name`, drawn without a caption (VIS-23's graph
/// tools): `fill` and a 1 px `border`, greyed #FAFAFA and #D6D9DA; `icon`
/// paints its face in the ink it is given (#838383 greyed).
pub fn tool_button(
    ui: &Ui,
    r: Rect,
    name: &str,
    enabled: bool,
    [fill, border]: [Color32; 2],
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui
        .scope_id()
        .with(("wpf_tool", name, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, name));
    let (fill, border, ink) = match (enabled, enabled && resp.hovered()) {
        (false, _) => (rgb(0xFAFAFA), rgb(0xD6D9DA), INK_OFF),
        (true, true) => (rgb(0xBEE6FD), rgb(0x3C7FB1), INK),
        (true, false) => (fill, border, INK),
    };
    let p = ui.painter();
    p.rect_filled(r, 0.0, fill);
    p.rect_stroke(r, 0.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    icon(p, r, ink);
    resp
}

/// A hover-only region over `r` named `label`, in the dialogs' font: a
/// control WPF names that BaseCraft draws unnamed (VIS-42's greyed
/// drop-downs); in [`set_face`]'s font where one is set (VIS-101).
pub fn region(ui: &Ui, r: Rect, label: &str) {
    crate::chrome::region(ui, r, label);
    let id = ui.scope_id().with(("bc_region", label));
    crate::fonts::note(ui.ctx(), id, "Segoe UI", PX);
    note_face(ui.ctx(), id);
}

// ---- Win32 windows (Chart Setup, VIS-48): Segoe UI 11 px --------------

/// The Win32 windows' text size.
pub const W32_PX: f32 = 11.0;

fn w32_note(ui: &Ui, id: egui::Id) {
    crate::fonts::note(ui.ctx(), id, "Segoe UI", W32_PX);
}

/// A Win32 static text over `r`, drawn from its top-left, named `s`.
pub fn w32_text(ui: &Ui, r: Rect, s: &str, ink: Color32) -> Response {
    let id = ui
        .scope_id()
        .with(("w32_text", s, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    w32_note(ui, id);
    ui.painter().text(
        r.min - vec2(0.0, 1.0),
        Align2::LEFT_TOP,
        s,
        font(W32_PX),
        ink,
    );
    resp
}

/// A hover-only region over `r` named `label`, in the Win32 font.
pub fn w32_region(ui: &Ui, r: Rect, label: &str) {
    crate::chrome::region(ui, r, label);
    w32_note(ui, ui.scope_id().with(("bc_region", label)));
}

/// A Win32 push button: #FDFDFD with a light border, the default one's
/// blue; `fill`, `line` and `ink` replace them when given.
pub fn w32_button(
    ui: &Ui,
    r: Rect,
    label: &str,
    enabled: bool,
    default: bool,
    look: Option<(Color32, Color32, Color32)>,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui
        .scope_id()
        .with(("w32_button", label, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, label));
    note_face(ui.ctx(), resp.id);
    w32_note(ui, id);
    let (fill, line, ink) = match (look, enabled) {
        (Some(l), _) => l,
        (None, false) => (rgb(0xF9F9F9), rgb(0xE5E5E5), INK_OFF),
        (None, true) if default || resp.hovered() => (rgb(0xFDFDFD), rgb(0x0078D7), INK),
        (None, true) => (rgb(0xFDFDFD), rgb(0xD0D0D0), INK),
    };
    let p = ui.painter();
    p.rect_filled(r, 2.0, fill);
    p.rect_stroke(r, 2.0, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, font(W32_PX), ink);
    resp
}

/// A Win32 edit box over `r` named `label`: white with a #ECECEC border,
/// #F0F0F0 greyed.
pub fn w32_box(ui: &mut Ui, r: Rect, s: &mut String, label: &str, enabled: bool) -> Response {
    let id = ui.scope_id().with(("w32_box", label, r.min.y as i32));
    let fill = if enabled { Color32::WHITE } else { BG };
    let ink = if enabled { INK } else { rgb(0x6D6D6D) };
    let edit = egui::TextEdit::singleline(s)
        .id(id)
        .font(font(W32_PX))
        .text_color(ink)
        .frame(
            egui::Frame::NONE
                .fill(fill)
                .stroke(Stroke::new(1.0, rgb(0xECECEC)))
                .inner_margin(egui::Margin::symmetric(3, 2)),
        )
        .desired_width(r.width())
        .min_size(r.size());
    let resp = ui.add_enabled_ui(enabled, |ui| ui.put(r, edit)).inner;
    let name = label.to_owned();
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(name));
    w32_note(ui, resp.id);
    resp
}

/// A Win32 check box over `r`: its 13 px box at the left, the caption
/// 17 px in.
pub fn w32_check(ui: &Ui, r: Rect, label: &str, on: &mut bool, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui.scope_id().with(("w32_check", label, r.min.y as i32));
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| egui::WidgetInfo::selected(Role::CheckBox, enabled, *on, label));
    w32_note(ui, id);
    if resp.clicked() {
        *on = !*on;
    }
    let b = Rect::from_min_size(
        egui::pos2(r.min.x, (r.center().y - 6.5).floor()),
        vec2(13.0, 13.0),
    );
    check_box(ui.painter(), b, *on, enabled);
    let ink = if enabled { INK } else { rgb(0xA0A0A0) };
    ui.painter().text(
        egui::pos2(r.min.x + 17.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        font(W32_PX),
        ink,
    );
    resp
}

/// A Win32 drop-down over `r` showing `current` (`fill` and `line` its
/// look); the menu lists `items` (value, name, ticked). The value picked.
#[allow(clippy::too_many_arguments)]
pub fn w32_combo<T: Copy>(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    current: &str,
    enabled: bool,
    items: &[(T, &str, bool)],
    fill: Color32,
    line: Color32,
) -> Option<T> {
    ui.painter().rect_filled(r, 0.0, fill);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    if !enabled {
        child.disable();
    }
    {
        let st = child.style_mut();
        st.spacing.interact_size.y = r.height();
        st.spacing.button_padding = vec2(4.0, 0.0);
        st.override_font_id = Some(font(W32_PX));
        let w = &mut st.visuals.widgets;
        for v in [
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
            &mut w.noninteractive,
        ] {
            v.bg_fill = Color32::TRANSPARENT;
            v.weak_bg_fill = Color32::TRANSPARENT;
            v.bg_stroke = Stroke::new(1.0, line);
            v.fg_stroke.color = INK;
            v.corner_radius = egui::CornerRadius::ZERO;
            v.expansion = 0.0;
        }
    }
    let mut picked = None;
    let resp = egui::ComboBox::from_id_salt(id)
        .width(r.width())
        .truncate()
        .height(400.0)
        .icon(|ui, r, _, _| chevron(ui.painter(), r.center(), rgb(0x606060)))
        .selected_text(current)
        .show_ui(&mut child, |ui| {
            for &(v, name, on) in items {
                if ui.selectable_label(on, name).clicked() {
                    picked = Some(v);
                }
            }
        })
        .response;
    w32_note(ui, resp.id);
    picked
}

// ---- Classic property sheets (VIS-62): « MS Shell Dlg 2 » 11 px ---------

/// The font these dialogs declare; Windows draws it in Tahoma.
pub const SHELL_DLG: &str = "MS Shell Dlg 2";

/// The installed Tahoma 11 px (read at run time), else the chrome's font.
pub fn shell_font(ui: &Ui) -> egui::FontId {
    crate::fonts::tahoma(ui.ctx(), W32_PX)
}

/// A static text over `r` in « MS Shell Dlg 2 », named `s`.
pub fn shell_text(ui: &Ui, r: Rect, s: &str, ink: Color32) -> Response {
    let id = ui
        .scope_id()
        .with(("shell_text", s, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, s));
    crate::fonts::note(ui.ctx(), id, SHELL_DLG, W32_PX);
    let f = shell_font(ui);
    ui.painter().text(r.min, Align2::LEFT_TOP, s, f, ink);
    resp
}

/// A push button over `r` in « MS Shell Dlg 2 »: #FDFDFD, a light border
/// (blue when hovered); greyed #F9F9F9 with #838383 text.
pub fn shell_button(ui: &Ui, r: Rect, label: &str, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui
        .scope_id()
        .with(("shell_button", label, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, label));
    note_face(ui.ctx(), resp.id);
    crate::fonts::note(ui.ctx(), id, SHELL_DLG, W32_PX);
    let (fill, line, ink) = match (enabled, resp.hovered()) {
        (false, _) => (rgb(0xF9F9F9), rgb(0xE0E0E0), INK_OFF),
        (true, true) => (rgb(0xE5F1FB), rgb(0x0078D7), INK),
        (true, false) => (rgb(0xFDFDFD), rgb(0xD0D0D0), INK),
    };
    let p = ui.painter();
    p.rect_filled(r, 0.0, fill);
    p.rect_stroke(r, 0.0, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        shell_font(ui),
        ink,
    );
    resp
}

// ---- FileMaker's alerts (VIS-55 to VIS-59) ------------------------------

/// The alerts' title.
pub const ALERT_TITLE: &str = "FileMaker Pro";

/// One of FileMaker's « FileMaker Pro » alerts, `size` px as captured
/// (frame and title bar included): BaseCraft's own 32 px warning icon at
/// (11, 41), `msg` from `at` (capture pixels) broken as Windows breaks it
/// (after spaces and hyphens) to the window's width less 81 px, an
/// optional check box over its rectangle, then the `buttons` at theirs,
/// the default the first on the window's right half. The button clicked: its index, `usize::MAX`
/// for the close box or Escape.
///
/// ponytail: the window keeps `size` whatever the text; a longer message
/// runs past the buttons. Grow it from the text's height if one does.
pub fn alert(
    ctx: &egui::Context,
    key: &'static str,
    size: [f32; 2],
    msg: (&str, [f32; 2]),
    check: Option<(&str, [f32; 4], &mut bool)>,
    buttons: &[(&str, [f32; 4])],
) -> Option<usize> {
    alert_with(
        ctx,
        key,
        (size, false),
        [11.0, 41.0],
        (msg.0, msg.1, None),
        check,
        buttons,
    )
}

/// [`alert`] whose message box is `width` px wide whatever its lines
/// (VIS-70: the box runs to the wrap width).
pub fn alert_wide(
    ctx: &egui::Context,
    key: &'static str,
    size: [f32; 2],
    msg: (&str, [f32; 2], f32),
    buttons: &[(&str, [f32; 4])],
) -> Option<usize> {
    let msg = (msg.0, msg.1, Some(msg.2));
    alert_with(ctx, key, (size, false), [11.0, 41.0], msg, None, buttons)
}

/// [`alert`] centred on the window it was opened from, its warning icon
/// at `icon` (LAY-03 v1.13 V71, the refused-entry alert).
pub fn centred_alert(
    ctx: &egui::Context,
    key: &'static str,
    size: [f32; 2],
    icon: [f32; 2],
    msg: (&str, [f32; 2]),
    buttons: &[(&str, [f32; 4])],
) -> Option<usize> {
    alert_with(
        ctx,
        key,
        (size, true),
        icon,
        (msg.0, msg.1, None),
        None,
        buttons,
    )
}

fn alert_with(
    ctx: &egui::Context,
    key: &'static str,
    (size, centred): ([f32; 2], bool),
    icon: [f32; 2],
    (msg, from, width): (&str, [f32; 2], Option<f32>),
    mut check: Option<(&str, [f32; 4], &mut bool)>,
    buttons: &[(&str, [f32; 4])],
) -> Option<usize> {
    let client = [size[0] - 2.0 * CLIENT.x, size[1] - CLIENT.y - CLIENT.x];
    let mut hit = None;
    let default = buttons.iter().position(|(_, r)| r[0] > size[0] / 2.0);
    let flags = [false, true, true, centred];
    let shut = dialog_with(ctx, key, ALERT_TITLE, client, flags, |ui| {
        let o = origin(ui);
        warning(ui.painter(), at(o, [icon[0], icon[1], 32.0, 32.0]));
        let shown = breaks(ui.ctx(), msg, size[0] - 81.0);
        let g = layout(ui, &shown, INK, None, Some(15.0));
        // WPF's text block: 2 px wider than the text (VIS-55 to VIS-59).
        let mut box_size = g.size().round() + vec2(2.0, 0.0);
        box_size.x = width.unwrap_or(box_size.x);
        let r = Rect::from_min_size(o + vec2(from[0], from[1]), box_size);
        let resp = ui.interact(r, ui.scope_id().with(("wpf_alert", msg)), Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, msg));
        ui.painter().galley(r.min - vec2(0.0, 1.0), g, INK);
        if let Some((label, r, on)) = check.as_mut() {
            check_in(ui, at(o, *r), label, true, on, true);
        }
        for (i, (label, r)) in buttons.iter().enumerate() {
            if button(ui, at(o, *r), label, true, Some(i) == default).clicked() {
                hit = Some(i);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            hit = Some(usize::MAX);
        }
    });
    if shut {
        hit = Some(usize::MAX);
    }
    hit
}

/// `s` with a line break wherever the next word (cut after a space or a
/// hyphen) would end past `wrap` px; its own breaks kept.
fn breaks(ctx: &egui::Context, s: &str, wrap: f32) -> String {
    let mut out = String::new();
    for (n, para) in s.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut line = String::new();
        for word in para.split_inclusive([' ', '-']) {
            let next = format!("{line}{word}");
            if !line.is_empty() && text_width(ctx, next.trim_end()) > wrap {
                out.push_str(line.trim_end());
                out.push('\n');
                line = word.to_owned();
            } else {
                line = next;
            }
        }
        out.push_str(&line);
    }
    out
}

/// BaseCraft's warning sign in its 32 px square `r`: a yellow triangle
/// with a black « ! ».
fn warning(p: &egui::Painter, r: Rect) {
    let pts = vec![
        egui::pos2(r.center().x, r.top() + 2.0),
        egui::pos2(r.right() - 1.0, r.bottom() - 3.0),
        egui::pos2(r.left() + 1.0, r.bottom() - 3.0),
    ];
    p.add(egui::Shape::convex_polygon(
        pts,
        rgb(0xFFCC00),
        Stroke::new(1.0, rgb(0xB28A00)),
    ));
    let x = r.center().x;
    p.line_segment(
        [egui::pos2(x, r.top() + 11.0), egui::pos2(x, r.top() + 21.0)],
        Stroke::new(3.0, INK),
    );
    p.circle_filled(egui::pos2(x, r.top() + 25.0), 1.7, INK);
}
