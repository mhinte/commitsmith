// Shell cache for the commitsmith PWA. API calls always go to the network;
// navigations and assets are network-first with a cached fallback so the shell
// still starts when the server is briefly away.
const CACHE = "commitsmith-shell-v2";
// Only these paths are cached: the shell itself and the hashed assets. A SPA
// route like /history/x would otherwise pile up identical copies of index.html.
const SHELL = new Set(["/", "/index.html", "/manifest.webmanifest", "/icon.svg", "/boot.js"]);

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll([...SHELL]))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((key) => key !== CACHE).map((key) => caches.delete(key))),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET") {
    return;
  }
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) {
    return;
  }
  if (url.pathname === "/api" || url.pathname.startsWith("/api/")) {
    return;
  }
  const cacheable = SHELL.has(url.pathname) || url.pathname.startsWith("/assets/");
  event.respondWith(
    fetch(request)
      .then((response) => {
        if (response.ok && cacheable) {
          const copy = response.clone();
          caches.open(CACHE).then((cache) => cache.put(request, copy));
        }
        return response;
      })
      .catch(() =>
        caches
          .match(request)
          .then((hit) => hit || caches.match("/index.html"))
          .then((hit) => hit || Response.error()),
      ),
  );
});
