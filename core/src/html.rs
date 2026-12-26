//! HTML parsing, a useful subset of CSS, and page layout.
use alloc::{collections::BTreeMap, rc::Rc, string::{String, ToString}, vec::Vec};

pub struct Node { pub tag: String, pub attrs: Vec<(String, String)>, pub text: String, pub kids: Vec<usize>, pub parent: usize }
impl Node { pub fn attr(&self, k: &str) -> Option<&str> { self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str()) } }
pub struct Doc { pub nodes: Vec<Node> }

const VOID: &[&str] = &["br", "img", "hr", "input", "meta", "link", "source", "area", "base", "col", "embed", "param", "track", "wbr"];
const BLOCKS: &[&str] = &["address", "article", "aside", "blockquote", "center", "dd", "details", "dialog", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hr", "li", "main", "nav", "ol", "p", "pre", "section", "summary", "table", "tbody", "thead", "tfoot", "tr", "td", "th", "caption", "ul", "body", "html"];

pub fn unescape(s: &str) -> String {
    if !s.contains('&') { return s.into() }
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
        r = &r[i + 1..];
        let e = r.find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).unwrap_or(r.len());
        let name = &r[..e];
        let c = if let Some(n) = name.strip_prefix('#') {
            let v = if let Some(h) = n.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { n.parse().ok() };
            v.and_then(char::from_u32)
        } else {
            Some(match name { "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'', "nbsp" => '\u{A0}', "copy" => '©', "reg" => '®', "mdash" => '—', "ndash" => '–', "hellip" => '…', "laquo" => '«', "raquo" => '»', "bull" => '•', "middot" => '·',
                "auml" => 'ä', "ouml" => 'ö', "uuml" => 'ü', "Auml" => 'Ä', "Ouml" => 'Ö', "Uuml" => 'Ü', "szlig" => 'ß', "euro" => '€', "pound" => '£', "sect" => '§', "deg" => '°', "times" => '×', "eacute" => 'é', "egrave" => 'è', "agrave" => 'à', "ecirc" => 'ê', "ccedil" => 'ç', "rarr" => '→', "larr" => '←', "uarr" => '↑', "darr" => '↓',
                "lsquo" | "rsquo" | "sbquo" => '\'', "ldquo" | "rdquo" | "bdquo" => '"', "shy" | "zwnj" | "zwj" => '\u{200B}', "ensp" | "emsp" | "thinsp" => ' ', _ => '\0' }).filter(|&c| c != '\0')
        };
        match c { Some(c) => { o.push(c); r = r[e..].strip_prefix(';').unwrap_or(&r[e..]) } None => o.push('&') }
    }
    o.push_str(r);
    o
}

pub fn parse(s: &str) -> Doc {
    let mut d = Doc { nodes: Vec::new() };
    let new = |tag: &str, parent| Node { tag: tag.into(), attrs: Vec::new(), text: String::new(), kids: Vec::new(), parent };
    d.nodes.push(new("html", 0));
    let mut cur = 0;
    let mut r = s;
    let find_ci = |h: &str, n: &str| h.as_bytes().windows(n.len()).position(|w| w.eq_ignore_ascii_case(n.as_bytes()));
    while !r.is_empty() && d.nodes.len() < 60000 {
        let lt = r.find('<').unwrap_or(r.len());
        if lt > 0 {
            let mut n = new("", cur);
            n.text = unescape(&r[..lt]);
            d.nodes.push(n);
            let id = d.nodes.len() - 1;
            d.nodes[cur].kids.push(id);
            r = &r[lt..];
            continue;
        }
        if r.starts_with("<!--") { r = r.find("-->").map_or("", |i| &r[i + 3..]); continue }
        if r.starts_with("<!") || r.starts_with("<?") { r = r.find('>').map_or("", |i| &r[i + 1..]); continue }
        if let Some(t) = r.strip_prefix("</") {
            let e = t.find('>').unwrap_or(t.len());
            let name = t[..e].trim().to_ascii_lowercase();
            r = t.get(e + 1..).unwrap_or("");
            let mut p = cur;
            while p != 0 && d.nodes[p].tag != name {
                if matches!(d.nodes[p].tag.as_str(), "table" | "td" | "th") && !matches!(name.as_str(), "table" | "body" | "html" | "tr" | "tbody") { p = 0; break }
                p = d.nodes[p].parent;
            }
            if p != 0 { cur = d.nodes[p].parent }
            continue;
        }
        if !r[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            let mut n = new("", cur);
            n.text = "<".into();
            d.nodes.push(n);
            let id = d.nodes.len() - 1;
            d.nodes[cur].kids.push(id);
            r = &r[1..];
            continue;
        }
        let e = r[1..].find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').map_or(r.len(), |i| i + 1);
        let tag = r[1..e].to_ascii_lowercase();
        r = &r[e..];
        let mut attrs = Vec::new();
        loop {
            r = r.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            if r.is_empty() { break }
            if let Some(t) = r.strip_prefix('>') { r = t; break }
            let e = r.char_indices().skip(1).find(|(_, c)| c.is_ascii_whitespace() || matches!(c, '=' | '>' | '/')).map_or(r.len(), |x| x.0);
            let k = r[..e].to_ascii_lowercase();
            r = r[e..].trim_start();
            let mut v = "";
            if let Some(t) = r.strip_prefix('=') {
                let t = t.trim_start();
                if let Some(q) = t.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                    let e = t[1..].find(q).map_or(t.len(), |i| i + 1);
                    v = &t[1..e];
                    r = t.get(e + 1..).unwrap_or("");
                } else { let e = t.find(|c: char| c.is_ascii_whitespace() || c == '>').unwrap_or(t.len()); v = &t[..e]; r = &t[e..] }
            }
            if attrs.len() < 64 { attrs.push((k, unescape(v))) }
        }
        if matches!(tag.as_str(), "html" | "body") { d.nodes[0].attrs.extend(attrs); continue }
        // Implied end tags.
        let ends: (&[&str], &[&str]) = match tag.as_str() {
            "li" => (&["li"], &["ul", "ol"]), "tr" => (&["tr"], &["table"]), "td" | "th" => (&["td", "th"], &["tr", "table"]), "dt" | "dd" => (&["dt", "dd"], &["dl"]), "option" => (&["option"], &["select"]),
            t if BLOCKS.contains(&t) => (&["p"], &["td", "th", "li", "div", "table"]), _ => (&[], &[]),
        };
        let mut p = cur;
        while p != 0 && !ends.1.contains(&d.nodes[p].tag.as_str()) { if ends.0.contains(&d.nodes[p].tag.as_str()) { cur = d.nodes[p].parent; break } p = d.nodes[p].parent }
        let mut n = new(&tag, cur);
        n.attrs = attrs;
        d.nodes.push(n);
        let id = d.nodes.len() - 1;
        d.nodes[cur].kids.push(id);
        if matches!(tag.as_str(), "script" | "style" | "title" | "textarea" | "svg" | "template" | "iframe" | "noembed") {
            let close = alloc::format!("</{tag}");
            let e = find_ci(r, &close).unwrap_or(r.len());
            d.nodes[id].text = if tag == "style" { r[..e].into() } else if matches!(tag.as_str(), "title" | "textarea") { unescape(&r[..e]) } else { String::new() };
            r = r[e..].find('>').map_or("", |i| &r[e + i + 1..]);
        } else if !VOID.contains(&tag.as_str()) {
            let mut depth = 0;
            let mut p = cur;
            while p != 0 { depth += 1; p = d.nodes[p].parent }
            if depth < 200 { cur = id }
        }
    }
    d
}

