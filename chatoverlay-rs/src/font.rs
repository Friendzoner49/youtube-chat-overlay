//! Chữ vẽ bằng FreeType theo đúng cách xếp chữ "basic" của Pillow (bản Windows của app cũ dùng cách này).
//! Text through FreeType, laid out and blended the way Pillow's basic layout does it.
use crate::pil::{Img, Mask, Rgba};
use freetype_sys::*;
use std::{collections::HashMap, ptr::null_mut, rc::Rc, sync::Arc};

pub type Data = Arc<Vec<u8>>;
const NO_BITMAP: i32 = 0x8;
const RENDER: i32 = 0x4;
const COLOR: i32 = 1 << 20;
#[repr(C)] struct FtColor { b: u8, g: u8, r: u8, a: u8 }
extern "C" { fn FT_Palette_Set_Foreground_Color(face: FT_Face, c: FtColor) -> FT_Error; }

#[inline] fn pixel(v: i64) -> i32 { ((v + 32) >> 6) as i32 }

#[derive(Default)]
struct Bits { left: i32, top: i32, w: i32, h: i32, p: Vec<u8>, bgra: bool }
#[derive(Clone, Copy)]
struct Glyph { idx: u32, adv: i64 }
struct Shape { x0: i32, y0: i32, x1: i32, y1: i32, bits: Bits, line: Option<Bits> }
pub enum Anchor { Baseline, Middle, Top }

pub struct Font { lib: FT_Library, face: FT_Face, _data: Data, stroker: FT_Stroker, stroke: i32, kern: bool,
    chars: HashMap<char, Glyph>, shapes: HashMap<(u32, i32), Rc<Shape>> }

unsafe fn grab(b: &FT_Bitmap, left: i32, top: i32) -> Bits {
    let (w, h) = (b.width as i32, b.rows as i32);
    let bgra = b.pixel_mode as u32 == 7;
    let n = w as usize * if bgra { 4 } else { 1 };
    let mut p = Vec::with_capacity(n * h as usize);
    if !b.buffer.is_null() { for y in 0..h as isize {
        let row = b.buffer.offset(y * b.pitch as isize);
        match b.pixel_mode as u32 {
            1 => for x in 0..w as usize { p.push(if *row.add(x >> 3) & (0x80 >> (x & 7)) != 0 { 255 } else { 0 }); }, // mono
            _ => p.extend_from_slice(std::slice::from_raw_parts(row, n)),
        }
    } }
    p.resize(n * h as usize, 0);
    Bits { left, top, w, h, p, bgra }
}

impl Font {
    pub fn new(data: Data, size: i32) -> Option<Font> {
        unsafe {
            let mut lib = null_mut();
            if FT_Init_FreeType(&mut lib) != 0 { return None; }
            let mut face = null_mut();
            if FT_New_Memory_Face(lib, data.as_ptr(), data.len() as _, 0, &mut face) != 0 { FT_Done_FreeType(lib); return None; }
            let mut f = Font { lib, face, _data: data, stroker: null_mut(), stroke: 0, kern: (*face).face_flags & (1 << 6) != 0, chars: HashMap::new(), shapes: HashMap::new() };
            f.kern = f.kern && !face.is_null();
            let mut req = FT_Size_RequestRec { size_request_type: 0, width: size as FT_Long * 64, height: size as FT_Long * 64, horiResolution: 0, vertResolution: 0 };
            if FT_Request_Size(face, &mut req) != 0 { return None; }
            Some(f)
        }
    }
    fn glyph(&mut self, c: char, flags: i32) -> Glyph {
        if let Some(g) = self.chars.get(&c) { return *g; }
        let g = unsafe {
            let idx = FT_Get_Char_Index(self.face, c as FT_ULong);
            let bad = FT_Load_Glyph(self.face, idx, flags) != 0;
            Glyph { idx, adv: if bad { 0 } else { (*(*self.face).glyph).metrics.horiAdvance as i64 } }
        };
        self.chars.insert(c, g);
        g
    }
    fn layout(&mut self, s: &str, flags: i32) -> Vec<Glyph> {
        let mut out: Vec<Glyph> = s.chars().map(|c| self.glyph(c, flags)).collect();
        if self.kern { for i in 1..out.len() {
            let (a, b) = (out[i - 1].idx, out[i].idx);
            if a == 0 || b == 0 { continue; }
            let mut d = FT_Vector { x: 0, y: 0 };
            // Pillow cộng PIXEL(delta) vào số đo 26.6, giữ nguyên cho giống / kept as Pillow does it
            if unsafe { FT_Get_Kerning(self.face, a, b, 0, &mut d) } == 0 { out[i - 1].adv += pixel(d.x as i64) as i64; }
        } }
        out
    }
    pub fn length(&mut self, s: &str) -> f64 { self.layout(s, 0).iter().map(|g| g.adv).sum::<i64>() as f64 / 64.0 }

