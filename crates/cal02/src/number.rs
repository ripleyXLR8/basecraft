//! The number model (CAL-02 §2.1, §2.2, §2.7), number → text (§2.3) and
//! text → number (§2.4).

use crate::decimal::{self, Decimal};
use crate::{CalcError, Locale};
use std::cmp::Ordering;

/// `^` gives error 14 for a result of 10^405 or more: a magnitude above 405
/// (§2.1).
const POW_MAX_MAGNITUDE: i64 = 405;
/// An integer power below 10^-400 underflows to 0 (§2.1: `0.1^-403` is a
/// division by an underflowed power). 🔸 The threshold is a choice between
/// the observed `0.1^403` (underflows) and the `10^-400` precision ceiling.
const POW_MIN_MAGNITUDE: i64 = -399;
/// Text values at or above 10^700 (or below 10^-700) give `?` (§2.1: the
/// limit lies between 1e600 and 1e806; 🔸 700 and the lower bound are choices).
const TEXT_MAX_MAGNITUDE: i64 = 700;
const TEXT_MIN_MAGNITUDE: i64 = -699;
/// Factorial: same ceiling as `^` (🔸 not in the spec).
const FACT_MAX_MAGNITUDE: i64 = POW_MAX_MAGNITUDE;

/// Decimals kept beyond D by each transcendental function (§2.2): `Exp(1)`
/// kept 20 decimals, `Log(3)` 21, `Ln(2)` 19 (QC07); the others D + 2.
const EXP_EXTRA: u32 = 4;
const LN_EXTRA: u32 = 3;
const LOG_EXTRA: u32 = 5;
/// `Lg(3)` is stored with 20 decimals (§2.2).
const LG_EXTRA: u32 = 4;
const EXTRA: u32 = 2;

/// The evaluation context: the minimum display precision D of every literal
/// and operation (16, or `max(16, n)` inside `SetPrecision(…; n)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// `text_decimals + 2`. Kept for compatibility; not read.
    pub op_decimals: u32,
    /// The minimum display precision D.
    pub text_decimals: u32,
}

impl Default for Context {
    fn default() -> Self {
        Context {
            op_decimals: 18,
            text_decimals: 16,
        }
    }
}

impl Context {
    /// The context of `SetPrecision(expression; n)`: minimum D `max(16, n)`,
    /// n above 400 behaving as 400.
    pub fn set_precision(n: i64) -> Self {
        let n = n.clamp(16, 400) as u32;
        Context {
            op_decimals: n + 2,
            text_decimals: n,
        }
    }

    fn min_d(&self) -> u32 {
        self.text_decimals.max(16)
    }
}

/// A calculation number (§2.2): a decimal value, its display precision D and,
/// for an inexact number, its stored scale S.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    value: Decimal,
    d: u32,
    s: Option<u32>,
}

fn dec_count(v: &Decimal) -> u32 {
    let e = v.digits().1;
    if e < 0 {
        (-e).min(u32::MAX as i64) as u32
    } else {
        0
    }
}

fn exact_d(v: &Decimal) -> u32 {
    dec_count(v).max(16)
}

/// Parses `±d.ddd…e±n` from Rust's float formatting.
fn sci_to_decimal(s: &str) -> Decimal {
    let (mant, e) = s.split_once('e').unwrap_or((s, "0"));
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let frac = mant.split_once('.').map_or(0, |(_, f)| f.len() as i64);
    Decimal::from_digits(neg, &digits, e.parse::<i64>().unwrap_or(0) - frac)
}

impl Number {
    /// An exact number; D is `max(16, its decimals)`. Never fails (no range
    /// limit applies to numbers as such, §2.1); kept as a `Result` for API
    /// compatibility.
    pub fn exact(value: Decimal) -> Result<Self, CalcError> {
        Ok(Self::exact_value(value))
    }

    fn exact_value(value: Decimal) -> Self {
        Number {
            d: exact_d(&value),
            value,
            s: None,
        }
    }

