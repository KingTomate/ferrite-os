//! A TLS 1.3 client as a pure state machine: feed it bytes from the network, send what it puts in `out`.
use crate::crypto::*;
use crate::x509::{self, Scheme};
use alloc::{format, string::String, vec::Vec};

struct Keys { aead: Aead, iv: [u8; 12], seq: u64, secret: Vec<u8> }
impl Keys {
    fn new(secret: Vec<u8>, aes: bool) -> Self {
        let k = expand_label(&secret, "key", &[], if aes { 16 } else { 32 });
        let iv = expand_label(&secret, "iv", &[], 12).try_into().unwrap();
        Keys { aead: if aes { Aead::aes(&k) } else { Aead::chacha(&k) }, iv, seq: 0, secret }
    }
    fn nonce(&mut self) -> [u8; 12] {
        let mut n = self.iv;
        for (a, b) in n[4..].iter_mut().zip(self.seq.to_be_bytes()) { *a ^= b }
        self.seq += 1;
        n
    }
    fn next(&self, aes: bool) -> Keys { Keys::new(expand_label(&self.secret, "traffic upd", &[], 32), aes) }
}

#[derive(PartialEq)]
enum State { Hello, Extensions, Cert, Verify, Finished, Open }

pub struct Tls {
    host: String, now: u64, private: [u8; 32], hash: Sha256, state: State, aes: bool,
    rx: Option<Keys>, tx: Option<Keys>, hs_secret: [u8; 32], client_hs: Vec<u8>, key: Vec<u8>,
    inbuf: Vec<u8>, hsbuf: Vec<u8>,
    pub out: Vec<u8>, pub plain: Vec<u8>, pub closed: bool, pub chain: Vec<Vec<u8>>,
}

fn put(v: &mut Vec<u8>, bytes: usize, f: impl FnOnce(&mut Vec<u8>)) {
    let at = v.len();
    v.resize(at + bytes, 0);
    f(v);
    let l = v.len() - at - bytes;
    for i in 0..bytes { v[at + i] = (l >> (8 * (bytes - 1 - i))) as u8 }
}

struct Rd<'a>(&'a [u8]);
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.0.len() < n { return Err("The site sent a malformed reply.".into()) }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn num(&mut self, n: usize) -> Result<usize, String> { Ok(self.take(n)?.iter().fold(0, |a, &b| a << 8 | b as usize)) }
    fn vec(&mut self, n: usize) -> Result<Rd<'a>, String> { let l = self.num(n)?; Ok(Rd(self.take(l)?)) }
}

impl Tls {
    /// `random` must be fresh secret random bytes; `now` is YYYYMMDDhhmmss in UTC.
    pub fn new(host: &str, random: [u8; 96], now: u64) -> Tls {
        let private: [u8; 32] = random[..32].try_into().unwrap();
        let mut nine = [0; 32];
        nine[0] = 9;
        let public = x25519(&private, &nine);
        let mut m = alloc::vec![1u8];
        put(&mut m, 3, |m| {
            m.extend_from_slice(&[3, 3]);
            m.extend_from_slice(&random[32..64]);
            put(m, 1, |m| m.extend_from_slice(&random[64..]));
            m.extend_from_slice(&[0, 4, 0x13, 1, 0x13, 3, 1, 0]);
            put(m, 2, |m| {
                let mut ext = |id: u16, f: &dyn Fn(&mut Vec<u8>)| { m.extend_from_slice(&id.to_be_bytes()); put(m, 2, f) };
                ext(0, &|m| put(m, 2, |m| { m.push(0); put(m, 2, |m| m.extend_from_slice(host.as_bytes())) }));
                ext(10, &|m| m.extend_from_slice(&[0, 2, 0, 0x1D]));
                ext(13, &|m| m.extend_from_slice(&[0, 18, 4, 3, 5, 3, 8, 4, 8, 5, 8, 6, 4, 1, 5, 1, 6, 1, 2, 1]));
                ext(16, &|m| m.extend_from_slice(b"\0\x09\x08http/1.1"));
                ext(43, &|m| m.extend_from_slice(&[2, 3, 4]));
                ext(45, &|m| m.extend_from_slice(&[1, 1]));
                ext(51, &|m| { m.extend_from_slice(&[0, 36, 0, 0x1D, 0, 32]); m.extend_from_slice(&public) });
            });
        });
        let mut hash = Sha256::new();
        hash.update(&m);
        let mut out = alloc::vec![22, 3, 1];
        put(&mut out, 2, |o| o.extend_from_slice(&m));
        Tls { host: host.into(), now, private, hash, state: State::Hello, aes: false, rx: None, tx: None, hs_secret: [0; 32], client_hs: Vec::new(), key: Vec::new(),
            inbuf: Vec::new(), hsbuf: Vec::new(), out, plain: Vec::new(), closed: false, chain: Vec::new() }
    }
    pub fn ready(&self) -> bool { self.state == State::Open }

