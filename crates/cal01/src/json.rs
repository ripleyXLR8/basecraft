//! CAL-18: the JSON documents of the JSON functions. A strict reader whose
//! errors are FileMaker's (`* Line L, Column C¶  message`, §2.6), a
//! compact writer with sorted keys (§2.1), the multi-line form of
//! `JSONFormatElements` (§2.5) and the paths (§2.3).
//!
//! Objects are `BTreeMap`s, written in UTF-16 code-unit order (§2.7, see
//! [`entries`]). Columns count bytes from the start of their line.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    /// An integer written without `.` or exponent, within the 64-bit range.
    Int(i128),
    Real(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

/// Writing a key under a value that is not an object (§2.6).
pub(crate) const NOT_OBJECT: &str =
    "? in Json::Value::resolveReference(key, end): requires objectValue";
/// An index (or `[+]`) under a value that is not an array (§2.7).
pub(crate) const NOT_ARRAY: &str = "? in Json::Value::operator[](ArrayIndex): requires arrayValue";
/// `JSONGetElementType` of a missing element (§2.6).
pub(crate) const BAD_PATH: &str = "? Incorrect key, index, or path";

// ---------------------------------------------------------------- reading

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Eos,
    ObjBegin,
    ObjEnd,
    ArrBegin,
    ArrEnd,
    Str,
    Num,
    True,
    False,
    Null,
    Comma,
    Colon,
    Error,
}

#[derive(Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

struct Reader<'a> {
    s: &'a [u8],
    pos: usize,
    /// (location, message, detail location)
    errors: Vec<(usize, String, Option<usize>)>,
    /// Arrays and objects open.
    depth: usize,
}

/// The deepest nesting read or made, so that no text exhausts the stack.
/// 🔸 BaseCraft's own: FileMaker's limit and message are not in CAL-18.
const MAX_DEPTH: usize = 1000;
const TOO_DEEP: &str = "? JSON nested too deeply";

/// The most `null`s one path index adds to an array. 🔸 BaseCraft's own too.
const MAX_PADDING: usize = 1_000_000;
const INDEX_TOO_LARGE: &str = "? JSON array index too large";

