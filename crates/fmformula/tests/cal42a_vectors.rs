//! CAL-42a v1.0 vectors on synthetic buffers, a round-trip property test
//! and evaluation of decoded `06`.

use cal01::{BinOp, Cmp, Expr, MemoryContext, Target, UnOp, Value};
use fmformula::*;
use std::collections::BTreeMap;

type R = Result<(), Error>;

const CTX: u32 = 1_065_089; // D00001
const T2: u32 = 1_065_090;

fn names() -> NameTable {
    NameTable {
        context: CTX,
        occurrences: vec![(CTX, "T".into()), (T2, "T2".into())],
        fields: vec![
            (CTX, 7, "fN".into()),
            (CTX, 8, "fT".into()),
            (T2, 3, "fX".into()),
        ],
        ..Default::default()
    }
}

fn loc() -> &'static cal01::LocaleElements {
    fmlocale::fr_fr()
}

/// Hex with any spacing; `N1`… `N2024` (followed by `0020` when `src`),
/// `_` one space, `R` the reference to fN.
fn h(s: &str, src: bool) -> Vec<u8> {
    let mut hex = String::new();
    for w in s.split_whitespace() {
        if let Some(k) = w.strip_prefix('N') {
            let k: u32 = k.parse().unwrap_or(0);
            hex += &format!("1002 0001 0010 {k:08X} 00000000 00000000");
            if src {
                hex += "0020";
            }
        } else if w == "_" {
            hex += "0C13017A00";
        } else if w == "R" {
            hex += "16 0004 03D00001 0201 07 0001";
        } else {
            hex += w;
        }
    }
    let hex: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0))
        .collect()
}

fn roundtrip(bytes: &[u8], form: Form) -> Result<Vec<Tok>, Error> {
    let toks = decode(bytes, form)?;
    assert_eq!(encode(&toks, form)?, bytes, "{form:?} re-encode");
    Ok(toks)
}

fn exec_expr(exec: &[u8], source: &[u8]) -> Result<Expr, Error> {
    let src = decode(source, Form::Source)?;
    let node = parse_exec(exec, &arity_hints(&src))?;
    assert_eq!(node.encode()?, exec);
    to_expr(&node, &names(), &let_names(&src))
}

fn eval(e: &Expr) -> String {
    let mut ctx = MemoryContext {
        table: "T".into(),
        fields: vec![("T".into(), "fN".into(), Value::Text("5".into()))],
        gets: vec![("RecordID".into(), Value::Text("42".into()))],
        current_year: 2026,
        ..Default::default()
    };
    cal01::eval(e, loc(), &mut ctx).text(loc())
}

/// §3.1: formula, 05, 06, whether cal01 parses the formula.
const F: &[(&str, &str, &str, &str, bool)] = &[
    ("F01", "1/3", "N1 28 N3", "28 N1 N3", true),
    (
        "F02",
        "(1+2)*3",
        "04 N1 25 N2 05 27 N3",
        "27 25 N1 N2 N3",
        true,
    ),
    ("F03", "-3", "26 N3", "2C N3", true),
    ("F04", "1 and 2", "N1 _ 1F _ N2", "1F N1 N2", true),
    ("F05", "not 1", "1E _ N1", "1E N1", true),
    ("F06", "fN * 2", "R _ 27 _ N2", "27 R N2", true),
    ("F07", "\"abc\"", "13 03 3B3839 00", "13 03 3B3839 00", true),
    ("F08", "$$y", "1A 03 7E7E23", "1A 03 7E7E23", true),
    (
        "F09",
        "Let ( x = 1 ; x + 1 )",
        "DF _ 04 _ 0B01220000 _ 44 _ N1 _ 03 _ 0B01220000 _ 25 _ N1 _ 05",
        "DF 0001 N1 25 180000 N1",
        true,
    ),
    (
        "F10",
        "List ( 1 ; 2 ; 3 )",
        "87 _ 04 _ N1 _ 03 _ N2 _ 03 _ N3 _ 05",
        "87 0003 N3 N2 N1",
        true,
    ),
    (
        "F11",
        "Get ( RecordID )",
        "9B _ 04 _ 9C25 _ 05",
        "9B25",
        false,
    ),
    // 🔸 The bytes after `89 17` are elided in the spec: the reference
    // layout of `16` is assumed.
    (
        "F12",
        "fN[2]",
        "R 06 N2 07",
        "89 17 0004 03D00001 0201 07 0001 N2",
        false,
    ),
    (
        "F13",
        "1 /* c */ + 2",
        "N1 _ 0D 1303 7A397A 00 _ 25 _ N2",
        "25 N1 N2",
        true,
    ),
    ("F14", "1+\r2", "N1 25 0C 1301 57 00 N2", "25 N1 N2", true),
    // 🔸 05 elided in the spec (`70 _ 04 … 05`): completed as F10.
    (
        "F15",
        "Date ( 1 ; 15 ; 2024 )",
        "70 _ 04 _ N1 _ 03 _ N15 _ 03 _ N2024 _ 05",
        "70 N1 N15 N2024",
        true,
    ),
    (
        "F16",
        "1,5",
        "10 02 0001 0010 00000001 1DCD6500 00000000 0020",
        "10 02 0001 0010 00000001 1DCD6500 00000000",
        true,
    ),
];

