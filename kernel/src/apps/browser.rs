//! The web browser: fetches pages, applies CSS, draws text, images and simple forms. No JavaScript.
use crate::{arch, gfx::*, input::Key, net, os::*};
use alloc::{collections::BTreeMap, format, string::{String, ToString}, vec::Vec};
use ferrite_core::{html::{self, Doc, Env, Face, FieldKind, Kind, Page, Sheet}, img::{self, Image}};

const TOP: i32 = 50;
const FIND: &str = "https://html.duckduckgo.com/html/";
const HOME: &str = include_str!("home.html");
#[derive(Clone, Copy)]
enum A { Back, Fwd, Reload, Home, Mark }
struct Pic { w: i32, h: i32, img: Option<Image> }
pub struct Browser {
    url: String, addr: TextBox, on_addr: bool, job: Option<net::JobRef>, push: bool, doc: Option<Doc>, css: Sheet, page: Page, pics: BTreeMap<String, Pic>, loads: Vec<(String, net::JobRef, bool)>, queue: Vec<String>,
    past: Vec<(String, i32)>, future: Vec<(String, i32)>, scroll: i32, goal: Option<i32>, width: i32, height: i32, title: String, secure: bool, hits: Hits<A>, over: u32, edit: Option<(usize, TextBox)>, values: BTreeMap<usize, String>, relay: u64, stale: bool, spin: u64,
}
struct Measure<'a>(&'a BTreeMap<String, Pic>, &'a str);
impl Env for Measure<'_> {
    fn advance(&mut self, c: char, f: &Face) -> i32 { if f.mono { mono_cell(f.size) } else { os().font.get(c, f.size, f.bold).advance } }
    fn image(&self, s: &str) -> Option<(i32, i32)> { self.0.get(&net::absolute(self.1, s)).filter(|p| p.w > 0).map(|p| (p.w, p.h)) }
}
fn encode(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect() }
fn decode(s: &str) -> String { let b = s.as_bytes(); let (mut o, mut i) = (Vec::new(), 0); while i < b.len() { if b[i] == b'%' && i + 2 < b.len() { if let Some(v) = core::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue } } o.push(b[i]); i += 1 } String::from_utf8_lossy(&o).to_string() }
fn text_of(d: &[u8]) -> String { match core::str::from_utf8(d) { Ok(s) => s.into(), Err(e) if e.error_len().is_none() => String::from_utf8_lossy(d).to_string(), Err(_) => { let s = String::from_utf8_lossy(d); if s.matches('\u{FFFD}').count() < 20 { s.to_string() } else { d.iter().map(|b| *b as char).collect() } } } }

