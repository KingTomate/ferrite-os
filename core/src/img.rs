//! Inflate, gzip, PNG and JPEG (baseline and progressive). Pixels are 0x00RRGGBB, blended onto white.
use alloc::{vec, vec::Vec};

pub struct Image { pub w: usize, pub h: usize, pub px: Vec<u32> }
const MAX_PIXELS: usize = 12_000_000;

struct Bits<'a> { d: &'a [u8], at: usize, buf: u32, n: u32 }
impl Bits<'_> {
    fn get(&mut self, n: u32) -> Option<u32> {
        while self.n < n { self.buf |= (*self.d.get(self.at)? as u32) << self.n; self.at += 1; self.n += 8 }
        let v = self.buf & ((1u32 << n) - 1);
        self.buf >>= n;
        self.n -= n;
        Some(v)
    }
}
struct Huff { count: [u16; 16], sym: Vec<u16> }
impl Huff {
    fn new(lens: &[u8]) -> Huff {
        let mut count = [0u16; 16];
        for &l in lens { count[l as usize] += 1 }
        count[0] = 0;
        let mut off = [0u16; 16];
        for i in 1..16 { off[i] = off[i - 1] + count[i - 1] }
        let mut sym = vec![0; lens.len()];
        for (s, &l) in lens.iter().enumerate() { if l > 0 { sym[off[l as usize] as usize] = s as u16; off[l as usize] += 1 } }
        Huff { count, sym }
    }
    fn get(&self, b: &mut Bits) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= b.get(1)? as i32;
            let c = self.count[l] as i32;
            if code - c < first { return self.sym.get((index + code - first) as usize).copied() }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        None
    }
}

/// Raw deflate. Returns what could be decoded, up to `max` bytes.
pub fn inflate(d: &[u8], max: usize) -> Vec<u8> { let mut o = Vec::new(); let _ = inflate_into(d, max, &mut o); o }
fn inflate_into(d: &[u8], max: usize, o: &mut Vec<u8>) -> Option<()> {
    const LB: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LE: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const DB: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    let mut b = Bits { d, at: 0, buf: 0, n: 0 };
    loop {
        let last = b.get(1)?;
        let (lit, dist) = match b.get(2)? {
            0 => {
                b.buf = 0; b.n = 0;
                let l = u16::from_le_bytes([*d.get(b.at)?, *d.get(b.at + 1)?]) as usize;
                b.at += 4;
                o.extend_from_slice(d.get(b.at..b.at + l)?);
                b.at += l;
                if last == 1 || o.len() > max { return Some(()) }
                continue;
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                (Huff::new(&l), Huff::new(&[5; 30]))
            }
            2 => {
                let (nl, nd, nc) = (b.get(5)? as usize + 257, b.get(5)? as usize + 1, b.get(4)? as usize + 4);
                let mut l = [0u8; 19];
                for i in 0..nc { l[[16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15][i]] = b.get(3)? as u8 }
                let h = Huff::new(&l);
                let mut l: Vec<u8> = Vec::new();
                while l.len() < nl + nd {
                    let (v, n) = match h.get(&mut b)? {
                        16 => (*l.last()?, 3 + b.get(2)?),
                        17 => (0, 3 + b.get(3)?),
                        18 => (0, 11 + b.get(7)?),
                        s => (s as u8, 1),
                    };
                    for _ in 0..n { l.push(v) }
                }
                (Huff::new(&l[..nl]), Huff::new(&l[nl..nl + nd]))
            }
            _ => return None,
        };
        loop {
            let s = lit.get(&mut b)? as usize;
            if s < 256 { o.push(s as u8); continue }
            if s == 256 { break }
            let l = *LB.get(s - 257)? as usize + b.get(LE[s - 257] as u32)? as usize;
            let c = dist.get(&mut b)? as usize;
            let back = *DB.get(c)? as usize + b.get((c as u32 / 2).saturating_sub(1))? as usize;
            if back > o.len() || o.len() + l > max { return None }
            for _ in 0..l { o.push(o[o.len() - back]) }
        }
        if last == 1 { return Some(()) }
    }
}

