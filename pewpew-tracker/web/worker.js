// PewPew Tracker – Lịch trên web. Tệp _worker.js cho Cloudflare Pages (gói miễn phí, kéo thả trong trang quản lý).
// Cần một KV namespace gắn vào dự án Pages với tên biến LICH, rồi tải lên lại một lần để có hiệu lực.
// Ai có link đều XEM được lịch, mục Cần làm và thẻ Cần tải. Người có mã chủ (app trên máy tạo ra) ghi được
// Xong, Bỏ qua, Đã hẹn giờ. Người có link người tải chỉ ghi được Đã tải, Bỏ qua, Đã làm ở thẻ Cần tải.
// Trang này không lưu mật khẩu Google hay YouTube, chỉ lưu lịch do app gửi lên.
// v7 (app 0.2.23): link Google Drive để người tải tải video lên; chỉ người có link người tải hoặc chủ kênh đọc được.
const WORKER_VERSION = 7;
const MAX_BODY = 1_500_000;

const json = (v, status = 200) =>
  new Response(JSON.stringify(v), { status, headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" } });

async function sha256(s) {
  const b = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
}
function bearer(req) {
  const h = req.headers.get("authorization") || "";
  return h.startsWith("Bearer ") ? h.slice(7).trim() : "";
}
async function role(req, env) {
  const k = bearer(req);
  if (k.length < 32 || k.length > 200) return "";
  const h = await sha256(k);
  // đọc ít nhất có thể (gói miễn phí: 100.000 lượt đọc KV mỗi ngày)
  const own = await env.LICH.get("keyhash");
  if (own && own === h) return "owner";
  const help = await env.LICH.get("helperhash");
  return help && help === h ? "helper" : "";
}
async function readBody(req) {
  const t = await req.text();
  if (t.length > MAX_BODY) throw new Error("quá lớn");
  return t ? JSON.parse(t) : {};
}
async function getOps(env) {
  return (await env.LICH.get("ops", "json")) || [];
}
const DATE = /^\d{4}-\d{2}-\d{2}$/;
const KEY = /^[\w:.\-]{1,80}$/;
const DRIVE = /^https:\/\/(drive|docs)\.google\.com\/[^\s"'<>]{1,400}$/;

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    const p = url.pathname;
    if (!env.LICH) return new Response("Chưa gắn KV namespace tên biến LICH, hoặc gắn rồi nhưng chưa tải lên lại (xem HUONG-DAN mục 15).", { status: 500 });
    try {
      if (req.method === "GET" && (p === "/" || p === "/index.html"))
        return new Response(PAGE, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-store", "x-frame-options": "DENY", "referrer-policy": "no-referrer" } });
      if (req.method === "GET" && p === "/api/state") {
        const [state, ops, dl] = await Promise.all([env.LICH.get("state", "json"), getOps(env), env.LICH.get("dl", "json")]);
        return json({ version: WORKER_VERSION, state, ops: ops.map(({ id, key, s, on, title, at }) => ({ id, key, s, on, title, at })), dl: dl || {} });
      }
      // Trang tự kiểm tra vài giây một lần: chỉ đọc dấu thời gian lịch, thay đổi chờ máy nhà và trạng thái tải.
      // Lịch đầy đủ chỉ tải lại khi dấu thời gian đổi.
      if (req.method === "GET" && p === "/api/live") {
        const [stamp, ops, dl] = await Promise.all([env.LICH.get("stamp"), getOps(env), env.LICH.get("dl", "json")]);
        return json({ version: WORKER_VERSION, stamp: +stamp || 0, ops: ops.map(({ id, key, s, on, title, at }) => ({ id, key, s, on, title, at })), dl: dl || {} });
      }
      if (req.method !== "POST" && !(req.method === "GET" && p === "/api/ops")) return json({ error: "không có" }, 404);

      // App trên máy nhận chủ trang lần đầu (chỉ được một lần; muốn đổi thì xoá mục keyhash trong KV).
      if (p === "/api/claim") {
        const k = bearer(req);
        if (k.length < 32 || k.length > 200) return json({ error: "mã không hợp lệ" }, 400);
        const h = await sha256(k);
        const cur = await env.LICH.get("keyhash");
        if (cur && cur !== h) return json({ error: "Trang này đã được một app khác nhận làm chủ." }, 403);
        if (!cur) await env.LICH.put("keyhash", h);
        return json({ ok: true, version: WORKER_VERSION });
      }
      const who = await role(req, env);
      if (!who) return json({ error: "Sai mã, hoặc link đã cũ." }, 403);
      if (p === "/api/check") return json({ ok: true, role: who, version: WORKER_VERSION });
      if (p === "/api/drive") return json({ drive: (await env.LICH.get("drive")) || "" });
      if (p === "/api/dl") {
        // người tải hoặc chủ kênh: "" (hoàn tác, chưa làm), "tai" (đã tải), "bo" (bỏ qua), "xong" (đã làm)
        const b = await readBody(req);
        if (!KEY.test(String(b.key || "")) || !["", "tai", "bo", "xong"].includes(b.s)) return json({ error: "thay đổi không hợp lệ" }, 400);
        const dl = (await env.LICH.get("dl", "json")) || {};
        if (b.s) dl[b.key] = { s: b.s, at: Math.floor(Date.now() / 1000), by: who };
        else delete dl[b.key];
        const ks = Object.keys(dl);
        if (ks.length > 1500) ks.sort((a, c) => dl[a].at - dl[c].at).slice(0, ks.length - 1500).forEach((k) => delete dl[k]);
        await env.LICH.put("dl", JSON.stringify(dl));
        return json({ ok: true, dl });
      }
      if (who !== "owner") return json({ error: "Link người tải chỉ ghi được Đã tải, Bỏ qua, Đã làm." }, 403);
      // app trên máy kéo cả trạng thái người tải đánh dấu, để chủ kênh theo dõi trong app
      if (p === "/api/ops") { const [ops, dl] = await Promise.all([getOps(env), env.LICH.get("dl", "json")]); return json({ ops, dl: dl || {}, version: WORKER_VERSION }); }
      const b = await readBody(req);
      if (p === "/api/push") {
        if (!b || typeof b !== "object" || !Array.isArray(b.days) || !Array.isArray(b.need)) return json({ error: "dữ liệu lịch không hợp lệ" }, 400);
        if (/^[0-9a-f]{64}$/.test(String(b.helperHash || "")) && (await env.LICH.get("helperhash")) !== b.helperHash) await env.LICH.put("helperhash", b.helperHash);
        delete b.helperHash;
        // link Drive không nằm trong lịch công khai: giữ riêng, chỉ trả cho người tải và chủ kênh
        const drive = DRIVE.test(String(b.drive || "")) ? b.drive : "";
        if (((await env.LICH.get("drive")) || "") !== drive) { if (drive) await env.LICH.put("drive", drive); else await env.LICH.delete("drive"); }
        delete b.drive;
        b.pushedAt = Math.floor(Date.now() / 1000);
        await env.LICH.put("state", JSON.stringify(b));
        await env.LICH.put("stamp", String(b.pushedAt));
        return json({ ok: true, version: WORKER_VERSION });
      }
      if (p === "/api/op") {
        let ops = await getOps(env);
        if (b.cancel) ops = ops.filter((o) => o.id !== b.cancel);
        else {
          if (!KEY.test(String(b.key || "")) || !["done", "skip", ""].includes(b.s) || (b.on && !DATE.test(b.on))) return json({ error: "thay đổi không hợp lệ" }, 400);
          if (ops.length >= 300) return json({ error: "Có quá nhiều thay đổi chưa về máy nhà." }, 400);
          ops = ops.filter((o) => o.key !== b.key);
          ops.push({ id: Date.now() * 1000 + Math.floor(Math.random() * 1000), key: b.key, s: b.s, on: b.on || "", title: String(b.title || "").slice(0, 200), at: Math.floor(Date.now() / 1000) });
        }
        await env.LICH.put("ops", JSON.stringify(ops));
        return json({ ok: true, ops });
      }
      if (p === "/api/ack") {
        const ids = new Set(Array.isArray(b.ids) ? b.ids : []);
        const ops = (await getOps(env)).filter((o) => !ids.has(o.id));
        await env.LICH.put("ops", JSON.stringify(ops));
        return json({ ok: true, left: ops.length });
      }
      return json({ error: "không có" }, 404);
    } catch (e) {
      return json({ error: String((e && e.message) || e).slice(0, 200) }, 400);
    }
  },
};

const PAGE = `<!doctype html>
<html lang="vi"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex"><title>Lịch đăng PewPew</title>
<style>
:root{--bg:#14161b;--pn:#1d2027;--bd:#2c313b;--tx:#e8eaee;--mu:#98a0ad;--talk:#4c8dff;--non:#e86bb0;--ok:#3fbf7f;--wa:#ffb347}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--tx);font:14px/1.45 system-ui,Segoe UI,Roboto,sans-serif}
header{position:sticky;top:0;background:var(--bg);border-bottom:1px solid var(--bd);padding:10px 14px;display:flex;flex-wrap:wrap;gap:8px;align-items:center;z-index:2}
header b{font-size:16px}.mu{color:var(--mu)}.sm{font-size:12px}main{padding:12px 14px;max-width:1100px;margin:auto}
h2{font-size:15px;margin:18px 0 8px}button{background:#2a2f39;color:var(--tx);border:1px solid var(--bd);border-radius:6px;padding:4px 9px;font:inherit;cursor:pointer}
button.pr{background:#2f6fe0;border-color:#2f6fe0}button.on{background:#3a4150;border-color:#8db7ff}a{color:#8db7ff}
.tabs{display:flex;gap:6px;margin:4px 0 10px}.tabs button{padding:6px 14px;font-weight:600}
.chip{display:inline-block;border-radius:10px;padding:0 7px;font-size:12px;color:#fff}.t-talk{background:var(--talk)}.t-non{background:var(--non)}
.s-tai{background:#2b6e4f}.s-xong{background:var(--ok);color:#06240f}.s-no{background:#4a3a20;color:#ffd9a0}.alt{background:#3a3f4a;color:#cfd5df}
.cal{display:grid;grid-template-columns:repeat(7,minmax(0,1fr));gap:6px}.wd{font-size:12px;color:var(--mu);text-align:center}
.day{background:var(--pn);border:1px solid var(--bd);border-radius:8px;padding:6px;min-height:84px;font-size:12px;overflow:hidden}
.day.past{opacity:.5}.day.today{outline:2px solid #ffd257}.day.slot{background:#24202a}
.day.taken.k-talk{border-color:var(--talk)}.day.taken.k-non{border-color:var(--non)}
.day.plan.k-talk{border:1px dashed var(--talk)}.day.plan.k-non{border:1px dashed var(--non)}
.dh{font-weight:600;margin-bottom:3px}.ce{margin:3px 0;word-break:break-word}.st{color:var(--ok)}
.row{display:flex;gap:10px;align-items:flex-start;background:var(--pn);border:1px solid var(--bd);border-left:4px solid var(--talk);border-radius:8px;padding:8px 10px;margin:6px 0}
.row.k-non{border-left-color:var(--non)}.row .d{min-width:104px}.row .m{flex:1;min-width:0;word-break:break-word}.row .x{display:flex;gap:6px;flex-wrap:wrap;align-items:center}
.lk{display:flex;gap:6px;align-items:center;flex-wrap:wrap;margin:2px 0}.pend{opacity:.55;text-decoration:line-through}.dim{opacity:.6}.strike .m>div:first-child{text-decoration:line-through}.s-bo{background:#4a3a20;color:#ffd9a0}
.note{background:#2a2418;border:1px solid #5a4a22;border-radius:8px;padding:8px 10px;margin:8px 0}.late{color:var(--wa);font-weight:600}
.hidden{display:none}
.pg{display:flex;gap:4px;flex-wrap:wrap;margin:3px 0}.pgi{font-size:11px;border:1px dashed var(--bd);color:var(--mu);border-radius:9px;padding:0 6px;white-space:nowrap}.pgi.on{border:1px solid var(--ok);color:var(--ok)}.ce .pgi{font-size:10.5px;padding:0 5px}
@media(max-width:760px){.cal{grid-template-columns:1fr}.wd{display:none}.day{min-height:0}.day.past{display:none}.row{flex-wrap:wrap}}
</style></head><body>
<header><b>Lịch đăng PewPew</b><span id="upd" class="mu sm"></span><span id="chk" class="mu sm"></span><span style="flex:1"></span><span id="who" class="sm"></span></header>
<main><div class="tabs"><button id="tab-cal" data-tab="cal">Lịch</button><button id="tab-dl" data-tab="dl">Cần tải</button></div>
<section id="p-cal"><div id="pend"></div><h2>Lịch đăng <span class="sm mu">thứ 3 và thứ 5 cho Non-Talkshow, ngày khác đăng talkshow cũ</span></h2><div id="cal" class="cal"></div>
<h2>Cần làm <span id="cnt" class="sm mu"></span></h2><div id="need"></div><div id="more"></div></section>
<section id="p-dl" class="hidden"><div class="note sm">Video cần tải, xếp theo ngày đăng dự kiến: tải trước ngày đăng. Link đầu là bản chính; link ghi "dự phòng" chỉ dùng khi bản chính lỗi. Ngày đăng có thể đổi khi chủ kênh hẹn giờ khác hoặc có live mới.</div>
<div id="drive"></div><div id="co"></div><div id="dlsum" class="sm"></div><div class="lk" id="dlf"></div><div id="dl"></div><div id="dlmore"></div></section></main>
<script>
"use strict";
const $=(s)=>document.querySelector(s);
const esc=(s)=>String(s==null?"":s).replace(/[&<>"']/g,(c)=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
const WD=["CN","T2","T3","T4","T5","T6","T7"];
const fd=(d)=>{if(!d)return"";const[y,m,dd]=d.split("-");return +dd+"/"+(+m)+"/"+y;};
const dm=(d)=>fd(d).replace(/\\/\\d+$/,"");
const wd=(d)=>WD[new Date(d+"T00:00:00Z").getUTCDay()];
const yt=(id)=>"https://www.youtube.com/watch?v="+encodeURIComponent(id);
const today=()=>new Date(Date.now()+7*3600e3).toISOString().slice(0,10);
const dayDiff=(a,b)=>Math.round((Date.parse(a)-Date.parse(b))/864e5);
let K=localStorage.getItem("ppk")||"",R=localStorage.getItem("ppr")||"",S=null,OPS=[],DL={},LIM=30,DLIM=40,F=localStorage.getItem("ppf2")||"all";
let TAB=localStorage.getItem("pptab")||"",DRV="";
async function call(p,b){const r=await fetch(p,{method:"POST",headers:{"authorization":"Bearer "+K,"content-type":"application/json"},body:JSON.stringify(b||{})});const j=await r.json().catch(()=>({}));if(!r.ok)throw new Error(j.error||("Lỗi "+r.status));return j;}
async function login(){const m=location.hash.match(/(k|h)=([0-9a-f]{32,200})/);if(!m)return;history.replaceState(null,"",location.pathname);K=m[2];
 try{const j=await call("/api/check");R=j.role;localStorage.setItem("ppk",K);localStorage.setItem("ppr",R);if(R==="helper"&&!localStorage.getItem("pptab"))TAB="dl";}
 catch(e){K="";R="";localStorage.removeItem("ppk");localStorage.removeItem("ppr");alert("Link không đúng hoặc đã cũ: "+e.message);}}
const owner=()=>!!K&&R==="owner",helper=()=>!!K&&(R==="helper"||R==="owner");
async function drive(){if(!helper())return;try{const j=await call("/api/drive");DRV=/^https:\\/\\/(drive|docs)\\.google\\.com\\//.test(j.drive||"")?j.drive:"";}catch(e){DRV="";}if(S)drawDl();}
async function load(){try{const r=await fetch("/api/state",{cache:"no-store"});const j=await r.json();S=j.state;OPS=j.ops||[];DL=j.dl||{};draw();}catch(e){$("#upd").textContent="Không tải được lịch";}}
const opOf=(k)=>OPS.find((o)=>o.key===k);
function links(ls,dlMode){return(ls||[]).map((l)=>'<div class="lk"><a href="'+yt(l.id)+'" target="_blank" rel="noopener noreferrer">'+esc(l.label||l.id)+'</a>'+(l.min?' <span class="mu sm">'+l.min+' phút</span>':"")+(dlMode&&l.alt?' <span class="chip alt">dự phòng</span>':"")+' <button class="sm" data-copy="'+esc(l.id)+'">Chép link</button>'+(dlMode?' <a href="chatoverlay://download?url='+encodeURIComponent(yt(l.id))+'" title="Mở ChatOverlay với link này dán sẵn ở tab Tải video, rồi bấm Tải video"><button class="sm pr">Mở trong ChatOverlay</button></a>':"")+'</div>').join("");}
function opBtns(key,title,on,label,t){if(!owner()||!key)return"";const o=opOf(key);if(o)return'<span class="sm mu">'+(o.s==="done"?"Đã ghi xong":o.s==="skip"?"Đã ghi bỏ qua":"Đã ghi bỏ")+', chờ máy nhà</span> <button class="sm" data-cancel="'+o.id+'">Huỷ</button>';
 if(on)return'<button class="sm pr" data-op="done" data-k="'+esc(key)+'" data-on="'+on+'" data-t="'+esc(title)+'">'+esc(label)+'</button>';
 return'<button class="sm pr" data-op="done" data-k="'+esc(key)+'"'+(t==="non"?' data-t="'+esc(title)+'" data-on="'+today()+'" title="Ghi là đã đăng hôm nay">Đã đăng':' data-t="'+esc(title)+'">Xong')+'</button><button class="sm" data-op="skip" data-k="'+esc(key)+'" data-t="'+esc(title)+'">Bỏ qua</button>';}
const DLN={tai:"Đã tải",bo:"Bỏ qua",xong:"Đã làm"};
// Chưa làm: để nguyên. Đã tải: còn Đã làm, Bỏ qua. Đã làm hoặc Bỏ qua: chỉ còn Hoàn tác.
function dlBtns(key){if(!helper())return"";const s=(DL[key]||{}).s||"",k=esc(key),b=(v,n,c)=>'<button class="sm'+(c?" pr":"")+'" data-dl="'+v+'" data-k="'+k+'">'+n+'</button>';
 return s==="xong"||s==="bo"?b("","Hoàn tác"):(s?"":b("tai","Đã tải",1))+b("xong","Đã làm",s==="tai")+b("bo","Bỏ qua")+(s?b("","Hoàn tác"):"");}
function pg(k){if(!k||!S)return"";const p=(S.prog||{})[k]||{};return'<div class="pg" title="Việc của video: Thumbnail, Tiêu đề, Timeline (chủ kênh đánh dấu trong app)">'+[["th","Thumbnail"],["ti","Tiêu đề"],["tl","Timeline"]].map(([f,n])=>'<span class="pgi'+(p[f]?" on":"")+'">'+(p[f]?"✓ ":"Chưa ")+n+'</span>').join("")+'</div>';}
function tabs(){if(!TAB)TAB="cal";$("#p-cal").classList.toggle("hidden",TAB!=="cal");$("#p-dl").classList.toggle("hidden",TAB!=="dl");$("#tab-cal").classList.toggle("on",TAB==="cal");$("#tab-dl").classList.toggle("on",TAB==="dl");}
function draw(){
 tabs();
 if(!S){$("#upd").textContent="Chưa có lịch. Mở app trên máy và bấm Quét lại.";$("#cal").innerHTML="";$("#need").innerHTML="";$("#dl").innerHTML="";return;}
 const t=new Date((S.pushedAt||S.at)*1000);
 $("#upd").textContent="Cập nhật "+t.toLocaleString("vi-VN",{timeZone:"Asia/Ho_Chi_Minh",hour:"2-digit",minute:"2-digit",day:"numeric",month:"numeric"})+" (giờ Việt Nam)";
 $("#who").innerHTML=K?(R==="owner"?"Chủ kênh":"Người tải")+' <button class="sm" id="out">Đăng xuất</button>':'<span class="mu">Chỉ xem</span>';
 $("#pend").innerHTML=owner()&&OPS.length?'<div class="note">'+OPS.length+' thay đổi đang chờ máy nhà. Máy nhà mở app là tự cập nhật.</div>':"";
 let h=["T2","T3","T4","T5","T6","T7","CN"].map((w,i)=>'<div class="wd">'+w+(i===1||i===3?" · Non":"")+'</div>').join("");
 const td=today();
 for(const x of S.days){const k=x.entries[0]?x.entries[0].t:"";x.today=x.d===td;x.past=x.d<td;
  h+='<div class="day '+x.kind+(x.past?" past":"")+(x.today?" today":"")+(x.slot?" slot":"")+(k?" k-"+k:"")+'"><div class="dh">'+wd(x.d)+" "+dm(x.d)+(x.today?" · hôm nay":"")+'</div>';
  if(!x.entries.length)h+='<div class="mu">'+esc(x.empty||"")+'</div>';
  for(const e of x.entries){h+='<div class="ce"><span class="chip t-'+e.t+'">'+esc(e.name)+'</span> '+esc(e.title)+(e.date?' <span class="mu">('+fd(e.date)+')</span>':"")+(e.st?' <span class="st">'+esc(e.st)+'</span>':"")+pg(e.k)+'</div>';
   if(e.ids&&e.ids.length)h+='<div class="lk"><a href="'+yt(e.ids[0])+'" target="_blank" rel="noopener noreferrer">Mở</a><button class="sm" data-copy="'+esc(e.ids.join(" "))+'">Chép link</button></div>';}
  if(x.planKey&&!S.yt&&!x.past)h+='<div class="lk">'+opBtns(x.planKey,x.entries[0]&&x.entries[0].title,x.d,"Đã hẹn giờ "+dm(x.d))+'</div>';
  h+='</div>';}
 $("#cal").innerHTML=h;
 const L=S.need||[];$("#cnt").textContent="Non-Talkshow "+(S.counts&&S.counts.non||0)+" · Talkshow "+(S.counts&&S.counts.talk||0)+" · xen kẽ, Non-Talkshow trước";
 $("#need").innerHTML=L.slice(0,LIM).map((it)=>{const o=opOf(it.key);return'<div class="row k-'+it.t+(o&&o.s?" pend":"")+'"><div class="d"><span class="chip t-'+it.t+'">'+(it.t==="non"?"Non-Talkshow":"Talkshow")+'</span><div>'+(it.date?fd(it.date)+(it.approx?"?":"")+" "+wd(it.date):'<span class="mu">chưa rõ ngày</span>')+'</div></div><div class="m"><div>'+esc(it.title)+'</div>'+pg(it.key)+links(it.links)+'</div><div class="x">'+opBtns(it.key,it.title,"","",it.t)+'</div></div>';}).join("")||'<div class="mu">Không còn mục nào.</div>';
 $("#more").innerHTML=L.length>LIM?'<button id="mo">Xem thêm</button>':"";
 drawDl();}
function drawDl(){
 $("#drive").innerHTML=helper()&&DRV?'<div class="note"><b>Tải xong thì tải video lên Google Drive:</b> <a href="'+esc(DRV)+'" target="_blank" rel="noopener noreferrer"><button class="pr">Mở Google Drive để tải lên</button></a></div>':"";
 $("#co").innerHTML='<div class="note sm mu">Nút <b>Mở trong ChatOverlay</b> dán sẵn link vào tab Tải video của ChatOverlay, bạn chỉ cần bấm Tải video. Cần ChatOverlay bản 1.3.1 trở lên và đã mở app một lần trên máy này. Trình duyệt hỏi có mở ChatOverlay không thì bấm Mở (có thể tick luôn cho phép).</div>';
 const all=S.dl||[],td=today(),st=(it)=>(DL[it.key]||{}).s||"";
 const left=all.filter((it)=>!st(it)),week=left.filter((it)=>dayDiff(it.postOn,td)<=7);
 const gb=(a)=>Math.round(a.reduce((x,it)=>x+(it.gb||0),0));
 $("#tab-dl").textContent="Cần tải ("+left.length+")";
 $("#dlsum").innerHTML='Chưa tải <b>'+left.length+'</b> video, khoảng <b>'+gb(left)+' GB</b>. Đăng trong 7 ngày tới: <b>'+week.length+'</b> video, khoảng <b>'+gb(week)+' GB</b>.';
 $("#dlf").innerHTML=[["todo","Chưa tải"],["notdone","Chưa làm"],["bo","Bỏ qua"],["all","Tất cả"]].map(([k,n])=>'<button class="sm'+(F===k?" on":"")+'" data-f="'+k+'">'+n+'</button>').join("")+' <button class="sm" id="cpall">Chép link chính của mục đang hiện</button>';
 const shown=all.filter((it)=>{const s=st(it);return F==="all"||(F==="todo"?!s:F==="bo"?s==="bo":s!=="xong"&&s!=="bo");});
 $("#dl").innerHTML=shown.slice(0,DLIM).map((it)=>{const s=st(it),n=dayDiff(it.postOn,td);
  return'<div class="row k-'+it.t+(s==="xong"?" dim strike":s==="bo"?" dim":"")+'"><div class="d"><div><b>Đăng '+wd(it.postOn)+" "+dm(it.postOn)+'</b></div><div class="sm '+(n<=2&&!s?"late":"mu")+'">'+(n<=0?"hôm nay":"còn "+n+" ngày")+'</div><span class="chip t-'+it.t+'">'+esc(it.name)+'</span></div>'+
  '<div class="m"><div>'+esc(it.title)+'</div><div class="sm mu">'+(it.date?"Live "+fd(it.date):"")+(it.gb?" · khoảng "+it.gb+" GB":"")+'</div>'+pg(it.key)+links(it.links,true)+'</div>'+
  '<div class="x">'+(s?'<span class="chip s-'+s+'">'+DLN[s]+'</span>':"")+dlBtns(it.key)+'</div></div>';}).join("")||'<div class="mu">Không có video nào ở mục này.</div>';
 $("#dlmore").innerHTML=shown.length>DLIM?'<button id="dmo">Xem thêm</button>':"";
 window._dlShown=shown;}
document.addEventListener("click",async(ev)=>{const b=ev.target.closest("button");if(!b)return;
 if(b.dataset.tab){TAB=b.dataset.tab;localStorage.setItem("pptab",TAB);draw();return;}
 if(b.dataset.f){F=b.dataset.f;localStorage.setItem("ppf2",F);drawDl();return;}
 if(b.id==="mo"){LIM+=30;draw();return;}
 if(b.id==="dmo"){DLIM+=40;drawDl();return;}
 if(b.id==="out"){if(confirm("Đăng xuất trên máy này?")){localStorage.removeItem("ppk");localStorage.removeItem("ppr");K="";R="";draw();}return;}
 if(b.id==="cpall"){const ids=(window._dlShown||[]).slice(0,DLIM).flatMap((it)=>it.links.filter((l)=>!l.alt).map((l)=>l.id));const t=ids.map(yt).join("\\n");try{await navigator.clipboard.writeText(t);b.textContent="Đã chép "+ids.length+" link";}catch{prompt("Chép link:",t);}return;}
 if(b.dataset.copy){const t=b.dataset.copy.split(" ").map(yt).join("\\n");try{await navigator.clipboard.writeText(t);b.textContent="Đã chép";}catch{prompt("Chép link:",t);}return;}
 try{b.disabled=true;
  if(b.dataset.dl!==undefined){const j=await call("/api/dl",{key:b.dataset.k,s:b.dataset.dl});DL=j.dl||DL;drawDl();return;}
  let j;if(b.dataset.cancel)j=await call("/api/op",{cancel:+b.dataset.cancel});else j=await call("/api/op",{key:b.dataset.k,s:b.dataset.op,on:b.dataset.on||"",title:b.dataset.t||""});OPS=j.ops||OPS;draw();}
 catch(e){alert(e.message);b.disabled=false;}});
// Gần thời gian thực: khi trang đang mở và có người dùng, kiểm tra 15 giây một lần; không đụng tới 10 phút thì 60 giây;
// trang ẩn thì dừng. Lịch đầy đủ chỉ tải lại khi app trên máy đẩy lịch mới.
let ACT=Date.now(),LAST=0,FAIL=0,TMR=0;
async function live(){try{const r=await fetch("/api/live",{cache:"no-store"});if(!r.ok)throw new Error(r.status);const j=await r.json();FAIL=0;LAST=Date.now();
 const st=S&&(S.pushedAt||S.at);const oc=JSON.stringify(OPS),dc=JSON.stringify(DL);OPS=j.ops||[];DL=j.dl||{};
 if(j.stamp&&j.stamp!==st){await load();return;}
 if(oc!==JSON.stringify(OPS)||dc!==JSON.stringify(DL))draw();else tick();}catch(e){FAIL++;tick();}}
function tick(){const el=$("#chk");if(el)el.textContent=LAST?" · kiểm tra "+Math.max(0,Math.round((Date.now()-LAST)/1000))+" giây trước":"";}
function sched(){clearTimeout(TMR);if(document.hidden)return;const idle=Date.now()-ACT>600000;TMR=setTimeout(async()=>{await live();sched();},FAIL?60000:idle?60000:15000);}
["click","keydown","scroll","touchstart","mousemove"].forEach((e)=>addEventListener(e,()=>{const was=Date.now()-ACT>600000;ACT=Date.now();if(was){live();sched();}},{passive:true}));
document.addEventListener("visibilitychange",()=>{if(!document.hidden){ACT=Date.now();live();sched();}});
setInterval(tick,5000);
login().then(load).then(drive).then(()=>{LAST=Date.now();sched();});
</script></body></html>`;
