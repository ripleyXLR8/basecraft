//! Exact signed decimals (`±mag × 10^exp`) and the transcendental kernels.

use crate::biguint::BigUint;
use std::cmp::Ordering;

/// An exact decimal. Invariant: `mag` has no trailing decimal zero, and zero is
/// `{neg: false, mag: 0, exp: 0}` (so there is no negative zero).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    neg: bool,
    mag: BigUint,
    exp: i64,
}

impl Decimal {
    pub fn zero() -> Self {
        Decimal {
            neg: false,
            mag: BigUint::zero(),
            exp: 0,
        }
    }

    pub fn from_i64(v: i64) -> Self {
        Self::new(v < 0, BigUint::from_u64(v.unsigned_abs()), 0)
    }

    pub(crate) fn new(neg: bool, mag: BigUint, exp: i64) -> Self {
        if mag.is_zero() {
            return Self::zero();
        }
        let tz = mag.trailing_zeros();
        let mag = if tz > 0 { mag.divmod_pow10(tz).0 } else { mag };
        Decimal {
            neg,
            mag,
            exp: exp + tz as i64,
        }
    }

    /// `±digits × 10^exp` from ASCII digits (other characters are not allowed).
    pub fn from_digits(neg: bool, digits: &str, exp: i64) -> Self {
        Self::new(neg, BigUint::from_digits(digits), exp)
    }

    pub fn is_zero(&self) -> bool {
        self.mag.is_zero()
    }

    pub fn is_negative(&self) -> bool {
        self.neg
    }

    pub fn is_integer(&self) -> bool {
        self.exp >= 0
    }

    /// Significant digits (no leading or trailing zero; `"0"` for zero) and the
    /// exponent of the last one: the value is `±digits × 10^exp`.
    pub fn digits(&self) -> (String, i64) {
        (self.mag.to_digits(), self.exp)
    }

    /// `m` such that `10^(m-1) <= |x| < 10^m` (0 for zero).
    pub(crate) fn magnitude(&self) -> i64 {
        if self.is_zero() {
            0
        } else {
            self.mag.num_digits() as i64 + self.exp
        }
    }

    /// Approximate log10(|x|) (−∞ for zero).
    pub(crate) fn log10_approx(&self) -> f64 {
        if self.is_zero() {
            return f64::NEG_INFINITY;
        }
        let d = self.mag.to_digits();
        let lead = &d[..d.len().min(17)];
        let v: f64 = lead.parse().unwrap_or(1.0);
        v.log10() + (d.len() - lead.len()) as f64 + self.exp as f64
    }

    /// Approximate value (may be ±∞).
    pub(crate) fn to_f64(&self) -> f64 {
        let v = 10f64.powf(self.log10_approx());
        if self.neg { -v } else { v }
    }

    pub fn neg(&self) -> Self {
        Self::new(!self.neg, self.mag.clone(), self.exp)
    }

    pub fn abs(&self) -> Self {
        Self::new(false, self.mag.clone(), self.exp)
    }

    /// Both magnitudes scaled to the smaller exponent.
    fn aligned(&self, o: &Self) -> (BigUint, BigUint, i64) {
        let e = self.exp.min(o.exp);
        (
            self.mag.mul_pow10((self.exp - e) as u64),
            o.mag.mul_pow10((o.exp - e) as u64),
            e,
        )
    }

    pub fn add(&self, o: &Self) -> Self {
        if self.is_zero() {
            return o.clone();
        }
        if o.is_zero() {
            return self.clone();
        }
        let (a, b, e) = self.aligned(o);
        if self.neg == o.neg {
            return Self::new(self.neg, a.add(&b), e);
        }
        match a.cmp(&b) {
            Ordering::Less => Self::new(o.neg, b.sub(&a), e),
            _ => Self::new(self.neg, a.sub(&b), e),
        }
    }

    pub fn sub(&self, o: &Self) -> Self {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &Self) -> Self {
        Self::new(self.neg != o.neg, self.mag.mul(&o.mag), self.exp + o.exp)
    }

    /// Rounds to `d` digits after the decimal point, half away from zero.
    pub fn round(&self, d: i64) -> Self {
        self.drop_digits(d, true)
    }

    /// Truncates (toward zero) to `d` digits after the decimal point.
    pub fn trunc(&self, d: i64) -> Self {
        self.drop_digits(d, false)
    }

    /// The integer part, if it fits in an `i64`.
    pub fn to_i64(&self) -> Option<i64> {
        let (digits, e) = self.trunc(0).digits();
        let zeros = usize::try_from(e).ok().filter(|e| *e < 19)?;
        let sign = if self.is_negative() { "-" } else { "" };
        format!("{sign}{digits}{}", "0".repeat(zeros)).parse().ok()
    }

    /// The largest integer not above the value.
    pub fn floor(&self) -> Self {
        let t = self.trunc(0);
        if self.neg && t != *self {
            t.sub(&Self::from_i64(1))
        } else {
            t
        }
    }