pub fn gunzip(d: &[u8], max: usize) -> Option<Vec<u8>> {
    if d.get(..3)? != [31, 139, 8] { return None }
    let f = *d.get(3)?;
    let mut at = 10;
    if f & 4 != 0 { at += 2 + u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?]) as usize }
    for bit in [8, 16] { if f & bit != 0 { at += d.get(at..)?.iter().position(|&b| b == 0)? + 1 } }
    if f & 2 != 0 { at += 2 }
    Some(inflate(d.get(at..)?, max))
}

fn on_white(r: u32, g: u32, b: u32, a: u32) -> u32 { let f = |c: u32| (c * a + 255 * (255 - a) + 127) / 255; f(r) << 16 | f(g) << 8 | f(b) }

fn png(d: &[u8]) -> Option<Image> {
    let be = |o: usize| Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize);
    let (w, h) = (be(16)?, be(20)?);
    let (depth, kind, lace) = (*d.get(24)? as usize, *d.get(25)?, *d.get(28)?);
    if w == 0 || h == 0 || w > 20000 || h > 20000 || w * h > MAX_PIXELS || lace > 1 || !matches!(depth, 1 | 2 | 4 | 8 | 16) { return None }
    let ch = match kind { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
    let (mut pal, mut trns, mut z) = (&d[..0], &d[..0], Vec::new());
    let mut at = 8;
    while let Some(l) = be(at) {
        let Some(body) = d.get(at + 8..at + 8 + l) else { break };
        match &d[at + 4..at + 8] { b"PLTE" => pal = body, b"tRNS" => trns = body, b"IDAT" => z.extend_from_slice(body), b"IEND" => break, _ => {} }
        at += 12 + l;
    }
    let bpp = (ch * depth).div_ceil(8);
    let row = |w: usize| (w * ch * depth).div_ceil(8);
    let passes: &[(usize, usize, usize, usize)] = if lace == 1 { &[(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] } else { &[(0, 0, 1, 1)] };
    let raw = inflate(z.get(2..)?, (row(w) + 8) * h * 2 + 1024);
    let mut px = vec![0xFFFFFF; w * h];
    let mut at = 0;
    for &(x0, y0, dx, dy) in passes {
        let (pw, ph) = (w.saturating_sub(x0).div_ceil(dx), h.saturating_sub(y0).div_ceil(dy));
        if pw == 0 || ph == 0 { continue }
        let n = row(pw);
        let mut prev = vec![0u8; n];
        for y in 0..ph {
            let Some(line) = raw.get(at..at + 1 + n) else { return Some(Image { w, h, px }) };
            at += 1 + n;
            let mut cur = line[1..].to_vec();
            for i in 0..n {
                let a = if i >= bpp { cur[i - bpp] } else { 0 };
                let (b, c) = (prev[i], if i >= bpp { prev[i - bpp] } else { 0 });
                cur[i] = cur[i].wrapping_add(match line[0] {
                    1 => a, 2 => b, 3 => ((a as u16 + b as u16) / 2) as u8,
                    4 => { let p = a as i32 + b as i32 - c as i32; let (pa, pb, pc) = ((p - a as i32).abs(), (p - b as i32).abs(), (p - c as i32).abs()); if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c } }
                    _ => 0,
                });
            }
            for x in 0..pw {
                let s = |c: usize| -> u32 {
                    let i = x * ch + c;
                    match depth { 8 => cur[i] as u32, 16 => cur[i * 2] as u32, _ => (cur[i * depth / 8] >> (8 - depth - i * depth % 8)) as u32 & ((1 << depth) - 1) }
                };
                let max = if depth < 8 { (1 << depth) - 1 } else { 255 };
                let c = match kind {
                    0 => { let v = s(0) * 255 / max; let key = trns.len() >= 2 && depth <= 8 && trns[1] as u32 == s(0); on_white(v, v, v, if key { 0 } else { 255 }) }
                    2 => on_white(s(0), s(1), s(2), 255),
                    3 => { let i = s(0) as usize; let p = pal.get(i * 3..i * 3 + 3).unwrap_or(&[0, 0, 0]); on_white(p[0] as u32, p[1] as u32, p[2] as u32, trns.get(i).copied().unwrap_or(255) as u32) }
                    4 => on_white(s(0), s(0), s(0), s(1)),
                    _ => on_white(s(0), s(1), s(2), s(3)),
                };
                px[(y0 + y * dy) * w + x0 + x * dx] = c;
            }
            prev = cur;
        }
    }
    Some(Image { w, h, px })
}

