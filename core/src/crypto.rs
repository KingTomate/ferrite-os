//! SHA-2, HMAC/HKDF, ChaCha20-Poly1305, AES-128-GCM, X25519, RSA and ECDSA signature checks.
use alloc::vec::Vec;

const K512: [u64; 80] = [
0x428a2f98d728ae22,0x7137449123ef65cd,0xb5c0fbcfec4d3b2f,0xe9b5dba58189dbbc,0x3956c25bf348b538,0x59f111f1b605d019,0x923f82a4af194f9b,0xab1c5ed5da6d8118,
0xd807aa98a3030242,0x12835b0145706fbe,0x243185be4ee4b28c,0x550c7dc3d5ffb4e2,0x72be5d74f27b896f,0x80deb1fe3b1696b1,0x9bdc06a725c71235,0xc19bf174cf692694,
0xe49b69c19ef14ad2,0xefbe4786384f25e3,0x0fc19dc68b8cd5b5,0x240ca1cc77ac9c65,0x2de92c6f592b0275,0x4a7484aa6ea6e483,0x5cb0a9dcbd41fbd4,0x76f988da831153b5,
0x983e5152ee66dfab,0xa831c66d2db43210,0xb00327c898fb213f,0xbf597fc7beef0ee4,0xc6e00bf33da88fc2,0xd5a79147930aa725,0x06ca6351e003826f,0x142929670a0e6e70,
0x27b70a8546d22ffc,0x2e1b21385c26c926,0x4d2c6dfc5ac42aed,0x53380d139d95b3df,0x650a73548baf63de,0x766a0abb3c77b2a8,0x81c2c92e47edaee6,0x92722c851482353b,
0xa2bfe8a14cf10364,0xa81a664bbc423001,0xc24b8b70d0f89791,0xc76c51a30654be30,0xd192e819d6ef5218,0xd69906245565a910,0xf40e35855771202a,0x106aa07032bbd1b8,
0x19a4c116b8d2d0c8,0x1e376c085141ab53,0x2748774cdf8eeb99,0x34b0bcb5e19b48a8,0x391c0cb3c5c95a63,0x4ed8aa4ae3418acb,0x5b9cca4f7763e373,0x682e6ff3d6b2b8a3,
0x748f82ee5defb2fc,0x78a5636f43172f60,0x84c87814a1f0ab72,0x8cc702081a6439ec,0x90befffa23631e28,0xa4506cebde82bde9,0xbef9a3f7b2c67915,0xc67178f2e372532b,
0xca273eceea26619c,0xd186b8c721c0c207,0xeada7dd6cde0eb1e,0xf57d4f7fee6ed178,0x06f067aa72176fba,0x0a637dc5a2c898a6,0x113f9804bef90dae,0x1b710b35131c471b,
0x28db77f523047d84,0x32caab7b40c72493,0x3c9ebe0a15c9bebc,0x431d67c49c100d4c,0x4cc5d4becb3e42b6,0x597f299cfc657e2a,0x5fcb6fab3ad6faec,0x6c44198c4a475817];

#[derive(Clone)]
pub struct Sha256 { h: [u32; 8], buf: [u8; 64], n: usize, len: u64 }
impl Default for Sha256 { fn default() -> Self { Self::new() } }
impl Sha256 {
    pub fn new() -> Self {
        Self { h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19], buf: [0; 64], n: 0, len: 0 }
    }
    fn block(&mut self) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes(self.buf[i * 4..i * 4 + 4].try_into().unwrap()) }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            w[i] = w[i - 16].wrapping_add(w[i - 7]).wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3)
                .wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10);
        }
        let mut s = self.h;
        for i in 0..64 {
            // The SHA-256 constants are the top halves of the SHA-512 ones.
            let t1 = s[7].wrapping_add(s[4].rotate_right(6) ^ s[4].rotate_right(11) ^ s[4].rotate_right(25))
                .wrapping_add(s[4] & s[5] ^ !s[4] & s[6]).wrapping_add((K512[i] >> 32) as u32).wrapping_add(w[i]);
            let t2 = (s[0].rotate_right(2) ^ s[0].rotate_right(13) ^ s[0].rotate_right(22)).wrapping_add(s[0] & s[1] ^ s[0] & s[2] ^ s[1] & s[2]);
            s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
        }
        for i in 0..8 { self.h[i] = self.h[i].wrapping_add(s[i]) }
        self.n = 0;
    }
    pub fn update(&mut self, d: &[u8]) {
        self.len += d.len() as u64;
        for &b in d { self.buf[self.n] = b; self.n += 1; if self.n == 64 { self.block() } }
    }
    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.len * 8;
        self.update(&[0x80]);
        while self.n != 56 { self.update(&[0]) }
        self.update(&bits.to_be_bytes());
        let mut o = [0; 32];
        for i in 0..8 { o[i * 4..i * 4 + 4].copy_from_slice(&self.h[i].to_be_bytes()) }
        o
    }
}
pub fn sha256(d: &[u8]) -> [u8; 32] { let mut h = Sha256::new(); h.update(d); h.finish() }

