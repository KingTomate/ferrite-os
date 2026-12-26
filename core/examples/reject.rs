//! Host check that bad certificates are refused: cargo run --example reject -- <now YYYYMMDDhhmmss> <host> ...
use ferrite_core::{crypto, tls::Tls, x509::verify_chain};
use std::{io::{Read, Write}, net::TcpStream, time::*};
fn handshake(ip: &str, host: &str, now: u64) -> Result<Vec<Vec<u8>>, String> {
    let mut s = TcpStream::connect((ip, 443)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
    let mut r = [0u8; 96];
    for i in 0..3 { r[i * 32..][..32].copy_from_slice(&crypto::sha256(format!("{:?}{i}", Instant::now()).as_bytes())) }
    let mut t = Tls::new(host, r, now);
    let mut b = [0; 16384];
    while !t.ready() { s.write_all(&t.out).map_err(|e| e.to_string())?; t.out.clear(); let n = s.read(&mut b).map_err(|e| e.to_string())?; if n == 0 { return Err("closed".into()) } t.feed(&b[..n])? }
    Ok(t.chain)
}
fn main() {
    let mut a = std::env::args().skip(1);
    let now: u64 = a.next().unwrap().parse().unwrap();
    for h in a {
        let c = handshake(&h, &h, now).expect("valid site must be accepted");
        println!("{h}: accepted, {} certificates", c.len());
        println!("  other name     -> {}", verify_chain(&c, "wrong.example", now).unwrap_err());
        println!("  year 2000      -> {}", verify_chain(&c, &h, 20000101000000).unwrap_err());
        println!("  year 2045      -> {}", verify_chain(&c, &h, 20450101000000).unwrap_err());
        let mut bad = 0;
        let n = c[0].len();
        for i in (0..n).step_by(3) { let mut d = c.clone(); d[0][i] ^= 1; if verify_chain(&d, &h, now).is_err() { bad += 1 } else { println!("  accepted with byte {i} of {n} changed") } }
        println!("  changed bytes  -> {bad} of {} altered certificates refused", n.div_ceil(3));
        println!("  no issuer sent -> {}", verify_chain(&c[..1], &h, now).err().unwrap_or("accepted (issued directly by a trusted root)".into()));
    }
}