// ---- CSS ----
#[derive(Clone, Default)]
struct Simple { tag: String, id: String, classes: Vec<String>, attrs: Vec<(String, Option<String>)>, child: bool }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Display { None, Inline, Block, Row }
#[derive(Clone, Copy)]
enum Prop { Display(Display), Color(u32), Back(Option<u32>), Size(i32, u8), Bold(bool), Align(u8), Underline(bool), NoBullet }
struct Rule { sel: Vec<Simple>, weight: u32, props: Rc<Vec<(Prop, bool)>> }
#[derive(Default)]
pub struct Sheet { rules: Vec<Rule>, by: BTreeMap<String, Vec<usize>> }

pub fn color(s: &str) -> Option<u32> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return match h.len() { 3 => Some((v >> 8 & 15) * 0x110000 | (v >> 4 & 15) * 0x1100 | (v & 15) * 0x11), 6 => Some(v), 8 if v & 255 > 127 => Some(v >> 8), 4 if v & 15 > 7 => Some((v >> 12 & 15) * 0x110000 | (v >> 8 & 15) * 0x1100 | (v >> 4 & 15) * 0x11), _ => None };
    }
    if let Some(r) = s.strip_prefix("rgb") {
        let n: Vec<&str> = r.trim_start_matches('a').trim_matches(['(', ')']).split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        let f = |i: usize| n.get(i).and_then(|v: &&str| v.split('.').next()?.parse::<u32>().ok());
        if n.get(3).is_some_and(|a| a.starts_with("0.0") || a.starts_with("0.1") || a.starts_with("0.2") || a.starts_with(".0") || a.starts_with(".1") || a.starts_with(".2") || *a == "0" || *a == "0%") { return None }
        return Some(f(0)?.min(255) << 16 | f(1)?.min(255) << 8 | f(2)?.min(255));
    }
    Some(match s.as_str() { "black" => 0, "white" => 0xFFFFFF, "red" => 0xFF0000, "green" => 0x008000, "blue" => 0x0000FF, "gray" | "grey" => 0x808080, "silver" => 0xC0C0C0, "yellow" => 0xFFFF00, "orange" => 0xFFA500, "navy" => 0x80, "maroon" => 0x800000, "purple" => 0x800080, "teal" => 0x8080, "lightgray" | "lightgrey" => 0xD3D3D3, "darkgray" => 0xA9A9A9, "whitesmoke" => 0xF5F5F5, "darkblue" => 0x8B, "crimson" => 0xDC143C, _ => return None })
}

/// Number with unit, in 1/16 of the unit.
fn number(s: &str) -> Option<(i32, &str)> {
    let e = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(s.len());
    let (a, b) = s[..e].split_once('.').unwrap_or((&s[..e], ""));
    let i: i32 = if a.is_empty() { 0 } else { a.parse().ok()? };
    let f = b.bytes().take(2).fold((0, 1), |(v, m), c| (v * 10 + c as i32 - 48, m * 10));
    Some((i.clamp(-9999, 9999) * 16 + f.0 * 16 / f.1, &s[e..]))
}

fn props(s: &str) -> Vec<(Prop, bool)> {
    let mut o = Vec::new();
    for d in s.split(';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let v = v.trim();
        let (v, imp) = match v.strip_suffix("!important") { Some(v) => (v.trim(), true), None => (v, false) };
        let k = k.trim().to_ascii_lowercase();
        let p = match k.as_str() {
            "display" => Prop::Display(match v { "none" => Display::None, "inline" | "inline-block" | "inline-flex" => Display::Inline, "flex" => Display::Row, "block" | "grid" | "list-item" | "table" | "flow-root" => Display::Block, _ => continue }),
            "visibility" if v == "hidden" => Prop::Display(Display::None),
            "opacity" if number(v).is_some_and(|n| n.0 == 0) => Prop::Display(Display::None),
            "list-style" | "list-style-type" if v.contains("none") => Prop::NoBullet,
            "color" => match color(v) { Some(c) => Prop::Color(c), None => continue },
            "background" | "background-color" => {
                if v == "none" || v == "transparent" { Prop::Back(None) }
                else { match color(v).or_else(|| v.split(' ').find_map(color)) { Some(c) => Prop::Back(Some(c)), None => continue } }
            }
            "font-size" => match (number(v), v) {
                (Some((n, "px")), _) => Prop::Size(n / 16, 0), (Some((n, "pt")), _) => Prop::Size(n / 12, 0), (Some((n, "em")), _) => Prop::Size(n * 100 / 16, 1), (Some((n, "%")), _) => Prop::Size(n / 16, 1), (Some((n, "rem")), _) => Prop::Size(n, 0),
                (_, "small") => Prop::Size(13, 0), (_, "x-small") => Prop::Size(12, 0), (_, "large") => Prop::Size(18, 0), (_, "x-large") => Prop::Size(24, 0), _ => continue },
            "font-weight" => Prop::Bold(matches!(v, "bold" | "bolder" | "600" | "700" | "800" | "900")),
            "text-align" => Prop::Align(match v { "center" => 1, "right" | "end" => 2, _ => 0 }),
            "text-decoration" | "text-decoration-line" => Prop::Underline(v.contains("underline")),
            _ => continue,
        };
        o.push((p, imp));
    }
    o
}