/// SHA-512, or SHA-384 when `short`.
pub fn sha512(d: &[u8], short: bool) -> Vec<u8> {
    let mut h: [u64; 8] = if short {
        [0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4]
    } else {
        [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179]
    };
    let mut m = d.to_vec();
    m.push(0x80);
    while m.len() % 128 != 112 { m.push(0) }
    m.extend_from_slice(&(d.len() as u128 * 8).to_be_bytes());
    for c in m.chunks(128) {
        let mut w = [0u64; 80];
        for i in 0..16 { w[i] = u64::from_be_bytes(c[i * 8..i * 8 + 8].try_into().unwrap()) }
        for i in 16..80 {
            let (a, b) = (w[i - 15], w[i - 2]);
            w[i] = w[i - 16].wrapping_add(w[i - 7]).wrapping_add(a.rotate_right(1) ^ a.rotate_right(8) ^ a >> 7)
                .wrapping_add(b.rotate_right(19) ^ b.rotate_right(61) ^ b >> 6);
        }
        let mut s = h;
        for i in 0..80 {
            let t1 = s[7].wrapping_add(s[4].rotate_right(14) ^ s[4].rotate_right(18) ^ s[4].rotate_right(41))
                .wrapping_add(s[4] & s[5] ^ !s[4] & s[6]).wrapping_add(K512[i]).wrapping_add(w[i]);
            let t2 = (s[0].rotate_right(28) ^ s[0].rotate_right(34) ^ s[0].rotate_right(39)).wrapping_add(s[0] & s[1] ^ s[0] & s[2] ^ s[1] & s[2]);
            s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(s[i]) }
    }
    let mut o: Vec<u8> = h.iter().flat_map(|v| v.to_be_bytes()).collect();
    if short { o.truncate(48) }
    o
}

pub fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha256(key)) } else { k[..key.len()].copy_from_slice(key) }
    let mut h = Sha256::new();
    h.update(&k.map(|b| b ^ 0x36));
    for p in parts { h.update(p) }
    let inner = h.finish();
    let mut h = Sha256::new();
    h.update(&k.map(|b| b ^ 0x5c));
    h.update(&inner);
    h.finish()
}

/// HKDF-Expand-Label from TLS 1.3 (output up to 32 bytes).
pub fn expand_label(secret: &[u8], label: &str, ctx: &[u8], len: usize) -> Vec<u8> {
    let mut i = Vec::new();
    i.extend_from_slice(&(len as u16).to_be_bytes());
    i.push(6 + label.len() as u8);
    i.extend_from_slice(b"tls13 ");
    i.extend_from_slice(label.as_bytes());
    i.push(ctx.len() as u8);
    i.extend_from_slice(ctx);
    i.push(1);
    hmac(secret, &[&i])[..len].to_vec()
}

fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0, |s, (x, y)| s | (x ^ y)) == 0 }

fn chacha_block(key: &[u32; 8], ctr: u32, nonce: &[u32; 3]) -> [u8; 64] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&[0x61707865, 0x3320646e, 0x79622d32, 0x6b206574]);
    s[4..12].copy_from_slice(key);
    s[12] = ctr;
    s[13..].copy_from_slice(nonce);
    let i = s;
    let mut q = |a: usize, b: usize, c: usize, d: usize| {
        s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(7);
    };
    for _ in 0..10 {
        q(0, 4, 8, 12); q(1, 5, 9, 13); q(2, 6, 10, 14); q(3, 7, 11, 15);
        q(0, 5, 10, 15); q(1, 6, 11, 12); q(2, 7, 8, 13); q(3, 4, 9, 14);
    }
    let mut o = [0; 64];
    for n in 0..16 { o[n * 4..n * 4 + 4].copy_from_slice(&s[n].wrapping_add(i[n]).to_le_bytes()) }
    o
}

