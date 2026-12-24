//! CAL-11 styled text (`TextColor`, `TextStyleAdd`…) kept in a field as
//! APP-11 style runs, and a styled field read back as styled text: a
//! stored calculation that copies a styled text keeps its runs (APP-11
//! §2.4).
//!
//! Every style constant has a stored attribute (APP-11 v1.2 §2.3): its
//! face bits equal the constant's bits (Bold 256 = `01 00`, Strikethrough
//! 1 = `00 01`…). `Plain` is a reset, no attribute.

use cal01::{Format, Run};
use calc::Value;
use fmstore::styled::{CharStyle, Styled, attr, mask};

use crate::Database;

/// Size and colour of a stored calculation's runs where none is set
/// (APP-11 §2.3: 12 and `000000`).
const BASE_SIZE: u16 = 12;
const BLACK: [u8; 4] = [0, 0, 0, 0xFF];

impl Database {
    /// The file's font table (APP-11 §2.3 `19/05`): fmstore font id and
    /// family name.
    fn font_table(&self) -> impl Iterator<Item = (u16, &str)> {
        self.themes
            .first()
            .into_iter()
            .flat_map(|t| t.fonts.iter())
            .filter_map(|(k, n)| Some((u16::try_from(k.checked_sub(128)?).ok()?, n.as_str())))
    }

    /// The stored runs of `v` when it is styled text. A font missing from
    /// the file's font table is not set (🔸 the spec does not say how a
    /// calculation adds a font entry).
    pub fn styles_of(&self, v: &Value) -> Option<Styled> {
        let Value::Styled { text, runs } = v.plain_ref() else {
            return None;
        };
        let mut s = Styled::plain(text);
        let mut at = 0u32;
        for r in runs {
            let f = &r.format;
            let mut c = CharStyle::plain(BASE_SIZE, BLACK);
            if let Some(name) = &f.font
                && let Some((id, _)) = self
                    .font_table()
                    .filter(|(_, n)| n.eq_ignore_ascii_case(name))
                    .min()
            {
                c.set_font(id);
                c.set_mask(c.mask() | mask::FONT);
            }
            if let Some(z) = f.size.and_then(|z| u16::try_from(z).ok()) {
                c.set_size(z);
                c.set_mask(c.mask() | mask::SIZE);
            }
            if let Some(rgb) = f.color {
                let [_, r, g, b] = rgb.to_be_bytes();
                c.set_rgba([r, g, b, 0xFF]);
                c.set_mask(c.mask() | mask::COLOR);
            }
            // In [`attr::ALL`] order: of a pair, the later wins
            // (Titlecase = Uppercase + Lowercase is title case).
            for a in attr::ALL {
                if f.styles & a.face == a.face {
                    c.set_attr(a, true);
                }
            }
            s.chars.push((at, c));
            at += r.text.chars().count() as u32;
        }
        // Neighbours with one style merged, none when nothing is set.
        let per = s.per_char(CharStyle::plain(BASE_SIZE, BLACK));
        s.set_chars(&per);
        (!s.is_plain()).then_some(s)
    }

    /// Stored runs `s` as styled text for a calculation.
    pub fn styled_value(&self, s: &Styled) -> Value {
        let n = s.text.chars().count();
        let runs: Vec<Run> = s
            .chars
            .iter()
            .enumerate()
            .map(|(k, (start, c))| {
                let end = s.chars.get(k + 1).map_or(n, |r| r.0 as usize).min(n);
                let text = s.text.chars().take(end).skip(*start as usize).collect();
                let mut f = Format {
                    font: c
                        .has(mask::FONT)
                        .then(|| self.font_table().find(|(id, _)| *id == c.font()))
                        .flatten()
                        .map(|(_, n)| n.to_string()),
                    size: c.has(mask::SIZE).then(|| i64::from(c.size())),
                    color: c.has(mask::COLOR).then(|| {
                        let [r, g, b, _] = c.rgba();
                        u32::from_be_bytes([0, r, g, b])
                    }),
                    ..Format::default()
                };
                for a in attr::ALL {
                    if c.has_attr(a) {
                        f.styles |= a.face;
                    }
                }
                Run { text, format: f }
            })
            .collect();
        // Text before the first run (none: runs start at 0) and empty runs.
        let head: String = s
            .text
            .chars()
            .take(s.chars.first().map_or(n, |r| r.0 as usize))
            .collect();
        let mut all = vec![Run {
            text: head,
            format: Format::default(),
        }];
        all.extend(runs);
        all.retain(|r| !r.text.is_empty());
        if all.iter().all(|r| r.format == Format::default()) {
            return Value::text(&s.text);
        }
        Value::Styled {
            text: s.text.clone(),
            runs: all,
        }
    }

