//! Parser (CAL-01 §2.1–§2.4): precedence, names, parameters, `Let`, `Get`.
//!
//! Names are resolved while parsing, left to right, as soon as they are
//! met: Let names in scope, then `Pi`, then functions (a name followed by
//! `(`), then fields through the [`Context`]. An unknown name therefore
//! wins over a following syntax error (`1 != 2` → 102).

use crate::lex::{Cmp, Tok, Token, is_keyword, lex};
use crate::{Context, SyntaxError, Value};
use cal02::{Number, text_to_number};
use fmlocale::LocaleElements;

/// A parsed formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Lit(Value),
    Field {
        table: Option<String>,
        name: String,
    },
    /// A Let name (lower-cased).
    LetRef(String),
    /// `$name` / `$$name`, with an optional repetition.
    Var {
        name: String,
        rep: Option<Box<Expr>>,
    },
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// A function, by its canonical (English) name.
    Call(&'static str, Vec<Expr>),
    /// A custom function (SCH-07), by the name its [`Context`] resolver
    /// gave, with its arguments in written order.
    Custom {
        name: String,
        args: Vec<Expr>,
    },
    Let(Vec<(Target, Expr)>, Box<Expr>),
    /// `While(initial; condition; logic; result)`.
    While {
        init: Vec<(Target, Expr)>,
        cond: Box<Expr>,
        logic: Vec<(Target, Expr)>,
        result: Box<Expr>,
    },
    /// `Get(parameter)`, by its canonical name.
    Get(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Pos,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Or,
    Xor,
    And,
    Cmp(Cmp),
    Concat,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

/// What a Let definition assigns.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A Let name (lower-cased), visible in the later definitions and the result.
    Local(String),
    /// A `$` / `$$` variable, with an optional repetition.
    Var(String, Option<Box<Expr>>),
}

const MANY: usize = usize::MAX;

/// Functions implemented here (name, min, max parameters). The date/time
/// functions of [`CAL15`] take their arity from `cal15::arity`.
const FUNCS: &[(&str, usize, usize)] = &[
    ("Abs", 1, 1),
    ("Acos", 1, 1),
    ("Asin", 1, 1),
    ("Atan", 1, 1),
    ("Average", 1, MANY),
    ("Case", 2, MANY),
    ("Ceiling", 1, 1),
    ("Char", 1, 1),
    ("Choose", 2, MANY),
    ("Code", 1, 1),
    ("Combination", 2, 2),
    ("Cos", 1, 1),
    ("Count", 1, MANY),
    ("Degrees", 1, 1),
    ("Div", 2, 2),
    ("Evaluate", 1, 2),
    ("EvaluationError", 1, 1),
    ("Exact", 2, 2),
    ("ExecuteSQL", 3, MANY),
    ("ExecuteSQLe", 3, MANY),
    ("Exp", 1, 1),
    ("Extend", 1, 1),
    ("Factorial", 1, 2),
    ("Filter", 2, 2),
    ("FilterValues", 2, 2),
    ("Floor", 1, 1),
    ("FV", 3, 3),
    ("GetAsBoolean", 1, 1),
    ("GetAsCSS", 1, 1),
    ("GetAsNumber", 1, 1),
    ("GetAsSVG", 1, 1),
    ("GetAsText", 1, 1),
    ("GetAsURLEncoded", 1, 1),
    ("GetField", 1, 1),
    ("GetNextSerialValue", 2, 2),
    ("GetNthRecord", 2, 2),
    ("GetRepetition", 2, 2),
    ("GetSummary", 2, 2),
    ("GetValue", 2, 2),
    ("If", 2, 3),
    ("JSONAnyValuesExist", 3, 3),
    ("JSONDeleteElement", 2, 2),
    ("JSONFormatElements", 1, 1),
    ("JSONGetElement", 2, 2),
    ("JSONGetElementType", 2, 2),
    ("JSONListKeys", 2, 2),
    ("JSONListValues", 2, 2),
    ("JSONRemoveValues", 3, 4),
    ("JSONSetElement", 4, 4),
    ("JSONUniqueValues", 2, 3),
    ("JSONValueCount", 3, 3),
    ("JSONValueExists", 3, 3),
    ("Int", 1, 1),
    ("IsEmpty", 1, 1),
    ("IsValid", 1, 1),
    ("IsValidExpression", 1, 1),
    ("Last", 1, 1),
    ("Left", 2, 2),
    ("LeftValues", 2, 2),
    ("LeftWords", 2, 2),
    ("Length", 1, 1),
    ("Lg", 1, 1),
    ("List", 1, MANY),
    ("Ln", 1, 1),
    ("Log", 1, 1),
    ("Lookup", 1, 2),
    ("LookupNext", 2, 2),
    ("Lower", 1, 1),
    ("Max", 1, MANY),
    ("Middle", 3, 3),
    ("MiddleValues", 3, 3),
    ("MiddleWords", 3, 3),
    ("Min", 1, MANY),
    ("Mod", 2, 2),
    ("NPV", 2, 2),
    ("PatternCount", 2, 2),
    ("PMT", 3, 3),
    ("Position", 4, 4),
    ("Proper", 1, 1),
    ("PV", 3, 3),
    ("Quote", 1, 1),
    ("Radians", 1, 1),
    ("Replace", 4, 4),
    ("RGB", 3, 3),
    ("Right", 2, 2),
    ("RightValues", 2, 2),
    ("RightWords", 2, 2),
    ("Round", 2, 2),
    ("SerialIncrement", 2, 2),
    ("SetPrecision", 2, 2),
    ("SetRecursion", 2, 2),
    ("Sign", 1, 1),
    ("Sin", 1, 1),
    ("SortValues", 1, 3),
    ("Sqrt", 1, 1),
    ("StDev", 1, MANY),
    ("StDevP", 1, MANY),
    ("Substitute", 2, MANY),
    ("Sum", 1, MANY),
    ("Tan", 1, 1),
    ("TextColor", 2, 2),
    ("TextColorRemove", 1, 2),
    ("TextFont", 2, 3),
    ("TextFontRemove", 1, 3),
    ("TextFormatRemove", 1, 1),
    ("TextSize", 2, 2),
    ("TextSizeRemove", 1, 2),
    ("TextStyleAdd", 2, 2),
    ("TextStyleRemove", 2, 2),
    ("Trim", 1, 1),
    ("TrimAll", 3, 3),
    ("Truncate", 2, 2),
    ("UniqueValues", 1, 3),
    ("Upper", 1, 1),
    ("ValueCount", 1, 1),
    ("Variance", 1, MANY),
    ("VarianceP", 1, MANY),
    ("WordCount", 1, 1),
];

/// The CAL-16 aggregates: a field argument stands for all its values.
pub(crate) const AGGREGATES: &[&str] = &[
    "Average",
    "Count",
    "List",
    "Max",
    "Min",
    "StDev",
    "StDevP",
    "Sum",
    "Variance",
    "VarianceP",
];

/// The CAL-18 type constants, written without parentheses as `Pi`, by
/// lower-cased name.
pub fn json_constant(lw: &str) -> Option<i64> {
    Some(match lw {
        "jsonraw" => 0,
        "jsonstring" => 1,
        "jsonnumber" => 2,
        "jsonobject" => 3,
        "jsonarray" => 4,
        "jsonboolean" => 5,
        "jsonnull" => 6,
        _ => return None,
    })
}

const CAL15: &[&str] = &[
    "Date",
    "Time",
    "Timestamp",
    "Day",
    "DayName",
    "DayOfWeek",
    "DayOfYear",
    "Month",
    "MonthName",
    "WeekOfYear",
    "WeekOfYearFiscal",
    "Year",
    "Hour",
    "Minute",
    "Seconds",
    "GetAsDate",
    "GetAsTime",
    "GetAsTimestamp",
];

/// Names of the French application (§2.1 *Functions*): only those CAL-01 gives.
const FRENCH: &[(&str, &str)] = &[("Annee", "Year")];

/// `Get` parameters (§2.1): those the vectors use, CAL-33, CAL-36 and
/// SCR-11 §2.7.
const GET_PARAMS: &[&str] = &[
    "ActiveFieldName",
    "ActiveLayoutObjectName",
    "ActivePortalRowNumber",
    "ActiveRepetitionNumber",
    "AllowAbortState",
    "CalculationRepetitionNumber",
    "ErrorCaptureState",
    "FileLocaleElements",
    "FoundCount",
    "LastError",
    "LastMessageChoice",
    "LayoutCount",
    "LayoutName",
    "LayoutNumber",
    "LayoutTableName",
    "RecordID",
    "RecordModificationCount",
    "RecordNumber",
    "RecordOpenCount",
    "RecordOpenState",
    "ScriptAnimationState",
    "ScriptName",
    "ScriptParameter",
    "ScriptResult",
    "SortState",
    "TotalRecordCount",
    "TransactionOpenState",
    "UUID",
    "UUIDNumber",
    "WindowMode",
    "WindowName",
];

/// The canonical name and parameter range of a function, case-insensitive;
/// French names too unless `english` (`Evaluate`, CAL-17 §2.1).
fn function(name: &str, english: bool) -> Option<(&'static str, usize, usize)> {
    let name = FRENCH
        .iter()
        .find(|(fr, _)| !english && fr.eq_ignore_ascii_case(name))
        .map_or(name, |(_, en)| *en);
    if let Some(&(f, lo, hi)) = FUNCS
        .iter()
        .chain(crate::container::FUNCTIONS)
        .chain(crate::misc::FUNCTIONS)
        .chain(crate::japanese::FUNCTIONS)
        .chain(crate::mobile::FUNCTIONS)
        .find(|(f, ..)| f.eq_ignore_ascii_case(name))
    {
        return Some((f, lo, hi));
    }
    // CAL-20; `DatabaseNames` is written without parentheses ([`bare`]).
    if let Some(&(f, n)) = crate::design::FUNCTIONS
        .iter()
        .find(|(f, n)| *n > 0 && f.eq_ignore_ascii_case(name))
    {
        return Some((f, n, n));
    }
    let f = *CAL15.iter().find(|f| f.eq_ignore_ascii_case(name))?;
    let n = cal15::arity(f)?;
    Some((f, n, n))
}

/// The parameter count a call of canonical function `f` with `n`
/// parameters fails with, as the parser reports it (§2.3): 1201 too few,
/// 1202 too many, 1201 for an incomplete `Substitute` pair or
/// `JSONSetElement` triplet. Checked again when evaluating, for formulas
/// read with [`Context::deferred_checks`], so no call indexes past its
/// parameters.
pub(crate) fn arity_error(f: &str, n: usize) -> Option<u32> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static ARITY: OnceLock<HashMap<&'static str, (usize, usize)>> = OnceLock::new();
    let table = ARITY.get_or_init(|| {
        let mut m: HashMap<&'static str, (usize, usize)> = FUNCS
            .iter()
            .chain(crate::container::FUNCTIONS)
            .chain(crate::misc::FUNCTIONS)
            .chain(crate::japanese::FUNCTIONS)
            .chain(crate::mobile::FUNCTIONS)
            .map(|&(f, lo, hi)| (f, (lo, hi)))
            .collect();
        for &(f, k) in crate::design::FUNCTIONS {
            // `DatabaseNames` and `WindowNames` are also written bare.
            let lo = if bare(&f.to_lowercase()).is_some() {
                0
            } else {
                k
            };
            m.entry(f).or_insert((lo, k));
        }
        for &f in CAL15 {
            if let Some(k) = cal15::arity(f) {
                m.entry(f).or_insert((k, k));
            }
        }
        m
    });
    let &(lo, hi) = table.get(f)?;
    // Bracketed lists go past the plain maximum (CAL-10a §2.9, CAL-18
    // §2.7, CAL-17 §2.1).
    let lists = matches!(f, "Substitute" | "JSONSetElement" | "Evaluate");
    if n < lo
        || (f == "Substitute" && n.is_multiple_of(2))
        || (f == "JSONSetElement" && !(n - 1).is_multiple_of(3))
    {
        Some(1201)
    } else if n > hi && !lists {
        Some(1202)
    } else {
        None
    }
}