struct Poly { r: [u64; 3], s: [u64; 2], h: [u64; 3], pad: [u64; 2] }
impl Poly {
    fn new(k: &[u8]) -> Self {
        let g = |i: usize| u64::from_le_bytes(k[i..i + 8].try_into().unwrap());
        let (t0, t1) = (g(0), g(8));
        let r = [t0 & 0xffc0fffffff, (t0 >> 44 | t1 << 20) & 0xfffffc0ffff, t1 >> 24 & 0x00ffffffc0f];
        Poly { r, s: [r[1] * 20, r[2] * 20], h: [0; 3], pad: [g(16), g(24)] }
    }
    /// Absorbs data, zero-padded to 16 bytes.
    fn update(&mut self, d: &[u8]) {
        const M: u64 = 0xfffffffffff;
        for c in d.chunks(16) {
            let mut b = [0u8; 16];
            b[..c.len()].copy_from_slice(c);
            let (t0, t1) = (u64::from_le_bytes(b[..8].try_into().unwrap()), u64::from_le_bytes(b[8..].try_into().unwrap()));
            let h = [self.h[0] + (t0 & M), self.h[1] + ((t0 >> 44 | t1 << 20) & M), self.h[2] + ((t1 >> 24) & 0x3ffffffffff | 1 << 40)];
            let (r, s) = (self.r, self.s);
            let m = |a: u64, b: u64| a as u128 * b as u128;
            let d0 = m(h[0], r[0]) + m(h[1], s[1]) + m(h[2], s[0]);
            let d1 = m(h[0], r[1]) + m(h[1], r[0]) + m(h[2], s[1]) + (d0 >> 44);
            let d2 = m(h[0], r[2]) + m(h[1], r[1]) + m(h[2], r[0]) + (d1 >> 44);
            let h0 = (d0 as u64 & M) + (d2 >> 42) as u64 * 5;
            self.h = [h0 & M, (d1 as u64 & M) + (h0 >> 44), d2 as u64 & 0x3ffffffffff];
        }
    }
    fn finish(self) -> [u8; 16] {
        const M: u64 = 0xfffffffffff;
        const M2: u64 = 0x3ffffffffff;
        let mut h = self.h;
        for _ in 0..2 {
            h[2] += h[1] >> 44; h[1] &= M;
            h[0] += (h[2] >> 42) * 5; h[2] &= M2;
            h[1] += h[0] >> 44; h[0] &= M;
        }
        let g0 = h[0] + 5;
        let g1 = h[1] + (g0 >> 44);
        let g2 = h[2] + (g1 >> 44);
        if g2 >> 42 != 0 { h = [g0 & M, g1 & M, g2 & M2] }
        let v = (h[0] as u128 | (h[1] as u128) << 44).wrapping_add((h[2] as u128) << 88);
        v.wrapping_add(self.pad[0] as u128 | (self.pad[1] as u128) << 64).to_le_bytes()
    }
}

fn aes_sbox() -> [u8; 256] {
    let mut s = [0u8; 256];
    let (mut p, mut q) = (1u8, 1u8);
    loop {
        p = p ^ p << 1 ^ if p & 0x80 != 0 { 0x1B } else { 0 };
        q ^= q << 1; q ^= q << 2; q ^= q << 4;
        if q & 0x80 != 0 { q ^= 9 }
        s[p as usize] = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
        if p == 1 { break }
    }
    s[0] = 0x63;
    s
}

pub struct Aes { rk: [u32; 44], t: [u32; 256], sbox: [u8; 256], gh: [u128; 16] }
impl Aes {
    pub fn new(key: &[u8]) -> Self {
        let sbox = aes_sbox();
        let mut t = [0u32; 256];
        for i in 0..256 {
            let s = sbox[i];
            let d = s << 1 ^ if s & 0x80 != 0 { 0x1B } else { 0 };
            t[i] = u32::from_be_bytes([d, s, s, s ^ d]);
        }
        let mut rk = [0u32; 44];
        for i in 0..4 { rk[i] = u32::from_be_bytes(key[i * 4..i * 4 + 4].try_into().unwrap()) }
        let mut rc = 1u8;
        for i in 4..44 {
            let mut v = rk[i - 1];
            if i % 4 == 0 {
                v = u32::from_be_bytes(v.rotate_left(8).to_be_bytes().map(|b| sbox[b as usize])) ^ (rc as u32) << 24;
                rc = rc << 1 ^ if rc & 0x80 != 0 { 0x1B } else { 0 };
            }
            rk[i] = rk[i - 4] ^ v;
        }
        let mut a = Aes { rk, t, sbox, gh: [0; 16] };
        // gh[n] = H times the polynomial whose top four coefficients are the bits of n
        let mut v = u128::from_be_bytes(a.block([0; 16]));
        for bit in [8usize, 4, 2, 1] { a.gh[bit] = v; v = v >> 1 ^ if v & 1 != 0 { 0xE1 << 120 } else { 0 } }
        for n in 1..16usize { let hi = 1 << n.ilog2(); if n != hi { a.gh[n] = a.gh[hi] ^ a.gh[n ^ hi] } }
        a
    }
    fn block(&self, b: [u8; 16]) -> [u8; 16] {
        let mut s = [0u32; 4];
        for i in 0..4 { s[i] = u32::from_be_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()) ^ self.rk[i] }
        for r in 1..10 {
            let o = s;
            for i in 0..4 {
                s[i] = self.t[(o[i] >> 24) as usize] ^ self.t[(o[(i + 1) & 3] >> 16 & 255) as usize].rotate_right(8)
                    ^ self.t[(o[(i + 2) & 3] >> 8 & 255) as usize].rotate_right(16) ^ self.t[(o[(i + 3) & 3] & 255) as usize].rotate_right(24) ^ self.rk[r * 4 + i];
            }
        }
        let mut out = [0; 16];
        for i in 0..4 {
            let k = self.rk[40 + i].to_be_bytes();
            for j in 0..4 { out[i * 4 + j] = self.sbox[(s[(i + j) & 3] >> (24 - 8 * j) & 255) as usize] ^ k[j] }
        }
        out
    }
    fn ghash(&self, parts: [&[u8]; 3]) -> u128 {
        const fn red() -> [u128; 16] {
            let mut r = [0u128; 16];
            let mut i = 0;
            while i < 16 {
                let mut v = i as u128;
                let mut k = 0;
                while k < 4 { v = v >> 1 ^ if v & 1 != 0 { 0xE1 << 120 } else { 0 }; k += 1 }
                r[i] = v;
                i += 1;
            }
            r
        }
        const R: [u128; 16] = red();
        let mut y = 0u128;
        for p in parts {
            for c in p.chunks(16) {
                let mut b = [0; 16];
                b[..c.len()].copy_from_slice(c);
                let x = y ^ u128::from_be_bytes(b);
                y = 0;
                for i in 0..32 { y = y >> 4 ^ R[(y & 15) as usize]; y ^= self.gh[(x >> (4 * i) & 15) as usize] }
            }
        }
        y
    }
}

