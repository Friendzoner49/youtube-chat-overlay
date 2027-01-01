// Keeps a native-messaging connection to the ChatOverlay desktop app, so its
// "Get cookies" button can fetch cookies through this extension's official
// chrome.cookies access, without closing the browser.
importScripts("cookies.js");

// Only these read-only Studio requests are ever made. Nothing here can change a video or its captions.
const STUDIO_READS = ["creator/get_creator_videos", "globalization/get_video_translations", "globalization/get_captions_translation", "crowdsourcing/get_video_translations"];

// Runs one read request inside a real studio.youtube.com page, as the signed-in account number msg.authuser.
// msg.tries lists ways to write that request; they are tried in order until Studio accepts one.
// Used only when Studio refuses the same request coming straight from the app. The tab opens in the
// background and closes again.
async function studioRead(msg) {
  const tries = Array.isArray(msg.tries) ? msg.tries.slice(0, 5) : [];
  if (!tries.length || !tries.every((t) => t && STUDIO_READS.includes(t.path))) throw new Error("not allowed");
  const channel = /^UC[\w-]{22}$/.test(msg.channel || "") ? msg.channel : "";
  const user = Number(msg.authuser) || 0;
  const tab = await chrome.tabs.create({ url: `https://studio.youtube.com/${channel ? "channel/" + channel : ""}?authuser=${user}`, active: false });
  try {
    for (let i = 0; i < 120; i++) {
      const t = await chrome.tabs.get(tab.id);
      if (t.status === "complete") break;
      await new Promise((r) => setTimeout(r, 250));
    }
    const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, world: "MAIN", func: inStudioPage, args: [user, msg.page || "", channel, tries] });
    if (!r || !r.result) throw new Error("no answer from the Studio page");
    return r.result;
  } finally {
    chrome.tabs.remove(tab.id).catch(() => {});
  }
}

// Injected into the Studio page (must not use anything from outside this function).
async function inStudioPage(user, page, channel, tries) {
  if (location.host !== "studio.youtube.com") return { status: 401, json: null };
  const cfg = (k) => (window.ytcfg && window.ytcfg.get ? window.ytcfg.get(k) : undefined);
  const context = JSON.parse(JSON.stringify(cfg("INNERTUBE_CONTEXT") || {}));
  context.user = { ...(context.user || {}) };
  context.request = { ...(context.request || {}) };
  // the page may be open as another channel of the same Google account: none of that channel's identity may leak in
  const mine = (cfg("DELEGATED_SESSION_ID") || "") === page && (!channel || cfg("CHANNEL_ID") === channel);
  if (!mine) {
    for (const k of ["onBehalfOfUser", "delegationContext", "serializedDelegationContext"]) delete context.user[k];
    for (const k of ["eats", "sessionInfo"]) delete context.request[k];
  } else if (cfg("EATS")) context.request.eats = cfg("EATS");
  if (page) context.user.onBehalfOfUser = page;
  if (channel && !context.user.delegationContext) context.user.delegationContext = { externalChannelId: channel, roleType: { channelRoleType: "CREATOR_CHANNEL_ROLE_TYPE_OWNER" } };
  const ck = (n) => (document.cookie.split("; ").find((c) => c.startsWith(n + "=")) || "").slice(n.length + 1);
  const ts = Math.floor(Date.now() / 1000);
  const hash = async (v) => [...new Uint8Array(await crypto.subtle.digest("SHA-1", new TextEncoder().encode(`${ts} ${v} ${location.origin}`)))].map((b) => b.toString(16).padStart(2, "0")).join("");
  const auth = [];
  for (const [tag, name] of [["SAPISIDHASH", "SAPISID"], ["SAPISID1PHASH", "__Secure-1PAPISID"], ["SAPISID3PHASH", "__Secure-3PAPISID"]]) {
    const v = ck(name);
    if (v) auth.push(`${tag} ${ts}_${await hash(v)}`);
  }
  const headers = { "Content-Type": "application/json", Authorization: auth.join(" "), "X-Goog-AuthUser": String(user), "X-Origin": location.origin };
  if (page) headers["X-Goog-PageId"] = page;
  const key = cfg("INNERTUBE_API_KEY");
  let status = 0, json = null;
  for (const t of tries) {
    const r = await fetch(`/youtubei/v1/${t.path}?alt=json${key ? "&key=" + key : ""}`, { method: "POST", credentials: "include", headers, body: JSON.stringify({ ...t.body, context }) });
    let j = null;
    try { j = await r.json(); } catch (e) {}
    if (!status || r.status === 200 || status === 404) [status, json] = [r.status, j];
    if (r.status !== 400 && r.status !== 404) break;
  }
  return { status, json };
}

// Playlist addresses seen on vtvgo.vn (vtvgo.js), newest first. Kept in memory only: gone when the browser closes.
let saving = Promise.resolve();
chrome.runtime.onMessage.addListener((msg, sender) => {
  if (!msg || msg.cmd !== "vtv-m3u8" || sender.id !== chrome.runtime.id) return;
  if (!/^https:\/\/(?:www\.)?vtvgo\.vn\//.test(sender.url || "")) return;
  if (!/^[A-Za-z0-9_-]{2,64}$/.test(msg.id) || typeof msg.url !== "string" || msg.url.length > 4000) return;
  saving = saving.then(async () => {
    const { vtv = [] } = await chrome.storage.session.get("vtv");
    const rest = vtv.filter((x) => x.url !== msg.url);
    await chrome.storage.session.set({ vtv: [{ id: msg.id, url: msg.url, at: Date.now() }, ...rest].slice(0, 60) });
  }).catch(() => {});
});

const HOST_NAME = "com.chatoverlay.native_host";
let port = null;

function connect() {
  if (port) return;
  try {
    port = chrome.runtime.connectNative(HOST_NAME);
  } catch (e) {
    port = null;
    return;
  }
  port.onMessage.addListener(async (msg) => {
    if (!msg) return;
    if (msg.cmd === "ping") {
      port.postMessage({ ok: true, pong: true, version: chrome.runtime.getManifest().version });
      return;
    }
    if (msg.cmd === "export") {
      try {
        const { text, count } = await collectCookiesText();
        port.postMessage({ ok: true, cookies: text, count });
      } catch (e) {
        port.postMessage({ ok: false, error: String(e) });
      }
    }
    if (msg.cmd === "captures") {
      try {
        const { vtv = [] } = await chrome.storage.session.get("vtv");
        port.postMessage({ ok: true, items: vtv.filter((x) => x.id === msg.id) });
      } catch (e) {
        port.postMessage({ ok: false, error: String(e) });
      }
    }
    if (msg.cmd === "studio") {
      try {
        port.postMessage({ ok: true, ...(await studioRead(msg)) });
      } catch (e) {
        port.postMessage({ ok: false, error: String(e) });
      }
    }
  });
  port.onDisconnect.addListener(() => {
    if (chrome.runtime.lastError) {
      console.log("ChatOverlay native host disconnected:", chrome.runtime.lastError.message);
    }
    port = null;
  });
}

chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
chrome.alarms.create("chatoverlay-reconnect", { periodInMinutes: 1 });
chrome.alarms.onAlarm.addListener((a) => {
  if (a.name === "chatoverlay-reconnect") connect();
});
connect();
