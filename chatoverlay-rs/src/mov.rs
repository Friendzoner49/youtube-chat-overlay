//! File MOV chứa mỗi khung hình KHÁC NHAU đúng một lần. Viết lại bảng mẫu để có đủ từng khung theo thứ tự,
//! khung trùng trỏ về cùng dữ liệu. Kết quả là MOV tốc độ khung cố định bình thường.
//! Rewrites a MOV's sample table so repeated frames share the same encoded data.
use std::{fs::File, io::{Read, Seek, SeekFrom, Write}, path::Path};

enum Box_ { Leaf([u8; 4], Vec<u8>), Node([u8; 4], Vec<Box_>) }
use Box_::*;
const NODES: [&[u8; 4]; 6] = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"dinf"];
fn u32_(b: &[u8], i: usize) -> u32 { b.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).unwrap_or(0) }
fn u64_(b: &[u8], i: usize) -> u64 { (u32_(b, i) as u64) << 32 | u32_(b, i + 4) as u64 }

fn parse(d: &[u8]) -> Vec<Box_> {
    let (mut o, mut i) = (vec![], 0);
    while i + 8 <= d.len() {
        let t: [u8; 4] = d[i + 4..i + 8].try_into().unwrap();
        let (size, h) = match u32_(d, i) { 0 => (d.len() - i, 8), 1 => (u64_(d, i + 8) as usize, 16), n => (n as usize, 8) };
        let b = &d[(i + h).min(d.len())..(i + size.max(h)).min(d.len())];
        o.push(if NODES.contains(&&t) { Node(t, parse(b)) } else { Leaf(t, b.to_vec()) });
        i += size.max(8);
    }
    o
}
fn write(b: &[Box_], o: &mut Vec<u8>) {
    for b in b {
        let at = o.len();
        o.extend([0; 4]);
        match b { Leaf(t, d) => { o.extend(t); o.extend(d); } Node(t, c) => { o.extend(t); write(c, o); } }
        let n = (o.len() - at) as u32;
        o[at..at + 4].copy_from_slice(&n.to_be_bytes());
    }
}
fn node<'a>(b: &'a mut Vec<Box_>, k: &[u8; 4]) -> Option<&'a mut Vec<Box_>> { b.iter_mut().find_map(|b| match b { Node(t, c) if t == k => Some(c), _ => None }) }
fn leaf<'a>(b: &'a mut Vec<Box_>, k: &[u8; 4]) -> Option<&'a mut Vec<u8>> { b.iter_mut().find_map(|b| match b { Leaf(t, d) if t == k => Some(d), _ => None }) }
fn set_dur(b: &mut [u8], v0: usize, v1: usize, v: u64) {
    if b[0] == 1 { b[v1..v1 + 8].copy_from_slice(&v.to_be_bytes()); } else { b[v0..v0 + 4].copy_from_slice(&(v.min(u32::MAX as u64) as u32).to_be_bytes()); }
}

