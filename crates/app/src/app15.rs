//! APP-15: the rarer application items. Help's pages and About box,
//! View › Ruler in Browse and Find mode, Format › Text Color › Other
//! Color… (BaseCraft's own colour dialog), File › Save/Send Records As ›
//! Snapshot Link… (the `.fmpsl` file, written and opened), File › Send ›
//! Mail…, and Export Field Contents in Find mode. The Database Design
//! Report is `ddr.rs`.

// The browser build has no file system: the files are not written there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

use eframe::egui;
use script::snapshot::{Snapshot, SortField};

use crate::textstyle::Fmt;
use crate::toolbar::Focus;
use crate::{App, Mode, View, i18n};

/// BaseCraft's own pages, which Help opens in place of FileMaker's.
pub const REPO: &str = "https://github.com/ripleyXLR8/basecraft#readme";
pub const DOCS: &str = "https://github.com/ripleyXLR8/basecraft/tree/main/docs";
pub const ISSUES: &str = "https://github.com/ripleyXLR8/basecraft/issues";
const LICENSE_URL: &str = "https://github.com/ripleyXLR8/basecraft/blob/main/LICENSE";
const THANKS_URL: &str = "https://github.com/ripleyXLR8/basecraft/blob/main/ATTRIBUTION.md";

fn l(fr: &'static str, en: &'static str) -> &'static str {
    if i18n::french() { fr } else { en }
}

/// The state of APP-15's dialogs (`App::app15`).
#[derive(Default)]
pub struct State {
    /// View › Ruler: one setting for every window of the file (§2.6).
    pub ruler: bool,
    /// APP-15 v1.1 §2.7.1: Format › Orientation as last chosen in the
    /// session (`true`: *Transversalement*); once chosen the items stay
    /// enabled with nothing selected.
    pub orientation: Option<bool>,
    pub about: bool,
    pub color: Option<ColorDialog>,
    /// The colour dialog's *Couleurs personnalisées*, kept for the session.
    pub custom: [Option<[u8; 3]>; 16],
    pub mail: Option<Mail>,
    pub ddr: Option<crate::ddr::Dialog>,
}

// ------------------------------------------------------------ the ruler

/// §2.6: a horizontal strip graduated in points from 0, a label every
/// 100, smaller ticks every 10 (longer every 50).
pub fn ruler(ui: &mut egui::Ui) {
    let r = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(r, 0.0, egui::Color32::from_gray(245));
    let ink = egui::Color32::from_gray(90);
    let font = egui::FontId::proportional(9.0);
    let mut x = 0;
    while r.left() + x as f32 <= r.right() {
        let at = r.left() + x as f32;
        let h = match x % 100 {
            0 => r.height(),
            50 => r.height() * 0.5,
            _ => r.height() * 0.25,
        };
        p.vline(at, r.bottom() - h..=r.bottom(), egui::Stroke::new(1.0, ink));
        if x % 100 == 0 {
            let pos = egui::pos2(at + 2.0, r.top());
            p.text(
                pos,
                egui::Align2::LEFT_TOP,
                x.to_string(),
                font.clone(),
                ink,
            );
        }
        x += 10;
    }
}

// ------------------------------------------------------ the colour dialog

/// Windows' HLS scale (the « Couleurs » dialog's *Teinte*, *Satur.*,
/// *Lum.*): 0–240.
const HLS: i32 = 240;

/// `[r, g, b]` as `[hue, saturation, luminosity]`, 0–240 each (a grey
/// has hue 160).
pub fn rgb_to_hls([r, g, b]: [u8; 3]) -> [u16; 3] {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let lum = ((max + min) * HLS + 255) / 510;
    if max == min {
        return [(HLS * 2 / 3) as u16, 0, lum as u16];
    }
    let (sum, d) = (max + min, max - min);
    let sat = if lum <= HLS / 2 {
        (d * HLS + sum / 2) / sum
    } else {
        (d * HLS + (510 - sum) / 2) / (510 - sum)
    };
    let delta = |c: i32| ((max - c) * (HLS / 6) + d / 2) / d;
    let (dr, dg, db) = (delta(r), delta(g), delta(b));
    let mut hue = if r == max {
        db - dg
    } else if g == max {
        HLS / 3 + dr - db
    } else {
        2 * HLS / 3 + dg - dr
    };
    hue = hue.rem_euclid(HLS);
    [hue as u16, sat as u16, lum as u16]
}

/// The inverse of [`rgb_to_hls`].
pub fn hls_to_rgb([h, s, l]: [u16; 3]) -> [u8; 3] {
    let (h, s, l) = (i32::from(h), i32::from(s), i32::from(l));
    let to = |v: i32| ((v * 255 + HLS / 2) / HLS).clamp(0, 255) as u8;
    if s == 0 {
        let v = to(l);
        return [v, v, v];
    }
    let m2 = if l <= HLS / 2 {
        (l * (HLS + s) + HLS / 2) / HLS
    } else {
        l + s - (l * s + HLS / 2) / HLS
    };
    let m1 = 2 * l - m2;
    let hue = |h: i32| {
        let h = h.rem_euclid(HLS);
        if h < HLS / 6 {
            m1 + ((m2 - m1) * h + HLS / 12) / (HLS / 6)
        } else if h < HLS / 2 {
            m2
        } else if h < HLS * 2 / 3 {
            m1 + ((m2 - m1) * (HLS * 2 / 3 - h) + HLS / 12) / (HLS / 6)
        } else {
            m1
        }
    };
    [to(hue(h + HLS / 3)), to(hue(h)), to(hue(h - HLS / 3))]
}

