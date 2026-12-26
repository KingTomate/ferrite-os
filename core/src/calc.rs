//! Expression evaluator for the Calculator and the Terminal.
use alloc::{format, string::{String, ToString}};
struct P<'a> { s: &'a [u8], i: usize, depth: u32 }
type R = Result<f64, &'static str>;
pub fn sqrt(v: f64) -> f64 { if v <= 0.0 { return 0.0 } let mut x = f64::from_bits((v.to_bits() >> 1) + (1023u64 << 51)); for _ in 0..6 { x = 0.5 * (x + v / x) } x }
fn powi(b: f64, e: f64) -> R {
    if e == 0.5 { return if b < 0.0 { Err("Not a real number") } else { Ok(sqrt(b)) } }
    let n = e as i64;
    if n as f64 != e || n.abs() > 10000 { return Err("Only whole exponents") }
    let (mut r, mut x, mut k) = (1.0, b, n.unsigned_abs());
    while k > 0 { if k & 1 == 1 { r *= x } x *= x; k >>= 1 }
    if n < 0 { if r == 0.0 { Err("Can't divide by zero") } else { Ok(1.0 / r) } } else { Ok(r) }
}
impl P<'_> {
    fn peek(&mut self) -> u8 { while self.s.get(self.i) == Some(&b' ') { self.i += 1 } self.s.get(self.i).copied().unwrap_or(0) }
    fn sum(&mut self) -> R { let mut v = self.product()?; loop { match self.peek() { b'+' => { self.i += 1; v += self.product()? } b'-' => { self.i += 1; v -= self.product()? } _ => return Ok(v) } } }
    fn product(&mut self) -> R { let mut v = self.unary()?; loop { match self.peek() { b'*' => { self.i += 1; v *= self.unary()? } b'/' => { self.i += 1; let d = self.unary()?; if d == 0.0 { return Err("Can't divide by zero") } v /= d } b'(' | b'r' => v *= self.unary()?, _ => return Ok(v) } } }
    fn unary(&mut self) -> R {
        self.depth += 1;
        if self.depth > 100 { return Err("Too complex") }
        let r = match self.peek() { b'-' => { self.i += 1; Ok(-self.unary()?) } b'+' => { self.i += 1; self.unary() } b'r' => { self.i += 1; let v = self.unary()?; if v < 0.0 { Err("Not a real number") } else { Ok(sqrt(v)) } } _ => self.power() };
        self.depth -= 1;
        r
    }
    fn power(&mut self) -> R { let mut b = self.atom()?; while self.peek() == b'%' { self.i += 1; b /= 100.0 } if self.peek() == b'^' { self.i += 1; let e = self.unary()?; return powi(b, e) } Ok(b) }
    fn atom(&mut self) -> R {
        if self.peek() == b'(' { self.i += 1; let v = self.sum()?; if self.peek() != b')' { return Err("Missing )") } self.i += 1; return Ok(v) }
        let a = self.i;
        while matches!(self.s.get(self.i), Some(b'0'..=b'9' | b'.')) { self.i += 1 }
        core::str::from_utf8(&self.s[a..self.i]).ok().and_then(|t| t.parse().ok()).ok_or("Check the input")
    }
}
/// Accepts `+ - * / ^ % ( ) √`, with `×`, `÷`, `−` and decimal commas as alternatives.
pub fn eval(s: &str) -> R {
    let t: String = s.chars().map(|c| match c { '×' => '*', '÷' | ':' => '/', '−' => '-', ',' => '.', '√' => 'r', c => c }).collect();
    let mut p = P { s: t.as_bytes(), i: 0, depth: 0 };
    let v = p.sum()?;
    if p.peek() != 0 { return Err("Check the input") }
    if !v.is_finite() { return Err("Too large") }
    Ok(v)
}
pub fn show(v: f64) -> String {
    let a = v.abs();
    if a != 0.0 && !(1e-9..1e15).contains(&a) { return format!("{v:.8e}") }
    let mut digits = 12i32;
    let mut b = a;
    while b >= 10.0 && digits > 0 { b /= 10.0; digits -= 1 }
    let s = format!("{:.*}", digits as usize, v);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn math() {
        for (a, b) in [("2+3*4", "14"), ("(2+3)×4", "20"), ("0,1+0,2", "0.3"), ("-2^2", "-4"), ("2^-1", "0.5"), ("√(16)+1", "5"), ("200*10%", "20"), ("1/3", "0.333333333333"), ("7-10", "-3"), ("2(3)", "6"), ("100000*3", "300000")] { assert_eq!(show(eval(a).unwrap()), b, "{a}") }
        for a in ["1/0", "2+", "(1", "abc", "", "√(-1)", "9^9999"] { assert!(eval(a).is_err(), "{a}") }
    } }