impl Browser {
    pub fn new(arg: &str) -> Browser {
        let mut b = Browser { url: String::new(), addr: TextBox::new("", false, 14), on_addr: arg.is_empty(), job: None, push: false, doc: None, css: Sheet::default(), page: Page::default(), pics: BTreeMap::new(), loads: Vec::new(), queue: Vec::new(), past: Vec::new(), future: Vec::new(), scroll: 0, goal: None,
            width: 980, height: 600, title: "New tab".into(), secure: false, hits: Hits::new(), over: 0, edit: None, values: BTreeMap::new(), relay: 0, stale: false, spin: 0 };
        if arg.is_empty() { b.go("about:home", false) } else { b.enter(arg) }
        b
    }
    /// Interprets what was typed: an address, a file or a search.
    fn enter(&mut self, s: &str) {
        let s = s.trim();
        if s.is_empty() { return }
        let u = if s.contains("://") || s.starts_with("about:") || (s.starts_with('/') && os().fs.exists(s)) { s.to_string() }
            else if s.contains('.') && !s.contains(' ') && !s.ends_with('.') { format!("https://{s}") } else { format!("{FIND}?q={}", encode(s)) };
        self.go(&u, true);
    }
    fn stop(&mut self) { for j in self.job.take().iter().chain(self.loads.iter().map(|l| &l.1)) { j.borrow_mut().cancel = true } self.loads.clear(); self.queue.clear() }
    fn go(&mut self, u: &str, push: bool) {
        // Search results point at a redirect page; go straight to the target.
        let u = match u.find("duckduckgo.com/l/?uddg=") { Some(i) => decode(u[i + 23..].split('&').next().unwrap()), None => u.to_string() };
        self.stop();
        self.edit = None;
        self.over = 0;
        self.push = push;
        self.addr.set(if u == "about:home" { "" } else { &u });
        self.on_addr = u == "about:home";
        if u == "about:home" { let c = format!("#{:06x}", theme().accent); self.show(u, HOME.replace("ACCENT", &c), false) }
        else if u.starts_with('/') { match os().fs.read(&u) { Some(d) => { let t = text_of(d); self.show(u, t, false) } None => self.fail(&u, "That file doesn't exist.") } }
        else if net::split_url(&u).is_none() { self.fail(&u, "That address isn't valid.") }
        else { self.job = Some(net::fetch(&u)) }
    }
    fn fail(&mut self, u: &str, why: &str) { let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;"); let t = format!("<title>Can't open page</title><br><br><center><h2>This page can't be opened</h2><p>{}</p><p><small>{}</small></p></center>", e(why), e(u)); self.show(u.into(), t, false) }
    fn show(&mut self, u: String, t: String, secure: bool) {
        if self.push && !self.url.is_empty() && self.url != u { self.past.push((core::mem::take(&mut self.url), self.scroll)); if self.past.len() > 50 { self.past.remove(0); } self.future.clear() }
        self.url = u;
        self.secure = secure;
        self.addr.set(if self.url == "about:home" { "" } else { &self.url });
        self.pics.clear();
        self.values.clear();
        self.css = Sheet::default();
        let d = html::parse(&t);
        for n in &d.nodes { if n.tag == "style" && n.attr("media") != Some("print") { self.css.add(&n.text, self.width) } }
        let sheets: Vec<String> = d.stylesheets().into_iter().take(6).map(|h| net::absolute(&self.url, h)).collect();
        if self.url.starts_with("http") { for s in sheets { self.loads.push((s.clone(), net::fetch(&s), true)) } }
        self.title = d.title().filter(|t| !t.is_empty()).unwrap_or(self.url.clone());
        self.doc = Some(d);
        self.scroll = self.goal.take().unwrap_or(0);
        self.layout();
        if let Some(a) = self.url.split_once('#').map(|a| a.1.to_string()) { self.jump(&a) }
        self.queue = self.page.images.iter().map(|s| net::absolute(&self.url, s)).filter(|s| s.starts_with("http")).take(60).collect();
    }
    fn jump(&mut self, a: &str) { if let Some(y) = self.page.anchors.get(a).or(self.page.anchors.get(&decode(a))) { self.scroll = *y - 8 } }
    fn layout(&mut self) { if let Some(d) = &self.doc { self.page = html::layout(d, &self.css, self.width.max(200), &mut Measure(&self.pics, &self.url)); self.stale = false; self.relay = arch::ms() } }
    fn link(&mut self, n: u32) {
        let Some(l) = self.page.links.get(n as usize - 1).cloned() else { return };
        if let Some(a) = l.strip_prefix('#') { let a = a.to_string(); if a.is_empty() { self.scroll = 0 } else { self.jump(&a) } return }
        let u = net::absolute(&self.url, &l);
        if u.starts_with("http") || u.starts_with("about:") { self.go(&u, true) } else { os().toast("Can't open this link", "It needs another program.") }
    }
    fn value(&self, i: usize) -> String { let f = &self.page.fields[i]; self.values.get(&f.node).cloned().unwrap_or(f.value.clone()) }
    fn keep(&mut self) { if let Some((i, t)) = self.edit.take() { if let Some(f) = self.page.fields.get(i) { self.values.insert(f.node, t.get()); } } }
    fn submit(&mut self, at: usize) {
        self.keep();
        let form = self.page.fields[at].form;
        let Some(e) = self.doc.as_ref().and_then(|d| d.nodes.get(form)).filter(|n| n.tag == "form") else { return };
        let (action, post) = (e.attr("action").unwrap_or("").to_string(), e.attr("method").is_some_and(|m| m.eq_ignore_ascii_case("post")));
        // DuckDuckGo's search form also answers GET requests.
        if post && !self.url.contains("duckduckgo.com") { os().toast("Can't send this form", "This browser only supports search-style forms so far."); return }
        let q: Vec<String> = self.page.fields.iter().enumerate().filter(|(i, f)| f.form == form && !f.name.is_empty() && (f.kind != FieldKind::Submit || *i == at) && !(f.kind == FieldKind::Check && self.value(*i).is_empty())).map(|(i, f)| format!("{}={}", encode(&f.name), encode(&self.value(i)))).collect();
        let base = net::absolute(&self.url, &action);
        let u = format!("{}?{}", base.split(['?', '#']).next().unwrap(), q.join("&"));
        self.go(&u, true);
    }
    fn act(&mut self, a: A) {
        match a {
            A::Back => if let Some((u, s)) = self.past.pop() { self.future.push((self.url.clone(), self.scroll)); self.goal = Some(s); self.go(&u, false) },
            A::Fwd => if let Some((u, s)) = self.future.pop() { self.past.push((self.url.clone(), self.scroll)); self.goal = Some(s); self.go(&u, false) },
            A::Reload => if self.job.is_some() { self.stop() } else { let u = self.url.clone(); self.goal = Some(self.scroll); self.go(&u, false) },
            A::Home => self.go("about:home", true),
            A::Mark => { let p = "/Documents/Bookmarks.html"; let mut t = os().fs.read(p).map(text_of).unwrap_or("<title>Bookmarks</title><h1>Bookmarks</h1>\n".into()); t.push_str(&format!("<p><a href=\"{}\">{}</a></p>\n", self.url, self.title.replace('<', "&lt;"))); let r = os().fs.write(p, t.as_bytes()); if os().report(r) { os().toast("Bookmark saved", "Open Documents, then Bookmarks.html") } }
        }
    }
    fn item(&self, x: i32, y: i32) -> Option<&html::Item> { let y = y - TOP + self.scroll; self.page.items.iter().rev().find(|i| (i.link > 0 || matches!(i.kind, Kind::Field(_))) && x >= i.x && x < i.x + i.w && y >= i.y && y < i.y + i.h) }
}
impl App for Browser {
    fn title(&self) -> String { format!("{} - Browser", self.title) }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        if self.width != w - 12 { self.width = w - 12; self.layout() }
        self.height = h - TOP;
        self.scroll = self.scroll.lim(0, (self.page.height - self.height).max(0));
        self.hits.0.clear();
        c.fill(rect(0, 0, w, TOP), t.panel);
        for (i, (p, a, on)) in [(ic::BACK, A::Back, !self.past.is_empty()), (ic::FWD, A::Fwd, !self.future.is_empty()), (if self.job.is_some() { ic::CLOSE } else { ic::RELOAD }, A::Reload, true), (ic::HOME, A::Home, true)].into_iter().enumerate() { let r = rect(8 + i as i32 * 38, 8, 35, 34); c.icon_button(r, p, on); if on { self.hits.add(r, a); } }
        let r = rect(164, 8, w - 164 - 50, 34);
        self.addr.field(c, r, self.on_addr, "Search or type an address");
        if self.url.starts_with("http") && self.job.is_none() && !self.on_addr { let (s, k) = if self.secure { ("Secure", 0x2BA884) } else { ("Not secure", 0xE0527E) }; let sw = width(s, 12, true) + 16; c.round(rect(r.x + r.w - sw - 6, 14, sw, 22), 6, t.panel); c.center(s, rect(r.x + r.w - sw - 6, 14, sw, 22), 12, true, k) }
        let m = rect(w - 43, 8, 35, 34); c.icon_button(m, ic::PLUS, self.url.starts_with("http")); if self.url.starts_with("http") { self.hits.add(m, A::Mark); }
        let view = rect(0, TOP, w, self.height);
        let (page, scroll, over, pics, url) = (&self.page, self.scroll, self.over, &mut self.pics, &self.url);
        let edit = &mut self.edit;
        let values = &self.values;
        c.within(view, |c| {
            c.fill(rect(0, 0, w, view.h), page.back.unwrap_or(0xFFFFFF));
            for i in &page.items {
                let y = i.y - scroll;
                if y + i.h < 0 || y > view.h { continue }
                match &i.kind {
                    Kind::Rect(k) => c.fill(rect(i.x, y, i.w, i.h), *k),
                    Kind::Bullet(k) => c.round(rect(i.x, y, i.w, i.h), 3, *k),
                    Kind::Text(s, f) => {
                        if f.mono { c.mono(s, i.x, y, f.size, f.color); } else { c.text(s, i.x, y, f.size, f.bold, f.color); }
                        if f.underline && (i.link == 0 || i.link == over) { c.fill(rect(i.x, y + i.h - i.h / 6, i.w, 1), f.color) }
                    }
                    Kind::Image(s) => {
                        let mut done = false;
                        if let Some(p) = pics.get_mut(&net::absolute(url, s)) { if let Some(g) = &mut p.img { if (g.w as i32, g.h as i32) != (i.w, i.h) { *g = g.scaled(i.w as usize, i.h as usize) } c.image(&g.px, i.w, i.h, i.x, y); done = true } }
                        if !done && !pics.contains_key(&net::absolute(url, s)) { c.fill(rect(i.x, y, i.w, i.h), 0xECEEF1) }
                    }
                    Kind::Field(n) => {
                        let f = &page.fields[*n];
                        let r = rect(i.x, y, i.w, i.h);
                        let v = values.get(&f.node).unwrap_or(&f.value);
                        match f.kind {
                            FieldKind::Submit => { c.round(r, 7, if c.hot(r) { 0xD9DDE3 } else { 0xE9EBEF }); c.outline(r, 7, 0xC3C8D0, 255); c.center(v, r, 14, false, 0x202124) }
                            FieldKind::Check => { let r = rect(i.x, y + 1, 18, 18); c.round(r, 4, if v.is_empty() { 0xFFFFFF } else { t.accent }); c.outline(r, 4, 0x8A919C, 255); if !v.is_empty() { c.glyph(ic::CHECK, r.x + 3, r.y + 3, 12, 6, 0xFFFFFF) } }
                            _ => {
                                c.round(r, 7, 0xFFFFFF);
                                match edit { Some((k, tb)) if k == n => { c.outline(r, 7, t.accent, 255); if t.dark { c.round(r, 7, 0x17191D) } tb.draw(c, r, true, "") } _ => { c.outline(r, 7, 0x9AA1AC, 255); c.label(v, r.x + 10, r.y + 6, r.w - 20, 14, false, 0x202124) } }
                            }
                        }
                    }
                }
            }
            c.scrollbar(rect(0, 0, w, view.h), scroll, page.height);
            if over > 0 { if let Some(l) = page.links.get(over as usize - 1) { let s = fit(&net::absolute(url, l), w * 2 / 3, 12, false); let sw = width(&s, 12, false) + 18; c.round(rect(4, view.h - 28, sw, 24), 6, t.panel); c.text(&s, 13, view.h - 25, 12, false, t.dim); } }
        });
        if let Some(j) = &self.job {
            let b = j.borrow().bytes;
            let x = (arch::ms() / 3 % (w as u64 + 200)) as i32 - 200;
            c.fill(rect(x, TOP - 3, 200, 3), t.accent);
            if b > 0 { let s = size_text(b); let sw = width(&s, 12, false); c.text(&s, r.x + r.w - sw - 12, 16, 12, false, t.dim); }
        }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        match e {
            Ev::Down(x, y, 0, n) if y < TOP => {
                if let Some(a) = self.hits.at(x, y) { return self.act(a) }
                self.keep();
                if x > 164 { if self.on_addr { self.addr.mouse(e) } else { self.on_addr = true; self.addr.select_all() } if n == 2 { self.addr.select_all() } }
            }
            Ev::Down(x, y, 0, _) => {
                self.on_addr = false;
                let hit = self.item(x, y).map(|i| (i.link, i.kind.clone()));
                if let (Some((_, Kind::Field(n))), Some((k, t))) = (&hit, &mut self.edit) { if n == k { return t.mouse(Ev::Down(x, y - TOP, 0, 1)) } }
                self.keep();
                match hit {
                    Some((_, Kind::Field(n))) => match self.page.fields[n].kind {
                        FieldKind::Submit => self.submit(n),
                        FieldKind::Check => { let f = &self.page.fields[n]; let v = if self.value(n).is_empty() { if f.value.is_empty() { "on".into() } else { f.value.clone() } } else { String::new() }; self.values.insert(f.node, v); }
                        _ => { let v = self.value(n); self.edit = Some((n, TextBox::new(&v, false, 14))) }
                    },
                    Some((l, _)) => self.link(l),
                    None => {}
                }
            }
            Ev::Move(x, y, held) => { if held && self.on_addr && y < TOP { self.addr.mouse(e) } self.over = if y > TOP { self.item(x, y).map_or(0, |i| i.link) } else { 0 } }
            Ev::Wheel(d) => self.scroll += d * 90,
            Ev::Key(k) => {
                match k.key {
                    Key::Char('l') if k.ctrl => { self.on_addr = true; return self.addr.select_all() }
                    Key::Char('r') if k.ctrl => return self.act(A::Reload), Key::F(5) => return self.act(A::Reload), Key::Char('t' | 'n') if k.ctrl => return os().open(AppId::Browser, ""),
                    Key::Left if k.alt => return self.act(A::Back), Key::Right if k.alt => return self.act(A::Fwd),
                    _ => {}
                }
                if self.on_addr { match k.key { Key::Enter => { let s = self.addr.get(); self.enter(&s) } Key::Esc => { self.on_addr = false; let u = self.url.clone(); self.addr.set(&u) } _ => { self.addr.key(k); } } return }
                if let Some((n, t)) = &mut self.edit { match k.key { Key::Enter => { let n = *n; self.submit(n) } Key::Esc => self.keep(), _ => { t.key(k); } } return }
                match k.key { Key::Down => self.scroll += 60, Key::Up => self.scroll -= 60, Key::PageDown | Key::Char(' ') => self.scroll += self.height - 60, Key::PageUp => self.scroll -= self.height - 60, Key::Home => self.scroll = 0, Key::End => self.scroll = self.page.height, Key::Back => self.act(A::Back), _ => {} }
            }
            _ => {}
        }
    }
    fn tick(&mut self) -> bool {
        let done = self.job.as_ref().and_then(|j| j.borrow_mut().done.take());
        if let Some(r) = done {
            self.job = None;
            match r {
                Err(e) => { let u = self.addr.get(); self.fail(&u, &e) }
                Ok(p) if p.kind.contains("html") || p.kind.contains("xml") => { let t = text_of(&p.body); self.show(p.url, t, p.secure) }
                Ok(p) if p.kind.starts_with("text/") || p.kind.contains("json") => { let t = text_of(&p.body[..p.body.len().min(400_000)]).replace('&', "&amp;").replace('<', "&lt;"); self.show(p.url, format!("<pre>{t}</pre>"), p.secure) }
                Ok(p) => {
                    let n = p.url.split(['?', '#']).next().unwrap().rsplit('/').next().unwrap_or("").to_string();
                    let to = os().free_name("/Downloads", if n.is_empty() { "download" } else { &n });
                    let r = os().fs.write(&to, &p.body);
                    if os().report(r) { os().toast("Download finished", &to) }
                    let u = self.url.clone();
                    self.addr.set(&u);
                }
            }
            return true;
        }
        let mut changed = false;
        let mut i = 0;
        while i < self.loads.len() {
            let Some(r) = self.loads[i].1.borrow_mut().done.take() else { i += 1; continue };
            let (u, _, css) = self.loads.remove(i);
            changed = true;
            match r {
                Ok(p) if css && p.status == 200 => { self.css.add(&text_of(&p.body), self.width); self.stale = true }
                Ok(p) if !css => { let g = img::decode(&p.body); let (w, h) = g.as_ref().map_or((0, 0), |g| (g.w as i32, g.h as i32)); let g = g.map(|g| if g.w > 1100 { g.scaled(1100, (g.h * 1100 / g.w).max(1)) } else { g }); self.pics.insert(u, Pic { w, h, img: g }); self.stale = true }
                _ => {}
            }
            break; // one per frame keeps the desktop smooth
        }
        while self.loads.len() < 5 && !self.queue.is_empty() { let u = self.queue.remove(0); if !self.pics.contains_key(&u) { self.loads.push((u.clone(), net::fetch(&u), false)) } }
        if self.stale && (self.loads.is_empty() || arch::ms() > self.relay + 600) { self.layout(); return true }
        if self.job.is_some() && arch::ms() > self.spin + 30 { self.spin = arch::ms(); return true }
        changed && !self.stale
    }
    fn close(&mut self) -> bool { self.stop(); true }
    fn texty(&self, x: i32, y: i32) -> bool { (y < TOP && x > 170) || self.item(x, y).is_some_and(|i| matches!(i.kind, Kind::Field(n) if self.page.fields[n].kind == FieldKind::Text)) }
}