/// *Couleurs de base*: 48 swatches, 6 rows of 8, as Windows' colour
/// dialog has them (VIS-93).
pub fn basic_colors() -> Vec<[u8; 3]> {
    const BASIC: [u32; 48] = [
        0xFF8080, 0xFFFF80, 0x80FF80, 0x00FF80, 0x80FFFF, 0x0080FF, 0xFF80C0, 0xFF80FF, //
        0xFF0000, 0xFFFF00, 0x80FF00, 0x00FF40, 0x00FFFF, 0x0080C0, 0x8080C0, 0xFF00FF, //
        0x804040, 0xFF8040, 0x00FF00, 0x008080, 0x004080, 0x8080FF, 0x800040, 0xFF0080, //
        0x800000, 0xFF8000, 0x008000, 0x008040, 0x0000FF, 0x0000A0, 0x800080, 0x8000FF, //
        0x400000, 0x804000, 0x004000, 0x004040, 0x000080, 0x000040, 0x400040, 0x400080, //
        0x000000, 0x808000, 0x808040, 0x808080, 0x408080, 0xC0C0C0, 0x400040, 0xFFFFFF,
    ];
    BASIC
        .iter()
        .map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8])
        .collect()
}

/// The « Couleurs » dialog (§2.7): the field it colours and the colour.
pub struct ColorDialog {
    pub field: Focus,
    pub rgb: [u8; 3],
    hls: [u16; 3],
    /// The field's selection when the dialog opened (the field, no longer
    /// focused, keeps only its insertion point).
    sel: Option<egui::text::CCursorRange>,
}

impl ColorDialog {
    pub fn new(field: Focus, rgb: [u8; 3]) -> Self {
        Self {
            field,
            rgb,
            hls: rgb_to_hls(rgb),
            sel: None,
        }
    }
}

/// A colour as its swatch is named: `#FF8080`.
pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The font the « Couleurs » dialog declares (VIS-93).
const SHELL: &str = "MS Shell Dlg";

/// A colour box in cell `r` (`None`: an empty custom box), framed when
/// `on`, the `salt.1`-th of the boxes `name`; clicked?
fn swatch(
    ui: &egui::Ui,
    r: egui::Rect,
    c: Option<[u8; 3]>,
    on: bool,
    salt: (&str, usize),
    name: &str,
) -> bool {
    let b = egui::Rect::from_min_size(r.min + egui::vec2(3.0, 3.0), egui::vec2(20.0, 16.0));
    let resp = ui.interact(b, ui.scope_id().with(salt), egui::Sense::click());
    resp.widget_info(|| {
        let shown = c.map_or(l("vide", "empty").to_string(), hex);
        let name = format!("{name} {} ({shown})", salt.1 + 1);
        egui::WidgetInfo::selected(egui::Role::Button, true, on, name)
    });
    let fill = c.map_or(egui::Color32::WHITE, |[r, g, b]| {
        egui::Color32::from_rgb(r, g, b)
    });
    let p = ui.painter();
    if on {
        p.rect_stroke(
            b.expand(2.0),
            0.0,
            egui::Stroke::new(1.0, egui::Color32::BLACK),
            egui::StrokeKind::Inside,
        );
    }
    p.rect_filled(b, 0.0, fill);
    p.rect_stroke(
        b,
        0.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(160)),
        egui::StrokeKind::Inside,
    );
    resp.clicked()
}

/// A field `r` named `name`, painted by `rgb(x, y)` (0..1 across and
/// down); where it was clicked or dragged.
fn gradient(
    ui: &egui::Ui,
    r: egui::Rect,
    salt: (&str, usize),
    name: &str,
    rgb: impl Fn(f32, f32) -> [u8; 3],
) -> Option<(f32, f32)> {
    let (n, m) = (24, 12);
    let mut mesh = egui::Mesh::default();
    for j in 0..=m {
        for i in 0..=n {
            let (x, y) = (i as f32 / n as f32, j as f32 / m as f32);
            let [cr, cg, cb] = rgb(x, y);
            let pos = r.min + egui::vec2(x * r.width(), y * r.height());
            mesh.colored_vertex(pos, egui::Color32::from_rgb(cr, cg, cb));
        }
    }
    for j in 0..m {
        for i in 0..n {
            let k = (j * (n + 1) + i) as u32;
            let w = (n + 1) as u32;
            mesh.add_triangle(k, k + 1, k + w);
            mesh.add_triangle(k + 1, k + w + 1, k + w);
        }
    }
    ui.painter().add(mesh);
    let resp = ui.interact(r, ui.scope_id().with(salt), egui::Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, name));
    let pos = resp
        .interact_pointer_pos()
        .filter(|_| resp.clicked() || resp.dragged())?;
    let v = ((pos - r.min) / r.size()).clamp(egui::Vec2::ZERO, egui::Vec2::splat(1.0));
    Some((v.x, v.y))
}