/// The functions also written without parentheses (CAL-20 §2.2):
/// `DatabaseNames`, `WindowNames` (the current file).
fn bare(lw: &str) -> Option<&'static str> {
    Some(match lw {
        "databasenames" => "DatabaseNames",
        "windownames" => "WindowNames",
        "layoutobjectuuid" => "LayoutObjectUUID",
        _ => return None,
    })
}

fn binop(t: &Tok) -> Option<(BinOp, u8)> {
    Some(match t {
        Tok::Word(w) => match w.to_lowercase().as_str() {
            "or" => (BinOp::Or, 1),
            "xor" => (BinOp::Xor, 1),
            "and" => (BinOp::And, 2),
            _ => return None,
        },
        Tok::Cmp(c) => (BinOp::Cmp(*c), 3),
        Tok::Amp => (BinOp::Concat, 4),
        Tok::Plus => (BinOp::Add, 5),
        Tok::Minus => (BinOp::Sub, 5),
        Tok::Star => (BinOp::Mul, 6),
        Tok::Slash => (BinOp::Div, 6),
        Tok::Caret => (BinOp::Pow, 7),
        _ => return None,
    })
}

type P<T> = Result<T, SyntaxError>;

/// The deepest nesting read (not a FileMaker limit: it keeps the
/// recursive parser and evaluators off the end of the stack).
const MAX_DEPTH: usize = 200;