    fn inexact(value: Decimal, d: u32, s: u32) -> Self {
        Number {
            value,
            d,
            s: Some(s),
        }
    }

    /// An inexact number with display precision `d` and stored scale `s`
    /// (§2.2); the value is rounded to `s` decimals.
    pub fn new_inexact(value: Decimal, d: u32, s: u32) -> Self {
        Self::inexact(value.round(i64::from(s)), d, s)
    }

    pub fn from_i64(v: i64) -> Self {
        Self::exact_value(Decimal::from_i64(v))
    }

    pub fn zero() -> Self {
        Self::from_i64(0)
    }

    /// The stored value (for an inexact value, with its S decimals).
    pub fn value(&self) -> &Decimal {
        &self.value
    }

    /// `None` for an exact value, else its display precision D.
    pub fn inexact_decimals(&self) -> Option<u32> {
        self.s.map(|_| self.d)
    }

    /// The display precision D (§2.2).
    pub fn display_decimals(&self) -> u32 {
        self.d
    }

    /// `None` for an exact value, else its stored scale S (§2.2).
    pub fn stored_scale(&self) -> Option<u32> {
        self.s
    }

    pub fn is_exact(&self) -> bool {
        self.s.is_none()
    }

    pub fn is_zero(&self) -> bool {
        self.value.is_zero()
    }

    /// The integer part of the stored value, if it fits in an `i64`.
    pub fn to_i64(&self) -> Option<i64> {
        self.value.to_i64()
    }

    /// The stored value as the nearest double.
    pub fn to_f64(&self) -> f64 {
        let (digits, e) = self.value.digits();
        let sign = if self.value.is_negative() { "-" } else { "" };
        format!("{sign}{digits}e{e}").parse().unwrap_or(f64::NAN)
    }

    fn d_with(&self, o: &Self) -> u32 {
        self.d.max(o.d)
    }

    fn s_max(&self, o: &Self) -> Option<u32> {
        self.s.max(o.s)
    }

    /// S of an inexact sum (§2.2): the larger of the S of the inexact
    /// operands and the D of the exact ones. `None` if both are exact.
    fn sum_scale(&self, o: &Self) -> Option<u32> {
        self.s_max(o)?;
        let own = |n: &Self| n.s.unwrap_or(n.d);
        Some(own(self).max(own(o)))
    }

    /// The zero snap (§2.2): an inexact result that is 0 at D decimals is 0.
    fn snapped(value: Decimal, d: u32, s: u32) -> Self {
        let value = if value.round(i64::from(d)).is_zero() {
            Decimal::zero()
        } else {
            value
        };
        Self::inexact(value, d, s)
    }

    /// `+`: exact if both are exact, else the exact sum of the stored values,
    /// not rounded, with the zero snap (§2.2).
    pub fn add(&self, o: &Self) -> Result<Self, CalcError> {
        let sum = self.value.add(&o.value);
        let d = self.d_with(o);
        Ok(match self.sum_scale(o) {
            None => Number {
                value: sum,
                d,
                s: None,
            },
            Some(s) => Self::snapped(sum, d, s),
        })
    }

    pub fn sub(&self, o: &Self) -> Result<Self, CalcError> {
        self.add(&o.neg())
    }

    /// `×`: exact if both are exact, else the exact product truncated toward
    /// zero to the S of the inexact operand (the larger S if both are, §2.2).
    pub fn mul(&self, o: &Self) -> Result<Self, CalcError> {
        let p = self.value.mul(&o.value);
        let d = self.d_with(o);
        Ok(match self.s_max(o) {
            None => Number {
                value: p,
                d,
                s: None,
            },
            Some(s) => Self::inexact(p.trunc(i64::from(s)), d, s),
        })
    }

    pub fn neg(&self) -> Self {
        Number {
            value: self.value.neg(),
            ..self.clone()
        }
    }

    pub fn abs(&self) -> Self {
        Number {
            value: self.value.abs(),
            ..self.clone()
        }
    }