/// A number box `r` in Tahoma 11 px named `name`; changed?
fn number(
    ui: &mut egui::Ui,
    r: egui::Rect,
    v: &mut i32,
    max: i32,
    salt: (&str, usize),
    name: &str,
) -> bool {
    let mut s = v.to_string();
    let edit = egui::TextEdit::singleline(&mut s)
        .id(ui.scope_id().with(salt))
        .font(crate::wpf::shell_font(ui))
        .text_color(egui::Color32::BLACK)
        .frame(
            egui::Frame::NONE
                .fill(egui::Color32::WHITE)
                .stroke(egui::Stroke::new(1.0, crate::chrome::rgb(0x7A7A7A)))
                .inner_margin(egui::Margin::symmetric(2, 2)),
        )
        .desired_width(r.width())
        .min_size(r.size());
    let resp = crate::chrome::named(ui.put(r, edit), name);
    let shown = s.clone();
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_value(shown));
    crate::fonts::note(ui.ctx(), resp.id, SHELL, 11.0);
    match s.trim().parse::<i32>() {
        Ok(n) if resp.changed() => {
            *v = n.clamp(0, max);
            true
        }
        _ => false,
    }
}

// ------------------------------------------------------------- mail

/// One address or text of the mail dialog: typed, or a field's value
/// (*Spécifier*), with « collect the addresses in every record found ».
#[derive(Default, Clone)]
pub struct Part {
    pub text: String,
    pub field: Option<u32>,
    pub collect: bool,
}

/// File › Send › Mail… (§2.4): To, Cc, Bcc, Subject, Message.
#[derive(Default)]
pub struct Mail {
    pub multiple: bool,
    pub parts: [Part; 5],
}

/// Percent-encodes a `mailto:` part.
fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'@' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A `mailto:` URL of `[to, cc, bcc, subject, body]`.
pub fn mailto(p: &[String; 5]) -> String {
    let q: Vec<String> = [("cc", 1), ("bcc", 2), ("subject", 3), ("body", 4)]
        .into_iter()
        .filter(|(_, i)| !p[*i].is_empty())
        .map(|(k, i)| format!("{k}={}", url_escape(&p[i])))
        .collect();
    let mut url = format!("mailto:{}", url_escape(&p[0]));
    if !q.is_empty() {
        url = format!("{url}?{}", q.join("&"));
    }
    url
}

impl Mail {
    /// The URLs Send hands to the OS: one for the current record, or one
    /// per record found. `value(field, record)` reads a field.
    pub fn urls(
        &self,
        found: &[usize],
        current: Option<usize>,
        value: &dyn Fn(u32, usize) -> String,
    ) -> Vec<String> {
        let records: Vec<usize> = if self.multiple {
            found.to_vec()
        } else {
            current.into_iter().collect()
        };
        let text = |p: &Part, r: Option<usize>| match p.field {
            Some(f) if p.collect => found
                .iter()
                .map(|x| value(f, *x))
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
                .join(","),
            Some(f) => r.map(|r| value(f, r)).unwrap_or_default(),
            None => p.text.clone(),
        };
        let one = |r: Option<usize>| mailto(&self.parts.clone().map(|p| text(&p, r)));
        if records.is_empty() {
            return vec![one(None)];
        }
        records.into_iter().map(|r| one(Some(r))).collect()
    }
}

// ------------------------------------------------------------ the App

impl App {
    /// Find mode's active request field (§2.5: Export Field Contents).
    pub(crate) fn request_field(&self) -> Option<u32> {
        (self.mode() == Mode::Find)
            .then_some(self.menu_state.field)
            .flatten()
            .and_then(|f| f.find)
    }

    /// Edit › Export Field Contents… in Find mode (§2.5, G03): the save
    /// dialog « Exporter des rubriques », the request field's text.
    /// ponytail: its two check boxes (open the file, mail it) are not
    /// drawn: the system dialog has no room for them.
    pub(crate) fn export_request_field(&mut self) {
        let Some(f) = self.request_field() else {
            return;
        };
        let text = self.request.get(&f).cloned().unwrap_or_default();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = crate::launch::save_file(
            rfd::FileDialog::new()
                .set_title(l("Exporter des rubriques", "Export Field Contents"))
                .add_filter(l("Tout format", "All formats"), &["*"])
                .set_file_name(l("Sans titre.txt", "Untitled.txt")),
        ) && let Err(e) = std::fs::write(p, text)
        {
            self.error = Some(e.to_string());
        }
        #[cfg(target_arch = "wasm32")]
        let _ = text;
    }

    /// Format › Text Color › Other Color… (§2.7): the dialog opens on the
    /// colour of the selection.
    pub(crate) fn open_other_color(&mut self, ctx: &egui::Context) {
        let Some(f) = self.format_field() else {
            return;
        };
        let rgb = self.current_style(ctx, f).map_or([0; 3], |c| c.rgb);
        let mut d = ColorDialog::new(f, rgb);
        d.sel = self.menu_state.selection;
        self.app15.color = Some(d);
    }

