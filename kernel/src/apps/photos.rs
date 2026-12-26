use crate::{fs, gfx::*, input::Key, os::*};
use alloc::{format, string::{String, ToString}, vec::Vec};
use ferrite_core::img::{self, Image};
pub struct Photos { list: Vec<String>, at: usize, full: Option<Image>, shown: Option<Image>, view: (i32, i32), hits: Hits<u8> }
fn pics(d: &str) -> Vec<String> { os().fs.list(d).into_iter().filter(|e| { let l = e.0.to_lowercase(); !e.1 && (l.ends_with(".png") || l.ends_with(".jpg") || l.ends_with(".jpeg")) }).map(|e| fs::join(d, &e.0)).collect() }
impl Photos {
    pub fn new(p: &str) -> Photos {
        let list = pics(if p.is_empty() { "/Pictures" } else { fs::parent(p) });
        let mut v = Photos { at: list.iter().position(|q| q == p).unwrap_or(0), list, full: None, shown: None, view: (0, 0), hits: Hits::new() };
        v.load();
        v
    }
    fn load(&mut self) { self.shown = None; self.full = self.list.get(self.at).and_then(|p| os().fs.read(p)).and_then(img::decode) }
    fn act(&mut self, a: u8) {
        let n = self.list.len();
        if n == 0 { return }
        match a { 0 => self.at = (self.at + n - 1) % n, 1 => self.at = (self.at + 1) % n, 2 => return os().open(AppId::Paint, &self.list[self.at].clone()), _ => { let p = self.list.remove(self.at); os().trash(&p); self.at = self.at.min(self.list.len().saturating_sub(1)) } }
        self.load();
    }
}
impl App for Photos {
    fn title(&self) -> String { self.list.get(self.at).map_or("Photos".to_string(), |p| format!("{} - Photos", fs::name(p))) }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        self.hits.0.clear();
        if self.list.is_empty() { c.center("No pictures yet", rect(0, h / 2 - 40, w, 30), 18, true, t.text); c.center("Drawings you save in Paint show up here.", rect(0, h / 2 - 6, w, 26), 14, false, t.dim); return }
        let area = (w - 24, h - 72);
        if let Some(f) = &self.full {
            if self.shown.is_none() || self.view != area {
                let (fw, fh) = (f.w as i32, f.h as i32);
                let (mut sw, mut sh) = (fw, fh);
                if sw > area.0 { sh = (sh * area.0 / sw).max(1); sw = area.0 }
                if sh > area.1 { sw = (sw * area.1 / sh).max(1); sh = area.1 }
                self.shown = Some(f.scaled(sw.max(1) as usize, sh.max(1) as usize));
                self.view = area;
            }
            let s = self.shown.as_ref().unwrap();
            c.image(&s.px, s.w as i32, s.h as i32, (w - s.w as i32) / 2, 10 + (area.1 - s.h as i32) / 2);
        } else { c.center("This picture can't be shown.", rect(0, h / 2 - 30, w, 30), 14, false, t.dim) }
        c.fill(rect(0, h - 50, w, 50), t.panel);
        let info = self.full.as_ref().map_or(String::new(), |f| format!("{} of {}     {} x {}", self.at + 1, self.list.len(), f.w, f.h));
        c.text(&info, 14, h - 34, 12, false, t.dim);
        for (i, (p, a)) in [(ic::BACK, 0), (ic::FWD, 1)].into_iter().enumerate() { let r = rect(w / 2 - 40 + i as i32 * 42, h - 43, 38, 36); c.icon_button(r, p, true); self.hits.add(r, a); }
        let r = rect(w - 150, h - 41, 90, 32); c.button(r, "Edit", false); self.hits.add(r, 2);
        let r = rect(w - 50, h - 43, 38, 36); c.icon_button(r, ic::TRASH, true); self.hits.add(r, 3);
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) { match e { Ev::Down(x, y, 0, _) => if let Some(a) = self.hits.at(x, y) { self.act(a) }, Ev::Key(k) => match k.key { Key::Left => self.act(0), Key::Right => self.act(1), Key::Delete => self.act(3), _ => {} }, _ => {} } }
}