impl Reader<'_> {
    fn next(&mut self) -> u8 {
        match self.s.get(self.pos) {
            Some(&c) => {
                self.pos += 1;
                c
            }
            None => 0,
        }
    }

    fn token(&mut self) -> Token {
        while matches!(self.s.get(self.pos), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
        let start = self.pos;
        let word = |r: &mut Self, w: &[u8], k: Kind| {
            if r.s[r.pos..].starts_with(w) {
                r.pos += w.len();
                k
            } else {
                Kind::Error
            }
        };
        let kind = match self.next() {
            0 if self.pos == self.s.len() && start == self.pos => Kind::Eos,
            b'{' => Kind::ObjBegin,
            b'}' => Kind::ObjEnd,
            b'[' => Kind::ArrBegin,
            b']' => Kind::ArrEnd,
            b',' => Kind::Comma,
            b':' => Kind::Colon,
            b'"' => {
                let mut c = 0;
                while self.pos < self.s.len() {
                    c = self.next();
                    if c == b'\\' {
                        self.next();
                    } else if c == b'"' {
                        break;
                    }
                }
                if c == b'"' { Kind::Str } else { Kind::Error }
            }
            b'-' | b'0'..=b'9' => {
                self.number_chars();
                Kind::Num
            }
            b't' => word(self, b"rue", Kind::True),
            b'f' => word(self, b"alse", Kind::False),
            b'n' => word(self, b"ull", Kind::Null),
            _ => Kind::Error,
        };
        Token {
            kind,
            start,
            end: self.pos,
        }
    }

    /// The rest of a number: digits, a fraction, an exponent.
    fn number_chars(&mut self) {
        let digits = |r: &mut Self| {
            while r.s.get(r.pos).is_some_and(u8::is_ascii_digit) {
                r.pos += 1;
            }
        };
        digits(self);
        if self.s.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            digits(self);
        }
        if matches!(self.s.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.s.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            digits(self);
        }
    }

    fn error(&mut self, msg: &str, t: Token, detail: Option<usize>) {
        self.errors.push((t.start, msg.into(), detail));
    }

    /// Skips tokens up to `until` (or the end), as after an error.
    fn recover(&mut self, until: Kind) {
        loop {
            let t = self.token();
            if t.kind == until || t.kind == Kind::Eos {
                break;
            }
        }
    }

    fn value(&mut self) -> Option<Json> {
        let t = self.token();
        match t.kind {
            Kind::ObjBegin | Kind::ArrBegin if self.depth == MAX_DEPTH => {
                self.error("JSON nested too deeply", t, None);
                None
            }
            Kind::ObjBegin | Kind::ArrBegin => {
                self.depth += 1;
                let v = if t.kind == Kind::ObjBegin {
                    self.object()
                } else {
                    self.array()
                };
                self.depth -= 1;
                v
            }
            Kind::Num => self.number(t),
            Kind::Str => self.string(t).map(Json::Str),
            Kind::True => Some(Json::Bool(true)),
            Kind::False => Some(Json::Bool(false)),
            Kind::Null => Some(Json::Null),
            _ => {
                self.error("Syntax error: value, object or array expected.", t, None);
                None
            }
        }
    }

    fn object(&mut self) -> Option<Json> {
        let mut m = BTreeMap::new();
        let mut first = true;
        loop {
            let name = self.token();
            if name.kind == Kind::ObjEnd && first {
                return Some(Json::Obj(m));
            }
            first = false;
            if name.kind != Kind::Str {
                self.error("Missing '}' or object member name", name, None);
                self.recover(Kind::ObjEnd);
                return None;
            }
            let Some(key) = self.string(name) else {
                self.recover(Kind::ObjEnd);
                return None;
            };
            // v1.2 §2.6: a duplicate key rejects the document.
            if m.contains_key(&key) {
                self.error(&format!("Duplicate key: '{key}'"), name, None);
                self.recover(Kind::ObjEnd);
                return None;
            }
            let colon = self.token();
            if colon.kind != Kind::Colon {
                self.error("Missing ':' after object member name", colon, None);
                self.recover(Kind::ObjEnd);
                return None;
            }
            let Some(v) = self.value() else {
                self.recover(Kind::ObjEnd);
                return None;
            };
            m.insert(key, v);
            let comma = self.token();
            match comma.kind {
                Kind::ObjEnd => return Some(Json::Obj(m)),
                Kind::Comma => {}
                _ => {
                    self.error("Missing ',' or '}' in object declaration", comma, None);
                    self.recover(Kind::ObjEnd);
                    return None;
                }
            }
        }
    }

    fn array(&mut self) -> Option<Json> {
        let mut a = Vec::new();
        let save = self.pos;
        if self.token().kind == Kind::ArrEnd {
            return Some(Json::Arr(a));
        }
        self.pos = save;
        loop {
            let Some(v) = self.value() else {
                self.recover(Kind::ArrEnd);
                return None;
            };
            a.push(v);
            let t = self.token();
            match t.kind {
                Kind::ArrEnd => return Some(Json::Arr(a)),
                Kind::Comma => {}
                _ => {
                    self.error("Missing ',' or ']' in array declaration", t, None);
                    self.recover(Kind::ArrEnd);
                    return None;
                }
            }
        }
    }

    /// An integer within the 64-bit range (signed when negative, unsigned
    /// otherwise) stays one; anything else is a double.
    fn number(&mut self, t: Token) -> Option<Json> {
        let text = std::str::from_utf8(&self.s[t.start..t.end]).unwrap_or("");
        let body = text.strip_prefix('-').unwrap_or(text);
        if body.bytes().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = text.parse::<i128>()
                && n >= i128::from(i64::MIN)
                && n <= i128::from(u64::MAX)
            {
                return Some(Json::Int(n));
            }
            if body.is_empty() {
                return Some(Json::Int(0));
            }
        }
        match text
            .trim_end_matches(['.', 'e', 'E', '+', '-'])
            .parse::<f64>()
        {
            Ok(x) if text.ends_with(|c: char| c.is_ascii_digit() || c == '.') => {
                Some(Json::Real(x))
            }
            _ => {
                self.error(&format!("'{text}' is not a number."), t, None);
                None
            }
        }
    }

    fn string(&mut self, t: Token) -> Option<String> {
        let (mut i, end) = (t.start + 1, t.end - 1);
        let mut out = Vec::new();
        while i < end {
            let c = self.s[i];
            i += 1;
            if c != b'\\' {
                out.push(c);
                continue;
            }
            if i == end {
                self.error("Empty escape sequence in string", t, Some(i));
                return None;
            }
            let e = self.s[i];
            i += 1;
            let simple = match e {
                b'"' => b'"',
                b'/' => b'/',
                b'\\' => b'\\',
                b'b' => 8,
                b'f' => 12,
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'u' => {
                    let mut cp = self.hex4(t, &mut i, end)?;
                    if (0xD800..0xDC00).contains(&cp) {
                        if end - i < 6 {
                            let m = "additional six characters expected to parse unicode surrogate pair.";
                            self.error(m, t, Some(i));
                            return None;
                        }
                        if self.s[i] == b'\\' && self.s[i + 1] == b'u' {
                            i += 2;
                            let lo = self.hex4(t, &mut i, end)?;
                            cp = 0x10000 + ((cp & 0x3FF) << 10) + (lo & 0x3FF);
                        } else {
                            let m = "expecting another \\u token to begin the second half of a unicode surrogate pair";
                            self.error(m, t, Some(i));
                            return None;
                        }
                    }
                    let ch = char::from_u32(cp).unwrap_or('\u{FFFD}');
                    out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                    continue;
                }
                _ => {
                    self.error("Bad escape sequence in string", t, Some(i));
                    return None;
                }
            };
            out.push(simple);
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    fn hex4(&mut self, t: Token, i: &mut usize, end: usize) -> Option<u32> {
        if end - *i < 4 {
            let m = "Bad unicode escape sequence in string: four digits expected.";
            self.error(m, t, Some(*i));
            return None;
        }
        let mut v = 0;
        for _ in 0..4 {
            let Some(d) = char::from(self.s[*i]).to_digit(16) else {
                let m = "Bad unicode escape sequence in string: hexadecimal digit expected.";
                self.error(m, t, Some(*i));
                return None;
            };
            v = v * 16 + d;
            *i += 1;
        }
        Some(v)
    }

    /// `Line L, Column C` of a location, both from 1.
    fn line_column(&self, at: usize) -> String {
        let (mut line, mut start, mut i) = (1, 0, 0);
        while i < at && i < self.s.len() {
            let c = self.s[i];
            i += 1;
            if c == b'\r' && self.s.get(i) == Some(&b'\n') {
                i += 1;
            }
            if c == b'\r' || c == b'\n' {
                start = i;
                line += 1;
            }
        }
        format!("Line {line}, Column {}", at - start + 1)
    }

    /// The error result: `? * Line L, Column C¶  message`, one block each.
    fn report(&self) -> String {
        let mut s = String::from("? ");
        for (at, msg, detail) in &self.errors {
            s += &format!("* {}\r  {msg}\r", self.line_column(*at));
            if let Some(d) = detail {
                s += &format!("See {} for detail.\r", self.line_column(*d));
            }
        }
        s.pop();
        s
    }
}

/// Reads a value; a document (`root`) must be an object or an array.
/// `Err` is the error result text.
fn read(src: &str, root: bool) -> Result<Json, String> {
    let mut r = Reader {
        s: src.as_bytes(),
        pos: 0,
        errors: Vec::new(),
        depth: 0,
    };
    let v = r.value();
    let t = r.token();
    if t.kind != Kind::Eos {
        r.error("Extra non-whitespace after JSON value.", t, None);
        return Err(r.report());
    }
    let container = match &v {
        Some(v) => matches!(v, Json::Arr(_) | Json::Obj(_)),
        None => src
            .trim_start_matches([' ', '\t', '\r', '\n'])
            .starts_with(['{', '[']),
    };
    if root && !container {
        let doc = Token {
            kind: Kind::Error,
            start: 0,
            end: 0,
        };
        let m = "A valid JSON document must be either an array or an object value.";
        r.error(m, doc, None);
    }
    match v {
        Some(v) if r.errors.is_empty() => Ok(v),
        _ => Err(r.report()),
    }
}

/// A JSON document: an object or an array.
pub(crate) fn parse_doc(src: &str) -> Result<Json, String> {
    read(src, true)
}

/// Any JSON value (`JSONRaw`).
pub(crate) fn parse_value(src: &str) -> Result<Json, String> {
    read(src, false)
}

// ---------------------------------------------------------------- numbers

/// A number as 15 significant digits: (negative, digits without trailing
/// zeros, decimal exponent of the first digit).
fn sig15(x: f64) -> (bool, String, i64) {
    let s = format!("{x:.14e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let digits: String = m.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    (x.is_sign_negative(), digits.into(), e.parse().unwrap_or(0))
}

/// Below this an integer is written in full (§2.7: 1e17 in full, `1e+18`).
const EXACT: f64 = 1e18;

/// A JSON number (§2.7): an integer below 1e18 in full, else C's `%.15g`
/// (`3.33333333333333`, `1e+20`, `0.1`) but plain down to 1e-7.
/// 🔸 The small threshold is only known to lie between 1e-7 (plain) and
/// 1e-20 (`1e-20`): the plain form is kept down to 1e-7.
pub(crate) fn g15(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < EXACT {
        return format!("{}", x as i64);
    }
    general(x, -7)
}

/// A double as JSONGetElement reads it (v1.2 §2.4) and JSONFormatElements
/// writes it: C's `%.15g` with `.0` added to a plain integral value
/// (`1000.0`, `0.01`, `1e+20`). The caller localises the point.
pub(crate) fn real15(x: f64) -> String {
    let s = general(x, -4);
    if s.contains(['.', 'e']) { s } else { s + ".0" }
}

/// 15 significant digits, plain for a first digit at exponents `low..15`,
/// else `d.ddde±XX`.
fn general(x: f64, low: i64) -> String {
    if x == 0.0 || !x.is_finite() {
        return "0".into();
    }
    let (neg, d, e) = sig15(x);
    let sign = if neg { "-" } else { "" };
    if !(low..15).contains(&e) {
        let frac = if d.len() > 1 {
            format!(".{}", &d[1..])
        } else {
            String::new()
        };
        let es = if e < 0 { '-' } else { '+' };
        return format!("{sign}{}{frac}e{es}{:02}", &d[..1], e.unsigned_abs());
    }
    format!("{sign}{}", plain(&d, e))
}

/// Digits with the first at exponent `e`, without exponent.
fn plain(d: &str, e: i64) -> String {
    if e < 0 {
        return format!("0.{}{d}", "0".repeat((-e - 1) as usize));
    }
    let int = e as usize + 1;
    if d.len() <= int {
        format!("{d}{}", "0".repeat(int - d.len()))
    } else {
        format!("{}.{}", &d[..int], &d[int..])
    }
}

/// A FileMaker number written with a `.` (`3.3333333333333333`,
/// `1.0E+20`) as a JSON number: an integer if it is one and fits.
pub(crate) fn number_from_text(t: &str) -> Json {
    if !t.contains(['.', 'E', 'e'])
        && let Ok(n) = t.parse::<i128>()
        && n >= i128::from(i64::MIN)
        && n <= i128::from(u64::MAX)
    {
        return Json::Int(n);
    }
    Json::Real(t.parse().unwrap_or(0.0))
}

// ---------------------------------------------------------------- writing

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // 🔸 upper-case hex digits (only `\u0001` observed).
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write(j: &Json, out: &mut String) {
    match j {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(n) if (n.unsigned_abs() as f64) < EXACT => out.push_str(&n.to_string()),
        Json::Int(n) => out.push_str(&g15(*n as f64)),
        // 🔸 An integral double is written without `.0` (`1.0` → `1`).
        Json::Real(x) => out.push_str(&g15(*x)),
        Json::Str(s) => quote(s, out),
        Json::Arr(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(v, out);
            }
            out.push(']');
        }
        Json::Obj(m) => {
            out.push('{');
            for (i, (k, v)) in entries(m).into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                quote(k, out);
                out.push(':');
                write(v, out);
            }
            out.push('}');
        }
    }
}

