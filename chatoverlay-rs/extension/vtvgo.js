// Runs only on vtvgo.vn. Notes the address of every .m3u8 playlist the page itself has loaded while a video plays,
// so ChatOverlay can offer it in its stream list. It reads the browser's own list of loaded addresses;
// it does not read or change page content, and needs no access to other sites.
(() => {
  const seen = new Set();
  const note = (url) => {
    const m = /^\/watch\/([A-Za-z0-9_-]{2,64})\/?$/.exec(location.pathname);
    if (!m || !/^https:\/\/[^?#]+\.m3u8(?:[?#]|$)/i.test(url)) return;
    // a page that moves on to another video without reloading keeps the old addresses: each belongs to the first one
    if (seen.has(url)) return;
    seen.add(url);
    chrome.runtime.sendMessage({ cmd: "vtv-m3u8", id: m[1], url }).catch(() => {});
  };
  new PerformanceObserver((l) => l.getEntries().forEach((e) => note(e.name))).observe({ type: "resource", buffered: true });
})();