    fn drop_digits(&self, d: i64, round: bool) -> Self {
        if self.exp >= -d {
            return self.clone();
        }
        let k = (-d - self.exp) as u64;
        if k > self.mag.num_digits() + 1 {
            return Self::zero();
        }
        let (mut q, r) = self.mag.divmod_pow10(k);
        if round && r.mul_small(2) >= BigUint::pow10(k) {
            q = q.add(&BigUint::from_u64(1));
        }
        Self::new(self.neg, q, -d)
    }

    /// `self / o` rounded (half away from zero) or truncated to `d` decimals.
    /// `o` must be non-zero.
    pub(crate) fn div(&self, o: &Self, d: i64, round: bool) -> Self {
        let s = self.exp - o.exp + d;
        let (num, den) = if s >= 0 {
            (self.mag.mul_pow10(s as u64), o.mag.clone())
        } else {
            (self.mag.clone(), o.mag.mul_pow10((-s) as u64))
        };
        let (mut q, r) = num.divmod(&den);
        if round && r.mul_small(2) >= den {
            q = q.add(&BigUint::from_u64(1));
        }
        Self::new(self.neg != o.neg, q, -d)
    }

    /// Exact integer power, `n >= 0`.
    pub(crate) fn powi(&self, mut n: u64) -> Self {
        let mut base = self.clone();
        let mut acc = Self::from_i64(1);
        while n > 0 {
            if n & 1 == 1 {
                acc = acc.mul(&base);
            }
            n >>= 1;
            if n > 0 {
                base = base.mul(&base);
            }
        }
        acc
    }

    /// Integer part as u64 if it fits (for exponents).
    pub(crate) fn to_u64(&self) -> Option<u64> {
        if !self.is_integer() || self.neg {
            return None;
        }
        self.mag
            .to_digits()
            .parse::<u64>()
            .ok()?
            .checked_mul(10u64.checked_pow(self.exp as u32)?)
    }

    pub(crate) fn is_odd_integer(&self) -> bool {
        self.exp == 0 && self.mag.is_odd()
    }
}

impl Ord for Decimal {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => return Ordering::Greater,
            (true, false) => return Ordering::Less,
            _ => {}
        }
        let (a, b, _) = self.aligned(o);
        if self.neg { b.cmp(&a) } else { a.cmp(&b) }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

// ---------------------------------------------------------------------------
// Transcendental kernels. Each takes the number of decimals `d` of the result
// and returns it rounded half away from zero to `d` decimals (up to the
// impossibility of deciding a tie from a finite expansion, which the guard
// digits make vanishingly unlikely).
// ---------------------------------------------------------------------------

const GUARD: i64 = 12;

/// sqrt(x) for x >= 0, correctly rounded to `d` decimals.
pub(crate) fn sqrt(x: &Decimal, d: i64) -> Decimal {
    // N = floor(x · 10^(2d+2)), r = floor(sqrt(N)) = floor(sqrt(x) · 10^(d+1)).
    let n = x.trunc(2 * d + 2);
    let shift = n.exp + 2 * d + 2;
    let big = n.mag.mul_pow10(shift as u64);
    Decimal::new(false, big.isqrt(), -(d + 1)).round(d)
}

/// pi rounded to `d` decimals (Machin's formula).
pub(crate) fn pi(d: i64) -> Decimal {
    let w = d + GUARD;
    let atan_inv = |n: i64| {
        let n2 = Decimal::from_i64(n * n);
        let mut power = Decimal::from_i64(1).div(&Decimal::from_i64(n), w, false);
        let mut sum = Decimal::zero();
        let mut k = 0i64;
        while !power.is_zero() {
            let term = power.div(&Decimal::from_i64(2 * k + 1), w, false);
            sum = if k % 2 == 0 {
                sum.add(&term)
            } else {
                sum.sub(&term)
            };
            power = power.div(&n2, w, false);
            k += 1;
        }
        sum
    };
    let p = atan_inv(5)
        .mul(&Decimal::from_i64(16))
        .sub(&atan_inv(239).mul(&Decimal::from_i64(4)));
    p.round(d)
}

/// e^x rounded to `d` decimals; `None` when the result is >= 10^1000.
pub(crate) fn exp(x: &Decimal, d: i64) -> Option<Decimal> {
    let xf = x.to_f64();
    if xf > 2303.0 {
        return None;
    }
    if xf < -((d + 10) as f64) * std::f64::consts::LN_10 {
        return Some(Decimal::zero());
    }
    if x.is_negative() {
        let e = exp_pos(&x.abs(), d + GUARD);
        return Some(Decimal::from_i64(1).div(&e, d, true));
    }
    Some(exp_pos(x, d))
}

