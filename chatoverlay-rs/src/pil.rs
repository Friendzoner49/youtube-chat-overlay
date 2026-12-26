//! Ảnh RGBA và các phép vẽ, tính đúng từng bước như Pillow 13 (libImaging: Draw.c, Paste.c, AlphaComposite.c,
//! Resample.c, giấy phép MIT-CMU) để khung chat ra giống bản Python từng điểm ảnh.
//! Pixel operations that follow Pillow's integer maths step by step, so frames match the Python app.

pub type Rgba = [u8; 4];

#[derive(Clone, Default)]
pub struct Img { pub w: i32, pub h: i32, pub p: Vec<u8> }
/// Ảnh một kênh (mặt nạ) / single-channel mask
#[derive(Clone, Default)]
pub struct Mask { pub w: i32, pub h: i32, pub p: Vec<u8> }

#[inline] fn shift255(a: u32) -> u32 { ((a >> 8) + a) >> 8 }
#[inline] pub fn muldiv(a: u8, b: u8) -> u8 { shift255(a as u32 * b as u32 + 128) as u8 }
/// ImageChops.multiply: chia cắt phần dư, không làm tròn / truncating, unlike muldiv
#[inline] pub fn chop_mul(a: u8, b: u8) -> u8 { (a as u32 * b as u32 / 255) as u8 }
#[inline] fn blend(m: u8, a: u8, b: u8) -> u8 { shift255(a as u32 * (255 - m as u32) + b as u32 * m as u32 + 128) as u8 }

/// round() của Python (nửa về số chẵn) / Python's round()
pub fn pyround(v: f64) -> i32 { v.round_ties_even() as i32 }

#[inline]
fn over(d: &mut [u8], s: &[u8]) {
    let sa = s[3] as u32;
    if sa == 0 { return; }
    if sa == 255 { d[..4].copy_from_slice(&s[..4]); return; }
    let bl = d[3] as u32 * (255 - sa);
    let outa = sa * 255 + bl;
    let c1 = sa * 255 * 255 * 128 / outa;
    let c2 = 255 * 128 - c1;
    for i in 0..3 { d[i] = (shift255(s[i] as u32 * c1 + d[i] as u32 * c2 + (0x80 << 7)) >> 7) as u8; }
    d[3] = shift255(outa + 0x80) as u8;
}

impl Img {
    pub fn new(w: i32, h: i32) -> Img { Img { w, h, p: vec![0; (w.max(0) * h.max(0) * 4) as usize] } }
    pub fn filled(w: i32, h: i32, c: Rgba) -> Img { Img { w, h, p: c.repeat((w * h) as usize) } }