/// order[i] = khung hình đã nén dùng cho khung thứ i / which encoded frame to show at output frame i
pub fn share(path: &Path, order: &[u32]) -> Result<(), String> { go(path, order).map_err(|e| t!("Không ghép được MOV: {}", "Could not build the MOV: {}"; e)) }
fn go(path: &Path, order: &[u32]) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let mut f = File::options().read(true).write(true).open(path).map_err(e)?;
    let end = f.metadata().map_err(e)?.len();
    let (mut pos, mut moov) = (0, None);
    while pos + 8 <= end {
        let mut h = [0; 16];
        f.seek(SeekFrom::Start(pos)).map_err(e)?;
        let n = f.read(&mut h).map_err(e)?;
        if n < 8 { break; }
        let size = match u32_(&h, 0) { 0 => end - pos, 1 => u64_(&h, 8), n => n as u64 };
        if &h[4..8] == b"moov" { moov = Some((pos, size)); }
        pos += size.max(8);
    }
    let (at, size) = moov.ok_or("moov")?;
    let mut raw = vec![0; size as usize];
    f.seek(SeekFrom::Start(at)).map_err(e)?;
    f.read_exact(&mut raw).map_err(e)?;
    let mut m = parse(&raw[8..]);
    let movie_ts = leaf(&mut m, b"mvhd").map(|b| u32_(b, if b[0] == 1 { 20 } else { 12 })).ok_or("mvhd")? as u64;
    let trak = node(&mut m, b"trak").ok_or("trak")?;
    let mdia = node(trak, b"mdia").ok_or("mdia")?;
    let media_ts = leaf(mdia, b"mdhd").map(|b| u32_(b, if b[0] == 1 { 20 } else { 12 })).ok_or("mdhd")? as u64;
    let minf = node(mdia, b"minf").ok_or("minf")?;
    let stbl = node(minf, b"stbl").ok_or("stbl")?;
    let sz = leaf(stbl, b"stsz").ok_or("stsz")?;
    let (fixed, count) = (u32_(sz, 4), u32_(sz, 8) as usize);
    let sizes: Vec<u32> = (0..count).map(|i| if fixed > 0 { fixed } else { u32_(sz, 12 + 4 * i) }).collect();
    let chunks: Vec<u64> = match leaf(stbl, b"co64") { Some(c) => (0..u32_(c, 4) as usize).map(|i| u64_(c, 8 + 8 * i)).collect(),
        None => { let c = leaf(stbl, b"stco").ok_or("stco")?; (0..u32_(c, 4) as usize).map(|i| u32_(c, 8 + 4 * i) as u64).collect() } };
    let sc = leaf(stbl, b"stsc").ok_or("stsc")?;
    let ents: Vec<(u32, u32)> = (0..u32_(sc, 4) as usize).map(|i| (u32_(sc, 8 + 12 * i), u32_(sc, 12 + 12 * i))).collect();
    let mut offs = Vec::with_capacity(count);
    let mut k = 0;
    for (c, &start) in chunks.iter().enumerate() {
        while k + 1 < ents.len() && ents[k + 1].0 as usize <= c + 1 { k += 1; }
        let mut o = start;
        for _ in 0..ents.get(k).map(|e| e.1).unwrap_or(0) { offs.push(o); o += *sizes.get(offs.len() - 1).ok_or("stsz")? as u64; }
    }
    if offs.len() != count || order.iter().any(|&u| u as usize >= count) { return Err("sample table".into()); }
    let delta = leaf(stbl, b"stts").map(|b| u32_(b, 12)).ok_or("stts")?;
    let stsd = std::mem::take(leaf(stbl, b"stsd").ok_or("stsd")?);
    let n = order.len() as u32;
    let be = |v: &[u32]| v.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
    let mut nsz = be(&[0, 0, n]);
    nsz.extend(order.iter().flat_map(|&u| sizes[u as usize].to_be_bytes()));
    let mut nco = be(&[0, n]);
    nco.extend(order.iter().flat_map(|&u| offs[u as usize].to_be_bytes()));
    *stbl = vec![Leaf(*b"stsd", stsd), Leaf(*b"stts", be(&[0, 1, n, delta])), Leaf(*b"stsc", be(&[0, 1, 1, 1, 1])), Leaf(*b"stsz", nsz), Leaf(*b"co64", nco)];
    let media = n as u64 * delta as u64;
    let movie = media * movie_ts / media_ts.max(1);
    set_dur(leaf(mdia, b"mdhd").unwrap(), 16, 24, media);
    trak.retain(|b| !matches!(b, Leaf(t, _) if t == b"edts"));
    set_dur(leaf(trak, b"tkhd").ok_or("tkhd")?, 20, 28, movie);
    set_dur(leaf(&mut m, b"mvhd").unwrap(), 16, 24, movie);
    let mut out = vec![];
    write(&[Node(*b"moov", m)], &mut out);
    if at + size >= end { f.set_len(at).map_err(e)?; f.seek(SeekFrom::Start(at)).map_err(e)?; }
    else { f.seek(SeekFrom::Start(at + 4)).map_err(e)?; f.write_all(b"free").map_err(e)?; f.seek(SeekFrom::End(0)).map_err(e)?; }
    f.write_all(&out).map_err(e)
}