    /// D and S of an inexact operation result: D the larger of the context
    /// and the operands, S `D + extra`, or more if an operand stored more.
    fn ds(&self, o: Option<&Self>, ctx: &Context, extra: u32) -> (u32, u32) {
        let mut d = ctx.min_d().max(self.d);
        let mut s = self.s.unwrap_or(0);
        if let Some(o) = o {
            d = d.max(o.d);
            s = s.max(o.s.unwrap_or(0));
        }
        (d, (d + extra).max(s))
    }

    /// `/`: inexact, the quotient rounded to S = `D + 2` decimals. 🔸 S is
    /// raised to an operand's S when larger (QC27: `Exp(100) / 10^43`).
    pub fn div(&self, o: &Self, ctx: &Context) -> Result<Self, CalcError> {
        if o.is_zero() {
            return Err(CalcError::DivisionByZero);
        }
        let (d, s) = self.ds(Some(o), ctx, EXTRA);
        Ok(Self::inexact(
            self.value.div(&o.value, i64::from(s), true),
            d,
            s,
        ))
    }

    /// `Div(x; y)` = `Floor(x / y)` (§2.2): the quotient follows the division
    /// rule, then the `Floor` rule. A zero divisor is error 15.
    pub fn div_int(&self, o: &Self, ctx: &Context) -> Result<Self, CalcError> {
        Ok(self.div(o, ctx)?.floor())
    }

    /// `Mod(x; y)` = `x − y·⌊x/y⌋` on the stored values, the floor taken on
    /// the exact quotient (§2.2): the sign of `y`, or 0. Inexact if an operand
    /// is, with the S of a sum and the zero snap. `Mod(x; 0)` = `x`.
    pub fn modulo(&self, o: &Self) -> Result<Self, CalcError> {
        if o.is_zero() {
            return Ok(self.clone());
        }
        let (x, y) = (&self.value, &o.value);
        let mut q = x.div(y, 0, false);
        if q.mul(y) != *x && x.is_negative() != y.is_negative() {
            q = q.sub(&Decimal::from_i64(1));
        }
        let r = x.sub(&y.mul(&q));
        let d = self.d_with(o);
        Ok(match self.sum_scale(o) {
            None => Self::exact_value(r),
            Some(s) => Self::snapped(r, d, s),
        })
    }