#[test]
fn f_vectors() -> R {
    let n = names();
    for &(id, text, s, x, cal01) in F {
        let (s, x) = (h(s, true), h(x, false));
        let src = roundtrip(&s, Form::Source)?;
        roundtrip(&x, Form::Exec)?;
        assert_eq!(source_text(&src, loc(), &n)?, text, "{id} display");
        assert_eq!(
            encode(&lex_source(text, loc(), &n)?, Form::Source)?,
            s,
            "{id} 05"
        );
        if cal01 {
            let c = compile(text, loc(), &n)?;
            assert_eq!((&c.source, &c.exec), (&s, &x), "{id} compile");
            let parsed = source_expr(&src, loc(), &n)?;
            assert_eq!(exec_expr(&x, &s)?, parsed, "{id} 06 → Expr");
            assert_eq!(eval(&exec_expr(&x, &s)?), eval(&parsed), "{id} eval");
        }
    }
    Ok(())
}

#[test]
fn f_outside_cal01() -> R {
    let n = names();
    // F11: decoded from the bytes alone.
    let x = h("9B25", false);
    let e = exec_expr(&x, &h("9B _ 04 _ 9C25 _ 05", true))?;
    assert_eq!(e, Expr::Get("RecordID"));
    assert_eq!(encode(&exec_tokens(&e, &n)?, Form::Exec)?, x);
    assert_eq!(eval(&e), "42");
    // F12 / GetRepetition: not in cal01.
    let x = h("89 17 0004 03D00001 0201 07 0001 N2", false);
    let e = exec_expr(&x, &h("R 06 N2 07", true))?;
    let field = Expr::Field {
        table: None,
        name: "fN".into(),
    };
    let two = Expr::Lit(Value::number(cal02::Number::from_i64(2)));
    assert_eq!(e, Expr::Call("GetRepetition", vec![field, two]));
    assert_eq!(encode(&exec_tokens(&e, &n)?, Form::Exec)?, x);
    Ok(())
}

/// §2.3 number constants: bytes after `10`, display.
#[test]
fn numbers() -> R {
    let cases = [
        ("1", "02 0001 0010 00000001 00000000 00000000", "1", "0020"),
        (
            "1,5",
            "02 0001 0010 00000001 1DCD6500 00000000",
            "1,5",
            "0020",
        ),
        (
            "0,1",
            "02 0001 0010 00000000 05F5E100 00000000",
            ",1",
            "0020",
        ),
        (
            "1e20",
            "02 0003 0010 00000064 00000000 00000000 00000000 00000000",
            "1,0E+20",
            "0040",
        ),
        (
            "123456789012345678901234567890",
            "02 0004 0010 0000007B 1B3A0C14 149AA435 0DFB38D2 00000000 00000000",
            "123456789012345678901234567890",
            "0020",
        ),
    ];
    for (text, body, shown, suffix) in cases {
        let x = h(&format!("10 {body}"), false);
        let s = h(&format!("10 {body} {suffix}"), false);
        let c = compile(text, loc(), &names())?;
        assert_eq!((&c.source, &c.exec), (&s, &x), "{text}");
        let src = roundtrip(&s, Form::Source)?;
        roundtrip(&x, Form::Exec)?;
        assert_eq!(source_text(&src, loc(), &names())?, shown, "{text}");
    }
    Ok(())
}