/// The tallest tree built, for the same reason: `1+1+1+…` nests one level
/// per operator without passing through [`MAX_DEPTH`].
const MAX_HEIGHT: usize = 2000;

struct Parser<'a> {
    toks: Vec<Token>,
    pos: usize,
    loc: &'static LocaleElements,
    ctx: &'a dyn Context,
    /// Let names in scope, innermost last.
    scope: Vec<String>,
    /// English function names only.
    english: bool,
    /// Nesting of [`Parser::unary`].
    depth: usize,
    /// Height of the tree read so far in the current [`Parser::expr`].
    height: usize,
}

/// Parses a formula read with `loc`'s `Num.Decimal` and `Text.Sep`,
/// resolving field names through `ctx`. A formula typed at entry is read
/// with the active locale (LOC-01 §2.4.1, [`fmlocale::active_locale`]);
/// `Evaluate` reads with the file locale (CAL-01 §2.5).
pub fn parse(src: &str, loc: &'static LocaleElements, ctx: &dyn Context) -> P<Expr> {
    parse_in(src, loc, ctx, false)
}

/// Parses the formula of a custom function whose parameters are
/// `params`: each is in scope as a Let name ([`Expr::LetRef`], lower-cased).
pub fn parse_function(
    src: &str,
    params: &[String],
    loc: &'static LocaleElements,
    ctx: &dyn Context,
) -> P<Expr> {
    parse_scoped(src, loc, ctx, false, params)
}