    /// dst.alpha_composite(im, (x, y)), cắt phần thừa / clipped alpha composite; `fade` nhân thêm vào alpha (v*a//255)
    pub fn over(&mut self, im: &Img, x: i32, y: i32, fade: u32) {
        let (x0, x1) = (x.max(0), (x + im.w).min(self.w));
        if x0 >= x1 { return; }
        for yy in y.max(0)..(y + im.h).min(self.h) {
            let d = ((yy * self.w + x0) * 4) as usize;
            let s = (((yy - y) * im.w + x0 - x) * 4) as usize;
            let n = ((x1 - x0) * 4) as usize;
            let (d, s) = (&mut self.p[d..d + n], &im.p[s..s + n]);
            if fade >= 255 { for (d, s) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) { over(d, s); } }
            else { for (d, s) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) { over(d, &[s[0], s[1], s[2], (s[3] as u32 * fade / 255) as u8]); } }
        }
    }
    /// draw_bitmap: đổ mực qua mặt nạ / paint ink through a mask (Paste.c fill_mask_L)
    pub fn ink(&mut self, m: &Mask, x: i32, y: i32, c: Rgba) {
        let (x0, x1) = (x.max(0), (x + m.w).min(self.w));
        for yy in y.max(0)..(y + m.h).min(self.h) {
            for xx in x0..x1 {
                let k = m.p[((yy - y) * m.w + xx - x) as usize];
                if k == 0 { continue; }
                let o = ((yy * self.w + xx) * 4) as usize;
                let o = &mut self.p[o..o + 4];
                let kc = if o[3] == 0 { 255 } else { k };
                for i in 0..3 { o[i] = blend(kc, o[i], c[i]); }
                o[3] = blend(k, o[3], c[3]);
            }
        }
    }
    pub fn mul_alpha(&mut self, m: &Mask) { for (p, k) in self.p.chunks_exact_mut(4).zip(&m.p) { p[3] = chop_mul(p[3], *k); } }

    /// Khung nhỏ nhất chứa điểm có alpha / bounding box of non-transparent pixels, cropped
    pub fn trimmed(&self) -> Option<Img> {
        let (mut l, mut t, mut r, mut b) = (self.w, self.h, -1, -1);
        for y in 0..self.h { for x in 0..self.w { if self.p[((y * self.w + x) * 4 + 3) as usize] != 0 {
            l = l.min(x); r = r.max(x); t = t.min(y); b = b.max(y); } } }
        if r < 0 { return None; }
        let mut o = Img::new(r - l + 1, b - t + 1);
        for y in t..=b { let s = ((y * self.w + l) * 4) as usize; let d = ((y - t) * o.w * 4) as usize; let n = (o.w * 4) as usize;
            o.p[d..d + n].copy_from_slice(&self.p[s..s + n]); }
        Some(o)
    }
    pub fn resize(&self, w: i32, h: i32) -> Img {
        if (w, h) == (self.w, self.h) { return self.clone(); }
        let mut p = self.p.clone();
        for c in p.chunks_exact_mut(4) { let a = c[3]; for i in 0..3 { c[i] = muldiv(c[i], a); } }
        let mut p = resample::<4>(p, self.w, self.h, w, h);
        for c in p.chunks_exact_mut(4) { let a = c[3] as u32; if a != 0 && a != 255 { for i in 0..3 { c[i] = (255 * c[i] as u32 / a).min(255) as u8; } } }
        Img { w, h, p }
    }
    /// Vừa khít trong ô vuông px (giữ tỉ lệ) / fit into a px box
    pub fn fit(&self, px: i32) -> Img {
        let r = px as f64 / self.w.max(self.h) as f64;
        self.resize(pyround(self.w as f64 * r).max(1), pyround(self.h as f64 * r).max(1))
    }
}
impl Mask {
    pub fn new(w: i32, h: i32) -> Mask { Mask { w, h, p: vec![0; (w.max(0) * h.max(0)) as usize] } }
    pub fn resize(&self, w: i32, h: i32) -> Mask { Mask { w, h, p: resample::<1>(self.p.clone(), self.w, self.h, w, h) } }
}

// ---------------------------------------------------------------- Resample.c, bộ lọc Lanczos
const PB: u32 = 22;
fn lanczos(x: f64) -> f64 {
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { let x = x * std::f64::consts::PI; x.sin() / x };
    if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}