// ---- JPEG ----
struct JBits<'a> { d: &'a [u8], at: usize, buf: u32, n: u32 }
impl JBits<'_> {
    fn bit(&mut self) -> i32 {
        if self.n == 0 {
            let b = self.d.get(self.at).copied().unwrap_or(0);
            if b == 0xFF {
                if self.d.get(self.at + 1) == Some(&0) { self.at += 2; self.buf = 0xFF } else { self.buf = 0 } // a marker: feed zeros
            } else { self.at += 1; self.buf = b as u32 }
            self.n = 8;
        }
        self.n -= 1;
        (self.buf >> self.n & 1) as i32
    }
    fn bits(&mut self, n: u32) -> i32 { let mut v = 0; for _ in 0..n { v = v << 1 | self.bit() } v }
    fn signed(&mut self, n: u32) -> i32 { if n == 0 { return 0 } let v = self.bits(n); if v < 1 << (n - 1) { v - (1 << n) + 1 } else { v } }
    fn code(&mut self, h: &Huff) -> u8 {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= self.bit();
            let c = h.count[l] as i32;
            if code - c < first { return h.sym.get((index + code - first) as usize).copied().unwrap_or(0) as u8 }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        // 16-bit codes do not fit the 15-level table, so they are kept after it.
        code |= self.bit();
        h.sym.get((index + code - first) as usize).copied().unwrap_or(0) as u8
    }
}
const ZIG: [u8; 64] = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];

struct Comp { id: u8, h: usize, v: usize, q: usize, bw: usize, bh: usize, coef: Vec<i16>, dc: i32, td: usize, ta: usize }

fn idct(c: &[i16], q: &[u16; 64], out: &mut [u8], stride: usize) {
    // cos((2x+1)u*pi/16) * sqrt(u ? 2 : 1) / 2 / sqrt(2), scaled by 8192
    const T: [[i32; 8]; 8] = [
        [2896, 2896, 2896, 2896, 2896, 2896, 2896, 2896], [4017, 3406, 2276, 799, -799, -2276, -3406, -4017],
        [3784, 1567, -1567, -3784, -3784, -1567, 1567, 3784], [3406, -799, -4017, -2276, 2276, 4017, 799, -3406],
        [2896, -2896, -2896, 2896, 2896, -2896, -2896, 2896], [2276, -4017, 799, 3406, -3406, -799, 4017, -2276],
        [1567, -3784, 3784, -1567, -1567, 3784, -3784, 1567], [799, -2276, 3406, -4017, 4017, -3406, 2276, -799]];
    let mut t = [0i32; 64];
    if c[1..].iter().all(|&v| v == 0) {
        let v = ((c[0] as i32 * q[0] as i32 + 4) >> 3) + 128;
        for y in 0..8 { out[y * stride..y * stride + 8].fill(v.clamp(0, 255) as u8) }
        return;
    }
    for y in 0..8 {
        let r: [i32; 8] = core::array::from_fn(|u| c[y * 8 + u] as i32 * q[y * 8 + u] as i32);
        if r == [0; 8] { continue }
        for x in 0..8 { let mut s = 0; for u in 0..8 { s += r[u].wrapping_mul(T[u][x]) } t[y * 8 + x] = (s + 512) >> 10 }
    }
    for x in 0..8 {
        for y in 0..8 {
            let mut s = 0i32;
            for u in 0..8 { s = s.wrapping_add(t[u * 8 + x].wrapping_mul(T[u][y])) }
            out[y * stride + x] = (((s + (1 << 15)) >> 16) + 128).clamp(0, 255) as u8;
        }
    }
}