    /// `^` (§2.1, §2.2). A non-negative integer power of an exact base is
    /// exact; a negative integer power, or a power of an inexact base, is
    /// inexact with S = `D + 2`; a non-integer exponent is decimal-family
    /// transcendental. A result of 10^405 or more gives error 14.
    pub fn pow(&self, o: &Self, ctx: &Context) -> Result<Self, CalcError> {
        let (x, y) = (&self.value, &o.value);
        let (d, s) = self.ds(Some(o), ctx, EXTRA);
        let inexact = |v: Decimal| Ok(Self::inexact(v, d, s));
        let too_big = |v: &Decimal| !v.is_zero() && v.magnitude() > POW_MAX_MAGNITUDE;
        // log10 |x^y|, for the range checks.
        let est = y.to_f64() * x.log10_approx();
        if !y.is_integer() {
            if x.is_negative() {
                return Err(CalcError::OutOfRange);
            }
            if x.is_zero() {
                return if y.is_negative() {
                    Err(CalcError::DivisionByZero)
                } else {
                    inexact(Decimal::zero())
                };
            }
            if est > (POW_MAX_MAGNITUDE + 1) as f64 {
                return Err(CalcError::OutOfRange);
            }
            if est < -f64::from(s + 3) {
                return inexact(Decimal::zero());
            }
            let w = i64::from(s) + est.max(0.0).ceil() as i64 + y.magnitude().max(1) + 12;
            let z = y.mul(&decimal::ln(x, w));
            let r = decimal::exp(&z, i64::from(s)).ok_or(CalcError::OutOfRange)?;
            if too_big(&r) {
                return Err(CalcError::OutOfRange);
            }
            return inexact(r);
        }
        let exact = self.s.is_none() && o.s.is_none() && !y.is_negative();
        let result = |v: Decimal| {
            if exact {
                Ok(Number {
                    value: v,
                    d: self.d_with(o),
                    s: None,
                })
            } else {
                inexact(v.round(i64::from(s)))
            }
        };
        if y.is_zero() {
            return result(Decimal::from_i64(1));
        }
        if x.is_zero() {
            return if y.is_negative() {
                Err(CalcError::DivisionByZero)
            } else {
                result(Decimal::zero())
            };
        }
        if x.abs() == Decimal::from_i64(1) {
            let neg = x.is_negative() && y.is_odd_integer();
            return result(Decimal::from_i64(if neg { -1 } else { 1 }));
        }
        // ponytail: exact powers with more than ~10^6 digits are refused as out
        // of range rather than computed; no vector comes close.
        let power = |n: u64| {
            if (x.digits().0.len() as u64).saturating_mul(n) > 1_000_000 {
                return Err(CalcError::OutOfRange);
            }
            Ok(x.powi(n))
        };
        if !y.is_negative() {
            if est > (POW_MAX_MAGNITUDE + 1) as f64 {
                return Err(CalcError::OutOfRange);
            }
            if est < (POW_MIN_MAGNITUDE - 3) as f64 {
                return result(Decimal::zero());
            }
            let p = power(y.to_u64().ok_or(CalcError::OutOfRange)?)?;
            if too_big(&p) {
                return Err(CalcError::OutOfRange);
            }
            if p.magnitude() < POW_MIN_MAGNITUDE {
                return result(Decimal::zero());
            }
            return result(p);
        }
        // Negative exponent: 1 / x^|y|. A huge power gives 0; an underflowed
        // one is a division by zero (§2.1).
        if est < -f64::from(s + 1) {
            return inexact(Decimal::zero());
        }
        if est > -(POW_MIN_MAGNITUDE - 3) as f64 {
            return Err(CalcError::DivisionByZero);
        }
        let p = power(y.neg().to_u64().ok_or(CalcError::OutOfRange)?)?;
        if p.magnitude() < POW_MIN_MAGNITUDE {
            return Err(CalcError::DivisionByZero);
        }
        inexact(Decimal::from_i64(1).div(&p, i64::from(s), true))
    }

    /// `Sqrt` (decimal family, S = D + 2). Negative: error 14.
    pub fn sqrt(&self, ctx: &Context) -> Result<Self, CalcError> {
        if self.value.is_negative() {
            return Err(CalcError::OutOfRange);
        }
        let (d, s) = self.ds(None, ctx, EXTRA);
        Ok(Self::inexact(
            decimal::sqrt(&self.value, i64::from(s)),
            d,
            s,
        ))
    }

    /// `Exp` (decimal family, S = D + 4). Error 14 at or above 10^1000.
    pub fn exp(&self, ctx: &Context) -> Result<Self, CalcError> {
        let (d, s) = self.ds(None, ctx, EXP_EXTRA);
        let r = decimal::exp(&self.value, i64::from(s)).ok_or(CalcError::OutOfRange)?;
        Ok(Self::inexact(r, d, s))
    }

    /// `Ln` (decimal family, S = D + 3). Zero or negative: error 14.
    pub fn ln(&self, ctx: &Context) -> Result<Self, CalcError> {
        if self.value.is_negative() || self.value.is_zero() {
            return Err(CalcError::OutOfRange);
        }
        let (d, s) = self.ds(None, ctx, LN_EXTRA);
        Ok(Self::inexact(decimal::ln(&self.value, i64::from(s)), d, s))
    }

    /// `Log` (base 10; decimal family, S = D + 5). Zero or negative: error 14.
    pub fn log10(&self, ctx: &Context) -> Result<Self, CalcError> {
        if self.value.is_negative() || self.value.is_zero() {
            return Err(CalcError::OutOfRange);
        }
        let (d, s) = self.ds(None, ctx, LOG_EXTRA);
        let w = i64::from(s) + 12;
        let ln10 = decimal::ln(&Decimal::from_i64(10), w + 4);
        let r = decimal::ln(&self.value, w).div(&ln10, i64::from(s), true);
        Ok(Self::inexact(r, d, s))
    }