fn selector(s: &str) -> Option<Vec<Simple>> {
    let mut o: Vec<Simple> = Vec::new();
    let mut child = false;
    let b = s.trim();
    let mut parts: Vec<&str> = Vec::new();
    let (mut start, mut depth) = (0, 0);
    for (i, c) in b.char_indices() { match c { '[' | '(' => depth += 1, ']' | ')' => depth -= 1, c if c.is_ascii_whitespace() && depth == 0 => { parts.push(&b[start..i]); start = i + 1 } '>' if depth == 0 => { parts.push(&b[start..i]); parts.push(">"); start = i + 1 } _ => {} } }
    parts.push(&b[start..]);
    for p in parts {
        if p.is_empty() { continue }
        if p == ">" { child = true; continue }
        if p.contains(['+', '~', ':', '*']) && !matches!(p, "*" | ":root") && !p.contains('[') { return None }
        let mut x = Simple { child: core::mem::take(&mut child), ..Simple::default() };
        if p == ":root" { x.tag = "html".into(); o.push(x); continue }
        let mut r = p.trim_start_matches('*');
        let end = |r: &str| r.char_indices().skip(1).find(|(_, c)| matches!(c, '.' | '#' | '[' | ':')).map_or(r.len(), |v| v.0);
        while !r.is_empty() {
            if r.starts_with('[') {
                let e = r.find(']')?;
                let a = &r[1..e];
                x.attrs.push(match a.split_once('=') { Some((k, v)) if !k.ends_with(['^', '$', '*', '~', '|']) => (k.into(), Some(v.trim_matches(['"', '\'']).into())), Some(_) => return None, None => (a.into(), None) });
                r = &r[e + 1..];
                continue;
            }
            let e = end(r);
            match r.as_bytes()[0] { b'.' => x.classes.push(r[1..e].replace('\\', "")), b'#' => x.id = r[1..e].into(), b':' => return None, _ => x.tag = r[..e].to_ascii_lowercase() }
            r = &r[e..];
        }
        o.push(x);
    }
    if o.is_empty() { None } else { Some(o) }
}

fn media(q: &str, width: i32) -> bool {
    q.split(',').any(|q| {
        let q = q.trim().to_ascii_lowercase();
        if q.contains("print") || q.starts_with("not") { return false }
        q.split("and").all(|c| {
            let c = c.trim().trim_matches(['(', ')']);
            if matches!(c, "screen" | "all" | "only screen" | "") { return true }
            let Some((k, v)) = c.split_once(':') else { return false };
            let px = number(v.trim()).map_or(0, |(n, u)| if u == "px" { n / 16 } else { n });
            match k.trim() { "min-width" => width >= px, "max-width" => width <= px, _ => false }
        })
    })
}

impl Sheet {
    pub fn add(&mut self, css: &str, width: i32) {
        let mut clean = String::with_capacity(css.len());
        let mut r = css;
        while let Some(i) = r.find("/*") { clean.push_str(&r[..i]); r = r[i..].find("*/").map_or("", |e| &r[i + e + 2..]) }
        clean.push_str(r);
        self.block(&clean, width, 0);
    }
    fn block(&mut self, css: &str, width: i32, depth: u32) {
        let mut r = css;
        while let Some(o) = r.find('{') {
            let head = r[..o].rsplit([';', '}']).next().unwrap().trim();
            let mut d = 1;
            let e = r[o + 1..].bytes().position(|b| { if b == b'{' { d += 1 } else if b == b'}' { d -= 1 } d == 0 }).map_or(r.len(), |i| o + 1 + i);
            let body = &r[o + 1..e];
            if let Some(q) = head.strip_prefix("@media") { if depth < 4 && media(q, width) { self.block(body, width, depth + 1) } }
            else if (head.starts_with("@layer") || head.starts_with("@supports")) && depth < 4 { if !head.contains("not") { self.block(body, width, depth + 1) } }
            else if !head.starts_with('@') && self.rules.len() < 20000 {
                let p = props(body);
                if !p.is_empty() {
                    let p = Rc::new(p);
                    for s in head.split(',') {
                        let Some(sel) = selector(s) else { continue };
                        let weight = sel.iter().map(|x| (!x.id.is_empty()) as u32 * 10000 + (x.classes.len() + x.attrs.len()) as u32 * 100 + (!x.tag.is_empty()) as u32).sum();
                        let l = sel.last().unwrap();
                        let key = if !l.id.is_empty() { alloc::format!("#{}", l.id) } else if let Some(c) = l.classes.first() { alloc::format!(".{c}") } else { l.tag.clone() };
                        self.by.entry(key).or_default().push(self.rules.len());
                        self.rules.push(Rule { sel, weight, props: p.clone() });
                    }
                }
            }
            r = r.get(e + 1..).unwrap_or("");
        }
    }
}

