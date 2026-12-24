//! APP-11: text formatting in Browse mode. The Format menu's Font, Size,
//! Style, Alignment, Line Spacing and Text Color commands act on the
//! selection in the field entered (alignment and line spacing on the
//! paragraphs it touches) and are stored as the value's style runs
//! (`fmstore::styled`, through `engine::Table::set_styled`); View ›
//! Formatting Bar shows the same commands as controls.
//!
//! A character command with only an insertion point sets the style of
//! what is typed next there (APP-11 v1.1 §2.6). Edit › Copy in a field
//! also puts the selection on the clipboard as Rich Text Format (§2.5,
//! §2.6, [`rtf`]). The three *Autre…* dialogs stay greyed (🔸).

use std::ops::Range;

use eframe::egui;
use engine::Styled;
use fmstore::styled::{Attr, CharStyle, ParaStyle, align, attr, mask, para};

use crate::look::Look;
use crate::toolbar::{self, Focus};
use crate::{App, Mode};

/// A Format command on the text of the field entered.
#[derive(Debug, Clone, PartialEq)]
pub enum Fmt {
    /// *Texte brut*: every character attribute removed (T15).
    Plain,
    /// A face attribute: set, or cleared when the whole selection has it
    /// already.
    Face(Attr),
    /// A size in points.
    Size(u16),
    /// *Agrandir la taille* (`true`, T19) / *Réduire la taille*.
    Grow(bool),
    Color([u8; 3]),
    /// A font family.
    Font(String),
    /// A paragraph alignment ([`align`]).
    Align(u8),
    /// Line spacing, in lines: *Simple* 1, *Double* 2.
    Spacing(u8),
}

/// Format › Size's sizes.
pub const SIZES: [u16; 13] = [6, 8, 9, 10, 11, 12, 13, 14, 18, 24, 36, 48, 72];

/// Format › Text Color's swatches. ponytail: FileMaker's grid colours were
/// not read (APP-11 🔸 T21); these hold the two the vectors used
/// (`002939`, `C0EDFE`) among greys and plain hues.
pub const SWATCHES: [[u8; 3]; 20] = [
    [0x00, 0x00, 0x00],
    [0x40, 0x40, 0x40],
    [0x80, 0x80, 0x80],
    [0xC0, 0xC0, 0xC0],
    [0xFF, 0xFF, 0xFF],
    [0x00, 0x29, 0x39],
    [0xC0, 0xED, 0xFE],
    [0xC0, 0x00, 0x00],
    [0xFF, 0x00, 0x00],
    [0xFF, 0xC0, 0x00],
    [0xFF, 0xFF, 0x00],
    [0x92, 0xD0, 0x50],
    [0x00, 0xB0, 0x50],
    [0x00, 0xB0, 0xF0],
    [0x00, 0x70, 0xC0],
    [0x00, 0x20, 0x60],
    [0x70, 0x30, 0xA0],
    [0xFF, 0x00, 0xFF],
    [0x99, 0x66, 0x33],
    [0xFF, 0x99, 0xCC],
];

/// APP-15 v1.1 §2.7.1: Format › Text Color's swatches, 120 in Browse
/// mode and 168 in Layout mode, the first black. ponytail: FileMaker's
/// grid colours were not read (APP-11 🔸 T21): [`SWATCHES`], then ten
/// hues at ten lightnesses; Layout mode adds the 48 basic colours of
/// « Couleurs » (🔸 what FileMaker's 48 extra ones are).
pub fn swatch_colors(layout: bool) -> Vec<[u8; 3]> {
    let mut v = SWATCHES.to_vec();
    for l in 0..10u16 {
        for h in 0..10u16 {
            v.push(crate::app15::hls_to_rgb([h * 24, 180, 30 + l * 20]));
        }
    }
    if layout {
        v.extend(crate::app15::basic_colors());
    }
    v
}

/// The field's own text style, the context the runs fill unset
/// attributes from (§2.3: « the field on the layout gave size 16 and
/// colour `282828` »).
#[derive(Debug, Clone, Default)]
pub struct FieldLook {
    pub size: f32,
    pub rgba: [u8; 4],
    /// The font family list (`"arial,sans-serif"`).
    pub family: Option<String>,
    /// [`Look::align`]: 0 left, 1 centre, 2 right.
    pub align: u8,
}

fn look_id(id: egui::Id) -> egui::Id {
    id.with("app11_look")
}

/// Remembers the look of field editor `id` (Browse mode, while entered).
pub fn remember(ctx: &egui::Context, id: egui::Id, lk: &Look) {
    let fl = FieldLook {
        size: lk.font_size,
        rgba: lk.color.to_array(),
        family: lk.family.clone(),
        align: lk.align,
    };
    ctx.data_mut(|d| d.insert_temp(look_id(id), fl));
}

impl FieldLook {
    fn of(ctx: &egui::Context, id: egui::Id) -> Self {
        ctx.data(|d| d.get_temp(look_id(id))).unwrap_or(FieldLook {
            size: 12.0,
            rgba: [0, 0, 0, 255],
            ..Default::default()
        })
    }
    fn char_base(&self) -> CharStyle {
        CharStyle::plain(self.size.round().clamp(1.0, 999.0) as u16, self.rgba)
    }
    fn para_base(&self) -> ParaStyle {
        ParaStyle::new(0, 1.0, self.align.min(2) + 1)
    }
    /// The installed family the field's font list names.
    fn family(&self) -> String {
        let list = self.family.as_deref().unwrap_or("sans-serif");
        print::fonts::find(list, false, false).map_or_else(
            || {
                list.split(',')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            },
            |f| f.family,
        )
    }
}

/// What the menu checks and the formatting bar show: the style at the
/// insertion point (the character before it) or at the selection's start.
#[derive(Debug, Clone)]
pub struct Current {
    pub chars: CharStyle,
    pub para: ParaStyle,
    pub family: String,
    pub size: u16,
    pub rgb: [u8; 3],
}

