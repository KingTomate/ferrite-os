//! Certificate parsing and chain checks against built-in trusted roots.
use crate::crypto::{ecdsa_verify, rsa_verify, Hash};
use alloc::{string::String, vec::Vec};

/// Trusted roots: repeated (u16 length, subject name DER, u16 length, public key info DER).
static ROOTS: &[u8] = include_bytes!("roots.bin");

/// Reads one DER element: (tag, contents, the whole element).
fn tlv<'a>(d: &mut &'a [u8]) -> Option<(u8, &'a [u8], &'a [u8])> {
    let all = *d;
    let (tag, l) = (*all.first()?, *all.get(1)? as usize);
    let (len, at) = if l < 128 { (l, 2) } else {
        let n = l & 127;
        if n == 0 || n > 3 { return None }
        (all.get(2..2 + n)?.iter().fold(0, |a, &b| a << 8 | b as usize), 2 + n)
    };
    let body = all.get(at..at + len)?;
    *d = &all[at + len..];
    Some((tag, body, &all[..at + len]))
}

pub struct Cert<'a> {
    tbs: &'a [u8], issuer: &'a [u8], subject: &'a [u8], key: &'a [u8], sig_oid: &'a [u8], sig: &'a [u8],
    from: u64, to: u64, names: Vec<&'a [u8]>, ca: bool,
}

fn time(tag: u8, b: &[u8]) -> Option<u64> {
    if !b.iter().take(12).all(|c| c.is_ascii_digit()) { return None }
    let n = |s: &[u8]| s.iter().fold(0u64, |a, &c| a * 10 + (c - b'0') as u64);
    if tag == 0x17 { let v = n(b.get(..12)?); Some(v + if v / 10_000_000_000 >= 50 { 19 } else { 20 } * 1_000_000_000_000) }
    else { let v = b.get(..14)?; if !v.iter().all(|c| c.is_ascii_digit()) { return None } Some(n(v)) }
}

pub fn parse(der: &[u8]) -> Option<Cert<'_>> {
    let mut d = der;
    let (outer, mut c, _) = tlv(&mut d)?;
    let (inner, mut t, tbs) = tlv(&mut c)?;
    let (_, mut alg, outer_alg) = tlv(&mut c)?;
    let sig_oid = tlv(&mut alg)?.1;
    let (bits, sig, _) = tlv(&mut c)?;
    // Nothing outside the signed part may be ambiguous.
    if outer != 0x30 || inner != 0x30 || bits != 3 || sig.first() != Some(&0) || !c.is_empty() || !d.is_empty() { return None }
    let sig = &sig[1..];
    if t.first()? == &0xA0 { tlv(&mut t)?; }
    tlv(&mut t)?;
    if tlv(&mut t)?.2 != outer_alg { return None }
    let issuer = tlv(&mut t)?.2;
    let mut v = tlv(&mut t)?.1;
    let (a, b) = (tlv(&mut v)?, tlv(&mut v)?);
    let subject = tlv(&mut t)?.2;
    let key = tlv(&mut t)?.2;
    let mut cert = Cert { tbs, issuer, subject, key, sig_oid, sig, from: time(a.0, a.1)?, to: time(b.0, b.1)?, names: Vec::new(), ca: false };
    while !t.is_empty() {
        let (tag, mut e, _) = tlv(&mut t)?;
        if tag != 0xA3 { continue }
        let mut e = tlv(&mut e)?.1;
        while !e.is_empty() {
            let mut x = tlv(&mut e)?.1;
            let oid = tlv(&mut x)?.1;
            let mut val = tlv(&mut x)?;
            if val.0 == 1 { val = tlv(&mut x)? }
            let mut val = val.1;
            if oid == [0x55, 0x1D, 0x11] {
                let mut s = tlv(&mut val)?.1;
                while !s.is_empty() { let (t, n, _) = tlv(&mut s)?; if t == 0x82 { cert.names.push(n) } }
            } else if oid == [0x55, 0x1D, 0x13] {
                let mut s = tlv(&mut val)?.1;
                if !s.is_empty() { let (t, v, _) = tlv(&mut s)?; cert.ca = t == 1 && v == [0xFF] }
            }
        }
    }
    Some(cert)
}