    fn shape(&mut self, idx: u32, stroke: i32, flags: i32) -> Rc<Shape> {
        if let Some(s) = self.shapes.get(&(idx, stroke)) { return s.clone(); }
        if stroke > 0 && stroke != self.stroke { self.set_stroke(stroke); }
        let mut s = Shape { x0: 0, y0: 0, x1: 0, y1: 0, bits: Bits::default(), line: None };
        unsafe {
            let fl = flags | if stroke > 0 { NO_BITMAP } else { 0 };
            if FT_Load_Glyph(self.face, idx, fl) == 0 {
                let slot = (*self.face).glyph;
                let mut g: FT_Glyph = null_mut();
                if FT_Get_Glyph(slot, &mut g) == 0 {
                    let mut b: FT_BBox = std::mem::zeroed();
                    FT_Glyph_Get_CBox(g, 3, &mut b);
                    (s.x0, s.y0, s.x1, s.y1) = (b.xMin as i32, b.yMin as i32, b.xMax as i32, b.yMax as i32);
                    if stroke > 0 && FT_Glyph_StrokeBorder(&mut g, self.stroker, 0, 1) == 0 {
                        let mut o = FT_Vector { x: 0, y: 0 };
                        if FT_Glyph_To_Bitmap(&mut g, 0, &mut o, 1) == 0 {
                            let bg = g as FT_BitmapGlyph;
                            s.line = Some(grab(&(*bg).bitmap, (*bg).left as i32, (*bg).top as i32));
                        }
                    }
                    FT_Done_Glyph(g);
                }
                if FT_Load_Glyph(self.face, idx, fl | RENDER) == 0 {
                    let slot = (*self.face).glyph;
                    s.bits = grab(&(*slot).bitmap, (*slot).bitmap_left as i32, (*slot).bitmap_top as i32);
                }
            }
        }
        let s = Rc::new(s);
        self.shapes.insert((idx, stroke), s.clone());
        s
    }
    fn set_stroke(&mut self, w: i32) {
        self.stroke = w;
        unsafe {
            if self.stroker.is_null() { FT_Stroker_New(self.lib, &mut self.stroker); }
            FT_Stroker_Set(self.stroker, w as FT_Fixed * 64, 1, 0, 0);
        }
    }
    /// (glyphs, shapes, khung chữ x0 y0 x1 y1 so với đường chân chữ) / text box in pixels, y up
    fn bounds(&mut self, s: &str, stroke: i32, flags: i32) -> (Vec<Glyph>, Vec<Rc<Shape>>, [i32; 4]) {
        let gl = self.layout(s, flags);
        let sh: Vec<_> = gl.iter().map(|g| self.shape(g.idx, stroke, flags)).collect();
        let (mut pos, mut b) = (0i64, [0i32; 4]);
        for (g, s) in gl.iter().zip(&sh) {
            let px = pixel(pos);
            pos += g.adv;
            b[2] = b[2].max(pixel(pos)).max(s.x1 + px);
            b[0] = b[0].min(s.x0 + px);
            b[3] = b[3].max(s.y1);
            b[1] = b[1].min(s.y0);
        }
        (gl, sh, b)
    }
    /// getbbox(anchor="ls"): (trên, dưới) so với đường chân chữ, trục y hướng xuống / top and bottom, y down
    pub fn vbox(&mut self, s: &str) -> (i32, i32) { let b = self.bounds(s, 0, 0).2; (-b[3], -b[1]) }

    fn metrics(&self) -> (i64, i64) { unsafe { let m = &(*(*self.face).size).metrics; (m.ascender as i64, m.descender as i64) } }

