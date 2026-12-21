// PewPew Tracker 0.2.23 – giao diện. App chỉ hiện link và trạng thái, không tải video, không xoá tệp.
"use strict";
const TOKEN = new URLSearchParams(location.search).get("t") || "";
// Màu sáng hoặc tối: theo Windows (mặc định), hoặc chọn cố định trong Cài đặt
const THEME_MQ = window.matchMedia ? window.matchMedia("(prefers-color-scheme: light)") : null;
function applyTheme() {
  const t = localStorage.getItem("ppt-theme") || "auto";
  const light = t === "light" || (t === "auto" && THEME_MQ && THEME_MQ.matches);
  document.documentElement.dataset.theme = light ? "light" : "dark";
}
applyTheme();
if (THEME_MQ && THEME_MQ.addEventListener) THEME_MQ.addEventListener("change", applyTheme);
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

async function api(path, body) {
  const r = await fetch(path + (path.includes("?") ? "&" : "?") + "t=" + TOKEN, body === undefined ? {} : {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error || "Lỗi " + r.status);
  return j;
}

function toast(msg, ms = 2400) {
  const t = $("#toast");
  t.textContent = msg;
  t.classList.remove("hidden");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => t.classList.add("hidden"), ms);
}

// ---------- ngày tháng, định dạng ----------
const PPG_URL = "https://www.youtube.com/@PewPewGame/streams";
const PLACEHOLDER_T = /^\s*(NA|\[(private|deleted|unlisted)[^\]]*\])\s*$/i; // tiêu đề giả của video không xem được
const NOT_MINE = /Thầy Hữu Giang|Thăng Long/i; // video trên kênh của bạn nhưng không phải PewPew
const MIN_SEC = 1200; // buổi live ngắn hơn 20 phút thì không tính
const DEFAULTS = {
  budgetGB: 150, gbPerHour: 2, anchorId: "",
  sources: ["https://www.youtube.com/@PewPew/streams", PPG_URL], srcFolder: "", outFolder: "", ytdlp: "",
  channelUrl: "https://www.youtube.com/@Fanpewpew/videos",
  vpnRefId: "9WFoQ7NJO28", // video bị chặn theo vùng, dùng để kiểm tra VPN
};
// Non-Talkshow (đăng thứ 3, thứ 5): PewPew Show cũ, buổi IRL, livestream bán hàng. Bên trong vẫn nhận ra từng kiểu để xếp thứ tự.
const SHOW_RE = /pew\s*pew\s*show/i;
const IRL_RE = /\birl\b|đi cùng pew|travel with pew|hanging out with pew|wandering|camping|fly ?cam|multi-?cam|cafe shopping|shopping for/i;
const SALE_RE = /tạp h[oó]a pew|megalive|chốt (đơn|deal)|brand day/i;
const NOT_SP = /gear update|building pcs/i;
const SP_NAME = { non: "Non-Talkshow" };
const NON = "Non-Talkshow";
const SLOT_DAYS = [2, 4]; // thứ 3 và thứ 5
function spType(title) {
  if (!title || NOT_SP.test(title)) return null;
  if (SALE_RE.test(title)) return "sale";
  if (IRL_RE.test(title)) return "irl";
  return null;
}
// loại video trên kênh của bạn, đọc từ tiêu đề "[Pewpew] Reup IRL 12/5/2026 - ..."
function clipType(t) {
  t = t || "";
  if (SHOW_RE.test(t)) return "show";
  const m = /Reup\s+(.*?)\s*\d{1,2}[\/-]\d{1,2}(?:\/\d{4})?(?!\d)/i.exec(t);
  const k = m ? m[1] : "";
  if (/IRL/i.test(k)) return "irl";
  if (/^Livestream$/i.test(k) && /tạp h[oó]a|bán hàng|(?<!no )brand|coolmate|test sản phẩm|chốt (đơn|deal)/i.test(t)) return "sale";
  return null;
}
const WD = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"];
const TITLE_DATE = /(?<!\d)(\d{1,2})\/(\d{1,2})\/(\d{4})(?!\d)/;
function iso(y, m, d) {
  if (y < 2010 || y > 2035 || m < 1 || m > 12 || d < 1 || d > 31) return null;
  const dt = new Date(Date.UTC(y, m - 1, d));
  if (dt.getUTCMonth() !== m - 1) return null;
  return dt.toISOString().slice(0, 10);
}
function titleDate(t) { const m = TITLE_DATE.exec(t || ""); return m ? iso(+m[3], +m[2], +m[1]) : null; }
const vnDate = (ts) => new Date((ts + 7 * 3600) * 1000).toISOString().slice(0, 10); // giờ Việt Nam
const fmtDate = (d) => { const [y, m, dd] = d.split("-"); return `${+dd}/${+m}/${y}`; };
const weekday = (d) => WD[new Date(d + "T00:00:00Z").getUTCDay()];
function durSec(v) {
  if (typeof v === "number") return v;
  if (!v) return 0;
  return String(v).split(":").reduce((a, x) => a * 60 + (+x || 0), 0);
}
function fmtDur(s) {
  s = Math.round(s || 0);
  if (!s) return "";
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  return h ? `${h}h${String(m).padStart(2, "0")}` : `${m} phút`;
}
function fmtGB(bytes) {
  if (bytes == null) return "?";
  const gb = bytes / 1e9;
  return gb >= 100 ? gb.toFixed(0) + " GB" : gb >= 1 ? gb.toFixed(1) + " GB" : Math.max(0, bytes / 1e6).toFixed(0) + " MB";
}
const watch = (id) => "https://www.youtube.com/watch?v=" + id;
function parseId(s) {
  s = (s || "").trim();
  if (/^[A-Za-z0-9_-]{11}$/.test(s)) return s;
  const m = /(?:[?&]v=|youtu\.be\/|\/live\/|\/shorts\/)([A-Za-z0-9_-]{11})/.exec(s);
  return m ? m[1] : null;
}
function ago(sec) {
  if (!sec) return "chưa có";
  const d = new Date(sec * 1000);
  return `${d.getDate()}/${d.getMonth() + 1} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

// ---------- trạng thái ----------
let SEED = null, ST = null, JOB = { state: "idle" };
const SCAN = { src: null, out: null };
let M = null;
const UI = { q: "", qRaw: "", limit: 60, afterLimit: 60, afterAll: false, spLimit: 10, spDoneOpen: false, needLimit: 20 };

function settings() {
  const s = Object.assign({}, DEFAULTS, ST.settings || {});
  if (!s.srcFolder && s.folder) s.srcFolder = s.folder; // bản 0.1 chỉ có một thư mục
  if (!s.anchorId) s.anchorId = SEED.anchor.id;
  // bản 0.2.2: thêm kênh PewPewGame vào nguồn một lần (nếu bạn xoá đi thì thôi)
  if (!s.ppgAdded && !s.sources.some((u) => /pewpewgame/i.test(u))) s.sources = [...s.sources, PPG_URL];
  return s;
}

// Ngày (giờ VN) của một stream, chỉ khi đã lấy được giờ phát thật.
function exactDate(s) {
  if (s.rts) return vnDate(s.rts);
  if (s.ts) return vnDate(s.ts);
  if (s.ud && /^\d{8}$/.test(s.ud)) return iso(+s.ud.slice(0, 4), +s.ud.slice(4, 6), +s.ud.slice(6, 8));
  return null;
}
// Ngày dùng để xếp hàng đợi: giờ thật nếu có, không thì ngày từ file dữ liệu đã nhập.
const dateOf = (s) => exactDate(s) || s.idate || null;
const isApprox = (s) => !exactDate(s) && !!s.idate && s.ik !== "title" && s.ik !== "match";

// Link mở bằng nút Mở là link đầu tiên. File dữ liệu cũ (v1 đến v5) xếp bản dài nhất lên đầu, nên Tập 1 mở nhầm
// "Talkshow 42" của kênh PEWPEW (đăng 17/8/2017, không phải bản PewPew Show). Đưa các link đó xuống cuối.
const NOT_SHOW_COPY = new Set(["JOEwh0ci_io"]);
function orderLinks(ls) {
  const bad = (l) => NOT_SHOW_COPY.has(l.id) || /^PEWPEW\s+"?Talkshow\s*\d/i.test(l.ch || "");
  const tag = (l) => (NOT_SHOW_COPY.has(l.id) ? { ...l, note: "Talkshow 42 của kênh PEWPEW, đăng 17/8/2017: không phải bản PewPew Show" + (l.note ? "; " + l.note : "") } : l);
  return [...ls.filter((l) => !bad(l)), ...ls.filter(bad).map(tag)];
}
// Các tập từ kênh khác: lấy từ file dữ liệu đã nhập, nếu chưa nhập thì dùng dữ liệu có sẵn.
function episodes() {
  if (!Array.isArray(ST.extra) || !ST.extra.length) return SEED.md.map((e) => ({ ...e, show: "The PewPew Show", links: orderLinks((e.links || []).map((l) => ({ ...l, ch: l.label || "" }))) }));
  return ST.extra.map((e) => ({
    show: e.show || "", label: e.label || e.show || "", guest: e.guest || "", date: e.date || null, approx: !!e.approx, dateNote: e.dateNote || "",
    links: orderLinks((e.links || []).map((l) => ({ id: l.id, label: [l.min ? `${Math.round(l.min)}′` : "", l.channel || ""].filter(Boolean).join(" · "), min: l.min || 0, note: l.note || "", ch: l.channel || "" }))),
  }));
}

function build() {
  const cfg = settings();
  const streams = ST.streams || {};
  const marks = ST.marks || {};

  // video bạn đã làm
  const clips = (ST.myClips && ST.myClips.length ? ST.myClips : SEED.playlist).map((c, i) => ({ ...c, idx: i + 1, date: titleDate(c.title) }));
  // video trên kênh của bạn mà không có trong danh sách phát cũng tính là đã làm
  const inPl = new Set(clips.map((c) => c.id));
  // video trong danh sách phát cũng có trên kênh: lấy ngày hẹn giờ, ngày đăng và tiêu đề thật từ kênh
  // (yt-dlp đọc danh sách phát ghi video hẹn giờ là "[Private video]", không có ngày)
  const vById = new Map((ST.myVideos || []).map((v) => [v.id, v]));
  for (const c of clips) {
    const v = vById.get(c.id);
    if (!v) continue;
    for (const k of ["pub", "pubTs", "yt"]) if (v[k] != null) c[k] = v[k];
    if (v.ts) c.ts = v.ts;
    // tiêu đề đọc thẳng từ YouTube (đã nối) là đúng nhất; danh sách phát công khai ghi video hẹn giờ là "NA" hoặc "[Private video]"
    if (v.title && (v.yt || !c.title || PLACEHOLDER_T.test(c.title))) { c.title = v.title; c.date = titleDate(v.title) || c.date; }
  }
  for (const v of ST.myVideos || []) {
    if (inPl.has(v.id) || NOT_MINE.test(v.title || "")) continue;
    inPl.add(v.id);
    clips.push({ ...v, idx: 0, onChannel: true, date: titleDate(v.title) || v.date || null });
  }
  const clipByDate = new Map();
  for (const c of clips) if (c.date) { if (!clipByDate.has(c.date)) clipByDate.set(c.date, []); clipByDate.get(c.date).push(c); }

  // video mốc
  const aId = cfg.anchorId;
  const aS = streams[aId];
  let anchorDate = aS ? dateOf(aS) : null;
  const anchorExact = !!(aS && exactDate(aS));
  if (!anchorDate && aId === SEED.anchor.id) anchorDate = SEED.anchor.date;
  const anchorTitle = (aS && aS.t) || (aId === SEED.anchor.id ? SEED.anchor.title : aId);

  // stream có ngày → nhóm theo ngày
  const byDate = new Map();
  const grp = (d) => { if (!byDate.has(d)) byDate.set(d, { date: d, streams: [], md: [], clips: [], srcFiles: [], outFiles: [] }); return byDate.get(d); };
  const idToDate = new Map();
  const bySrc = new Map();
  let total = 0;
  for (const [id, s] of Object.entries(streams)) {
    const d = dateOf(s);
    if (d) idToDate.set(id, d);
    if (s.src) { if (!bySrc.has(s.src)) bySrc.set(s.src, []); bySrc.get(s.src).push({ id, s, d }); total++; }
    if (d && anchorDate && d <= anchorDate && (s.src || id === aId) && (id === aId || !(s.d && durSec(s.d) < MIN_SEC))) grp(d).streams.push({ id, title: s.t || id, dur: s.d || 0, pos: s.pos ?? 1e9, approx: isApprox(s), note: exactDate(s) || s.ik === "title" ? "" : s.inote || "" });
  }

  // stream chưa có ngày, nằm sau video mốc trong danh sách của kênh → cần lấy ngày
  const undated = [];
  const afterUndated = [];
  let horizon = null; // ngày cũ nhất mà phía trên nó đã có đủ ngày
  for (const list of bySrc.values()) {
    list.sort((a, b) => (a.s.pos ?? 1e9) - (b.s.pos ?? 1e9));
    let start = list.findIndex((x) => x.id === aId);
    if (start < 0 && anchorDate) start = list.findIndex((x) => x.d && x.d <= anchorDate);
    // phía trên mốc (mới hơn mốc) mà chưa có ngày → hiện ở phần Sau mốc đến nay
    for (let i = 0; i < (start < 0 ? list.length : start); i++) { const x = list[i]; if (!x.d && !x.s.err && !(x.s.ok && !x.d) && !(x.s.d && durSec(x.s.d) < MIN_SEC)) afterUndated.push(x.id); }
    if (start < 0) continue;
    let minD = null, gap = false;
    for (let i = start; i < list.length; i++) {
      const x = list[i];
      if (x.s.err || (x.s.ok && !x.d)) continue; // video ẩn/xoá: bỏ qua
      if (x.d) { if (!gap && (!minD || x.d < minD)) minD = x.d; }
      else if (!(x.s.d && durSec(x.s.d) < MIN_SEC)) { gap = true; undated.push(x.id); }
    }
    if (gap && minD && (!horizon || minD > horizon)) horizon = minD;
    if (gap && !minD && anchorDate) horizon = anchorDate;
  }

  // tập từ kênh khác (file md, Minus Archive…) có ngày
  // PewPew Show cũ không vào hàng đợi talkshow mà vào mục riêng
  for (const e of episodes()) if (!SHOW_RE.test(e.show) && e.date && anchorDate && e.date <= anchorDate) { grp(e.date).md.push(e); e.links.forEach((l) => idToDate.set(l.id, e.date)); }
  for (const [d, cs] of clipByDate) {
    cs.forEach((c) => idToDate.set(c.id, d));
    if (anchorDate && d <= anchorDate && byDate.has(d)) byDate.get(d).clips = cs;
  }

  // Sau mốc đến nay: các buổi live dài từ 20 phút, gom theo ngày, so với video bạn đã làm
  const after = new Map();
  if (anchorDate) for (const [id, s] of Object.entries(streams)) {
    const d = dateOf(s);
    if (!d || d <= anchorDate || !s.src || (s.d && durSec(s.d) < MIN_SEC)) continue;
    if (!after.has(d)) after.set(d, { date: d, streams: [], md: [], clips: clipByDate.get(d) || [], srcFiles: [], outFiles: [], after: true });
    const ts = s.rts || s.ts;
    const night = ts ? new Date((ts + 7 * 3600) * 1000).getUTCHours() < 6 : false;
    // ngày đọc trên YouTube là giờ quốc tế: giờ Việt Nam có thể là hôm sau
    const utcDay = s.ik === "exact" && !exactDate(s);
    after.get(d).streams.push({ id, title: s.t || id, dur: s.d || 0, pos: s.pos ?? 1e9, approx: isApprox(s), night, utcDay,
      ch: /pewpewgame/i.test(s.src) ? "PewPewGame" : "PewPew", note: exactDate(s) || s.ik === "title" ? "" : (s.inote || "").replace(/^PewPew(Game)?,\s*/, "") });
  }
  for (const g of after.values()) {
    // live bắt đầu sau 0h (giờ VN) thường được tính cho ngày hôm trước
    if (!g.clips.length && g.streams.every((x) => x.night)) {
      const prev = new Date(Date.parse(g.date + "T00:00:00Z") - 86400000).toISOString().slice(0, 10);
      if (clipByDate.has(prev)) { g.clips = clipByDate.get(prev); g.nightOf = prev; }
    }
    if (!g.clips.length && g.streams.length && g.streams.every((x) => x.utcDay)) {
      const next = new Date(Date.parse(g.date + "T00:00:00Z") + 86400000).toISOString().slice(0, 10);
      if (clipByDate.has(next)) { g.clips = clipByDate.get(next); g.nightOf = next; g.nextDay = true; }
    }
  }

  // 0.2.23: ngày ước tính (sai ±3 ngày) hoặc lệch giờ: clip đã đăng ghi ngày lệch 1 đến 2 ngày vẫn khớp với buổi live.
  // Ưu tiên clip trùng thời lượng với buổi live, rồi clip gần ngày nhất. Mỗi clip chỉ khớp một ngày, ngày đã có clip
  // đúng ngày hoặc bạn đã tự đánh dấu thì giữ nguyên. Ngày giờ thật (không ước tính) chỉ khớp lệch khi trùng thời lượng.
  {
    const used = new Set();
    for (const g of [...byDate.values(), ...after.values()]) for (const c of g.clips) used.add(c.id);
    const dayN = (d) => Date.parse(d + "T00:00:00Z") / 86400000;
    const pairs = [];
    for (const g of [...byDate.values(), ...after.values()]) {
      if (g.clips.length || !g.streams.length || (marks[g.date] && marks[g.date].s)) continue;
      const approx = g.streams.some((x) => x.approx);
      const sp = g.streams.every((x) => spType(x.title));
      const durs = g.streams.map((x) => durSec(x.dur)).filter(Boolean);
      const total = durs.reduce((a, x) => a + x, 0);
      for (const c of clips) {
        if (!c.date || used.has(c.id)) continue;
        const ct = clipType(c.title);
        if (ct === "show" || (sp ? !ct : !!ct)) continue;
        const dd = Math.abs(dayN(c.date) - dayN(g.date));
        if (dd < 1 || dd > 2) continue;
        const cd = durSec(c.dur);
        const durOk = cd > 0 && (durs.some((x) => Math.abs(x - cd) <= 90) || Math.abs(total - cd) <= 90);
        if (!approx && !durOk) continue;
        pairs.push({ g, c, dd, score: (durOk ? 0 : 10) + dd });
      }
    }
    pairs.sort((a, b) => a.score - b.score);
    const taken = new Set();
    for (const p of pairs) {
      if (taken.has(p.g) || used.has(p.c.id)) continue;
      taken.add(p.g); used.add(p.c.id);
      Object.assign(p.g, { clips: [p.c], nightOf: p.c.date, fuzzy: p.dd });
    }
  }

  // Tách buổi IRL và bán hàng sang mục riêng (cả trước và sau mốc)
  const spGroups = [];
  for (const map of [byDate, after]) for (const [d, g] of [...map]) {
    const sp = g.streams.filter((x) => spType(x.title));
    if (!sp.length) continue;
    const type = sp.some((x) => spType(x.title) === "irl") ? "irl" : "sale";
    if (sp.length === g.streams.length && !g.md.length) {
      map.delete(d);
      spGroups.push(Object.assign(g, { sp: type, markKey: d }));
    } else {
      g.streams = g.streams.filter((x) => !spType(x.title));
      // clip của ngày đó: ưu tiên clip ghi IRL/bán hàng; không có thì coi clip trong ngày gồm cả buổi này
      const spc = g.clips.filter((c) => clipType(c.title));
      spGroups.push({ ...g, streams: sp, md: [], clips: spc.length ? spc : g.clips, srcFiles: [], outFiles: [], sp: type, markKey: "sp:" + d });
    }
  }

  // tệp trên máy
  const assign = (scan, key) => {
    if (!scan) return;
    for (const f of scan.files) {
      const r = fileDate(f.name, idToDate);
      f.date = r ? r.date : null;
      if (f.date && byDate.has(f.date)) byDate.get(f.date)[key].push(f);
    }
  };
  assign(SCAN.src, "srcFiles");
  assign(SCAN.out, "outFiles");
  for (const [key, scan] of [["srcFiles", SCAN.src], ["outFiles", SCAN.out]]) if (scan) for (const f of scan.files) if (f.date && after.has(f.date)) after.get(f.date)[key].push(f);
  for (const g of spGroups) if (g.markKey === g.date) for (const [key, scan] of [["srcFiles", SCAN.src], ["outFiles", SCAN.out]]) if (scan) for (const f of scan.files) if (f.date === g.date) g[key].push(f);

  // Đã nhập file dữ liệu thì các ngày cũ hơn đã có (ước tính), không cần giấu phía sau stream chưa có ngày.
  if (ST.importInfo) horizon = null;
  let list = [...byDate.values()].filter((g) => !horizon || g.date >= horizon);
  const hiddenOld = byDate.size - list.length;
  list.sort((a, b) => (a.date < b.date ? 1 : -1));
  for (const g of list) {
    g.streams.sort((a, b) => a.pos - b.pos);
    g.mark = marks[g.date] || {};
    g.state = g.clips.length ? "clip" : g.mark.s === "done" ? "done" : g.mark.s === "skip" ? "skip" : "todo";
    g.sec = g.streams.reduce((a, s) => a + durSec(s.dur), 0) || g.md.reduce((a, e) => a + mdMinutes(e) * 60, 0);
    g.estGB = (g.sec / 3600) * cfg.gbPerHour;
    g.srcBytes = g.srcFiles.reduce((a, f) => a + f.size, 0);
    g.isAnchor = g.date === anchorDate;
    g.approx = g.streams.length + g.md.length > 0 && g.streams.every((x) => x.approx) && g.md.every((e) => e.approx);
  }
  const todo = list.filter((g) => g.state === "todo");
  const afterList = [...after.values()].sort((a, b) => (a.date < b.date ? 1 : -1));
  const today = vnDate(Math.floor(Date.now() / 1000));
  for (const g of afterList) {
    g.streams.sort((a, b) => a.pos - b.pos);
    g.mark = marks[g.date] || {};
    g.state = g.clips.length ? "clip" : g.mark.s === "done" ? "done" : g.mark.s === "skip" ? "skip" : "todo";
    g.sec = g.streams.reduce((a, s) => a + durSec(s.dur), 0);
    g.estGB = (g.sec / 3600) * cfg.gbPerHour;
    g.srcBytes = g.srcFiles.reduce((a, f) => a + f.size, 0);
    g.approx = g.streams.every((x) => x.approx);
    g.recent = (Date.parse(today) - Date.parse(g.date)) / 86400000 <= 3;
  }
  const sp = buildSpecial(spGroups, clips, marks, today, cfg);
  M = { cfg, clips, list, sp, todo, afterList, afterUndated, next: todo[0] || null, undated, horizon, hiddenOld, anchorId: aId, anchorDate, anchorExact, anchorTitle,
    anchorKnown: !!aS, anchorApprox: !!(aS && isApprox(aS)), total, doneCount: list.length - todo.length, skipCount: list.filter((g) => g.state === "skip").length };
  // Cần làm: talkshow (soát các buổi gần đây còn thiếu, rồi từ mốc lùi về trước) xen kẽ non-Talkshow, non-Talkshow trước
  // 0.2.19: thứ tự bạn kéo thả (lưu trong data.json, mục settings.order)
  sp.todo = applyOrder(sp.todo, "non", (it) => it.key);
  const talkNeed = applyOrder([...afterList.filter((g) => g.state === "todo"), ...todo], "talk", (g) => g.date);
  const nonNeed = sp.todo;
  M.need = [];
  for (let i = 0; i < Math.max(talkNeed.length, nonNeed.length); i++) {
    if (nonNeed[i]) M.need.push({ kind: "non", it: nonNeed[i] });
    if (talkNeed[i]) M.need.push({ kind: "talk", g: talkNeed[i] });
  }
  M.needTalk = talkNeed.length; M.needNon = nonNeed.length; M.talkNeed = talkNeed;
  if (talkNeed.length) M.next = talkNeed[0];
  M.cal = buildCal(M, marks, today);
}

// ---------- Lịch đăng hằng ngày ----------
// Thứ 3 và thứ 5: Non-Talkshow. Ngày khác: talkshow cũ, lần lượt theo hàng đợi.
// Live mới chen vào ngày sau buổi live; talkshow đã hẹn ngày đó dời ra cuối lịch.
const addDays = (d, k) => new Date(Date.parse(d + "T00:00:00Z") + k * 86400000).toISOString().slice(0, 10);
const isSlotDay = (d) => SLOT_DAYS.includes(new Date(d + "T00:00:00Z").getUTCDay());
const gTitle = (g) => (g.streams[0] && g.streams[0].title) || (g.md[0] && [g.md[0].show, g.md[0].label].filter(Boolean).join(" · ")) || "";
function pubOf(c, marks) {
  const o = marks["pub:" + c.id];
  if (o && o.on) return o.on;
  return c.pub || (c.ts ? vnDate(c.ts) : null);
}
function buildCal(M, marks, today) {
  const posted = new Map();
  const seen = new Set();
  const add = (d, e) => {
    if (!d) return;
    const k = d + "|" + (e.clip ? e.clip.id : e.key);
    if (seen.has(k)) return;
    seen.add(k);
    if (!posted.has(d)) posted.set(d, []);
    posted.get(d).push(e);
  };
  // video trên kênh: ngày hẹn giờ (pub), ngày bạn dời, hoặc ngày đăng gần đúng
  for (const c of M.clips) {
    // 0.2.23: video không công khai (IRL) vẫn tính là đã làm nhưng không chiếm ngày đăng công khai
    if (c.yt === "unlisted") continue;
    const d = pubOf(c, marks);
    if (d) add(d, { type: clipType(c.title) ? "non" : "talk", title: c.title, date: c.date, clip: c, sched: !!(c.pub || (marks["pub:" + c.id] || {}).on) });
  }
  // ngày bạn bấm Đã hẹn giờ trong app
  for (const g of [...M.list, ...M.afterList]) if (g.state === "done" && g.mark.on) add(g.mark.on, { type: "talk", title: gTitle(g), date: g.date, g, key: g.date, sched: true, live: !!g.after });
  for (const it of M.sp.items) if (it.state === "done" && it.mark.on) add(it.mark.on, { type: it.type, title: it.title, date: it.date, it, key: it.key, sched: true });

  // live mới: sau ngày mới nhất bạn đã làm ở phần Sau mốc
  let lastMade = "";
  for (const g of M.afterList) if (g.state !== "todo" && g.date > lastMade) lastMade = g.date;
  const newLives = M.afterList.filter((g) => g.state === "todo" && g.date > lastMade).sort((a, b) => (a.date < b.date ? -1 : 1));

  const lastTaken = [...posted.keys()].filter((d) => d >= today).sort().pop() || today;
  // lịch theo tuần, từ thứ 2 tuần này
  const wd = (new Date(today + "T00:00:00Z").getUTCDay() + 6) % 7;
  const start = addDays(today, -wd);
  let end = addDays(lastTaken > today ? lastTaken : today, 14);
  end = addDays(end, (7 - ((new Date(end + "T00:00:00Z").getUTCDay() + 6) % 7) - 1 + 7) % 7);
  const days = [];
  for (let d = start; d <= end; d = addDays(d, 1)) days.push({ date: d, slot: isSlotDay(d), past: d < today, today: d === today, items: posted.get(d) || [], plan: null });

  // live mới chen vào: ngày sau buổi live (không trước hôm nay), không phải thứ 3, thứ 5
  for (const g of newLives) {
    const from = addDays(g.date, 1) > today ? addDays(g.date, 1) : today;
    const t = days.find((x) => !x.slot && x.date >= from && !x.live && !x.items.some((e) => e.live));
    if (!t) break;
    t.live = g;
    const bumped = t.items.filter((e) => e.type === "talk" && e.sched);
    if (bumped.length) t.bumped = bumped;
  }
  // talkshow bị dời: ra ngày trống đầu tiên sau ngày xa nhất đã hẹn
  for (const t of days.filter((x) => x.bumped)) {
    const w = days.find((x) => !x.slot && x.date > lastTaken && !x.items.length && !x.live && !x.moveIn);
    if (!w) continue;
    w.moveIn = t.bumped;
    t.moveTo = w.date;
  }
  // ngày trống: gợi ý mục tiếp theo
  const specQ = M.sp.todo.slice();
  const nl = new Set(newLives);
  const talkQ = M.talkNeed.filter((g) => !nl.has(g));
  let qs = 0, qt = 0;
  for (const x of days) {
    if (x.past || x.items.length || x.live || x.moveIn) continue;
    x.plan = x.slot ? (specQ[qs++] ? { type: specQ[qs - 1].type, it: specQ[qs - 1] } : null) : (talkQ[qt] ? { type: "talk", g: talkQ[qt++] } : null);
  }
  const future = days.filter((x) => !x.past);
  return { days, newLives, lastTaken, lastMade, taken: future.filter((x) => x.items.length).length, planned: future.filter((x) => x.plan).length, rest: { specQ: specQ.slice(qs), talkQ: talkQ.slice(qt) } };
}

// Mục Non-Talkshow: danh sách, thống kê, lịch thứ 3 và thứ 5
function buildSpecial(spGroups, clips, marks, today, cfg) {
  const items = [];
  const st = (clipsOf, mark) => (clipsOf.length ? "clip" : mark.s === "done" ? "done" : mark.s === "skip" ? "skip" : "todo");
  for (const g of spGroups) {
    g.streams.sort((a, b) => a.pos - b.pos);
    const mark = marks[g.markKey] || {};
    g.sec = g.streams.reduce((a, s) => a + durSec(s.dur), 0);
    g.srcBytes = g.srcFiles.reduce((a, f) => a + f.size, 0);
    g.approx = g.streams.every((x) => x.approx);
    items.push({ key: g.markKey, type: "non", sub: g.sp, date: g.date, g, clips: g.clips, mark, state: st(g.clips, mark), title: g.streams[0] ? g.streams[0].title : "" });
  }
  const showClips = clips.filter((c) => SHOW_RE.test(c.title || ""));
  for (const e of episodes()) {
    if (!SHOW_RE.test(e.show)) continue;
    const key = "show:" + e.label;
    const n = /^Tập\s*(\d+)$/i.exec(e.label.trim());
    const cs = showClips.filter((c) => (n && new RegExp(`(tập|tap|ep\\.?|#)\\s*0*${n[1]}(?!\\d)`, "i").test(c.title)) || (e.date && titleDate(c.title) === e.date));
    const mark = marks[key] || {};
    items.push({ key, type: "non", sub: "show", date: e.date || (e.month ? e.month + "-01" : null), approx: !e.date, e, g: { streams: [], md: [e], clips: cs }, clips: cs, mark, state: st(cs, mark), title: [e.label, e.guest].filter(Boolean).join(" · ") });
  }
  // video IRL/bán hàng bạn đã đăng mà không có buổi live tương ứng trong dữ liệu
  const have = new Set(items.flatMap((it) => it.clips.map((c) => c.id)));
  const spDates = new Set(items.map((it) => it.date));
  for (const c of clips) {
    const t = clipType(c.title);
    if (!t || t === "show" || have.has(c.id) || spDates.has(c.date)) continue;
    items.push({ key: "clip:" + c.id, type: "non", sub: t, date: c.date, g: { streams: [], md: [], clips: [c] }, clips: [c], mark: {}, state: "clip", title: c.title, onlyClip: true });
  }
  // 0.2.21: chỉ hai trạng thái xong và chưa; Bỏ qua (buổi không có talkshow) tính là xong
  const done = (it) => it.state === "clip" || it.state === "done" || it.state === "skip";
  const byType = {};
  for (const t of Object.keys(SP_NAME)) { const xs = items.filter((it) => it.type === t); byType[t] = { n: xs.length, done: xs.filter(done).length }; }
  // hàng chờ đăng (0.2.23): PewPew Show trước (tập cũ nhất trước), rồi buổi IRL, bán hàng gần nhất trước.
  // IRL giờ đăng không công khai nên xếp sau.
  const live = items.filter((it) => it.state === "todo" && it.sub !== "show").sort((a, b) => ((a.date || "") < (b.date || "") ? 1 : (a.date || "") > (b.date || "") ? -1 : 0));
  const shows = items.filter((it) => it.state === "todo" && it.sub === "show").sort((a, b) => ((a.date || "9999") < (b.date || "9999") ? -1 : (a.date || "9999") > (b.date || "9999") ? 1 : 0));
  const todo = [...shows, ...live];
  // ngày đăng: lấy từ lúc bạn bấm Đã đăng/Đã hẹn giờ, hoặc ngày đăng video trên kênh (gần đúng)
  const posted = new Map();
  const addP = (d, it) => { if (!d) return; if (!posted.has(d)) posted.set(d, []); if (!posted.get(d).includes(it)) posted.get(d).push(it); };
  for (const it of items) { if (it.mark.on) addP(it.mark.on, it); for (const c of it.clips) if (c.ts) addP(vnDate(c.ts), it); }
  const slots = [];
  const day = (d, k) => new Date(Date.parse(d + "T00:00:00Z") + k * 86400000).toISOString().slice(0, 10);
  const isSlot = (d) => SLOT_DAYS.includes(new Date(d + "T00:00:00Z").getUTCDay());
  for (let k = -1, n = 0; n < 4 && k > -60; k--) { const d = day(today, k); if (isSlot(d)) { slots.unshift({ date: d, past: true, items: posted.get(d) || [] }); n++; } }
  let q = 0;
  for (let k = 0, n = 0; n < 6 && k < 60; k++) {
    const d = day(today, k);
    if (!isSlot(d)) continue;
    const p = posted.get(d) || [];
    slots.push({ date: d, past: false, items: p, plan: p.length ? null : todo[q++] || null });
    n++;
  }
  return { items, todo, byType, n: items.length, done: items.filter(done).length, skip: items.filter((it) => it.state === "skip").length, slots };
}