impl Current {
    /// Face attribute `a` on.
    pub fn has(&self, a: Attr) -> bool {
        self.chars.has_attr(a)
    }
    pub fn plain(&self) -> bool {
        self.chars.mask() == 0
    }
    pub fn align(&self) -> u8 {
        self.para.align()
    }
    pub fn spacing(&self) -> f32 {
        self.para.spacing()
    }
}

/// The selection of text edit `id`, in characters.
fn selection(ctx: &egui::Context, id: egui::Id) -> Range<usize> {
    egui::TextEdit::load_state(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map_or(0..0, |r| {
            let (a, b) = (r.primary.index.0, r.secondary.index.0);
            a.min(b)..a.max(b)
        })
}

/// A style set at an insertion point for the next typing (§2.6): the
/// caret's place and the text's length then, in characters.
#[derive(Debug, Clone, Copy)]
struct Typing {
    at: usize,
    len: usize,
    style: CharStyle,
}

fn typing_id(id: egui::Id) -> egui::Id {
    id.with("app11_typing")
}

fn typing(ctx: &egui::Context, id: egui::Id) -> Option<Typing> {
    ctx.data(|d| d.get_temp(typing_id(id)))
}

fn set_typing(ctx: &egui::Context, id: egui::Id, t: Option<Typing>) {
    ctx.data_mut(|d| match t {
        Some(t) => {
            d.insert_temp(typing_id(id), t);
        }
        None => d.remove::<Typing>(typing_id(id)),
    });
}

/// Characters of one style, for [`rtf`].
#[derive(Debug, Clone)]
pub struct RtfRun {
    pub family: String,
    pub size: u16,
    pub rgb: [u8; 3],
    pub style: CharStyle,
    pub text: String,
}

/// The RTF control words of each face attribute (§2.6), on and off.
/// Lower case and highlight have none (« the RTF form does not carry
/// it »); italic, underline and strike-through use RTF's own words.
const RTF_FACES: [(Attr, &str, &str); 14] = [
    (attr::BOLD, r"\b", r"\b0"),
    (attr::ITALIC, r"\i", r"\i0"),
    (attr::UNDERLINE, r"\ul", r"\ulnone"),
    (attr::WORD_UNDERLINE, r"\ulw", r"\ulnone"),
    (attr::DOUBLE_UNDERLINE, r"\uldb", r"\ulnone"),
    (attr::CONDENSE, r"\expnd-4", r"\expnd0"),
    (attr::EXTEND, r"\expnd4", r"\expnd0"),
    (attr::STRIKE, r"\strike", r"\strike0"),
    (attr::SMALL_CAPS, r"\scaps", r"\scaps0"),
    (attr::UPPER, r"\caps", r"\caps0"),
    // §2.6: *Nom propre* gives `\caps0`.
    (attr::TITLE, r"\caps0", ""),
    (attr::SUPER, r"\super", r"\nosupersub"),
    (attr::SUB, r"\sub", r"\nosupersub"),
    (attr::HIGHLIGHT, "", ""),
];

/// Runs as the Rich Text Format FileMaker copies (APP-11 §2.5): font and
/// colour tables, then per run the colour, faces, font and size that
/// change (`\cf1\b\f0\fs36 TT`), the text escaped.
pub fn rtf(runs: &[RtfRun]) -> String {
    let mut fonts: Vec<&str> = Vec::new();
    let mut colors: Vec<[u8; 3]> = Vec::new();
    for r in runs {
        if !fonts.contains(&r.family.as_str()) {
            fonts.push(&r.family);
        }
        if !colors.contains(&r.rgb) {
            colors.push(r.rgb);
        }
    }
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\n{\\fonttbl");
    for (i, f) in fonts.iter().enumerate() {
        out += &format!("{{\\f{i}\\fnil\\fcharset0 {f};}}");
    }
    out += "}\n{\\colortbl ;";
    for [r, g, b] in &colors {
        out += &format!("\\red{r}\\green{g}\\blue{b};");
    }
    out += "}\n\\viewkind4\\uc1\\pard\n";
    let mut prev: Option<&RtfRun> = None;
    for r in runs {
        let mut codes = String::new();
        if prev.is_none_or(|p| p.rgb != r.rgb) {
            let cf = colors.iter().position(|c| *c == r.rgb).unwrap_or(0) + 1;
            codes += &format!("\\cf{cf}");
        }
        for (a, on, off) in RTF_FACES {
            let was = prev.is_some_and(|p| p.style.has_attr(a));
            let is = r.style.has_attr(a);
            if is && !was {
                codes += on;
            } else if was && !is && !r.style.has(a.mask) {
                codes += off;
            }
        }
        if prev.is_none_or(|p| p.family != r.family) {
            let fi = fonts.iter().position(|f| *f == r.family).unwrap_or(0);
            codes += &format!("\\f{fi}");
        }
        if prev.is_none_or(|p| p.size != r.size) {
            codes += &format!("\\fs{}", u32::from(r.size) * 2);
        }
        if !codes.is_empty() {
            out += &codes;
            out.push(' ');
        }
        for c in r.text.chars() {
            match c {
                '\\' | '{' | '}' => {
                    out.push('\\');
                    out.push(c);
                }
                '\r' | '\n' => out += "\\par\n",
                c if c.is_ascii() => out.push(c),
                c => {
                    let mut b = [0u16; 2];
                    for u in c.encode_utf16(&mut b) {
                        out += &format!("\\u{}?", *u as i16);
                    }
                }
            }
        }
        prev = Some(r);
    }
    out.push('}');
    out
}

/// The next size of [`SIZES`] above (`up`) or below `s`.
pub(crate) fn step(s: u16, up: bool) -> u16 {
    if up {
        SIZES.iter().copied().find(|&x| x > s).unwrap_or(s)
    } else {
        SIZES.iter().rev().copied().find(|&x| x < s).unwrap_or(s)
    }
}

impl App {
    /// The field the Format menu acts on: Browse mode, a record's field
    /// entered (kept while the menu is open).
    pub(crate) fn format_field(&self) -> Option<Focus> {
        (self.mode() == Mode::Browse)
            .then_some(self.menu_state.field)
            .flatten()
            .filter(|f| f.record.is_some())
    }

    /// APP-11 v1.1 §2.6: Layout mode with a text object selected: its
    /// style for the Format menu, and the font families it lists.
    pub(crate) fn layout_text_style(&self) -> Option<(Current, Vec<String>)> {
        if self.mode() != Mode::Layout {
            return None;
        }
        self.designer.as_ref()?.text_style(self.doc.as_ref()?)
    }

    /// The formatting bar's field: the one last entered, in Browse mode
    /// (a click on the bar takes the keyboard from it).
    pub(crate) fn bar_field(&self, ctx: &egui::Context) -> Option<Focus> {
        (self.mode() == Mode::Browse)
            .then(|| toolbar::last_focus(ctx))
            .flatten()
            .filter(|f| f.record.is_some())
    }

    /// The font table's family names (`19/05`), by id.
    fn font_names(&self) -> std::collections::BTreeMap<u16, String> {
        let Some(d) = self.doc.as_ref() else {
            return Default::default();
        };
        fmstore::themes::read_fonts(d.file.bytes())
            .map(|m| m.into_iter().map(|(k, f)| (k, f.name)).collect())
            .unwrap_or_default()
    }

    /// The font families Format › Font lists: the file's font table and
    /// the field's own, in alphabetical order. ponytail: not every font
    /// installed (no font listing without a new dependency).
    pub(crate) fn font_families(&self, ctx: &egui::Context, f: Focus) -> Vec<String> {
        let mut v: Vec<String> = self.font_names().into_values().collect();
        v.push(FieldLook::of(ctx, f.id).family());
        v.sort_by_key(|s| s.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        v
    }

    /// The style shown for field `f` ([`Current`]).
    pub(crate) fn current_style(&self, ctx: &egui::Context, f: Focus) -> Option<Current> {
        let (t, rec, key) = f.record?;
        let tb = self.doc.as_ref()?.db.table(t)?;
        let text = tb.raw(rec, key).cloned().unwrap_or_default();
        let st = tb.styled(rec, key).unwrap_or_else(|| Styled::plain(&text));
        let fl = FieldLook::of(ctx, f.id);
        let (base, pbase) = (fl.char_base(), fl.para_base());
        let sel = selection(ctx, f.id);
        let at = if sel.is_empty() {
            sel.start.saturating_sub(1)
        } else {
            sel.start
        };
        let mut chars = st.per_char(base).get(at).copied().unwrap_or(base);
        // §2.6: the style set at the insertion point for the next typing.
        if sel.is_empty()
            && let Some(p) = typing(ctx, f.id).filter(|p| p.at == sel.start)
        {
            chars = p.style;
        }
        let starts = st.para_starts();
        let p = starts.iter().rposition(|s| *s <= sel.start).unwrap_or(0);
        let mut para = st.per_para(pbase).get(p).copied().unwrap_or(pbase);
        if para.mask() & para::ALIGN == 0 {
            para.0[29] = pbase.align();
        }
        if para.mask() & para::SPACING == 0 {
            para.0[14..18].copy_from_slice(&1f32.to_be_bytes());
        }
        let family = match chars.has(mask::FONT) {
            true => self.font_names().get(&chars.font()).cloned(),
            false => None,
        }
        .unwrap_or_else(|| fl.family());
        let size = if chars.has(mask::SIZE) {
            chars.size()
        } else {
            base.size()
        };
        let c = if chars.has(mask::COLOR) {
            chars.rgba()
        } else {
            base.rgba()
        };
        Some(Current {
            chars,
            para,
            family,
            size,
            rgb: [c[0], c[1], c[2]],
        })
    }

    /// The id of `family`'s face in this weight and slant in the file's
    /// font table (added when missing, as FileMaker added `Arial-BoldMT`,
    /// §2.3), `None` when no such face is installed.
    fn font_id(&mut self, family: &str, bold: bool, italic: bool) -> Option<u16> {
        let (name, ps) = crate::fonts::postscript(family, bold, italic)?;
        let d = self.doc.as_mut()?;
        let mut bytes = d.file.bytes().to_vec();
        let id =
            fmstore::themes::ensure_font(&mut bytes, &name, Some(&ps), Default::default()).ok()?;
        if bytes != d.file.bytes() {
            d.file = d.file.replaced(bytes).ok()?;
            // The new face's family, for drawing the runs.
            if let Ok(th) = fmp12::theme::themes(&d.file) {
                d.db.themes = th;
            }
        }
        Some(id)
    }

    /// Applies `cmd` to the selection of field `f`, stores the runs and
    /// gives the field the keyboard back with its selection.
    pub(crate) fn format_text(&mut self, ctx: &egui::Context, f: Focus, cmd: &Fmt) {
        // A click on the menu bar took the keyboard from the field, which
        // then kept only its insertion point: the selection as it was
        // before the menu opened.
        if self.menu_state.field.is_some_and(|m| m.id == f.id)
            && let Some(sel) = self.menu_state.selection
        {
            let mut st = egui::TextEdit::load_state(ctx, f.id).unwrap_or_default();
            st.cursor.set_char_range(Some(sel));
            st.store(ctx, f.id);
        }
        self.format_value(ctx, f, cmd);
        if let Some(st) = egui::TextEdit::load_state(ctx, f.id) {
            self.menu_state.selection = st.cursor.char_range();
            st.store(ctx, f.id);
        }
        self.refocus(f);
    }

    fn format_value(&mut self, ctx: &egui::Context, f: Focus, cmd: &Fmt) -> Option<()> {
        let (t, rec, key) = f.record?;
        let fl = FieldLook::of(ctx, f.id);
        let (base, pbase) = (fl.char_base(), fl.para_base());
        let field_family = fl.family();
        let names = self.font_names();
        let db = &self.doc.as_ref()?.db;
        if !db.can_edit_field(t, rec, engine::split_rep_key(key).0) {
            return None;
        }
        let tb = db.table(t)?;
        let text = tb.raw(rec, key).cloned().unwrap_or_default();
        let mut st = tb.styled(rec, key).unwrap_or_else(|| Styled::plain(&text));
        let per = st.per_char(base);
        let sel = selection(ctx, f.id);
        let sel = sel.start.min(per.len())..sel.end.min(per.len());
        let family_of = |c: &CharStyle| match c.has(mask::FONT) {
            true => names
                .get(&c.font())
                .cloned()
                .unwrap_or(field_family.clone()),
            false => field_family.clone(),
        };
        match cmd {
            Fmt::Align(a) => {
                st.apply_paras(sel, pbase, |p| p.set_align(*a));
                return self.store_styled(t, rec, key, st);
            }
            Fmt::Spacing(n) => {
                st.apply_paras(sel, pbase, |p| p.set_spacing(f32::from(*n)));
                return self.store_styled(t, rec, key, st);
            }
            _ => {}
        }
        // §2.6: with only an insertion point, the style of what is typed
        // next there: the one set before, or the character's before it.
        let typing_at = sel.is_empty().then_some(sel.start);
        let chosen: Vec<CharStyle> = match typing_at {
            Some(at) => vec![typing(ctx, f.id).filter(|p| p.at == at).map_or_else(
                || per.get(at.wrapping_sub(1)).copied().unwrap_or(base),
                |p| p.style,
            )],
            None => per[sel.clone()].to_vec(),
        };
        let mut after = chosen.clone();
        match cmd {
            Fmt::Align(_) | Fmt::Spacing(_) => {}
            Fmt::Plain => after.iter_mut().for_each(|c| c.clear(base)),
            Fmt::Size(n) => after.iter_mut().for_each(|c| {
                c.set_mask(c.mask() | mask::SIZE);
                c.set_size(*n);
            }),
            Fmt::Grow(up) => after.iter_mut().for_each(|c| {
                let now = if c.has(mask::SIZE) {
                    c.size()
                } else {
                    base.size()
                };
                c.set_mask(c.mask() | mask::SIZE);
                c.set_size(step(now, *up));
            }),
            Fmt::Color([r, g, b]) => after.iter_mut().for_each(|c| {
                c.set_mask(c.mask() | mask::COLOR);
                c.set_rgba([*r, *g, *b, 0xFF]);
            }),
            Fmt::Face(a) => {
                let on = !chosen.iter().all(|c| c.has_attr(*a));
                for c in &mut after {
                    c.set_attr(*a, on);
                }
                // §2.3: bold and italic also set the font, to the face of
                // the family in that weight and slant.
                if matches!(a.mask, mask::BOLD | mask::ITALIC) {
                    let want: Vec<(String, bool, bool)> = after
                        .iter()
                        .map(|c| (family_of(c), c.has(mask::BOLD), c.has(mask::ITALIC)))
                        .collect();
                    let ids = self.font_ids(&want, &field_family);
                    for (c, id) in after.iter_mut().zip(ids) {
                        set_font(c, id);
                    }
                }
            }
            Fmt::Font(name) => {
                let want: Vec<(String, bool, bool)> = chosen
                    .iter()
                    .map(|c| (name.clone(), c.has(mask::BOLD), c.has(mask::ITALIC)))
                    .collect();
                // Not regular in the field's family: the font stays set.
                let ids = self.font_ids(&want, "");
                for (c, id) in after.iter_mut().zip(ids) {
                    set_font(c, id);
                }
            }
        }
        if let Some(at) = typing_at {
            let len = text.chars().count();
            set_typing(
                ctx,
                f.id,
                Some(Typing {
                    at,
                    len,
                    style: after[0],
                }),
            );
            return Some(());
        }
        let mut i = 0;
        st.apply_chars(sel, base, |c| {
            *c = after[i];
            i += 1;
        });
        self.store_styled(t, rec, key, st)
    }

    /// Stores runs `st` as value `key` of record `rec`.
    fn store_styled(&mut self, t: u32, rec: usize, key: u32, st: Styled) -> Option<()> {
        let d = self.doc.as_mut()?;
        let tb = d.db.tables.iter_mut().find(|x| x.id == t)?;
        let global = tb.is_global(key);
        tb.set_styled(rec, key, Some(st));
        if !global {
            d.db.touch(t, rec);
        }
        self.dirty = true;
        Some(())
    }

    /// §2.6: once the style set at an insertion point is pending, the
    /// characters typed there take it; the caret moved elsewhere drops it.
    /// Called each frame, before the field's editor.
    pub(crate) fn typing_style(&mut self, ctx: &egui::Context) {
        let Some(f) = toolbar::last_focus(ctx).filter(|f| f.record.is_some()) else {
            return;
        };
        let Some(p) = typing(ctx, f.id) else { return };
        if ctx.memory(|m| m.focused()) != Some(f.id) {
            return;
        }
        let Some((t, rec, key)) = f.record else {
            return;
        };
        let Some(tb) = self.doc.as_ref().and_then(|d| d.db.table(t)) else {
            return;
        };
        let text = tb.raw(rec, key).cloned().unwrap_or_default();
        let n = text.chars().count();
        let sel = selection(ctx, f.id);
        if n == p.len && sel == (p.at..p.at) {
            return;
        }
        set_typing(ctx, f.id, None);
        let typed = n.saturating_sub(p.len);
        if typed == 0 || sel != (p.at + typed..p.at + typed) {
            return;
        }
        let base = FieldLook::of(ctx, f.id).char_base();
        let mut st = tb.styled(rec, key).unwrap_or_else(|| Styled::plain(&text));
        st.apply_chars(p.at..p.at + typed, base, |c| *c = p.style);
        self.store_styled(t, rec, key, st);
    }

    /// The selection of field `f` as Rich Text Format (§2.5), for the
    /// clipboard; `None` with nothing selected.
    pub(crate) fn selection_rtf(&self, ctx: &egui::Context, f: Focus) -> Option<String> {
        let (t, rec, key) = f.record?;
        let tb = self.doc.as_ref()?.db.table(t)?;
        let text = tb.raw(rec, key).cloned().unwrap_or_default();
        let st = tb.styled(rec, key).unwrap_or_else(|| Styled::plain(&text));
        let fl = FieldLook::of(ctx, f.id);
        let base = fl.char_base();
        let per = st.per_char(base);
        let sel = selection(ctx, f.id);
        let sel = sel.start.min(per.len())..sel.end.min(per.len());
        if sel.is_empty() {
            return None;
        }
        let names = self.font_names();
        let family = fl.family();
        let chars: Vec<char> = text.chars().collect();
        let runs: Vec<RtfRun> = per[sel.clone()]
            .iter()
            .zip(&chars[sel])
            .map(|(c, ch)| RtfRun {
                family: c
                    .has(mask::FONT)
                    .then(|| names.get(&c.font()).cloned())
                    .flatten()
                    .unwrap_or_else(|| family.clone()),
                size: if c.has(mask::SIZE) {
                    c.size()
                } else {
                    base.size()
                },
                rgb: {
                    let [r, g, b, _] = if c.has(mask::COLOR) {
                        c.rgba()
                    } else {
                        base.rgba()
                    };
                    [r, g, b]
                },
                style: *c,
                text: ch.to_string(),
            })
            .collect();
        Some(rtf(&runs))
    }

    /// The font id of each (family, bold, italic): `Some(None)` for the
    /// regular face of `own` (the field's: no font set), `None` when the
    /// face is not installed (the font left as it is).
    fn font_ids(&mut self, want: &[(String, bool, bool)], own: &str) -> Vec<FontPick> {
        let mut known: Vec<(&(String, bool, bool), FontPick)> = Vec::new();
        want.iter()
            .map(|w| {
                if let Some(k) = known.iter().find(|k| k.0 == w) {
                    return k.1;
                }
                let id = if !w.1 && !w.2 && w.0.eq_ignore_ascii_case(own) {
                    Some(None)
                } else {
                    self.font_id(&w.0, w.1, w.2).map(Some)
                };
                known.push((w, id));
                id
            })
            .collect()
    }

    /// The field gets the keyboard back next frame, its selection kept
    /// (as after Edit › Copy, [`crate::menus`]).
    fn refocus(&mut self, f: Focus) {
        self.menu_state.refocus(f);
    }

    /// APP-11 §2.2: the formatting bar, a grey band under the layout bar:
    /// font, size, text colour (with its menu), highlight, B, I, U, the
    /// four alignments. Its controls show the style at the insertion
    /// point of the field last entered and act on it.
    pub(crate) fn formatting_bar(&mut self, ui: &mut egui::Ui) {
        let field = self.bar_field(ui.ctx());
        let cur = field.and_then(|f| self.current_style(ui.ctx(), f));
        let fonts = field
            .map(|f| self.font_families(ui.ctx(), f))
            .unwrap_or_default();
        let mut cmd = None;
        ui.add_enabled_ui(cur.is_some(), |ui| {
            ui.horizontal_centered(|ui| {
                let family = cur.as_ref().map_or("", |c| c.family.as_str());
                let r = egui::ComboBox::from_id_salt("app11_font")
                    .selected_text(family)
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for f in &fonts {
                            if ui.selectable_label(f == family, f).clicked() {
                                cmd = Some(Fmt::Font(f.clone()));
                            }
                        }
                    });
                crate::chrome::named(r.response, crate::tr("Font"));
                let size = cur.as_ref().map_or(0, |c| c.size);
                let r = egui::ComboBox::from_id_salt("app11_size")
                    .selected_text(format!("{size} pt"))
                    .width(60.0)
                    .show_ui(ui, |ui| {
                        for s in SIZES {
                            if ui.selectable_label(s == size, s.to_string()).clicked() {
                                cmd = Some(Fmt::Size(s));
                            }
                        }
                    });
                crate::chrome::named(r.response, crate::tr("Size"));
                let rgb = cur.as_ref().map_or([0; 3], |c| c.rgb);
                let [r, g, b] = rgb;
                let swatch = egui::Button::new("A")
                    .fill(egui::Color32::from_rgb(r, g, b))
                    .min_size(egui::vec2(22.0, 20.0));
                if ui.add(swatch).clicked() {
                    cmd = Some(Fmt::Color(rgb));
                }
                ui.menu_button("▾", |ui| {
                    if let Some(c) = swatches(ui, &swatch_colors(false)) {
                        cmd = Some(Fmt::Color(c));
                        ui.close();
                    }
                });
                let on = |a: Attr| cur.as_ref().is_some_and(|c| c.has(a));
                let hl = egui::Button::new(egui::RichText::new("T").strong())
                    .fill(egui::Color32::YELLOW)
                    .selected(on(attr::HIGHLIGHT));
                if ui.add(hl).clicked() {
                    cmd = Some(Fmt::Face(attr::HIGHLIGHT));
                }
                for (t, m) in [
                    ("B", attr::BOLD),
                    ("I", attr::ITALIC),
                    ("U", attr::UNDERLINE),
                ] {
                    let mut txt = egui::RichText::new(t);
                    txt = match m {
                        attr::BOLD => txt.strong(),
                        attr::ITALIC => txt.italics(),
                        _ => txt.underline(),
                    };
                    if ui.add(egui::Button::new(txt).selected(on(m))).clicked() {
                        cmd = Some(Fmt::Face(m));
                    }
                }
                ui.separator();
                let now = cur.as_ref().map_or(0, Current::align);
                for (_, en, _, a) in ALIGNS {
                    let r = crate::chrome::named(ui.add(AlignIcon(a, now == a)), crate::tr(en));
                    if r.on_hover_text(crate::tr(en)).clicked() {
                        cmd = Some(Fmt::Align(a));
                    }
                }
            });
        });
        if let (Some(f), Some(c)) = (field, cmd) {
            let ctx = ui.ctx().clone();
            self.format_text(&ctx, f, &c);
        }
    }
}

/// The colour swatches `colors` in a grid of twelve; the one clicked.
pub fn swatches(ui: &mut egui::Ui, colors: &[[u8; 3]]) -> Option<[u8; 3]> {
    let mut picked = None;
    egui::Grid::new("app11_swatches")
        .spacing(egui::vec2(2.0, 2.0))
        .show(ui, |ui| {
            for (i, c) in colors.iter().enumerate() {
                let [r, g, b] = *c;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, crate::app15::hex(*c))
                });
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_rgb(r, g, b));
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(1.0, egui::Color32::GRAY),
                    egui::StrokeKind::Inside,
                );
                if resp.clicked() {
                    picked = Some(*c);
                }
                if i % 12 == 11 {
                    ui.end_row();
                }
            }
        });
    picked
}