/// e^x for x >= 0, to `d` decimals.
fn exp_pos(x: &Decimal, d: i64) -> Decimal {
    let xf = x.to_f64();
    let int_digits = (xf / std::f64::consts::LN_10).ceil() as i64 + 1;
    // Halve the argument s times so that x / 2^s < 2^-10.
    let s = if xf > 1.0 {
        xf.log2().ceil() as i64 + 10
    } else {
        10
    };
    let w = d + int_digits + s / 3 + GUARD;
    let r = x.div(&Decimal::from_i64(2).powi(s as u64), w, false);
    let mut sum = Decimal::from_i64(1);
    let mut term = Decimal::from_i64(1);
    let mut k = 1i64;
    loop {
        term = term.mul(&r).div(&Decimal::from_i64(k), w, false);
        if term.is_zero() {
            break;
        }
        sum = sum.add(&term);
        k += 1;
    }
    for _ in 0..s {
        sum = sum.mul(&sum).trunc(w);
    }
    sum.round(d)
}

/// ln(x) for x > 0, to `d` decimals.
pub(crate) fn ln(x: &Decimal, d: i64) -> Decimal {
    // x = m · 10^k with m in [0.1, 1): ln x = ln m + k · ln 10.
    let k = x.magnitude();
    let m = Decimal::new(false, x.mag.clone(), x.exp - k);
    let kd = Decimal::from_i64(k);
    let k_digits = k.unsigned_abs().checked_ilog10().unwrap_or(0) as i64 + 1;
    let ln10 = ln_near_one(&Decimal::from_i64(10), d + k_digits + GUARD);
    ln_near_one(&m, d + GUARD).add(&kd.mul(&ln10)).round(d)
}

/// ln(x) for x in [0.1, 10] by Newton's method on e^y.
fn ln_near_one(x: &Decimal, d: i64) -> Decimal {
    let w = d + GUARD;
    let mut y = Decimal::from_digits(false, "0", 0);
    let guess = x.to_f64().ln();
    if guess.is_finite() && guess != 0.0 {
        let s = format!("{:.15e}", guess.abs());
        if let Some((mant, e)) = s.split_once('e') {
            let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
            let e: i64 = e.parse().unwrap_or(0);
            y = Decimal::from_digits(guess < 0.0, &digits, e - 15);
        }
    }
    let one = Decimal::from_i64(1);
    for _ in 0..64 {
        // y ← y + x·e^(−y) − 1
        let e = exp(&y.neg(), w).unwrap_or_else(Decimal::zero);
        let delta = x.mul(&e).trunc(w).sub(&one);
        y = y.add(&delta);
        if delta.magnitude() < -(w - 3) || delta.is_zero() {
            break;
        }
    }
    y.round(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        Decimal::from_digits(false, &format!("{int}{frac}"), -(frac.len() as i64))
    }

    fn text(x: &Decimal) -> String {
        let (d, e) = x.digits();
        if e >= 0 {
            return format!("{d}{}", "0".repeat(e as usize));
        }
        let e = (-e) as usize;
        let d = format!("{}{d}", "0".repeat((e + 1).saturating_sub(d.len())));
        format!("{}.{}", &d[..d.len() - e], &d[d.len() - e..])
    }

    #[test]
    fn kernels() {
        assert_eq!(
            text(&sqrt(&dec("2"), 30)),
            "1.41421356237309504880168872421"
        );
        assert_eq!(text(&pi(30)), "3.14159265358979323846264338328");
        assert_eq!(
            text(&exp(&dec("1"), 30).unwrap_or_else(Decimal::zero)),
            "2.718281828459045235360287471353"
        );
        assert_eq!(text(&ln(&dec("2"), 30)), "0.693147180559945309417232121458");
        assert_eq!(text(&ln(&dec("1000"), 20)), "6.90775527898213705205");
        assert_eq!(
            text(&exp(&dec("1").neg(), 20).unwrap_or_else(Decimal::zero)),
            "0.3678794411714423216"
        );
    }

    #[test]
    fn four_hundred_digits() {
        let d = 400;
        // sqrt: r² within one unit of the last place of 2.
        let r = sqrt(&dec("2"), d);
        let err = r.mul(&r).sub(&dec("2")).abs();
        assert!(
            err < Decimal::from_digits(false, "3", -d),
            "sqrt(2)^2 - 2 = {err:?}"
        );
        // pi: stable when computed with more digits, and the known prefix.
        let p = pi(d);
        assert_eq!(pi(d + 20).round(d), p);
        assert!(text(&p).starts_with("3.14159265358979323846264338327950288419716939937510"));
        // e: against the plain series sum 1/k! (no argument reduction).
        let w = d + 20;
        let (mut sum, mut term, mut k) = (Decimal::from_i64(1), Decimal::from_i64(1), 1);
        while !term.is_zero() {
            term = term.div(&Decimal::from_i64(k), w, false);
            sum = sum.add(&term);
            k += 1;
        }
        assert_eq!(exp(&dec("1"), d), Some(sum.round(d)));
        // ln and exp are inverse.
        let l = ln(&dec("3"), d + 10);
        assert_eq!(exp(&l, d), Some(dec("3")));
    }
}