    fn mask(&mut self, s: &str, st: i32, fx: f32, a: &Anchor) -> (Mask, i32, i32) {
        let (gl, sh, b) = self.bounds(s, st, 0);
        let pos: i64 = gl.iter().map(|g| g.adv).sum();
        let (asc, desc) = self.metrics();
        let (ax, ay) = match a { Anchor::Baseline => (0, 0), Anchor::Middle => (pixel(pos / 2), pixel((asc + desc) / 2)), Anchor::Top => (0, pixel(asc)) };
        let mut m = Mask::new(b[2] - b[0] + ((st * 2) as f32 + fx).ceil() as i32, b[3] - b[1] + st * 2);
        let off = (b[0] - ax - st, ay - b[3] - st);
        if m.w <= 0 || m.h <= 0 { return (m, off.0, off.1); }
        let (mut xmin, mut ymax, mut x) = (0, 0, 0i64);
        for (g, s) in gl.iter().zip(&sh) { ymax = ymax.max(s.bits.top); xmin = xmin.min(s.bits.left + pixel(x)); x += g.adv; }
        let mut x = (((-xmin + st) as f32 + fx) * 64.0).round() as i64;
        let y0 = ymax + st;
        for (g, s) in gl.iter().zip(&sh) {
            let bt = if st > 0 { s.line.as_ref().unwrap_or(&s.bits) } else { &s.bits };
            if !bt.bgra {
                let (xx, yy) = (pixel(x) + bt.left, y0 - bt.top);
                let (k0, k1) = ((-xx).max(0), bt.w.min(m.w - xx));
                for r in 0..bt.h {
                    let ty = yy + r;
                    if ty < 0 || ty >= m.h { continue; }
                    for k in k0..k1 {
                        let v = bt.p[(r * bt.w + k) as usize];
                        if v == 0 { continue; }
                        let t = &mut m.p[(ty * m.w + xx + k) as usize];
                        *t = if *t > 0 { (v as u32 + crate::pil::muldiv(*t, 255 - v) as u32).min(255) as u8 } else { v };
                    }
                }
            }
            x += g.adv;
        }
        (m, off.0, off.1)
    }
    /// ImageDraw.text; viền đen dày `stroke` điểm nếu có / with an optional black outline
    pub fn draw(&mut self, im: &mut Img, x: f64, y: f64, s: &str, c: Rgba, stroke: i32, a: Anchor) {
        let (ix, y, fx) = (x as i32, y as i32, x.fract() as f32);
        if stroke > 0 { let (m, ox, oy) = self.mask(s, stroke, fx, &a); im.ink(&m, ix + ox, y + oy, [0, 0, 0, 255]); }
        let (m, ox, oy) = self.mask(s, 0, fx, &a);
        im.ink(&m, ix + ox, y + oy, c);
    }
    /// Chữ màu (emoji) trên nền trong suốt, đã cắt viền / colour emoji text on a transparent image, cropped
    pub fn emoji(&mut self, s: &str, size: i32) -> Option<Img> {
        unsafe { FT_Palette_Set_Foreground_Color(self.face, FtColor { b: 255, g: 255, r: 255, a: 255 }); }
        let (gl, sh, b) = self.bounds(s, 0, COLOR);
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if w <= 0 || h <= 0 { return None; }
        let mut t = Img::new(w, h);
        let (mut xmin, mut ymax, mut x) = (0, 0, 0i64);
        for (g, s) in gl.iter().zip(&sh) { ymax = ymax.max(s.bits.top); xmin = xmin.min(s.bits.left + pixel(x)); x += g.adv; }
        let mut x = -xmin as i64 * 64;
        let bl = |m: u32, a: u8, b: u32| { let v = a as u32 * (255 - m) + b * m + 128; (((v >> 8) + v) >> 8) as u8 };
        for (g, s) in gl.iter().zip(&sh) {
            let bt = &s.bits;
            let (xx, yy) = (pixel(x) + bt.left, ymax - bt.top);
            for r in 0..bt.h { for k in 0..bt.w {
                let (tx, ty) = (xx + k, yy + r);
                if tx < 0 || ty < 0 || tx >= w || ty >= h { continue; }
                let i = (r * bt.w + k) as usize;
                let (a, c) = if bt.bgra { let q = &bt.p[i * 4..i * 4 + 4]; let a = q[3] as u32; if a == 0 { continue; }
                    (a, [2, 1, 0].map(|j| (255 * q[j] as u32 / a).min(255))) } else { (bt.p[i] as u32, [255; 3]) };
                if a == 0 { continue; }
                let o = ((ty * w + tx) * 4) as usize;
                let o = &mut t.p[o..o + 4];
                if o[3] > 0 { for j in 0..3 { o[j] = bl(a, o[j], c[j]); } o[3] = (a + crate::pil::muldiv(o[3], 255 - a as u8) as u32).min(255) as u8; }
                else { for j in 0..3 { o[j] = c[j] as u8; } o[3] = a as u8; }
            } }
            x += g.adv;
        }
        // dán lên ảnh (2n+1)·s × 2s tại (s/4, s/4) như bản Python, phần thừa bị cắt / same canvas as the Python app
        let n = s.chars().count() as i32;
        let mut im = Img::new(size * 2 * n + size, size * 2);
        let (ox, oy) = (size / 4 + b[0], size / 4 + pixel(self.metrics().0) - b[3]);
        for ty in 0..h { for tx in 0..w {
            let (px, py) = (ox + tx, oy + ty);
            if px < 0 || py < 0 || px >= im.w || py >= im.h { continue; }
            let q = &t.p[((ty * w + tx) * 4) as usize..][..4];
            let o = ((py * im.w + px) * 4) as usize;
            for j in 0..3 { im.p[o + j] = bl(q[3] as u32, 0, q[j] as u32); }
            im.p[o + 3] = bl(q[3] as u32, 0, 255);
        } }
        im.trimmed()
    }
}
impl Drop for Font {
    fn drop(&mut self) { unsafe { if !self.stroker.is_null() { FT_Stroker_Done(self.stroker); } FT_Done_Face(self.face); FT_Done_FreeType(self.lib); } }
}