/// §2.3 texts, constants, variables; §2.5 functions.
#[test]
fn tokens_and_functions() -> R {
    let n = names();
    let exec_of = |text: &str| compile(text, loc(), &n).map(|c| c.exec);
    let cases = [
        ("\"abc\"", "13 03 3B3839 00"),
        ("\"\"", "13 00 00"),
        ("\"é€\"", "13 02 B35C76 00"),
        ("$x", "1A 02 7E22"),
        ("$$y", "1A 03 7E7E23"),
        ("Pi", "97"),
        ("Abs ( fN )", "2D R"),
        ("Left ( fT ; 2 )", "57 1600 04 03D00001 0201 08 0001 N2"),
        ("If ( fN ; 1 ; 2 )", "4B R N1 N2"),
        ("Case ( fN ; 1 ; 2 )", "4C 0002 R N1 N1 N2"),
        (
            "Case ( fN ; 1 ; fT ; 2 ; 3 )",
            "4C 0003 R N1 1600 04 03D00001 0201 08 0001 N2 N1 N3",
        ),
        ("List ( 1 ; 2 ; 3 )", "87 0003 N3 N2 N1"),
        (
            "Let ( [ a = 1 ; b = 2 ] ; a + b )",
            "DF 0002 N1 N2 25 1800 00 1800 01",
        ),
        ("Time ( 1 ; 2 ; 3 )", "7D N1 N2 N3"),
        ("Timestamp ( fN ; fN )", "7E R R"),
    ];
    for (text, x) in cases {
        let x = h(x, false);
        assert_eq!(exec_of(text)?, x, "{text}");
        let c = compile(text, loc(), &n)?;
        let e = exec_expr(&x, &c.source)?;
        assert_eq!(
            e,
            source_expr(&decode(&c.source, Form::Source)?, loc(), &n)?,
            "{text}"
        );
    }
    // Tokens cal01 does not parse: by bytes.
    for (s, x) in [("24", "24"), ("22", "22"), ("9B _ 04 _ 9C65 _ 05", "9B65")] {
        roundtrip(&h(s, true), Form::Source)?;
        roundtrip(&h(x, false), Form::Exec)?;
    }
    assert_eq!(lex_source("True", loc(), &n)?, vec![Tok::Const(0x22)]);
    assert_eq!(lex_source("¶", loc(), &n)?, vec![Tok::Const(0x24)]);
    assert_eq!(eval(&exec_expr(&h("22", false), &[])?), "1");
    // SetPrecision ( 1/3 ; 30 ) → 3D 30 / 1 3 (digits first).
    let x = h("3D N30 28 N1 N3", false);
    let e = exec_expr(&x, &[])?;
    let Expr::Call("SetPrecision", args) = &e else {
        return Err(Error::Malformed("not SetPrecision"));
    };
    assert!(matches!(args[0], Expr::Binary(BinOp::Div, ..)));
    assert_eq!(encode(&exec_tokens(&e, &n)?, Form::Exec)?, x);
    // Comments and the context occurrence.
    let c = compile("1 // c\r+ 2", loc(), &n)?;
    assert_eq!(
        c.source,
        // V06 (v1.2): the line break is part of the comment.
        h("N1 _ 0E 1303 7A3957 00 25 _ N2", true)
    );
    Ok(())
}

/// An unknown code survives decode → encode, and becomes a node with the
/// operand count `05` shows.
#[test]
fn unknown_function() -> R {
    // `05`: C9 ( 1 ; 2 ), `06`: C9 1 2 (C9, CA: no CAL-42b code).
    let s = h("C9 04 N1 03 N2 05", true);
    let x = h("C9 N1 N2", false);
    let src = roundtrip(&s, Form::Source)?;
    roundtrip(&x, Form::Exec)?;
    let node = parse_exec(&x, &arity_hints(&src))?;
    assert_eq!(
        node.tok,
        Tok::Function {
            code: Code::Byte(0xC9),
            count: None
        }
    );
    assert_eq!(node.args.len(), 2);
    assert_eq!(node.encode()?, x);
    assert_eq!(
        to_expr(&node, &names(), &[]),
        Err(Error::UnknownFunction(Code::Byte(0xC9)))
    );
    assert_eq!(
        parse_exec(&x, &BTreeMap::new()),
        Err(Error::UnknownFunction(Code::Byte(0xC9)))
    );
    // A counted unknown code (followed by 00).
    let x = h("CA 0002 N1 N2", false);
    assert_eq!(
        roundtrip(&x, Form::Exec)?[0],
        Tok::Function {
            code: Code::Byte(0xCA),
            count: Some(2)
        }
    );
    assert_eq!(parse_exec(&x, &BTreeMap::new())?.args.len(), 2);
    Ok(())
}

