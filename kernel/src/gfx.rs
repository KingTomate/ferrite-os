//! Software renderer: clipped, anti-aliased shapes, text and icons.
use crate::os::os;
use alloc::{collections::BTreeMap, vec::Vec};
use ferrite_core::font::{isqrt, raster, strokes, Bitmap};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect { Rect { x, y, w, h } }
impl Rect {
    pub fn has(&self, x: i32, y: i32) -> bool { x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h }
    pub fn cut(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, ((self.x + self.w).min(o.x + o.w) - x).max(0), ((self.y + self.h).min(o.y + o.h) - y).max(0))
    }
    pub fn join(&self, o: &Rect) -> Rect {
        if self.empty() { return *o }
        if o.empty() { return *self }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        rect(x, y, (self.x + self.w).max(o.x + o.w) - x, (self.y + self.h).max(o.y + o.h) - y)
    }
    pub fn empty(&self) -> bool { self.w <= 0 || self.h <= 0 }
    pub fn pad(&self, n: i32) -> Rect { rect(self.x - n, self.y - n, self.w + 2 * n, self.h + 2 * n) }
}

#[inline(always)]
pub fn mix(d: u32, s: u32, a: u32) -> u32 {
    let a = a + (a >> 7); // 0..=256
    let rb = ((s & 0xFF00FF) * a + (d & 0xFF00FF) * (256 - a)) >> 8 & 0xFF00FF;
    let g = ((s & 0xFF00) * a + (d & 0xFF00) * (256 - a)) >> 8 & 0xFF00;
    rb | g
}

pub struct Theme { pub bg: u32, pub panel: u32, pub raised: u32, pub hover: u32, pub line: u32, pub text: u32, pub dim: u32, pub accent: u32, pub on_accent: u32, pub dark: bool }
pub const ACCENTS: [u32; 6] = [0xE4693A, 0x3E8EF7, 0x2BA884, 0x9A6BFF, 0xE0527E, 0xC79A1E];
pub fn theme() -> Theme {
    let s = &os().set;
    let accent = ACCENTS[s.accent % ACCENTS.len()];
    if s.dark { Theme { bg: 0x1D1F24, panel: 0x25282E, raised: 0x30343C, hover: 0x3A3F48, line: 0x393D46, text: 0xECEDEF, dim: 0x9BA1AC, accent, on_accent: 0xFFFFFF, dark: true } }
    else { Theme { bg: 0xF7F7F8, panel: 0xECEDF0, raised: 0xFFFFFF, hover: 0xDFE2E7, line: 0xD3D6DC, text: 0x1E2126, dim: 0x646B77, accent, on_accent: 0xFFFFFF, dark: false } }
}