/// An AEAD key for either TLS cipher suite.
pub enum Aead { ChaCha([u32; 8]), Aes(alloc::boxed::Box<Aes>) }
impl Aead {
    pub fn chacha(k: &[u8]) -> Self { let mut w = [0; 8]; for i in 0..8 { w[i] = u32::from_le_bytes(k[i * 4..i * 4 + 4].try_into().unwrap()) } Aead::ChaCha(w) }
    pub fn aes(k: &[u8]) -> Self { Aead::Aes(alloc::boxed::Box::new(Aes::new(k))) }
    fn stream(&self, nonce: &[u8; 12], d: &mut [u8]) {
        match self {
            Aead::ChaCha(k) => {
                let n = [0, 4, 8].map(|i| u32::from_le_bytes(nonce[i..i + 4].try_into().unwrap()));
                for (i, c) in d.chunks_mut(64).enumerate() { for (a, b) in c.iter_mut().zip(chacha_block(k, 1 + i as u32, &n)) { *a ^= b } }
            }
            Aead::Aes(a) => for (i, c) in d.chunks_mut(16).enumerate() {
                let mut b = [0; 16];
                b[..12].copy_from_slice(nonce);
                b[12..].copy_from_slice(&(2 + i as u32).to_be_bytes());
                for (a, b) in c.iter_mut().zip(a.block(b)) { *a ^= b }
            },
        }
    }
    fn tag(&self, nonce: &[u8; 12], aad: &[u8], d: &[u8]) -> [u8; 16] {
        let mut l = [0u8; 16];
        match self {
            Aead::ChaCha(k) => {
                let n = [0, 4, 8].map(|i| u32::from_le_bytes(nonce[i..i + 4].try_into().unwrap()));
                l[..8].copy_from_slice(&(aad.len() as u64).to_le_bytes());
                l[8..].copy_from_slice(&(d.len() as u64).to_le_bytes());
                let mut p = Poly::new(&chacha_block(k, 0, &n)[..32]);
                p.update(aad); p.update(d); p.update(&l);
                p.finish()
            }
            Aead::Aes(a) => {
                l[..8].copy_from_slice(&(aad.len() as u64 * 8).to_be_bytes());
                l[8..].copy_from_slice(&(d.len() as u64 * 8).to_be_bytes());
                let mut b = [0; 16];
                b[..12].copy_from_slice(nonce);
                b[15] = 1;
                (a.ghash([aad, d, &l]) ^ u128::from_be_bytes(a.block(b))).to_be_bytes()
            }
        }
    }
    pub fn seal(&self, nonce: &[u8; 12], aad: &[u8], d: &mut Vec<u8>) {
        self.stream(nonce, d);
        let t = self.tag(nonce, aad, d);
        d.extend_from_slice(&t);
    }
    /// Decrypts in place and strips the tag; false if the data was tampered with.
    pub fn open(&self, nonce: &[u8; 12], aad: &[u8], d: &mut Vec<u8>) -> bool {
        if d.len() < 16 { return false }
        let t = d.split_off(d.len() - 16);
        if !same(&t, &self.tag(nonce, aad, d)) { return false }
        self.stream(nonce, d);
        true
    }
}