/// §3.2.
#[test]
fn behaviour() -> R {
    let n = names();
    // B1: 06 altered to 1-5, 05 still 1-2.
    let s = h("N1 26 N2", true);
    let x = h("26 N1 N5", false);
    assert_eq!(source_text(&decode(&s, Form::Source)?, loc(), &n)?, "1-2");
    assert_eq!(eval(&exec_expr(&x, &s)?), "-4");
    // B2: 05 altered to 1&7, 06 still 1&2.
    let s = h("N1 50 N7", true);
    let x = h("50 N1 N2", false);
    assert_eq!(source_text(&decode(&s, Form::Source)?, loc(), &n)?, "1&7");
    assert_eq!(eval(&exec_expr(&x, &s)?), "12");
    // B3: renaming fN changes no byte, only the display.
    let s = compile("-fN", loc(), &n)?.source;
    let mut renamed = n.clone();
    renamed.fields[0].2 = "fNum".into();
    assert_eq!(
        source_text(&decode(&s, Form::Source)?, loc(), &renamed)?,
        "-fNum"
    );
    Ok(())
}

#[test]
fn node() -> R {
    use fmstore::header::Header;
    use fmstore::tree::build_items;
    use fmstore::update::Layout;
    let mut file = build_items(Header::new(0x1000), &[], Layout::default())
        .map_err(|e| Error::Store(e.to_string()))?;
    let c = compile("fN * 2", loc(), &names())?;
    let f = Formula {
        context: CTX,
        source: c.source,
        exec: c.exec,
    };
    assert_eq!(
        formula_path(129, 7),
        Some(vec![vec![0x80, 0x01], vec![3], vec![5], vec![7], vec![5]])
    );
    write_formula(&mut file, 129, 7, &f)?;
    assert_eq!(read_formula(&file, 129, 7)?, Some(f.clone()));
    assert_eq!(
        fmstore::tree::lookup(&file, &formula_path(129, 7).unwrap_or_default(), &[4])
            .ok()
            .flatten(),
        Some(h("03 D00001", false))
    );
    assert_eq!(read_formula(&file, 129, 8)?, None);
    // Rewriting with new forms.
    let c = compile("1-2", loc(), &names())?;
    let g = Formula {
        context: CTX,
        source: c.source,
        exec: c.exec,
    };
    write_formula(&mut file, 129, 7, &g)?;
    assert_eq!(read_formula(&file, 129, 7)?, Some(g));
    Ok(())
}

/// xorshift64.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn number(r: &mut Rng) -> Expr {
    let t = match r.below(4) {
        0 => r.below(3000).to_string(),
        1 => format!("{}.{}", r.below(100), r.below(9) + 1),
        2 => format!("{}.0{}{}", r.below(10), r.below(10), r.below(9) + 1),
        // More than 18 decimals: scale above 16 (CAL-42b §2.5).
        _ => format!("0.{}{}", "1234567890".repeat(2), r.below(9) + 1),
    };
    let n = cal02::text_to_number(&t, &cal02::Locale::EN_US)
        .ok()
        .flatten();
    Expr::Lit(Value::Number(n))
}

fn leaf(r: &mut Rng, scope: &[String]) -> Expr {
    let field = |table: Option<&str>, name: &str| Expr::Field {
        table: table.map(Into::into),
        name: name.into(),
    };
    match r.below(if scope.is_empty() { 6 } else { 7 }) {
        0 | 1 => number(r),
        2 => {
            let t = ["", "abc", "é€", "a\"b", "x\\y", "\r", "¶", "a b"][r.below(8)];
            Expr::Lit(Value::Text(t.into()))
        }
        3 => [
            field(None, "fN"),
            field(None, "fT"),
            field(Some("T2"), "fX"),
            // The context occurrence written out (CAL-42b §2.3).
            field(Some("T"), "fN"),
        ][r.below(4)]
        .clone(),
        4 => Expr::Var {
            name: ["$x", "$$y"][r.below(2)].into(),
            rep: None,
        },
        5 => Expr::Lit(Value::number(cal02::Number::pi(&cal02::Context::default()))),
        _ => Expr::LetRef(scope[r.below(scope.len())].clone()),
    }
}