impl Doc {
    fn hits(&self, n: usize, s: &Simple) -> bool {
        let e = &self.nodes[n];
        (s.tag.is_empty() || s.tag == e.tag || (s.tag == "body" && n == 0)) && (s.id.is_empty() || e.attr("id") == Some(&s.id))
            && (s.classes.is_empty() || e.attr("class").is_some_and(|c| s.classes.iter().all(|k| c.split_ascii_whitespace().any(|v| v == k))))
            && s.attrs.iter().all(|(k, v)| match (e.attr(k), v) { (Some(a), Some(v)) => a == v, (Some(_), None) => true, _ => false })
    }
    fn matches(&self, mut n: usize, sel: &[Simple]) -> bool {
        let (last, rest) = sel.split_last().unwrap();
        if !self.hits(n, last) { return false }
        let mut direct = last.child;
        for s in rest.iter().rev() {
            loop {
                if n == 0 { return false }
                n = self.nodes[n].parent;
                if self.hits(n, s) { break }
                if direct { return false }
            }
            direct = s.child;
        }
        true
    }
    pub fn title(&self) -> Option<String> { self.nodes.iter().find(|n| n.tag == "title").map(|n| n.text.split_whitespace().collect::<Vec<_>>().join(" ")) }
    pub fn stylesheets(&self) -> Vec<&str> {
        self.nodes.iter().filter(|n| n.tag == "link" && n.attr("rel").is_some_and(|r| r.eq_ignore_ascii_case("stylesheet")) && n.attr("media") != Some("print")).filter_map(|n| n.attr("href")).collect()
    }
}

// ---- Layout ----
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face { pub size: i32, pub bold: bool, pub mono: bool, pub underline: bool, pub color: u32 }
#[derive(Clone, PartialEq, Debug)]
pub enum Kind { Text(String, Face), Rect(u32), Image(String), Bullet(u32), Field(usize) }
#[derive(Clone, Debug)]
pub struct Item { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub kind: Kind, pub link: u32 }
#[derive(Clone, Debug, PartialEq)]
pub struct Field { pub node: usize, pub form: usize, pub name: String, pub value: String, pub kind: FieldKind }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldKind { Text, Submit, Hidden, Check }
#[derive(Default)]
pub struct Page { pub items: Vec<Item>, pub links: Vec<String>, pub fields: Vec<Field>, pub images: Vec<String>, pub anchors: BTreeMap<String, i32>, pub height: i32, pub back: Option<u32> }

pub trait Env {
    fn advance(&mut self, c: char, f: &Face) -> i32;
    /// Size of a loaded image.
    fn image(&self, src: &str) -> Option<(i32, i32)>;
}

#[derive(Clone, Copy)]
struct Style { face: Face, align: u8, pre: bool, link: u32, display: Display, back: Option<u32>, plain: bool, on: u32 }
struct Layout<'a> { d: &'a Doc, css: &'a Sheet, env: &'a mut dyn Env, page: Page, line: Vec<Item>, lx: i32, left: i32, width: i32, y: i32, space: bool, align: u8, extent: i32, depth: usize, tables: usize, measuring: u32, later: Vec<(usize, usize)>, main: bool }

pub fn layout(d: &Doc, css: &Sheet, width: i32, env: &mut dyn Env) -> Page {
    let mut l = Layout { d, css, env, page: Page::default(), line: Vec::new(), lx: 0, left: 16, width: width - 32, y: 14, space: false, align: 0, extent: 0, depth: 0, tables: 0, measuring: 0, later: Vec::new(), main: false };
    let base = Style { face: Face { size: 16, bold: false, mono: false, underline: false, color: 0x202124 }, align: 0, pre: false, link: 0, display: Display::Block, back: None, plain: false, on: 0xFFFFFF };
    let s = l.style(0, &base);
    l.page.back = s.back;
    l.main = d.nodes.iter().any(|n| n.tag == "main" || n.attr("role") == Some("main"));
    l.kids(0, &s, 0);
    l.flush();
    // Menus come after the main content instead of pushing it down.
    l.main = false;
    for (n, form) in core::mem::take(&mut l.later) { l.node(n, &s, form) }
    l.flush();
    l.page.height = l.y + 24;
    l.page
}

