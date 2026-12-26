use crate::{gfx::*, input::Key, os::*};
use alloc::string::{String, ToString};
use ferrite_core::calc;
pub struct Calculator { expr: String, result: String, done: bool, hits: Hits<&'static str> }
const KEYS: [[&str; 4]; 6] = [["C", "(", ")", "←"], ["√", "^", "%", "÷"], ["7", "8", "9", "×"], ["4", "5", "6", "−"], ["1", "2", "3", "+"], ["0", ",", "00", "="]];
impl Calculator {
    pub fn new() -> Self { Calculator { expr: String::new(), result: "0".into(), done: false, hits: Hits::new() } }
    fn press(&mut self, k: &str) {
        match k {
            "C" => { self.expr.clear(); self.result = "0".into(); self.done = false; return }
            "←" => { self.expr.pop(); self.done = false }
            "=" => { match calc::eval(&self.expr) { Ok(v) => { self.result = calc::show(v).replace('.', ","); self.done = true } Err(e) => if !self.expr.is_empty() { self.result = e.into() } } return }
            k => { if self.done { self.expr = if "+−×÷^%".contains(k) { self.result.clone() } else { String::new() }; self.done = false } if self.expr.chars().count() < 60 { self.expr.push_str(k) } }
        }
        self.result = if self.expr.is_empty() { "0".into() } else { calc::eval(&self.expr).map(|v| calc::show(v).replace('.', ",")).unwrap_or(self.result.clone()) };
    }
}
impl App for Calculator {
    fn title(&self) -> String { "Calculator".into() }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        self.hits.0.clear();
        let e = if self.done { self.expr.clone() + " =" } else { self.expr.clone() };
        let ew = width(&e, 16, false);
        c.within(rect(14, 10, w - 28, 26), |c| { c.text(&e, w - 34 - ew, 0, 16, false, t.dim); });
        let size = if width(&self.result, 38, false) < w - 30 { 38 } else if width(&self.result, 24, false) < w - 30 { 24 } else { 16 };
        let rw = width(&self.result, size, false);
        c.text(&self.result, w - 20 - rw, 40 + (57 - size * 3 / 2) / 2, size, false, t.text);
        let (kw, kh) = ((w - 22) / 4, (h - 118) / 6);
        for (y, row) in KEYS.iter().enumerate() { for (x, k) in row.iter().enumerate() {
            let r = rect(12 + x as i32 * kw, 108 + y as i32 * kh, kw - 5, kh - 5);
            let num = k.as_bytes()[0].is_ascii_digit() || *k == ",";
            let base = if *k == "=" { t.accent } else if num { t.raised } else { t.panel };
            c.round(r, 8, if c.hot(r) { mix(base, if t.dark { 0xFFFFFF } else { 0 }, 22) } else { base });
            c.center(k, r, 18, *k == "=", if *k == "=" { t.on_accent } else { t.text });
            self.hits.add(r, k);
        } }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        match e {
            Ev::Down(x, y, 0, _) => if let Some(k) = self.hits.at(x, y) { self.press(k) },
            Ev::Key(k) => match k.key {
                Key::Char('c') if k.ctrl => os().clip = self.result.clone(),
                Key::Enter | Key::Char('=') => self.press("="), Key::Back => self.press("←"), Key::Esc | Key::Delete => self.press("C"),
                Key::Char(c) => { let s = match c { '*' | 'x' => "×".to_string(), '/' | ':' => "÷".into(), '-' => "−".into(), '.' => ",".into(), c => c.to_string() }; if "0123456789,()+−×÷^%".contains(&s) { self.press(&s) } }
                _ => {}
            },
            _ => {}
        }
    }
}