function mdMinutes(e) { return Math.max(0, ...e.links.map((l) => l.min || parseInt(l.label, 10) || 0)); }

const FILE_ID = /\[([A-Za-z0-9_-]{11})\]/;
const FILE_DMY = /(?<!\d)(\d{1,2})[-._ ](\d{1,2})[-._ ](\d{4})(?!\d)/;
const FILE_YMD = /(?<!\d)(20\d{2})[-._]?(\d{2})[-._]?(\d{2})(?!\d)/;
function fileDate(name, idToDate) {
  const m = FILE_ID.exec(name);
  if (m && idToDate.has(m[1])) return { date: idToDate.get(m[1]) };
  let x = FILE_DMY.exec(name);
  if (x) { const d = iso(+x[3], +x[2], +x[1]); if (d) return { date: d }; }
  x = FILE_YMD.exec(name);
  if (x) { const d = iso(+x[1], +x[2], +x[3]); if (d) return { date: d }; }
  return null;
}

// ---------- dung lượng ----------
function usage() {
  const cfg = M.cfg;
  const budget = cfg.budgetGB * 1e9;
  const src = SCAN.src ? SCAN.src.total : 0, out = SCAN.out ? SCAN.out.total : 0;
  const same = cfg.srcFolder && cfg.srcFolder === cfg.outFolder;
  const used = same ? src : src + out;
  const frees = [SCAN.src, SCAN.out].filter((s) => s && s.free != null).map((s) => s.free);
  const free = frees.length ? Math.min(...frees) : null;
  let left = budget - used;
  if (free != null) left = Math.min(left, free);
  return { budget, src, out: same ? 0 : out, used, left, free, same, scanned: !!(SCAN.src || SCAN.out) };
}

