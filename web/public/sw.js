/* Brain PWA service worker.
 * Strategy: app shell is cache-first (works offline), API calls are
 * network-only (never cached — private data). */

const CACHE = 'brain-shell-v1';
const SHELL = ['/', '/index.html', '/manifest.webmanifest'];
const API_PREFIXES = ['/notes', '/categories', '/search', '/health'];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE).then((cache) => cache.addAll(SHELL)),
  );
  self.skipWaiting();
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url);

  // API: network only, never touch the cache.
  if (
    event.request.method !== 'GET' ||
    API_PREFIXES.some((p) => url.pathname.startsWith(p))
  ) {
    return;
  }

  // Static assets and navigation: cache-first, then network (and cache it).
  event.respondWith(
    caches.match(event.request).then((hit) => {
      if (hit) return hit;
      return fetch(event.request)
        .then((resp) => {
          if (resp.ok && url.origin === self.location.origin) {
            const copy = resp.clone();
            caches.open(CACHE).then((cache) => cache.put(event.request, copy));
          }
          return resp;
        })
        .catch(() => {
          // Offline navigation fallback: serve the app shell.
          if (event.request.mode === 'navigate') {
            return caches.match('/index.html');
          }
          return Response.error();
        });
    }),
  );
});