fn jpeg(d: &[u8]) -> Option<Image> {
    let mut qt = [[1u16; 64]; 4];
    let mut huff: [Option<Huff>; 8] = [const { None }; 8];
    let (mut w, mut h, mut comps, mut prog, mut restart, mut adobe) = (0usize, 0usize, Vec::<Comp>::new(), false, 0usize, 255u8);
    let (mut hm, mut vm) = (1, 1);
    let mut at = 2;
    loop {
        while *d.get(at).unwrap_or(&0xFF) != 0xFF { at += 1 }
        let Some(&m) = d.get(at + 1) else { break };
        if m == 0xFF || m == 0 || (0xD0..=0xD8).contains(&m) { at += if m == 0xFF { 1 } else { 2 }; continue }
        if m == 0xD9 { break }
        let Some(lb) = d.get(at + 2..at + 4) else { break };
        let l = u16::from_be_bytes([lb[0], lb[1]]) as usize;
        let Some(s) = d.get(at + 4..at + 2 + l) else { break };
        at += 2 + l;
        match m {
            0xDB => { let mut s = s; while s.len() >= 65 {
                let (wide, id) = (s[0] >> 4 != 0, (s[0] & 3) as usize);
                let n = if wide { 128 } else { 64 };
                let v = s.get(1..1 + n)?;
                for i in 0..64 { qt[id][ZIG[i] as usize] = if wide { u16::from_be_bytes([v[i * 2], v[i * 2 + 1]]) } else { v[i] as u16 } }
                s = &s[1 + n..];
            } }
            0xC4 => { let mut s = s; while s.len() >= 17 {
                let id = ((s[0] >> 4 & 1) * 4 + (s[0] & 3)) as usize;
                let mut count = [0u16; 16];
                for i in 1..16 { count[i] = s[i] as u16 }
                let n: usize = s[1..17].iter().map(|&v| v as usize).sum();
                huff[id] = Some(Huff { count, sym: s.get(17..17 + n)?.iter().map(|&v| v as u16).collect() });
                s = &s[17 + n..];
            } }
            0xDD => restart = u16::from_be_bytes([*s.first()?, *s.get(1)?]) as usize,
            0xEE => if s.starts_with(b"Adobe") { adobe = *s.get(11)? },
            0xC0..=0xC2 => {
                prog = m == 0xC2;
                if s.len() < 6 || s[0] != 8 || !comps.is_empty() { return None }
                h = u16::from_be_bytes([s[1], s[2]]) as usize;
                w = u16::from_be_bytes([s[3], s[4]]) as usize;
                if w == 0 || h == 0 || w * h > MAX_PIXELS { return None }
                for c in s[6..].chunks_exact(3).take(s[5] as usize) {
                    let (ch, cv) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&ch) || !(1..=4).contains(&cv) { return None }
                    hm = hm.max(ch); vm = vm.max(cv);
                    comps.push(Comp { id: c[0], h: ch, v: cv, q: (c[2] & 3) as usize, bw: 0, bh: 0, coef: Vec::new(), dc: 0, td: 0, ta: 0 });
                }
                let (mx, my) = (w.div_ceil(8 * hm), h.div_ceil(8 * vm));
                for c in &mut comps { c.bw = mx * c.h; c.bh = my * c.v; c.coef = vec![0; c.bw * c.bh * 64] }
            }
            0xC3 | 0xC5..=0xCF => return None,
            0xDA => {
                let n = *s.first()? as usize;
                let mut idx = Vec::new();
                for i in 0..n {
                    let (id, t) = (*s.get(1 + i * 2)?, *s.get(2 + i * 2)?);
                    let k = comps.iter().position(|c| c.id == id)?;
                    comps[k].td = (t >> 4 & 3) as usize;
                    comps[k].ta = 4 + (t & 3) as usize;
                    idx.push(k);
                }
                let (ss, se, a) = (*s.get(1 + n * 2)? as usize, (*s.get(2 + n * 2)? as usize).min(63), *s.get(3 + n * 2)?);
                let (ss, se, ah, al) = if prog { (ss, se, a >> 4, (a & 15) as u32) } else { (0, 63, 0, 0) };
                if idx.is_empty() || ss > se || al > 13 { return None }
                let mut b = JBits { d, at, buf: 0, n: 0 };
                let single = idx.len() == 1;
                let (cx, cy) = if single {
                    let c = &comps[idx[0]];
                    ((w * c.h).div_ceil(8 * hm), (h * c.v).div_ceil(8 * vm))
                } else { (w.div_ceil(8 * hm), h.div_ceil(8 * vm)) };
                let mut eob = 0i32;
                for mcu in 0..cx * cy {
                    if restart > 0 && mcu > 0 && mcu % restart == 0 {
                        b.n = 0;
                        while b.at + 1 < d.len() && !(d[b.at] == 0xFF && d[b.at + 1] != 0 && d[b.at + 1] != 0xFF) { b.at += 1 }
                        if !(0xD0..=0xD7).contains(d.get(b.at + 1).unwrap_or(&0)) { break }
                        b.at += 2;
                        eob = 0;
                        for c in &mut comps { c.dc = 0 }
                    }
                    for &k in &idx {
                        let c = &mut comps[k];
                        let (nh, nv) = if single { (1, 1) } else { (c.h, c.v) };
                        for sub in 0..nh * nv {
                            let (bx, by) = (mcu % cx * nh + sub % nh, mcu / cx * nv + sub / nh);
                            let o = (by * c.bw + bx) * 64;
                            let blk = c.coef.get_mut(o..o + 64)?;
                            let mut i = ss;
                            if i == 0 {
                                if ah == 0 { let n = b.code(huff[c.td].as_ref()?); c.dc += b.signed(n.min(15) as u32); blk[0] = (c.dc << al) as i16 }
                                else if b.bit() == 1 { blk[0] |= 1 << al }
                                i = 1;
                            }
                            if se == 0 { continue }
                            let ht = huff[c.ta].as_ref()?;
                            if ah == 0 {
                                if eob > 0 { eob -= 1; continue }
                                while i <= se {
                                    let rs = b.code(ht);
                                    let (r, n) = ((rs >> 4) as usize, (rs & 15) as u32);
                                    if n == 0 {
                                        if r < 15 { eob = (1 << r) - 1 + if r > 0 { b.bits(r as u32) } else { 0 }; break }
                                        i += 16;
                                        continue;
                                    }
                                    i += r;
                                    if i > 63 { break }
                                    blk[ZIG[i] as usize] = (b.signed(n) << al) as i16;
                                    i += 1;
                                }
                                if !prog { eob = 0 }
                            } else {
                                let bit = 1i16 << al;
                                let fix = |v: &mut i16, b: &mut JBits| if b.bit() == 1 && *v & bit == 0 { *v += if *v >= 0 { bit } else { -bit } };
                                if eob == 0 {
                                    while i <= se {
                                        let rs = b.code(ht);
                                        let (mut r, n) = ((rs >> 4) as i32, rs & 15);
                                        let mut val = 0i16;
                                        if n == 0 { if r < 15 { eob = (1 << r) + if r > 0 { b.bits(r as u32) } else { 0 }; break } }
                                        else { val = if b.bit() == 1 { bit } else { -bit } }
                                        while i <= se {
                                            let v = &mut blk[ZIG[i] as usize];
                                            i += 1;
                                            if *v != 0 { fix(v, &mut b) } else { if r == 0 { if val != 0 { *v = val } break } r -= 1 }
                                        }
                                    }
                                }
                                if eob > 0 {
                                    while i <= se { let v = &mut blk[ZIG[i] as usize]; if *v != 0 { fix(v, &mut b) } i += 1 }
                                    eob -= 1;
                                }
                            }
                        }
                    }
                }
                for c in &mut comps { c.dc = 0 }
                at = b.at;
            }
            _ => {}
        }
    }
    if comps.is_empty() { return None }
    let planes: Vec<Vec<u8>> = comps.iter_mut().map(|c| {
        let mut p = vec![0u8; c.bw * c.bh * 64];
        for by in 0..c.bh { for bx in 0..c.bw {
            idct(&c.coef[(by * c.bw + bx) * 64..][..64], &qt[c.q], &mut p[(by * 8 * c.bw + bx) * 8..], c.bw * 8);
        } }
        c.coef = Vec::new();
        p
    }).collect();
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let s = |k: usize| planes[k][y * comps[k].v / vm * comps[k].bw * 8 + x * comps[k].h / hm] as i32;
            px.push(if comps.len() < 3 { s(0) as u32 * 0x10101 } else {
                let (a, b, c) = (s(0), s(1), s(2));
                let (r, g, b) = if adobe == 0 { (a, b, c) } else {
                    let (cb, cr) = (b - 128, c - 128);
                    (a + ((91881 * cr + 32768) >> 16), a - ((22554 * cb + 46802 * cr + 32768) >> 16), a + ((116130 * cb + 32768) >> 16))
                };
                let k = if comps.len() == 4 { s(3) } else { 255 };
                let f = |v: i32| (v.clamp(0, 255) * k / 255) as u32;
                f(r) << 16 | f(g) << 8 | f(b)
            });
        }
    }
    Some(Image { w, h, px })
}