function renderUsage() {
  const cfg = M.cfg, u = usage();
  const p = (x) => Math.max(0, Math.min(100, (x / u.budget) * 100));
  const over = u.used > u.budget;
  let body;
  if (!cfg.srcFolder && !cfg.outFolder) {
    body = `<p class="muted">Chọn hai thư mục để app tính dung lượng.</p>
      <div class="row"><button data-act="pick" data-k="srcFolder">Chọn thư mục nguồn…</button><button data-act="pick" data-k="outFolder">Chọn thư mục thành phẩm…</button></div>`;
  } else {
    const stale = M.list.filter((g) => g.state !== "todo" && g.srcFiles.length);
    const staleB = stale.reduce((a, g) => a + g.srcBytes, 0);
    body = `<div class="ubar${over ? " over" : ""}"><div class="u-src" style="width:${p(u.src)}%"></div><div class="u-out" style="width:${p(u.out)}%"></div></div>
      <div class="legend">
        <span><i class="dot src"></i>Nguồn <b>${fmtGB(u.src)}</b></span>
        <span><i class="dot out"></i>Thành phẩm <b>${fmtGB(u.out)}</b></span>
        <span class="${over ? "bad" : ""}">${over ? "Vượt" : "Còn"} <b>${fmtGB(Math.abs(u.budget - u.used))}</b> / ${cfg.budgetGB} GB</span>
      </div>
      ${u.free != null && u.free < u.budget - u.used ? `<div class="small warn">Ổ đĩa chỉ còn trống ${fmtGB(u.free)}.</div>` : ""}
      ${u.same ? `<div class="small warn">Thư mục nguồn và thành phẩm đang là một, app chỉ tính một lần.</div>` : ""}
      ${!cfg.srcFolder || !cfg.outFolder ? `<div class="small muted">Chưa chọn thư mục ${!cfg.srcFolder ? "nguồn" : "thành phẩm"}. <a data-act="pick" data-k="${!cfg.srcFolder ? "srcFolder" : "outFolder"}">Chọn</a></div>` : ""}
      ${stale.length ? `<details class="stale"><summary>${stale.length} ngày đã xong vẫn còn video nguồn (${fmtGB(staleB)}), có thể xoá để lấy chỗ</summary>
        ${stale.map((g) => g.srcFiles.map((f) => `<div class="fl"><span class="t">${fmtDate(g.date)} · ${esc(f.name)}</span><span class="muted">${fmtGB(f.size)}</span><button class="small" data-act="reveal" data-p="${esc(f.path)}">Hiện trong thư mục</button></div>`).join("")).join("")}
      </details>` : ""}
      <div class="small muted"><a data-act="scanAll">Quét lại</a>${SCAN.src && SCAN.src.truncated || SCAN.out && SCAN.out.truncated ? " · thư mục quá nhiều tệp, chỉ đếm một phần" : ""}</div>`;
  }
  $("#usage").innerHTML = `<h3>Dung lượng</h3>${body}`;
}

// ---------- làm tiếp ----------
const ACCESS = {
  ok: ["ok", "Tải được"], region: ["bad", "Bị chặn theo vùng"], unavailable: ["bad", "Bị chặn (Video unavailable)"], private: ["warn", "Video riêng tư"],
  age: ["warn", "Giới hạn tuổi, cần đăng nhập"], members: ["warn", "Chỉ hội viên"], bot: ["warn", "YouTube đòi đăng nhập (chống bot)"],
  removed: ["bad", "Đã bị xoá/ẩn"], upcoming: ["warn", "Chưa phát"], noformat: ["warn", "Không có định dạng để tải"], net: ["warn", "Lỗi mạng"], error: ["warn", "Lỗi"],
};
function accessChip(id) {
  const a = (ST.access || {})[id];
  if (!a) return "";
  const [cls, name] = ACCESS[a.s] || ACCESS.error;
  return `<span class="chip ${cls}" title="${esc(a.msg || "")}">${name} · ${ago(a.at)}</span>`;
}
const isGeo = (id) => !!((ST.streams || {})[id] || {}).geo || id === settings().vpnRefId;
function streamLine(id, title, sec, est, extra = "", note = "") {
  const geo = isGeo(id);
  return `<div class="st"><a class="t" data-act="open" data-id="${id}" title="Mở trên YouTube">${esc(title)}</a>
    <span class="meta">${fmtDur(sec)}${est ? ` · ~${est.toFixed(1)} GB` : ""}${extra}</span>${note ? `<span class="note small warn">${esc(note)}</span>` : ""}
    ${geo ? `<span class="geo"><span class="chip warn" title="Video này bị chặn khi xem ngoài Việt Nam, cần VPN">Cần VPN</span>${accessChip(id)}</span>` : ""}
    <span class="btns"><button class="small" data-act="open" data-id="${id}">Mở</button><button class="small" data-act="copy" data-id="${id}">Chép link</button>${geo && ST.ytdlpFound ? `<button class="small" data-act="checkOne" data-id="${id}" title="Chỉ đọc thông tin, không tải">Kiểm tra</button>` : ""}</span></div>`;
}
function groupLinks(g) {
  const cfg = M.cfg;
  return g.streams.map((s) => streamLine(s.id, s.title, durSec(s.dur), (durSec(s.dur) / 3600) * cfg.gbPerHour, (s.ch && g.after ? ` · ${s.ch}` : "") + (s.approx ? " · ngày ước tính" : ""), s.note)).join("") +
    g.md.map((e) => e.links.map((l) => streamLine(l.id, `${[e.label, e.guest].filter(Boolean).join(" · ")}${l.label ? ` (${l.label})` : ""}`,
      (l.min || mdMinutes(e)) * 60, 0, e.approx ? " · ngày ước tính" : "", l.note)).join("")).join("");
}

function renderNext() {
  const el = $("#next");
  const cfg = M.cfg;
  const noData = !M.total;
  const ytOk = !!ST.ytdlpFound;
  let html = `<h3>Làm tiếp</h3>`;
  if (noData) {
    html += `<p>Chưa có danh sách stream của PewPew trên máy.</p>
      <p><button class="primary" data-act="import">Nhập file dữ liệu…</button> <span class="small muted">file PewPew-du-lieu-….json, không cần VPN</span></p>
      ${ytOk ? `<button class="primary" data-act="scanAll">Quét lại</button><p class="small muted">Đọc danh sách stream và các video của bạn. Chỉ đọc tiêu đề, ngày, thời lượng. Không tải video.</p>`
        : `<p class="warn small">Không tìm thấy yt-dlp.exe (cần để đọc danh sách). Để nó cạnh app hoặc chọn trong Cài đặt.</p>`}`;
  } else if (!M.anchorDate) {
    html += `<p>Chưa biết ngày của video mốc. ${ytOk ? `<button data-act="refAnchor">Lấy ngày video mốc</button>` : ""}</p>`;
  } else if (M.next) {
    const g = M.next;
    const u = usage();
    let fit = "";
    if (u.scanned && g.estGB) fit = g.estGB * 1e9 <= u.left ? `<span class="ok">Còn đủ chỗ (cần ~${g.estGB.toFixed(1)} GB)</span>` : `<span class="bad">Không đủ chỗ: cần ~${g.estGB.toFixed(1)} GB, còn ${fmtGB(Math.max(0, u.left))}</span>`;
    html += `<div class="nx-date">${fmtDate(g.date)} <span class="wd">${weekday(g.date)}</span>${g.isAnchor ? ` <span class="chip">mốc</span>` : ""}${g.approx ? ` <span class="chip warn" title="Ngày đoán theo vị trí trong danh sách. Bật VPN rồi bấm Lấy giờ chính xác trong Cài đặt.">ngày ước tính</span>` : ""}
        ${g.srcFiles.length ? `<span class="chip ok">Đã có video nguồn ${fmtGB(g.srcBytes)}</span>` : ""}${g.outFiles.length ? `<span class="chip ok">Đã có thành phẩm</span>` : ""}</div>
      <div class="nx-links">${groupLinks(g)}</div>
      <div class="row nx-act">${g.streams.length + g.md.length > 1 ? `<button data-act="copyDay" data-d="${g.date}">Chép tất cả link</button>` : ""}
        <button class="primary" data-act="mark" data-d="${g.date}" data-s="done">Đã làm xong ngày này</button>
        <button data-act="mark" data-d="${g.date}" data-s="skip" title="Không có đoạn talkshow: tính là xong">Bỏ qua (không có talkshow)</button>
        <span class="small">${fit}</span></div>`;
  } else if (M.undated.length) {
    html += `<p>Các ngày đã có trong hàng đợi đều xong. Còn ${M.undated.length} stream chưa có ngày.</p>${ytOk ? `<button class="primary" data-act="refMore">Lấy ngày thêm 40 stream</button>` : ""}`;
  } else {
    html += `<p>Không còn ngày nào cần làm phía trước mốc. 🎉</p>`;
  }
  el.innerHTML = html;
}

// ---------- hàng đợi ----------
function renderQueue() {
  const el = $("#queue");
  if (!M.anchorDate || !M.total) { el.innerHTML = ""; return; }
  const left = M.todo.length;
  if (folded("queue")) { el.innerHTML = `<div class="qhead"><div>${foldTitle("queue", "Hàng đợi")}</div><div class="muted small">${left} ngày cần làm</div></div>`; return; }
  let html = `<div class="qhead"><div>${foldTitle("queue", "Hàng đợi")} <span class="muted">từ mốc “${esc(M.anchorTitle)}” (${fmtDate(M.anchorDate)}${M.anchorExact ? "" : M.anchorApprox ? ", ngày ước tính" : ", ngày theo trang YouTube"}) lùi về trước</span></div>
    <div class="muted small">${left} ngày cần làm · ${M.doneCount} ngày đã xong${M.skipCount ? ` (trong đó ${M.skipCount} live-no-talkshow)` : ""}</div></div>`;
  if (M.list.length) html += sbox("queue", M.list, (g) => dlTag(rowHtml(g), g.date));
  if (M.undated.length) {
    html += `<div class="more"><span class="muted">Còn ${M.undated.length} stream chưa lấy được ngày.</span>
      ${ST.ytdlpFound ? `<button data-act="refMore" ${JOB.state === "running" ? "disabled" : ""}>Lấy ngày thêm 40 stream</button>` : ""}</div>`;
  } else if (!M.list.length) html += `<div class="empty">Chưa có ngày nào trong hàng đợi.</div>`;
  el.innerHTML = html;
  sboxFit(el, "queue");
}

// ---------- sau mốc đến nay ----------
function renderAfter() {
  const el = $("#after");
  const L = M.afterList || [];
  const und = M.afterUndated || [];
  if (!M.anchorDate || (!L.length && !und.length)) {
    el.innerHTML = M.anchorDate && M.total ? `<div class="qhead"><div><b>Sau mốc đến nay</b> <span class="muted">chưa có buổi live nào sau mốc. Nhập file dữ liệu mới hoặc bấm Cập nhật danh sách stream (cần VPN).</span></div></div>` : "";
    return;
  }
  const miss = L.filter((g) => g.state === "todo");
  const shown = UI.afterAll ? L : miss;
  const apx = L.reduce((a, g) => a + g.streams.filter((s) => s.approx).length, 0) + und.length;
  if (folded("after")) { el.innerHTML = `<div class="qhead"><div>${foldTitle("after", "Sau mốc đến nay")}</div><div class="muted small">${miss.length} ngày chưa có clip</div></div>`; return; }
  let html = `<div class="qhead"><div>${foldTitle("after", "Sau mốc đến nay")} <span class="muted">các buổi live PewPew và PewPewGame từ 20 phút trở lên, so với danh sách phát và kênh của bạn</span></div>
    <div class="muted small">${miss.length} ngày chưa có clip · ${L.length - miss.length} ngày đã có/đã đánh dấu${(() => { const k = L.filter((g) => g.state === "skip").length; return k ? ` (trong đó ${k} live-no-talkshow)` : ""; })()} ·
      <a data-act="afterAll">${UI.afterAll ? "Chỉ hiện ngày chưa có clip" : "Hiện tất cả"}</a>
      ${apx && ST.ytdlpFound ? ` · <a data-act="afterExact">Lấy giờ chính xác cho ${apx} buổi (cần VPN)</a>` : ""}</div></div>`;
  if (und.length) html += `<div class="small muted note-after">${und.length} buổi live sau mốc chưa có ngày nên chưa so được.</div>`;
  if (apx) html += `<div class="small muted note-after">Ngày có dấu ? là ước tính (sai vài ngày), nên một buổi có thể bị báo thiếu hoặc bị coi là đã có nhầm. Bật VPN rồi lấy giờ chính xác để so cho đúng.</div>`;
  html += shown.length ? sbox("after", shown, (g) => dlTag(rowHtml(g), g.date)) : `<div class="empty">Không có ngày nào bị thiếu.</div>`;
  el.innerHTML = html;
  sboxFit(el, "after");
}

// ---------- khung cuộn: hiện 10 dòng đầu, cuộn để xem tiếp (dựng thêm dòng khi cuộn gần cuối, cho nhẹ) ----------
const SB = {};
function sbox(id, list, fn) {
  let info = "";
  if (UI.q) {
    list = list.filter((x) => norm(fn(x).replace(/<[^>]+>/g, " ")).includes(UI.q));
    info = `<div class="small muted sb-q">Tìm “${esc(UI.qRaw)}”: ${list.length ? `${list.length} kết quả` : "không có kết quả"}</div>`;
  }
  return info + sboxInner(id, list, fn);
}
function sboxInner(id, list, fn) {
  const prev = SB[id];
  const n = Math.min(list.length, Math.max(30, (prev && prev.n) || 0));
  SB[id] = { list, fn, n, top: prev ? prev.top : 0 };
  return `<div class="sbox" data-sb="${id}">${list.slice(0, n).map(fn).join("")}</div>`;
}
function sboxFit(el, id) {
  const box = el.querySelector(`.sbox[data-sb="${id}"]`), S = SB[id];
  if (!box || !S) return;
  const k = box.children;
  if (k.length > 10) { const h = k[10].offsetTop - k[0].offsetTop; if (h > 0) box.style.maxHeight = h + "px"; }
  box.scrollTop = S.top;
  KB.apply();
  box.onscroll = () => {
    S.top = box.scrollTop;
    if (S.n < S.list.length && box.scrollTop + box.clientHeight > box.scrollHeight - 400) {
      const more = S.list.slice(S.n, S.n + 30);
      S.n += more.length;
      box.insertAdjacentHTML("beforeend", more.map(S.fn).join(""));
    }
  };
}
// trạng thái người tải đánh dấu trên web (Đã tải, Bỏ qua, Đã làm xong): chỉ để bạn theo dõi
const DL_NAME = { tai: "Đã tải", bo: "Bỏ qua", xong: "Đã làm" };
// 0.2.20: ba ô theo dõi cho từng video (Thumbnail, Tiêu đề, Timeline), lưu trong data.json mục prog
const PROG_F = [["th", "Thumbnail"], ["ti", "Tiêu đề"], ["tl", "Timeline"]];
const progOf = (key) => (key && ST && ST.prog && ST.prog[key]) || {};
function progChips(key) {
  if (!key) return "";
  const p = progOf(key), k = esc(key);
  return `<div class="pg">${PROG_F.map(([f, n]) => `<button class="pgb${p[f] ? " on" : ""}" data-act="prog" data-k="${k}" data-f="${f}" title="${p[f] ? "Đã xong, bấm để bỏ" : "Bấm khi đã làm xong"}">${p[f] ? "✓ " : ""}${n}</button>`).join("")}</div>`;
}
async function saveProg(key, f) {
  ST.prog = ST.prog || {};
  const p = Object.assign({}, ST.prog[key] || {});
  if (p[f]) delete p[f]; else p[f] = 1;
  const val = Object.keys(p).length ? p : null;
  if (val) ST.prog[key] = val; else delete ST.prog[key];
  await api("/api/save", { prog: { [key]: val } });
  for (const b of document.querySelectorAll(`.pgb[data-f="${f}"]`)) if (b.dataset.k === key) { b.classList.toggle("on", !!p[f]); b.textContent = (p[f] ? "✓ " : "") + PROG_F.find((x) => x[0] === f)[1]; b.title = p[f] ? "Đã xong, bấm để bỏ" : "Bấm khi đã làm xong"; }
  if (!WEB.busy) webPushSoon();
  saveView();
}
// khoá theo dõi của một mục trên Lịch đăng (video đã có trên kênh, đã hẹn, gợi ý)
function entKey(e) {
  if (e.key) return e.key;
  if (e.it) return e.it.key;
  if (e.g && e.type === "talk" && e.g.date) return e.g.date;
  if (e.clip) return (M.clipKey && M.clipKey.get(e.clip.id)) || (e.type === "talk" ? e.clip.date || "" : "clip:" + e.clip.id);
  return e.type === "talk" ? e.date || "" : "";
}
function dlTag(html, key) {
  const d = WEB.dl && WEB.dl[key];
  const tag = (d && DL_NAME[d.s] ? `<span class="chip dl-${d.s}" title="Người tải đánh dấu trên web">Người tải: ${DL_NAME[d.s]}</span>` : "") + dueChip(key);
  return tag ? html.replace('<div class="qx">', `<div class="qx">${tag}`) : html;
}
// ---------- tìm kiếm, thu gọn mục, phím tắt ----------
// bỏ dấu, bỏ số 0 đầu ngày tháng (06/06 tìm được 6/6)
const norm = (t) => String(t || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/\s+/g, " ").replace(/(^|[^\d])0(\d)/g, "$1$2");
const FOLD = new Set(JSON.parse(localStorage.getItem("ppt-fold") || "[]"));
const folded = (id) => FOLD.has(id) && !UI.q;
const foldTitle = (id, name) => `<b class="fold" data-act="fold" data-id="${id}" title="Bấm để ${FOLD.has(id) ? "mở" : "thu gọn"}">${FOLD.has(id) ? "▸" : "▾"} ${name}</b>`;
function renderLists() { renderNeed(); renderAfter(); renderQueue(); }
let qTimer = 0;
function setQuery(v) {
  UI.qRaw = v.trim(); UI.q = norm(UI.qRaw);
  for (const id of ["need", "after", "queue"]) delete SB[id];
  KB.idx = -1; SEL.clear(); selAnchor = -1;
  renderLists();
}
// Chọn nhiều dòng: Ctrl+bấm thêm hoặc bớt một dòng, Shift+bấm (hoặc Shift+mũi tên) chọn cả đoạn; rồi đánh dấu một lần.
const SEL = new Map(); // key -> kind
let selAnchor = -1;
function selSet(rows, on) { for (const r of rows) { if (!r.dataset.key) continue; if (on) SEL.set(r.dataset.key, r.dataset.kind); else SEL.delete(r.dataset.key); } }
function selRange(a, b) { const R = KB.rows(); const [i, j] = a < b ? [a, b] : [b, a]; selSet(R.slice(i, j + 1), true); }
function selClear() { SEL.clear(); selAnchor = -1; KB.apply(); }
function selBar() {
  let bar = document.getElementById("selbar");
  if (!SEL.size) { if (bar) bar.remove(); return; }
  if (!bar) { bar = document.createElement("div"); bar.id = "selbar"; bar.className = "selbar"; document.body.appendChild(bar); }
  bar.innerHTML = `<b>Đã chọn ${SEL.size} video</b><button class="primary" data-act="selMark" data-s="done">Xong cả ${SEL.size} (Enter)</button><button data-act="selMark" data-s="skip" title="Không có đoạn talkshow: tính là xong">Bỏ qua cả ${SEL.size}</button><button data-act="selClear">Bỏ chọn (Esc)</button>`;
}
async function selMark(s) {
  const items = [...SEL.entries()], on = vnDate(Math.floor(Date.now() / 1000));
  let n = 0;
  for (const [key, kind] of items) {
    const cur = (ST.marks || {})[key];
    if (cur && cur.s === s) continue;
    await saveMark(key, s, s === "done" && kind === "non" ? { on } : null);
    n++;
  }
  SEL.clear(); selAnchor = -1;
  render();
  toast(n ? `Đã ${s === "done" ? "ghi xong" : "bỏ qua (nhãn live-no-talkshow, tính là xong)"} ${n} video.` : "Các video đã chọn đã được đánh dấu từ trước.", 4000);
}
document.addEventListener("click", (ev) => {
  if (!ev.target.closest || ev.target.closest("button, a, input, textarea, select, summary, .fold")) return;
  const r = ev.target.closest(".sbox .q");
  if (!r || !r.dataset.key) return;
  const R = KB.rows(), i = R.indexOf(r);
  if (ev.ctrlKey || ev.metaKey) { if (!SEL.size && KB.idx >= 0 && R[KB.idx] && R[KB.idx] !== r) SEL.set(R[KB.idx].dataset.key, R[KB.idx].dataset.kind); if (SEL.has(r.dataset.key)) SEL.delete(r.dataset.key); else SEL.set(r.dataset.key, r.dataset.kind); selAnchor = i; }
  else if (ev.shiftKey) { if (selAnchor < 0) selAnchor = KB.idx >= 0 ? KB.idx : i; selRange(selAnchor, i); try { getSelection().removeAllRanges(); } catch {} }
  else { SEL.clear(); selAnchor = i; }
  KB.idx = i;
  KB.apply();
});
// Mũi tên lên/xuống chọn dòng trong Cần làm, Sau mốc đến nay, Hàng đợi; Enter đánh dấu Xong (Non-Talkshow: Đã đăng).
const KB = {
  idx: -1,
  rows: () => [...document.querySelectorAll(".sbox .q")],
  apply() {
    const R = KB.rows();
    for (const r of R) r.classList.toggle("msel", SEL.has(r.dataset.key));
    selBar();
    for (const r of document.querySelectorAll(".q.sel")) r.classList.remove("sel");
    if (KB.idx < 0) return;
    if (KB.idx >= R.length) KB.idx = R.length - 1;
    const r = R[KB.idx];
    if (r) r.classList.add("sel");
    return r;
  },
  move(d, extend) {
    const n = KB.rows().length;
    if (!n) return;
    const from = KB.idx;
    KB.idx = Math.max(0, Math.min(n - 1, KB.idx < 0 ? 0 : KB.idx + d));
    if (extend) { if (selAnchor < 0) selAnchor = from >= 0 ? from : KB.idx; SEL.clear(); selRange(selAnchor, KB.idx); }
    const r = KB.apply();
    if (r) { r.scrollIntoView({ block: "nearest" }); const box = r.closest(".sbox"); if (box && box.onscroll) box.onscroll(); }
  },
};
function dlCount(keys) {
  if (!WEB.dl) return "";
  const c = { tai: 0, bo: 0, xong: 0 };
  for (const k of keys) { const d = WEB.dl[k]; if (d && c[d.s] !== undefined) c[d.s]++; }
  return Object.entries(c).filter(([, v]) => v).map(([s, v]) => `${v} ${DL_NAME[s].toLowerCase()}`).join(", ");
}