    /// The snapshot of the window (§2.3.2), `None` without a file.
    pub(crate) fn snapshot(&mut self, addresses: &[String]) -> Option<Snapshot> {
        let t = self.table()?;
        let found = self.found(t).clone();
        let pos = self.current.get(&t).copied().unwrap_or(0);
        let d = self.doc.as_ref()?;
        let tb = d.db.table(t)?;
        let l = d.layouts.get(self.layout)?;
        let id = |r: usize| tb.records.get(r).map_or(0, |x| x.id);
        let mut paths = Vec::new();
        if let Some(p) = d.path.as_ref() {
            let abs = std::path::absolute(p).unwrap_or_else(|_| p.clone());
            let s = abs.to_string_lossy().replace('\\', "/");
            paths.push(if cfg!(windows) {
                format!("filewin:/{}", s.trim_start_matches('/'))
            } else {
                format!("filemac:{s}")
            });
            let name = p
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            paths.extend(addresses.iter().map(|a| format!("fmnet:/{a}/{name}")));
        }
        let to = (l.table_occurrence & 0xFFF) as u32;
        let sort = if self.sorted.get(&t).copied().unwrap_or(false) {
            self.last_sort
                .iter()
                .filter_map(|(f, o)| {
                    let occ = if f >> 16 == 0 { to } else { f >> 16 };
                    let field = f & 0xFFFF;
                    let name = d.db.table_of(occ)?.field(field)?.name.clone();
                    let table = d.db.occurrences.iter().find(|o| o.id == occ)?.name.clone();
                    Some(SortField {
                        table_id: 0x104000 | u64::from(occ),
                        table,
                        id: field,
                        name,
                        descending: *o == engine::Order::Descending,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        Some(Snapshot {
            paths,
            base_table: t,
            rows: found.iter().map(|r| id(*r)).collect(),
            layout: l.id,
            view: match self.view {
                View::Form => "form",
                View::List => "list",
                View::Table => "table",
            }
            .into(),
            selected: found.get(pos).map_or(0, |r| id(*r)),
            toolbar: self.win.toolbar,
            sort,
        })
    }

    /// File › Save/Send Records As › Snapshot Link… (§2.3.1): the save
    /// dialog « Enregistrer en lien snapshot », `<file>.fmpsl`.
    /// ponytail: its « Enregistrer » list (the current record only) and
    /// « Créer un courrier » box are not drawn (no room in the system
    /// dialog); the found set is saved.
    pub(crate) fn save_snapshot(&mut self) {
        if !self.commit() {
            return;
        }
        let addresses = self.addresses();
        let Some(s) = self.snapshot(&addresses) else {
            return;
        };
        let name = self.doc.as_ref().map_or(String::new(), |d| d.name.clone());
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = crate::launch::save_file(
            rfd::FileDialog::new()
                .set_title(l("Enregistrer en lien snapshot", "Save as Snapshot Link"))
                .add_filter(
                    l("Fichiers de lien snapshot", "Snapshot link files"),
                    &["fmpsl"],
                )
                .set_file_name(format!("{name}.fmpsl")),
        ) && let Err(e) = std::fs::write(p, s.write())
        {
            self.error = Some(e.to_string());
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (s, name);
    }

    /// The machine's addresses for the `fmnet:` paths (none in tests: no
    /// process is started there).
    fn addresses(&self) -> Vec<String> {
        if cfg!(test) {
            return Vec::new();
        }
        let (Some(d), Some(t)) = (self.doc.as_ref(), self.table()) else {
            return Vec::new();
        };
        let v = d.db.eval_source("Get ( SystemIPAddress )", t, 0, None);
        engine::stored_text(&v, &d.db.locale)
            .lines()
            .map(str::to_string)
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// Opens a `.fmpsl` (§2.3.3): the file in a new window named as the
    /// snapshot (its own window when it was not open yet), showing the
    /// snapshot's layout, found set (deleted records left out), current
    /// record, view, sort and toolbar, in Browse mode.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_snapshot(&mut self, p: &std::path::Path) {
        let snap = std::fs::read_to_string(p)
            .ok()
            .and_then(|s| Snapshot::parse(&s));
        let (Some(s), Some(file)) = (snap.clone(), snap.and_then(|s| s.local_path())) else {
            self.error = Some(l("Lien snapshot illisible.", "Unreadable snapshot link.").into());
            return;
        };
        let stem = p
            .file_stem()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        if self.is_file(&file) {
            return self.apply_snapshot(&s, Some(stem));
        }
        if let Some(a) = self.others.iter_mut().find(|a| a.is_file(&file)) {
            return a.apply_snapshot(&s, Some(stem));
        }
        self.open_path(&file);
        if self.is_file(&file) {
            self.apply_snapshot(&s, None);
        } else if let Some(a) = self.others.iter_mut().find(|a| a.is_file(&file)) {
            a.apply_snapshot(&s, None);
        }
    }

    /// Shows snapshot `s`, in a new window named `window` if given.
    pub(crate) fn apply_snapshot(&mut self, s: &Snapshot, window: Option<String>) {
        if let Some(name) = window {
            self.new_window();
            self.win.name = name;
        }
        if self.mode() != Mode::Browse {
            self.browse_mode();
        }
        let Some(d) = self.doc.as_ref() else { return };
        if let Some(i) = d.layouts.iter().position(|l| l.id == s.layout) {
            self.go_to_layout(i);
        }
        let Some(d) = self.doc.as_ref() else { return };
        let Some(tb) = d.db.table(s.base_table) else {
            return;
        };
        let at: std::collections::BTreeMap<u32, usize> = tb
            .records
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id, i))
            .collect();
        let found: Vec<usize> = s.rows.iter().filter_map(|id| at.get(id).copied()).collect();
        let pos = at
            .get(&s.selected)
            .and_then(|r| found.iter().position(|x| x == r))
            .unwrap_or(0);
        let t = s.base_table;
        self.found.insert(t, found);
        self.current.insert(t, pos);
        self.sorted.insert(t, !s.sort.is_empty());
        self.last_sort = s
            .sort
            .iter()
            .map(|f| {
                let o = if f.descending {
                    engine::Order::Descending
                } else {
                    engine::Order::Ascending
                };
                (f.id, o)
            })
            .collect();
        self.set_view(match s.view.as_str() {
            "list" => View::List,
            "table" => View::Table,
            _ => View::Form,
        });
        self.win.toolbar = s.toolbar;
    }

    /// File › Send › Mail… (§2.4).
    pub(crate) fn open_mail(&mut self) {
        self.app15.mail = Some(Mail::default());
    }

    /// The dialogs of APP-15, each frame.
    pub(crate) fn app15_ui(&mut self, ctx: &egui::Context) {
        self.about_ui(ctx);
        self.color_ui(ctx);
        self.mail_ui(ctx);
        self.ddr_ui(ctx);
    }

    /// Help › About BaseCraft… (§2.2): a box with no title, BaseCraft's
    /// name, version, system and licence; *Notes de publication* stays
    /// greyed (no release yet).
    fn about_ui(&mut self, ctx: &egui::Context) {
        if !self.app15.about {
            return;
        }
        // VIS-92: a white box with no title; BaseCraft's own name where
        // FileMaker has its logo, its lines below, three flat buttons.
        let mut esc = false;
        let shut = crate::wpf::dialog(ctx, "app15_about", "", [485.0, 383.0], |ui| {
            use crate::wpf::at;
            esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let o = crate::wpf::origin(ui);
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, egui::Color32::WHITE);
            let logo = at(o, [56.0, 71.0, 352.0, 76.0]);
            ui.painter().text(
                logo.left_center(),
                egui::Align2::LEFT_CENTER,
                "BaseCraft",
                crate::chrome::font(40.0),
                crate::chrome::rgb(0x202020),
            );
            let os = match std::env::consts::OS {
                "windows" => "Windows",
                "macos" => "macOS",
                "linux" => "Linux",
                o => o,
            };
            let lines = [
                "BaseCraft".to_string(),
                format!("Version {}", env!("CARGO_PKG_VERSION")),
                format!("{} {os} {}", l("Système", "System"), std::env::consts::ARCH),
                String::new(),
                l("Licence : MIT", "License: MIT").to_string(),
            ];
            for (i, line) in lines.iter().enumerate() {
                let y = 167.0 + 15.0 * i as f32;
                crate::wpf::text(ui, o, 109.0, y, line, crate::wpf::INK);
            }
            let b = |x: f32, w: f32, s: &str, on: bool| {
                crate::wpf::button(ui, at(o, [x, 367.0, w, 17.0]), s, on, false).clicked()
            };
            b(
                42.0,
                148.0,
                l("Notes de publication", "Release Notes"),
                false,
            );
            if b(196.0, 120.0, l("Remerciements", "Acknowledgments"), true) {
                crate::script_ui::open_url(THANKS_URL);
            }
            if b(
                322.0,
                134.0,
                l("Contrat de licence", "License Agreement"),
                true,
            ) {
                crate::script_ui::open_url(LICENSE_URL);
            }
        });
        if shut || esc {
            self.app15.about = false;
        }
    }

    /// The « Couleurs » dialog (§2.7), laid out as Windows': the basic
    /// and custom colours on the left; the colour field, the HLS and RGB
    /// values and *Ajouter aux couleurs personnalisées* on the right.
    fn color_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.app15.color.take() else {
            return;
        };
        let mut done = None;
        let mut custom = self.app15.custom;
        // VIS-93: Windows' « Couleurs » opened full, in « MS Shell Dlg »
        // (Tahoma 11 px); capture pixels from `wpf::origin`.
        let title = l("Couleurs", "Color");
        let shut = crate::wpf::dialog(ctx, "app15_color", title, [447.0, 299.0], |ui| {
            use crate::wpf::at;
            let o = crate::wpf::origin(ui);
            let label = |ui: &egui::Ui, r: [f32; 4], s: &str| {
                let resp = crate::wpf::shell_text(ui, at(o, r), s, egui::Color32::BLACK);
                crate::fonts::note(ui.ctx(), resp.id, SHELL, 11.0);
            };
            label(
                ui,
                [7.0, 38.0, 210.0, 15.0],
                l("Couleurs de base :", "Basic colors:"),
            );
            for (i, c) in basic_colors().into_iter().enumerate() {
                let (col, row) = ((i % 8) as f32, (i / 8) as f32);
                let r = at(o, [7.0 + 26.25 * col, 54.0 + 23.3 * row, 26.0, 23.0]);
                let name = l("Couleur de base", "Basic color");
                if swatch(ui, r, Some(c), c == d.rgb, ("basic", i), name) {
                    d.rgb = c;
                    d.hls = rgb_to_hls(c);
                }
            }
            label(
                ui,
                [7.0, 203.0, 210.0, 15.0],
                l("Couleurs personnalisées :", "Custom colors:"),
            );
            for (i, c) in custom.iter().enumerate() {
                let (col, row) = ((i % 8) as f32, (i / 8) as f32);
                let r = at(o, [7.0 + 26.25 * col, 220.0 + 23.0 * row, 26.0, 23.0]);
                let name = l("Couleur personnalisée", "Custom color");
                if swatch(ui, r, *c, *c == Some(d.rgb), ("custom", i), name)
                    && let Some(c) = *c
                {
                    d.rgb = c;
                    d.hls = rgb_to_hls(c);
                }
            }
            let define = l(
                "Définir les couleurs personnalisées >>",
                "Define Custom Colors >>",
            );
            let b = crate::wpf::shell_button(ui, at(o, [7.0, 275.0, 207.0, 23.0]), define, false);
            crate::fonts::note(ui.ctx(), b.id, SHELL, 11.0);
            // Hue across, saturation up, at mid luminance; the luminance
            // of the colour down the bar beside it.
            let spec = at(o, [229.0, 38.0, 177.0, 189.0]);
            let [h, sat, lum] = d.hls;
            let picked = gradient(
                ui,
                spec,
                ("spectrum", 0),
                l("Teinte et saturation", "Hue and saturation"),
                |x, y| hls_to_rgb([(x * 239.0) as u16, ((1.0 - y) * 240.0) as u16, 120]),
            );
            if let Some((x, y)) = picked {
                d.hls = [(x * 239.0) as u16, ((1.0 - y) * 240.0) as u16, lum];
                d.rgb = hls_to_rgb(d.hls);
            }
            let p = ui.painter();
            let c = spec.min
                + egui::vec2(
                    f32::from(h) / 239.0 * spec.width(),
                    (1.0 - f32::from(sat) / 240.0) * spec.height(),
                );
            for (a, b) in [
                (egui::vec2(-9.0, 0.0), egui::vec2(-3.0, 0.0)),
                (egui::vec2(3.0, 0.0), egui::vec2(9.0, 0.0)),
                (egui::vec2(0.0, -9.0), egui::vec2(0.0, -3.0)),
                (egui::vec2(0.0, 3.0), egui::vec2(0.0, 9.0)),
            ] {
                p.line_segment([c + a, c + b], egui::Stroke::new(2.0, egui::Color32::BLACK));
            }
            let bar = at(o, [421.0, 38.0, 12.0, 189.0]);
            let y = bar.top() + (1.0 - f32::from(lum) / 240.0) * bar.height();
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(bar.right() + 2.0, y),
                    egui::pos2(bar.right() + 8.0, y - 5.0),
                    egui::pos2(bar.right() + 8.0, y + 5.0),
                ],
                egui::Color32::BLACK,
                egui::Stroke::NONE,
            ));
            if let Some((_, y)) =
                gradient(ui, bar, ("lum", 0), l("Luminance", "Luminance"), |_, y| {
                    hls_to_rgb([h, sat, ((1.0 - y) * 240.0) as u16])
                })
            {
                d.hls = [h, sat, ((1.0 - y) * 240.0) as u16];
                d.rgb = hls_to_rgb(d.hls);
            }
            let [r, g, b] = d.rgb;
            let sample = at(o, [229.0, 233.0, 60.0, 42.0]);
            ui.painter()
                .rect_filled(sample, 0.0, egui::Color32::from_rgb(r, g, b));
            ui.painter().rect_stroke(
                sample,
                0.0,
                egui::Stroke::new(1.0, egui::Color32::BLACK),
                egui::StrokeKind::Inside,
            );
            label(ui, [226.0, 276.0, 36.0, 15.0], l("Couleur", "Color"));
            label(ui, [262.0, 276.0, 27.0, 15.0], l("/Unie", "|Solid"));
            let rows = [
                (
                    [291.0, 236.0, 36.0],
                    l("Teinte :", "Hue:"),
                    [358.0, 236.0, 44.0],
                    l("Rouge :", "Red:"),
                ),
                (
                    [292.0, 259.0, 35.0],
                    l("Satur. :", "Sat:"),
                    [366.0, 259.0, 36.0],
                    l("Vert :", "Green:"),
                ),
                (
                    [297.0, 281.0, 30.0],
                    l("Lum. :", "Lum:"),
                    [366.0, 281.0, 36.0],
                    l("Bleu :", "Blue:"),
                ),
            ];
            let mut hls = d.hls.map(i32::from);
            let mut rgb = d.rgb.map(i32::from);
            let (mut hls_moved, mut rgb_moved) = (false, false);
            for (i, (a, an, b, bn)) in rows.into_iter().enumerate() {
                let y = [233.0, 255.0, 278.0][i];
                label(ui, [a[0], a[1], a[2], 15.0], an);
                label(ui, [b[0], b[1], b[2], 15.0], bn);
                let max = if i == 0 { 239 } else { 240 };
                hls_moved |= number(
                    ui,
                    at(o, [330.0, y, 27.0, 20.0]),
                    &mut hls[i],
                    max,
                    ("hls", i),
                    an,
                );
                rgb_moved |= number(
                    ui,
                    at(o, [405.0, y, 27.0, 20.0]),
                    &mut rgb[i],
                    255,
                    ("rgb", i),
                    bn,
                );
            }
            if hls_moved {
                d.hls = hls.map(|v| v as u16);
                d.rgb = hls_to_rgb(d.hls);
            } else if rgb_moved {
                d.rgb = rgb.map(|v| v as u8);
                d.hls = rgb_to_hls(d.rgb);
            }
            let button = |r: [f32; 4], s: &str| {
                let b = crate::wpf::shell_button(ui, at(o, r), s, true);
                crate::fonts::note(ui.ctx(), b.id, SHELL, 11.0);
                b.clicked()
            };
            if button([7.0, 301.0, 66.0, 23.0], "OK") {
                done = Some(true);
            }
            if button([79.0, 301.0, 66.0, 23.0], l("Annuler", "Cancel")) {
                done = Some(false);
            }
            let add = l(
                "Ajouter aux couleurs personnalisées",
                "Add to Custom Colors",
            );
            if button([229.0, 301.0, 213.0, 23.0], add) {
                let i = custom.iter().position(Option::is_none).unwrap_or(0);
                custom[i] = Some(d.rgb);
            }
        });
        if shut {
            done = Some(false);
        }
        self.app15.custom = custom;
        match done {
            // 🔸 how FileMaker stores the colour: as the swatches' colours.
            Some(true) => {
                self.menu_state.field = Some(d.field);
                self.menu_state.selection = d.sel;
                self.format_text(ctx, d.field, &Fmt::Color(d.rgb));
            }
            Some(false) => {}
            None => self.app15.color = Some(d),
        }
    }

    /// « Envoyer le courrier » (§2.4). *Envoyer* builds `mailto:` URLs
    /// for the mail client; SMTP, OAuth and attachments are greyed (a
    /// `mailto:` URL carries none).
    fn mail_ui(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.app15.mail.take() else {
            return;
        };
        let fields: Vec<(u32, String)> = self
            .table()
            .and_then(|t| self.doc.as_ref()?.db.table(t))
            .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
            .unwrap_or_default();
        let mut done = None;
        // VIS-94: a 594 × 491 px WPF dialog. Each caption is a label box
        // its text ends in (named twice, as WPF exposes it).
        let title = l("Envoyer le courrier", "Send Mail");
        let shut = crate::wpf::dialog(ctx, "app15_mail", title, [594.0, 491.0], |ui| {
            use crate::wpf::{self, at};
            let o = wpf::origin(ui);
            let caption = |ui: &mut egui::Ui, r: [f32; 4], dy: f32, s: &str| {
                crate::chrome::region(ui, at(o, r), s);
                wpf::text_right(ui, o, r[0] + r[2], r[1] + dy, s);
            };
            caption(
                ui,
                [16.0, 46.0, 71.0, 24.0],
                5.0,
                l("Envoyer via :", "Send via:"),
            );
            let client = l("Client de messagerie", "E-mail Client");
            let r = at(o, [96.0, 46.0, 220.0, 24.0]);
            let _ = wpf::combo(ui, r, "app15_via", client, true, &[((), client, true)]);
            caption(ui, [16.0, 101.0, 70.0, 22.0], 0.0, l("Créer :", "Create:"));
            let one = l(
                "Un courrier électronique utilisant des données de l'enregistrement actuel",
                "One email using data from the current record",
            );
            if wpf::radio_in(
                ui,
                at(o, [96.0, 101.0, 420.0, 16.0]),
                one,
                !m.multiple,
                true,
            ) {
                m.multiple = false;
            }
            let many = l(
                "Courriers électroniques multiples (un pour chaque enregistrement du jeu trouvé)",
                "Multiple emails (one for each record in found set)",
            );
            if wpf::radio_in(
                ui,
                at(o, [96.0, 121.0, 460.0, 16.0]),
                many,
                m.multiple,
                true,
            ) {
                m.multiple = true;
            }
            let labels = [
                l("À :", "To:"),
                l("Cc :", "CC:"),
                l("Cci :", "BCC:"),
                l("Objet :", "Subject:"),
                l("Message :", "Message:"),
            ];
            let collect = l(
                "Collecter les adresses dans tous les enregistrements trouvés",
                "Collect addresses across found set",
            );
            for (i, (label, p)) in labels.iter().zip(m.parts.iter_mut()).enumerate() {
                let y = [153.0, 213.0, 273.0, 333.0, 371.0][i];
                caption(ui, [16.0, y, 70.0, 22.0], 4.0, label);
                let h = if i == 4 { 95.0 } else { 22.0 };
                let r = at(o, [96.0, y, 456.0, h]);
                match p.field {
                    Some(f) => {
                        let name = fields
                            .iter()
                            .find(|x| x.0 == f)
                            .map_or("?", |x| x.1.as_str());
                        let mut shown = format!("<{name}>");
                        wpf::text_box(ui, r, &mut shown, label, false);
                    }
                    None => {
                        wpf::text_box(ui, r, &mut p.text, label, true);
                    }
                }
                // The field picker: Text, or a field of the table.
                let pick = wpf::button(ui, at(o, [558.0, y, 22.0, 22.0]), "…", true, false);
                egui::Popup::menu(&pick).show(|ui| {
                    if ui.button(l("Texte", "Text")).clicked() {
                        p.field = None;
                        ui.close();
                    }
                    for (id, name) in &fields {
                        if ui.button(name).clicked() {
                            p.field = Some(*id);
                            ui.close();
                        }
                    }
                });
                if i < 3 {
                    let r = at(o, [96.0, y + 28.0, 352.0, 16.0]);
                    wpf::check_in(ui, r, collect, true, &mut p.collect, p.field.is_some());
                }
            }
            // Attachments: a `mailto:` URL carries none.
            let attach = l("Joindre des fichiers", "Attach Files");
            let r = at(o, [16.0, 482.0, 125.0, 25.0]);
            wpf::icon_button(ui, r, attach, false, [1.0, 0.0], |p, r| {
                let ink = crate::chrome::rgb(0xA0A0A0);
                let s = egui::Stroke::new(1.0, ink);
                p.line_segment(
                    [
                        r.center_top() + egui::vec2(-2.0, 2.0),
                        r.center_bottom() + egui::vec2(-2.0, -2.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        r.center_top() + egui::vec2(2.0, 2.0),
                        r.center_bottom() + egui::vec2(2.0, -2.0),
                    ],
                    s,
                );
            });
            crate::chrome::region(ui, at(o, [33.0, 483.0, 109.0, 23.0]), attach);
            let (send, cancel) = (l("Envoyer", "Send"), l("Annuler", "Cancel"));
            if wpf::button(ui, at(o, [424.0, 482.0, 75.0, 25.0]), send, true, true).clicked() {
                done = Some(true);
            }
            if wpf::button(ui, at(o, [505.0, 482.0, 75.0, 25.0]), cancel, true, false).clicked() {
                done = Some(false);
            }
        });
        if shut {
            done = Some(false);
        }
        match done {
            Some(true) => {
                for u in self.mail_urls(&m) {
                    crate::script_ui::open_url(&u);
                }
            }
            Some(false) => {}
            None => self.app15.mail = Some(m),
        }
    }

    /// The `mailto:` URLs of dialog `m` on this window's records.
    pub(crate) fn mail_urls(&mut self, m: &Mail) -> Vec<String> {
        let Some(t) = self.table() else {
            return Vec::new();
        };
        let found = self.found(t).clone();
        let current = self.current_record();
        let Some(d) = self.doc.as_ref() else {
            return Vec::new();
        };
        m.urls(&found, current, &|f, r| d.db.value(t, r, f).to_text())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// C03: the dialog opens on 40 / 40 / 40, a grey (hue 160, sat 0).
    #[test]
    fn colour_values() {
        assert_eq!(rgb_to_hls([40, 40, 40]), [160, 0, 38]);
        assert_eq!(hls_to_rgb([160, 0, 38]), [40, 40, 40]);
        for c in [[255, 0, 0], [0, 128, 255], [12, 200, 99], [255, 255, 255]] {
            let back = hls_to_rgb(rgb_to_hls(c));
            for i in 0..3 {
                assert!(
                    (i32::from(back[i]) - i32::from(c[i])).abs() <= 3,
                    "{c:?} {back:?}"
                );
            }
        }
        assert_eq!(basic_colors().len(), 48);
    }

    /// S01–S03 through the app: the found set in its order with its
    /// current record; the same file from Layout mode; opening the file
    /// on the open file gives a new window named after it, with that
    /// found set; the file itself is not changed.
    #[test]
    fn snapshot_in_the_app() {
        let mut app = crate::ui_tests::shop_app();
        let t = app.table().unwrap();
        let d = app.doc.as_mut().unwrap();
        while d.db.table(t).unwrap().records.len() < 5 {
            d.db.new_record(t).unwrap();
        }
        let dir = std::env::temp_dir().join(format!("bc_fmpsl_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("shop.fmp12");
        app.doc.as_mut().unwrap().path = Some(file.clone());
        let before = app.doc.as_ref().unwrap().file.bytes().to_vec();
        app.found.insert(t, vec![4, 0, 1, 2]);
        app.current.insert(t, 1);
        let ids: Vec<u32> = {
            let tb = app.doc.as_ref().unwrap().db.table(t).unwrap();
            [4, 0, 1, 2].iter().map(|r| tb.records[*r].id).collect()
        };
        let s = app.snapshot(&[]).unwrap();
        assert_eq!(s.rows, ids);
        assert_eq!(s.selected, ids[1]);
        assert_eq!(s.base_table, t);
        assert!(s.paths[0].starts_with(if cfg!(windows) {
            "filewin:/"
        } else {
            "filemac:/"
        }));
        let text = s.write();
        assert!(text.contains("<Mode value=\"browseMode\"></Mode>"));
        assert!(text.contains(&format!("{}-{}", ids[1], ids[3])), "{text}");
        app.enter_layout();
        assert_eq!(app.snapshot(&[]).unwrap().write(), text, "S02");
        app.browse_mode();
        let link = dir.join("S1.fmpsl");
        std::fs::write(&link, &text).unwrap();
        app.found.remove(&t);
        app.current.insert(t, 0);
        app.open_snapshot(&link);
        assert_eq!(app.front_name(), "S1", "S03");
        assert_eq!(app.window_names().len(), 2);
        assert_eq!(app.found[&t], [4, 0, 1, 2]);
        assert_eq!(app.current[&t], 1);
        assert_eq!(app.mode(), Mode::Browse);
        assert_eq!(app.doc.as_ref().unwrap().file.bytes(), &before[..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The About box and the ruler, drawn.
    #[test]
    fn about_and_ruler_drawn() {
        use egui_kittest::kittest::Queryable;
        let mut h = crate::ui_tests::harness_for(crate::ui_tests::shop_app());
        h.run_steps(2);
        h.state_mut().app15.about = true;
        h.state_mut().app15.ruler = true;
        h.run_steps(3);
        let v = format!("Version {}", env!("CARGO_PKG_VERSION"));
        assert!(h.query_by_label(&v).is_some());
        assert!(h.query_by_label("BaseCraft").is_some());
    }

    #[test]
    fn mail_urls() {
        let mut m = Mail::default();
        m.parts[0].text = "a@b.c".into();
        m.parts[3].text = "Hi there".into();
        let none = |_: u32, _: usize| String::new();
        assert_eq!(
            m.urls(&[0, 1], Some(0), &none),
            ["mailto:a@b.c?subject=Hi%20there"]
        );
        m.multiple = true;
        m.parts[0] = Part {
            field: Some(7),
            ..Default::default()
        };
        let v = |f: u32, r: usize| format!("u{r}@x.y{f}");
        assert_eq!(
            m.urls(&[0, 1], Some(0), &v),
            [
                "mailto:u0@x.y7?subject=Hi%20there",
                "mailto:u1@x.y7?subject=Hi%20there"
            ]
        );
        m.parts[0].collect = true;
        m.multiple = false;
        assert_eq!(
            m.urls(&[0, 1], Some(1), &v),
            ["mailto:u0@x.y7%2Cu1@x.y7?subject=Hi%20there"]
        );
    }
}
