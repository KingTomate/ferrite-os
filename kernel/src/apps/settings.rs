use crate::{arch, fs, gfx::*, mem, net, os::*};
use alloc::{format, string::{String, ToString}, vec::Vec};
#[derive(Clone)]
enum A { Page(usize), Dark(bool), Accent(usize), Wall(usize), German(bool), Seconds, Mode(usize, usize) }
pub struct SettingsApp { page: usize, hits: Hits<A>, thumbs: Vec<Vec<u32>> }
const TW: i32 = 150; const TH: i32 = 88;
impl SettingsApp { pub fn new() -> Self { SettingsApp { page: 0, hits: Hits::new(), thumbs: (0..WALLPAPERS.len()).map(|i| { let mut v = alloc::vec![0; (TW * TH) as usize]; wallpaper(&mut v, TW, TH, i); v }).collect() } } }
impl App for SettingsApp {
    fn title(&self) -> String { "Settings".into() }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        let o = os();
        self.hits.0.clear();
        c.fill(rect(0, 0, 190, h), t.panel);
        for (i, (n, g)) in [("Personalization", ic::PIC), ("Display", ic::MAX), ("Keyboard and time", ic::FILE), ("Network", ic::NET), ("Storage", ic::DISK), ("About", ic::LOGO)].into_iter().enumerate() {
            let r = rect(8, 12 + i as i32 * 40, 174, 36);
            if self.page == i { c.round(r, 7, t.raised); c.round(rect(r.x, r.y + 10, 3, 16), 1, t.accent) } else if c.hot(r) { c.round(r, 7, t.hover) }
            c.glyph(g, r.x + 12, r.y + 10, 16, 6, t.accent);
            c.text(n, r.x + 38, r.y + 8, 13, self.page == i, t.text);
            self.hits.add(r, A::Page(i));
        }
        let x = 214;
        let head = |c: &mut Canvas, s: &str, y: i32| { c.text(s, x, y, 14, true, t.text); };
        let mut pick = |c: &mut Canvas, x: i32, y: i32, l: &str, on: bool, a: A| -> i32 { let bw = width(l, 13, on) + 30; let r = rect(x, y, bw, 34); c.button(r, l, on); self.hits.add(r, a); x + bw + 8 };
        match self.page {
            0 => {
                head(c, "Theme", 18);
                let n = pick(c, x, 46, "Dark", o.set.dark, A::Dark(true)); pick(c, n, 46, "Light", !o.set.dark, A::Dark(false));
                head(c, "Accent color", 98);
                for (i, k) in ACCENTS.iter().enumerate() { let r = rect(x + i as i32 * 46, 128, 34, 34); c.round(r, 17, *k); if i == o.set.accent { c.outline(r.pad(4), 21, t.text, 255) } self.hits.add(r, A::Accent(i)); }
                head(c, "Wallpaper", 184);
                let cols = ((w - x - 10) / (TW + 14)).max(1);
                for (i, v) in self.thumbs.iter().enumerate() {
                    let i = i as i32;
                    let r = rect(x + i % cols * (TW + 14), 214 + i / cols * (TH + 40), TW, TH);
                    c.image(v, TW, TH, r.x, r.y);
                    if i as usize == o.set.wall { c.outline(r.pad(3), 6, t.accent, 255); c.outline(r.pad(4), 7, t.accent, 255) }
                    c.text(WALLPAPERS[i as usize].0, r.x, r.y + TH + 6, 12, false, t.dim);
                    self.hits.add(r, A::Wall(i as usize));
                }
            }
            1 => {
                head(c, "Resolution", 18);
                if o.modes {
                    for (i, (a, b)) in [(1024, 768), (1280, 720), (1280, 800), (1440, 900), (1600, 900), (1680, 1050), (1920, 1080), (1920, 1200)].into_iter().enumerate() { let i = i as i32; let r = rect(x + i % 3 * 140, 48 + i / 3 * 44, 130, 36); c.button(r, &format!("{a} x {b}"), o.screen == (a, b)); self.hits.add(r, A::Mode(a, b)); }
                    c.text("In VirtualBox, the desktop also follows the size of the window.", x, 194, 13, false, t.dim);
                } else { c.text(&format!("{} x {}. This screen can't be changed while running.", o.screen.0, o.screen.1), x, 48, 13, false, t.dim); }
            }
            2 => {
                head(c, "Keyboard layout", 18);
                let n = pick(c, x, 46, "German (QWERTZ)", o.set.german, A::German(true)); pick(c, n, 46, "US (QWERTY)", !o.set.german, A::German(false));
                head(c, "Clock", 98);
                pick(c, x, 126, if o.set.seconds { "Seconds shown" } else { "Show seconds" }, o.set.seconds, A::Seconds);
                let k = arch::clock();
                c.text(&format!("The time comes from the computer: {:02}:{:02}", k.3, k.4), x, 174, 13, false, t.dim);
            }
            3 => {
                head(c, "Network", 18);
                let l: Vec<String> = match net::net() { None => alloc::vec!["No supported network card was found.".into(), "In VirtualBox, choose \"Intel PRO/1000 MT Desktop\".".into()], Some(n) if n.ip == [0; 4] => alloc::vec!["Not connected yet. Ferrite OS keeps trying.".into()], Some(n) => { let i = n.ip; alloc::vec!["Connected".into(), format!("Address: {}.{}.{}.{}", i[0], i[1], i[2], i[3]), format!("Received: {}", size_text(n.rx_bytes as usize)), format!("Sent: {}", size_text(n.tx_bytes as usize))] } };
                for (i, s) in l.iter().enumerate() { c.text(s, x, 50 + i as i32 * 26, 13, false, if i == 0 { t.text } else { t.dim }); }
            }
            4 => {
                head(c, "Files", 18);
                let u = o.fs.used();
                c.text(&format!("{} used of {}", size_text(u), size_text(fs::LIMIT)), x, 48, 13, false, t.text);
                let r = rect(x, 78, w - x - 30, 10);
                c.round(r, 5, t.raised);
                c.round(rect(x, 78, (r.w as i64 * u as i64 / fs::LIMIT as i64).max(10) as i32, 10), 5, t.accent);
                c.text(match o.fs.store { fs::Store::Disk => "Everything is saved to the virtual disk automatically.", fs::Store::Foreign => "The disk holds data from another system, so nothing is written to it.", fs::Store::None => "No disk was found. Files are lost when you turn off." }, x, 104, 13, false, t.dim);
            }
            _ => {
                c.shape(rect(x, 22, 64, 64), 17, mix(t.accent, 0xFFFFFF, 50), t.accent, 255);
                c.glyph(ic::LOGO, x + 11, 33, 42, 20, 0xFFFFFF);
                c.text("Ferrite OS", x + 82, 24, 24, true, t.text);
                c.text(&format!("Version {}", env!("CARGO_PKG_VERSION")), x + 82, 60, 13, false, t.dim);
                let (u, m) = mem::usage();
                for (i, (a, b)) in [("Processor", arch::cpu_name()), ("Memory", format!("{} ({} in use)", size_text(m), size_text(u))), ("Screen", format!("{} x {}", o.screen.0, o.screen.1)), ("Written in", "Rust, with no code from other systems".to_string()), ("License", "MIT, open source".to_string())].into_iter().enumerate() { let y = 112 + i as i32 * 30; c.text(a, x, y, 13, false, t.dim); c.label(&b, x + 110, y, w - x - 120, 13, false, t.text); }
            }
        }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        let Ev::Down(x, y, 0, _) = e else { return };
        let o = os();
        match self.hits.at(x, y) {
            Some(A::Page(p)) => { self.page = p; return }
            Some(A::Dark(d)) => o.set.dark = d,
            Some(A::Accent(a)) => o.set.accent = a,
            Some(A::Wall(i)) => o.set.wall = i,
            Some(A::German(g)) => o.set.german = g,
            Some(A::Seconds) => o.set.seconds = !o.set.seconds,
            Some(A::Mode(w, h)) => { o.asks.push(Ask::Mode(w, h)); return }
            None => return,
        }
        o.save_settings();
        o.asks.push(Ask::Wallpaper);
    }
}