// ---------- Cần làm ----------
// Thứ tự kéo thả: các video bạn đã xếp giữ nguyên những chỗ của chúng trong thứ tự gốc nhưng đổi chỗ cho nhau
// theo thứ tự bạn xếp; video mới (live mới, buổi mới tìm thấy) vẫn vào đúng chỗ tự nhiên của nó.
function savedOrder(kind) { const o = (ST.settings || {}).order; return (o && Array.isArray(o[kind])) ? o[kind] : []; }
function applyOrder(list, kind, keyOf) {
  const ord = savedOrder(kind);
  if (!ord.length) return list;
  const rank = new Map(ord.map((k, i) => [k, i]));
  const slots = [], picked = [];
  list.forEach((x, i) => { if (rank.has(keyOf(x))) { slots.push(i); picked.push(x); } });
  picked.sort((a, b) => rank.get(keyOf(a)) - rank.get(keyOf(b)));
  const out = list.slice();
  slots.forEach((i, j) => (out[i] = picked[j]));
  return out;
}
const dragRow = (h) => h.replace('<div class="q', '<div draggable="true" title="Kéo lên xuống để đổi thứ tự" class="q').replace(/(<div class="qd">)/, '$1<span class="grip">⠿</span>');
const needKey = (x) => (x.kind === "non" ? x.it.key : x.g.date);
async function needDrop(dragKeys, kind, targetKey, after) {
  const L = M.need || [];
  const keys = L.filter((x) => x.kind === kind).map(needKey);
  const moving = keys.filter((k) => dragKeys.includes(k));
  if (!moving.length) return;
  const rest = keys.filter((k) => !moving.includes(k));
  // chỗ thả: trước video cùng loại đầu tiên nằm sau điểm thả (trong danh sách xen kẽ)
  let at = L.findIndex((x) => needKey(x) === targetKey);
  if (at < 0) return;
  if (after) at++;
  let ins = rest.length;
  for (let i = at; i < L.length; i++) if (L[i].kind === kind && !moving.includes(needKey(L[i]))) { ins = rest.indexOf(needKey(L[i])); break; }
  const next = [...rest.slice(0, ins), ...moving, ...rest.slice(ins)];
  if (next.join("|") === keys.join("|")) return;
  const order = Object.assign({ non: [], talk: [] }, (ST.settings || {}).order || {});
  order[kind] = next.slice(0, 600);
  await saveSettings({ order });
  render();
  const pos = next.indexOf(moving[0]) + 1;
  toast(`${moving.length > 1 ? `Đã chuyển ${moving.length} video` : "Đã chuyển"} lên vị trí ${pos} trong ${kind === "non" ? NON : "Talkshow"}. Lịch đăng xếp lại theo thứ tự mới.`, 3500);
  if (!WEB.busy) webPushSoon();
}
const DRAG = { keys: null, kind: "", over: null };
document.addEventListener("dragstart", (ev) => {
  const r = ev.target.closest && ev.target.closest('.sbox[data-sb="need"] .q');
  if (!r || ev.target !== r) return;
  const kind = r.dataset.kind, k = r.dataset.key;
  DRAG.kind = kind;
  DRAG.keys = SEL.has(k) && SEL.size > 1 ? [...SEL].filter(([, kd]) => kd === kind).map(([kk]) => kk) : [k];
  r.classList.add("dragging");
  try { ev.dataTransfer.effectAllowed = "move"; ev.dataTransfer.setData("text/plain", k); } catch {}
});
function dragClear() { for (const e of document.querySelectorAll(".drop-before,.drop-after,.dragging")) e.classList.remove("drop-before", "drop-after", "dragging"); }
document.addEventListener("dragover", (ev) => {
  if (!DRAG.keys) return;
  const r = ev.target.closest && ev.target.closest('.sbox[data-sb="need"] .q');
  if (!r) return;
  ev.preventDefault();
  const rc = r.getBoundingClientRect(), after = ev.clientY > rc.top + rc.height / 2;
  if (DRAG.over !== r || DRAG.after !== after) {
    for (const e of document.querySelectorAll(".drop-before,.drop-after")) e.classList.remove("drop-before", "drop-after");
    r.classList.add(after ? "drop-after" : "drop-before");
    DRAG.over = r; DRAG.after = after;
  }
});
document.addEventListener("drop", (ev) => {
  if (!DRAG.keys) return;
  const r = ev.target.closest && ev.target.closest('.sbox[data-sb="need"] .q');
  const d = { ...DRAG };
  DRAG.keys = null; DRAG.over = null; dragClear();
  if (!r) return;
  ev.preventDefault();
  const rc = r.getBoundingClientRect();
  needDrop(d.keys, d.kind, r.dataset.key, ev.clientY > rc.top + rc.height / 2).catch((e) => toast(e.message, 4000));
});
document.addEventListener("dragend", () => { DRAG.keys = null; DRAG.over = null; dragClear(); });
function renderNeed() {
  const el = $("#need");
  const L = M.need || [];
  if (!L.length) { el.innerHTML = M.total ? `<div class="qhead"><div><b>Cần làm</b> <span class="muted">không còn mục nào chưa làm</span></div></div>` : ""; return; }
  let html = `<div class="qhead"><div>${foldTitle("need", "Cần làm")}${folded("need") ? "" : ` <span class="muted">xen kẽ Non-Talkshow và Talkshow, Non-Talkshow trước. Non-Talkshow: PewPew Show trước, rồi buổi IRL (đăng không công khai). Talkshow: buổi gần đây còn thiếu, rồi từ mốc lùi về trước.</span>`}</div>
    <div class="small"><span class="tchip t-non">${NON} ${M.needNon}</span> <span class="tchip t-talk">Talkshow ${M.needTalk}</span></div></div>`;
  if (folded("need")) { el.innerHTML = html; return; }
  const dc = dlCount(L.map((x) => (x.kind === "non" ? x.it.key : x.g.date)));
  if (dc) html += `<div class="small muted note-after">Người tải trên web: ${dc}</div>`;
  if (savedOrder("non").length || savedOrder("talk").length) html += `<div class="small muted note-after">Đang dùng thứ tự bạn kéo thả. <a data-act="orderReset">Về thứ tự gốc</a></div>`;
  html += sbox("need", L, (x) => dragRow(dlTag(x.kind === "non" ? spRow(x.it) : rowHtml(x.g, true).replace('class="q', 'class="q talk'), x.kind === "non" ? x.it.key : x.g.date)));
  el.innerHTML = html;
  sboxFit(el, "need");
}