/// An alignment button: four lines aligned left, centred, right or
/// justified.
struct AlignIcon(u8, bool);

impl egui::Widget for AlignIcon {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
        let v = ui.style().interact_selectable(&resp, self.1);
        ui.painter().rect_filled(rect, 2.0, v.weak_bg_fill);
        let stroke = egui::Stroke::new(1.0, v.fg_stroke.color);
        for (i, w) in [12.0, 8.0, 12.0, 8.0].into_iter().enumerate() {
            let w = if self.0 == align::JUSTIFY { 12.0 } else { w };
            let y = rect.top() + 5.0 + 3.0 * i as f32;
            let x = match self.0 {
                align::CENTER => rect.center().x - w / 2.0,
                align::RIGHT => rect.right() - 5.0 - w,
                _ => rect.left() + 5.0,
            };
            ui.painter().hline(x..=x + w, y, stroke);
        }
        resp
    }
}

/// [`App::font_ids`]'s answer for one face.
type FontPick = Option<Option<u16>>;

/// Sets `c`'s font from [`App::font_ids`]'s answer.
fn set_font(c: &mut CharStyle, id: FontPick) {
    match id {
        Some(Some(n)) => {
            c.set_mask(c.mask() | mask::FONT);
            c.set_font(n);
        }
        Some(None) => {
            c.set_mask(c.mask() & !mask::FONT);
            c.set_font(0);
        }
        None => {}
    }
}