fn coeffs(n: i32, out: i32) -> Vec<(usize, Vec<i32>)> {
    let scale = n as f64 / out as f64;
    let fs = scale.max(1.0);
    let sup = 3.0 * fs;
    let inv = 1.0 / fs;
    (0..out).map(|xx| {
        let c = (xx as f64 + 0.5) * scale;
        let lo = ((c - sup + 0.5) as i32).max(0);
        let hi = ((c + sup + 0.5) as i32).min(n);
        let mut k: Vec<f64> = (lo..hi).map(|x| lanczos((x as f64 - c + 0.5) * inv)).collect();
        let ww: f64 = k.iter().sum();
        if ww != 0.0 { for v in &mut k { *v /= ww; } }
        (lo as usize, k.iter().map(|&v| (if v < 0.0 { -0.5 } else { 0.5 } + v * (1u32 << PB) as f64) as i32).collect())
    }).collect()
}
fn clip(v: i32) -> u8 { (v >> PB).clamp(0, 255) as u8 }
fn horiz<const N: usize>(p: &[u8], w: i32, h: i32, out: i32) -> Vec<u8> {
    let ks = coeffs(w, out);
    let mut o = Vec::with_capacity((out * h) as usize * N);
    for row in p.chunks_exact(w as usize * N) {
        for (lo, k) in &ks {
            let mut s = [1i32 << (PB - 1); N];
            for (px, &c) in row[lo * N..].chunks_exact(N).zip(k) { for i in 0..N { s[i] += px[i] as i32 * c; } }
            o.extend(s.map(clip));
        }
    }
    o
}
fn vert<const N: usize>(p: &[u8], w: i32, h: i32, out: i32) -> Vec<u8> {
    let n = w as usize * N;
    let mut o = Vec::with_capacity(n * out as usize);
    let mut s = vec![0i32; n];
    for (lo, k) in coeffs(h, out) {
        s.fill(1 << (PB - 1));
        for (row, &c) in p[lo * n..].chunks_exact(n).zip(&k) { for (a, &b) in s.iter_mut().zip(row) { *a += b as i32 * c; } }
        o.extend(s.iter().map(|&v| clip(v)));
    }
    o
}
fn resample<const N: usize>(p: Vec<u8>, w: i32, h: i32, ow: i32, oh: i32) -> Vec<u8> {
    let hz = |p: Vec<u8>, h| if ow != w { horiz::<N>(&p, w, h, ow) } else { p };
    let vt = |p: Vec<u8>, w| if oh != h { vert::<N>(&p, w, h, oh) } else { p };
    if h - oh > 0 && h - oh > (w - ow) * 2 { hz(vt(p, w), oh) } else { vt(hz(p, h), ow) }
}

// ---------------------------------------------------------------- Draw.c
/// Mặt vẽ: gọi hline(x0, y, x1) gồm cả hai đầu / a surface that fills spans, both ends included
pub trait Pen { fn hline(&mut self, x0: i32, y: i32, x1: i32); }
pub struct PenC<'a>(pub &'a mut Img, pub Rgba);
impl Pen for PenC<'_> {
    fn hline(&mut self, x0: i32, y: i32, x1: i32) {
        let im = &mut *self.0;
        if y < 0 || y >= im.h || x0 >= im.w || x1 < 0 { return; }
        let (a, b) = (x0.max(0), x1.min(im.w - 1));
        if a > b { return; }
        for c in im.p[((y * im.w + a) * 4) as usize..((y * im.w + b + 1) * 4) as usize].chunks_exact_mut(4) { c.copy_from_slice(&self.1); }
    }
}
pub struct PenM<'a>(pub &'a mut Mask);
impl Pen for PenM<'_> {
    fn hline(&mut self, x0: i32, y: i32, x1: i32) {
        let im = &mut *self.0;
        if y < 0 || y >= im.h || x0 >= im.w || x1 < 0 { return; }
        let (a, b) = (x0.max(0), x1.min(im.w - 1));
        if a <= b { im.p[(y * im.w + a) as usize..=(y * im.w + b) as usize].fill(255); }
    }
}

