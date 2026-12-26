//! Network: Intel e1000 driver, ARP, IPv4, DHCP, DNS, TCP and an HTTP(S) client on a tiny async executor.
use crate::{arch::{ms, tsc}, mem, pci::Dev};
use alloc::{boxed::Box, collections::BTreeMap, format, rc::Rc, string::{String, ToString}, vec::Vec};
use core::{cell::RefCell, future::Future, pin::Pin, task::{Context, Poll, Waker}};
use ferrite_core::{crypto::Sha256, img, tls::Tls};

type Ip = [u8; 4];
const RX: usize = 64;
const TX: usize = 32;
struct Nic { base: *mut u32, rx: *mut [u64; 2], tx: *mut [u64; 2], rxb: *mut u8, txb: *mut u8, rn: usize, tn: usize, mac: [u8; 6] }
impl Nic {
    fn r(&self, o: usize) -> u32 { unsafe { self.base.byte_add(o).read_volatile() } }
    fn w(&self, o: usize, v: u32) { unsafe { self.base.byte_add(o).write_volatile(v) } }
    fn new(devs: &[Dev]) -> Option<Nic> {
        let d = devs.iter().find(|d| d.vendor == 0x8086 && matches!(d.device, 0x100E | 0x1004 | 0x100F | 0x10D3))?;
        d.enable();
        let page = |n| { let p = mem::alloc_pages(n); unsafe { p.write_bytes(0, n * 4096) }; p };
        let mut n = Nic { base: d.bar(0) as *mut u32, rx: page(1) as _, tx: page(1) as _, rxb: page(RX / 2), txb: page(TX / 2), rn: 0, tn: 0, mac: [0; 6] };
        n.w(0xD8, !0);
        n.w(0, n.r(0) | 1 << 26);
        let t = ms();
        while ms() < t + 12 { core::hint::spin_loop() }
        n.w(0xD8, !0);
        n.w(0, (n.r(0) | 0x40) & !(1 << 3 | 1 << 31 | 1 << 7));
        let (l, h) = (n.r(0x5400), n.r(0x5404));
        n.mac[..4].copy_from_slice(&l.to_le_bytes());
        n.mac[4..].copy_from_slice(&h.to_le_bytes()[..2]);
        for i in 0..128 { n.w(0x5200 + i * 4, 0) }
        unsafe { for i in 0..RX { *n.rx.add(i) = [n.rxb as u64 + i as u64 * 2048, 0] } }
        for (o, v) in [(0x2800, n.rx as u64 as u32), (0x2804, (n.rx as u64 >> 32) as u32), (0x2808, RX as u32 * 16), (0x2810, 0), (0x2818, RX as u32 - 1), (0x100, 0x0400_8002 | 1 << 15),
            (0x3800, n.tx as u64 as u32), (0x3804, (n.tx as u64 >> 32) as u32), (0x3808, TX as u32 * 16), (0x3810, 0), (0x3818, 0), (0x410, 0x0060_200A), (0x400, 0x0004_010A)] { n.w(o, v) }
        Some(n)
    }
    fn send(&mut self, d: &[u8]) {
        unsafe {
            let desc = self.tx.add(self.tn);
            let t = ms();
            while (*desc)[0] != 0 && (desc as *const u64).add(1).read_volatile() >> 32 & 1 == 0 { if ms() > t + 50 { return } }
            let b = self.txb.add(self.tn * 2048);
            mem::copy(b, d.as_ptr(), d.len());
            if d.len() < 60 { b.add(d.len()).write_bytes(0, 60 - d.len()) }
            (desc as *mut [u64; 2]).write_volatile([b as u64, d.len().max(60) as u64 | 0x0B << 24]);
        }
        self.tn = (self.tn + 1) % TX;
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.w(0x3818, self.tn as u32);
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        unsafe {
            let desc = (self.rx.add(self.rn) as *mut u64).add(1);
            let v = desc.read_volatile();
            if v >> 32 & 1 == 0 { return None }
            let p = core::slice::from_raw_parts(self.rxb.add(self.rn * 2048), (v as usize & 0xFFFF).min(2048)).to_vec();
            desc.write_volatile(0);
            self.w(0x2818, self.rn as u32);
            self.rn = (self.rn + 1) % RX;
            Some(p)
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum St { SynSent, Open, Closed, Failed }
struct Sock { ip: Ip, rport: u16, st: St, snd: u32, una: u32, rcv: u32, rx: Vec<u8>, tx: Vec<u8>, inflight: usize, sent_at: u64, tries: u32, fin: bool, fin_rx: bool, window: usize, adv: usize }
const WINDOW: usize = 65535;

pub struct Net {
    nic: Nic, pub ip: Ip, mask: Ip, gw: Ip, dns: Ip, arp: BTreeMap<Ip, [u8; 6]>, socks: BTreeMap<u16, Sock>, port: u16, names: BTreeMap<String, Ip>,
    dhcp_at: u64, dhcp_id: u32, offer: Option<(Ip, Ip)>, answers: BTreeMap<u16, Option<Ip>>, tasks: Vec<Pin<Box<dyn Future<Output = ()>>>>, pub rx_bytes: u64, pub tx_bytes: u64,
}
static mut NET: Option<Net> = None;
pub fn net() -> Option<&'static mut Net> { unsafe { NET.as_mut() } }
pub fn init(devs: &[Dev]) {
    let Some(nic) = Nic::new(devs) else { crate::log!("net: no supported card"); return };
    crate::log!("net: {:02x?}", nic.mac);
    let r = random();
    unsafe { NET = Some(Net { nic, ip: [0; 4], mask: [0; 4], gw: [0; 4], dns: [0; 4], arp: BTreeMap::new(), socks: BTreeMap::new(), port: 49152 + (r[0] as u16) * 16, names: BTreeMap::new(),
        dhcp_at: 0, dhcp_id: u32::from_le_bytes(r[4..8].try_into().unwrap()), offer: None, answers: BTreeMap::new(), tasks: Vec::new(), rx_bytes: 0, tx_bytes: 0 }) }
}

/// Fresh random bytes from the CPU's generator, mixed with timing.
pub fn random() -> [u8; 96] {
    static mut POOL: [u8; 32] = [0; 32];
    let mut o = [0; 96];
    let rdrand = core::arch::x86_64::__cpuid(1).ecx >> 30 & 1 == 1;
    for c in o.chunks_mut(32) {
        let mut h = Sha256::new();
        unsafe { h.update(&POOL) }
        for _ in 0..16 {
            let mut v = 0u64;
            if rdrand { unsafe { core::arch::asm!("rdrand {}", inout(reg) v) } }
            h.update(&v.to_le_bytes());
            h.update(&tsc().to_le_bytes());
        }
        let d = h.finish();
        c.copy_from_slice(&d);
        unsafe { POOL = ferrite_core::crypto::hmac(&d, &[b"next"]) }
    }
    o
}

fn sum(parts: &[&[u8]]) -> u16 {
    let mut s = 0u32;
    for p in parts { for c in p.chunks(2) { s += (c[0] as u32) << 8 | *c.get(1).unwrap_or(&0) as u32 } }
    while s >> 16 != 0 { s = (s & 0xFFFF) + (s >> 16) }
    !(s as u16)
}

impl Net {
    fn frame(&mut self, mac: [u8; 6], kind: u16, body: &[u8]) {
        let mut f = Vec::with_capacity(14 + body.len());
        f.extend_from_slice(&mac);
        f.extend_from_slice(&self.nic.mac);
        f.extend_from_slice(&kind.to_be_bytes());
        f.extend_from_slice(body);
        self.tx_bytes += f.len() as u64;
        self.nic.send(&f);
    }
    fn arp(&mut self, op: u8, mac: [u8; 6], ip: Ip) {
        let mut b = Vec::from([0, 1, 8, 0, 6, 4, 0, op]);
        b.extend_from_slice(&self.nic.mac);
        b.extend_from_slice(&self.ip);
        b.extend_from_slice(&if op == 1 { [0; 6] } else { mac });
        b.extend_from_slice(&ip);
        self.frame(mac, 0x0806, &b);
    }
    fn ipv4(&mut self, to: Ip, proto: u8, body: &[u8]) {
        let hop = if (0..4).all(|i| to[i] & self.mask[i] == self.ip[i] & self.mask[i]) { to } else { self.gw };
        let mac = if to == [255; 4] { [255; 6] } else {
            match self.arp.get(&hop) { Some(m) => *m, None => return self.arp(1, [255; 6], hop) } // retransmission resends later
        };
        let mut h = Vec::from([0x45, 0, 0, 0, 0, 0, 0x40, 0, 64, proto, 0, 0]);
        h[2..4].copy_from_slice(&(20 + body.len() as u16).to_be_bytes());
        h.extend_from_slice(&self.ip);
        h.extend_from_slice(&to);
        let c = sum(&[&h]);
        h[10..12].copy_from_slice(&c.to_be_bytes());
        h.extend_from_slice(body);
        self.frame(mac, 0x0800, &h);
    }
    fn udp(&mut self, to: Ip, sp: u16, dp: u16, d: &[u8]) {
        let mut b = Vec::new();
        for v in [sp, dp, 8 + d.len() as u16, 0] { b.extend_from_slice(&v.to_be_bytes()) }
        b.extend_from_slice(d);
        self.ipv4(to, 17, &b);
    }
    fn dhcp(&mut self) {
        let mut d = alloc::vec![0u8; 240];
        d[..4].copy_from_slice(&[1, 1, 6, 0]);
        d[4..8].copy_from_slice(&self.dhcp_id.to_be_bytes());
        d[10] = 0x80;
        d[28..34].copy_from_slice(&self.nic.mac);
        d[236..].copy_from_slice(&[99, 130, 83, 99]);
        match self.offer {
            None => d.extend_from_slice(&[53, 1, 1]),
            Some((ip, srv)) => { d.extend_from_slice(&[53, 1, 3, 50, 4]); d.extend_from_slice(&ip); d.extend_from_slice(&[54, 4]); d.extend_from_slice(&srv) }
        }
        d.extend_from_slice(&[55, 3, 1, 3, 6, 12, 7]);
        d.extend_from_slice(b"ferrite");
        d.push(255);
        let mine = core::mem::replace(&mut self.ip, [0; 4]);
        self.udp([255; 4], 68, 67, &d);
        self.ip = mine;
    }
    fn on_dhcp(&mut self, d: &[u8]) {
        if d.len() < 240 || d[4..8] != self.dhcp_id.to_be_bytes() || self.ip != [0; 4] { return }
        let yours: Ip = d[16..20].try_into().unwrap();
        let (mut kind, mut srv, mut o) = (0, [0; 4], &d[240..]);
        let (mut mask, mut gw, mut dns) = ([255, 255, 255, 0], [0; 4], [0; 4]);
        while o.len() > 2 && o[0] != 255 {
            if o[0] == 0 { o = &o[1..]; continue }
            let l = o[1] as usize;
            let Some(v) = o.get(2..2 + l) else { break };
            let ip = || -> Ip { v.get(..4).map_or([0; 4], |v| v.try_into().unwrap()) };
            match o[0] { 53 => kind = *v.first().unwrap_or(&0), 54 => srv = ip(), 1 => mask = ip(), 3 => gw = ip(), 6 => dns = ip(), _ => {} }
            o = &o[2 + l..];
        }
        if kind == 2 && self.offer.is_none() { self.offer = Some((yours, srv)); self.dhcp() }
        else if kind == 5 {
            (self.ip, self.mask, self.gw, self.dns) = (yours, mask, gw, dns);
            crate::log!("net: address {:?} gateway {:?} dns {:?}", yours, gw, dns);
            self.arp(1, [255; 6], gw);
        }
    }
    fn on_dns(&mut self, d: &[u8]) {
        let mut go = || -> Option<()> {
            let id = u16::from_be_bytes([*d.first()?, *d.get(1)?]);
            if !matches!(self.answers.get(&id), Some(None)) { return None }
            let n = u16::from_be_bytes([*d.get(6)?, *d.get(7)?]);
            let skip = |mut i: usize| -> Option<usize> { loop { let l = *d.get(i)? as usize; if l == 0 { return Some(i + 1) } if l >= 192 { return Some(i + 2) } i += l + 1 } };
            let mut i = skip(12)? + 4;
            for _ in 0..n {
                i = skip(i)?;
                let (t, l) = (u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]), u16::from_be_bytes([*d.get(i + 8)?, *d.get(i + 9)?]) as usize);
                if t == 1 && l == 4 { self.answers.insert(id, Some(d.get(i + 10..i + 14)?.try_into().ok()?)); return Some(()) }
                i += 10 + l;
            }
            self.answers.insert(id, Some([0; 4]));
            Some(())
        };
        go();
    }
    fn tcp(&mut self, lport: u16, seq: u32, flags: u8, d: &[u8]) {
        let Some(s) = self.socks.get_mut(&lport) else { return };
        let win = WINDOW - s.rx.len().min(WINDOW);
        s.adv = win;
        let (ip, mut h) = (s.ip, Vec::with_capacity(24 + d.len()));
        h.extend_from_slice(&lport.to_be_bytes());
        h.extend_from_slice(&s.rport.to_be_bytes());
        h.extend_from_slice(&seq.to_be_bytes());
        h.extend_from_slice(&s.rcv.to_be_bytes());
        let syn = flags & 2 != 0;
        h.extend_from_slice(&[if syn { 0x60 } else { 0x50 }, flags]);
        h.extend_from_slice(&(win as u16).to_be_bytes());
        h.extend_from_slice(&[0; 4]);
        if syn { h.extend_from_slice(&[2, 4, 5, 180]) }
        h.extend_from_slice(d);
        let c = sum(&[&self.ip, &ip, &[0, 6], &(h.len() as u16).to_be_bytes(), &h]);
        h[16..18].copy_from_slice(&c.to_be_bytes());
        self.ipv4(ip, 6, &h);
    }
    fn on_tcp(&mut self, from: Ip, p: &[u8]) {
        if p.len() < 20 { return }
        let (rp, lp) = (u16::from_be_bytes([p[0], p[1]]), u16::from_be_bytes([p[2], p[3]]));
        let (seq, ack) = (u32::from_be_bytes(p[4..8].try_into().unwrap()), u32::from_be_bytes(p[8..12].try_into().unwrap()));
        let (off, fl) = ((p[12] >> 4) as usize * 4, p[13]);
        let Some(mut d) = p.get(off.max(20)..) else { return };
        let Some(s) = self.socks.get_mut(&lp) else { return };
        if s.ip != from || s.rport != rp { return }
        s.window = u16::from_be_bytes([p[14], p[15]]) as usize;
        if fl & 4 != 0 { if s.st == St::SynSent && ack != s.snd { return } s.st = if s.st == St::SynSent { St::Failed } else { St::Closed }; return }
        if s.st == St::SynSent {
            if fl & 0x12 != 0x12 || ack != s.snd { return }
            s.rcv = seq.wrapping_add(1);
            s.una = ack;
            s.st = St::Open;
            let q = s.snd;
            return self.tcp(lp, q, 0x10, &[]);
        }
        if fl & 0x10 != 0 {
            let n = ack.wrapping_sub(s.una) as usize;
            if n > 0 && n <= s.inflight + 1 {
                let k = n.min(s.inflight);
                s.tx.drain(..k);
                s.inflight -= k;
                s.una = ack;
                s.tries = 0;
                s.sent_at = ms();
            }
        }
        let len = d.len();
        if len > 0 || fl & 1 != 0 {
            let old = s.rcv.wrapping_sub(seq) as i32;
            if old >= 0 {
                let whole = old as usize;
                if whole < len { d = &d[whole..]; s.rx.extend_from_slice(d); s.rcv = s.rcv.wrapping_add(d.len() as u32) }
                if fl & 1 != 0 && !s.fin_rx && s.rcv == seq.wrapping_add(len as u32) { s.rcv = s.rcv.wrapping_add(1); s.fin_rx = true }
            }
            let q = s.snd;
            self.tcp(lp, q, 0x10, &[]);
        }
    }
    fn packet(&mut self, f: &[u8]) {
        self.rx_bytes += f.len() as u64;
        if f.len() < 34 { return }
        let b = &f[14..];
        match u16::from_be_bytes([f[12], f[13]]) {
            0x0806 if b.len() >= 28 => {
                let (mac, ip): ([u8; 6], Ip) = (b[8..14].try_into().unwrap(), b[14..18].try_into().unwrap());
                self.arp.insert(ip, mac);
                if b[7] == 1 && b[24..28] == self.ip && self.ip != [0; 4] { self.arp(2, mac, ip) }
            }
            0x0800 => {
                let (hl, tl) = ((b[0] & 15) as usize * 4, u16::from_be_bytes([b[2], b[3]]) as usize);
                if hl < 20 || tl < hl || tl > b.len() { return }
                let from: Ip = b[12..16].try_into().unwrap();
                let p = &b[hl..tl];
                match b[9] {
                    6 => self.on_tcp(from, p),
                    17 if p.len() > 8 => match u16::from_be_bytes([p[0], p[1]]) { 67 => self.on_dhcp(&p[8..]), 53 => self.on_dns(&p[8..]), _ => {} },
                    1 if p.len() >= 8 && p[0] == 8 => {
                        let mut r = p.to_vec();
                        r[0] = 0; r[2] = 0; r[3] = 0;
                        let c = sum(&[&r]);
                        r[2..4].copy_from_slice(&c.to_be_bytes());
                        self.ipv4(from, 1, &r);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn pump(&mut self) {
        for _ in 0..256 { let Some(p) = self.nic.recv() else { break }; self.packet(&p) }
        let now = ms();
        if self.ip == [0; 4] && now >= self.dhcp_at { self.dhcp_at = now + 2000; self.offer = None; self.dhcp() }
        let ports: Vec<u16> = self.socks.keys().copied().collect();
        for p in ports {
            let s = self.socks.get_mut(&p).unwrap();
            let late = now > s.sent_at + (300 << s.tries.min(4));
            if s.st == St::SynSent {
                if late { s.tries += 1; s.sent_at = now; if s.tries > 6 { s.st = St::Failed } else { let q = s.snd.wrapping_sub(1); self.tcp(p, q, 2, &[]) } }
                continue;
            }
            if s.st != St::Open { continue }
            if s.inflight > 0 && late { s.tries += 1; s.snd = s.una; s.inflight = 0; if s.tries > 8 { s.st = St::Closed; continue } }
            let mut out = Vec::new();
            while s.inflight < s.tx.len() && s.inflight < s.window.min(32768) {
                let n = (s.tx.len() - s.inflight).min(1460);
                out.push((s.snd, s.tx[s.inflight..s.inflight + n].to_vec()));
                s.inflight += n;
                s.snd = s.snd.wrapping_add(n as u32);
                s.sent_at = now;
            }
            // Tell the sender when a nearly full window has opened again.
            let reopen = s.adv < 16384 && WINDOW - s.rx.len().min(WINDOW) > 32768;
            let q = s.snd;
            for (q, d) in out { self.tcp(p, q, 0x18, &d) }
            if reopen { self.tcp(p, q, 0x10, &[]) }
        }
    }
    pub fn spawn(&mut self, f: impl Future<Output = ()> + 'static) { self.tasks.push(Box::pin(f)) }
}

/// Moves packets and runs network tasks; call often.
pub fn poll() {
    let Some(n) = net() else { return };
    for _ in 0..4 {
        n.pump();
        if n.tasks.is_empty() { return }
        let mut cx = Context::from_waker(Waker::noop());
        let mut t = core::mem::take(&mut n.tasks);
        t.retain_mut(|f| f.as_mut().poll(&mut cx).is_pending());
        t.append(&mut n.tasks);
        n.tasks = t;
    }
    n.pump();
}
pub fn busy() -> bool { net().is_some_and(|n| !n.tasks.is_empty()) }

async fn until<T>(limit: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = ms() + limit;
    core::future::poll_fn(move |_| match f() { Some(v) => Poll::Ready(Some(v)), None if ms() > end => Poll::Ready(None), None => Poll::Pending }).await
}

pub async fn resolve(host: &str) -> Result<Ip, String> {
    let n = net().ok_or("This PC has no network card.")?;
    if until(8000, || if net()?.ip != [0; 4] { Some(()) } else { None }).await.is_none() { return Err("You're not connected to the internet.".into()) }
    let parts: Vec<u8> = host.split('.').filter_map(|p| p.parse().ok()).collect();
    if parts.len() == 4 && host.split('.').count() == 4 { return Ok(parts.try_into().unwrap()) }
    if let Some(ip) = n.names.get(host) { return Ok(*ip) }
    if host.is_empty() || host.split('.').any(|l| l.is_empty() || l.len() > 63) { return Err(format!("\"{host}\" isn't a valid address.")) }
    let r = random();
    let id = u16::from_le_bytes([r[0], r[1]]);
    let mut q = Vec::new();
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for l in host.split('.') { q.push(l.len() as u8); q.extend_from_slice(l.as_bytes()) }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    n.answers.insert(id, None);
    for t in [400, 1000, 2000, 3000] {
        let n = net().unwrap();
        let dns = n.dns;
        n.udp(dns, 50000 + id % 10000, 53, &q);
        if let Some(ip) = until(t, || *net()?.answers.get(&id)?).await {
            let n = net().unwrap();
            n.answers.remove(&id);
            if ip == [0; 4] { break }
            n.names.insert(host.into(), ip);
            return Ok(ip);
        }
    }
    net().unwrap().answers.remove(&id);
    Err(format!("The site \"{host}\" could not be found."))
}

struct Conn(u16);
impl Conn {
    async fn open(ip: Ip, port: u16) -> Result<Conn, String> {
        let n = net().unwrap();
        loop { n.port = if n.port < 49152 || n.port == 65535 { 49152 } else { n.port + 1 }; if !n.socks.contains_key(&n.port) { break } }
        let lp = n.port;
        let iss = u32::from_le_bytes(random()[..4].try_into().unwrap());
        n.socks.insert(lp, Sock { ip, rport: port, st: St::SynSent, snd: iss.wrapping_add(1), una: iss, rcv: 0, rx: Vec::new(), tx: Vec::new(), inflight: 0, sent_at: ms(), tries: 0, fin: false, fin_rx: false, window: 1460, adv: WINDOW });
        let c = Conn(lp);
        n.tcp(lp, iss, 2, &[]);
        let ok = until(12000, || match net()?.socks.get(&lp)?.st { St::SynSent => None, s => Some(s == St::Open) }).await;
        if ok == Some(true) { Ok(c) } else { Err("The site isn't responding.".into()) }
    }
    fn write(&self, d: &[u8]) { if let Some(s) = net().unwrap().socks.get_mut(&self.0) { s.tx.extend_from_slice(d) } }
    /// Waits for data; an empty result means the connection ended.
    async fn read(&self) -> Result<Vec<u8>, String> {
        until(20000, || {
            let s = net()?.socks.get_mut(&self.0)?;
            if !s.rx.is_empty() { Some(core::mem::take(&mut s.rx)) } else if s.fin_rx || s.st != St::Open { Some(Vec::new()) } else { None }
        }).await.ok_or_else(|| "The site took too long to answer.".to_string())
    }
}
impl Drop for Conn {
    fn drop(&mut self) {
        let Some(n) = net() else { return };
        if let Some(s) = n.socks.get_mut(&self.0) { if s.st == St::Open && !s.fin { s.fin = true; let q = s.snd; n.tcp(self.0, q, 0x14, &[]) } }
        n.socks.remove(&self.0);
    }
}

#[derive(Clone, Default)]
pub struct Reply { pub url: String, pub status: u32, pub kind: String, pub body: Vec<u8>, pub secure: bool }
/// Shared between a running download and the app that waits for it.
#[derive(Default)]
pub struct Job { pub done: Option<Result<Reply, String>>, pub bytes: usize, pub cancel: bool }
pub type JobRef = Rc<RefCell<Job>>;

/// Splits a URL into (https, host, port, path).
pub fn split_url(u: &str) -> Option<(bool, &str, u16, &str)> {
    let (tls, rest) = if let Some(r) = u.strip_prefix("https://") { (true, r) } else { (false, u.strip_prefix("http://")?) };
    let rest = rest.split('#').next()?;
    let i = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(i);
    let (host, port) = match host.rsplit_once(':') { Some((h, p)) => (h, p.parse().ok()?), None => (host, if tls { 443 } else { 80 }) };
    if host.is_empty() || host.contains('@') || !host.is_ascii() || host.bytes().any(|b| b <= 32) { None } else { Some((tls, host, port, path)) }
}
/// Resolves a link relative to the page it is on.
pub fn absolute(base: &str, link: &str) -> String {
    let link = link.trim();
    if link.starts_with("http://") || link.starts_with("https://") || link.starts_with("about:") { return link.into() }
    let Some((tls, _, _, _)) = split_url(base) else { return link.into() };
    if link.starts_with("//") { return format!("{}{link}", if tls { "https:" } else { "http:" }) }
    let bare = base.split(['#', '?']).next().unwrap();
    let start = bare.find("://").unwrap() + 3;
    let host_end = bare[start..].find('/').map_or(bare.len(), |i| start + i);
    if link.starts_with('/') { return format!("{}{link}", &bare[..host_end]) }
    if link.starts_with('?') { return format!("{bare}{link}") }
    if link.starts_with('#') || link.is_empty() { return format!("{}{link}", base.split('#').next().unwrap()) }
    let dir = if bare.len() > host_end { &bare[host_end..bare.rfind('/').unwrap() + 1] } else { "/" };
    let (p, q) = link.split_at(link.find(['?', '#']).unwrap_or(link.len()));
    let mut out: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for s in p.split('/') { match s { "." | "" => {} ".." => { out.pop(); } s => out.push(s) } }
    format!("{}/{}{}{q}", &bare[..host_end], out.join("/"), if p.ends_with('/') && !out.is_empty() { "/" } else { "" })
}

const MAX_BODY: usize = 6 << 20;
async fn once(url: &str, job: &JobRef) -> Result<(Reply, Option<String>), String> {
    let (tls, host, port, path) = split_url(url).ok_or("That address isn't valid.")?;
    let ip = resolve(host).await?;
    let c = Conn::open(ip, port).await?;
    let path: String = if path.starts_with('/') { path.into() } else { format!("/{path}") };
    let path: String = path.bytes().map(|b| if b <= 32 || b >= 127 || b == b'"' { format!("%{b:02X}") } else { (b as char).to_string() }).collect();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Mozilla/5.0 (Ferrite OS; x86_64) FerriteBrowser/0.1\r\nAccept: text/html,image/png,image/jpeg,*/*;q=0.5\r\nAccept-Language: de,en;q=0.8\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n");
    let mut sec = None;
    if tls {
        let (y, mo, d, h, m, s) = crate::arch::clock();
        let now = ((((y as u64 * 100 + mo as u64) * 100 + d as u64) * 100 + h as u64) * 100 + m as u64) * 100 + s as u64;
        sec = Some(Tls::new(host, random(), now));
    } else { c.write(req.as_bytes()) }
    let (mut raw, mut sent, mut head) = (Vec::new(), false, None);
    loop {
        if job.borrow().cancel { return Err("Stopped.".into()) }
        if let Some(t) = &mut sec {
            if t.ready() && !sent { sent = true; t.send(req.as_bytes()) }
            if !t.out.is_empty() { c.write(&core::mem::take(&mut t.out)) }
        }
        let d = c.read().await?;
        let mut end = d.is_empty();
        match &mut sec {
            Some(t) => { t.feed(&d)?; raw.append(&mut t.plain); end |= t.closed }
            None => raw.extend_from_slice(&d),
        }
        job.borrow_mut().bytes = raw.len();
        if head.is_none() {
            if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let text = String::from_utf8_lossy(&raw[..i]).to_string();
                raw.drain(..i + 4);
                head = Some(text);
            } else if raw.len() > 65536 { return Err("The site sent a malformed reply.".into()) }
        }
        if let Some(h) = &head {
            if let Some(l) = header(h, "content-length").and_then(|v| v.parse::<usize>().ok()) { end |= raw.len() >= l }
            if header(h, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) { end |= raw.ends_with(b"\r\n0\r\n\r\n") || raw == b"0\r\n\r\n" }
        }
        if end || raw.len() > MAX_BODY { break }
    }
    let h = head.ok_or("The site closed the connection without answering.")?;
    if header(&h, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        let (mut o, mut at) = (Vec::new(), 0);
        while let Some(e) = raw[at..].windows(2).position(|w| w == b"\r\n") {
            let l = core::str::from_utf8(&raw[at..at + e]).ok().and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok()).unwrap_or(0);
            at += e + 2;
            if l == 0 { break }
            let stop = (at + l).min(raw.len());
            o.extend_from_slice(&raw[at..stop]);
            at = (at + l + 2).min(raw.len());
        }
        raw = o;
    }
    if header(&h, "content-encoding").is_some_and(|v| v.eq_ignore_ascii_case("gzip")) { raw = img::gunzip(&raw, MAX_BODY * 2).ok_or("The site's data was damaged.")? }
    let status = h.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let to = if matches!(status, 301 | 302 | 303 | 307 | 308) { header(&h, "location").map(|l| absolute(url, l)) } else { None };
    Ok((Reply { url: url.into(), status, kind: header(&h, "content-type").unwrap_or("text/html").to_lowercase(), body: raw, secure: tls }, to))
}
fn header<'a>(h: &'a str, name: &str) -> Option<&'a str> {
    h.lines().skip(1).filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim())
}

/// Starts a download in the background, following redirects.
pub fn fetch(url: &str) -> JobRef {
    let job = JobRef::default();
    let (j, mut url) = (job.clone(), url.to_string());
    match net() {
        None => job.borrow_mut().done = Some(Err("This PC has no network card.".into())),
        Some(n) => n.spawn(async move {
            let mut r = Err("The site redirects in circles.".to_string());
            for _ in 0..8 {
                match once(&url, &j).await {
                    // Never let a secure page silently send us to an insecure one.
                    Ok((_, Some(to))) => { if url.starts_with("https://") && to.starts_with("http://") { url = format!("https://{}", &to[7..]) } else { url = to } }
                    Ok((p, None)) => { r = Ok(p); break }
                    Err(e) => { r = Err(e); break }
                }
            }
            j.borrow_mut().done = Some(r);
        }),
    }
    job
}