/// [`parse`], with English function names only when `english`.
pub(crate) fn parse_in(
    src: &str,
    loc: &'static LocaleElements,
    ctx: &dyn Context,
    english: bool,
) -> P<Expr> {
    parse_scoped(src, loc, ctx, english, &[])
}

fn parse_scoped(
    src: &str,
    loc: &'static LocaleElements,
    ctx: &dyn Context,
    english: bool,
    params: &[String],
) -> P<Expr> {
    let mut p = Parser {
        toks: lex(src, loc.decimal_sep),
        pos: 0,
        loc,
        ctx,
        scope: params.iter().map(|n| n.to_lowercase()).collect(),
        english,
        depth: 0,
        height: 0,
    };
    // A formula made only of comments (or nothing) is empty.
    if p.peek() == &Tok::Eof {
        return Ok(Expr::Lit(Value::empty()));
    }
    let e = p.expr(0)?;
    match p.peek() {
        Tok::Eof => Ok(e),
        _ => p.operator_expected(),
    }
}

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }
    fn bump(&mut self) -> usize {
        let i = self.pos;
        if i + 1 < self.toks.len() {
            self.pos += 1;
        }
        i
    }
    fn err<T>(&self, code: u32, i: usize) -> P<T> {
        Err(SyntaxError {
            code,
            span: self.toks[i].span.clone(),
        })
    }
    fn is_sep(&self) -> bool {
        match self.peek() {
            Tok::Semi => true,
            Tok::Comma => self.loc.list_sep == ',',
            _ => false,
        }
    }
    /// A function: this crate's, then the host's other functions.
    fn function(&self, w: &str, lw: &str) -> Option<(&'static str, usize, usize)> {
        function(lw, self.english).or_else(|| self.ctx.extra_function(w))
    }
    fn in_scope(&self, lw: &str) -> bool {
        self.scope.iter().any(|n| n == lw)
    }

    fn expr(&mut self, min: u8) -> P<Expr> {
        let outer = std::mem::take(&mut self.height);
        let mut lhs = self.unary()?;
        while let Some((op, lvl)) = binop(self.peek()) {
            if lvl < min {
                break;
            }
            self.bump();
            // Every level is left-associative, `^` included (§2.2).
            let rhs = self.expr(lvl + 1)?;
            self.height += 1;
            if self.height > MAX_HEIGHT {
                return self.err(1200, self.pos);
            }
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        self.height = self.height.max(outer);
        Ok(lhs)
    }

    /// Every level of nesting passes through here: past [`MAX_DEPTH`] the
    /// formula is refused (1200) rather than overflow the stack.
    fn unary(&mut self) -> P<Expr> {
        if self.depth >= MAX_DEPTH {
            return self.err(1200, self.pos);
        }
        self.depth += 1;
        let r = self.unary_inner();
        self.depth -= 1;
        self.height += 1;
        r
    }

    fn unary_inner(&mut self) -> P<Expr> {
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::Plus => UnOp::Pos,
            Tok::Word(w) if w.eq_ignore_ascii_case("not") && !self.in_scope("not") => UnOp::Not,
            _ => return self.primary(),
        };
        self.bump();
        if op == UnOp::Not && self.peek() == &Tok::Eof {
            return self.err(1203, self.pos);
        }
        Ok(Expr::Unary(op, Box::new(self.unary()?)))
    }

    fn primary(&mut self) -> P<Expr> {
        let i = self.bump();
        match self.toks[i].tok.clone() {
            Tok::Num(t) => {
                let l = crate::eval::c02_locale(self.loc);
                Ok(Expr::Lit(Value::Number(
                    text_to_number(&t, &l).ok().flatten(),
                )))
            }
            Tok::Str(s) => Ok(Expr::Lit(Value::Text(s))),
            Tok::LParen => {
                let e = self.expr(0)?;
                self.close(&Tok::RParen)?;
                Ok(e)
            }
            Tok::Word(w) => {
                let e = self.word(&w, i)?;
                self.field_repetition(e)
            }
            Tok::Glued(w) => {
                let e = self.field(&w, i)?;
                self.field_repetition(e)
            }
            Tok::Quoted(n) => {
                let e = self.field(&format!("${{{n}}}"), i)?;
                self.field_repetition(e)
            }
            Tok::Var(name) => Ok(Expr::Var {
                name,
                rep: self.repetition()?,
            }),
            Tok::Err(c) => self.err(c, i),
            _ => self.err(1204, i),
        }
    }

    /// After an operand, where only an operator or a closer may follow.
    fn operator_expected<T>(&self) -> P<T> {
        let i = self.pos;
        match &self.toks[i].tok {
            Tok::Err(c) => self.err(*c, i),
            Tok::Word(w) if !is_keyword(w) => {
                self.check_name(w, i)?;
                self.err(1212, i)
            }
            Tok::Glued(w) => {
                self.check_name(w, i)?;
                self.err(1212, i)
            }
            _ => self.err(1212, i),
        }
    }

    /// Expects `closer` (`)` or `]`).
    fn close(&mut self, closer: &Tok) -> P<()> {
        if self.peek() == closer {
            self.bump();
            return Ok(());
        }
        if self.peek() == &Tok::Eof || self.is_sep() {
            // `(1+2`, `(1;2)`
            return self.err(1207, self.pos);
        }
        self.operator_expected()
    }

    /// `field[n]`, repetition `n` of a field (CAL-03 §2.7): the same form
    /// as `GetRepetition ( field ; n )` (CAL-42a).
    fn field_repetition(&mut self, e: Expr) -> P<Expr> {
        if !matches!(e, Expr::Field { .. }) {
            return Ok(e);
        }
        Ok(match self.repetition()? {
            Some(n) => Expr::Call("GetRepetition", vec![e, *n]),
            None => e,
        })
    }

    fn repetition(&mut self) -> P<Option<Box<Expr>>> {
        if self.peek() != &Tok::LBracket {
            return Ok(None);
        }
        self.bump();
        let e = self.expr(0)?;
        self.close(&Tok::RBracket)?;
        Ok(Some(Box::new(e)))
    }

    /// A constant written without parentheses (the word at token `i`):
    /// the CAL-18 types, and the CAL-11 styles and scripts unless a `(`
    /// follows (`Extend`).
    fn constant(&self, lw: &str, i: usize) -> Option<i64> {
        let call = self.toks.get(i + 1).map(|t| &t.tok) == Some(&Tok::LParen);
        json_constant(lw)
            .or_else(|| crate::misc::path_constant(lw))
            .or_else(|| crate::misc::found_set_constant(lw))
            .or_else(|| crate::style::style_constant(lw).filter(|_| !call))
    }

    /// Resolves a name without consuming it (for the error it would give).
    fn check_name(&self, w: &str, i: usize) -> P<()> {
        let lw = w.to_lowercase();
        if self.in_scope(&lw)
            || lw == "pi"
            || self.constant(&lw, i).is_some()
            || bare(&lw).is_some()
        {
            return Ok(());
        }
        if self.toks.get(i + 1).map(|t| &t.tok) == Some(&Tok::LParen) {
            return match self.function(w, &lw) {
                Some(_) => Ok(()),
                None if matches!(lw.as_str(), "let" | "get" | "while") => Ok(()),
                None if self.ctx.custom_function(w).is_some() => Ok(()),
                None => self.err(1208, i),
            };
        }
        if self.ctx.custom_function(w).is_some() {
            return Ok(());
        }
        self.field(w, i).map(|_| ())
    }

    fn word(&mut self, w: &str, i: usize) -> P<Expr> {
        let lw = w.to_lowercase();
        if self.in_scope(&lw) {
            return Ok(Expr::LetRef(lw));
        }
        if is_keyword(&lw) {
            return self.err(1204, i); // `AND` alone
        }
        if lw == "pi" {
            // A constant without parentheses: `Pi()` is 1212. The evaluator
            // widens it inside `SetPrecision` (CAL-13 §2.1).
            return Ok(Expr::Lit(Value::number(Number::pi(
                &cal02::Context::default(),
            ))));
        }
        if let Some(n) = self.constant(&lw, i) {
            return Ok(Expr::Lit(Value::number(Number::from_i64(n))));
        }
        if lw == "random" {
            // Also without parentheses (CAL-12 §2.7): `Random(1)` is 1212.
            return Ok(Expr::Call("Random", Vec::new()));
        }
        if let Some(f) = bare(&lw).filter(|_| self.peek() != &Tok::LParen) {
            return Ok(Expr::Call(f, Vec::new()));
        }
        if lw == "self" && self.peek() != &Tok::LParen {
            return Ok(Expr::Call("Self", Vec::new())); // CAL-17 §2.6
        }
        if self.peek() != &Tok::LParen {
            // 🔸 A custom function's name wins over a field's. Written
            // without `(`, it is a call without arguments (`cfA`, SCH-07).
            if let Some(cf) = self.ctx.custom_function(w) {
                if !cf.params.is_empty() && !self.ctx.deferred_checks() {
                    return self.err(1201, i);
                }
                return Ok(Expr::Custom {
                    name: cf.name,
                    args: Vec::new(),
                });
            }
            return self.field(w, i); // `Abs` alone is a field name
        }
        match lw.as_str() {
            "let" => {
                self.bump();
                self.let_()
            }
            "get" => {
                self.bump();
                self.get()
            }
            "while" => {
                self.bump();
                self.while_()
            }
            _ => {
                if let Some((f, min, max)) = self.function(w, &lw) {
                    self.bump();
                    return self.call(f, min, max);
                }
                // Built-in names first, then the file's custom functions,
                // matched without case (SCH-07 §2.3).
                let Some(cf) = self.ctx.custom_function(w) else {
                    return self.err(1208, i);
                };
                self.bump();
                let n = cf.params.len();
                // 🔸 `cfA()` (no parameter, with parentheses) is accepted.
                let args = match n {
                    0 if self.peek() == &Tok::RParen => {
                        self.bump();
                        Vec::new()
                    }
                    0 if !self.ctx.deferred_checks() => return self.err(1202, self.pos),
                    _ => self.args("", n, n)?,
                };
                Ok(Expr::Custom {
                    name: cf.name,
                    args,
                })
            }
        }
    }

    /// A field reference: `Field`, `Table::Field` (no space around `::`),
    /// either part possibly quoted `${…}`.
    fn field(&self, w: &str, i: usize) -> P<Expr> {
        let (table, name) = match w.split_once("::") {
            Some((t, f)) if !t.is_empty() && !t.ends_with(' ') && !f.starts_with(' ') => {
                (Some(unquote(t)), unquote(f))
            }
            _ => (None, unquote(w)),
        };
        if let Err(code) = self.ctx.field(table.as_deref(), &name) {
            return self.err(code, i);
        }
        Ok(Expr::Field { table, name })
    }

    fn call(&mut self, f: &'static str, min: usize, max: usize) -> P<Expr> {
        Ok(Expr::Call(f, self.args(f, min, max)?))
    }

    /// The parameters of `f` after its `(`, through the `)`.
    fn args(&mut self, f: &'static str, min: usize, max: usize) -> P<Vec<Expr>> {
        let mut args = Vec::new();
        let deferred = self.ctx.deferred_checks();
        if self.peek() == &Tok::RParen && min > 0 && !deferred {
            return self.err(1204, self.pos); // `Abs()`, `Case()`
        }
        // `Substitute`: 3 plain parameters, or `[search; replace]` pairs
        // (CAL-10a §2.9), flattened after the text.
        let pairs = f == "Substitute";
        // `JSONSetElement`: `[path; value; type]` triplets (CAL-18 §2.7).
        let triplets = f == "JSONSetElement";
        let max = if pairs { 3 } else { max };
        let mut bracketed = false;
        let mut starts = Vec::new();
        if self.peek() != &Tok::RParen {
            loop {
                starts.push(self.pos);
                if f == "Evaluate" && !args.is_empty() && self.peek() == &Tok::LBracket {
                    // `[field1; field2…]` (CAL-17 §2.1).
                    self.bump();
                    bracketed = true;
                    starts.pop();
                    loop {
                        starts.push(self.pos);
                        args.push(self.trigger_field()?);
                        if self.is_sep() {
                            self.bump();
                            continue;
                        }
                        self.close(&Tok::RBracket)?;
                        break;
                    }
                } else if f == "LookupNext" && args.len() == 1 && self.lower_higher() {
                    let i = self.bump();
                    let w = match &self.toks[i].tok {
                        Tok::Word(w) => w.to_lowercase(),
                        _ => String::new(),
                    };
                    args.push(Expr::Lit(Value::Text(w)));
                } else if (pairs || triplets) && !args.is_empty() && self.peek() == &Tok::LBracket {
                    self.bump();
                    bracketed = true;
                    args.push(self.expr(0)?);
                    for _ in 0..if pairs { 1 } else { 2 } {
                        self.param_sep()?;
                        args.push(self.expr(0)?);
                    }
                    self.close(&Tok::RBracket)?;
                } else {
                    // An empty parameter fails here with 1204 (`Abs(;1)`).
                    args.push(self.expr(0)?);
                }
                let i = self.pos;
                if self.is_sep() {
                    // The extra separator; with nothing after it (`Abs(1;)`)
                    // there is no count to check later.
                    self.bump();
                    let count_later = deferred && self.peek() != &Tok::RParen;
                    if args.len() >= max && !bracketed && !count_later {
                        return self.err(1202, i);
                    }
                    // An empty last argument is accepted only as `Case`'s
                    // default result: `Case ( 1 ; 2 ; )` is 2, while
                    // `Case ( 1 ; )` and `Case ( 1 ; 2 ; 3 ; )` are 1204
                    // (v1.4 §2.8, SY01, SY02).
                    if f == "Case" && args.len() % 2 == 0 && self.peek() == &Tok::RParen {
                        break;
                    }
                    continue;
                }
                match self.peek() {
                    Tok::RParen => break,
                    Tok::Eof => return self.err(1207, i),
                    _ => return self.operator_expected(),
                }
            }
        }
        let i = self.bump();
        if deferred {
            return Ok(args);
        }
        if args.len() < min
            || (pairs && args.len() % 2 == 0)
            || (triplets && (args.len() - 1) % 3 != 0)
        {
            return self.err(1201, i);
        }
        self.check_args(f, &args, &starts)?;
        Ok(args)
    }

    /// The field parameters of CAL-17 (§2.1, §2.8, §2.9).
    fn check_args(&self, f: &str, args: &[Expr], starts: &[usize]) -> P<()> {
        let field = |e: &Expr| matches!(e, Expr::Field { .. });
        // CAL-16 v1.2 §2.1: a lone bare name is read as a field name. A Let
        // name is accepted, and evaluates to 102 (shown `<Rubrique
        // manquante>`, CAL-01 v1.4 §2.8 SY07); a custom function parameter
        // is accepted (bound to a field at run time); a variable is refused
        // as a missing field; one repetition of a field is accepted.
        let single = AGGREGATES.contains(&f) || matches!(f, "Last" | "Extend");
        if single && args.len() == 1 {
            match &args[0] {
                Expr::LetRef(_) => return Ok(()),
                Expr::Var { .. } => {
                    return self.err(crate::MISSING_FIELD, starts[0]);
                }
                Expr::Call("GetRepetition", a) if field(&a[0]) => return Ok(()),
                _ => {}
            }
        }
        match f {
            "Evaluate" => match args[1..].iter().position(|a| !field(a)) {
                Some(k) => self.err(1204, starts[k + 1]),
                None => Ok(()),
            },
            "GetNthRecord" if !field(&args[0]) => self.err(1214, starts[0]),
            // CAL-21 §2.2: a field, or `Evaluate` of one; a text or a
            // variable is refused (🔸 the code is unobserved). v1.1.2:
            // `GetFieldName` takes anything (102 when evaluated, CAL-42b
            // v1.3 §2.7, V21). 🔸 The field calculation dialog's refusal of
            // a text or a variable is not told apart.
            "GetBaseTableName"
                if !field(&args[0]) && !matches!(args[0], Expr::Call("Evaluate", _)) =>
            {
                self.err(1214, starts[0])
            }
            // CAL-14 §2.3: a constant, a list or a text is refused. 🔸 The
            // code is unobserved.
            "NPV" if !field(&args[0]) => self.err(1214, starts[0]),
            // CAL-16 v1.1 §2.1: an aggregate, `Last` or `Extend` whose
            // only argument is not a field, and `GetRepetition` of anything
            // but a field (E01–E05, F01–F15).
            "GetRepetition" if !field(&args[0]) => self.err(1214, starts[0]),
            _ if single && args.len() == 1 && !field(&args[0]) => self.err(1214, starts[0]),
            "Lookup" | "LookupNext" => match &args[0] {
                Expr::Field { table: Some(t), .. } if self.ctx.is_related(t) => Ok(()),
                Expr::Field { .. } => self.err(crate::UNRELATED_TABLE, starts[0]),
                _ => self.err(106, starts[0]),
            },
            _ => Ok(()),
        }
    }

    /// One `Evaluate` trigger field: anything but a field name is 1204.
    fn trigger_field(&mut self) -> P<Expr> {
        let i = self.pos;
        let name = matches!(self.peek(), Tok::Word(_) | Tok::Glued(_) | Tok::Quoted(_));
        let call = self.toks.get(i + 1).map(|t| &t.tok) == Some(&Tok::LParen);
        if !name || call {
            return self.err(1204, i);
        }
        self.expr(0)
    }

    /// `Lower` / `Higher` as a `LookupNext` keyword.
    fn lower_higher(&self) -> bool {
        let next = self.toks.get(self.pos + 1).map(|t| &t.tok);
        let kw = |w: &str| w.eq_ignore_ascii_case("lower") || w.eq_ignore_ascii_case("higher");
        matches!(self.peek(), Tok::Word(w) if kw(w)) && next != Some(&Tok::LParen)
    }

    fn get(&mut self) -> P<Expr> {
        let i = self.bump();
        let p = match &self.toks[i].tok {
            Tok::Word(w) => match GET_PARAMS
                .iter()
                .copied()
                .chain(crate::get::names())
                .find(|p| p.eq_ignore_ascii_case(w))
                .or_else(|| self.ctx.extra_get(w))
            {
                Some(p) => p,
                None if self.ctx.deferred_checks() => {
                    // Left to the host's evaluator (1215 there).
                    let name = w.clone();
                    self.close(&Tok::RParen)?;
                    return Ok(Expr::Call("Get", vec![Expr::Field { table: None, name }]));
                }
                None => return self.err(1215, i),
            },
            Tok::Err(c) => return self.err(*c, i),
            // Not a parameter name: `Get ( 1 )`, `Get ( "FoundCount" )`
            // (v1.4 §2.8, SY04).
            Tok::Num(_) | Tok::Str(_) => return self.err(1215, i),
            _ => return self.err(1204, i),
        };
        self.close(&Tok::RParen)?;
        Ok(Expr::Get(p))
    }

    fn let_(&mut self) -> P<Expr> {
        let mark = self.scope.len();
        let defs = self.definitions(false)?;
        self.param_sep()?;
        let body = self.expr(0)?;
        let i = self.pos;
        if self.is_sep() {
            return self.err(1202, i);
        }
        self.close(&Tok::RParen)?;
        self.scope.truncate(mark);
        Ok(Expr::Let(defs, Box::new(body)))
    }

    /// `While(` after the name: initial and logic definitions are parsed as
    /// `Let`'s, their names in scope up to the closing `)`.
    fn while_(&mut self) -> P<Expr> {
        let mark = self.scope.len();
        let init = self.definitions(true)?;
        self.param_sep()?;
        let cond = Box::new(self.expr(0)?);
        self.param_sep()?;
        let logic = self.definitions(true)?;
        self.param_sep()?;
        let result = Box::new(self.expr(0)?);
        let i = self.pos;
        if self.is_sep() {
            return self.err(1202, i);
        }
        self.close(&Tok::RParen)?;
        self.scope.truncate(mark);
        Ok(Expr::While {
            init,
            cond,
            logic,
            result,
        })
    }

    /// The separator between two required parameters.
    fn param_sep(&mut self) -> P<()> {
        let i = self.pos;
        match self.peek() {
            _ if self.is_sep() => {
                self.bump();
                Ok(())
            }
            Tok::RParen => self.err(1201, i),
            Tok::Eof => self.err(1207, i),
            _ => self.operator_expected(),
        }
    }

    /// One definition, or a `[…]` list of them; `[]` when `empty` (`While`,
    /// CAL-17 §2.4).
    fn definitions(&mut self, empty: bool) -> P<Vec<(Target, Expr)>> {
        let mut defs = Vec::new();
        if self.peek() == &Tok::LBracket {
            self.bump();
            if empty && self.peek() == &Tok::RBracket {
                self.bump();
                return Ok(defs);
            }
            loop {
                defs.push(self.definition()?);
                let i = self.pos;
                if self.is_sep() {
                    self.bump();
                    if self.peek() == &Tok::RBracket {
                        return self.err(1211, i); // `Let([a=1;];a)`
                    }
                    continue;
                }
                match self.peek() {
                    Tok::RBracket => {
                        self.bump();
                        break;
                    }
                    Tok::Eof => return self.err(1207, i),
                    _ => return self.operator_expected(),
                }
            }
        } else {
            defs.push(self.definition()?);
        }
        Ok(defs)
    }

    /// `name = expression`; the name may be a keyword, contain spaces or
    /// start with `~`, but not with a digit (§2.1 *Let names*).
    fn definition(&mut self) -> P<(Target, Expr)> {
        let i = self.bump();
        let target = match self.toks[i].tok.clone() {
            Tok::Word(w) => Target::Local(w.to_lowercase()),
            Tok::Var(v) => Target::Var(v, self.repetition()?),
            Tok::Err(c) => return self.err(c, i),
            _ => return self.err(1204, i), // `Let(1=1;1)`, `Let(1a=1;1)`
        };
        match self.peek() {
            Tok::Cmp(Cmp::Eq) => {
                self.bump();
            }
            Tok::Err(c) => return self.err(*c, self.pos),
            _ => return self.err(1204, self.pos), // `Let(a;a)`
        }
        let value = self.expr(0)?;
        if let Target::Local(n) = &target {
            self.scope.push(n.clone());
        }
        Ok((target, value))
    }
}