struct Quarter { cx: i32, cy: i32, ex: i32, ey: i32, a2: i64, b2: i64, done: bool }
impl Quarter {
    fn new(a: i32, b: i32) -> Quarter {
        Quarter { cx: a, cy: b % 2, ex: a % 2, ey: b, a2: a as i64 * a as i64, b2: b as i64 * b as i64, done: a < 0 || b < 0 }
    }
    fn delta(&self, x: i32, y: i32) -> i64 { let (x, y) = (x as i64, y as i64); (self.a2 * y * y + self.b2 * x * x - self.a2 * self.b2).abs() }
    fn next(&mut self) -> Option<(i32, i32)> {
        if self.done { return None; }
        let r = (self.cx, self.cy);
        if r == (self.ex, self.ey) { self.done = true; return Some(r); }
        let (mut nx, mut ny) = (self.cx, self.cy + 2);
        let mut nd = self.delta(nx, ny);
        if nx > 1 {
            let d = self.delta(self.cx - 2, self.cy + 2);
            if nd > d { (nx, ny, nd) = (self.cx - 2, self.cy + 2, d); }
            if nd > self.delta(self.cx - 2, self.cy) { (nx, ny) = (self.cx - 2, self.cy); }
        }
        (self.cx, self.cy) = (nx, ny);
        Some(r)
    }
}
/// Các đoạn ngang (x0, y, x1) của vành elip dày w, trên lưới bước 2 / spans of an elliptic ring
fn ellipse_spans(a: i32, b: i32, w: i32) -> Vec<(i32, i32, i32)> {
    let mut out = vec![];
    let left = a % 2;
    let mut so = Quarter::new(a, b);
    if w < 1 { return out; }
    let Some((mut pr, mut py)) = so.next() else { return out };
    let mut si = Quarter::new(a - 2 * (w - 1), b - 2 * (w - 1));
    let mut pl = left;
    loop {
        let (y, mut l, r) = (py, pl, pr);
        let mut last = true;
        while let Some((cx, cy)) = so.next() { if cy > y { (pr, py) = (cx, cy); last = false; break; } }
        pl = left;
        while let Some((cx, cy)) = si.next() { if cy > y { pl = cx; break; } l = cx; }
        let two = l > 0 || l < r;
        let l2 = if l == 0 { 2 } else { l };
        out.push((-r, -y, -l));
        if two { out.push((l2, -y, r)); }
        if y > 0 { out.push((-r, y, -l)); if two { out.push((l2, y, r)); } }
        if last { return out; }
    }
}
/// Cây cắt nửa mặt phẳng / half-plane clipping tree
enum Clip { And(Box<Clip>, Box<Clip>), Or(Box<Clip>, Box<Clip>), Half(f64, f64, f64) }
impl Clip {
    fn both(and: bool, l: Clip, r: Clip) -> Clip { if and { Clip::And(Box::new(l), Box::new(r)) } else { Clip::Or(Box::new(l), Box::new(r)) } }
    fn flip(self) -> Clip { match self { Clip::Half(a, b, c) => Clip::Half(b, a, c),
        Clip::And(l, r) => Clip::both(true, l.flip(), r.flip()), Clip::Or(l, r) => Clip::both(false, l.flip(), r.flip()) } }
    fn cut(&self, mut x0: i32, y: i32, mut x1: i32) -> Vec<(i32, i32)> { // (x, +1/-1)
        const E: f64 = 1e-9;
        let (l, r, or) = match self {
            Clip::Half(a, b, c) => {
                let k = b * y as f64 + c;
                if a.abs() < E { if k < -E { return vec![]; } }
                else {
                    let ix = -k / a;
                    if a * x0 as f64 + b * y as f64 + c < E { x0 = (x0 as f64).max(ix).round() as i32; }
                    if a * x1 as f64 + b * y as f64 + c < E { x1 = (x1 as f64).min(ix).round() as i32; }
                }
                return if x0 <= x1 { vec![(x0, 1), (x1, -1)] } else { vec![] };
            }
            Clip::And(l, r) => (l, r, false), Clip::Or(l, r) => (l, r, true) };
        let (l1, l2) = (l.cut(x0, y, x1), r.cut(x0, y, x1));
        let (mut i, mut j, mut k1, mut k2) = (0, 0, 0, 0);
        let mut out: Vec<(i32, i32)> = vec![];
        while i < l1.len() || j < l2.len() {
            let t = if j >= l2.len() || (i < l1.len() && (l1[i].0 < l2[j].0 || (l1[i].0 == l2[j].0 && l1[i].1 > l2[j].1))) { i += 1; k1 += l1[i - 1].1; l1[i - 1] }
                else { j += 1; k2 += l2[j - 1].1; l2[j - 1] };
            let tail = out.last().map(|t| t.1);
            let keep = if or { (t.1 == 1 && tail != Some(1)) || (t.1 == -1 && k1 == 0 && k2 == 0) }
                else { (t.1 == 1 && tail != Some(1) && k1 > 0 && k2 > 0) || (t.1 == -1 && tail == Some(1) && (k1 == 0 || k2 == 0)) };
            if keep { out.push(t); }
        }
        out
    }
}
fn angles(mut al: f32, mut ar: f32) -> (f32, f32) {
    if ar - al >= 360.0 { return (0.0, 360.0); }
    let m = |v: f32| (v as f64 % 360.0) as f32;
    al = m(if al < 0.0 { (360.0 - (-al as f64 % 360.0)) as f32 } else { al });
    ar = al + if ar < al { ((360.0 - ((al - ar) as f64 % 360.0)) % 360.0) as f32 } else { m(ar - al) };
    (al, ar)
}
fn spans(pen: &mut dyn Pen, x0: i32, y0: i32, a: i32, b: i32, w: i32, clip: Option<&Clip>) {
    for (l, y, r) in ellipse_spans(a, b, w) {
        let yy = y0 + (y + b) / 2;
        match clip {
            None => pen.hline(x0 + (l + a) / 2, yy, x0 + (r + a) / 2),
            Some(c) => for e in c.cut(l, y, r).chunks_exact(2) { pen.hline(x0 + (e[0].0 + a) / 2, yy, x0 + (e[1].0 + a) / 2); },
        }
    }
}
pub fn ellipse(pen: &mut dyn Pen, b: [f64; 4]) {
    let [x0, y0, x1, y1] = b.map(|v| v as i32);
    if x1 >= x0 && y1 >= y0 { spans(pen, x0, y0, x1 - x0, y1 - y0, x1 - x0 + y1 - y0, None); }
}
pub fn pieslice(pen: &mut dyn Pen, b: [f64; 4], al: f64, ar: f64) {
    let [x0, y0, x1, y1] = b.map(|v| v as i32);
    let (al, ar) = angles(al as f32, ar as f32);
    if al + 360.0 == ar { return ellipse(pen, b); }
    let (a, h) = (x1 - x0, y1 - y0);
    if al == ar || a < 0 || h < 0 { return; }
    let rad = |v: f32| v as f64 * std::f64::consts::PI / 180.0;
    let (xl, xr) = (a as f64 * rad(al).cos(), a as f64 * rad(ar).cos());
    let (yl, yr) = (h as f64 * rad(al).sin(), h as f64 * rad(ar).sin());
    let mut c = Clip::both(ar - al < 180.0, Clip::Half(-yl, xl, 0.0), Clip::Half(yr, -xr, 0.0));
    if ar - al < 90.0 { c = Clip::both(true, c, Clip::Half((xl + xr) / 2.0, (yl + yr) / 2.0, 0.0)); }
    spans(pen, x0, y0, a, h, a + h, Some(&c));
}
fn arc_clip(a: i32, b: i32, al: f32, ar: f32) -> Option<Clip> {
    if a < b { return arc_clip(b, a, 90.0 - ar, 90.0 - al).map(Clip::flip); }
    let (al, ar) = angles(al, ar);
    if ar == al + 360.0 { return None; }
    let pi = std::f64::consts::PI;
    let (fa, fb, dl, dr) = (a as f64, b as f64, al as f64, ar as f64);
    let k = (a * a - b * b) as f64;
    let lc = Clip::Half(-fa * (dl * pi / 180.0).sin(), fb * (dl * pi / 180.0).cos(), k * (dl * pi / 90.0).sin() / 2.0);
    let rc = Clip::Half(fa * (dr * pi / 180.0).sin(), -fb * (dr * pi / 180.0).cos(), -k * (dr * pi / 90.0).sin() / 2.0);
    let and = ar - al < 180.0;
    Some(if al % 180.0 == 0.0 || ar % 180.0 == 0.0 { Clip::both(and, lc, rc) }
    else if ((al / 180.0) as i32 + (ar / 180.0) as i32) % 2 == 1 {
        let s = |v: f32| if (v / 180.0) as i32 % 2 == 0 { 1.0 } else { -1.0 };
        Clip::both(false, Clip::both(true, Clip::Half(0.0, s(al), 0.0), lc), Clip::both(true, Clip::Half(0.0, s(ar), 0.0), rc))
    } else { Clip::both(and, Clip::both(and, lc, rc), Clip::Half(0.0, if ar < 180.0 || ar > 540.0 { 1.0 } else { -1.0 }, 0.0)) })
}
pub fn arc(pen: &mut dyn Pen, b: [f64; 4], al: f64, ar: f64, w: i32) {
    let [x0, y0, x1, y1] = b.map(|v| v as i32);
    let (al, ar) = angles(al as f32, ar as f32);
    let (a, h) = (x1 - x0, y1 - y0);
    if al == ar || a < 0 || h < 0 { return; }
    let c = if al + 360.0 == ar { None } else { arc_clip(a, h, al, ar) };
    spans(pen, x0, y0, a, h, w, c.as_ref());
}
pub fn rect(pen: &mut dyn Pen, b: [f64; 4]) {
    let [x0, y0, x1, y1] = b.map(|v| v as i32);
    for y in y0..=y1 { pen.hline(x0, y, x1); }
}
pub fn round_rect(pen: &mut dyn Pen, b: [f64; 4], radius: i32) {
    let [mut x0, mut y0, mut x1, mut y1] = b;
    let mut d = (x1 - x0).min(y1 - y0).min(radius as f64 * 2.0);
    (x0, y0, x1, y1) = (x0.round_ties_even(), y0.round_ties_even(), x1.round_ties_even(), y1.round_ties_even());
    let fx = d >= x1 - x0 - 1.0;
    if fx { d = x1 - x0; }
    let fy = d >= y1 - y0 - 1.0;
    if fy { d = y1 - y0; }
    if fx && fy { return ellipse(pen, b); }
    if d == 0.0 { return rect(pen, b); }
    let r = (d / 2.0).floor();
    if fx {
        pieslice(pen, [x0, y0, x0 + d, y0 + d], 180.0, 360.0);
        pieslice(pen, [x0, y1 - d, x0 + d, y1], 0.0, 180.0);
        rect(pen, [x0, y0 + r + 1.0, x1, y1 - r - 1.0]);
        return;
    }
    if fy {
        pieslice(pen, [x0, y0, x0 + d, y0 + d], 90.0, 270.0);
        pieslice(pen, [x1 - d, y0, x1, y0 + d], 270.0, 90.0);
    } else {
        pieslice(pen, [x0, y0, x0 + d, y0 + d], 180.0, 270.0);
        pieslice(pen, [x1 - d, y0, x1, y0 + d], 270.0, 360.0);
        pieslice(pen, [x1 - d, y1 - d, x1, y1], 0.0, 90.0);
        pieslice(pen, [x0, y1 - d, x0 + d, y1], 90.0, 180.0);
    }
    if x1 - r - 1.0 >= x0 + r + 1.0 { rect(pen, [x0 + r + 1.0, y0, x1 - r - 1.0, y1]); }
    if !fy {
        rect(pen, [x0, y0 + r + 1.0, x0 + r, y1 - r - 1.0]);
        rect(pen, [x1 - r, y0 + r + 1.0, x1, y1 - r - 1.0]);
    }
}