pub fn decode(d: &[u8]) -> Option<Image> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") { png(d) } else if d.starts_with(&[0xFF, 0xD8]) { jpeg(d) } else { None }
}

impl Image {
    /// Box-filter scaling.
    pub fn scaled(&self, w: usize, h: usize) -> Image {
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                let (mut r, mut g, mut b) = (0, 0, 0);
                for yy in y0..y1 { for p in &self.px[yy * self.w + x0..yy * self.w + x1] { r += p >> 16 & 255; g += p >> 8 & 255; b += p & 255 } }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                px.push(r / n << 16 | g / n << 8 | b / n);
            }
        }
        Image { w, h, px }
    }
}

/// Writes a PNG using run-length matches in one fixed-Huffman deflate block.
pub fn encode_png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    struct W { o: Vec<u8>, b: u32, n: u32 }
    impl W {
        fn bits(&mut self, v: u32, n: u32) { self.b |= v << self.n; self.n += n; while self.n >= 8 { self.o.push(self.b as u8); self.b >>= 8; self.n -= 8 } }
        fn code(&mut self, v: u32, n: u32) { self.bits(v.reverse_bits() >> (32 - n), n) }
        fn sym(&mut self, s: u32) { match s { 0..=143 => self.code(48 + s, 8), 144..=255 => self.code(400 + s - 144, 9), 256..=279 => self.code(s - 256, 7), _ => self.code(192 + s - 280, 8) } }
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h { raw.push(if y > 0 { 2 } else { 0 }); for x in 0..w { let p = px[y * w + x].to_be_bytes(); let u = if y > 0 { px[(y - 1) * w + x].to_be_bytes() } else { [0; 4] }; for i in 1..4 { raw.push(p[i].wrapping_sub(u[i])) } } }
    let mut z = W { o: vec![0x78, 1], b: 0, n: 0 };
    z.bits(3, 3);
    let mut i = 0;
    while i < raw.len() {
        let n = if i > 0 { raw[i..raw.len().min(i + 258)].iter().take_while(|&&v| v == raw[i - 1]).count() } else { 0 };
        if n == 258 { z.sym(285); z.code(0, 5); i += 258 }
        else if n >= 3 { let k = n.min(10); z.sym(254 + k as u32); z.code(0, 5); i += k }
        else { z.sym(raw[i] as u32); i += 1 }
    }
    z.sym(256);
    z.bits(0, 7);
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw { a = (a + *v as u32) % 65521; b = (b + a) % 65521 }
    z.o.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |k: &[u8], d: &[u8]| {
        o.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let at = o.len();
        o.extend_from_slice(k);
        o.extend_from_slice(d);
        let mut c = !0u32;
        for v in &o[at..] { c ^= *v as u32; for _ in 0..8 { c = c >> 1 ^ if c & 1 == 1 { 0xEDB88320 } else { 0 } } }
        o.extend_from_slice(&(!c).to_be_bytes());
    };
    let mut hd = Vec::new();
    hd.extend_from_slice(&(w as u32).to_be_bytes());
    hd.extend_from_slice(&(h as u32).to_be_bytes());
    hd.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &hd);
    chunk(b"IDAT", &z.o);
    chunk(b"IEND", &[]);
    o
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn png_round_trip() {
        let (w, h) = (97, 61);
        let px: Vec<u32> = (0..w * h).map(|i| if i % 700 < 500 { 0xFFFFFF } else { (i * 7919) as u32 & 0xFFFFFF }).collect();
        let i = decode(&encode_png(&px, w, h)).unwrap();
        assert_eq!((i.w, i.h), (w, h));
        assert!(i.px == px);
    }
    #[test] fn damaged_images_do_not_panic() {
        let good = encode_png(&vec![0x123456; 400], 20, 20);
        for i in 0..good.len() { let mut b = good.clone(); b[i] ^= 0x55; decode(&b); decode(&good[..i]); }
    }
}