/// An object's entries in UTF-16 code-unit order (§2.7: `1`, `10`, `2`,
/// `B`, `Z`, `_`, `a`, `é`). It differs from the map's byte order only
/// between U+E000–U+FFFF and the characters beyond U+FFFF.
pub(crate) fn entries(m: &BTreeMap<String, Json>) -> Vec<(&String, &Json)> {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    v
}

/// A value's text for the v1.4 §2.8 searches: a string's characters, a
/// number as JSONGetElement reads it with `.`, else its compact form. So
/// `"1"` matches `1`, and `1.0` does not (J32).
pub(crate) fn text_key(j: &Json) -> String {
    match j {
        Json::Str(s) => s.clone(),
        Json::Real(x) => real15(*x),
        j => compact(j),
    }
}

/// An object or an array.
pub(crate) fn is_container(j: &Json) -> bool {
    matches!(j, Json::Obj(_) | Json::Arr(_))
}

/// What the value-search functions compare: the text form without regard
/// to case (CAL-18 v1.5 §2.9, J40). The five value searches fail on object
/// and array elements (v1.6–v1.7 §2.10, J45, J47; [`is_container`]).
pub(crate) fn same_key(j: &Json) -> String {
    text_key(j).to_lowercase()
}

/// Elements written back as an array, a real keeping its `.0` (J32: `1.0`).
pub(crate) fn element_array(items: &[&Json]) -> String {
    let items: Vec<String> = items
        .iter()
        .map(|j| match j {
            Json::Real(_) => text_key(j),
            j => compact(j),
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// Compact JSON: no space, keys sorted (§2.1).
pub(crate) fn compact(j: &Json) -> String {
    let mut s = String::new();
    write(j, &mut s);
    s
}

/// `JSONFormatElements` (§2.5): a tab per level, `¶` between lines, ` : `
/// after a key; a non-empty object or array value starts a new line, an
/// empty one stays `{}` / `[]` (🔸 `[]` unobserved).
struct Styled {
    out: String,
    level: usize,
    /// At the start of a line already (no break needed).
    indented: bool,
}

impl Styled {
    fn newline(&mut self) {
        self.out.push('\r');
        self.out.extend(std::iter::repeat_n('\t', self.level));
    }
    fn with_indent(&mut self, s: &str) {
        if !self.indented {
            self.newline();
        }
        self.out.push_str(s);
        self.indented = false;
    }
    fn value(&mut self, j: &Json) {
        match j {
            Json::Obj(m) if !m.is_empty() => {
                self.with_indent("{");
                self.level += 1;
                for (i, (k, v)) in entries(m).into_iter().enumerate() {
                    if i > 0 {
                        self.out.push(',');
                    }
                    let mut q = String::new();
                    quote(k, &mut q);
                    self.with_indent(&q);
                    self.out.push_str(" : ");
                    self.value(v);
                }
                self.level -= 1;
                self.with_indent("}");
            }
            // v1.3: scalars, `{}` and `[]` only, and short: `[ 1, {} ]`.
            Json::Arr(a) if !a.is_empty() && a.iter().all(flat) => {
                let items: Vec<String> = a.iter().map(styled_scalar).collect();
                let len: usize = items.iter().map(|s| s.chars().count()).sum();
                if 4 + 2 * (items.len() - 1) + len < 74 {
                    self.out.push_str("[ ");
                    self.out.push_str(&items.join(", "));
                    self.out.push_str(" ]");
                } else {
                    self.broken(a);
                }
            }
            Json::Arr(a) if !a.is_empty() => self.broken(a),
            // v1.2: `[1e2]` → `[ 100.0 ]`, with a point.
            Json::Real(x) => self.out.push_str(&real15(*x)),
            j => write(j, &mut self.out),
        }
    }
    /// An array with one element per line, one tab deeper.
    fn broken(&mut self, a: &[Json]) {
        self.with_indent("[");
        self.level += 1;
        for (i, v) in a.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            if !self.indented {
                self.newline();
            }
            self.indented = true;
            self.value(v);
            self.indented = false;
        }
        self.level -= 1;
        self.with_indent("]");
    }
}

/// A `flat` element as JSONFormatElements writes it.
fn styled_scalar(j: &Json) -> String {
    match j {
        Json::Real(x) => real15(*x),
        j => {
            let mut s = String::new();
            write(j, &mut s);
            s
        }
    }
}

/// An array element that may keep its array on one line (v1.3 §2.5,
/// condition 1): a scalar, `{}` or `[]`.
fn flat(j: &Json) -> bool {
    match j {
        Json::Arr(a) => a.is_empty(),
        Json::Obj(m) => m.is_empty(),
        _ => true,
    }
}

pub(crate) fn formatted(j: &Json) -> String {
    let mut s = Styled {
        out: String::new(),
        level: 0,
        indented: true,
    };
    s.value(j);
    s.out
}

// ---------------------------------------------------------------- paths

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Seg {
    Key(String),
    Index(usize),
    /// `[+]`: after the last element.
    Append,
    /// `[:]`: the last element.
    Last,
}

/// `a.b[2]`, `[+]`, `[:]`, `['a.b']` (§2.3). A negative index is an
/// error (v1.2: `? * Offset 1 in "[-1]"¶  JSON path syntax error.`).
/// 🔸 A bracket that holds anything else is read as a key.
pub(crate) fn path(p: &str) -> Result<Vec<Seg>, String> {
    let mut segs = Vec::new();
    let mut rest = p;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            rest = r;
            continue;
        }
        if let Some(r) = rest.strip_prefix('[') {
            if let Some(q) = r.chars().next().filter(|c| *c == '\'' || *c == '"')
                && let Some(end) = r[1..].find(q)
            {
                segs.push(Seg::Key(r[1..1 + end].into()));
                let after = &r[2 + end..];
                rest = after.strip_prefix(']').unwrap_or(after);
                continue;
            }
            let (inner, after) = r.split_once(']').unwrap_or((r, ""));
            let syntax = |k: usize| {
                let at = p.len() - r.len() + k;
                Err(format!(
                    "? * Offset {at} in \"{p}\"\r  JSON path syntax error."
                ))
            };
            if let Some(d) = inner.strip_prefix('-')
                && !d.is_empty()
                && d.bytes().all(|c| c.is_ascii_digit())
            {
                return syntax(0);
            }
            // v1.4 §2.8: digits followed by another character (`[5,2]`)
            // fail at that character (🔸 only `,` observed).
            let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && inner.as_bytes().get(digits) == Some(&b',') {
                return syntax(digits);
            }
            segs.push(match inner.trim() {
                "+" => Seg::Append,
                ":" => Seg::Last,
                t => t.parse().map_or_else(|_| Seg::Key(t.into()), Seg::Index),
            });
            rest = after;
            continue;
        }
        let end = rest.find(['.', '[']).unwrap_or(rest.len());
        segs.push(Seg::Key(rest[..end].into()));
        rest = &rest[end..];
    }
    Ok(segs)
}