// ---------- Non-Talkshow ----------
function spStatus(it, slot) {
  const k = esc(it.key);
  if (it.state === "clip") return it.clips.map((c) => `<a data-act="open" data-id="${c.id}" class="chip ok" title="${esc(c.title)}">${c.onChannel ? "Đã có trên kênh" : `Đã có clip #${c.idx}`}${it.g.nextDay || it.g.fuzzy ? ` (${fmtDate(it.g.nightOf).slice(0, -5)})` : ""}</a>`).join(" ");
  if (it.state === "done") return `<span class="chip ok">Đã xong${it.mark.on ? ` · đăng ${fmtDate(it.mark.on)}` : ""}</span> <a class="small" data-act="spMark" data-k="${k}" data-s="">Hoàn tác</a>`;
  if (it.state === "skip") return `<span class="chip nt" title="Bạn bấm Bỏ qua vì buổi này không có talkshow: tính là xong">live-no-talkshow</span> <a class="small" data-act="spMark" data-k="${k}" data-s="">Hoàn tác</a>`;
  if (slot) return `<button class="small primary" data-act="spMark" data-k="${k}" data-s="done" data-on="${slot}">Đã đăng/hẹn giờ ${fmtDate(slot).slice(0, -5)}</button>`;
  return `<button class="small" data-act="spMark" data-k="${k}" data-s="done" data-on="${vnDate(Math.floor(Date.now() / 1000))}" title="Ghi là đã đăng hôm nay">Đã đăng</button><button class="small" data-act="spMark" data-k="${k}" data-s="skip" title="Không có đoạn talkshow: tính là xong">Bỏ qua</button>`;
}
function spRow(it) {
  const cls = it.state === "todo" ? "" : it.state === "skip" ? " skip" : " done";
  return `<div class="q sp t-${it.type}${cls}" data-key="${esc(it.key)}" data-kind="non">
    <div class="qd"><span class="tchip t-non">${NON}</span>${it.date ? `<span class="dt">${it.approx ? "tháng " + fmtDate(it.date).replace(/^1\//, "") : fmtDate(it.date)}</span><span class="wd">${it.approx ? "" : weekday(it.date)}</span>` : `<span class="small muted">chưa rõ ngày</span>`}</div>
    <div class="qs">${it.onlyClip ? `<div class="st"><a class="t" data-act="open" data-id="${it.clips[0].id}">${esc(it.title)}</a></div>` : groupLinks(it.g)}</div>
    <div class="qx">${spStatus(it)}${progChips(it.key)}</div></div>`;
}
function renderSpecial() {
  const el = $("#special");
  const S = M.sp;
  if (!S || !S.n) { el.innerHTML = ""; return; }
  const pct = Math.round((S.done / S.n) * 100);
  let html = `<div class="qhead"><div><b class="sp-title">Non-Talkshow</b> <span class="muted">PewPew Show cũ, buổi IRL, bán hàng: đăng thứ 3 và thứ 5. Phần chưa làm nằm ở mục Cần làm.</span></div>
    <div class="small">Đã xong <b>${S.done}/${S.n}</b> · còn <b>${S.n - S.done}</b>${S.skip ? ` <span class="muted">(trong đó ${S.skip} live-no-talkshow)</span>` : ""}</div></div>
    <div class="spbar">${Object.entries(S.byType).map(([t, v]) => `<div class="t-${t}" style="width:${(v.done / S.n) * 100}%" title="${SP_NAME[t]} ${v.done}/${v.n}"></div>`).join("")}</div>
    <div class="sp-stats">${Object.entries(S.byType).filter(([, v]) => v.n).map(([t, v]) => `<span class="tchip t-${t}">${SP_NAME[t]} ${v.done}/${v.n}</span>`).join("")}</div>
`;
  const fin = S.items.filter((it) => it.state !== "todo").sort((a, b) => ((a.date || "") < (b.date || "") ? 1 : -1));
  if (fin.length) html += `<details class="sp-done"${UI.spDoneOpen ? " open" : ""}><summary>Đã xong (${fin.length})</summary>${fin.map(spRow).join("")}</details>`;
  el.innerHTML = html;
}

const CAL_NAME = { ...SP_NAME, talk: "Talkshow" };
const shortT = (t, n = 64) => { t = String(t || "").replace(/^\[pewpew\]\s*(reup\s*)?/i, ""); return t.length > n ? t.slice(0, n - 1) + "…" : t; };
const dm = (d) => fmtDate(d).slice(0, -5);
function calEntry(e, cls, extra, key) {
  const name = e.live ? "Live mới" : CAL_NAME[e.type];
  return `<div class="ce t-${e.type}${cls ? " " + cls : ""}"><span class="tchip t-${e.type}">${name}</span> <span class="ct" title="${esc(e.title)}">${esc(shortT(e.title))}</span>${e.date ? ` <span class="muted">(${fmtDate(e.date)})</span>` : ""}${extra || ""}</div>`;
}
function openBtn(g) {
  const id = g && ((g.streams[0] && g.streams[0].id) || (g.md[0] && g.md[0].links[0] && g.md[0].links[0].id));
  return id ? `<button class="small" data-act="open" data-id="${id}">Mở</button>` : "";
}
function renderCal() {
  const el = $("#cal");
  const C = M.cal;
  if (!C) { el.innerHTML = ""; return; }
  let html = `<div class="qhead"><div><b>Lịch đăng</b> <span class="muted">thứ 3 và thứ 5 cho Non-Talkshow, ngày khác đăng talkshow cũ</span></div>
    <div class="small">Đã hẹn đến <b>${weekday(C.lastTaken)} ${fmtDate(C.lastTaken)}</b>${C.newLives.length ? ` · <b>${C.newLives.length}</b> live mới chưa làm` : ""}</div></div>
    <div class="cal-yt small">YouTube: ${ytLine()}${(ST.youtube || {}).lastErr ? ` <span class="bad-t">${esc(ST.youtube.lastErr)}</span>` : ""} <button class="primary" data-act="scanAll"${JOB.state === "running" ? " disabled" : ""}>Quét lại</button> ${(ST.youtube || {}).connected ? "" : (ST.youtube || {}).expired ? `<button class="small primary" data-act="ytReconnect">Kết nối lại YouTube</button>` : `<button class="small" data-act="openSettings">Nối YouTube để tự điền lịch</button>`}</div>
    <div class="cal-legend">${["talk", "non"].map((t) => `<span class="tchip t-${t}">${CAL_NAME[t]}</span>`).join("")}<span class="small muted">Viền liền là đã hẹn hoặc đã đăng, viền đứt là gợi ý.</span></div>
    <div class="cal"><div class="cal-grid">${["T2", "T3", "T4", "T5", "T6", "T7", "CN"].map((w, i) => `<div class="cal-wd${i === 1 || i === 3 ? " slot" : ""}">${w}${i === 1 || i === 3 ? " · Non" : ""}</div>`).join("")}`;
  for (const x of C.days) {
    const cls = ["day", x.past ? "past" : "", x.today ? "today" : "", x.slot ? "slot" : ""];
    let body = "";
    if (x.live) {
      cls.push("live");
      body += calEntry({ type: "talk", live: true, title: gTitle(x.live), date: x.live.date }, "plan");
      if (x.bumped) body += x.bumped.map((e) => calEntry(e, "bumped", x.moveTo ? ` <span class="mv">dời sang ${weekday(x.moveTo)} ${dm(x.moveTo)}</span>` : ` <span class="mv">chưa có ngày trống để dời</span>`)).join("");
      body += `<div class="sa">${openBtn(x.live)}${ytOn() ? "" : `<button class="small primary" data-act="calLive" data-d="${x.date}">${x.bumped ? "Đã chèn và dời xong" : `Đã hẹn giờ ${dm(x.date)}`}</button>`}</div>`;
    } else if (x.items.length) {
      cls.push("taken");
      body += x.items.map((e) => {
        const st = `<span class="chip ok">${x.past || (e.clip && !e.sched) ? "Đã đăng" : "Đã hẹn"}</span>`;
        const undo = e.key ? ` <a class="small" data-act="calUndo" data-k="${esc(e.key)}">Bỏ hẹn</a>` : e.clip && (ST.marks || {})["pub:" + e.clip.id] ? ` <a class="small" data-act="calUndo" data-k="pub:${e.clip.id}">Hoàn tác dời</a>` : "";
        return calEntry(e, "", ` ${st}${undo}`, entKey(e));
      }).join("");
    } else if (x.moveIn) {
      cls.push("plan");
      body += x.moveIn.map((e) => calEntry(e, "plan", ` <span class="mv">dời tới đây</span>`)).join("");
    } else if (x.plan) {
      cls.push("plan");
      const p = x.plan;
      if (p.g) body += calEntry({ type: "talk", title: gTitle(p.g), date: p.g.date }, "plan", "", p.g.date) + `<div class="sa">${openBtn(p.g)}${ytOn() ? "" : `<button class="small" data-act="calSched" data-k="${p.g.date}" data-on="${x.date}">Đã hẹn giờ ${dm(x.date)}</button>`}</div>`;
      else body += calEntry({ type: p.type, title: p.it.title, date: p.it.date }, "plan", "", p.it.key) + `<div class="sa">${openBtn(p.it.g)}${ytOn() ? "" : spStatus(p.it, x.date)}</div>`;
    } else body += `<div class="ce empty muted">${x.past ? "Không có video" : x.slot ? "Hết mục Non-Talkshow" : "Hết talkshow trong hàng đợi"}</div>`;
    const t0 = x.live ? "talk" : x.items[0] ? x.items[0].type : x.moveIn ? "talk" : x.plan ? x.plan.type : "";
    // ngày còn phải làm (gợi ý, live mới, dời tới): tô màu theo số ngày còn lại
    const todo = !x.past && (x.live || x.moveIn || (x.plan && (x.plan.g || (x.plan.it && x.plan.it.state === "todo"))));
    const n = todo ? daysLeft(x.date) : 99;
    if (todo && dueCls(n)) cls.push(dueCls(n));
    html += `<div class="${cls.filter(Boolean).join(" ")}${t0 ? " t-" + t0 : ""}"><div class="dh">${weekday(x.date)} ${dm(x.date)}${x.today ? " · hôm nay" : ""}${todo && n > 0 && n <= 5 ? ` <span class="dleft">${leftTxt(n)}</span>` : ""}</div>${body}</div>`;
  }
  html += `</div></div><div class="small muted note-after">Có live mới thì app xếp nó vào ngày sau buổi live, talkshow đã hẹn ngày đó dời ra ngày trống đầu tiên sau ngày xa nhất đã hẹn. ${(ST.youtube || {}).connected ? "Hẹn giờ trên YouTube Studio xong, bấm Quét lại (hoặc quay lại cửa sổ app) là lịch tự cập nhật, không cần bấm Đã hẹn giờ." : "Chưa nối YouTube thì bấm Đã hẹn giờ sau khi bạn hẹn giờ trên YouTube để app ghi lại."}</div>`;
  el.innerHTML = html;
}

function rowHtml(g, chip) {
  const st = g.state;
  const cls = st === "todo" ? "" : st === "skip" ? " skip" : " done";
  let status = "";
  if (st === "clip") status = g.clips.map((c) => `<a data-act="open" data-id="${c.id}" class="chip ok" title="${esc(c.title)}${g.nightOf ? ` (clip ghi ngày ${fmtDate(g.nightOf)}${g.fuzzy ? `, lệch ${g.fuzzy} ngày so với ngày ${g.approx ? "ước tính" : "live"}` : g.nextDay ? ", giờ Việt Nam là hôm sau" : ", live qua đêm"})` : ""}">${c.onChannel ? "Đã có trên kênh" : `Đã có clip #${c.idx}`}${g.nightOf ? (g.nextDay || g.fuzzy ? ` (${fmtDate(g.nightOf).slice(0, -5)})` : " (đêm trước)") : ""}</a>`).join(" ");
  else if (st === "done") status = `<span class="chip ok">Đã xong</span> <a class="small" data-act="mark" data-d="${g.date}" data-s="">Hoàn tác</a>`;
  else if (st === "skip") status = `<span class="chip nt" title="Bạn bấm Bỏ qua vì buổi này không có talkshow: tính là xong">live-no-talkshow</span> <a class="small" data-act="mark" data-d="${g.date}" data-s="">Hoàn tác</a>`;
  else status = `<button class="small" data-act="mark" data-d="${g.date}" data-s="done">Xong</button><button class="small" data-act="mark" data-d="${g.date}" data-s="skip" title="Không có đoạn talkshow: tính là xong">Bỏ qua</button>`;
  const files = [g.srcFiles.length ? `<span class="chip info">Nguồn ${fmtGB(g.srcBytes)}</span>` : "", g.outFiles.length ? `<span class="chip info">Có thành phẩm</span>` : ""].join("");
  return `<div class="q${cls}${M.next === g ? " is-next" : ""}" data-key="${g.date}" data-kind="talk"${chip ? "" : ` id="d-${g.date}"`}>
    <div class="qd">${chip ? `<span class="tchip t-talk">Talkshow</span>` : ""}<span class="dt">${fmtDate(g.date)}${g.approx ? "?" : ""}</span><span class="wd">${weekday(g.date)}</span>${g.isAnchor ? `<span class="chip">mốc</span>` : ""}${g.approx ? `<span class="small muted">ước tính</span>` : ""}${g.after && g.recent && st === "todo" ? `<span class="small muted">mới live</span>` : ""}</div>
    <div class="qs">${groupLinks(g)}</div>
    <div class="qx">${files}${status}${st === "todo" && !g.isAnchor && !g.after ? `<a class="setanchor small" data-act="setAnchorDate" data-d="${g.date}" title="Bắt đầu hàng đợi từ ngày này">Đặt làm mốc</a>` : ""}${progChips(g.date)}</div>
  </div>`;
}

// ---------- kiểm tra VPN ----------
function renderVpn() {
  const el = $("#vpn");
  if (!el) return;
  const id = M.cfg.vpnRefId;
  const a = (ST.access || {})[id];
  let txt = "VPN: chưa kiểm tra";
  let cls = "";
  if (a) {
    if (a.s === "ok") { txt = `VPN: tải được · ${ago(a.at)}`; cls = "ok"; }
    else if (a.s === "region" || a.s === "unavailable") { txt = `VPN: đang bị chặn · ${ago(a.at)}`; cls = "bad"; }
    else { txt = `VPN: ${(ACCESS[a.s] || ACCESS.error)[1].toLowerCase()} · ${ago(a.at)}`; cls = "warn"; }
  }
  el.innerHTML = `<span class="vpn-st ${cls}" title="${esc(a ? a.msg || "" : "Bấm Kiểm tra VPN để thử đọc video mốc bị chặn theo vùng")}">${txt}</span>${ST.ytdlpFound ? `<button class="small" data-act="checkVpn" ${JOB.state === "running" ? "disabled" : ""} title="Chỉ đọc thông tin video mốc, không tải">Kiểm tra VPN</button>` : ""}`;
}

// ---------- trạng thái lấy dữ liệu ----------
function renderJob() {
  const el = $("#job");
  const sb = $("#scanAll"); if (sb) sb.disabled = JOB.state === "running";
  if (JOB.state === "running") {
    const name = { playlist: "Đang đọc danh sách phát của bạn", channel: "Đang đọc video trên kênh của bạn", streams: "Đang đọc danh sách stream", details: "Đang lấy ngày stream", check: "Đang kiểm tra truy cập (chỉ đọc, không tải)", rescan: "Đang quét lại (chỉ đọc, không tải)" }[JOB.kind] || "Đang chạy";
    el.innerHTML = `${name}… ${JOB.done}${JOB.total ? "/" + JOB.total : ""} <a data-act="cancel">Dừng</a>`;
    el.classList.remove("hidden");
  } else if (JOB.state === "error" || JOB.msg) {
    el.innerHTML = `${esc(JOB.msg || "Có lỗi khi đọc dữ liệu.")} <a data-act="hideJob">Ẩn</a>`;
    el.classList.remove("hidden");
  } else el.classList.add("hidden");
}

// ---------- cài đặt ----------
function renderSettings() {
  const c = M.cfg;
  const th = localStorage.getItem("ppt-theme") || "auto";
  $("#settingsBody").innerHTML = `<div class="kv">
    <label>Giao diện</label><div class="row"><select id="s-theme">${[["auto", "Theo Windows (sáng hoặc tối)"], ["dark", "Luôn tối"], ["light", "Luôn sáng"]].map(([v, n]) => `<option value="${v}"${th === v ? " selected" : ""}>${n}</option>`).join("")}</select><span class="small muted">đổi ngay, không cần bấm Lưu</span></div>
    <label>Thư mục video nguồn</label><div class="row"><input id="s-src" value="${esc(c.srcFolder)}" placeholder="nơi để stream đã tải"><button data-act="pickInput" data-k="s-src">Chọn…</button></div>
    <label>Thư mục thành phẩm</label><div class="row"><input id="s-out" value="${esc(c.outFolder)}" placeholder="nơi để clip đã dựng"><button data-act="pickInput" data-k="s-out">Chọn…</button></div>
    <label>Giới hạn dung lượng (GB)</label><input id="s-budget" type="number" min="1" value="${c.budgetGB}" style="width:110px">
    <label>GB cho mỗi giờ video</label><div class="row"><input id="s-gbh" type="number" min="0" step="0.1" value="${c.gbPerHour}" style="width:110px"><span class="small muted">để ước tính chỗ cần cho stream sắp tải</span></div>
    <label>Video mốc</label><div class="row"><input id="s-anchor" value="${esc(watch(c.anchorId))}"><span class="small muted">hàng đợi bắt đầu từ video này, lùi về trước</span></div>
    <label>Video kiểm tra VPN</label><div class="row"><input id="s-vpn" value="${esc(watch(c.vpnRefId))}"><span class="small muted">một video bị chặn ngoài Việt Nam; tải được video này nghĩa là VPN đang chạy</span></div>
    <label>Danh sách phát của bạn</label><input id="s-pl" value="${esc(c.playlistUrl || SEED.playlistUrl)}">
    <label>Kênh của bạn</label><input id="s-ch" value="${esc(c.channelUrl)}">
    <label>Kênh nguồn</label><textarea id="s-srcs" rows="2">${esc(c.sources.join("\n"))}</textarea>
    <label>Link Google Drive cho người tải</label><div class="row"><input id="s-drive" value="${esc(c.driveUrl || "")}" placeholder="https://drive.google.com/drive/folders/…"><span class="small muted">hiện trên trang web cho người tải bấm mở để tải video lên</span></div>
    <label>yt-dlp.exe</label><div class="row"><input id="s-ytdlp" value="${esc(c.ytdlp)}" placeholder="${esc(ST.ytdlpFound || "chưa tìm thấy")}"><button data-act="pickYtdlp">Chọn…</button></div>
  </div>
  <div class="row" style="margin-top:12px"><button class="primary" data-act="saveSettings">Lưu</button><button data-act="closeSettings">Đóng không lưu</button><span class="small muted">bấm ra ngoài hộp này là tự lưu rồi đóng</span></div>
  <h4>Phiên bản</h4>
  ${updSettings()}
  <h4>Kết nối YouTube (tuỳ chọn, chỉ đọc)</h4>
  ${ytSettings()}
  <h4>Lịch trên web (tuỳ chọn, miễn phí)</h4>
  ${webSettings()}
  <h4>Dữ liệu từ YouTube</h4>
  <div class="data">
    <div>Danh sách phát của bạn: ${ST.myClips ? `${ST.myClips.length} video, cập nhật ${ago(ST.myClipsUpdated)}` : `${SEED.playlist.length} video (dữ liệu có sẵn)`}<br>
      Video trên kênh của bạn: ${ST.myVideos ? `${ST.myVideos.length} video, ${ST.myVideosFromFile ? "từ file dữ liệu" : "cập nhật"} ${ago(ST.myVideosUpdated)}` : "chưa đọc"}<br>
      Stream nguồn: ${M.total} stream, cập nhật ${ago(ST.streamsUpdated)}</div><button class="primary" data-act="scanAll">Quét lại</button>
    <div>Stream chưa có ngày sau mốc: ${M.undated.length}</div><button data-act="refMore">Lấy ngày thêm 40</button>
    <div>File dữ liệu: ${ST.importInfo ? `đã nhập ${ago(ST.importInfo.at)} (${ST.importInfo.streams} stream, ${ST.importInfo.episodes} tập từ kênh khác)` : "chưa nhập"}</div><button data-act="import">Nhập file dữ liệu…</button>
    <div>Stream có ngày ước tính: ${approxIds().length}</div><button data-act="refExact" ${approxIds().length ? "" : "disabled"}>Lấy giờ chính xác cho ${approxIds().length} stream (cần bật VPN)</button>
  </div>
  <p class="small muted">App chỉ đọc tiêu đề, ngày, thời lượng bằng yt-dlp (luôn kèm --skip-download). App không tải video và không xoá tệp. Ngày tính theo giờ Việt Nam. Dữ liệu lưu ở ${esc(ST.dataDir || "")}.</p>`;
}

// Lưu hộp Cài đặt (nút Lưu, hoặc bấm ra ngoài hộp: 0.2.23). Trả về false nếu có ô sai, hộp vẫn mở.
async function saveSettingsForm(auto) {
  const c = settings();
  const anchor = parseId($("#s-anchor").value);
  if (!anchor) { toast("Link video mốc không hợp lệ, chưa lưu.", 4000); return false; }
  const p = {
    srcFolder: $("#s-src").value.trim(), outFolder: $("#s-out").value.trim(),
    budgetGB: Math.max(1, +$("#s-budget").value || 150), gbPerHour: Math.max(0, +$("#s-gbh").value || 0),
    anchorId: anchor, playlistUrl: $("#s-pl").value.trim(), ytdlp: $("#s-ytdlp").value.trim(),
    sources: $("#s-srcs").value.split(/\s+/).map((s) => s.trim()).filter(Boolean),
    channelUrl: $("#s-ch").value.trim(), ppgAdded: true,
  };
  const vpn = parseId($("#s-vpn").value);
  if (!vpn) { toast("Link video kiểm tra VPN không hợp lệ, chưa lưu.", 4000); return false; }
  p.vpnRefId = vpn;
  const drive = $("#s-drive").value.trim();
  if (drive && !/^https:\/\/(drive|docs)\.google\.com\/[^\s"'<>]*$/.test(drive)) { toast("Link Google Drive phải bắt đầu bằng https://drive.google.com/, chưa lưu.", 5000); return false; }
  p.driveUrl = drive;
  // bấm ra ngoài mà không đổi gì: chỉ đóng
  if (auto && Object.keys(p).every((k) => JSON.stringify(p[k]) === JSON.stringify(k === "ppgAdded" ? true : c[k] ?? "")) ) { $("#settings").classList.add("hidden"); return true; }
  const anchorChanged = anchor !== c.anchorId;
  await saveSettings(p); ST = await api("/api/state");
  $("#settings").classList.add("hidden"); toast(auto ? "Đã tự lưu cài đặt." : "Đã lưu."); UI.limit = 60; delete SB.queue;
  await scan(true);
  if (anchorChanged && ST.ytdlpFound && !(ST.streams && ST.streams[anchor] && exactDate(ST.streams[anchor]))) startJob({ kind: "details", ids: [anchor] });
  if (driveChanged(p)) webPushSoon();
  return true;
}
const driveChanged = (p) => !!webOn();
// bấm ra ngoài hộp Cài đặt: tự lưu thay đổi rồi đóng
document.addEventListener("mousedown", (ev) => { if (ev.target && ev.target.id === "settings") saveSettingsForm(true); });

// ---------- Lịch trên web (Cloudflare, tuỳ chọn) ----------
// App đẩy Lịch đăng và mục Cần làm lên trang của bạn; thay đổi bạn làm trên trang (Xong, Bỏ qua,
// Đã hẹn giờ) được app lấy về và ghi như khi bấm trong app. Không gửi mã Google/YouTube lên trang.
// sent: bản lịch đã đẩy lần cuối (bỏ giờ tạo), để chỉ đẩy khi lịch thật sự đổi (gói miễn phí: 1.000 lượt ghi mỗi ngày)
const WEB = { busy: false, timer: 0, keys: new Set(), lastPull: 0, sent: "", sentAt: 0, fail: 0, dl: null };
const webOn = () => !!(ST && ST.web && ST.web.configured);
function webLinks(g) {
  if (!g) return [];
  const out = g.streams.map((s) => ({ id: s.id, label: s.title || s.id, min: Math.round(durSec(s.dur) / 60) || 0 }));
  // alt: bản dự phòng (bản reup khi đã có bản gốc, hoặc link thứ hai trở đi của một tập)
  for (const e of g.md) for (const l of e.links) out.push({ id: l.id, label: `${[e.label, e.guest].filter(Boolean).join(" · ")}${l.label ? ` (${l.label})` : ""}`, min: l.min || mdMinutes(e) || 0, alt: out.length > 0 });
  if (!out.length && g.clips && g.clips[0]) out.push({ id: g.clips[0].id, label: g.clips[0].title || g.clips[0].id, min: 0 });
  return out.slice(0, 8);
}
const webIds = (g) => webLinks(g).map((l) => l.id);
function webSnapshot() {
  const C = M.cal;
  if (!C) return null;
  const keys = new Set();
  const days = C.days.map((x) => {
    const entries = [];
    let kind = "empty", planKey = "";
    if (x.live) {
      kind = "plan";
      entries.push({ t: "talk", name: "Live mới", title: gTitle(x.live), date: x.live.date, st: "Gợi ý", ids: webIds(x.live) });
      for (const e of x.bumped || []) entries.push({ t: e.type, name: CAL_NAME[e.type], title: e.title, date: e.date, st: x.moveTo ? `dời sang ${dm(x.moveTo)}` : "chưa có ngày để dời", ids: e.clip ? [e.clip.id] : webIds(e.g || (e.it && e.it.g)) });
    } else if (x.items.length) {
      kind = "taken";
      for (const e of x.items) entries.push({ t: e.type, name: CAL_NAME[e.type], title: e.title, date: e.date, st: x.past || (e.clip && !e.sched) ? "Đã đăng" : "Đã hẹn", ids: e.clip ? [e.clip.id] : webIds(e.g || (e.it && e.it.g)) });
    } else if (x.moveIn) {
      kind = "plan";
      for (const e of x.moveIn) entries.push({ t: e.type, name: CAL_NAME[e.type], title: e.title, date: e.date, st: "dời tới đây", ids: e.clip ? [e.clip.id] : webIds(e.g || (e.it && e.it.g)) });
    } else if (x.plan) {
      kind = "plan";
      const p = x.plan;
      if (p.g) { entries.push({ t: "talk", name: "Talkshow", title: gTitle(p.g), date: p.g.date, st: "Gợi ý", ids: webIds(p.g) }); planKey = p.g.date; }
      else { entries.push({ t: p.type, name: CAL_NAME[p.type], title: p.it.title, date: p.it.date, st: "Gợi ý", ids: webIds(p.it.g) }); if (p.it.state === "todo") planKey = p.it.key; }
    }
    if (planKey) keys.add(planKey);
    return { d: x.date, slot: !!x.slot, kind, entries, planKey, empty: x.slot ? "Hết mục Non-Talkshow" : "Hết talkshow trong hàng đợi" };
  });
  const need = (M.need || []).slice(0, 120).map((x) => {
    if (x.kind === "non") { const it = x.it; keys.add(it.key); return { t: "non", key: it.key, title: it.title || gTitle(it.g), date: it.date, approx: !!it.approx, links: webLinks(it.g) }; }
    const g = x.g; keys.add(g.date);
    return { t: "talk", key: g.date, title: gTitle(g), date: g.date, approx: !!g.approx, links: webLinks(g) };
  });
  // Cần tải: video chưa làm, xếp theo ngày đăng dự kiến (lịch hiện tại, rồi tiếp tục thứ 3, thứ 5 cho
  // Non-Talkshow, ngày khác cho talkshow), để người tải ở Việt Nam biết tải gì trước.
  const dl = [];
  const gbh = M.cfg.gbPerHour || 2;
  const dlRow = (g, t, name, key, postOn) => {
    const links = webLinks(g);
    const main = links.filter((l) => !l.alt);
    return { key, t, name, title: gTitle(g) || (links[0] && links[0].label) || "", date: g.date || "", postOn, links, gb: Math.round(main.reduce((a, l) => a + (l.min / 60) * gbh, 0) * 10) / 10 };
  };
  for (const r of planRows(80)) dl.push(dlRow(r.g, r.t, r.name, r.key, r.postOn));
  WEB.keys = keys;
  // ba ô theo dõi của các video có trên trang
  const prog = {}, all = ST.prog || {};
  const addP = (k) => { if (k && all[k]) prog[k] = all[k]; };
  for (const x of need) addP(x.key);
  for (const x of dl) addP(x.key);
  // trang web bản cũ (trước bản 7) lưu nguyên lịch công khai, nên chỉ gửi link Drive khi trang đã lên bản 7
  return { v: 1, dl, drive: ((ST.web || {}).remoteVersion || 0) >= 7 ? M.cfg.driveUrl || "" : "", at: Math.floor(Date.now() / 1000), app: ST.appVersion || "", yt: ytOn(), lastTaken: C.lastTaken, counts: { non: M.needNon || 0, talk: M.needTalk || 0 }, days, need, prog };
}
// Ngày đăng dự kiến của các video chưa làm: các ngày gợi ý trên Lịch đăng, rồi kéo dài tiếp theo cùng quy tắc
// (thứ 3, thứ 5 Non-Talkshow, ngày khác talkshow). Dùng cho thẻ Cần tải trên web và màu đếm ngược trong app.
function planRows(max) {
  const C = M.cal, out = [];
  if (!C) return out;
  for (const x of C.days) {
    if (x.past) continue;
    if (x.live) out.push({ g: x.live, t: "talk", name: "Live mới", key: x.live.date, postOn: x.date });
    else if (x.plan && x.plan.g) out.push({ g: x.plan.g, t: "talk", name: "Talkshow", key: x.plan.g.date, postOn: x.date });
    else if (x.plan && x.plan.it && x.plan.it.state === "todo") out.push({ g: x.plan.it.g, t: "non", name: "Non-Talkshow", key: x.plan.it.key, postOn: x.date });
  }
  if (C.rest && C.days.length) {
    const R = C.rest;
    let d = addDays(C.days[C.days.length - 1].date, 1), i = 0, j = 0;
    for (let n = 0; out.length < max && n < 400 && (i < R.specQ.length || j < R.talkQ.length); n++, d = addDays(d, 1)) {
      if (isSlotDay(d)) { const it = R.specQ[i++]; if (it) out.push({ g: it.g, t: "non", name: "Non-Talkshow", key: it.key, postOn: d }); }
      else { const g = R.talkQ[j++]; if (g) out.push({ g, t: "talk", name: "Talkshow", key: g.date, postOn: d }); }
    }
  }
  return out.slice(0, max);
}
// Đếm ngược tới ngày đăng: còn 2 ngày trở xuống đỏ, còn 5 ngày trở xuống vàng
const daysLeft = (d) => Math.round((Date.parse(d + "T00:00:00Z") - Date.parse(vnDate(Math.floor(Date.now() / 1000)) + "T00:00:00Z")) / 86400000);
const dueCls = (n) => (n <= 2 ? "due-red" : n <= 5 ? "due-yellow" : "");
const leftTxt = (n) => (n <= 0 ? "hôm nay" : n === 1 ? "ngày mai" : `còn ${n} ngày`);
function dueChip(key) {
  const d = M.postOn && M.postOn.get(key);
  if (!d) return "";
  const n = daysLeft(d);
  return `<span class="chip due ${dueCls(n)}" title="Ngày đăng dự kiến theo Lịch đăng">Đăng ${weekday(d)} ${dm(d)} · ${leftTxt(n)}</span>`;
}
const OK_DATE = /^\d{4}-\d{2}-\d{2}$/;
// Lấy thay đổi làm từ xa về, ghi vào app, rồi đẩy lịch mới lên trang.
async function webSync(pull = true, force = false) {
  if (!webOn() || WEB.busy) return;
  WEB.busy = true;
  try {
    let applied = 0;
    if (pull) {
      WEB.lastPull = Date.now();
      if (!WEB.keys.size) webSnapshot();
      const r = await api("/api/web/pull", {});
      // trang vừa được tải lên bản mới: biết ngay để gửi link Drive (bản 7 trở lên)
      if (r && r.version && ST.web && r.version !== ST.web.remoteVersion) ST.web = { ...ST.web, remoteVersion: r.version };
      const done = [];
      for (const o of r.ops || []) {
        done.push(o.id);
        if (!WEB.keys.has(o.key) || !["done", "skip", ""].includes(o.s) || (o.on && !OK_DATE.test(o.on))) continue;
        await saveMark(o.key, o.s, o.s === "done" && o.on ? { on: o.on, note: "Từ web" } : null);
        applied++;
      }
      if (done.length) await api("/api/web/ack", { ids: done });
      if (r.dl && typeof r.dl === "object" && JSON.stringify(r.dl) !== JSON.stringify(WEB.dl || {})) { WEB.dl = r.dl; if (!applied) { renderNeed(); renderAfter(); } }
      if (applied) { render(); toast(`Đã ghi ${applied} thay đổi bạn làm trên web.`, 5000); }
    }
    const snap = webSnapshot();
    if (snap) {
      const { at, ...rest } = snap;
      const sig = JSON.stringify(rest);
      // đẩy khi lịch đổi; ngoài ra 6 giờ một lần cho chắc (ví dụ khi trang vừa được tải lên lại)
      if (force || sig !== WEB.sent || Date.now() - WEB.sentAt > 6 * 3600 * 1000) {
        ST.web = await api("/api/web/push", { snap });
        WEB.sent = sig; WEB.sentAt = Date.now();
      }
    }
    WEB.fail = 0;
  } catch (e) {
    WEB.fail++;
    try { ST.web = (await api("/api/state")).web; } catch {}
  } finally {
    WEB.busy = false;
    if (!$("#settings").classList.contains("hidden")) renderSettings();
  }
}
function webPushSoon() {
  if (!webOn()) return;
  clearTimeout(WEB.timer);
  WEB.timer = setTimeout(() => webSync(false), 4000);
}
function webSettings() {
  const w = (ST && ST.web) || {};
  let html = `<div class="ytbox">`;
  if (!w.configured) {
    html += `<div>Lịch trên web: chưa nối</div>
      <div class="row" style="margin-top:6px"><button data-act="webFolder">Mở thư mục tải lên</button><span class="small muted">kéo thả thư mục cloudflare-pages lên Cloudflare Pages (mục 15 trong HUONG-DAN.txt)</span></div>
      <div class="kv" style="margin-top:6px"><label>Địa chỉ trang</label><input id="web-url" placeholder="https://pewpew-lich.pages.dev"></div>
      <div class="row" style="margin-top:6px"><button class="primary" data-act="webSet">Nối trang</button></div>`;
  } else {
    html += `<div>Lịch trên web: <b>${esc(w.url)}</b>${w.lastPush ? `, cập nhật lên web ${ago(w.lastPush)}` : ""}</div>
      ${w.lastErr ? `<div class="small bad-t">${esc(w.lastErr)}</div>` : ""}
      ${w.remoteVersion && w.remoteVersion < w.appWorkerVersion ? `<div class="small warn">Mã trên Cloudflare cũ hơn app: bấm Mở thư mục tải lên, rồi trên Cloudflare Pages bấm Create a new deployment và kéo thả thư mục đó lên lại.</div>` : ""}
      <div class="row" style="margin-top:6px"><button class="primary" data-act="webNow">Cập nhật lên web</button><button data-act="webCopy">Chép link xem</button><button data-act="webOwner">Chép link chủ kênh</button>${w.helperLink ? `<button data-act="webHelper">Chép link người tải</button>` : ""}<button data-act="webFolder">Mở thư mục tải lên</button><button data-act="webOff">Thôi nối</button></div>
      <p class="small muted">Link xem: ai có link đều xem được lịch và mục Cần làm, mở và chép được link video, nhưng không sửa được. Link chủ kênh có mã riêng của bạn: mở một lần trên điện thoại hoặc máy khác là đăng nhập, rồi bấm Xong, Bỏ qua hoặc Đã hẹn giờ ngay trên web. Đừng gửi link chủ kênh cho người khác. Link người tải dành cho người tải video ở Việt Nam: họ thấy thẻ Cần tải và chỉ đánh dấu được Đã tải, Đã làm xong.</p>`;
  }
  html += `<p class="small muted">App gửi lên trang: Lịch đăng và mục Cần làm (tiêu đề, ngày, link video). Không gửi mã Google, YouTube hay thư mục trên máy. Thay đổi làm trên web được ghi vào app khi app mở hoặc khi bấm Quét lại.</p></div>`;
  return html;
}


// ---------- cập nhật bản mới (0.2.23) ----------
// App xem trang Releases trên GitHub (repo chung Friendzoner49/youtube-chat-overlay, thẻ tracker-v…), mỗi ngày tối đa một lần khi mở app, hoặc khi bạn bấm
// Kiểm tra bản mới. Có bản mới thì hỏi bạn trước; đồng ý thì app tải gói, đối chiếu mã SHA-256 GitHub ghi cho gói đó,
// thay tệp của app (dữ liệu của bạn ở thư mục khác, không đụng tới) rồi tự mở lại. Có lỗi thì giữ nguyên bản cũ.
const UPD = { st: null, timer: 0 };
function updLine() {
  const u = UPD.st || {};
  const cur = ST.appVersion || "";
  if (u.state === "downloading") return `Đang tải bản ${esc(u.latest)}… ${u.total ? Math.round(((u.done || 0) / u.total) * 100) + "%" : fmtGB(u.done || 0)}`;
  if (u.state === "installing") return `Đang cài bản ${esc(u.latest)}…`;
  if (u.state === "restarting") return `Đã cài bản ${esc(u.latest)}, app đang mở lại…`;
  if (u.state === "error") return `<span class="bad-t">${esc(u.err || "Cập nhật lỗi")}</span>`;
  if (u.newer) return `Đang dùng ${esc(cur)}. Có bản mới <b>${esc(u.latest)}</b>.`;
  if (u.err) return `Đang dùng ${esc(cur)}. <span class="bad-t">${esc(u.err)}</span>`;
  if (u.checkedAt) return `Đang dùng ${esc(cur)}, là bản mới nhất (kiểm tra ${ago(u.checkedAt)}).`;
  return `Đang dùng ${esc(cur)}.`;
}
function updSettings() {
  const u = UPD.st || {};
  const busy = ["downloading", "installing", "restarting"].includes(u.state);
  return `<div class="ytbox" id="updBox"><div>${updLine()}</div>
    ${u.newer && u.notes ? `<details class="small"><summary>Có gì mới trong ${esc(u.latest)}</summary><pre class="updnotes">${esc(u.notes)}</pre></details>` : ""}
    <div class="row" style="margin-top:6px"><button data-act="updCheck" ${busy ? "disabled" : ""}>Kiểm tra bản mới</button>${u.newer ? `<button class="primary" data-act="updInstall" ${busy ? "disabled" : ""}>Cập nhật lên ${esc(u.latest)}</button>` : ""}</div>
    <p class="small muted">App tự kiểm tra mỗi ngày một lần khi mở. Cập nhật chỉ thay tệp của app, không đụng tới dữ liệu, lịch, kết nối YouTube hay trang web của bạn. Gói tải về được đối chiếu mã SHA-256 trước khi cài.</p></div>`;
}
function renderUpd() {
  const b = $("#updBtn");
  const u = UPD.st || {};
  if (b) {
    const busy = ["downloading", "installing", "restarting"].includes(u.state);
    b.classList.toggle("hidden", !(u.newer || busy));
    b.textContent = busy ? (u.state === "downloading" && u.total ? `Đang tải ${Math.round(((u.done || 0) / u.total) * 100)}%` : "Đang cập nhật…") : `Có bản mới ${u.latest || ""}`;
    b.disabled = busy;
  }
  // chỉ vẽ lại ô Phiên bản, để không xoá những gì bạn đang gõ dở trong Cài đặt
  const box = $("#updBox");
  if (box && !$("#settings").classList.contains("hidden")) box.outerHTML = updSettings();
}
async function updCheck(force, quiet) {
  try { UPD.st = await api("/api/update/check", { force: !!force }); }
  catch (e) { UPD.st = { ...(UPD.st || {}), err: e.message }; if (!quiet) toast(e.message, 5000); }
  renderUpd();
  if (!quiet && UPD.st && !UPD.st.err) toast(UPD.st.newer ? `Có bản mới ${UPD.st.latest}.` : "Bạn đang dùng bản mới nhất.", 4000);
}
async function updInstall() {
  const u = UPD.st || {};
  if (!u.newer) return;
  if (!confirm(`Cập nhật PewPew Tracker lên ${u.latest}?\n\nApp sẽ tải gói khoảng ${fmtGB(u.size || 0)} từ GitHub, kiểm tra mã SHA-256, thay tệp của app rồi tự mở lại. Dữ liệu của bạn giữ nguyên.`)) return;
  try { UPD.st = await api("/api/update/install", {}); } catch (e) { toast(e.message, 6000); return; }
  renderUpd(); updPoll();
}
async function updPoll() {
  clearTimeout(UPD.timer);
  try { UPD.st = await api("/api/update/status"); } catch { /* app đang mở lại */ }
  renderUpd();
  const s = (UPD.st || {}).state;
  if (s === "downloading" || s === "installing" || s === "restarting") UPD.timer = setTimeout(updPoll, 1000);
  else if (s === "error") toast(UPD.st.err || "Cập nhật lỗi, bản cũ vẫn giữ nguyên.", 8000);
}

// ---------- kết nối YouTube (chỉ đọc) ----------
const ytOn = () => !!(ST.youtube || {}).connected;
function ytLine() {
  const y = ST.youtube || {};
  if (y.syncing) return "đang đọc lịch trên YouTube…";
  if (y.connected) return `đã kết nối${y.channel ? ` kênh <b>${esc(y.channel)}</b>` : ""}${y.lastSync ? `, đọc ${ago(y.lastSync)} (${y.count || 0} video, ${y.scheduled || 0} video hẹn giờ)` : ""}`;
  if (y.configured) return "đã có Client ID, chưa kết nối";
  return "chưa kết nối";
}
function ytSettings() {
  const y = ST.youtube || {};
  const form = `<div class="kv"><label>Client ID</label><input id="yt-id" placeholder="….apps.googleusercontent.com">
    <label>Client secret</label><input id="yt-secret" placeholder="GOCSPX-…"></div>
    <div class="row" style="margin-top:6px"><button data-act="ytClient">Lưu Client ID</button>${ST.dialogs ? `<button data-act="ytClientFile">Chọn file client_secret….json</button>` : ""}</div>`;
  let html = `<div class="ytbox"><div>YouTube: ${ytLine()}</div>${y.lastErr ? `<div class="small bad-t">${esc(y.lastErr)}</div>` : ""}`;
  if (!y.configured || UI.ytEdit) html += form;
  if (y.configured && !y.connected) html += `<div class="row" style="margin-top:6px"><button class="primary" data-act="ytConnect">Kết nối YouTube</button>${UI.ytEdit ? "" : `<button data-act="ytEdit">Đổi Client ID</button>`}</div>`;
  if (y.connected) html += `<div class="row" style="margin-top:6px"><button class="primary" data-act="scanAll">Quét lại</button><button data-act="ytDisconnect">Ngắt kết nối</button></div>`;
  html += `<p class="small muted">App chỉ đọc video trên kênh của bạn, kể cả video hẹn giờ, để tự điền lịch đăng. App không đăng, không sửa, không xoá gì trên YouTube. Cách tạo Client ID: mục 13 trong HUONG-DAN.txt.</p></div>`;
  return html;
}
// Hết hạn quyền (7 ngày ở chế độ Testing): tự hiện bảng để bạn xác nhận lại, mỗi lần mở app
function ytExpCheck() {
  const y = (ST && ST.youtube) || {};
  $("#ytExp").classList.toggle("hidden", !(y.expired && !y.connected && !y.syncing && !UI.ytLater && !UI.ytConnecting));
}
// Quét lại: đọc lịch hẹn giờ trên YouTube, điền vào Lịch đăng
async function ytScan(quiet) {
  const pubs = () => new Map((ST.myVideos || []).filter((v) => v.pub).map((v) => [v.id, v.pub]));
  const before = pubs();
  if (!quiet) toast("Đang quét lịch trên YouTube…", 30000);
  ST.youtube = { ...(ST.youtube || {}), syncing: true }; renderCal();
  try { await api("/api/yt/sync", {}); } catch (e) { /* lỗi hiện ở dòng YouTube */ }
  ST = await api("/api/state"); render(); if (!$("#settings").classList.contains("hidden")) renderSettings();
  const y = ST.youtube || {};
  const after = pubs();
  let added = 0, moved = 0;
  for (const [id, d] of after) { if (!before.has(id)) added++; else if (before.get(id) !== d) moved++; }
  if (y.lastErr) toast(y.lastErr, 6000);
  else if (!quiet || added || moved) toast(`Đã quét: ${y.scheduled || 0} video hẹn giờ${added ? `, ${added} video mới hẹn` : ""}${moved ? `, ${moved} video đổi ngày` : ""}${!added && !moved ? ", lịch không đổi" : ""}.`, 5000);
  webSync();
}
// Nút "Quét lại" duy nhất: thư mục trên máy + một lần quét song song ở app (lịch YouTube, live mới,
// danh sách phát, kênh của bạn khi chưa nối YouTube, ngày của live mới, VPN). Chỉ đọc, không tải.
async function scanAll() {
  if (JOB.state === "running") return toast("Đang quét, chờ chút.", 3000);
  const c = settings();
  const pubs = () => new Map((ST.myVideos || []).filter((v) => v.pub).map((v) => [v.id, v.pub]));
  const before = pubs();
  scan(true);
  if (ytOn()) { ST.youtube = { ...ST.youtube, syncing: true }; }
  await startJob({ kind: "rescan", urls: c.sources, playlist: c.playlistUrl || SEED.playlistUrl, channel: c.channelUrl, vpnId: c.vpnRefId }, () => {
    const after = pubs();
    let added = 0, moved = 0;
    for (const [id, d] of after) { if (!before.has(id)) added++; else if (before.get(id) !== d) moved++; }
    if (added || moved) toast(`Lịch đăng: ${added ? `${added} video mới hẹn` : ""}${added && moved ? ", " : ""}${moved ? `${moved} video đổi ngày` : ""}.`, 6000);
    webSync();
  });
}
async function ytWait(maxSec, until) {
  for (let i = 0; i < maxSec / 2; i++) {
    await new Promise((r) => setTimeout(r, 2000));
    ST = await api("/api/state");
    const y = ST.youtube || {};
    if (until(y)) { render(); return y; }
  }
  render();
  return ST.youtube || {};
}

// ---------- vẽ ----------
function render() {
  build();
  M.postOn = new Map(planRows(200).map((r) => [r.key, r.postOn]));
  M.clipKey = new Map();
  for (const g of [...M.list, ...M.afterList]) for (const c of g.clips) M.clipKey.set(c.id, g.date);
  for (const it of M.sp.items) for (const c of it.clips || []) if (!M.clipKey.has(c.id)) M.clipKey.set(c.id, it.key);
  renderUsage();
  renderNext();
  renderVpn();
  renderCal();
  renderNeed();
  renderSpecial();
  renderAfter();
  renderQueue();
  renderJob();
  ytExpCheck();
  if (!$("#settings").classList.contains("hidden")) renderSettings();
  saveView();
}

async function copyText(t) {
  try { await navigator.clipboard.writeText(t); }
  catch { const a = document.createElement("textarea"); a.value = t; document.body.appendChild(a); a.select(); document.execCommand("copy"); a.remove(); }
}

async function saveMark(key, s, extra) {
  ST.marks = ST.marks || {};
  const val = s ? { s, ...(extra || {}) } : null;
  if (val) ST.marks[key] = val; else delete ST.marks[key];
  await api("/api/save", { marks: { [key]: val } });
  if (!WEB.busy) webPushSoon();
}

async function saveSettings(p) {
  ST.settings = Object.assign({}, ST.settings || {}, p);
  await api("/api/save", { settings: p });
}

async function scan(quiet) {
  const c = settings();
  for (const [k, f] of [["src", c.srcFolder], ["out", c.outFolder]]) {
    if (!f) { SCAN[k] = null; continue; }
    try { SCAN[k] = await api("/api/scan", { folder: f }); }
    catch (e) { SCAN[k] = null; if (!quiet) toast(e.message, 4000); }
  }
  render();
}

async function pick(kind) {
  try { return (await api("/api/pick", { kind })).path; } catch (e) { toast(e.message, 4000); return ""; }
}

// Stream chỉ có ngày ước tính (hoặc chưa có ngày) từ file dữ liệu, chưa có giờ thật.
function approxIds() {
  return Object.entries(ST.streams || {}).filter(([, s]) => s.ik !== undefined && !exactDate(s) && (s.ik === "approx" || !s.idate)).map(([id]) => id);
}

async function importData() {
  let body = {};
  if (!ST.dialogs) {
    const p = prompt("Đường dẫn tới file dữ liệu (.json):");
    if (!p) return;
    body = { path: p };
  }
  try {
    const r = await api("/api/import", body);
    if (r.cancelled) return;
    ST = await api("/api/state");
    UI.limit = 60; delete SB.queue;
    render();
    toast(`Đã nhập ${r.streams} stream, ${r.episodes} tập từ kênh khác${r.myVideos ? `, ${r.myVideos} video trên kênh của bạn` : ""}.`, 4000);
  } catch (e) { toast(e.message, 5000); }
}

// Lấy ngày: video mốc (nếu chưa có) + các stream chưa có ngày ngay sau mốc.
function detailIds(n = 40) {
  const ids = [];
  const a = (ST.streams || {})[M.anchorId];
  if (!a || !exactDate(a)) ids.push(M.anchorId);
  for (const id of M.undated) { if (ids.length >= n) break; if (!ids.includes(id)) ids.push(id); }
  return ids;
}

let afterJob = null;
async function startJob(body, then) {
  try {
    await api("/api/refresh", body);
    afterJob = then || null;
    JOB = { state: "running", kind: body.kind, done: 0, total: (body.ids || []).length };
    renderJob(); pollJob();
  } catch (e) { toast(e.message, 5000); }
}
async function pollJob() {
  clearTimeout(pollJob._t);
  JOB = await api("/api/job").catch(() => JOB);
  if (JOB.state === "running") {
    if (JOB.kind === "details" && Date.now() - (pollJob._last || 0) > 8000) { pollJob._last = Date.now(); ST = await api("/api/state"); render(); } else renderJob();
    pollJob._t = setTimeout(pollJob, 1000);
  } else {
    ST = await api("/api/state");
    render();
    const f = afterJob; afterJob = null;
    if (f && JOB.state !== "error") f();
  }
}
function fetchDates() {
  build();
  const ids = detailIds();
  if (ids.length) startJob({ kind: "details", ids }); else toast("Không có stream nào cần lấy ngày.");
}

document.addEventListener("click", async (ev) => {
  const el = ev.target.closest("[data-act]");
  if (!el) return;
  const a = el.dataset.act;
  const c = settings();
  if (a === "open") { try { await api("/api/open", { url: watch(el.dataset.id) }); } catch (e) { toast(e.message); } }
  else if (a === "copy") { await copyText(watch(el.dataset.id)); toast("Đã chép link."); }
  else if (a === "copyDay") {
    const g = M.list.find((x) => x.date === el.dataset.d);
    const ids = [...g.streams.map((s) => s.id), ...g.md.flatMap((e) => e.links.map((l) => l.id))];
    await copyText(ids.map(watch).join("\n")); toast(`Đã chép ${ids.length} link.`);
  }
  else if (a === "mark") {
    await saveMark(el.dataset.d, el.dataset.s);
    render();
    if (el.dataset.s) toast(el.dataset.s === "done" ? `Đã gạch ngày ${fmtDate(el.dataset.d)}.` : `Đã bỏ qua ngày ${fmtDate(el.dataset.d)}: gắn nhãn live-no-talkshow, tính là xong.`);
  }
  else if (a === "setAnchorDate") {
    const g = M.list.find((x) => x.date === el.dataset.d);
    const id = g.streams.length ? g.streams[0].id : g.md[0].links[0].id;
    await saveSettings({ anchorId: id }); UI.limit = 60; delete SB.queue; render(); toast(`Mốc mới: ${fmtDate(g.date)}.`);
  }
  else if (a === "moreRows") { UI.limit += 60; renderQueue(); }
  else if (a === "spMark") {
    const k = el.dataset.k, s2 = el.dataset.s;
    await saveMark(k, s2, s2 === "done" && el.dataset.on ? { on: el.dataset.on } : null);
    render();
    if (s2) toast(s2 === "done" ? "Đã ghi là xong." : "Đã bỏ qua: gắn nhãn live-no-talkshow, tính là xong.");
  }
  else if (a === "calSched") {
    await saveMark(el.dataset.k, "done", { on: el.dataset.on });
    render(); toast(`Đã ghi hẹn giờ ${fmtDate(el.dataset.on)}.`);
  }
  else if (a === "calUndo") { await saveMark(el.dataset.k, ""); render(); toast("Đã bỏ."); }
  else if (a === "calLive") {
    const x = M.cal.days.find((d) => d.date === el.dataset.d);
    if (!x || !x.live) return;
    await saveMark(x.live.date, "done", { on: x.date, note: "Live mới" });
    if (x.bumped && x.moveTo) for (const e of x.bumped) {
      if (e.clip) await saveMark("pub:" + e.clip.id, "pub", { on: x.moveTo });
      else if (e.key) await saveMark(e.key, "done", { ...((ST.marks || {})[e.key] || {}), s: "done", on: x.moveTo });
    }
    render(); toast(x.bumped && x.moveTo ? `Đã ghi: live mới đăng ${dm(x.date)}, talkshow dời sang ${dm(x.moveTo)}.` : `Đã ghi hẹn giờ ${dm(x.date)}.`, 4000);
  }
  else if (a === "ytClient" || a === "ytClientFile") {
    try {
      const r = await api("/api/yt/client", a === "ytClientFile" ? { file: true } : { clientId: $("#yt-id").value, clientSecret: $("#yt-secret").value });
      if (r.cancelled) return;
      UI.ytEdit = false; ST = await api("/api/state"); render(); renderSettings(); toast("Đã lưu Client ID. Bấm Kết nối YouTube.", 4000);
    } catch (e) { toast(e.message, 5000); }
  }
  else if (a === "ytEdit") { UI.ytEdit = true; renderSettings(); }
  else if (a === "ytLater") { UI.ytLater = true; ytExpCheck(); }
  else if (a === "ytConnect" || a === "ytReconnect") {
    UI.ytConnecting = true; ytExpCheck();
    try {
      await api("/api/yt/connect", {});
      toast("Đã mở trang đăng nhập Google trong trình duyệt. Chọn kênh của bạn rồi bấm Cho phép.", 15000);
      const y = await ytWait(300, (y) => y.connected && !y.syncing && y.lastSync);
      if (!$("#settings").classList.contains("hidden")) renderSettings();
      toast(y.connected ? `Đã kết nối YouTube${y.channel ? `, kênh ${y.channel}` : ""}. Đã đọc ${y.count || 0} video, ${y.scheduled || 0} video hẹn giờ.` : "Chưa kết nối được. Bấm Kết nối YouTube để thử lại.", 6000);
    } catch (e) { toast(e.message, 5000); }
    UI.ytConnecting = false; ytExpCheck();
  }
  else if (a === "ytSync" || a === "scanAll") await scanAll();
  else if (a === "selMark") await selMark(el.dataset.s);
  else if (a === "updCheck") await updCheck(true, false);
  else if (a === "updInstall") await updInstall();
  else if (a === "selClear") selClear();
  else if (a === "fold") { const id = el.dataset.id; if (FOLD.has(id)) FOLD.delete(id); else FOLD.add(id); localStorage.setItem("ppt-fold", JSON.stringify([...FOLD])); KB.idx = -1; renderLists(); }
  else if (a === "ytDisconnect") {
    await api("/api/yt/disconnect", {}); ST = await api("/api/state"); render(); renderSettings(); toast("Đã ngắt kết nối YouTube.");
  }
  else if (a === "spMore") { UI.spLimit += 20; renderSpecial(); }
  else if (a === "tab") setTab(el.dataset.tab);
  else if (a === "ttPickDir" || a === "ttChangeDir") {
    if (a === "ttChangeDir") { TT.st = { ok: false }; renderTT(); return; }
    const p = await pick("tt"); if (p) $("#tt-dir").value = p;
  }
  else if (a === "ttSaveDir") { await saveSettings({ ttDir: $("#tt-dir").value.trim() }); await ttLoad(); if (TT.st.ok) toast("Đã nối với skill timeline."); }
  else if (a === "ttUse") { UI.ttLink = watch(el.dataset.id); renderTT(); }
  else if (a === "ttSrt") {
    const id = ttId(UI.ttLink); if (!id) return;
    const p = await pick("srt"); if (!p) return;
    try { const r = await api("/api/tt/srt", { id, src: p }); toast(r.replaced ? "Đã thay file .srt (bản cũ đổi tên thành .cu)." : "Đã chép file .srt vào thư mục vao.", 4000); await ttLoad(); } catch (e) { toast(e.message, 5000); }
  }
  else if (a === "ttOpen") {
    const id = el.dataset.id || ttId(UI.ttLink); if (!id) return;
    try { await api("/api/tt/open", { id }); toast("Đã mở Claude Code ở cửa sổ riêng, đã gõ sẵn yêu cầu cho video này.", 5000); TT.view = id; setTimeout(ttLoad, 4000); } catch (e) { toast(e.message, 6000); }
  }
  else if (a === "ttView") ttView(el.dataset.id);
  else if (a === "ttCopy") {
    const r = TT.read || {}, m = { "s-title": r.saved && r.saved.title, "s-tl": r.saved && r.saved.timeline, "d-titles": r.draft && r.draft.titles, "d-tl": r.draft && r.draft.timeline, "d-md": r.draft && r.draft.md };
    const t = (m[el.dataset.k] || "").trim(); if (t) { await copyText(t); toast("Đã chép."); }
  }
  else if (a === "prog") { try { await saveProg(el.dataset.k, el.dataset.f); } catch (e) { toast(e.message, 4000); } }
  else if (a === "orderReset") { if (confirm("Bỏ thứ tự bạn đã kéo thả, quay về thứ tự gốc?")) { await saveSettings({ order: null }); render(); if (!WEB.busy) webPushSoon(); toast("Đã về thứ tự gốc."); } }
  else if (a === "needMore") { UI.needLimit += 20; renderNeed(); }
  else if (a === "webFolder") { try { const r = await api("/api/web/folder", {}); toast(ST.dialogs ? "Đã mở thư mục cloudflare-pages. Kéo thả cả thư mục này lên Cloudflare Pages." : "Thư mục: " + r.path, 6000); } catch (e) { toast(e.message, 6000); } }
  else if (a === "webSet") {
    const u = $("#web-url").value.trim();
    if (!u) return toast("Dán địa chỉ trang workers.dev của bạn vào ô trước.");
    toast("Đang nối trang…", 20000);
    try { ST.web = await api("/api/web/set", { url: u }); toast("Đã nối Lịch trên web.", 4000); WEB.sent = ""; await webSync(false, true); } catch (e) { toast(e.message, 8000); }
    renderSettings();
  }
  else if (a === "webNow") { toast("Đang cập nhật lên web…", 20000); await webSync(true, true); toast((ST.web || {}).lastErr ? ST.web.lastErr : "Đã cập nhật lên web.", 5000); }
  else if (a === "webCopy") { await copyText(ST.web.url); toast("Đã chép link xem."); }
  else if (a === "webHelper") { await copyText(ST.web.helperLink); toast("Đã chép link người tải. Gửi link này cho người tải video ở Việt Nam.", 5000); }
  else if (a === "webOwner") { await copyText(ST.web.ownerLink); toast("Đã chép link chủ kênh. Đừng gửi link này cho người khác.", 5000); }
  else if (a === "webOff") { if (confirm("Thôi nối Lịch trên web? Trang trên Cloudflare vẫn giữ lịch cũ.")) { ST.web = await api("/api/web/off", {}); renderSettings(); } }
  else if (a === "checkVpn") startJob({ kind: "check", ids: [c.vpnRefId] }, () => { const r = (ST.access || {})[c.vpnRefId]; toast(JOB.msg || (r && r.s === "ok" ? "VPN đang chạy." : "Chưa tải được video mốc."), 5000); });
  else if (a === "checkOne") startJob({ kind: "check", ids: [el.dataset.id] }, () => toast(JOB.msg || "Đã kiểm tra.", 5000));
  else if (a === "reveal") { await api("/api/reveal", { path: el.dataset.p }).catch(() => {}); }
  else if (a === "pick") {
    const p = await pick(el.dataset.k === "srcFolder" ? "src" : "out");
    if (p) { await saveSettings({ [el.dataset.k]: p }); await scan(); }
  }
  else if (a === "pickInput") { const p = await pick(el.dataset.k === "s-src" ? "src" : "out"); if (p) $("#" + el.dataset.k).value = p; }
  else if (a === "pickYtdlp") { const p = await pick("ytdlp"); if (p) $("#s-ytdlp").value = p; }
  else if (a === "openSettings") { $("#settings").classList.remove("hidden"); renderSettings(); }
  else if (a === "closeSettings") { $("#settings").classList.add("hidden"); }
  else if (a === "saveSettings") await saveSettingsForm();
  else if (a === "refPlaylist") startJob({ kind: "playlist", url: c.playlistUrl || SEED.playlistUrl });
  else if (a === "refChannel") startJob({ kind: "channel", url: c.channelUrl });
  else if (a === "afterAll") { UI.afterAll = !UI.afterAll; renderAfter(); }
  else if (a === "afterMore") { UI.afterLimit += 60; renderAfter(); }
  else if (a === "afterExact") { const ids = [...M.afterUndated, ...M.afterList.flatMap((g) => g.streams.filter((s) => s.approx).map((s) => s.id))]; if (ids.length) startJob({ kind: "details", ids }); }
  else if (a === "refAll") startJob({ kind: "streams", urls: c.sources }, fetchDates);
  else if (a === "refMore" || a === "refAnchor") fetchDates();
  else if (a === "import") await importData();
  else if (a === "refExact") { const ids = approxIds(); if (ids.length) startJob({ kind: "details", ids }); }
  else if (a === "cancel") { afterJob = null; await api("/api/cancel", {}); }
  else if (a === "hideJob") { JOB = { state: "idle" }; renderJob(); }
});

document.addEventListener("toggle", (ev) => { if (ev.target.classList && ev.target.classList.contains("sp-done")) UI.spDoneOpen = ev.target.open; }, true);

document.addEventListener("change", (ev) => { if (ev.target.id === "s-theme") { localStorage.setItem("ppt-theme", ev.target.value); applyTheme(); } });
// ô tìm kiếm
$("#q").addEventListener("input", (ev) => { clearTimeout(qTimer); qTimer = setTimeout(() => setQuery(ev.target.value), 150); });
// phím tắt
let lastInput = Date.now(), blurAt = 0;
for (const e of ["keydown", "mousedown", "wheel", "touchstart"]) document.addEventListener(e, () => { lastInput = Date.now(); }, { passive: true, capture: true });
window.addEventListener("blur", () => { blurAt = Date.now(); });
window.addEventListener("focus", () => { blurAt = 0; lastInput = Date.now(); });
document.addEventListener("keydown", (ev) => {
  const k = ev.key, ctrl = ev.ctrlKey || ev.metaKey;
  const inField = ev.target.closest && ev.target.closest("input, textarea, select");
  const overlay = !$("#settings").classList.contains("hidden") || !$("#ytExp").classList.contains("hidden");
  if ((ctrl && (k === "r" || k === "R")) || k === "F5") { ev.preventDefault(); if (!overlay && ST) scanAll(); return; }
  if (ctrl && (k === "f" || k === "F")) { ev.preventDefault(); if (!overlay) { $("#q").focus(); $("#q").select(); } return; }
  if (k === "Escape" && ev.target.id === "q") { ev.target.value = ""; setQuery(""); ev.target.blur(); return; }
  if (inField || overlay || ctrl || ev.altKey || !M || UI.tab === "tt") return;
  if (k === "ArrowDown" || k === "ArrowUp") { ev.preventDefault(); KB.move(k === "ArrowDown" ? 1 : -1, ev.shiftKey); return; }
  if (k === "Escape") { if (SEL.size) return selClear(); KB.idx = -1; KB.apply(); return; }
  if (k === "Enter" && SEL.size && !(ev.target.closest && ev.target.closest("button, a"))) { ev.preventDefault(); selMark("done"); return; }
  if (k === "Enter" && KB.idx >= 0 && !(ev.target.closest && ev.target.closest("button, a"))) {
    const r = KB.rows()[KB.idx];
    const b = r && r.querySelector('button[data-s="done"]');
    if (b) { ev.preventDefault(); b.click(); }
  }
});
$("#q").addEventListener("keydown", (ev) => { if (ev.key === "Enter" || ev.key === "ArrowDown") { ev.preventDefault(); ev.target.blur(); KB.idx = -1; KB.move(1); } });
// nhịp kiểm tra web: đang dùng 20 giây; thu nhỏ hoặc rời app quá 2 phút, hay để yên 10 phút: 60 giây; để yên 1 giờ hoặc cửa sổ bị ẩn: 2 phút
function webGap() {
  const idle = Date.now() - lastInput;
  let g = 20000;
  if ((blurAt && Date.now() - blurAt > 120000) || idle > 600000) g = 60000;
  if (document.hidden || idle > 3600000) g = 120000;
  return Math.max(g, Math.min(120000, 20000 * (1 + WEB.fail)));
}
// lưu khung hình đã vẽ để lần mở sau hiện ngay
let viewTimer = 0;
function saveView() { if (viewTimer) return; viewTimer = setTimeout(() => { viewTimer = 0; if (UI.q) return saveView(); try {
    // chỉ giữ 12 dòng đầu mỗi khung cuộn cho nhẹ
    const c = $(".main").cloneNode(true);
    for (const box of c.querySelectorAll(".sbox")) while (box.children.length > 12) box.lastElementChild.remove();
    for (const r of c.querySelectorAll(".q.sel")) r.classList.remove("sel");
    localStorage.setItem("ppt-view", c.innerHTML);
  } catch {} }, 2000); }

let lastFocusScan = 0;
let lastFocusYt = 0;
window.addEventListener("focus", () => {
  if (webOn() && Date.now() - WEB.lastPull > 10000) webSync();
  if (ST && Date.now() - lastFocusScan > 15000) { lastFocusScan = Date.now(); scan(true); }
  // quay lại app sau khi hẹn giờ trên YouTube Studio: tự quét lại (tối đa 1 lần mỗi 2 phút)
  const y = ST && ST.youtube;
  if (y && y.connected && !y.syncing && Date.now() - lastFocusYt > 120000 && Date.now() / 1000 - (y.lastSync || 0) > 120) { lastFocusYt = Date.now(); ytScan(true); }
});

// ---------- Tab Timeline & tiêu đề (0.2.22) ----------
// Làm việc với skill timeline-tieude-pewpew đã cài trên máy: nhập link, chọn .srt, mở Claude Code ở cửa sổ riêng,
// app theo dõi tệp trong thư mục cài và secondbrain để hiện tình trạng và kết quả. App không chạy AI.
const TT = { st: null, view: null, timer: 0 };
const ttId = (s) => { s = String(s || "").trim(); if (/^[A-Za-z0-9_-]{11}$/.test(s)) return s; const m = s.match(/(?:v=|youtu\.be\/|\/shorts\/|\/live\/|\/embed\/)([A-Za-z0-9_-]{11})/); return m ? m[1] : ""; };
function setTab(t) {
  UI.tab = t === "tt" ? "tt" : "main";
  localStorage.setItem("ppt-tab", UI.tab);
  $(".main").classList.toggle("hidden", UI.tab === "tt");
  $("#tt").classList.toggle("hidden", UI.tab !== "tt");
  $("#q").classList.toggle("hidden", UI.tab === "tt");
  for (const b of document.querySelectorAll("[data-act=tab]")) b.classList.toggle("on", b.dataset.tab === UI.tab);
  clearInterval(TT.timer);
  if (UI.tab === "tt") { renderTT(); ttLoad(); TT.timer = setInterval(() => { if (!document.hidden) ttLoad(); }, 8000); }
}
async function ttLoad() {
  try { TT.st = await api("/api/tt/status"); } catch (e) { TT.st = { ok: false, err: e.message }; }
  ttAutoTick();
  if (UI.tab === "tt") { renderTT(); if (TT.view) ttView(TT.view, true); }
}
// Video đã lưu bản chốt vào secondbrain: tự đánh dấu Tiêu đề và Timeline cho dòng của video đó (nếu app nhận ra video)
async function ttAutoTick() {
  if (!TT.st || !TT.st.ok || !M || !M.clipKey) return;
  const ch = {};
  for (const v of TT.st.videos || []) {
    if (!v.saved) continue;
    const k = M.clipKey.get(v.id); if (!k) continue;
    const p = progOf(k); if (p.ti && p.tl) continue;
    ch[k] = { ...p, ti: 1, tl: 1 };
  }
  if (!Object.keys(ch).length) return;
  ST.prog = Object.assign(ST.prog || {}, ch);
  try { await api("/api/save", { prog: ch }); } catch {}
  if (!WEB.busy) webPushSoon();
  if (UI.tab !== "tt") renderLists();
}
function ttState(v) {
  if (!v) return "";
  if (v.saved) return `<span class="chip ok">Đã lưu ${dm(v.saved)}</span>`;
  if (v.draft) return `<span class="chip info">Có bản nháp, chờ bạn chọn tiêu đề</span>`;
  if (v.work) return `<span class="chip warn">Đang làm</span>`;
  return v.srt ? `<span class="chip">Có .srt, chưa làm</span>` : "";
}
function renderTT() {
  const el = $("#tt"), S = TT.st;
  if (!S) { el.innerHTML = `<section class="card"><p class="muted">Đang đọc…</p></section>`; return; }
  const dir = (ST.settings || {}).ttDir || "";
  let h = `<section class="card tt"><div class="qhead"><div><b>Timeline, nội dung chính, tiêu đề</b> <span class="muted">Claude Code làm trong cửa sổ riêng, app theo dõi kết quả.</span></div></div>`;
  if (!S.ok) {
    h += `<p>Chọn thư mục đã cài skill (thư mục có MO-CLAUDE.bat, ví dụ K:\\TimelinePewPew).</p>
      <div class="row"><input id="tt-dir" value="${esc(dir)}" placeholder="K:\\TimelinePewPew" style="flex:1"><button data-act="ttPickDir">Chọn…</button><button class="primary" data-act="ttSaveDir">Lưu</button></div>
      ${S.err && dir ? `<p class="small bad-t">${esc(S.err)}</p>` : ""}<p class="small muted">Chưa cài skill: xem mục 23 trong HUONG-DAN.</p></section>`;
    el.innerHTML = h; return;
  }
  const raw = UI.ttLink || "", id = ttId(raw), v = id && (S.videos || []).find((x) => x.id === id);
  h += `<div class="row tt-go"><input id="tt-link" value="${esc(raw)}" placeholder="Dán link video hoặc mã 11 ký tự" style="flex:1" autocomplete="off" spellcheck="false">
      <button data-act="ttSrt" ${id ? "" : "disabled"}>Chọn file .srt</button><button class="primary" data-act="ttOpen" ${id && S.claude ? "" : "disabled"}>Mở Claude Code</button></div>
    <div class="small muted tt-hint">${!raw ? "Có file .srt thì chọn trước, không có thì Claude lấy phụ đề YouTube." : !id ? `<span class="bad-t">Không nhận ra mã video trong link.</span>` : `Mã ${id} · ${v && v.srt ? `dùng file ${esc(v.srt)}` : "chưa có .srt, Claude sẽ lấy phụ đề YouTube"} ${ttState(v)}`}</div>`;
  if (!S.claude) h += `<p class="small bad-t">Chưa thấy Claude Code trên máy. Xem mục 23 trong HUONG-DAN.</p>`;
  if (!S.sbOk) h += `<p class="small bad-t">Không thấy thư mục production trong secondbrain${S.secondbrain ? ` (${esc(S.secondbrain)})` : ""}: Claude sẽ không lưu được bản chốt.</p>`;
  const vids = (S.videos || []).filter((x) => x.work || x.saved).sort((a, b) => ((b.saved || "") + (b.mtime || 0) > (a.saved || "") + (a.mtime || 0) ? 1 : -1));
  const clipT = new Map((M && M.clips || []).map((c) => [c.id, c.title]));
  if (vids.length) h += `<h3>Đã làm và đang làm</h3><div class="tt-list">${vids.slice(0, 40).map((x) => `<div class="tt-row${TT.view === x.id ? " on" : ""}"><div class="tt-t" title="${esc(x.id)}">${esc(shortT(x.title || clipT.get(x.id) || x.id, 80))}</div>${ttState(x)}<button class="small" data-act="ttView" data-id="${x.id}">Xem</button><button class="small" data-act="ttOpen" data-id="${x.id}" ${S.claude ? "" : "disabled"}>Mở Claude Code</button></div>`).join("")}</div>`;
  const known = new Set((S.videos || []).filter((x) => x.work || x.saved).map((x) => x.id));
  const recent = (M && M.clips || []).filter((c) => !known.has(c.id)).map((c) => ({ c, d: c.pub || (c.ts ? vnDate(c.ts) : "") || c.date || "" })).sort((a, b) => (a.d < b.d ? 1 : -1)).slice(0, 8);
  if (recent.length) h += `<h3>Video gần đây trên kênh, chưa làm</h3><div class="tt-list">${recent.map(({ c, d }) => `<div class="tt-row"><div class="tt-t">${esc(shortT(c.title, 80))}</div><span class="small muted">${d ? dm(d) : ""}</span><button class="small" data-act="ttUse" data-id="${c.id}">Chọn</button></div>`).join("")}</div>`;
  h += `<div id="tt-view"></div><p class="small muted">Skill: ${esc(S.dir)} · <a data-act="ttChangeDir">Đổi thư mục</a></p></section>`;
  const keep = document.activeElement && document.activeElement.id === "tt-link" ? [document.activeElement.selectionStart] : null;
  const vw = $("#tt-view") ? $("#tt-view").innerHTML : "";
  el.innerHTML = h;
  if (vw) $("#tt-view").innerHTML = vw;
  if (keep) { const i = $("#tt-link"); i.focus(); try { i.setSelectionRange(keep[0], keep[0]); } catch {} }
}
async function ttView(id, quiet) {
  TT.view = id;
  let r;
  try { r = await api("/api/tt/read", { id }); } catch (e) { if (!quiet) toast(e.message, 4000); return; }
  TT.read = r;
  const box = (label, text, k) => text ? `<div class="tt-box"><div class="tt-bh"><b>${label}</b><button class="small" data-act="ttCopy" data-k="${k}">Chép</button></div><pre>${esc(text.trim())}</pre></div>` : "";
  let h = `<h3>${esc(shortT(r.title || id, 90))}</h3>`;
  if (r.saved) h += `<p class="small muted">Bản chốt đã lưu vào secondbrain ngày ${fmtDate(r.saved.date)}. <a data-act="reveal" data-p="${esc(r.saved.path + "\\tieu-de.txt")}">Mở thư mục</a></p>` + box("Tiêu đề", r.saved.title, "s-title") + box("Timeline (dán vào mô tả YouTube)", r.saved.timeline, "s-tl");
  else if (r.draft.md || r.draft.timeline) h += `<p class="small muted">Bản nháp: trả lời trong cửa sổ Claude Code số tiêu đề bạn chọn, hoặc điều muốn sửa.</p>` + box("3 tiêu đề", r.draft.titles, "d-titles") + box("Timeline", r.draft.timeline, "d-tl") + box("Bản nháp đầy đủ", r.draft.md, "d-md");
  else h += `<p class="small muted">Chưa có bản nháp. Claude đang lấy bản chép lời hoặc chưa bắt đầu.</p>`;
  if ($("#tt-view")) $("#tt-view").innerHTML = h;
  for (const e of document.querySelectorAll(".tt-row")) e.classList.toggle("on", !!e.querySelector(`[data-act=ttView][data-id="${id}"]`));
}
document.addEventListener("input", (ev) => {
  if (ev.target.id !== "tt-link") return;
  UI.ttLink = ev.target.value;
  clearTimeout(TT.inT); TT.inT = setTimeout(renderTT, 250);
});
(async function init() {
  // mở app: hiện ngay khung hình lần trước (mờ, chưa bấm được) trong lúc đọc dữ liệu
  try { const v = localStorage.getItem("ppt-view"); if (v) { $(".main").innerHTML = v; document.body.classList.add("booting"); } } catch {}
  try {
    [SEED, ST] = await Promise.all([api("/api/seed"), api("/api/state")]);
    JOB = await api("/api/job");
    render();
    document.body.classList.remove("booting");
    if (localStorage.getItem("ppt-tab") === "tt") setTab("tt");
    setTimeout(() => { if (!TT.st && (ST.settings || {}).ttDir) ttLoad(); }, 2500);
    lastFocusScan = Date.now();
    // việc chạy ngầm sau khi đã hiện lịch: đếm thư mục, kéo thay đổi từ web
    setTimeout(() => scan(true), 300);
    if (JOB.state === "running") pollJob();
    if ((ST.youtube || {}).syncing) ytWait(120, (y) => !y.syncing);
    setTimeout(() => webSync(), 1500);
    // 0.2.23: kiểm tra bản mới trên GitHub (mỗi ngày tối đa một lần, app tự nhớ lần kiểm tra trước)
    setTimeout(async () => { await updCheck(false, true); if ((UPD.st || {}).state && UPD.st.state !== "idle" && UPD.st.state !== "error") updPoll(); }, 4000);
    // Gần thời gian thực: khi app đang chạy, kéo thay đổi từ web và đẩy lịch nếu lịch đổi, nhịp theo webGap()
    setInterval(() => { if (Date.now() - WEB.lastPull > webGap() - 1000) webSync(); }, 5000);
  } catch (e) {
    document.body.innerHTML = `<div class="empty">Không mở được dữ liệu: ${esc(e.message)}</div>`;
  }
})();