    fn record(&mut self, kind: u8, data: &[u8]) {
        let k = self.tx.as_mut().unwrap();
        let mut d = data.to_vec();
        d.push(kind);
        let l = d.len() + 16;
        let head = [23, 3, 3, (l >> 8) as u8, l as u8];
        let n = k.nonce();
        k.aead.seal(&n, &head, &mut d);
        self.out.extend_from_slice(&head);
        self.out.extend_from_slice(&d);
    }
    pub fn send(&mut self, d: &[u8]) { for c in d.chunks(16000) { self.record(23, c) } }

    pub fn feed(&mut self, d: &[u8]) -> Result<(), String> {
        self.inbuf.extend_from_slice(d);
        let buf = core::mem::take(&mut self.inbuf);
        let mut at = 0;
        while buf.len() >= at + 5 && !self.closed {
            let len = u16::from_be_bytes([buf[at + 3], buf[at + 4]]) as usize;
            if len > 16640 { return Err("The site doesn't speak HTTPS on this port.".into()) }
            if buf.len() < at + 5 + len { break }
            let head: [u8; 5] = buf[at..at + 5].try_into().unwrap();
            let body = &buf[at + 5..at + 5 + len];
            at += 5 + len;
            match (head[0], self.rx.as_mut()) {
                (20, _) => {}
                (23, Some(k)) => {
                    let mut b = body.to_vec();
                    let n = k.nonce();
                    if !k.aead.open(&n, &head, &mut b) { return Err("The encrypted connection was damaged.".into()) }
                    while b.last() == Some(&0) { b.pop(); }
                    let kind = b.pop().unwrap_or(0);
                    self.content(kind, &b)?;
                }
                (k, None) => self.content(k, body)?,
                _ => return Err("The site broke the secure connection.".into()),
            }
        }
        self.inbuf = buf[at..].to_vec();
        Ok(())
    }

    fn content(&mut self, kind: u8, b: &[u8]) -> Result<(), String> {
        match kind {
            23 if self.state == State::Open => { self.plain.extend_from_slice(b); Ok(()) }
            21 => match b {
                [_, 0] => { self.closed = true; Ok(()) }
                [_, 70 | 40 | 47, ..] => Err("The site doesn't support TLS 1.3, the only secure protocol this browser speaks.".into()),
                [_, c, ..] => Err(format!("The site refused the secure connection (alert {c}).")),
                _ => Err("The site sent a malformed alert.".into()),
            },
            22 => {
                self.hsbuf.extend_from_slice(b);
                while self.hsbuf.len() >= 4 {
                    let l = 4 + (self.hsbuf[1] as usize) * 65536 + u16::from_be_bytes([self.hsbuf[2], self.hsbuf[3]]) as usize;
                    if l > 200_000 { return Err("The site sent an oversized handshake.".into()) }
                    if self.hsbuf.len() < l { break }
                    let rest = self.hsbuf.split_off(l);
                    let m = core::mem::replace(&mut self.hsbuf, rest);
                    self.handshake(&m)?;
                }
                Ok(())
            }
            _ => Err("The site sent unexpected data.".into()),
        }
    }

    fn derive(&self, secret: &[u8], label: &str) -> Vec<u8> { expand_label(secret, label, &self.hash.clone().finish(), 32) }