/// The alignment commands of the menu and the bar: (French, English,
/// shortcut, alignment).
pub const ALIGNS: [(&str, &str, &str, u8); 4] = [
    ("A gauche", "Align Left", "Ctrl+Shift+L", align::LEFT),
    ("Centré", "Center", "Ctrl+*", align::CENTER),
    ("A droite", "Align Right", "Ctrl+Shift+ù", align::RIGHT),
    ("Justifié", "Full Justify", "Ctrl+Shift+$", align::JUSTIFY),
];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::menus::Node;

    #[test]
    fn sizes_step() {
        assert_eq!(step(16, true), 18);
        assert_eq!(step(16, false), 14);
        assert_eq!(step(72, true), 72);
    }

    /// Format menu path `path` of the bar: (enabled, checked).
    fn item(bar: &[crate::menus::Menu], path: &[&str]) -> (bool, bool) {
        let mut nodes = &bar.iter().find(|m| m.label == path[0]).unwrap().items;
        for p in &path[1..path.len() - 1] {
            nodes = nodes
                .iter()
                .find_map(|n| match n {
                    Node::Sub { label, items, .. } if label == p => Some(items),
                    _ => None,
                })
                .unwrap();
        }
        let last = path[path.len() - 1];
        nodes
            .iter()
            .find_map(|n| match n {
                Node::Item(i) if i.label == last => Some((i.on, i.checked)),
                _ => None,
            })
            .unwrap()
    }

    /// APP-11 §2.5: the RTF FileMaker copied for `TT` bold, 18 pt, colour
    /// `002939` in Arial.
    #[test]
    fn rtf_of_the_spec_example() {
        let mut c = CharStyle::new(mask::SIZE | mask::COLOR, 0, 0, 18, [0, 0x29, 0x39, 0xFF]);
        c.set_attr(attr::BOLD, true);
        let run = |s: &str| RtfRun {
            family: "Arial".into(),
            size: 18,
            rgb: [0, 0x29, 0x39],
            style: c,
            text: s.into(),
        };
        assert_eq!(
            rtf(&[run("T"), run("T")]),
            "{\\rtf1\\ansi\\ansicpg1252\\deff0\n{\\fonttbl{\\f0\\fnil\\fcharset0 Arial;}}\n{\\colortbl ;\\red0\\green41\\blue57;}\n\\viewkind4\\uc1\\pard\n\\cf1\\b\\f0\\fs36 TT}"
        );
    }

    /// A text field of the Shop file holding `text`, entered: (app, focus).
    fn entered(ctx: &egui::Context, text: &str) -> (App, Focus) {
        ctx.set_embed_viewports(false);
        let mut app = crate::ui_tests::shop_app();
        let t = app.table().unwrap();
        let d = app.doc.as_mut().unwrap();
        let name = d.db.table(t).unwrap().fields.iter().find(|f| {
            f.data_type == fmp12::schema::DataType::Text
                && f.kind == fmp12::schema::FieldKind::Normal
                && !f.def.global()
        });
        let name = name.unwrap().id;
        let rec = d.db.new_record(t).unwrap();
        d.db.set_values(t, rec, &[(name, text.into())]);
        let f = Focus {
            id: egui::Id::NULL.with(("app11_entered", text)),
            record: Some((t, rec, name)),
            find: None,
        };
        app.menu_state.field = Some(f);
        (app, f)
    }

    fn select(ctx: &egui::Context, f: Focus, a: usize, b: usize) {
        use egui::text::{CCursor, CCursorRange};
        let mut st = egui::TextEdit::load_state(ctx, f.id).unwrap_or_default();
        st.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        st.store(ctx, f.id);
    }

    /// APP-11 v1.1 §2.6: each Style command on all of `Abc def`, after
    /// Plain Text: checked afterwards, and its RTF code (none for
    /// lowercase and highlight); the text itself unchanged. Justify is
    /// checked and leaves no paragraph code.
    #[test]
    fn style_commands_checked_and_rtf() {
        crate::i18n::set_french(Some(false));
        let ctx = egui::Context::default();
        let (mut app, f) = entered(&ctx, "Abc def");
        let cases = [
            ("Word Underline", attr::WORD_UNDERLINE, Some(r"\ulw")),
            ("Double Underline", attr::DOUBLE_UNDERLINE, Some(r"\uldb")),
            ("Condense", attr::CONDENSE, Some(r"\expnd-4")),
            ("Extend", attr::EXTEND, Some(r"\expnd4")),
            ("Small Caps", attr::SMALL_CAPS, Some(r"\scaps")),
            ("UPPERCASE", attr::UPPER, Some(r"\caps")),
            ("lowercase", attr::LOWER, None),
            ("Title Case", attr::TITLE, Some(r"\caps0")),
            ("Superscript", attr::SUPER, Some(r"\super")),
            ("Subscript", attr::SUB, Some(r"\sub")),
            ("Highlight", attr::HIGHLIGHT, None),
        ];
        let plain_rtf = {
            select(&ctx, f, 0, 7);
            app.selection_rtf(&ctx, f).unwrap()
        };
        for (label, a, code) in cases {
            select(&ctx, f, 0, 7);
            app.format_text(&ctx, f, &Fmt::Plain);
            app.format_text(&ctx, f, &Fmt::Face(a));
            app.menu_state.field = Some(f);
            let bar = app.menu_bar_model(&ctx);
            assert_eq!(
                item(&bar, &["Format", "Style", label]),
                (true, true),
                "{label}"
            );
            let (t, rec, key) = f.record.unwrap();
            let db = &app.doc.as_ref().unwrap().db;
            assert_eq!(db.value(t, rec, key).to_text(), "Abc def", "{label}");
            select(&ctx, f, 0, 7);
            let r = app.selection_rtf(&ctx, f).unwrap();
            match code {
                Some(c) => assert!(r.contains(c), "{label}: {r}"),
                None => assert_eq!(r, plain_rtf, "{label}"),
            }
        }
        // Underline and Word Underline exclude each other.
        app.format_text(&ctx, f, &Fmt::Face(attr::UNDERLINE));
        app.format_text(&ctx, f, &Fmt::Face(attr::WORD_UNDERLINE));
        app.menu_state.field = Some(f);
        let bar = app.menu_bar_model(&ctx);
        assert_eq!(item(&bar, &["Format", "Style", "Underline"]), (true, false));
        // Justify: checked, no paragraph code in the RTF.
        app.format_text(&ctx, f, &Fmt::Plain);
        app.format_text(&ctx, f, &Fmt::Align(align::JUSTIFY));
        app.menu_state.field = Some(f);
        let bar = app.menu_bar_model(&ctx);
        assert_eq!(
            item(&bar, &["Format", "Alignment", "Full Justify"]),
            (true, true)
        );
        select(&ctx, f, 0, 7);
        assert_eq!(app.selection_rtf(&ctx, f).unwrap(), plain_rtf);
        crate::i18n::set_french(None);
    }

    /// APP-11 v1.2 §2.3: each Style command and Justify on all of
    /// `Abc def`, then the file saved and reopened: still checked.
    #[test]
    fn styles_survive_save_and_reopen() {
        crate::i18n::set_french(Some(false));
        let ctx = egui::Context::default();
        let (mut app, f) = entered(&ctx, "Abc def");
        let face = |l: &'static str, a| (vec!["Format", "Style", l], Fmt::Face(a));
        let cases = [
            face("Bold", attr::BOLD),
            face("Word Underline", attr::WORD_UNDERLINE),
            face("Double Underline", attr::DOUBLE_UNDERLINE),
            face("Condense", attr::CONDENSE),
            face("Extend", attr::EXTEND),
            face("Small Caps", attr::SMALL_CAPS),
            face("UPPERCASE", attr::UPPER),
            face("lowercase", attr::LOWER),
            face("Title Case", attr::TITLE),
            face("Superscript", attr::SUPER),
            face("Subscript", attr::SUB),
            face("Highlight", attr::HIGHLIGHT),
            (
                vec!["Format", "Alignment", "Full Justify"],
                Fmt::Align(align::JUSTIFY),
            ),
        ];
        for (path, cmd) in cases {
            select(&ctx, f, 0, 7);
            app.format_text(&ctx, f, &Fmt::Plain);
            app.format_text(&ctx, f, &cmd);
            let d = app.doc.as_ref().unwrap();
            let bytes = d.db.save(&d.file).unwrap();
            app.open("Shop".into(), bytes);
            let (t, rec, key) = f.record.unwrap();
            let db = &app.doc.as_ref().unwrap().db;
            assert_eq!(db.value(t, rec, key).to_text(), "Abc def", "{path:?}");
            assert!(db.styled_rep(t, rec, key, 1).is_some(), "{path:?}");
            select(&ctx, f, 0, 7);
            app.menu_state.field = Some(f);
            let bar = app.menu_bar_model(&ctx);
            assert_eq!(item(&bar, &path), (true, true), "{path:?}");
        }
        crate::i18n::set_french(None);
    }

    /// APP-11 v1.1 §2.6: the caret at the end of `Abc def `, no selection,
    /// Bold: checked, the value unchanged; the `X` typed next is bold
    /// (RTF `Abc def \b X`).
    #[test]
    fn bold_at_the_insertion_point_applies_to_typing() {
        crate::i18n::set_french(Some(false));
        let ctx = egui::Context::default();
        let (mut app, f) = entered(&ctx, "Abc def ");
        select(&ctx, f, 8, 8);
        app.format_text(&ctx, f, &Fmt::Face(attr::BOLD));
        let (t, rec, key) = f.record.unwrap();
        assert!(
            app.doc
                .as_ref()
                .unwrap()
                .db
                .styled_rep(t, rec, key, 1)
                .is_none()
        );
        app.menu_state.field = Some(f);
        select(&ctx, f, 8, 8);
        let bar = app.menu_bar_model(&ctx);
        assert_eq!(item(&bar, &["Format", "Style", "Bold"]), (true, true));
        // `X` typed at the caret.
        toolbar::set_focus(&ctx, f);
        ctx.memory_mut(|m| m.request_focus(f.id));
        let d = app.doc.as_mut().unwrap();
        d.db.set_values(t, rec, &[(key, "Abc def X".into())]);
        select(&ctx, f, 9, 9);
        app.typing_style(&ctx);
        let db = &app.doc.as_ref().unwrap().db;
        let st = db.styled_rep(t, rec, key, 1).unwrap();
        let bold: Vec<bool> = st
            .per_char(CharStyle::plain(12, [0; 4]))
            .iter()
            .map(|c| c.has_attr(attr::BOLD))
            .collect();
        assert_eq!(
            bold,
            [false, false, false, false, false, false, false, false, true]
        );
        select(&ctx, f, 0, 9);
        let r = app.selection_rtf(&ctx, f).unwrap();
        assert!(r.ends_with(r"Abc def \b X}"), "{r}");
        crate::i18n::set_french(None);
    }

    /// APP-11 T16 / T20 in the app: no field entered, the text items are
    /// greyed; `abcd` entered with `bc` selected, Bold makes `bc` bold,
    /// checked at the insertion point; the vertical alignments stay
    /// greyed; Plain Text makes the value plain again (T15).
    #[test]
    fn format_menu_on_the_field_entered() {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let mut app = crate::ui_tests::shop_app();
        crate::i18n::set_french(Some(false));
        let t = app.table().unwrap();
        let d = app.doc.as_mut().unwrap();
        let name = d.db.table(t).unwrap().fields.iter().find(|f| {
            f.data_type == fmp12::schema::DataType::Text
                && f.kind == fmp12::schema::FieldKind::Normal
                && !f.def.global()
        });
        let name = name.unwrap().id;
        let rec = d.db.new_record(t).unwrap();
        d.db.set_values(t, rec, &[(name, "abcd".into())]);
        let bar = app.menu_bar_model(&ctx);
        assert_eq!(item(&bar, &["Format", "Style", "Bold"]), (false, false));

        let f = Focus {
            id: egui::Id::NULL.with("app11_test_field"),
            record: Some((t, rec, name)),
            find: None,
        };
        let select = |a: usize, b: usize| {
            use egui::text::{CCursor, CCursorRange};
            let mut st = egui::TextEdit::load_state(&ctx, f.id).unwrap_or_default();
            st.cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
            st.store(&ctx, f.id);
        };
        select(1, 3);
        app.menu_state.field = Some(f);
        app.format_text(&ctx, f, &Fmt::Face(attr::BOLD));
        let db = &app.doc.as_ref().unwrap().db;
        let st = db.styled_rep(t, rec, name, 1).unwrap();
        let on: Vec<bool> = (0..4)
            .map(|i| st.per_char(CharStyle::plain(12, [0; 4]))[i].has(mask::BOLD))
            .collect();
        assert_eq!(on, [false, true, true, false]);
        assert_eq!(db.value(t, rec, name).to_text(), "abcd");

        select(2, 2);
        app.menu_state.field = Some(f);
        let bar = app.menu_bar_model(&ctx);
        assert_eq!(item(&bar, &["Format", "Style", "Bold"]), (true, true));
        assert_eq!(
            item(&bar, &["Format", "Style", "Plain Text"]),
            (true, false)
        );
        assert_eq!(item(&bar, &["Format", "Alignment", "Top"]), (false, false));
        assert_eq!(
            item(&bar, &["Format", "Alignment", "Align Left"]),
            (true, true)
        );

        // Centre: the paragraph of the insertion point.
        app.format_text(&ctx, f, &Fmt::Align(align::CENTER));
        app.menu_state.field = Some(f);
        let bar = app.menu_bar_model(&ctx);
        assert_eq!(item(&bar, &["Format", "Alignment", "Center"]), (true, true));

        select(0, 4);
        app.format_text(&ctx, f, &Fmt::Plain);
        app.format_text(&ctx, f, &Fmt::Align(align::LEFT));
        let db = &app.doc.as_ref().unwrap().db;
        let st = db.styled_rep(t, rec, name, 1);
        // Left set on purpose stays a paragraph style, not plain.
        assert!(
            st.as_ref()
                .is_some_and(|s| s.chars.is_empty() && !s.paras.is_empty())
        );
        crate::i18n::set_french(None);
    }
}