pub struct Canvas<'a> { pub px: &'a mut [u32], pub stride: i32, pub clip: Rect, pub ox: i32, pub oy: i32, pub mouse: (i32, i32) }
impl Canvas<'_> {
    /// Runs `f` with drawing clipped to `r` and its corner as the origin.
    pub fn within<T>(&mut self, r: Rect, f: impl FnOnce(&mut Canvas) -> T) -> T {
        let abs = rect(r.x + self.ox, r.y + self.oy, r.w, r.h);
        let mut c = Canvas { px: self.px, stride: self.stride, clip: self.clip.cut(&abs), ox: abs.x, oy: abs.y, mouse: (self.mouse.0 - r.x, self.mouse.1 - r.y) };
        f(&mut c)
    }
    pub fn hot(&self, r: Rect) -> bool { r.has(self.mouse.0, self.mouse.1) }
    fn abs(&self, r: Rect) -> Rect { rect(r.x + self.ox, r.y + self.oy, r.w, r.h) }
    pub fn visible(&self, r: Rect) -> bool { !self.abs(r).cut(&self.clip).empty() }
    pub fn fill(&mut self, r: Rect, c: u32) {
        let r = self.abs(r).cut(&self.clip);
        if r.empty() { return }
        for y in r.y..r.y + r.h { let o = (y * self.stride + r.x) as usize; self.px[o..o + r.w as usize].fill(c) }
    }
    pub fn tint(&mut self, r: Rect, c: u32, a: u32) {
        let r = self.abs(r).cut(&self.clip);
        if r.empty() { return }
        for y in r.y..r.y + r.h { let o = (y * self.stride + r.x) as usize; for p in &mut self.px[o..o + r.w as usize] { *p = mix(*p, c, a) } }
    }
    #[inline(always)]
    pub fn dot(&mut self, x: i32, y: i32, c: u32, a: u32) {
        let (x, y) = (x + self.ox, y + self.oy);
        if self.clip.has(x, y) { let p = &mut self.px[(y * self.stride + x) as usize]; *p = mix(*p, c, a) }
    }
    /// Filled rounded rectangle with a vertical gradient.
    pub fn shape(&mut self, r: Rect, rad: i32, top: u32, bottom: u32, a: u32) {
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0);
        let v = self.abs(r).cut(&self.clip);
        if v.empty() { return }
        for y in v.y - self.oy..v.y - self.oy + v.h {
            let c = if top == bottom { top } else { mix(top, bottom, ((y - r.y) * 255 / r.h.max(1)) as u32) };
            let dy = if y < r.y + rad { r.y + rad - y } else if y >= r.y + r.h - rad { y - (r.y + r.h - rad) + 1 } else { 0 };
            if dy == 0 { if a == 255 { self.fill(rect(r.x, y, r.w, 1), c) } else { self.tint(rect(r.x, y, r.w, 1), c, a) } continue }
            let mid = rect(r.x + rad, y, r.w - 2 * rad, 1);
            if a == 255 { self.fill(mid, c) } else { self.tint(mid, c, a) }
            for i in 0..rad {
                let (ex, ey) = (i * 64 + 32, dy * 64 - 32);
                let d = isqrt((ex * ex + ey * ey) as u32) as i32;
                let cov = ((rad * 64 - d + 32) * 4).lim(0, 255) as u32 * a / 255;
                if cov == 0 { break }
                self.dot(r.x + rad - 1 - i, y, c, cov);
                self.dot(r.x + r.w - rad + i, y, c, cov);
            }
        }
    }
    pub fn round(&mut self, r: Rect, rad: i32, c: u32) { self.shape(r, rad, c, c, 255) }
    pub fn outline(&mut self, r: Rect, rad: i32, c: u32, a: u32) {
        let rad = rad.min(r.w / 2).min(r.h / 2).max(1);
        self.tint(rect(r.x + rad, r.y, r.w - 2 * rad, 1), c, a);
        self.tint(rect(r.x + rad, r.y + r.h - 1, r.w - 2 * rad, 1), c, a);
        self.tint(rect(r.x, r.y + rad, 1, r.h - 2 * rad), c, a);
        self.tint(rect(r.x + r.w - 1, r.y + rad, 1, r.h - 2 * rad), c, a);
        for j in 0..rad { for i in 0..rad {
            let (ex, ey) = (i * 64 + 32, j * 64 + 32);
            let d = (isqrt((ex * ex + ey * ey) as u32) as i32 - rad * 64 + 32).abs();
            let cov = ((64 - d) * 4).lim(0, 255) as u32 * a / 255;
            if cov > 0 { for (x, y) in [(r.x + rad - 1 - i, r.y + rad - 1 - j), (r.x + r.w - rad + i, r.y + rad - 1 - j), (r.x + rad - 1 - i, r.y + r.h - rad + j), (r.x + r.w - rad + i, r.y + r.h - rad + j)] { self.dot(x, y, c, cov) } }
        } }
    }
    pub fn shadow(&mut self, r: Rect, rad: i32, size: i32, strength: i32) {
        let o = rect(r.x - size, r.y - size + size / 3, r.w + 2 * size, r.h + 2 * size);
        let v = self.abs(o).cut(&self.clip);
        if v.empty() { return }
        let core = rect(r.x + rad, r.y + rad + size / 3, r.w - 2 * rad, r.h - 2 * rad);
        for y in v.y - self.oy..v.y - self.oy + v.h {
            let dy = (core.y - y).max(y - core.y - core.h + 1).max(0);
            let mut x = v.x - self.ox;
            let end = x + v.w;
            while x < end {
                // The part the window itself covers needs no shadow.
                if x == r.x + rad && y >= r.y && y < r.y + r.h { x = (r.x + r.w - rad).max(x + 1); continue }
                let dx = (core.x - x).max(x - core.x - core.w + 1).max(0);
                let d = if dx == 0 { dy } else if dy == 0 { dx } else { isqrt((dx * dx + dy * dy) as u32) as i32 } - rad;
                if d < size { let k = size - d.max(0); self.dot(x, y, 0, (strength * k * k / (size * size)) as u32) }
                x += 1;
            }
        }
    }
    fn stamp(&mut self, b: &Bitmap, x: i32, y: i32, c: u32) {
        let r = rect(x + b.left + self.ox, y + b.top + self.oy, b.w, b.h);
        let v = r.cut(&self.clip);
        if v.empty() { return }
        for py in v.y..v.y + v.h {
            let s = ((py - r.y) * b.w + v.x - r.x) as usize;
            let d = (py * self.stride + v.x) as usize;
            for (p, &a) in self.px[d..d + v.w as usize].iter_mut().zip(&b.a[s..s + v.w as usize]) { if a > 0 { *p = mix(*p, c, a as u32) } }
        }
    }
    /// Draws text with its top at `y`; the line is `size * 3 / 2` tall. Returns the end x.
    pub fn text(&mut self, s: &str, mut x: i32, y: i32, size: i32, bold: bool, c: u32) -> i32 {
        let base = y + size * 3 / 2 - size * 2 / 5 - 1;
        let f = &mut os().font;
        for ch in s.chars() {
            let b = f.get(ch, size, bold);
            if x + self.ox < self.clip.x + self.clip.w && x + b.advance + self.ox > self.clip.x { self.stamp(b, x, base, c) }
            x += b.advance;
        }
        x
    }
    pub fn mono(&mut self, s: &str, mut x: i32, y: i32, size: i32, c: u32) -> i32 {
        let base = y + size * 3 / 2 - size * 2 / 5 - 1;
        let cell = mono_cell(size);
        for ch in s.chars() {
            let b = os().font.get(ch, size, false);
            if x + self.ox < self.clip.x + self.clip.w && x + cell + self.ox > self.clip.x { self.stamp(b, x + (cell - b.advance) / 2, base, c) }
            x += cell;
        }
        x
    }
    pub fn center(&mut self, s: &str, r: Rect, size: i32, bold: bool, c: u32) {
        let s = fit(s, r.w, size, bold);
        let w = width(&s, size, bold);
        self.text(&s, r.x + (r.w - w) / 2, r.y + (r.h - size * 3 / 2) / 2, size, bold, c);
    }
    /// Text that ends in "…" when it doesn't fit.
    pub fn label(&mut self, s: &str, x: i32, y: i32, w: i32, size: i32, bold: bool, c: u32) { let t = fit(s, w, size, bold); self.text(&t, x, y, size, bold, c); }
    /// Draws an icon given as strokes in a 100x100 box, y up.
    pub fn glyph(&mut self, path: &'static str, x: i32, y: i32, size: i32, weight: i32, c: u32) {
        static mut CACHE: BTreeMap<(usize, i32, i32), Bitmap> = BTreeMap::new();
        let b = unsafe { (*(&raw mut CACHE)).entry((path.as_ptr() as usize, size, weight)).or_insert_with(|| {
            let v: Vec<[i32; 4]> = strokes(path).iter().map(|s| { let f = |v: i32| v * size * 64 / 1600; [f(s[0]), f(1600 - s[1]), f(s[2]), f(1600 - s[3])] }).collect();
            raster(&v, weight * 16)
        }) };
        self.stamp(b, x, y, c);
    }
    pub fn image(&mut self, src: &[u32], w: i32, h: i32, x: i32, y: i32) {
        let r = self.abs(rect(x, y, w, h));
        let v = r.cut(&self.clip);
        if v.empty() { return }
        for py in v.y..v.y + v.h {
            let s = ((py - r.y) * w + v.x - r.x) as usize;
            let d = (py * self.stride + v.x) as usize;
            self.px[d..d + v.w as usize].copy_from_slice(&src[s..s + v.w as usize]);
        }
    }
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
        let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for i in 0..=n {
            let (fx, fy) = (x0 * 256 + (x1 - x0) * 256 * i / n, y0 * 256 + (y1 - y0) * 256 * i / n);
            if (x1 - x0).abs() >= (y1 - y0).abs() { let a = (fy & 255) as u32; self.dot(fx >> 8, fy >> 8, c, 255 - a); self.dot(fx >> 8, (fy >> 8) + 1, c, a) }
            else { let a = (fx & 255) as u32; self.dot(fx >> 8, fy >> 8, c, 255 - a); self.dot((fx >> 8) + 1, fy >> 8, c, a) }
        }
    }

    pub fn button(&mut self, r: Rect, label: &str, primary: bool) {
        let t = theme();
        let hot = self.hot(r);
        let c = if primary { if hot { mix(t.accent, 0xFFFFFF, 30) } else { t.accent } } else if hot { t.hover } else { t.raised };
        self.round(r, 7, c);
        if !primary { self.outline(r, 7, t.line, 255) }
        self.center(label, r, 13, primary, if primary { t.on_accent } else { t.text });
    }
    pub fn icon_button(&mut self, r: Rect, path: &'static str, enabled: bool) {
        let t = theme();
        if enabled && self.hot(r) { self.round(r, 7, t.hover) }
        let s = 16;
        self.glyph(path, r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, s, 6, if enabled { t.text } else { mix(t.bg, t.dim, 110) });
    }
    /// Scrollbar on the right edge of `r`.
    pub fn scrollbar(&mut self, r: Rect, pos: i32, total: i32) {
        if total <= r.h { return }
        let h = (r.h * r.h / total).max(28);
        let y = r.y + (r.h - h) * pos.lim(0, total - r.h) / (total - r.h);
        let t = theme();
        self.shape(rect(r.x + r.w - 9, y + 2, 6, h - 4), 3, t.dim, t.dim, 150);
    }
}
pub fn mono_cell(size: i32) -> i32 { (size * 5 + 4) / 8 }
pub fn width(s: &str, size: i32, bold: bool) -> i32 { os().font.width(s, size, bold) }
pub fn fit(s: &str, w: i32, size: i32, bold: bool) -> alloc::string::String {
    if width(s, size, bold) <= w { return s.into() }
    let dots = width("…", size, bold);
    let (mut x, mut o) = (0, alloc::string::String::new());
    for c in s.chars() { x += os().font.get(c, size, bold).advance; if x + dots > w { break } o.push(c) }
    o.push('…');
    o
}

