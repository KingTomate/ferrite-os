use crate::{arch, fs, gfx::*, input::Key, mem, net, os::*};
use alloc::{format, string::{String, ToString}, vec::Vec};
use ferrite_core::calc;
pub struct Terminal { cwd: String, lines: Vec<(String, u32)>, input: Vec<char>, cur: usize, hist: Vec<String>, at: usize, scroll: i32, job: Option<(net::JobRef, Option<String>)>, look: Option<(alloc::rc::Rc<core::cell::RefCell<Option<String>>>, u64)> }
const SZ: i32 = 14;
const LH: i32 = 20;
impl Terminal {
    pub fn new(p: &str) -> Terminal {
        let mut t = Terminal { cwd: if os().fs.is_dir(p) { p.into() } else { "/".into() }, lines: Vec::new(), input: Vec::new(), cur: 0, hist: Vec::new(), at: 0, scroll: 0, job: None, look: None };
        t.say("Ferrite OS Terminal. Type \"help\" for commands.", 1);
        t
    }
    fn say(&mut self, s: &str, k: u32) { for l in s.split('\n') { self.lines.push((l.replace('\t', "    ").trim_end_matches('\r').into(), k)) } if self.lines.len() > 3000 { self.lines.drain(..1000); } self.scroll = 0 }
    fn path(&self, p: &str) -> String {
        let full = if p.starts_with('/') { p.to_string() } else { format!("{}/{p}", self.cwd) };
        let mut v: Vec<&str> = Vec::new();
        for s in full.split('/') { match s { "" | "." => {} ".." => { v.pop(); } s => v.push(s) } }
        format!("/{}", v.join("/"))
    }
    fn run(&mut self, line: &str) {
        let mut args: Vec<String> = Vec::new();
        let (mut cur, mut q, mut any) = (String::new(), false, false);
        for c in line.chars() { match c { '"' => { q = !q; any = true } ' ' if !q => { if any || !cur.is_empty() { args.push(core::mem::take(&mut cur)); any = false } } c => cur.push(c) } }
        if any || !cur.is_empty() { args.push(cur) }
        if args.is_empty() { return }
        let mut to = None;
        if let Some(i) = args.iter().position(|a| a == ">" || a == ">>") { if i + 1 < args.len() { to = Some((self.path(&args[i + 1]), args[i] == ">>")); args.truncate(i) } }
        let a = |i: usize| args.get(i).map(|s| s.as_str()).unwrap_or("");
        let need = |n: usize| if args.len() <= n { Err("Something is missing. Type \"help\" for how to use this command.".to_string()) } else { Ok(()) };
        let o = os();
        let e = |r: Result<(), &'static str>| { os().changed += 1; r.map(|_| String::new()).map_err(|e| e.to_string()) };
        let r: Result<String, String> = (|| match a(0) {
            "help" => Ok("Files     ls [folder]   cd folder   cat file   mkdir name   rm name   mv from to   cp from to   touch file\n          echo text > file   find text   du\nSystem    ps   kill id   mem   cpu   uptime   date   uname   clear   theme dark|light   reboot   shutdown\nNetwork   ip   nslookup host   fetch url [file]\nOther     open app|file   calc 2+3*4   history   exit".into()),
            "ls" | "dir" => { let p = if args.len() > 1 { self.path(a(1)) } else { self.cwd.clone() }; if !o.fs.is_dir(&p) { return Err("That folder doesn't exist.".into()) } Ok(o.fs.list(&p).iter().map(|(n, d, s)| if *d { format!("{:>10}  {n}/", "folder") } else { format!("{:>10}  {n}", size_text(*s)) }).collect::<Vec<_>>().join("\n")) }
            "cd" => { let p = if args.len() > 1 { self.path(a(1)) } else { "/".into() }; if o.fs.is_dir(&p) { self.cwd = p; Ok(String::new()) } else { Err("That folder doesn't exist.".into()) } }
            "pwd" => Ok(self.cwd.clone()),
            "cat" | "type" => { need(1)?; let d = o.fs.read(&self.path(a(1))).ok_or("That file doesn't exist.")?; if d.contains(&0) { return Err("This isn't a text file.".into()) } Ok(String::from_utf8_lossy(&d[..d.len().min(200_000)]).to_string()) }
            "mkdir" => { need(1)?; e(o.fs.mkdir(&self.path(a(1)))) }
            "touch" => { need(1)?; let p = self.path(a(1)); if o.fs.exists(&p) { Ok(String::new()) } else { e(o.fs.write(&p, b"")) } }
            "rm" | "del" => { need(1)?; let p = self.path(a(1)); if !o.fs.exists(&p) { return Err("It doesn't exist.".into()) } if fs::parent(&p) == "/" { return Err("This folder is part of the system.".into()) } o.trash(&p); Ok("Moved to the Recycle Bin.".into()) }
            "mv" | "ren" => { need(2)?; let (f, mut t) = (self.path(a(1)), self.path(a(2))); if o.fs.is_dir(&t) { t = fs::join(&t, fs::name(&f)) } e(o.fs.rename(&f, &t)) }
            "cp" | "copy" => { need(2)?; let (f, mut t) = (self.path(a(1)), self.path(a(2))); if o.fs.is_dir(&t) { t = fs::join(&t, fs::name(&f)) } if f == t { return Err("Source and target are the same.".into()) } e(o.copy_tree(&f, &t)) }
            "echo" => Ok(args[1..].join(" ")),
            "find" => { need(1)?; fn w(d: &str, q: &str, v: &mut Vec<String>) { for (n, f, _) in os().fs.list(d) { let p = fs::join(d, &n); if n.to_lowercase().contains(q) { v.push(p.clone()) } if f { w(&p, q, v) } } } let mut v = Vec::new(); w("/", &a(1).to_lowercase(), &mut v); Ok(if v.is_empty() { "Nothing found.".into() } else { v.join("\n") }) }
            "du" => Ok(format!("{} used of {}", size_text(o.fs.used()), size_text(fs::LIMIT))),
            "ps" => Ok(o.tasks.iter().map(|t| format!("{:>4}  {:>9}  {:>3}.{}%  {}", t.id, size_text(t.mem as usize), t.cpu / 10, t.cpu % 10, t.title)).collect::<Vec<_>>().join("\n")),
            "kill" => { need(1)?; let id: u32 = a(1).parse().map_err(|_| "Use a number from \"ps\".")?; if !o.tasks.iter().any(|t| t.id == id) { return Err("No app has that number.".into()) } o.asks.push(Ask::Close(id)); Ok(String::new()) }
            "mem" => { let (u, t) = mem::usage(); Ok(format!("{} in use, {} free, {} total", size_text(u), size_text(t - u), size_text(t))) }
            "cpu" => Ok(format!("{}, {} MHz, {}% busy", arch::cpu_name(), o.stats.mhz, o.stats.cpu.last().unwrap_or(&0))),
            "uptime" => { let s = arch::ms() / 1000; Ok(format!("{}h {}m {}s", s / 3600, s / 60 % 60, s % 60)) }
            "date" | "time" => { let c = arch::clock(); Ok(format!("{:02}.{:02}.{} {:02}:{:02}:{:02}", c.2, c.1, c.0, c.3, c.4, c.5)) }
            "uname" | "ver" => Ok(format!("Ferrite OS {} x86_64, written in Rust", env!("CARGO_PKG_VERSION"))),
            "clear" | "cls" => { self.lines.clear(); Ok(String::new()) }
            "theme" => { o.set.dark = match a(1) { "dark" => true, "light" => false, _ => return Err("Use \"theme dark\" or \"theme light\".".into()) }; o.save_settings(); Ok(String::new()) }
            "reboot" => { o.asks.push(Ask::Power(0)); Ok(String::new()) }
            "shutdown" => { o.asks.push(Ask::Power(2)); Ok(String::new()) }
            "ip" | "ipconfig" => Ok(match net::net() { None => "No network card.".into(), Some(n) if n.ip == [0; 4] => "Not connected.".into(), Some(n) => format!("Address {}.{}.{}.{}", n.ip[0], n.ip[1], n.ip[2], n.ip[3]) }),
            "nslookup" | "ping" => {
                need(1)?;
                let Some(n) = net::net() else { return Err("No network card.".into()) };
                let (c, host) = (alloc::rc::Rc::new(core::cell::RefCell::new(None)), a(1).to_string());
                self.look = Some((c.clone(), arch::ms()));
                n.spawn(async move { let r = net::resolve(&host).await; *c.borrow_mut() = Some(match r { Ok(i) => format!("{host} is {}.{}.{}.{}", i[0], i[1], i[2], i[3]), Err(e) => e }) });
                Ok(String::new())
            }
            "fetch" | "curl" | "wget" => { need(1)?; let u = if a(1).contains("://") { a(1).to_string() } else { format!("https://{}", a(1)) }; let f = if args.len() > 2 { Some(self.path(a(2))) } else { to.take().map(|t| t.0) }; self.job = Some((net::fetch(&u), f)); Ok(String::new()) }
            "open" | "start" => { need(1)?; let n = args[1..].join(" "); if let Some(p) = APPS.iter().find(|p| p.name().eq_ignore_ascii_case(&n)) { o.open(*p, ""); return Ok(String::new()) } let p = self.path(&n); if o.fs.exists(&p) { o.open_path(&p); Ok(String::new()) } else { Err("There's no app or file with that name.".into()) } }
            "calc" => { need(1)?; calc::eval(&args[1..].join(" ")).map(calc::show).map_err(|e| e.into()) }
            "history" => Ok(self.hist.join("\n")),
            "exit" => { if let Some(t) = o.tasks.iter().rev().find(|t| t.app == AppId::Terminal) { o.asks.push(Ask::Close(t.id)) } Ok(String::new()) }
            x => Err(format!("\"{x}\" isn't a command. Type \"help\" for a list.")),
        })();
        match r {
            Ok(s) => if let Some((p, add)) = to { let mut d = if add { os().fs.read(&p).unwrap_or(&[]).to_vec() } else { Vec::new() }; d.extend_from_slice(s.as_bytes()); d.push(b'\n'); if let Err(x) = e(os().fs.write(&p, &d)) { self.say(&x, 2) } } else if !s.is_empty() { self.say(&s, 0) },
            Err(s) => self.say(&s, 2),
        }
    }
    fn prompt(&self) -> String { format!("{}> ", self.cwd) }
}
impl App for Terminal {
    fn title(&self) -> String { format!("Terminal - {}", self.cwd) }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let accent = theme().accent;
        c.fill(rect(0, 0, w, h), 0x15171B);
        let cols = ((w - 28) / mono_cell(SZ)).max(10) as usize;
        let mut rows: Vec<(String, u32)> = Vec::new();
        for (l, k) in &self.lines[self.lines.len().saturating_sub(1200)..] { if l.is_empty() { rows.push((String::new(), 0)) } let v: Vec<char> = l.chars().collect(); for p in v.chunks(cols) { rows.push((p.iter().collect(), *k)) } }
        let busy = self.job.is_some() || self.look.is_some();
        let p = if busy { "working…".to_string() } else { self.prompt() };
        let full: Vec<char> = p.chars().chain(self.input.iter().copied()).collect();
        let first = rows.len();
        for l in full.chunks(cols) { rows.push((l.iter().collect(), 3)) }
        let at = p.chars().count() + self.cur;
        if at / cols + first >= rows.len() { rows.push((String::new(), 3)) }
        let vis = ((h - 16) / LH).max(1);
        let max = (rows.len() as i32 - vis).max(0);
        self.scroll = self.scroll.lim(0, max);
        let top = max - self.scroll;
        for (i, (l, k)) in rows.iter().enumerate().skip(top as usize).take(vis as usize) {
            let y = 8 + (i as i32 - top) * LH;
            let plen = if i == first { p.chars().count().min(cols) } else { 0 };
            if plen > 0 { let (a, b): (String, String) = (l.chars().take(plen).collect(), l.chars().skip(plen).collect()); let x = c.mono(&a, 14, y, SZ, accent); c.mono(&b, x, y, SZ, 0xECEDEF); }
            else { c.mono(l, 14, y, SZ, [0xD5D8DE, accent, 0xFF7B72, 0xECEDEF][*k as usize]); }
            if !busy && i == first + at / cols { c.tint(rect(14 + (at % cols) as i32 * mono_cell(SZ), y + 1, mono_cell(SZ), LH - 2), 0xFFFFFF, 120) }
        }
        c.scrollbar(rect(0, 0, w, h), top * LH, rows.len() as i32 * LH + 16);
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        match e {
            Ev::Wheel(d) => self.scroll -= d * 3,
            Ev::Down(_, _, 1, _) => for c in os().clip.clone().chars().filter(|c| *c >= ' ') { self.input.insert(self.cur, c); self.cur += 1 },
            Ev::Key(k) => {
                self.scroll = 0;
                match k.key {
                    Key::Char('c') if k.ctrl => { if let Some((j, _)) = self.job.take() { j.borrow_mut().cancel = true; self.say("Stopped.", 2) } self.input.clear(); self.cur = 0 }
                    Key::Char('l') if k.ctrl => self.lines.clear(),
                    Key::Char('v') if k.ctrl => for c in os().clip.clone().chars().filter(|c| *c >= ' ') { self.input.insert(self.cur, c); self.cur += 1 },
                    Key::Char(c) if !k.ctrl => { self.input.insert(self.cur, c); self.cur += 1 }
                    Key::Back => if self.cur > 0 { self.cur -= 1; self.input.remove(self.cur); },
                    Key::Delete => if self.cur < self.input.len() { self.input.remove(self.cur); },
                    Key::Left => self.cur = self.cur.saturating_sub(1), Key::Right => self.cur = (self.cur + 1).min(self.input.len()), Key::Home => self.cur = 0, Key::End => self.cur = self.input.len(),
                    Key::Up | Key::Down => { self.at = if k.key == Key::Up { self.at.saturating_sub(1) } else { (self.at + 1).min(self.hist.len()) }; self.input = self.hist.get(self.at).map(|s| s.chars().collect()).unwrap_or_default(); self.cur = self.input.len() }
                    Key::Tab => {
                        let s: String = self.input[..self.cur].iter().collect();
                        let word = s.rsplit(' ').next().unwrap().to_string();
                        let (d, n) = word.rsplit_once('/').map_or((self.cwd.clone(), word.as_str()), |(a, b)| (self.path(if a.is_empty() { "/" } else { a }), b));
                        if let Some((m, dir, _)) = os().fs.list(&d).into_iter().find(|e| e.0.to_lowercase().starts_with(&n.to_lowercase())) { if !m.contains(' ') { self.cur -= n.chars().count(); let cur = self.cur; self.input.drain(cur..cur + n.chars().count()); for c in m.chars().chain(if dir { Some('/') } else { None }) { self.input.insert(self.cur, c); self.cur += 1 } } }
                    }
                    Key::Enter if self.job.is_none() && self.look.is_none() => {
                        let l: String = self.input.drain(..).collect();
                        self.cur = 0;
                        self.say(&format!("{}{l}", self.prompt()), 1);
                        if !l.trim().is_empty() { self.hist.push(l.clone()) }
                        self.at = self.hist.len();
                        self.run(&l);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn tick(&mut self) -> bool {
        if let Some(s) = self.look.as_ref().and_then(|l| l.0.borrow_mut().take()) { let t = self.look.take().unwrap().1; self.say(&format!("{s}  ({} ms)", arch::ms() - t), 0); return true }
        let done = self.job.as_ref().and_then(|j| j.0.borrow_mut().done.take());
        let Some(r) = done else { return false };
        let to = self.job.take().unwrap().1;
        match r {
            Err(e) => self.say(&e, 2),
            Ok(p) => match to {
                Some(f) => { let r = os().fs.write(&f, &p.body); if os().report(r) { self.say(&format!("Saved {} to {f}", size_text(p.body.len())), 0) } }
                None if p.body.contains(&0) => self.say(&format!("{} of binary data. Use \"fetch url file\" to save it.", size_text(p.body.len())), 0),
                None => { let n = p.body.len().min(20000); self.say(&format!("HTTP {}  {}", p.status, size_text(p.body.len())), 1); self.say(&String::from_utf8_lossy(&p.body[..n]), 0) }
            },
        }
        true
    }
    fn close(&mut self) -> bool { if let Some(j) = &self.job { j.0.borrow_mut().cancel = true } true }
}