type Fe = [u64; 5];
const M51: u64 = (1 << 51) - 1;
fn fmul(a: &Fe, b: &Fe) -> Fe {
    let m = |x: u64, y: u64| x as u128 * y as u128;
    let b19 = b.map(|v| v * 19);
    let mut t = [0u128; 5];
    for i in 0..5 { for j in 0..5 { t[(i + j) % 5] += if i + j >= 5 { m(a[i], b19[j]) } else { m(a[i], b[j]) } } }
    let mut o = [0; 5];
    let mut c = 0u128;
    for i in 0..5 { t[i] += c; o[i] = t[i] as u64 & M51; c = t[i] >> 51 }
    o[0] += c as u64 * 19;
    o[1] += o[0] >> 51;
    o[0] &= M51;
    o
}
fn fadd(a: &Fe, b: &Fe) -> Fe { core::array::from_fn(|i| a[i] + b[i]) }
fn fsub(a: &Fe, b: &Fe) -> Fe {
    let mut o: Fe = core::array::from_fn(|i| a[i] + (if i == 0 { M51 - 18 } else { M51 }) * 4 - b[i]);
    let mut c = 0;
    for v in &mut o { *v += c; c = *v >> 51; *v &= M51 }
    o[0] += c * 19;
    o
}
pub fn x25519(scalar: &[u8; 32], point: &[u8; 32]) -> [u8; 32] {
    let mut k = *scalar;
    k[0] &= 248; k[31] = k[31] & 127 | 64;
    let g = |i: usize| u64::from_le_bytes(point[i..i + 8].try_into().unwrap());
    let x1: Fe = [g(0) & M51, g(6) >> 3 & M51, g(12) >> 6 & M51, g(19) >> 1 & M51, g(24) >> 12 & M51];
    let (mut x2, mut z2, mut x3, mut z3) = ([1, 0, 0, 0, 0], [0; 5], x1, [1, 0, 0, 0, 0]);
    let mut sw = 0u64;
    let cswap = |s: u64, a: &mut Fe, b: &mut Fe| for i in 0..5 { let t = 0u64.wrapping_sub(s) & (a[i] ^ b[i]); a[i] ^= t; b[i] ^= t };
    for t in (0..255).rev() {
        let b = (k[t / 8] >> (t % 8) & 1) as u64;
        cswap(sw ^ b, &mut x2, &mut x3);
        cswap(sw ^ b, &mut z2, &mut z3);
        sw = b;
        let (a, b) = (fadd(&x2, &z2), fsub(&x2, &z2));
        let (aa, bb) = (fmul(&a, &a), fmul(&b, &b));
        let e = fsub(&aa, &bb);
        let (da, cb) = (fmul(&fsub(&x3, &z3), &a), fmul(&fadd(&x3, &z3), &b));
        let (s, d) = (fadd(&da, &cb), fsub(&da, &cb));
        x3 = fmul(&s, &s);
        z3 = fmul(&x1, &fmul(&d, &d));
        x2 = fmul(&aa, &bb);
        z2 = fmul(&e, &fadd(&aa, &fmul(&e, &[121665, 0, 0, 0, 0])));
    }
    cswap(sw, &mut x2, &mut x3);
    cswap(sw, &mut z2, &mut z3);
    // z^(p-2)
    let mut inv: Fe = [1, 0, 0, 0, 0];
    for i in (0..255).rev() { inv = fmul(&inv, &inv); if i != 2 && i != 4 { inv = fmul(&inv, &z2) } }
    let mut r = fmul(&x2, &inv);
    for _ in 0..2 { let mut c = 0; for v in &mut r { *v += c; c = *v >> 51; *v &= M51 } r[0] += c * 19 }
    let mut q = (r[0] + 19) >> 51;
    for v in &r[1..] { q = (v + q) >> 51 }
    r[0] += 19 * q;
    let mut c = 0;
    for v in &mut r { *v += c; c = *v >> 51; *v &= M51 }
    let w = [r[0] | r[1] << 51, r[1] >> 13 | r[2] << 38, r[2] >> 26 | r[3] << 25, r[3] >> 39 | r[4] << 12];
    let mut o = [0; 32];
    for i in 0..4 { o[i * 8..i * 8 + 8].copy_from_slice(&w[i].to_le_bytes()) }
    o
}

