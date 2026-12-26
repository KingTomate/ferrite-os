use crate::{fs, gfx::*, input::Key, os::*, wm::file_icon};
use alloc::{format, string::{String, ToString}, vec::Vec};
#[derive(Clone)]
enum A { Back, Fwd, Up, Go(String), Item(usize), NewDir, Delete, Empty, Restore }
pub struct Files { path: String, past: Vec<String>, future: Vec<String>, list: Vec<(String, bool, usize)>, sel: Option<usize>, scroll: i32, hits: Hits<A>, seen: u32, rename: Option<TextBox>, search: TextBox, searching: bool, body: Rect }
const ROW: i32 = 36;
impl Files {
    pub fn new(p: &str) -> Files { let p = if os().fs.is_dir(p) { p } else { "/" }; let mut f = Files { path: p.into(), past: Vec::new(), future: Vec::new(), list: Vec::new(), sel: None, scroll: 0, hits: Hits::new(), seen: 0, rename: None, search: TextBox::new("", false, 13), searching: false, body: rect(0, 0, 1, 1) }; f.load(); f }
    fn load(&mut self) {
        self.seen = os().changed;
        while !os().fs.is_dir(&self.path) { self.path = fs::parent(&self.path).into() }
        // The selection follows the file, not the row number.
        let keep = self.sel.and_then(|i| self.list.get(i)).map(|e| e.0.clone());
        let q = self.search.get().to_lowercase();
        self.list = os().fs.list(&self.path).into_iter().filter(|e| e.0.to_lowercase().contains(&q)).collect();
        self.sel = keep.and_then(|k| self.list.iter().position(|e| e.0 == k));
    }
    fn go(&mut self, p: &str) { if p != self.path { self.past.push(core::mem::replace(&mut self.path, p.into())); self.future.clear() } self.reset() }
    fn reset(&mut self) { self.sel = None; self.scroll = 0; self.search.set(""); self.load() }
    fn item(&self) -> Option<String> { self.sel.and_then(|i| self.list.get(i)).map(|e| fs::join(&self.path, &e.0)) }
    fn act(&mut self, a: A) {
        match a {
            A::Back => if let Some(p) = self.past.pop() { self.future.push(core::mem::replace(&mut self.path, p)); self.reset() },
            A::Fwd => if let Some(p) = self.future.pop() { self.past.push(core::mem::replace(&mut self.path, p)); self.reset() },
            A::Up => { let p = fs::parent(&self.path).to_string(); self.go(&p) }
            A::Go(p) => self.go(&p),
            A::Item(i) => self.sel = Some(i),
            A::NewDir => { let p = os().free_name(&self.path, "New folder"); let r = os().fs.mkdir(&p); if os().report(r) { self.load(); self.sel = self.list.iter().position(|e| e.0 == fs::name(&p)); self.menu(2) } }
            A::Delete => self.menu(5),
            A::Empty => { for (n, _, _) in os().fs.list(TRASH) { let r = os().fs.remove(&fs::join(TRASH, &n)); os().report(r); } }
            A::Restore => if let Some(p) = self.item() { let to = os().free_name("/Desktop", fs::name(&p)); let r = os().fs.rename(&p, &to); os().report(r); },
        }
    }
    fn menu(&mut self, a: u32) {
        match (a, self.item()) {
            (1, Some(p)) => if os().fs.is_dir(&p) { self.go(&p) } else { os().open_path(&p) },
            (2, Some(p)) => { let mut t = TextBox::new(fs::name(&p), false, 13); t.select_all(); self.rename = Some(t) }
            (3 | 4, Some(p)) => os().files = Some((alloc::vec![p], a == 4)),
            (5, Some(p)) => os().trash(&p),
            (6, _) => os().paste_files(&self.path.clone()),
            (7, _) => self.act(A::NewDir),
            (8, _) => { let p = os().free_name(&self.path, "New text file.txt"); let r = os().fs.write(&p, b""); os().report(r); }
            (9, _) => os().open(AppId::Terminal, &self.path.clone()),
            (10, Some(p)) => os().open(AppId::Notepad, &p),
            (11, _) => self.act(A::Restore),
            _ => {}
        }
    }
    fn finish(&mut self) {
        if let (Some(t), Some(p)) = (self.rename.take(), self.item()) { let n = t.get(); let n = n.trim(); let r = if n.is_empty() || n.contains('/') { Err("That name isn't allowed.") } else { os().fs.rename(&p, &fs::join(&self.path, n)) }; if os().report(r) { let n = n.to_string(); self.load(); self.sel = self.list.iter().position(|e| e.0 == n) } }
    }
}
impl App for Files {
    fn title(&self) -> String { if self.path == "/" { "This PC".into() } else { fs::name(&self.path).into() } }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        self.hits.0.clear();
        c.fill(rect(0, 0, w, 48), t.panel);
        for (i, (p, a, on)) in [(ic::BACK, A::Back, !self.past.is_empty()), (ic::FWD, A::Fwd, !self.future.is_empty()), (ic::UP, A::Up, self.path != "/")].into_iter().enumerate() { let r = rect(8 + i as i32 * 36, 7, 34, 34); c.icon_button(r, p, on); if on { self.hits.add(r, a); } }
        let sw = (w / 4).min(200);
        let path = format!("This PC{}", self.path.trim_end_matches('/').replace('/', "  >  "));
        let pr = rect(122, 8, w - 122 - sw - 20, 32);
        c.round(pr, 8, t.bg); c.outline(pr, 8, t.line, 255);
        c.label(&path, pr.x + 12, 14, pr.w - 20, 13, false, t.text);
        self.search.field(c, rect(w - sw - 10, 8, sw, 32), self.searching, "Search");
        let side = 170;
        c.fill(rect(0, 48, side, h - 48), t.panel);
        for (i, (n, p)) in [("This PC", "/"), ("Desktop", "/Desktop"), ("Documents", "/Documents"), ("Pictures", "/Pictures"), ("Downloads", "/Downloads"), ("Recycle Bin", TRASH)].into_iter().enumerate() {
            let r = rect(8, 56 + i as i32 * 36, side - 16, 34);
            if self.path == p { c.round(r, 7, t.raised); c.round(rect(r.x, r.y + 9, 3, 16), 1, t.accent) } else if c.hot(r) { c.round(r, 7, t.hover) }
            c.glyph([ic::DISK, ic::HOME, ic::FILE, ic::PIC, ic::FOLDER, ic::TRASH][i], r.x + 12, r.y + 9, 16, 6, t.accent);
            c.text(n, r.x + 38, r.y + 7, 13, self.path == p, t.text);
            self.hits.add(r, A::Go(p.into()));
        }
        let x = side + 12;
        let bin = self.path == TRASH;
        let mut bx = x;
        for (l, a, on) in if bin { [("Empty Recycle Bin", A::Empty, !self.list.is_empty()), ("Restore to Desktop", A::Restore, self.sel.is_some())] } else { [("New folder", A::NewDir, true), ("Delete", A::Delete, self.sel.is_some())] } {
            let bw = width(l, 13, false) + 26;
            let r = rect(bx, 56, bw, 30);
            if on { c.button(r, l, false); self.hits.add(r, a); } else { c.outline(r, 7, t.line, 255); c.center(l, r, 13, false, t.dim) }
            bx += bw + 8;
        }
        let top = 124;
        c.text("Name", x + 44, 96, 12, false, t.dim);
        c.text("Size", w - 100, 96, 12, false, t.dim);
        c.fill(rect(x, 119, w - x - 12, 1), t.line);
        self.body = rect(side, top, w - side, h - top - 26);
        let total = self.list.len() as i32 * ROW;
        self.scroll = self.scroll.lim(0, (total - self.body.h).max(0));
        let (list, sel, scroll, path, b) = (&self.list, self.sel, self.scroll, &self.path, self.body);
        let (hits, rename) = (&mut self.hits, &mut self.rename);
        c.within(b, |c| {
            if list.is_empty() { c.center("This folder is empty", rect(0, 30, b.w, 30), 14, false, t.dim) }
            for (i, (n, d, s)) in list.iter().enumerate() {
                let y = i as i32 * ROW - scroll;
                if y + ROW < 0 || y > b.h { continue }
                let r = rect(8, y, b.w - 20, ROW - 2);
                if sel == Some(i) { c.shape(r, 7, t.accent, t.accent, 60) } else if c.hot(r) { c.round(r, 7, t.panel) }
                file_icon(c, &fs::join(path, n), *d, r.x + 8, y + 4, 26);
                match (sel == Some(i), rename.as_mut()) { (true, Some(tb)) => tb.field(c, rect(r.x + 42, y + 2, b.w - 200, 30), true, ""), _ => c.label(n, r.x + 46, y + 7, b.w - 210, 14, false, t.text) }
                c.text(&if *d { "Folder".to_string() } else { size_text(*s) }, b.w - 100, y + 8, 12, false, t.dim);
                let v = rect(r.x + b.x, y + b.y, r.w, r.h).cut(&b);
                hits.add(v, A::Item(i));
            }
            c.scrollbar(rect(0, 0, b.w, b.h), scroll, total);
        });
        let items = if self.list.len() == 1 { "1 item".to_string() } else { format!("{} items", self.list.len()) };
        let info = if self.path == "/" { format!("{}     {} used of {}", items, size_text(os().fs.used()), size_text(fs::LIMIT)) } else { items };
        c.text(&info, x, h - 23, 12, false, t.dim);
        if os().fs.store != fs::Store::Disk { let m = if os().fs.store == fs::Store::None { "No disk found: files are lost when you turn off" } else { "This disk holds other data: files are not being saved" }; let l = width(m, 12, true); c.text(m, w - l - 14, h - 23, 12, true, t.accent); }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        match e {
            Ev::Down(x, y, b, n) => {
                if self.rename.is_some() { self.finish(); self.load() }
                self.searching = self.search_area(x, y);
                if self.searching { return self.search.mouse(e) }
                let hit = self.hits.at(x, y);
                match (hit, b) {
                    (Some(A::Item(i)), 0) => { self.sel = Some(i); if n == 2 { self.menu(1) } }
                    (Some(A::Item(i)), _) => { self.sel = Some(i); let v: &[(&str, u32)] = if self.path == TRASH { &[("Restore to Desktop", 11), ("Delete forever", 5)] } else if self.list[i].1 { &[("Open", 1), ("Rename", 2), ("Copy", 3), ("Cut", 4), ("Delete", 5)] } else { &[("Open", 1), ("Open in Notepad", 10), ("Rename", 2), ("Copy", 3), ("Cut", 4), ("Delete", 5)] }; os().asks.push(Ask::Menu(x, y, v.iter().map(|v| (v.0.into(), v.1)).collect())) }
                    (Some(a), 0) => { self.act(a); self.load() }
                    (None, b) if self.body.has(x, y) => { self.sel = None; if b == 1 && self.path != TRASH { os().asks.push(Ask::Menu(x, y, [("New folder", 7), ("New text file", 8), ("Paste", 6), ("Open Terminal here", 9)].iter().map(|v| (v.0.into(), v.1)).collect())) } }
                    _ => {}
                }
            }
            Ev::Menu(a) => { self.menu(a); if self.rename.is_none() { self.load() } }
            Ev::Wheel(d) => self.scroll += d * ROW * 2,
            Ev::Key(k) => {
                if let Some(t) = &mut self.rename { match k.key { Key::Enter => { self.finish(); self.load() } Key::Esc => self.rename = None, _ => { t.key(k); } } return }
                if self.searching { if k.key == Key::Esc { self.search.set(""); self.searching = false } else { self.search.key(k); } self.sel = None; return self.load() }
                match k.key {
                    Key::Down => self.sel = Some(self.sel.map_or(0, |s| (s + 1).min(self.list.len().saturating_sub(1)))),
                    Key::Up => self.sel = Some(self.sel.unwrap_or(0).saturating_sub(1)),
                    Key::Enter => self.menu(1), Key::Back => self.act(A::Up), Key::Delete => { self.menu(5); self.load() } Key::F(2) => self.menu(2), Key::F(5) => self.load(),
                    Key::Left if k.alt => self.act(A::Back), Key::Right if k.alt => self.act(A::Fwd),
                    Key::Char('c') if k.ctrl => self.menu(3), Key::Char('x') if k.ctrl => self.menu(4), Key::Char('v') if k.ctrl => { self.menu(6); self.load() } Key::Char('f') if k.ctrl => self.searching = true,
                    Key::Char(ch) if !k.ctrl => if let Some(i) = self.list.iter().position(|e| e.0.to_lowercase().starts_with(ch.to_ascii_lowercase())) { self.sel = Some(i) },
                    _ => {}
                }
                if self.list.is_empty() { self.sel = None }
                if let Some(s) = self.sel { let y = s as i32 * ROW; self.scroll = self.scroll.lim((y + ROW - self.body.h).max(0), y) }
            }
            _ => {}
        }
    }
    fn tick(&mut self) -> bool { if self.seen != os().changed && self.rename.is_none() { self.load(); true } else { false } }
}
impl Files { fn search_area(&self, x: i32, y: i32) -> bool { y > 6 && y < 42 && x > self.body.x + self.body.w - ((self.body.x + self.body.w) / 4).min(200) - 10 } }