fn up(f: f64) -> i32 { (if f >= 0.0 { (f + 0.5).floor() } else { -(f.abs() + 0.5).floor() }) as i32 }
fn down(f: f64) -> i32 { (if f >= 0.0 { (f - 0.5).ceil() } else { -(f.abs() - 0.5).ceil() }) as i32 }
struct Edge { y0: i32, y1: i32, xa: i32, xb: i32, dx: f32, sx: i32, sy: i32 }
impl Edge {
    fn new(a: (i32, i32), b: (i32, i32)) -> Edge {
        Edge { y0: a.1.min(b.1), y1: a.1.max(b.1), xa: a.0.min(b.0), xb: a.0.max(b.0),
            dx: if a.1 == b.1 { 0.0 } else { (b.0 - a.0) as f32 / (b.1 - a.1) as f32 }, sx: a.0, sy: a.1 }
    }
    fn at(&self, y: i32) -> f32 { (y - self.sy) as f32 * self.dx + self.sx as f32 }
}
fn polygon(pen: &mut dyn Pen, h: i32, es: &[Edge]) {
    let (mut ymin, mut ymax) = (h - 1, 0);
    let mut t: Vec<&Edge> = vec![];
    for e in es {
        ymin = ymin.min(e.y0); ymax = ymax.max(e.y1);
        if e.y0 == e.y1 { pen.hline(e.xa, e.y0, e.xb); } else { t.push(e); }
    }
    ymax = ymax.min(h);
    for y in ymin.max(0)..=ymax {
        let mut xx: Vec<f32> = vec![];
        for (i, c) in t.iter().enumerate() {
            if y < c.y0 || y > c.y1 { continue; }
            let mut x = c.at(y);
            if y == c.y1 && y < ymax { xx.push(x); xx.push(x); continue; }
            if (y == c.y0 || y == c.y1) && c.dx != 0.0 {
                for o in &t[..i] {
                    if (y != o.y0 && y != o.y1) || o.dx == 0.0 || x.round() != o.at(y).round() { continue; }
                    let n = y + if y == c.y1 { -1 } else { 1 };
                    let a = c.at(n);
                    if n >= o.y0 && n <= o.y1 {
                        let b = o.at(n);
                        if x > a + 1.0 && x > b + 1.0 { x = a.max(b).round() + 1.0; }
                        else if x < a - 1.0 && x < b - 1.0 { x = a.min(b).round() - 1.0; }
                        break;
                    }
                }
            }
            xx.push(x);
        }
        xx.sort_by(|a, b| a.total_cmp(b));
        for p in xx.chunks_exact(2) { pen.hline(up(p[0] as f64), y, down(p[1] as f64)); }
    }
}
fn wide_line(pen: &mut dyn Pen, h: i32, a: (f64, f64), b: (f64, f64), w: i32) {
    let (x0, y0, x1, y1) = (a.0 as i32, a.1 as i32, b.0 as i32, b.1 as i32);
    let (dx, dy) = ((x1 - x0) as f64, (y1 - y0) as f64);
    if dx == 0.0 && dy == 0.0 { return pen.hline(x0, y0, x0); }
    let (big, small) = (dx.hypot(dy), (w - 1) as f64 / 2.0);
    let (rmax, rmin) = (up(small) as f64 / big, down(small) as f64 / big);
    let (dxmin, dxmax, dymin, dymax) = (down(rmin * dy), down(rmax * dy), down(rmin * dx), down(rmax * dx));
    let v = [(x0 - dxmin, y0 + dymax), (x1 - dxmin, y1 + dymax), (x1 + dxmax, y1 - dymin), (x0 + dxmax, y0 - dymin)];
    polygon(pen, h, &[Edge::new(v[0], v[1]), Edge::new(v[1], v[2]), Edge::new(v[2], v[3]), Edge::new(v[3], v[0])]);
}
/// ImageDraw.line; `curve` = joint="curve"
pub fn line(pen: &mut dyn Pen, h: i32, p: &[(f64, f64)], width: i32, curve: bool) {
    for s in p.windows(2) { wide_line(pen, h, s[0], s[1], width); }
    if !curve || width <= 4 { return; }
    for s in p.windows(3) {
        let c = s[1];
        let ang = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0).atan2(a.1 - b.1).to_degrees().rem_euclid(360.0);
        let (a0, a1) = (ang(s[0], c), ang(c, s[2]));
        if a0 == a1 { continue; }
        let at = |angle: f64| {
            let (t, d) = ((angle - 90.0).to_radians(), width as f64 / 2.0 - 1.0);
            let f = |v: f64| if v > 0.0 { v.floor() } else { v.ceil() };
            (c.0 + f(d * t.cos()), c.1 + f(d * t.sin()))
        };
        let flipped = (a1 > a0 && a1 - 180.0 > a0) || (a1 < a0 && a1 + 180.0 > a0);
        let r = width as f64 / 2.0 - 1.0;
        let (st, en) = if flipped { (a1 + 90.0, a0 + 90.0) } else { (a0 - 90.0, a1 - 90.0) };
        pieslice(pen, [c.0 - r, c.1 - r, c.0 + r, c.1 + r], st - 90.0, en - 90.0);
        if width > 8 {
            let k = if flipped { 90.0 } else { -90.0 };
            line(pen, h, &[at(a0 + k), c, at(a1 + k)], 3, false);
        }
    }
}