#[derive(Clone, Copy)]
pub enum Scheme { Rsa(Hash), Pss(Hash), Ecdsa(Hash) }

/// Checks a signature against a DER public key.
pub fn check(spki: &[u8], scheme: Scheme, msg: &[u8], sig: &[u8]) -> bool {
    (|| {
        let mut s = spki;
        let mut s = tlv(&mut s)?.1;
        let mut alg = tlv(&mut s)?.1;
        let oid = tlv(&mut alg)?.1;
        let key = tlv(&mut s)?.1.get(1..)?;
        let rsa = oid == [0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 1, 1, 1];
        let ec = oid == [0x2A, 0x86, 0x48, 0xCE, 0x3D, 2, 1];
        match scheme {
            Scheme::Rsa(h) | Scheme::Pss(h) if rsa => {
                let mut k = key;
                let mut k = tlv(&mut k)?.1;
                let (n, e) = (tlv(&mut k)?.1, tlv(&mut k)?.1);
                Some(rsa_verify(n, e, sig, msg, h, matches!(scheme, Scheme::Pss(_))))
            }
            Scheme::Ecdsa(h) if ec => {
                let mut s = sig;
                let (tag, mut s, _) = tlv(&mut s)?;
                let ((a, r, _), (b, v, _)) = (tlv(&mut s)?, tlv(&mut s)?);
                if tag != 0x30 || a != 2 || b != 2 || !s.is_empty() { return None }
                Some(ecdsa_verify(key, r, v, &h.run(msg)))
            }
            _ => None,
        }
    })().unwrap_or(false)
}

fn scheme(oid: &[u8]) -> Option<Scheme> {
    Some(match oid {
        [0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 1, 1, 11] => Scheme::Rsa(Hash::S256),
        [0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 1, 1, 12] => Scheme::Rsa(Hash::S384),
        [0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 1, 1, 13] => Scheme::Rsa(Hash::S512),
        [0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3, 2] => Scheme::Ecdsa(Hash::S256),
        [0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3, 3] => Scheme::Ecdsa(Hash::S384),
        _ => return None,
    })
}

fn host_matches(name: &[u8], host: &str) -> bool {
    let Ok(n) = core::str::from_utf8(name) else { return false };
    if let Some(rest) = n.strip_prefix("*.") { host.split_once('.').is_some_and(|(h, r)| !h.is_empty() && r.eq_ignore_ascii_case(rest)) }
    else { n.eq_ignore_ascii_case(host) }
}

/// Verifies a server's chain (leaf first). `now` is YYYYMMDDhhmmss. Returns the leaf's public key.
pub fn verify_chain(chain: &[Vec<u8>], host: &str, now: u64) -> Result<Vec<u8>, String> {
    let certs: Vec<Cert> = chain.iter().filter_map(|c| parse(c)).collect();
    if certs.is_empty() || certs.len() != chain.len() { return Err("The site's certificate could not be read.".into()) }
    if !certs[0].names.iter().any(|n| host_matches(n, host)) { return Err("The certificate belongs to a different site.".into()) }
    let mut cur = &certs[0];
    for depth in 0..6 {
        if now < cur.from || now > cur.to { return Err("The site's certificate has expired or isn't valid yet. Check the clock in Settings.".into()) }
        if depth > 0 && !cur.ca { return Err("The certificate chain is invalid.".into()) }
        let s = scheme(cur.sig_oid).ok_or("The certificate uses an unsupported signature.")?;
        let mut r = ROOTS;
        while r.len() > 4 {
            let mut next = || { let l = u16::from_le_bytes([r[0], r[1]]) as usize; let v = &r[2..2 + l]; r = &r[2 + l..]; v };
            let (name, key) = (next(), next());
            if name == cur.subject && key == cur.key { return Ok(certs[0].key.to_vec()) }
            if name == cur.issuer && check(key, s, cur.tbs, cur.sig) { return Ok(certs[0].key.to_vec()) }
        }
        match certs.iter().skip(1).find(|c| c.subject == cur.issuer && c.key != cur.key && check(c.key, s, cur.tbs, cur.sig)) {
            Some(c) => cur = c,
            None => break,
        }
    }
    Err("The certificate was issued by an unknown authority.".into())
}