impl Layout<'_> {
    fn style(&mut self, n: usize, up: &Style) -> Style {
        let e = &self.d.nodes[n];
        let t = e.tag.as_str();
        let mut s = Style { back: None, display: if BLOCKS.contains(&t) { Display::Block } else { Display::Inline }, ..*up };
        match t {
            "h1" => (s.face.size, s.face.bold) = (28, true), "h2" => (s.face.size, s.face.bold) = (23, true), "h3" => (s.face.size, s.face.bold) = (19, true), "h4" | "h5" | "h6" | "b" | "strong" | "th" | "dt" => s.face.bold = true,
            "small" | "sup" | "sub" => s.face.size = (s.face.size * 5 / 6).max(11),
            "code" | "tt" | "kbd" | "samp" => s.face.mono = true, "pre" => { s.face.mono = true; s.pre = true; s.back = Some(0xF3F4F6) }
            "center" => s.align = 1, "u" | "ins" => s.face.underline = true, "mark" => s.back = Some(0xFFF3A3),
            "a" if e.attr("href").is_some() => { s.face.color = 0x1A5FB4; s.face.underline = true }
            "script" | "style" | "head" | "title" | "template" | "svg" | "iframe" | "option" | "datalist" | "audio" | "video" | "object" | "canvas" | "dialog" | "meta" | "link" => s.display = Display::None,
            _ => {}
        }
        if let Some(c) = e.attr("bgcolor").and_then(color) { s.back = Some(c) }
        if t == "font" { if let Some(c) = e.attr("color").and_then(color) { s.face.color = c } }
        match e.attr("align") { Some("center") => s.align = 1, Some("right") => s.align = 2, _ => {} }
        if e.attr("hidden").is_some() || (e.attr("aria-hidden") == Some("true") && t != "img") { s.display = Display::None }
        let mut m: Vec<(u32, usize)> = Vec::new();
        let mut look = |k: &str| if let Some(v) = self.css.by.get(k) { for &r in v { if self.d.matches(n, &self.css.rules[r].sel) { m.push((self.css.rules[r].weight, r)) } } };
        look(t);
        if n == 0 { look("body") }
        look("");
        if let Some(i) = e.attr("id") { look(&alloc::format!("#{i}")) }
        if let Some(c) = e.attr("class") { for c in c.split_ascii_whitespace() { look(&alloc::format!(".{c}")) } }
        m.sort_unstable();
        let inline = e.attr("style").map(props).unwrap_or_default();
        let sheets: Vec<(Prop, bool)> = m.iter().flat_map(|(_, r)| self.css.rules[*r].props.iter().copied()).collect();
        for pass in [false, true] { for (p, imp) in sheets.iter().chain(&inline) { if *imp == pass { match *p {
            Prop::Display(d) => if s.display != Display::None || !matches!(t, "script" | "style" | "head" | "title" | "svg" | "iframe" | "template" | "video" | "audio") { s.display = d },
            Prop::Color(c) => s.face.color = c, Prop::Back(c) => s.back = c, Prop::Bold(b) => s.face.bold = b, Prop::Align(a) => s.align = a, Prop::Underline(u) => s.face.underline = u, Prop::NoBullet => s.plain = true,
            Prop::Size(v, rel) => s.face.size = if rel == 1 { up.face.size * v / 100 } else { v },
        } } } }
        if s.face.size <= 1 { s.display = Display::None }
        s.face.size = s.face.size.clamp(11, 48);
        s.on = s.back.unwrap_or(up.on);
        let lum = |c: u32| ((c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255)) as i32 / 10;
        if (lum(s.face.color) - lum(s.on)).abs() < 70 { s.face.color = if lum(s.on) > 128 { 0x202124 } else { 0xF1F3F4 } }
        s
    }

    fn flush(&mut self) {
        self.space = false;
        if self.line.is_empty() { self.lx = 0; return }
        let h = self.line.iter().map(|i| i.h).max().unwrap();
        self.extent = self.extent.max(self.left + self.lx);
        let shift = match self.align { 1 => (self.width - self.lx) / 2, 2 => self.width - self.lx, _ => 0 }.max(0) * (self.measuring == 0) as i32;
        for mut i in self.line.drain(..) {
            i.x += self.left + shift;
            // Text shares a baseline; other things sit on the line's bottom.
            i.y = self.y + h - i.h - if matches!(i.kind, Kind::Text(..)) { (h - i.h) / 5 } else { 0 };
            self.page.items.push(i);
        }
        self.y += h;
        self.lx = 0;
    }
    fn put(&mut self, w: i32, h: i32, kind: Kind, link: u32) {
        if self.lx > 0 && self.lx + w > self.width { self.flush() }
        self.line.push(Item { x: self.lx, y: 0, w, h, kind, link });
        self.lx += w;
    }
    fn text(&mut self, t: &str, s: &Style) {
        let lh = s.face.size * 3 / 2;
        if s.pre {
            for (i, l) in t.split('\n').enumerate() {
                if i > 0 { if self.line.is_empty() { self.y += lh } else { self.flush() } }
                let l = l.replace('\t', "    ");
                if !l.is_empty() { let w: i32 = l.chars().map(|c| self.env.advance(c, &s.face)).sum(); self.line.push(Item { x: self.lx, y: 0, w, h: lh, kind: Kind::Text(l, s.face), link: s.link }); self.lx += w }
            }
            return;
        }
        let sp = self.env.advance(' ', &s.face);
        let ws = |c: char| matches!(c, ' ' | '\n' | '\t' | '\r');
        if t.starts_with(ws) { self.space = true }
        for word in t.split(ws).filter(|w| !w.is_empty()) {
            let mut rest: String = word.chars().filter(|c| !matches!(c, '\u{200B}' | '\u{200E}' | '\u{FEFF}')).collect();
            while !rest.is_empty() {
                let mut w = 0;
                let mut cut = rest.len();
                for (i, c) in rest.char_indices() { let a = self.env.advance(c, &s.face); if w + a > self.width.max(40) && i > 0 { cut = i; break } w += a }
                let tail = rest.split_off(cut);
                let gap = if self.space && self.lx > 0 { sp } else { 0 };
                if self.lx > 0 && self.lx + gap + w > self.width { self.flush() }
                let gap = if self.lx > 0 { gap } else { 0 };
                self.space = false;
                match self.line.last_mut() {
                    Some(Item { w: iw, kind: Kind::Text(it, f), link, .. }) if *f == s.face && *link == s.link => { if gap > 0 { it.push(' ') } it.push_str(&rest); *iw += gap + w }
                    _ => self.line.push(Item { x: self.lx + gap, y: 0, w, h: lh, kind: Kind::Text(core::mem::take(&mut rest), s.face), link: s.link }),
                }
                self.lx += gap + w;
                rest = tail;
            }
            self.space = true;
        }
        if !t.ends_with(ws) { self.space = false }
    }
    fn kids(&mut self, n: usize, s: &Style, form: usize) {
        if self.depth > 150 { return }
        self.depth += 1;
        for i in 0..self.d.nodes[n].kids.len() { self.node(self.d.nodes[n].kids[i], s, form) }
        self.depth -= 1;
    }
    fn node(&mut self, n: usize, up: &Style, form: usize) {
        let d = self.d;
        let e = &d.nodes[n];
        if e.tag.is_empty() { self.text(&e.text, up); return }
        let mut s = self.style(n, up);
        if s.display == Display::None { if e.tag == "input" { self.field(n, form, true, &s) } return }
        if let Some(id) = e.attr("id").or(if e.tag == "a" { e.attr("name") } else { None }) { let y = self.y; self.page.anchors.entry(id.into()).or_insert(y); }
        match e.tag.as_str() {
            "br" => { if self.line.is_empty() { self.y += s.face.size * 3 / 2 } else { self.flush() } return }
            "wbr" => return,
            "hr" => { self.flush(); self.y += 8; let (x, y, w) = (self.left, self.y, self.width); self.page.items.push(Item { x, y, w, h: 1, kind: Kind::Rect(0xC8CCD2), link: 0 }); self.y += 9; return }
            "img" => { self.image(n, &s); return }
            "input" | "button" | "textarea" | "select" => { self.field(n, form, false, &s); return }
            "table" => { self.table(n, &s, form); return }
            _ => {}
        }
        if self.main && self.measuring == 0 && (e.tag == "nav" || e.attr("role") == Some("navigation")) { self.later.push((n, form)); return }
        if e.tag == "a" && e.attr("href").is_some_and(|h| h.starts_with('#')) { let t = self.inner_text(n).to_lowercase(); if ["jump to", "skip to", "zum inhalt"].iter().any(|p| t.starts_with(p)) { return } }
        if e.tag == "a" { if let Some(h) = e.attr("href") { if !h.starts_with("javascript:") { self.page.links.push(h.into()); s.link = self.page.links.len() as u32 } } }
        if s.display == Display::Inline { self.kids(n, &s, form); return }
        let form = if e.tag == "form" { n } else { form };
        self.flush();
        let gap = match e.tag.as_str() { "p" | "ul" | "ol" | "dl" | "blockquote" | "figure" | "pre" => 10, "h1" | "h2" => 14, "h3" | "h4" | "h5" | "h6" => 10, "li" => 2, _ => 0 };
        let indent = match e.tag.as_str() { "ul" | "ol" | "blockquote" | "dd" => 26, _ => 0 };
        self.y += gap;
        let (left, width, align) = (self.left, self.width, self.align);
        self.align = s.align;
        self.left += indent;
        self.width -= indent;
        let pad = if s.back.is_some() && s.back != up.back && n != 0 { 8 } else { 0 };
        self.left += pad; self.width -= pad * 2; self.y += pad / 2;
        let (y0, at) = (self.y - pad / 2, self.page.items.len());
        if e.tag == "li" && !s.plain {
            let p = &d.nodes[e.parent];
            let (x, y, h) = (self.left, self.y, s.face.size * 3 / 2);
            if p.tag == "ol" {
                let i = p.kids.iter().filter(|&&k| d.nodes[k].tag == "li").position(|&k| k == n).unwrap_or(0) + 1;
                let t = alloc::format!("{i}.");
                let w: i32 = t.chars().map(|c| self.env.advance(c, &s.face)).sum();
                self.page.items.push(Item { x: x - w - 7, y, w, h, kind: Kind::Text(t, s.face), link: 0 });
            } else if indent == 0 && p.tag == "ul" { self.page.items.push(Item { x: x - 15, y: y + h / 2 - 2, w: 5, h: 5, kind: Kind::Bullet(s.face.color), link: 0 }) }
        }
        if s.display == Display::Row {
            // Flex rows: children flow side by side, separated by a gap, and wrap.
            for &k in &d.nodes[n].kids {
                let simple = !d.nodes[k].kids.iter().any(|&g| BLOCKS.contains(&d.nodes[g].tag.as_str()) && d.nodes[g].tag != "p");
                if simple && BLOCKS.contains(&d.nodes[k].tag.as_str()) {
                    let ks = self.style(k, &s);
                    if ks.display == Display::None { continue }
                    self.kids(k, &ks, form);
                    self.space = false;
                } else { self.node(k, &s, form) }
                if self.lx > 0 { self.lx += 12 }
            }
        } else { self.kids(n, &s, form) }
        self.flush();
        if e.tag == "li" && self.y == y0 + pad / 2 { self.page.items.truncate(at) }
        self.y += pad / 2;
        if let Some(c) = s.back.filter(|_| pad > 0 && self.y > y0) { self.page.items.insert(at, Item { x: left + indent, y: y0, w: width - indent, h: self.y - y0, kind: Kind::Rect(c), link: 0 }) }
        (self.left, self.width, self.align) = (left, width, align);
        self.y += gap;
    }
    fn image(&mut self, n: usize, s: &Style) {
        let e = &self.d.nodes[n];
        let src = e.attr("src").filter(|v| !v.starts_with("data:")).or(e.attr("data-src")).unwrap_or("");
        let px = |k: &str| e.attr(k).and_then(|v| v.trim_end_matches("px").parse::<i32>().ok()).filter(|v| *v > 0);
        if src.is_empty() || src.starts_with("data:") || px("width") == Some(1) || px("height") == Some(1) { return }
        if !self.page.images.iter().any(|i| i == src) { self.page.images.push(src.into()) }
        let (iw, ih) = self.env.image(src).unwrap_or((0, 0));
        let (w, h) = match (px("width"), px("height")) {
            (Some(w), Some(h)) => (w, h), (Some(w), None) if iw > 0 => (w, w * ih / iw), (None, Some(h)) if ih > 0 => (h * iw / ih, h), _ => (iw, ih) };
        if w <= 0 || h <= 0 {
            if let Some(a) = e.attr("alt").filter(|a| !a.is_empty() && a.len() < 80) { let f = Style { face: Face { color: 0x6B7280, ..s.face }, ..*s }; self.text(a, &f) }
            return;
        }
        let (w, h) = if w > self.width { (self.width, (h * self.width / w).max(1)) } else { (w, h) };
        self.put(w, h, Kind::Image(src.into()), s.link);
    }
    fn inner_text(&self, n: usize) -> String {
        let e = &self.d.nodes[n];
        let mut t = e.text.clone();
        for &k in &e.kids { if !matches!(self.d.nodes[k].tag.as_str(), "svg" | "style" | "script") { t.push_str(&self.inner_text(k)) } }
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    fn field(&mut self, n: usize, form: usize, hidden: bool, s: &Style) {
        let e = &self.d.nodes[n];
        let ty = e.attr("type").unwrap_or("").to_ascii_lowercase();
        let mut value = e.attr("value").unwrap_or("").to_string();
        let kind = match (e.tag.as_str(), ty.as_str()) {
            _ if hidden => if ty == "hidden" { FieldKind::Hidden } else { return },
            ("button", "button") => return,
            // Outside a form these only work with JavaScript.
            ("button", _) | (_, "checkbox" | "radio") if form == 0 => return,
            ("button", _) => { value = self.inner_text(n); if value.is_empty() { value = e.attr("aria-label").or(e.attr("title")).unwrap_or("OK").into() } FieldKind::Submit }
            ("select", _) => return,
            (_, "hidden") => FieldKind::Hidden,
            (_, "submit" | "image") => { if value.is_empty() { value = "Submit".into() } FieldKind::Submit }
            (_, "button" | "reset" | "file" | "range" | "color") => return,
            (_, "checkbox" | "radio") => { if e.attr("checked").is_none() { value.clear() } else if value.is_empty() { value = "on".into() } FieldKind::Check }
            _ => { if e.tag == "textarea" { value = e.text.clone() } FieldKind::Text }
        };
        let id = self.page.fields.len();
        let w = match kind {
            FieldKind::Hidden => 0, FieldKind::Check => 18,
            FieldKind::Submit => value.chars().map(|c| self.env.advance(c, &Face { size: 14, bold: false, ..s.face })).sum::<i32>() + 28,
            FieldKind::Text => e.attr("size").and_then(|v| v.parse::<i32>().ok()).map_or(260, |v| v.clamp(8, 60) * 9).min(self.width),
        };
        self.page.fields.push(Field { node: n, form, name: e.attr("name").unwrap_or("").into(), value, kind });
        if kind != FieldKind::Hidden { if self.lx > 0 { self.lx += 6 } self.put(w, if kind == FieldKind::Check { 20 } else { 32 }, Kind::Field(id), 0); self.lx += 6 }
    }

    /// Lays out a subtree in its own box; returns items relative to (0, 0), with height and used width.
    fn boxed(&mut self, n: usize, s: &Style, width: i32, form: usize) -> (Vec<Item>, i32, i32) {
        let saved = (core::mem::take(&mut self.page.items), core::mem::take(&mut self.line), self.lx, self.left, self.width, self.y, self.align, self.extent, self.space);
        (self.lx, self.left, self.width, self.y, self.align, self.extent, self.space) = (0, 0, width.max(20), 0, s.align, 0, false);
        self.kids(n, s, form);
        self.flush();
        let used = self.page.items.iter().map(|i| if matches!(i.kind, Kind::Rect(_)) { 0 } else { i.x + i.w }).max().unwrap_or(0).max(self.extent);
        let r = (core::mem::take(&mut self.page.items), self.y, used);
        (self.page.items, self.line, self.lx, self.left, self.width, self.y, self.align, self.extent, self.space) = saved;
        r
    }
    fn table(&mut self, n: usize, s: &Style, form: usize) {
        self.flush();
        let d = self.d;
        let mut rows: Vec<(usize, Style)> = Vec::new();
        let mut stack: Vec<(usize, Style)> = alloc::vec![(n, *s)];
        while let Some((k, st)) = stack.pop() {
            let mut add = Vec::new();
            for &c in &d.nodes[k].kids {
                match d.nodes[c].tag.as_str() {
                    "tr" | "caption" => { let t = self.style(c, &st); if t.display != Display::None { add.push((c, t)) } }
                    "tbody" | "thead" | "tfoot" => { let t = self.style(c, &st); if t.display != Display::None { for &r in &d.nodes[c].kids { if d.nodes[r].tag == "tr" { let u = self.style(r, &t); if u.display != Display::None { add.push((r, u)) } } } } }
                    "form" | "center" | "div" => { let t = self.style(c, &st); stack.push((c, t)) }
                    _ => {}
                }
            }
            rows.extend(add);
        }
        self.tables += 1;
        // A centered table does not center the text in its cells.
        for r in &mut rows { if d.nodes[r.0].attr("align").is_none() && d.nodes[r.0].tag == "tr" { r.1.align = 0 } }
        let mut cells: Vec<Vec<(usize, Style, usize)>> = Vec::new();
        for (r, st) in &rows {
            if d.nodes[*r].tag == "caption" { cells.push(alloc::vec![(*r, *st, 1000)]); continue }
            let mut v = Vec::new();
            for &c in &d.nodes[*r].kids { if matches!(d.nodes[c].tag.as_str(), "td" | "th") {
                let mut t = self.style(c, st);
                if t.display == Display::None { continue }
                if t.back.is_none() { t.back = st.back }
                v.push((c, t, d.nodes[c].attr("colspan").and_then(|v| v.parse().ok()).unwrap_or(1usize).clamp(1, 50)))
            } }
            cells.push(v);
        }
        let cols = cells.iter().filter(|r| r.first().is_none_or(|c| c.2 < 1000)).map(|r| r.iter().map(|c| c.2).sum::<usize>()).max().unwrap_or(0).min(60);
        if cols == 0 || self.tables > 6 { for r in &cells { for (c, st, _) in r { self.kids(*c, st, form); self.flush() } } self.tables -= 1; return }
        // Natural width of each column, measured without wrapping.
        let mut want = alloc::vec![0i32; cols];
        let keep = (self.page.links.len(), self.page.fields.len());
        for r in cells.iter().take(60) { let mut x = 0; for (c, st, span) in r {
            if *span == 1 && x < cols { self.measuring += 1; let (_, _, w) = self.boxed(*c, st, 4000, form); self.measuring -= 1; want[x] = want[x].max(w.min(1200) + 12) }
            x += (*span).min(1000);
        } }
        self.page.links.truncate(keep.0);
        self.page.fields.truncate(keep.1);
        for w in &mut want { *w = (*w).max(12) }
        let total: i32 = want.iter().sum();
        let avail = self.width;
        if total > avail {
            // Shrink wide columns first: narrow ones keep their natural width.
            let (mut left, mut open) = (avail, cols as i32);
            let mut order: Vec<usize> = (0..cols).collect();
            order.sort_by_key(|&i| want[i]);
            for i in order { want[i] = want[i].min((left / open).max(24)); left -= want[i]; open -= 1 }
        } else if d.nodes[n].attr("width").is_some_and(|w| w == "100%" || w == "85%") { *want.iter_mut().max_by_key(|w| **w).unwrap() += avail - total }
        let total: i32 = want.iter().sum();
        let x0 = self.left + if s.align == 1 || self.align == 1 { ((avail - total) / 2).max(0) } else { 0 };
        self.y += 2;
        let table_at = self.page.items.len();
        let ty = self.y;
        for r in &cells {
            let (mut x, mut col, mut h, mut out) = (x0, 0, 0, Vec::new());
            for (c, st, span) in r {
                let w: i32 = want[col.min(cols)..(col + span).min(cols)].iter().sum();
                let (items, ch, _) = self.boxed(*c, st, w - 12, form);
                h = h.max(ch + 6);
                out.push((x, w, items, st.back));
                x += w;
                col += span;
            }
            for (x, w, items, back) in out {
                if let Some(c) = back { let y = self.y; self.page.items.push(Item { x, y, w, h, kind: Kind::Rect(c), link: 0 }) }
                for mut i in items { i.x += x + 6; i.y += self.y + 3; self.page.items.push(i) }
            }
            self.y += h;
        }
        if let Some(c) = s.back { let h = self.y - ty; self.page.items.insert(table_at, Item { x: x0, y: ty, w: total, h, kind: Kind::Rect(c), link: 0 }) }
        self.extent = self.extent.max(x0 + total);
        self.y += 4;
        self.tables -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct E;
    impl Env for E { fn advance(&mut self, _: char, _: &Face) -> i32 { 8 } fn image(&self, _: &str) -> Option<(i32, i32)> { None } }
    fn texts(h: &str) -> Vec<(i32, i32, String)> {
        let d = parse(h);
        let mut css = Sheet::default();
        for n in &d.nodes { if n.tag == "style" { css.add(&n.text, 800) } }
        layout(&d, &css, 800, &mut E).items.into_iter().filter_map(|i| if let Kind::Text(t, _) = i.kind { Some((i.x, i.y, t)) } else { None }).collect()
    }
    #[test] fn basics() {
        let t = texts("<title>x</title><p>Hello <b>big</b> w&ouml;rld<p>Second<script>if(a<b){}</script>");
        assert_eq!(t.iter().map(|t| t.2.as_str()).collect::<Vec<_>>(), ["Hello", "big", "wörld", "Second"]);
        assert_eq!((t[0].1, t[0].0 + 48), (t[1].1, t[1].0));
        assert!(t[3].1 > t[0].1);
    }
    #[test] fn css_hides() { assert_eq!(texts("<style>/*x*/.a .b{display:none} #k{display:none!important} @media print{p{display:none}}</style><div class='a z'><i class=b>no</i><p>yes</p></div><p id=k style='display:block'>no</p>").len(), 1) }
    #[test] fn table_columns() {
        let t = texts("<table><tr><td>a<td>b<tr><td>longer<td>d</table>after");
        assert_eq!(t.len(), 5);
        assert_eq!(t[1].0, t[3].0);
        assert!(t[1].0 > t[2].0 + 48 && t[4].1 > t[3].1);
    }
    #[test] fn wraps() { assert!(texts(&"word ".repeat(100)).len() >= 5) }
    #[test] fn odd_input_does_not_panic() { for s in ["<", "<a", "<a href=", "<a b='", "&#xFFFFFFFF;&", "<!--", "</", "<style>{", "<style>a{", "<td><table><td></table></td>", "<p ü=ß>ä", "<style>:root{} *{} >a{color:#1} [x{}</style>"] { texts(s); } }
}
#[cfg(test)]
mod page_tests {
    use super::*;
    struct E;
    impl Env for E { fn advance(&mut self, _: char, _: &Face) -> i32 { 8 } fn image(&self, _: &str) -> Option<(i32, i32)> { None } }
    fn texts(h: &str) -> Vec<(i32, String)> { layout(&parse(h), &Sheet::default(), 800, &mut E).items.into_iter().filter_map(|i| if let Kind::Text(t, _) = i.kind { Some((i.x, t)) } else { None }).collect() }
    #[test] fn centered_table_is_compact() { let t = texts("<center><table><tr><td align=right>1.<td>Title</table></center>"); assert!(t[1].0 - t[0].0 < 60 && t[0].0 > 300, "{t:?}") }
    #[test] fn menus_follow_the_article() { let t = texts("<nav><a href=x>Menu</a></nav><a href='#c'>Skip to content</a><main><p>Article</main>"); assert_eq!(t.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["Article", "Menu"]) }
}
#[cfg(test)]
mod list_tests {
    use super::*;
    struct E;
    impl Env for E { fn advance(&mut self, _: char, _: &Face) -> i32 { 8 } fn image(&self, _: &str) -> Option<(i32, i32)> { None } }
    #[test] fn bullets_only_for_visible_items() {
        let d = parse("<style>.h{visibility:hidden}.n{list-style:none}</style><ul><li>a<li><i class=h>b</i><li class=h>c</ul><ul class=n><li>d</ul>");
        let mut css = Sheet::default();
        for n in &d.nodes { if n.tag == "style" { css.add(&n.text, 800) } }
        let p = layout(&d, &css, 800, &mut E);
        assert_eq!(p.items.iter().filter(|i| matches!(i.kind, Kind::Bullet(_))).count(), 1);
        assert_eq!(p.items.iter().filter(|i| matches!(i.kind, Kind::Text(..))).count(), 2);
    }
}