// ---- Modular arithmetic for signature checks (public data only, so not constant time) ----
type Num<const N: usize> = [u64; N];
pub fn from_be<const N: usize>(b: &[u8]) -> Option<Num<N>> {
    let b = &b[b.iter().position(|&v| v != 0).unwrap_or(b.len())..];
    if b.len() > N * 8 { return None }
    let mut o = [0; N];
    for (i, v) in b.iter().rev().enumerate() { o[i / 8] |= (*v as u64) << (i % 8 * 8) }
    Some(o)
}
fn geq<const N: usize>(a: &Num<N>, b: &Num<N>) -> bool { for i in (0..N).rev() { if a[i] != b[i] { return a[i] > b[i] } } true }
fn sub_in<const N: usize>(a: &mut Num<N>, b: &Num<N>) -> bool {
    let mut br = false;
    for i in 0..N { let (x, c1) = a[i].overflowing_sub(b[i]); let (y, c2) = x.overflowing_sub(br as u64); a[i] = y; br = c1 | c2 }
    br
}
fn add_in<const N: usize>(a: &mut Num<N>, b: &Num<N>) -> bool {
    let mut c = false;
    for i in 0..N { let (x, c1) = a[i].overflowing_add(b[i]); let (y, c2) = x.overflowing_add(c as u64); a[i] = y; c = c1 | c2 }
    c
}
struct Mont<const N: usize> { n: Num<N>, inv: u64, rr: Num<N>, one: Num<N> }
impl<const N: usize> Mont<N> {
    fn new(n: Num<N>) -> Self {
        let mut inv = 1u64;
        for _ in 0..6 { inv = inv.wrapping_mul(2u64.wrapping_sub(n[0].wrapping_mul(inv))) }
        let mut m = Mont { n, inv: inv.wrapping_neg(), rr: [0; N], one: [0; N] };
        let mut x = [0; N];
        x[0] = 1;
        for i in 0..N * 128 { if i == N * 64 { m.one = x } let y = x; x = m.add(&x, &y) }
        m.rr = x;
        m
    }
    fn add(&self, a: &Num<N>, b: &Num<N>) -> Num<N> { let mut o = *a; if add_in(&mut o, b) || geq(&o, &self.n) { sub_in(&mut o, &self.n); } o }
    fn sub(&self, a: &Num<N>, b: &Num<N>) -> Num<N> { let mut o = *a; if sub_in(&mut o, b) { add_in(&mut o, &self.n); } o }
    fn mul(&self, a: &Num<N>, b: &Num<N>) -> Num<N> {
        let mut t = [0u64; N];
        let mut top = 0u64;
        for i in 0..N {
            let mut c = 0u128;
            for j in 0..N { c += t[j] as u128 + a[i] as u128 * b[j] as u128; t[j] = c as u64; c >>= 64 }
            let hi = top as u128 + c;
            let m = t[0].wrapping_mul(self.inv);
            let mut c = (t[0] as u128 + m as u128 * self.n[0] as u128) >> 64;
            for j in 1..N { c += t[j] as u128 + m as u128 * self.n[j] as u128; t[j - 1] = c as u64; c >>= 64 }
            let s = hi + c;
            t[N - 1] = s as u64;
            top = (s >> 64) as u64;
        }
        if top != 0 || geq(&t, &self.n) { sub_in(&mut t, &self.n); }
        t
    }
    fn enter(&self, a: &Num<N>) -> Num<N> { self.mul(a, &self.rr) }
    fn leave(&self, a: &Num<N>) -> Num<N> { let mut o = [0; N]; o[0] = 1; self.mul(a, &o) }
    fn invert(&self, a: &Num<N>) -> Num<N> {
        let mut e = self.n;
        let mut two = [0; N];
        two[0] = 2;
        sub_in(&mut e, &two);
        let mut r = self.one;
        for i in (0..N * 64).rev() { r = self.mul(&r, &r); if e[i / 64] >> (i % 64) & 1 == 1 { r = self.mul(&r, a) } }
        r
    }
}