/// Wallpapers: smooth dunes under a glowing field, computed per column so they are ready instantly.
pub const WALLPAPERS: [(&str, [u32; 7]); 5] = [
    ("Magnetite", [0x141B2B, 0x3B2A3F, 0xE07A45, 0x7A3B45, 0x472A40, 0x2A2137, 0x151725]),
    ("Fjord", [0x0E2235, 0x1F5870, 0xBFE3DC, 0x2E7F8C, 0x1E5F73, 0x15435A, 0x0C2738]),
    ("Moss", [0x16261F, 0x3F6B4B, 0xE8DFA4, 0x4F8055, 0x346347, 0x214537, 0x122A24]),
    ("Violet", [0x171335, 0x4A2F7D, 0xF0A6C8, 0x7B4BB0, 0x55358C, 0x372566, 0x1B1540]),
    ("Paper", [0xDDE3EA, 0xEFEDE8, 0xFFFFFF, 0xD5D3D0, 0xBFC3C9, 0xA6AEB9, 0x8995A5]),
];
pub fn wallpaper(px: &mut [u32], w: i32, h: i32, which: usize) {
    use ferrite_core::font::sin;
    let c = WALLPAPERS[which % WALLPAPERS.len()].1;
    let (sx, sy) = (w * 68 / 100, h * 44 / 100);
    let glow = w * 46 / 100;
    for y in 0..h {
        let base = mix(c[0], c[1], (y * 255 / (h * 3 / 4)).min(255) as u32);
        for x in 0..w {
            let (dx, dy) = (x - sx, y - sy);
            let d2 = dx * dx + dy * dy;
            let mut p = base;
            if d2 < glow * glow { let k = 255 - isqrt(d2 as u32) as i32 * 255 / glow; p = mix(p, c[2], (k * k / 330) as u32) }
            let r = h / 11;
            if d2 < (r + 1) * (r + 1) { let d = isqrt(d2 as u32 * 4096) as i32; p = mix(p, mix(c[2], 0xFFFFFF, 150), ((r * 64 - d + 32) * 4).lim(0, 255) as u32) }
            // Ordered dithering hides banding in the gradients.
            let n = ((x & 1) * 2 ^ (y & 1) * 3) as u32;
            px[(y * w + x) as usize] = p.saturating_add(if p & 0xFC != 0xFC && p & 0xFC00 != 0xFC00 && p & 0xFC0000 != 0xFC0000 { n * 0x010101 } else { 0 });
        }
    }
    for l in 0..4 {
        let (a, f, ph) = ([34, 46, 52, 60][l], [205, 150, 118, 84][l], [20, 140, 255, 60][l]);
        for x in 0..w {
            let deg = x * 360 * f / (w * 100);
            let ridge = h * [58, 67, 77, 88][l] / 100 + (sin(deg + ph) * a + sin(deg * 2 + ph * 3) * a / 3) / 4096 * h / 800;
            let slope = (sin(deg + ph + 90) * 90 / 4096 + 128).lim(0, 255) as u32;
            for y in ridge.max(0)..h {
                let depth = ((y - ridge) * 255 / (h / 3)).min(255) as u32;
                let lit = mix(c[3 + l], c[2], (slope * (255 - depth) / 255) * [70, 50, 36, 26][l] / 255);
                let col = mix(lit, mix(c[3 + l], 0, 60), depth);
                let p = &mut px[(y * w + x) as usize];
                *p = if y == ridge { mix(*p, col, 140) } else { col };
            }
        }
    }
}
/// Like `clamp`, but an inverted range gives the upper bound instead of a panic.
pub trait Lim { fn lim(self, lo: Self, hi: Self) -> Self; }
impl Lim for i32 { #[inline(always)] fn lim(self, lo: i32, hi: i32) -> i32 { self.max(lo).min(hi) } }