    /// Keeps the runs of `v` with value `key` of `record` once its text is
    /// stored: styled text sets them, any other value clears them. Nothing
    /// changes when the value was not stored (privileges refused it).
    pub fn store_styles(&mut self, table: u32, record: usize, key: u32, v: &Value) {
        if self.foreign(table).is_some() {
            return self.foreign_styles(table, record, key, v);
        }
        let s = self.styles_of(v);
        let Some(t) = self.tables.iter_mut().find(|t| t.id == table) else {
            return;
        };
        if s.as_ref()
            .is_none_or(|s| t.raw(record, key) == Some(&s.text))
        {
            t.set_styled(record, key, s);
        }
        // CAL-11 v1.2 §2.8: every style and font name survives storage;
        // kept with the runs stored, so a later edit of the value (its
        // text or its runs) drops it.
        let styled = matches!(v.plain_ref(), Value::Styled { .. })
            && !t.is_global(key)
            && t.raw(record, key).map(String::as_str) == Some(v.to_text().as_str());
        let runs = t.styled(record, key);
        if let Some(r) = t.records.get_mut(record) {
            if styled {
                r.calc_styles.insert(key, (v.plain_ref().clone(), runs));
            } else {
                r.calc_styles.remove(&key);
            }
        }
    }

    /// The styled result a calculation stored in value `key` of `record`,
    /// while the value and its runs are as stored ([`Database::store_styles`]).
    pub fn calc_styled(&self, table: u32, record: usize, key: u32) -> Option<Value> {
        let t = self.table(table)?;
        let (v, runs) = t.records.get(record)?.calc_styles.get(&key)?;
        (t.raw(record, key).map(String::as_str) == Some(v.to_text().as_str())
            && t.styled(record, key) == *runs)
            .then(|| v.clone())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn eval(src: &str) -> Value {
        let mut ctx = calc::MemoryContext::default();
        calc::evaluate(src, &mut ctx).unwrap()
    }

    fn css(v: &Value) -> String {
        let mut ctx = calc::MemoryContext::default();
        ctx.vars.insert(("$v".into(), 1), v.clone());
        calc::eval_text("GetAsCSS ( $v )", &mut ctx)
    }

    #[test]
    fn styled_text_round_trips_through_stored_runs() {
        let db = crate::tests::sample();
        // CAL-11 H03 and §2.1: colour and weight on one run, then a plain run.
        let v = eval("TextStyleAdd ( TextColor ( \"ab\" ; 255 ) ; Bold ) & \"c\"");
        let s = db.styles_of(&v).unwrap();
        assert_eq!(s.text, "abc");
        assert_eq!(s.chars.len(), 2);
        let c = s.chars[0].1;
        assert_eq!(c.mask(), mask::COLOR | mask::BOLD);
        assert_eq!(c.rgba(), [0, 0, 0xFF, 0xFF]);
        assert_eq!(c.face(), fmstore::styled::face::BOLD);
        assert_eq!(s.chars[1], (2, CharStyle::plain(BASE_SIZE, BLACK)));
        let back = db.styled_value(&s);
        assert_eq!(
            css(&back),
            "<span style=\"color: #0000FF;font-weight: bold;\" >ab</span><span style=\"\" >c</span>"
        );
        // §2.6: size, italic and upper case kept.
        let v = eval("TextStyleAdd ( TextSize ( \"ab\" ; 14 ) ; Italic + Uppercase )");
        assert_eq!(
            css(&db.styled_value(&db.styles_of(&v).unwrap())),
            "<span style=\"font-size: 14px;font-style:italic;text-transform: uppercase;\" >ab</span>"
        );
        // APP-11 v1.2: every constant through the stored runs alone.
        for k in [
            "Strikethrough",
            "SmallCaps",
            "Superscript",
            "Subscript",
            "Uppercase",
            "Lowercase",
            "Titlecase",
            "WordUnderline",
            "DoubleUnderline",
            "Bold",
            "Italic",
            "Underline",
            "HighlightYellow",
            "Condense",
            "Extend",
        ] {
            let v = eval(&format!("TextStyleAdd ( \"ab\" ; {k} )"));
            let s = db.styles_of(&v).expect(k);
            assert_eq!(css(&db.styled_value(&s)), css(&v), "{k}");
        }
        // Plain text and TextFormatRemove store no runs.
        assert!(db.styles_of(&eval("\"ab\"")).is_none());
        let v = eval("TextFormatRemove ( TextStyleAdd ( TextColor ( \"ab\" ; 255 ) ; Bold ) )");
        assert!(db.styles_of(&v).is_none());
    }

    #[test]
    fn a_styled_field_keeps_its_runs_in_calculations() {
        use crate::tests::{NOTE, T};
        let mut db = crate::tests::sample();
        let v = eval("TextColor ( \"x\" ; RGB ( 255 ; 0 ; 0 ) ) & \"y\"");
        let key = crate::rep_key(NOTE, 1);
        db.set_values(T, 2, &[(key, "xy".into())]);
        db.store_styles(T, 2, key, &v);
        assert!(db.styled_rep(T, 2, NOTE, 1).is_some());
        let css = db
            .eval_source("GetAsCSS ( Note & \"z\" )", T, T, Some(2))
            .to_text();
        assert_eq!(
            css,
            "<span style=\"color: #FF0000;\" >x</span><span style=\"\" >yz</span>"
        );
        // A plain value clears them.
        db.store_styles(T, 2, key, &Value::text("xy"));
        assert!(db.styled_rep(T, 2, NOTE, 1).is_none());
    }

    /// CAL-11 v1.2 §2.8: every style, and a font the file does not know,
    /// read back as stored (GetAsCSS of the field).
    #[test]
    fn every_style_and_an_unknown_font_survive_storage() {
        use crate::tests::{NOTE, T};
        let mut db = crate::tests::sample();
        let key = crate::rep_key(NOTE, 1);
        let cases = [
            (
                "TextStyleAdd ( \"Abc d\" ; SmallCaps )",
                "font-variant:small-caps;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; Subscript )",
                "font-size: 6px;vertical-align: text-bottom;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; Lowercase )",
                "text-transform: lowercase;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; Titlecase )",
                "text-transform: capitalize;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; WordUnderline )",
                "text-decoration:underline ;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; DoubleUnderline )",
                "text-decoration:underline ;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; Condense )",
                "letter-spacing: -2px;",
            ),
            (
                "TextStyleAdd ( \"Abc d\" ; Extend )",
                "letter-spacing: 2px;",
            ),
            (
                "TextFont ( \"Abc d\" ; \"NoSuchFontQ\" )",
                "font-family: 'NoSuchFontQ';",
            ),
        ];
        for (src, style) in cases {
            let v = eval(src);
            db.set_values(T, 2, &[(key, "Abc d".into())]);
            db.store_styles(T, 2, key, &v);
            let css = db.eval_source("GetAsCSS ( Note )", T, T, Some(2)).to_text();
            assert_eq!(
                css,
                format!("<span style=\"{style}\" >Abc d</span>"),
                "{src}"
            );
        }
        // Changed since: the stored runs only.
        db.set_values(T, 2, &[(key, "other".into())]);
        assert!(db.calc_styled(T, 2, key).is_none());
    }
}
