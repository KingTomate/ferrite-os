//! Host check of the TLS client against real servers: cargo run --example fetch -- host[/path] ...
use ferrite_core::{crypto, tls::Tls};
use std::{io::{Read, Write}, net::TcpStream, time::*};
fn get(host: &str, path: &str, now: u64) -> Result<Vec<u8>, String> {
    let mut s = TcpStream::connect((host, 443)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    let mut r = [0u8; 96];
    for i in 0..3u8 { let t = format!("{:?}{i}{}", Instant::now(), std::process::id()); r[i as usize * 32..][..32].copy_from_slice(&crypto::sha256(t.as_bytes())) }
    let mut t = Tls::new(host, r, now);
    let mut sent = false;
    let mut buf = [0; 16384];
    loop {
        if t.ready() && !sent { sent = true; t.send(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Mozilla/5.0 (Ferrite OS; x86_64) FerriteBrowser/0.1\r\nAccept: text/html,image/png,image/jpeg\r\nConnection: close\r\n\r\n").as_bytes()) }
        if !t.out.is_empty() { s.write_all(&t.out).map_err(|e| e.to_string())?; t.out.clear() }
        let n = match s.read(&mut buf) { Ok(n) => n, Err(e) => { if t.plain.is_empty() { return Err(e.to_string()) } 0 } };
        if n == 0 { return Ok(t.plain) }
        t.feed(&buf[..n])?;
        if t.closed { return Ok(t.plain) }
    }
}
fn main() {
    let mut a = std::env::args().skip(1);
    let now: u64 = a.next().unwrap().parse().unwrap();
    let hs: Vec<_> = a.map(|u| std::thread::spawn(move || {
        let (h, p) = u.split_once('/').map(|(h, p)| (h.to_string(), format!("/{p}"))).unwrap_or((u.clone(), "/".into()));
        let t = Instant::now();
        match get(&h, &p, now) {
            Ok(d) => println!("OK   {u}: {} bytes, {} ms, {}", d.len(), t.elapsed().as_millis(), String::from_utf8_lossy(&d).lines().next().unwrap_or("")),
            Err(e) => println!("FAIL {u}: {e}"),
        }
    })).collect();
    for h in hs { let _ = h.join(); }
}
