/* Brain PWA service worker.
 * Strategy:
 * - API calls: network-only (never cached — private data).
 * - Navigations & HTML: NETWORK-FIRST with cache fallback for offline.
 *   This is what makes deploys propagate to installed PWAs: the HTML always
 *   comes from the network when online, and it references the newest
 *   content-hashed JS/CSS bundle.
 * - Hashed static assets (/assets/*) and icons: cache-first — filenames are
 *   content-hashed, so a cached copy is immutable and always correct. */

const CACHE = 'brain-shell-v2';
const API_PREFIXES = ['/notes', '/categories', '/search', '/health', '/push'];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE).then((cache) =>
      cache.addAll(['/index.html', '/manifest.webmanifest']),
    ),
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
  if (event.request.method !== 'GET') return;

  // API: network only, never touch the cache.
  if (API_PREFIXES.some((p) => url.pathname.startsWith(p))) return;

  // Navigations & HTML: network-first, cache fallback (offline support).
  if (
    event.request.mode === 'navigate' ||
    url.pathname === '/' ||
    url.pathname.endsWith('.html')
  ) {
    event.respondWith(
      fetch(event.request)
        .then((resp) => {
          if (resp.ok && url.origin === self.location.origin) {
            const copy = resp.clone();
            caches.open(CACHE).then((cache) => cache.put('/index.html', copy));
          }
          return resp;
        })
        .catch(() => caches.match('/index.html')),
    );
    return;
  }

  // Static assets (content-hashed) and icons: cache-first, then network.
  event.respondWith(
    caches.match(event.request).then((hit) => {
      if (hit) return hit;
      return fetch(event.request).then((resp) => {
        if (resp.ok && url.origin === self.location.origin) {
          const copy = resp.clone();
          caches.open(CACHE).then((cache) => cache.put(event.request, copy));
        }
        return resp;
      });
    }),
  );
});

/* Web push (reminders + daily nudge). The backend sends a JSON payload
 * {title, body, url, tag}; `url` is the deep link opened on tap — inside
 * the PWA scope, so on installed PWAs it opens the app, not a browser tab. */
self.addEventListener('push', (event) => {
  let data = {};
  try {
    data = event.data.json();
  } catch (e) {
    data = { title: 'Brain', body: event.data ? event.data.text() : '' };
  }
  const options = {
    body: data.body || '',
    icon: '/icons/icon-192.png',
    badge: '/icons/icon-192.png',
    tag: data.tag || 'brain',
    renotify: true,
    data: { url: data.url || '/inbox' },
  };
  event.waitUntil(self.registration.showNotification(data.title || 'Brain', options));
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const url = (event.notification.data && event.notification.data.url) || '/inbox';
  event.waitUntil(
    self.clients
      .matchAll({ type: 'window', includeUncontrolled: true })
      .then((windowClients) => {
        // Reuse an existing app window when possible (focus + navigate),
        // otherwise open a new one at the deep link.
        for (const client of windowClients) {
          if ('focus' in client) {
            if ('navigate' in client) client.navigate(url);
            return client.focus();
          }
        }
        return self.clients.openWindow(url);
      }),
  );
});