fn rsa_n<const N: usize>(n: &[u8], e: &[u8], sig: &[u8]) -> Option<Vec<u8>> {
    let (n, s) = (from_be::<N>(n)?, from_be::<N>(sig)?);
    if n[0] & 1 == 0 || geq(&s, &n) || e.len() > 4 { return None }
    let e = e.iter().fold(0u32, |a, &b| a << 8 | b as u32);
    if e < 3 { return None }
    let m = Mont::new(n);
    let s = m.enter(&s);
    let mut r = m.one;
    for i in (0..32).rev() { r = m.mul(&r, &r); if e >> i & 1 == 1 { r = m.mul(&r, &s) } }
    Some(m.leave(&r).iter().rev().flat_map(|v| v.to_be_bytes()).collect())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hash { S256, S384, S512 }
impl Hash {
    pub fn run(self, d: &[u8]) -> Vec<u8> { match self { Hash::S256 => sha256(d).to_vec(), Hash::S384 => sha512(d, true), Hash::S512 => sha512(d, false) } }
}

/// Checks an RSA signature (PSS or PKCS#1 v1.5) with a 2048, 3072 or 4096 bit key.
pub fn rsa_verify(n: &[u8], e: &[u8], sig: &[u8], msg: &[u8], hash: Hash, pss: bool) -> bool {
    let n = &n[n.iter().position(|&v| v != 0).unwrap_or(0)..];
    if sig.len() != n.len() || n[0] < 0x80 { return false }
    let em = match n.len() { 256 => rsa_n::<32>(n, e, sig), 384 => rsa_n::<48>(n, e, sig), 512 => rsa_n::<64>(n, e, sig), _ => None };
    let Some(em) = em else { return false };
    let h = hash.run(msg);
    if !pss {
        let id = match hash { Hash::S256 => 1, Hash::S384 => 2, Hash::S512 => 3 };
        let mut want = alloc::vec![0xFFu8; em.len() - h.len() - 20];
        want[0] = 0; want[1] = 1;
        want.push(0);
        want.extend_from_slice(&[0x30, 17 + h.len() as u8, 0x30, 13, 6, 9, 0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, id, 5, 0, 4, h.len() as u8]);
        want.extend_from_slice(&h);
        return em == want;
    }
    let dbl = em.len() - h.len() - 1;
    if em[em.len() - 1] != 0xBC { return false }
    let mut db = em[..dbl].to_vec();
    let hh = &em[dbl..dbl + h.len()];
    for (i, c) in db.chunks_mut(h.len()).enumerate() {
        let mut s = hh.to_vec();
        s.extend_from_slice(&(i as u32).to_be_bytes());
        for (a, b) in c.iter_mut().zip(hash.run(&s)) { *a ^= b }
    }
    db[0] &= 0x7F;
    let split = dbl - h.len() - 1;
    if db[..split].iter().any(|&b| b != 0) || db[split] != 1 { return false }
    let mut m = alloc::vec![0u8; 8];
    m.extend_from_slice(&h);
    m.extend_from_slice(&db[split + 1..]);
    hash.run(&m) == hh
}

fn hex<const N: usize>(s: &str) -> Num<N> {
    let mut o = [0; N];
    for (i, c) in s.bytes().rev().enumerate() { o[i / 16] |= ((c as char).to_digit(16).unwrap() as u64) << (i % 16 * 4) }
    o
}
struct Curve<const N: usize> { p: Mont<N>, n: Mont<N>, b: Num<N>, g: [Num<N>; 3] }
impl<const N: usize> Curve<N> {
    fn new(p: &str, n: &str, b: &str, x: &str, y: &str) -> Self {
        let p = Mont::new(hex(p));
        Curve { b: p.enter(&hex(b)), g: [p.enter(&hex(x)), p.enter(&hex(y)), p.one], n: Mont::new(hex(n)), p }
    }
    fn double(&self, a: &[Num<N>; 3]) -> [Num<N>; 3] {
        let m = &self.p;
        let (d, g) = (m.mul(&a[2], &a[2]), m.mul(&a[1], &a[1]));
        let b = m.mul(&a[0], &g);
        let t = m.mul(&m.sub(&a[0], &d), &m.add(&a[0], &d));
        let al = m.add(&t, &m.add(&t, &t));
        let b2 = m.add(&b, &b);
        let b4 = m.add(&b2, &b2);
        let x = m.sub(&m.mul(&al, &al), &m.add(&b4, &b4));
        let yz = m.add(&a[1], &a[2]);
        let z = m.sub(&m.sub(&m.mul(&yz, &yz), &g), &d);
        let g2 = m.mul(&g, &g);
        let g4 = m.add(&m.add(&g2, &g2), &m.add(&g2, &g2));
        [x, m.sub(&m.mul(&al, &m.sub(&b4, &x)), &m.add(&g4, &g4)), z]
    }
    fn add(&self, a: &[Num<N>; 3], b: &[Num<N>; 3]) -> [Num<N>; 3] {
        let m = &self.p;
        if a[2] == [0; N] { return *b }
        if b[2] == [0; N] { return *a }
        let (z1, z2) = (m.mul(&a[2], &a[2]), m.mul(&b[2], &b[2]));
        let (u1, u2) = (m.mul(&a[0], &z2), m.mul(&b[0], &z1));
        let (s1, s2) = (m.mul(&a[1], &m.mul(&z2, &b[2])), m.mul(&b[1], &m.mul(&z1, &a[2])));
        if u1 == u2 { return if s1 == s2 { self.double(a) } else { [m.one, m.one, [0; N]] } }
        let (h, r) = (m.sub(&u2, &u1), m.sub(&s2, &s1));
        let h2 = m.mul(&h, &h);
        let h3 = m.mul(&h, &h2);
        let v = m.mul(&u1, &h2);
        let x = m.sub(&m.sub(&m.mul(&r, &r), &h3), &m.add(&v, &v));
        [x, m.sub(&m.mul(&r, &m.sub(&v, &x)), &m.mul(&s1, &h3)), m.mul(&h, &m.mul(&a[2], &b[2]))]
    }
    fn verify(&self, key: &[u8], r: &[u8], s: &[u8], hash: &[u8]) -> bool {
        let f = N * 8;
        if key.len() != 1 + 2 * f || key[0] != 4 { return false }
        let (Some(x), Some(y), Some(r), Some(s)) = (from_be::<N>(&key[1..1 + f]), from_be::<N>(&key[1 + f..]), from_be::<N>(r), from_be::<N>(s)) else { return false };
        let m = &self.p;
        if geq(&x, &m.n) || geq(&y, &m.n) || geq(&r, &self.n.n) || geq(&s, &self.n.n) || r == [0; N] || s == [0; N] { return false }
        let (x, y) = (m.enter(&x), m.enter(&y));
        let three = m.add(&x, &m.add(&x, &x));
        if m.mul(&y, &y) != m.add(&m.sub(&m.mul(&x, &m.mul(&x, &x)), &three), &self.b) { return false }
        let mut z = from_be::<N>(&hash[..hash.len().min(f)]).unwrap();
        if geq(&z, &self.n.n) { sub_in(&mut z, &self.n.n); }
        let w = self.n.invert(&self.n.enter(&s));
        let (u1, u2) = (self.n.mul(&z, &w), self.n.mul(&r, &w));
        let q = [x, y, m.one];
        let both = self.add(&self.g, &q);
        let mut a = [m.one, m.one, [0; N]];
        for i in (0..N * 64).rev() {
            a = self.double(&a);
            match (u1[i / 64] >> (i % 64) & 1, u2[i / 64] >> (i % 64) & 1) { (1, 1) => a = self.add(&a, &both), (1, 0) => a = self.add(&a, &self.g), (0, 1) => a = self.add(&a, &q), _ => {} }
        }
        if a[2] == [0; N] { return false }
        let zi = m.invert(&a[2]);
        let mut x = m.leave(&m.mul(&a[0], &m.mul(&zi, &zi)));
        if geq(&x, &self.n.n) { sub_in(&mut x, &self.n.n); }
        x == r
    }
}
/// Checks an ECDSA signature. The key is an uncompressed point on P-256 (65 bytes) or P-384 (97 bytes).
pub fn ecdsa_verify(key: &[u8], r: &[u8], s: &[u8], hash: &[u8]) -> bool {
    match key.len() {
        65 => Curve::<4>::new("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff", "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
            "5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b", "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296",
            "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5").verify(key, r, s, hash),
        97 => Curve::<6>::new("fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff",
            "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
            "b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef",
            "aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7",
            "3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f").verify(key, r, s, hash),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn h(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }
    #[test] fn sha() {
        assert_eq!(sha256(b"abc").to_vec(), h("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(sha512(b"abc", true), h("cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"));
        assert_eq!(sha512(b"abc", false)[..16], h("ddaf35a193617abacc417349ae204131")[..]);
    }
    #[test] fn hmac_rfc4231() { assert_eq!(hmac(b"Jefe", &[b"what do ya want for nothing?"]).to_vec(), h("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")) }
    #[test] fn x25519_rfc7748() {
        let k = h("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4");
        let u = h("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c");
        assert_eq!(x25519(&k.try_into().unwrap(), &u.try_into().unwrap()).to_vec(), h("c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"));
        let a: [u8; 32] = h("77076d0a7318a57d3c16c17251b26645f4c22f1b2f5c7f3f0e0f7a4c0d1b1c2d").try_into().unwrap();
        let b: [u8; 32] = [7; 32];
        let mut nine = [0; 32]; nine[0] = 9;
        assert_eq!(x25519(&a, &x25519(&b, &nine)), x25519(&b, &x25519(&a, &nine)));
    }
    #[test] fn chacha_rfc8439() {
        let k = Aead::chacha(&h("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f"));
        let n: [u8; 12] = h("070000004041424344454647").try_into().unwrap();
        let aad = h("50515253c0c1c2c3c4c5c6c7");
        let msg = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let mut d = msg.to_vec();
        k.seal(&n, &aad, &mut d);
        assert_eq!(d[d.len() - 16..], h("1ae10b594f09e26a7e902ecbd0600691")[..]);
        let mut bad = d.clone(); bad[3] ^= 1;
        assert!(!k.open(&n, &aad, &mut bad));
        assert!(k.open(&n, &aad, &mut d));
        assert_eq!(d, msg);
    }
    #[test] fn aes_gcm_nist() {
        let k = Aead::aes(&h("feffe9928665731c6d6a8f9467308308"));
        let n: [u8; 12] = h("cafebabefacedbaddecaf888").try_into().unwrap();
        let mut d = h("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39");
        k.seal(&n, &h("feedfacedeadbeeffeedfacedeadbeefabaddad2"), &mut d);
        assert_eq!(d[..8], h("42831ec221777424")[..]);
        assert_eq!(d[d.len() - 16..], h("5bc94fbc3221a5db94fae95ae7121a47")[..]);
    }
    #[test] fn ecdsa_rfc6979() {
        let mut k = vec![4];
        k.extend(h("60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb67903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299"));
        let (r, s) = (h("efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716"), h("f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8"));
        assert!(ecdsa_verify(&k, &r, &s, &sha256(b"sample")));
        assert!(!ecdsa_verify(&k, &r, &s, &sha256(b"Sample")));
    }
}