/// The element at `path`, if any.
pub(crate) fn get<'a>(mut j: &'a Json, path: &[Seg]) -> Option<&'a Json> {
    for seg in path {
        j = match (seg, j) {
            (Seg::Key(k), Json::Obj(m)) => m.get(k)?,
            (Seg::Index(i), Json::Arr(a)) => a.get(*i)?,
            (Seg::Last, Json::Arr(a)) => a.last()?,
            _ => return None,
        };
    }
    Some(j)
}

/// Sets the element at `path`, creating missing objects and arrays (a
/// `null` becomes one); an array is padded with `null`.
pub(crate) fn set(doc: &mut Json, path: &[Seg], v: Json) -> Result<(), &'static str> {
    if path.len() > MAX_DEPTH {
        return Err(TOO_DEEP);
    }
    let mut j = doc;
    // The whole path's: each index of it may pad an array of its own.
    let mut room = MAX_PADDING;
    for seg in path {
        j = if let Seg::Key(k) = seg {
            if *j == Json::Null {
                *j = Json::Obj(BTreeMap::new());
            }
            match j {
                Json::Obj(m) => m.entry(k.clone()).or_insert(Json::Null),
                _ => return Err(NOT_OBJECT),
            }
        } else {
            if *j == Json::Null {
                *j = Json::Arr(Vec::new());
            }
            match j {
                Json::Arr(a) => {
                    let i = match seg {
                        Seg::Index(i) => *i,
                        Seg::Append => a.len(),
                        // `[:]` of an empty array sets nothing (§2.7).
                        _ if a.is_empty() => return Ok(()),
                        _ => a.len() - 1,
                    };
                    room = room
                        .checked_sub(i.saturating_sub(a.len()))
                        .ok_or(INDEX_TOO_LARGE)?;
                    if a.len() <= i {
                        a.resize(i + 1, Json::Null);
                    }
                    &mut a[i]
                }
                _ => return Err(NOT_ARRAY),
            }
        };
    }
    *j = v;
    Ok(())
}

