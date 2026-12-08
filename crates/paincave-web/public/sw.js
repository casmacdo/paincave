const CACHE_NAME = "paincave-shell-v5";

function hashedAssetFamily(pathname) {
  const match = pathname.match(/^(\/[^/]+?)-[0-9a-f]{8,}(\.(?:js|wasm|css))$/i);
  return match ? `${match[1]}|${match[2].toLowerCase()}` : null;
}

async function cacheResponseAndPrune(request, response) {
  const cache = await caches.open(CACHE_NAME);
  await cache.put(request, response);
  const reqPath = new URL(request.url).pathname;
  const family = hashedAssetFamily(reqPath);
  if (!family) return;
  const keys = await cache.keys();
  await Promise.all(
    keys
      .filter((k) => {
        const p = new URL(k.url).pathname;
        return p !== reqPath && hashedAssetFamily(p) === family;
      })
      .map((k) => cache.delete(k))
  );
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(["/", "/index.html", "/manifest.webmanifest"]))
  );
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k)))
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (
    url.origin !== self.location.origin ||
    event.request.method !== "GET" ||
    url.pathname.startsWith("/api/") ||
    url.pathname.startsWith("/mcp") ||
    url.pathname.startsWith("/oauth/") ||
    url.pathname.startsWith("/.well-known/")
  ) {
    return;
  }

  event.respondWith(
    fetch(event.request)
      .then((response) => {
        if (response.ok) {
          const copy = response.clone();
          event.waitUntil(cacheResponseAndPrune(event.request, copy));
        }
        return response;
      })
      .catch(async () => {
        const cached = await caches.match(event.request);
        if (cached) return cached;
        if (event.request.mode === "navigate") {
          const fallback = await caches.match("/index.html");
          if (fallback) return fallback;
        }
        return new Response("Offline", { status: 503 });
      })
  );
});