fn random_expr(r: &mut Rng, depth: usize, scope: &mut Vec<String>) -> Expr {
    if depth == 0 || r.below(4) == 0 {
        return leaf(r, scope);
    }
    let sub = |r: &mut Rng, scope: &mut Vec<String>| random_expr(r, depth - 1, scope);
    let b = Box::new;
    match r.below(6) {
        0 => {
            let op = [UnOp::Neg, UnOp::Not][r.below(2)];
            Expr::Unary(op, b(sub(r, scope)))
        }
        1 | 2 => {
            let ops = [
                BinOp::Or,
                BinOp::Xor,
                BinOp::And,
                BinOp::Cmp(Cmp::Eq),
                BinOp::Cmp(Cmp::Ne),
                BinOp::Cmp(Cmp::Lt),
                BinOp::Cmp(Cmp::Gt),
                BinOp::Cmp(Cmp::Le),
                BinOp::Cmp(Cmp::Ge),
                BinOp::Concat,
                BinOp::Add,
                BinOp::Sub,
                BinOp::Mul,
                BinOp::Div,
                BinOp::Pow,
            ];
            let op = ops[r.below(ops.len())];
            Expr::Binary(op, b(sub(r, scope)), b(sub(r, scope)))
        }
        3 => {
            let mark = scope.len();
            let mut defs = Vec::new();
            // Distinct names: a list that binds a name twice has no
            // described `06` (CAL-42a §2.7).
            let first = r.below(3);
            for k in 0..=r.below(3) {
                let name = ["a", "b", "c"][(first + k) % 3].to_string();
                defs.push((Target::Local(name.clone()), sub(r, scope)));
                scope.push(name);
            }
            let body = sub(r, scope);
            scope.truncate(mark);
            Expr::Let(defs, b(body))
        }
        _ => {
            let (f, n) = [
                ("Abs", 1),
                ("Left", 2),
                ("If", 2 + r.below(2)),
                ("Case", 2 + r.below(4)),
                ("List", (1 + r.below(4)).max(2)),
                ("Date", 3),
                ("Time", 3),
                ("Timestamp", 2),
                // CAL-42b forms cal01 parses: counts, reversed and whole-field
                // arguments, `FB` prefixes, Evaluate's word.
                ("Choose", 2 + r.below(3)),
                ("Sum", (1 + r.below(3)).max(2)),
                ("Max", (1 + r.below(3)).max(2)),
                ("Factorial", 1),
                ("Evaluate", 1),
                ("Char", 1),
                ("Code", 1),
            ][r.below(15)];
            let mut args: Vec<Expr> = (0..n).map(|_| sub(r, scope)).collect();
            // 🔸 A last Case test written as the constant 1 reads back as a
            // default: avoided.
            let one = Expr::Lit(Value::number(cal02::Number::from_i64(1)));
            if f == "Case" && n % 2 == 0 && n >= 4 && args[n - 2] == one {
                args[n - 2] = Expr::Lit(Value::number(cal02::Number::from_i64(2)));
            }
            Expr::Call(f, args)
        }
    }
}

#[test]
fn property_roundtrip() -> R {
    let n = names();
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..2000 {
        let e = random_expr(&mut r, 4, &mut Vec::new());
        // AST → 05 → AST.
        let s = encode(
            &source_tokens(&e, &n).inspect_err(|_| eprintln!("E {e:?}"))?,
            Form::Source,
        )?;
        let src = roundtrip(&s, Form::Source)?;
        let text = source_text(&src, loc(), &n)?;
        assert_eq!(source_expr(&src, loc(), &n)?, e, "#{i} 05 {text}");
        // AST → 06 → AST.
        let x = encode(&exec_tokens(&e, &n)?, Form::Exec)?;
        roundtrip(&x, Form::Exec)?;
        assert_eq!(exec_expr(&x, &s)?, e, "#{i} 06 {text}");
        // Text → both forms, consistent with the above.
        let c = compile(&text, loc(), &n).inspect_err(|_| eprintln!("TEXT {text:?}"))?;
        assert_eq!((c.source, c.exec), (s, x), "#{i} compile {text}");
    }
    Ok(())
}

/// A line break typed inside quotes is stored as U+E004 in `05` and as a
/// space in `06` (FileMaker Pro 26's own pair, fixtures/compiled.tsv of
/// fmp12): `05` round-trips byte for byte, `06` is FileMaker's, and the
/// literal evaluates as the space.
#[test]
fn line_break_in_text_literal() -> R {
    let k5 = [0x13, 0x03, 0x3b, 0x41, 0x32, 0xde, 0x38, 0x00];
    let k6 = [0x13, 0x03, 0x3b, 0x7a, 0x38, 0x00];
    let toks = decode(&k5, Form::Source)?;
    assert_eq!(encode(&toks, Form::Source)?, k5);
    assert_eq!(encode(&exec_of_source(&toks, &[])?, Form::Exec)?, k6);
    // Shown with a pilcrow; the stored text keeps U+E004 and compiles back.
    assert_eq!(shown_text(&toks, loc(), &names())?, "\"a¶b\"");
    let kept = source_text(&toks, loc(), &names())?;
    assert_eq!(compile(&kept, loc(), &names())?.source, k5);
    let e = cal01::parse("\"a\u{E004}b\"", loc(), &MemoryContext::default()).unwrap();
    assert_eq!(eval(&e), "a b");
    Ok(())
}