/// Removes the element at `path`; a missing one changes nothing.
pub(crate) fn delete(doc: &mut Json, path: &[Seg]) {
    let Some((last, parent)) = path.split_last() else {
        return;
    };
    let mut j = doc;
    for seg in parent {
        j = match (seg, j) {
            (Seg::Key(k), Json::Obj(m)) => match m.get_mut(k) {
                Some(x) => x,
                None => return,
            },
            (Seg::Index(i), Json::Arr(a)) => match a.get_mut(*i) {
                Some(x) => x,
                None => return,
            },
            (Seg::Last, Json::Arr(a)) => match a.last_mut() {
                Some(x) => x,
                None => return,
            },
            _ => return,
        };
    }
    match (last, j) {
        (Seg::Key(k), Json::Obj(m)) => {
            m.remove(k);
        }
        (Seg::Index(i), Json::Arr(a)) if *i < a.len() => {
            a.remove(*i);
        }
        (Seg::Last, Json::Arr(a)) => {
            a.pop();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_errors() {
        assert_eq!(g15(10.0 / 3.0), "3.33333333333333");
        assert_eq!(g15(1e20), "1e+20");
        assert_eq!(g15(0.1), "0.1");
        assert_eq!(g15(1.5), "1.5");
        assert_eq!(g15(1e-7), "0.0000001");
        assert_eq!(g15(1e-20), "1e-20");
        assert_eq!(g15(1e17), "100000000000000000");
        assert_eq!(g15(1e18), "1e+18");
        // Code-unit order puts U+FF5E after U+1F600 (a surrogate pair).
        let mut m = BTreeMap::new();
        for k in ["a", "\u{FF5E}", "\u{1F600}", "B"] {
            m.insert(k.to_string(), Json::Null);
        }
        let keys: Vec<&str> = entries(&m).iter().map(|e| e.0.as_str()).collect();
        assert_eq!(keys, ["B", "a", "\u{1F600}", "\u{FF5E}"]);
        assert_eq!(
            parse_doc("{").unwrap_err(),
            "? * Line 1, Column 2\r  Missing '}' or object member name"
        );
        assert_eq!(
            compact(&parse_doc(r#"{"z":1,"a":[1, 2.50,"é\u0001"]}"#).unwrap()),
            "{\"a\":[1,2.5,\"é\\u0001\"],\"z\":1}"
        );
        assert_eq!(
            parse_doc("{\r\"a\" 1}").unwrap_err(),
            "? * Line 2, Column 5\r  Missing ':' after object member name"
        );
    }
}
