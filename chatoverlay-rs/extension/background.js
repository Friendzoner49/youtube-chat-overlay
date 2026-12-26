// Keeps a native-messaging connection to the ChatOverlay desktop app, so its
// "Get cookies" button can fetch cookies through this extension's official
// chrome.cookies access, without closing the browser.
importScripts("cookies.js");

// Only these read-only Studio requests are ever made. Nothing here can change a video or its captions.
const STUDIO_READS = ["creator/get_creator_videos", "globalization/get_video_translations", "globalization/get_captions_translation"];

// Runs one read request inside a real studio.youtube.com page, as the signed-in account number msg.authuser.
// Used only when Studio refuses the same request coming straight from the app. The tab opens in the
// background and closes again.
async function studioRead(msg) {
  if (!STUDIO_READS.includes(msg.path)) throw new Error("not allowed");
  const user = Number(msg.authuser) || 0;
  const tab = await chrome.tabs.create({ url: `https://studio.youtube.com/?authuser=${user}`, active: false });
  try {
    for (let i = 0; i < 120; i++) {
      const t = await chrome.tabs.get(tab.id);
      if (t.status === "complete") break;
      await new Promise((r) => setTimeout(r, 250));
    }
    const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, world: "MAIN", func: inStudioPage, args: [user, msg.page || "", msg.path, msg.body || {}] });
    if (!r || !r.result) throw new Error("no answer from the Studio page");
    return r.result;
  } finally {
    chrome.tabs.remove(tab.id).catch(() => {});
  }
}

// Injected into the Studio page (must not use anything from outside this function).
async function inStudioPage(user, page, path, body) {
  if (location.host !== "studio.youtube.com") return { status: 401, json: null };
  const cfg = (k) => (window.ytcfg && window.ytcfg.get ? window.ytcfg.get(k) : undefined);
  const context = JSON.parse(JSON.stringify(cfg("INNERTUBE_CONTEXT") || {}));
  if (page) context.user = { ...(context.user || {}), onBehalfOfUser: page };
  if (cfg("EATS")) context.request = { ...(context.request || {}), eats: cfg("EATS") };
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
  const r = await fetch(`/youtubei/v1/${path}?alt=json${key ? "&key=" + key : ""}`, { method: "POST", credentials: "include", headers, body: JSON.stringify({ ...body, context }) });
  let json = null;
  try { json = await r.json(); } catch (e) {}
  return { status: r.status, json };
}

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