    fn handshake(&mut self, m: &[u8]) -> Result<(), String> {
        let mut r = Rd(&m[4..]);
        match (&self.state, m[0]) {
            (State::Hello, 2) => {
                r.num(2)?;
                let random = r.take(32)?;
                if random[..4] == [0xCF, 0x21, 0xAD, 0x74] { return Err("The site needs a key exchange this browser doesn't support.".into()) }
                r.vec(1)?;
                self.aes = match r.num(2)? { 0x1301 => true, 0x1303 => false, _ => return Err("The site doesn't support TLS 1.3, the only secure protocol this browser speaks.".into()) };
                r.num(1)?;
                let mut e = r.vec(2)?;
                let (mut share, mut v13) = (None, false);
                while !e.0.is_empty() {
                    let id = e.num(2)?;
                    let mut x = e.vec(2)?;
                    if id == 43 { v13 = x.num(2)? == 0x0304 }
                    if id == 51 && x.num(2)? == 0x1D { share = Some(<[u8; 32]>::try_from(x.vec(2)?.0).map_err(|_| "The site sent a bad key.")?) }
                }
                let (Some(p), true) = (share, v13) else { return Err("The site doesn't support TLS 1.3, the only secure protocol this browser speaks.".into()) };
                let shared = x25519(&self.private, &p);
                if shared == [0; 32] { return Err("The site sent a bad key.".into()) }
                self.hash.update(m);
                let empty = sha256(&[]);
                let early = hmac(&[0; 32], &[&[0; 32]]);
                self.hs_secret = hmac(&expand_label(&early, "derived", &empty, 32), &[&shared]);
                self.client_hs = self.derive(&self.hs_secret, "c hs traffic");
                self.rx = Some(Keys::new(self.derive(&self.hs_secret, "s hs traffic"), self.aes));
                self.tx = Some(Keys::new(self.client_hs.clone(), self.aes));
                self.state = State::Extensions;
                if !self.hsbuf.is_empty() { return Err("The site sent unexpected data.".into()) }
                return Ok(());
            }
            (State::Extensions, 8) => self.state = State::Cert,
            (State::Cert, 11) => {
                r.vec(1)?;
                let mut list = r.vec(3)?;
                let mut chain = Vec::new();
                while !list.0.is_empty() { chain.push(list.vec(3)?.0.to_vec()); list.vec(2)?; }
                self.key = x509::verify_chain(&chain, &self.host, self.now)?;
                self.chain = chain;
                self.state = State::Verify;
            }
            (State::Verify, 15) => {
                let s = match r.num(2)? {
                    0x0403 => Scheme::Ecdsa(Hash::S256), 0x0503 => Scheme::Ecdsa(Hash::S384),
                    0x0804 => Scheme::Pss(Hash::S256), 0x0805 => Scheme::Pss(Hash::S384), 0x0806 => Scheme::Pss(Hash::S512),
                    _ => return Err("The site used an unsupported signature.".into()),
                };
                let mut msg = alloc::vec![32u8; 64];
                msg.extend_from_slice(b"TLS 1.3, server CertificateVerify\0");
                msg.extend_from_slice(&self.hash.clone().finish());
                if !x509::check(&self.key, s, &msg, r.vec(2)?.0) { return Err("The site could not prove its identity.".into()) }
                self.state = State::Finished;
            }
            (State::Finished, 20) => {
                let fk = expand_label(&self.rx.as_ref().unwrap().secret, "finished", &[], 32);
                if hmac(&fk, &[&self.hash.clone().finish()])[..] != *r.0 { return Err("The secure handshake was tampered with.".into()) }
                self.hash.update(m);
                let master = hmac(&expand_label(&self.hs_secret, "derived", &sha256(&[]), 32), &[&[0; 32]]);
                let (c, s) = (self.derive(&master, "c ap traffic"), self.derive(&master, "s ap traffic"));
                let mut fin = alloc::vec![20, 0, 0, 32];
                fin.extend_from_slice(&hmac(&expand_label(&self.client_hs, "finished", &[], 32), &[&self.hash.clone().finish()]));
                self.out.extend_from_slice(&[20, 3, 3, 0, 1, 1]);
                self.record(22, &fin);
                self.rx = Some(Keys::new(s, self.aes));
                self.tx = Some(Keys::new(c, self.aes));
                self.state = State::Open;
                return Ok(());
            }
            (State::Open, 4) => return Ok(()),
            (State::Open, 24) => {
                self.rx = Some(self.rx.as_ref().unwrap().next(self.aes));
                if r.num(1)? == 1 {
                    self.record(22, &[24, 0, 0, 1, 0]);
                    self.tx = Some(self.tx.as_ref().unwrap().next(self.aes));
                }
                return Ok(());
            }
            _ => return Err("The site sent an unexpected handshake message.".into()),
        }
        self.hash.update(m);
        Ok(())
    }
}