    /// `Lg` (base 2; decimal family, S = D + 4). Zero or negative: error 14.
    pub fn log2(&self, ctx: &Context) -> Result<Self, CalcError> {
        if self.value.is_negative() || self.value.is_zero() {
            return Err(CalcError::OutOfRange);
        }
        let (d, s) = self.ds(None, ctx, LG_EXTRA);
        let w = i64::from(s) + 12;
        let ln2 = decimal::ln(&Decimal::from_i64(2), w + 4);
        let r = decimal::ln(&self.value, w).div(&ln2, i64::from(s), true);
        Ok(Self::inexact(r, d, s))
    }

    /// `Pi` (decimal family, S = D + 2).
    pub fn pi(ctx: &Context) -> Self {
        let d = ctx.min_d();
        Self::inexact(decimal::pi(i64::from(d + EXTRA)), d, d + EXTRA)
    }

    /// The binary double family (§2.2): the double result, written with 20
    /// significant digits, then cut to S = D + 2 decimals. A NaN result is
    /// `nan_error`; an infinite one error 14.
    fn double(
        &self,
        ctx: &Context,
        f: fn(f64) -> f64,
        nan_error: CalcError,
    ) -> Result<Self, CalcError> {
        let r = f(self.to_f64());
        if r.is_nan() {
            return Err(nan_error);
        }
        if r.is_infinite() {
            return Err(CalcError::OutOfRange);
        }
        let (d, s) = self.ds(None, ctx, EXTRA);
        let v = sci_to_decimal(&format!("{r:.19e}")).trunc(i64::from(s));
        Ok(Self::inexact(v, d, s))
    }

    pub fn sin(&self, ctx: &Context) -> Result<Self, CalcError> {
        self.double(ctx, f64::sin, CalcError::OutOfRange)
    }

    pub fn cos(&self, ctx: &Context) -> Result<Self, CalcError> {
        self.double(ctx, f64::cos, CalcError::OutOfRange)
    }

    pub fn tan(&self, ctx: &Context) -> Result<Self, CalcError> {
        self.double(ctx, f64::tan, CalcError::OutOfRange)
    }

    /// Outside −1 … 1: error 1218 (`Asin(2)`, §2.2).
    pub fn asin(&self, ctx: &Context) -> Result<Self, CalcError> {
        self.double(ctx, f64::asin, CalcError::Code(1218))
    }

    /// Outside −1 … 1: error 1218, as `Asin`.
    pub fn acos(&self, ctx: &Context) -> Result<Self, CalcError> {
        self.double(ctx, f64::acos, CalcError::Code(1218))
    }

    pub fn atan(&self, ctx: &Context) -> Result<Self, CalcError> {
        self.double(ctx, f64::atan, CalcError::OutOfRange)
    }

    fn with_value(&self, value: Decimal) -> Self {
        let d = if self.s.is_none() {
            self.d.max(exact_d(&value))
        } else {
            self.d
        };
        Number {
            value,
            d,
            s: self.s,
        }
    }

    /// `Round(x; places)`, half away from zero, on the stored value; an
    /// inexact value stays inexact (§2.2). Negative places round to tens etc.
    pub fn round(&self, places: i64) -> Self {
        self.with_value(self.value.round(places))
    }

    /// `Truncate(x; places)`, toward zero, on the value rounded to D (§2.2).
    pub fn truncate(&self, places: i64) -> Self {
        self.with_value(self.visible().trunc(places))
    }

    /// `Int`: `Truncate(x; 0)`.
    pub fn int(&self) -> Self {
        self.truncate(0)
    }

    /// `Floor`: the largest integer not above the value rounded to D (§2.2).
    pub fn floor(&self) -> Self {
        self.with_value(self.visible().floor())
    }

    /// `Ceiling`: the smallest integer not below the value rounded to D.
    pub fn ceiling(&self) -> Self {
        self.neg().floor().neg()
    }

