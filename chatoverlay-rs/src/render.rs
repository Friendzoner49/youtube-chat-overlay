//! Vẽ từng tin nhắn và ghép khung chat, theo đúng bản Python từng phép làm tròn.
//! Message rendering and compositing; every rounding step follows the Python app.
use crate::{assets::Assets, chat::{Kind, Msg, Role, Run}, font::{Anchor, Data, Font}, pil::*};
use std::{collections::HashMap, rc::Rc, sync::{Arc, Mutex}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style { Text, Bubble, Panel }
/// Phần cài đặt ảnh hưởng tới hình vẽ / the options that change the picture
#[derive(Clone, Debug)]
pub struct Look { pub style: Style, pub font_size: i32, pub scale: f64, pub box_width: i32, pub margin_x: i32, pub margin_y: i32, pub max_lines: usize, pub avatars: bool }

const NAME: [Rgba; 4] = [[205, 205, 205, 255], [80, 214, 110, 255], [125, 165, 255, 255], [25, 25, 25, 255]];
const PILL: Rgba = [255, 214, 0, 255];

#[derive(Clone, Debug)]
pub struct Geometry { pub s: f64, fs: i32, fs_small: i32, line_h: i32, av: i32, gap: i32, emoji: i32, pub spacing: i32, pad_x: i32, pad_y: i32, pub radius: i32, card_r: i32, stroke: i32,
    pub panel_pad: i32, pub box_w: i32, inner_w: i32, pub margin_x: i32, pub margin_y: i32, pub fade_h: i32 }
impl Geometry {
    pub fn new(o: &Look, canvas_h: i32) -> Geometry {
        let s = canvas_h as f64 / 1080.0 * o.scale;
        let px = |v: i32| pyround(v as f64 * s).max(1);
        let fs = px(o.font_size);
        let r = |k: f64| pyround(fs as f64 * k);
        let panel_pad = if o.style == Style::Panel { px(12) } else { 0 };
        let box_w = px(o.box_width) / 2 * 2;
        Geometry { s, fs, fs_small: r(0.88).max(8), line_h: r(1.42), av: r(1.5), gap: px(10), emoji: r(1.3), spacing: px(if o.style == Style::Bubble { 8 } else { 6 }),
            pad_x: px(12), pad_y: px(6), radius: px(17), card_r: px(8), stroke: if o.style == Style::Text { r(0.1).max(1) } else { 0 }, panel_pad, box_w, inner_w: box_w - 2 * panel_pad,
            margin_x: pyround(o.margin_x as f64 * s), margin_y: pyround(o.margin_y as f64 * s), fade_h: px(26) }
    }
}

/// Dữ liệu font đã chọn, dùng chung giữa các luồng / chosen font files, shared between threads
#[derive(Clone)]
pub struct FontSet { pub reg: Data, pub bold: Data, pub emoji: Option<Data> }

#[derive(Clone, Copy, PartialEq)]
enum F { Reg, Bold, Small }
enum Tok { Space(f64), Gap(f64), Word(String, Rgba, f64), Img(Rc<Img>, i32, f64), Name(String, Rgba, f64, bool) }
impl Tok {
    fn w(&self) -> f64 { match self { Tok::Space(w) | Tok::Gap(w) | Tok::Word(_, _, w) | Tok::Img(_, _, w) | Tok::Name(_, _, w, _) => *w } }
    fn blank(&self) -> bool { matches!(self, Tok::Space(_) | Tok::Gap(_)) }
}
type Line = Vec<(Tok, f64)>;

pub struct Renderer { o: Look, g: Geometry, assets: Arc<Assets>, reg: Font, bold: Font, small: Font, emoji: Option<(Font, i32)>, base_off: i32, emoji_pad: i32, pill_px: i32,
    circle: Mask, avatars: HashMap<String, Rc<Img>>, icons: HashMap<&'static str, Rc<Img>>, emo: HashMap<String, Option<Rc<Img>>>, pics: HashMap<(String, i32), Option<Rc<Img>>> }

fn on(fg: Rgba, bg: Rgba) -> Rgba {
    let a = fg[3] as f64 / 255.0;
    let c = |i: usize| pyround(fg[i] as f64 * a + bg[i] as f64 * (1.0 - a)) as u8;
    [c(0), c(1), c(2), 255]
}
fn solid(c: Rgba) -> Rgba { [c[0], c[1], c[2], 255] }

impl Renderer {
    pub fn new(o: &Look, g: &Geometry, fonts: &FontSet, assets: Arc<Assets>) -> Result<Renderer, String> {
        let f = |d: &Data, s| Font::new(d.clone(), s).ok_or_else(|| t!("Không mở được font chữ.", "Could not open the font."));
        let mut reg = f(&fonts.reg, g.fs)?;
        let (t, b) = reg.vbox("Hgy");
        let base_off = pyround(g.line_h as f64 / 2.0 - (t + b) as f64 / 2.0);
        let emoji = fonts.emoji.as_ref().and_then(|d| [109, 96, 136, 160, 64, 48].iter().find_map(|&s| Some((Font::new(d.clone(), s)?, s))));
        let mut big = Mask::new(g.av * 4, g.av * 4);
        ellipse(&mut PenM(&mut big), [0.0, 0.0, (g.av * 4 - 1) as f64, (g.av * 4 - 1) as f64]);
        Ok(Renderer { bold: f(&fonts.bold, g.fs)?, small: f(&fonts.reg, g.fs_small)?, reg, emoji, base_off, emoji_pad: pyround(g.fs as f64 * 0.08).max(1), pill_px: pyround(g.fs as f64 * 0.3).max(2),
            circle: big.resize(g.av, g.av), avatars: HashMap::new(), icons: HashMap::new(), emo: HashMap::new(), pics: HashMap::new(), o: o.clone(), g: g.clone(), assets })
    }
    fn font(&mut self, f: F) -> &mut Font { match f { F::Reg => &mut self.reg, F::Bold => &mut self.bold, F::Small => &mut self.small } }

    // ---- ảnh nhỏ
    fn pic(&mut self, url: &str, px: i32) -> Option<Rc<Img>> {
        if url.is_empty() { return None; }
        let k = (url.to_string(), px);
        if let Some(i) = self.pics.get(&k) { return i.clone(); }
        let i = self.assets.open(url).map(|i| Rc::new(i.fit(px)));
        self.pics.insert(k, i.clone());
        i
    }
    fn avatar(&mut self, m: &Msg) -> Rc<Img> {
        let d = self.g.av;
        if let Some(i) = self.avatars.get(&m.avatar) { return i.clone(); }
        let letter = format!("?{}", m.author);
        let src = if m.avatar.is_empty() { None } else { self.assets.open(&m.avatar).map(|i| i.resize(d, d)) };
        let key = if src.is_some() { m.avatar.clone() } else { if let Some(i) = self.avatars.get(&letter) { return i.clone(); } letter };
        let mut im = src.unwrap_or_else(|| {
            use md5::Digest;
            let h = md5::Md5::digest(m.author.as_bytes());
            let h = ((h[0] as u32) << 16 | (h[1] as u32) << 8 | h[2] as u32) as f64 / 0xFFFFFF as f64;
            let (s, v) = (0.55, 0.78);
            let i = (h * 6.0) as i32;
            let f = h * 6.0 - i as f64;
            let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
            let c = match i % 6 { 0 => [v, t, p], 1 => [q, v, p], 2 => [p, v, t], 3 => [p, q, v], 4 => [t, p, v], _ => [v, p, q] }.map(|x| (x * 255.0) as u8);
            let mut im = Img::filled(d, d, [c[0], c[1], c[2], 255]);
            let l: String = m.author.trim_start_matches('@').chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
            let c = d as f64 / 2.0;
            // y lẻ .5: Pillow cộng phần lẻ vào độ cao rồi làm tròn / a half-pixel y only shifts Pillow's rounding
            self.bold.draw(&mut im, c, c, &l, [255; 4], 0, Anchor::Middle);
            im
        });
        im.mul_alpha(&self.circle);
        let im = Rc::new(im);
        self.avatars.insert(key, im.clone());
        im
    }
    fn icon(&mut self, kind: &'static str) -> Rc<Img> {
        if let Some(i) = self.icons.get(kind) { return i.clone(); }
        let sz = if kind == "smile" { self.g.emoji } else { pyround(self.g.fs as f64 * 0.85).max(8) };
        let n = sz * 4;
        let s = n as f64;
        let mut im = Img::new(n, n);
        match kind {
            "verified" => line(&mut PenC(&mut im, [200, 200, 200, 255]), n, &[(0.12 * s, 0.52 * s), (0.4 * s, 0.8 * s), (0.9 * s, 0.22 * s)], (0.16 * s) as i32, true),
            "wrench" => {
                let w = (0.2 * s) as i32;
                let h = w as f64 / 2.0;
                let p = &mut PenC(&mut im, NAME[2]);
                line(p, n, &[(0.18 * s, 0.82 * s), (0.6 * s, 0.4 * s)], w, false);
                ellipse(p, [0.18 * s - h, 0.82 * s - h, 0.18 * s + h, 0.82 * s + h]);
                ellipse(p, [0.42 * s, 0.1 * s, 0.92 * s, 0.6 * s]);
                ellipse(&mut PenC(&mut im, [0; 4]), [0.66 * s, -0.06 * s, 1.04 * s, 0.32 * s]);
            }
            _ => {
                ellipse(&mut PenC(&mut im, [255, 202, 40, 255]), [s * 0.06, s * 0.06, s * 0.94, s * 0.94]);
                let p = &mut PenC(&mut im, [60, 40, 10, 255]);
                for x in [0.34, 0.66] { ellipse(p, [s * (x - 0.07), s * 0.3, s * (x + 0.07), s * 0.48]); }
                arc(p, [s * 0.26, s * 0.3, s * 0.74, s * 0.76], 25.0, 155.0, (s * 0.07) as i32);
            }
        }
        let i = Rc::new(im.resize(sz, sz));
        self.icons.insert(kind, i.clone());
        i
    }
    fn system_emoji(&mut self, ch: &str) -> Option<Rc<Img>> {
        if ch.is_empty() { return None; }
        if let Some(i) = self.emo.get(ch) { return i.clone(); }
        let px = self.g.emoji;
        let i = self.emoji.as_mut().and_then(|(f, s)| f.emoji(ch, *s)).map(|i| Rc::new(i.fit(px)));
        self.emo.insert(ch.into(), i.clone());
        i
    }

    // ---- dàn chữ
    fn word(&mut self, s: &str, c: Rgba) -> Tok { Tok::Word(s.into(), c, self.reg.length(s)) }
    fn tokens(&mut self, runs: &[Run], c: Rgba, out: &mut Vec<Tok>) {
        let ws = |c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c);
        for r in runs {
            match r {
                Run::Text(t) => {
                    let mut rest = t.as_str();
                    while let Some(f) = rest.chars().next() {
                        let sp = ws(f);
                        let end = rest.find(|c| ws(c) != sp).unwrap_or(rest.len());
                        out.push(if sp { Tok::Space(self.reg.length(" ")) } else { self.word(&rest[..end], c) });
                        rest = &rest[end..];
                    }
                }
                Run::Emoji { url, alt, custom } => {
                    let px = self.g.emoji;
                    let i = self.pic(url, px).or_else(|| if *custom { Some(self.icon("smile")) } else { self.system_emoji(alt) });
                    match i { Some(i) => { let w = (i.w + 2 * self.emoji_pad) as f64; out.push(Tok::Img(i, self.emoji_pad, w)); } None if !alt.is_empty() => { let t = self.word(alt, c); out.push(t); } None => {} }
                }
            }
        }
    }
    fn split(&mut self, w: &str, c: Rgba, maxw: f64, first: f64) -> Vec<Tok> {
        let (mut out, mut s) = (vec![], String::new());
        let mut avail = if first > maxw * 0.3 { first } else { maxw };
        for ch in w.chars() {
            s.push(ch);
            if s.chars().nth(1).is_some() && self.reg.length(&s) > avail { s.pop(); out.push(self.word(&s, c)); s = ch.into(); avail = maxw; }
        }
        if !s.is_empty() { out.push(self.word(&s, c)); }
        out
    }
    fn wrap(&mut self, toks: Vec<Tok>, maxw: f64, ell: Rgba) -> Vec<Line> {
        let (mut lines, mut cur, mut x): (Vec<Line>, Line, f64) = (vec![], vec![], 0.0);
        fn flush(lines: &mut Vec<Line>, cur: &mut Line, x: &mut f64) { while cur.last().is_some_and(|t| t.0.blank()) { cur.pop(); } lines.push(std::mem::take(cur)); *x = 0.0; }
        for t in toks {
            if t.blank() { if !cur.is_empty() { let w = t.w(); cur.push((t, x)); x += w; } continue; }
            let parts = match &t { Tok::Word(s, c, w) if *w > maxw => { let (s, c) = (s.clone(), *c); self.split(&s, c, maxw, maxw - x) } _ => vec![t] };
            for t in parts {
                let w = t.w();
                if !cur.is_empty() && x + w > maxw { flush(&mut lines, &mut cur, &mut x); }
                cur.push((t, x));
                x += w;
            }
        }
        if !cur.is_empty() || lines.is_empty() { flush(&mut lines, &mut cur, &mut x); }
        let max = self.o.max_lines;
        if max > 0 && lines.len() > max {
            lines.truncate(max);
            let e = self.word("…", ell);
            let l = lines.last_mut().unwrap();
            while l.last().is_some_and(|(t, x)| t.blank() || x + t.w() + e.w() > maxw) { l.pop(); }
            let x = l.last().map(|(t, x)| x + t.w()).unwrap_or(0.0);
            l.push((e, x));
        }
        lines
    }
    fn draw_line(&mut self, im: &mut Img, line: &Line, ox: i32, oy: i32, stroke: i32) {
        let base = oy + self.base_off;
        let lh = self.g.line_h;
        let ox = ox as f64;
        let mut i = 0;
        while i < line.len() {
            let (t, x) = &line[i];
            i += 1;
            match t {
                Tok::Space(_) | Tok::Gap(_) => {}
                Tok::Img(p, pad, _) => im.over(p, pyround(ox + x + *pad as f64), oy + (lh - p.h).div_euclid(2), 255),
                Tok::Name(s, c, w, true) => {
                    let ph = pyround(self.g.fs as f64 * 1.25);
                    let y0 = (oy + (lh - ph).div_euclid(2)) as f64;
                    round_rect(&mut PenC(im, PILL), [ox + x, y0, ox + x + w, y0 + ph as f64], ph / 2);
                    self.bold.draw(im, ox + x + self.pill_px as f64, base as f64, s, *c, 0, Anchor::Baseline);
                }
                Tok::Name(s, c, _, false) => self.bold.draw(im, ox + x, base as f64, s, *c, stroke, Anchor::Baseline),
                Tok::Word(s, c, _) => {
                    let mut s = s.clone();
                    while let Some((n, _)) = line.get(i) {
                        match n { Tok::Word(a, k, _) if k == c => s.push_str(a), Tok::Space(_) => s.push(' '), _ => break }
                        i += 1;
                    }
                    self.reg.draw(im, ox + x, base as f64, s.trim_end(), *c, stroke, Anchor::Baseline);
                }
            }
        }
    }
    fn fit(&mut self, s: &str, f: F, limit: f64) -> String {
        let f = self.font(f);
        if f.length(s) <= limit { return s.into(); }
        let mut s = s.to_string();
        loop {
            s.push('…');
            if s.chars().nth(1).is_none() || f.length(&s) <= limit { return s; }
            s.pop(); s.pop();
        }
    }

    // ---- từng loại tin
    /// draw=false: chỉ tính chiều cao / only measure the height
    pub fn render(&mut self, m: &Msg, draw: bool) -> Img { if m.kind == Kind::Text { self.text(m, draw) } else { self.card(m, draw) } }

    fn text(&mut self, m: &Msg, draw: bool) -> Img {
        let g = self.g.clone();
        let bubble = self.o.style == Style::Bubble;
        let (px, py) = if bubble { (g.pad_x, g.pad_y) } else { (g.stroke + 1, g.stroke + 1) };
        let av = if self.o.avatars { g.av } else { 0 };
        let tx = if av > 0 { av + g.gap } else { 0 };
        let maxw = (g.inner_w - 2 * px - tx) as f64;
        let owner = m.role == Role::Owner;
        let pp = if owner { 2 * self.pill_px } else { 0 } as f64;
        let name = self.fit(&m.author, F::Bold, maxw * 0.75 - pp);
        let w = self.bold.length(&name) + pp;
        let mut toks = vec![Tok::Name(name, NAME[m.role as usize], w, owner)];
        let mut icons = vec![];
        if m.verified { icons.push(self.icon("verified")); }
        if m.role == Role::Moderator { icons.push(self.icon("wrench")); }
        icons.extend(self.pic(&m.badge, pyround(g.fs as f64 * 0.85).max(8)));
        for i in icons { let p = pyround(g.fs as f64 * 0.15).max(1); let w = (i.w + p) as f64; toks.push(Tok::Img(i, p, w)); }
        toks.push(Tok::Gap(self.reg.length(" ") * 1.5));
        let col = if m.dim { [185, 185, 185, 255] } else { [255; 4] };
        self.tokens(&m.runs, col, &mut toks);
        let lines = self.wrap(toks, maxw, col);
        let lh = g.line_h;
        let ty = if av > 0 { ((av - lh).div_euclid(2)).max(0) } else { 0 };
        let ay = ty + (lh - av).div_euclid(2);
        let h = (ay + av).max(ty + lines.len() as i32 * lh) + 2 * py;
        if !draw { return Img { w: g.inner_w, h, p: vec![] }; }
        let lw = lines.iter().flatten().filter(|t| !t.0.blank()).map(|(t, x)| x + t.w()).fold(0.0, f64::max);
        let w = if bubble { (g.inner_w as f64).min((2 * px + tx) as f64 + lw + 2.0) as i32 } else { g.inner_w };
        let mut im = Img::new(w, h);
        if bubble { round_rect(&mut PenC(&mut im, [0, 0, 0, 150]), [0.0, 0.0, (w - 1) as f64, (h - 1) as f64], g.radius.min(h / 2)); }
        if av > 0 { let a = self.avatar(m); im.over(&a, px, py + ay, 255); }
        for (k, l) in lines.iter().enumerate() { self.draw_line(&mut im, l, px + tx, py + ty + k as i32 * lh, g.stroke); }
        im
    }
    fn card(&mut self, m: &Msg, draw: bool) -> Img {
        let g = self.g.clone();
        let (w, pad) = (g.inner_w, g.pad_x);
        let av = if self.o.avatars { g.av } else { 0 };
        let hx = pad + if av > 0 { av + g.gap } else { 0 };
        let (l1, l2) = (pyround(g.fs_small as f64 * 1.3), pyround(g.fs as f64 * 1.3));
        let header = 2 * pad + av.max(l1 + l2);
        let (mut lines, mut body, mut sticker) = (vec![], 0, None);
        if m.kind == Kind::Sticker {
            sticker = self.pic(&m.sticker, g.fs * 3);
            if let Some(s) = &sticker { body = s.h + 2 * pad; }
        } else if !m.runs.is_empty() {
            let fg = on(m.body_fg, m.body_bg);
            let mut toks = vec![];
            self.tokens(&m.runs, fg, &mut toks);
            lines = self.wrap(toks, (w - 2 * pad) as f64, fg);
            body = lines.len() as i32 * g.line_h + 2 * g.pad_y + pad / 2;
        }
        let h = header + body;
        if !draw { return Img { w, h, p: vec![] }; }
        let mut im = Img::new(w, h);
        let (r, x1) = (g.card_r, (w - 1) as f64);
        if body > 0 {
            round_rect(&mut PenC(&mut im, solid(m.body_bg)), [0.0, 0.0, x1, (h - 1) as f64], r);
            let p = &mut PenC(&mut im, solid(m.header_bg));
            round_rect(p, [0.0, 0.0, x1, (header - 1) as f64], r);
            rect(p, [0.0, (header - r) as f64, x1, (header - 1) as f64]);
        } else { round_rect(&mut PenC(&mut im, solid(m.header_bg)), [0.0, 0.0, x1, (h - 1) as f64], r); }
        if av > 0 { let a = self.avatar(m); im.over(&a, pad, (header - av).div_euclid(2), 255); }
        let ty = (header - (l1 + l2)).div_euclid(2);
        let limit = (w - hx - pad) as f64;
        let s = self.fit(&m.author, F::Small, limit);
        self.small.draw(&mut im, hx as f64, (ty + (l1 as f64 * 0.8) as i32) as f64, &s, on(m.header_fg, m.header_bg), 0, Anchor::Baseline);
        let s = self.fit(&m.amount, F::Bold, limit);
        self.bold.draw(&mut im, hx as f64, (ty + l1 + (l2 as f64 * 0.78) as i32) as f64, &s, on(m.amount_fg, m.header_bg), 0, Anchor::Baseline);
        if let Some(s) = sticker { im.over(&s, pad, header + pad, 255); }
        for (k, l) in lines.iter().enumerate() { self.draw_line(&mut im, l, pad, header + g.pad_y + pad / 4 + k as i32 * g.line_h, 0); }
        im
    }
}

// ---------------------------------------------------------------- dòng thời gian
/// (độ trượt, [(tin, alpha 0..255)]): hai khung cùng khoá thì giống hệt nhau / frames with equal keys are identical
pub type Key = (i32, Vec<(u32, u8)>);
pub struct Timeline { pub shows: Vec<f64>, pub heights: Vec<i32>, anims: Vec<f64>, spacing: i32, maxv: usize, hide: f64 }
impl Timeline {
    pub fn new(shows: Vec<f64>, heights: Vec<i32>, anim: f64, spacing: i32, maxv: usize, hide: f64) -> Timeline {
        let anims = (0..shows.len()).map(|k| shows.get(k + 1).map_or(anim, |n| anim.min(n - shows[k]))).collect();
        Timeline { shows, heights, anims, spacing, maxv, hide }
    }
    fn age(&self, i: usize, t: f64) -> f64 {
        if self.hide <= 0.0 { return 1.0; }
        let r = self.shows[i] + self.hide - t;
        if r <= 0.0 { 0.0 } else { (r / 0.4).min(1.0) }
    }
    pub fn max_shown(&self) -> usize { self.maxv }
    pub fn key(&self, t: f64) -> Key {
        let n = self.shows.partition_point(|&s| s <= t);
        if n == 0 { return (0, vec![]); }
        let k = n - 1;
        let p = if self.anims[k] <= 0.0 { 1.0 } else { ((t - self.shows[k]) / self.anims[k]).min(1.0) };
        let e = 1.0 - (1.0 - p).powf(3.0);
        let mut v = vec![];
        let mut add = |i: usize, a: f64| if a > 0.004 { v.push((i as u32, pyround(a * 255.0) as u8)) };
        if p < 1.0 && k >= self.maxv { add(k - self.maxv, self.age(k - self.maxv, t) * (1.0 - e)); }
        for i in (k + 1).saturating_sub(self.maxv)..=k { add(i, self.age(i, t) * if i == k { e } else { 1.0 }); }
        (if p < 1.0 { pyround((self.heights[k] + self.spacing) as f64 * (1.0 - e)) } else { 0 }, v)
    }
}

// ---------------------------------------------------------------- ghép khung
/// Ảnh từng tin, vẽ một lần rồi dùng chung cho mọi luồng / each message is drawn once and shared by all threads
pub struct MsgCache { m: Mutex<HashMap<u32, (u64, Arc<Img>)>>, cap: usize }
impl MsgCache {
    pub fn new(cap: usize) -> MsgCache { MsgCache { m: Mutex::new(HashMap::new()), cap } }
    fn get(&self, i: u32, draw: impl FnOnce() -> Img) -> Arc<Img> {
        let tick = |m: &HashMap<u32, (u64, Arc<Img>)>| m.values().map(|v| v.0).max().unwrap_or(0) + 1;
        { let mut m = self.m.lock().unwrap(); if m.contains_key(&i) { let t = tick(&m); let e = m.get_mut(&i).unwrap(); e.0 = t; return e.1.clone(); } }
        let im = Arc::new(draw());
        let mut m = self.m.lock().unwrap();
        let t = tick(&m);
        m.insert(i, (t, im.clone()));
        if m.len() > self.cap { let old = *m.iter().min_by_key(|e| e.1 .0).unwrap().0; m.remove(&old); }
        im
    }
}
#[derive(Clone)]
pub struct Frame { pub w: i32, pub h: i32, mask: Vec<u8>, panel: Option<Arc<Img>>, pad: i32, spacing: i32 }
impl Frame {
    pub fn new(g: &Geometry, style: Style, h: i32) -> Frame {
        let top = g.panel_pad;
        let mask = (0..h).map(|y| if y < top { 0 } else if y < top + g.fade_h { (255 * (y - top) / g.fade_h) as u8 } else { 255 }).collect();
        let panel = (style == Style::Panel).then(|| {
            let mut p = Img::new(g.box_w, h);
            round_rect(&mut PenC(&mut p, [10, 10, 10, 150]), [0.0, 0.0, (g.box_w - 1) as f64, (h - 1) as f64], g.radius);
            Arc::new(p)
        });
        Frame { w: g.box_w, h, mask, panel, pad: g.panel_pad, spacing: g.spacing }
    }
    pub fn compose(&self, k: &Key, r: &mut Renderer, msgs: &[Msg], cache: &MsgCache) -> Img {
        let mut l = Img::new(self.w, self.h);
        let mut y = self.h - self.pad + k.0;
        for &(i, a) in k.1.iter().rev() {
            let im = cache.get(i, || r.render(&msgs[i as usize], true));
            y -= im.h;
            if y + im.h <= 0 { break; }
            l.over(&im, self.pad, y, a as u32);
            y -= self.spacing;
        }
        for (row, &m) in l.p.chunks_exact_mut((self.w * 4) as usize).zip(&self.mask) { if m < 255 { for p in row.chunks_exact_mut(4) { p[3] = chop_mul(p[3], m); } } }
        match &self.panel { None => l, Some(p) => { let mut o = (**p).clone(); o.over(&l, 0, 0, 255); o } }
    }
}