fn unquote(s: &str) -> String {
    s.strip_prefix("${")
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(s)
        .to_string()
}

#[cfg(test)]
mod deferred_tests {
    use crate::{Context, MemoryContext, Value};

    /// A host whose formulas were accepted at entry: parameter counts
    /// are left to evaluation.
    struct Deferred(MemoryContext);

    impl Context for Deferred {
        fn field(&self, table: Option<&str>, name: &str) -> Result<Value, u32> {
            self.0.field(table, name)
        }
        fn variable(&self, name: &str, rep: i64) -> Value {
            self.0.variable(name, rep)
        }
        fn set_variable(&mut self, name: &str, rep: i64, value: Value) {
            self.0.set_variable(name, rep, value)
        }
        fn current_year(&self) -> i32 {
            2026
        }
        fn deferred_checks(&self) -> bool {
            true
        }
    }

    fn eval(src: &str) -> crate::Outcome {
        let loc = fmlocale::en_us();
        let mut ctx = Deferred(MemoryContext::default());
        match crate::parse(src, loc, &ctx) {
            Ok(e) => crate::eval(&e, loc, &mut ctx),
            Err(e) => crate::Outcome {
                result: Err(e.code),
                error: e.code,
            },
        }
    }

    #[test]
    fn wrong_parameter_counts_are_errors() {
        assert_eq!(
            eval("Substitute ( \"a\" ; \"b\" ; \"c\" ; \"d\" )").result,
            Err(1201)
        );
        assert_eq!(
            eval("JSONSetElement ( \"{}\" ; \"a\" ; 1 )").result,
            Err(1201)
        );
        assert_eq!(eval("If ( 1 )").result, Err(1201));
        assert_eq!(eval("Left ( \"a\" ; 1 ; 2 )").result, Err(1202));
        // Every function, with 0 to 6 parameters: an error, never a panic.
        let names = super::FUNCS
            .iter()
            .chain(crate::container::FUNCTIONS)
            .chain(crate::misc::FUNCTIONS)
            .chain(crate::japanese::FUNCTIONS)
            .chain(crate::mobile::FUNCTIONS)
            .map(|f| f.0)
            .chain(crate::design::FUNCTIONS.iter().map(|f| f.0))
            .chain(super::CAL15.iter().copied());
        for f in names {
            for n in 0..=6 {
                let args = vec!["1"; n].join(" ; ");
                let _ = eval(&format!("{f} ( {args} )"));
            }
        }
        // Through `call` too.
        let loc = fmlocale::en_us();
        assert_eq!(
            crate::call(
                "Substitute",
                &[Value::empty(), Value::empty()],
                loc,
                Default::default()
            ),
            Err(1201)
        );
    }
}