    /// `Factorial(n)` = n! (§2.2): exact. Error 14 for a negative or
    /// non-integer stored value, or a result of 10^405 or more (🔸).
    pub fn factorial(&self) -> Result<Self, CalcError> {
        let n = self.factorial_arg()?;
        Self::falling(n, n)
    }

    /// `Factorial(n; k)` = n!/(n−k)!, the product of the k integers from n
    /// downward (§2.2). Error 14 for n or k negative or non-integer (stored
    /// value), or k greater than n.
    pub fn factorial_k(&self, k: &Self) -> Result<Self, CalcError> {
        let n = self.factorial_arg()?;
        let k = k.factorial_arg()?;
        if k > n {
            return Err(CalcError::OutOfRange);
        }
        Self::falling(n, k)
    }

    fn factorial_arg(&self) -> Result<i64, CalcError> {
        if self.value.is_negative() || !self.value.is_integer() {
            return Err(CalcError::OutOfRange);
        }
        // 🔸 Beyond 1000 the result is out of range anyway.
        self.to_i64()
            .filter(|n| *n <= 1000)
            .ok_or(CalcError::OutOfRange)
    }

    fn falling(n: i64, k: i64) -> Result<Self, CalcError> {
        let mut acc = Decimal::from_i64(1);
        for i in n - k + 1..=n {
            acc = acc.mul(&Decimal::from_i64(i));
            if acc.magnitude() > FACT_MAX_MAGNITUDE {
                return Err(CalcError::OutOfRange);
            }
        }
        Ok(Self::exact_value(acc))
    }

    /// The result of `SetPrecision(expr; n)` (§2.2), with p = `max(16, n)`
    /// (n above 400 as 400). An inexact value is rounded to p decimals and has
    /// D = S = p; evaluate `expr` with [`Context::set_precision`] first. An
    /// exact value stays exact, rounded to p decimals, with D = `max(16, its
    /// decimals)`: the precision does not carry over.
    pub fn set_precision(&self, n: i64) -> Self {
        let p = n.clamp(16, 400) as u32;
        let v = self.value.round(i64::from(p));
        match self.s {
            Some(_) => Self::inexact(v, p, p),
            None => Self::exact_value(v),
        }
    }

    /// The value as shown: an inexact value rounded to D (§2.3 step 1).
    pub fn visible(&self) -> Decimal {
        match self.s {
            Some(_) => self.value.round(i64::from(self.d)),
            None => self.value.clone(),
        }
    }

    /// Numeric comparison (§2.2, §2.9). Exact against exact: exactly. An
    /// inexact `a` against an exact `b`: `a` rounded to
    /// `min(max(16, decimals of b), S of a)`. 🔸 Two inexact values (not
    /// probed): both rounded to `min(larger D, smaller S)`.
    pub fn compare(&self, o: &Self) -> Ordering {
        let k = match (self.s, o.s) {
            (None, None) => return self.value.cmp(&o.value),
            (Some(s), None) => s.min(o.d.max(exact_d(&o.value))),
            (None, Some(s)) => s.min(self.d.max(exact_d(&self.value))),
            (Some(a), Some(b)) => a.min(b).min(self.d_with(o)),
        };
        let r = |n: &Self| match n.s {
            Some(_) => n.value.round(i64::from(k)),
            None => n.value.clone(),
        };
        r(self).cmp(&r(o))
    }

    /// Number → text (§2.3).
    pub fn to_text(&self, locale: &Locale) -> String {
        decimal_to_text(&self.visible(), locale.decimal)
    }
}

/// §2.3 steps 2–4 for an already rounded value.
pub fn decimal_to_text(x: &Decimal, dec: char) -> String {
    if x.is_zero() {
        return "0".to_string();
    }
    let (digits, e) = x.digits();
    let n = digits.len() as i64;
    let point = n + e; // digits before the decimal point (may be <= 0)
    let sign = if x.is_negative() { "-" } else { "" };
    let int_part: String = if e >= 0 {
        format!("{digits}{}", "0".repeat(e as usize))
    } else if point > 0 {
        digits[..point as usize].to_string()
    } else {
        String::new()
    };
    let big_round = int_part.len() >= 10 && int_part.ends_with("000000000");
    let tiny = point <= -9;
    if big_round || tiny {
        let mantissa = if n == 1 {
            format!("{digits}{dec}0")
        } else {
            format!("{}{dec}{}", &digits[..1], &digits[1..])
        };
        let exp = point - 1;
        let es = if exp < 0 { '-' } else { '+' };
        return format!("{sign}{mantissa}E{es}{}", exp.unsigned_abs());
    }
    if e >= 0 {
        return format!("{sign}{int_part}");
    }
    let frac = if point > 0 {
        digits[point as usize..].to_string()
    } else {
        format!("{}{digits}", "0".repeat((-point) as usize))
    };
    format!("{sign}{int_part}{dec}{frac}")
}

fn digit_value(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        '\u{FF10}'..='\u{FF19}' => Some((c as u32 - 0xFF10) as u8),
        _ => None,
    }
}

/// Text → number (§2.4). `Ok(None)` is empty (no digit at all); a value out
/// of the text range is `Err(CalcError::Undefined)` ("?" with error 0). The
/// result is exact, with D = `max(16, decimals written)`.
pub fn text_to_number(text: &str, locale: &Locale) -> Result<Option<Number>, CalcError> {
    // v1.4: the text `?` alone is the invalid number, with error 0.
    if text == "?" {
        return Err(CalcError::Undefined);
    }
    // v1.4: the minus sign U+2212 counts as `-`.
    let text = &text.replace('\u{2212}', "-");
    let parsed = match scientific(text.trim(), locale.decimal) {
        Some(v) => Some((v, 0)),
        None => scan(text, locale.decimal),
    };
    let Some((v, written)) = parsed else {
        return Ok(None);
    };
    if !v.is_zero() && !(TEXT_MIN_MAGNITUDE..TEXT_MAX_MAGNITUDE + 1).contains(&v.magnitude()) {
        return Err(CalcError::Undefined);
    }
    let d = exact_d(&v).max(written);
    Ok(Some(Number {
        value: v,
        d,
        s: None,
    }))
}

/// §2.4 rule 1: `[sign] mantissa (e|E) [sign] digits`, the mantissa being
/// digits, digits DEC digits, DEC digits, or DEC alone (= 0). In en-US a `,`
/// inside the mantissa is skipped (v1.4: `"1,5e2"` = 1500).
fn scientific(t: &str, dec: char) -> Option<Decimal> {
    let skipped;
    let t = match t.find(['e', 'E']) {
        Some(e) if dec == '.' && t[..e].contains(',') => {
            skipped = t[..e].replace(',', "") + &t[e..];
            skipped.as_str()
        }
        _ => t,
    };
    let b = t.as_bytes();
    let mut i = 0;
    let sign = |i: &mut usize| match b.get(*i) {
        Some(b'-') => {
            *i += 1;
            true
        }
        Some(b'+') => {
            *i += 1;
            false
        }
        _ => false,
    };
    let digits = |i: &mut usize| {
        let s = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        &t[s..*i]
    };
    let neg = sign(&mut i);
    let int = digits(&mut i);
    let mut frac = "";
    if dec.is_ascii() && b.get(i) == Some(&(dec as u8)) {
        i += 1;
        frac = digits(&mut i);
        if frac.is_empty() && !int.is_empty() {
            return None; // `5.e1`: not a mantissa form (🔸)
        }
    } else if int.is_empty() {
        return None;
    }
    if !matches!(b.get(i), Some(b'e' | b'E')) {
        return None;
    }
    i += 1;
    let eneg = sign(&mut i);
    let ed = digits(&mut i);
    if ed.is_empty() || i != b.len() {
        return None;
    }
    // Saturate huge exponents: they are out of range anyway.
    let ed = ed.trim_start_matches('0');
    let mut e: i64 = if ed.is_empty() {
        0
    } else {
        ed.parse().unwrap_or(1 << 40)
    };
    if eneg {
        e = -e;
    }
    Some(Decimal::from_digits(
        neg,
        &format!("0{int}{frac}"),
        e - frac.len() as i64,
    ))
}

/// §2.4 rule 2: the character scan. Returns the value and the number of
/// decimals written.
fn scan(t: &str, dec: char) -> Option<(Decimal, u32)> {
    let mut digits = String::new();
    let mut frac_len: u32 = 0;
    let mut seen_dec = false;
    let mut sign: Option<bool> = None; // first + or - before the first digit
    let mut open = false; // a `(` before the first digit
    let mut closed = false; // a `)` after that `(`
    for c in t.chars() {
        if let Some(d) = digit_value(c) {
            digits.push(char::from(b'0' + d));
            if seen_dec {
                frac_len += 1;
            }
        } else if c == dec {
            seen_dec = true;
        } else if digits.is_empty() && (c == '+' || c == '-') {
            sign.get_or_insert(c == '-');
        } else if digits.is_empty() && c == '(' {
            open = true;
        } else if c == ')' && open {
            closed = true;
        }
    }
    if digits.is_empty() {
        return None;
    }
    let v = Decimal::from_digits(sign == Some(true) || closed, &digits, -i64::from(frac_len));
    Some((v, frac_len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notation() {
        let en = Locale::EN_US;
        let t = |s: &str| text_to_number(s, &en).map(|n| n.map(|n| n.to_text(&en)));
        assert_eq!(
            t("5000000000.000000001"),
            Ok(Some("5.000000000000000001E+9".into()))
        );
        assert_eq!(t("0.000000001"), Ok(Some(".000000001".into())));
        assert_eq!(t("-1e-10"), Ok(Some("-1.0E-10".into())));
        assert_eq!(t("1e999999"), Err(CalcError::Undefined));
        assert_eq!(t(".e3"), Ok(Some("0".into())));
        assert_eq!(t("(1)2"), Ok(Some("-12".into())));
        assert_eq!(t("?"), Err(CalcError::Undefined));
        assert_eq!(t("1,5e2"), Ok(Some("1500".into())));
        assert_eq!(t("\u{2212}5"), Ok(Some("-5".into())));
    }

    #[test]
    fn added_functions() {
        let ctx = Context::default();
        let en = Locale::EN_US;
        let n = |v: i64| Number::from_i64(v);
        let third = n(1).div(&n(3), &ctx).unwrap();
        assert_eq!(third.round(20).to_text(&en), ".3333333333333333");
        assert_eq!(third.truncate(2).to_text(&en), ".33");
        assert_eq!(third.neg().floor().to_text(&en), "-1");
        assert_eq!(third.ceiling().to_text(&en), "1");
        assert_eq!(n(-3).ceiling().to_text(&en), "-3");
        assert_eq!(n(10).factorial().unwrap().to_text(&en), "3628800");
        assert_eq!(n(300).factorial(), Err(CalcError::OutOfRange));
        assert_eq!(n(10).factorial_k(&n(3)).unwrap().to_text(&en), "720");
        assert_eq!(n(5).factorial_k(&n(6)), Err(CalcError::OutOfRange));
        assert_eq!(n(-1).factorial(), Err(CalcError::OutOfRange));
        assert_eq!(n(-7).div_int(&n(2), &ctx).unwrap().to_text(&en), "-4");
        assert_eq!(n(-7).modulo(&n(3)).unwrap().to_text(&en), "2");
        assert_eq!(n(8).log2(&ctx).unwrap().to_text(&en), "3");
        assert_eq!(n(1).atan(&ctx).unwrap().to_text(&en), ".7853981633974483");
        assert_eq!(n(2).acos(&ctx), Err(CalcError::Code(1218)));
        assert_eq!(n(0).ln(&ctx), Err(CalcError::OutOfRange));
        assert_eq!(n(1000).log10(&ctx).unwrap().to_text(&en), "3");
        assert_eq!(n(-5).to_i64(), Some(-5));
    }
}
