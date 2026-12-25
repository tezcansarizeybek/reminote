// Lets the site open without a connection: keeps the page and its files, nothing of the user's.
// vite.config.ts writes this to dist/sw.js and fills in the build and the files to fetch ahead.
const BUILD = '__BUILD__';
const FILES = ['__FILES__'];
const CACHE = `reminote-${BUILD}`;
const PAGE = '/index.html';

self.addEventListener('install', (event) => {
  event.waitUntil((async () => {
    const cache = await caches.open(CACHE);
    // One failing must not cost the others; it is fetched again when it is needed.
    await Promise.all([PAGE, ...FILES].map((path) => cache.add(path === PAGE ? new Request(path, { cache: 'reload' }) : path).catch(() => {})));
    await self.skipWaiting();
  })());
});

self.addEventListener('activate', (event) => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) if (name.startsWith('reminote-') && name !== CACHE) await caches.delete(name);
    await self.clients.claim();
  })());
});

self.addEventListener('fetch', (event) => {
  const { request } = event, url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin) return;
  if (request.mode === 'navigate') {
    if (url.pathname === '/' || url.pathname === PAGE) event.respondWith(page(request));
  } else if (url.pathname.startsWith('/assets/') || FILES.includes(url.pathname)) event.respondWith(file(request));
});

/** The site's page when it answers in time, else the kept one. */
async function page(request) {
  const cache = await caches.open(CACHE);
  try {
    const res = await fetch(request, { signal: AbortSignal.timeout(6000) });
    if (res.ok) {
      const copy = res.clone();
      // Another build's page would ask for files that are not kept yet: its own worker keeps it.
      if ((await copy.clone().text()).includes(`content="${BUILD}"`)) await cache.put(PAGE, copy);
      return res;
    }
    if (res.status < 500) return res;
  } catch {
    // No connection.
  }
  return (await cache.match(PAGE)) ?? Response.error();
}

/** Files with a hash in their name never change. */
async function file(request) {
  const cache = await caches.open(CACHE), kept = await cache.match(request.url);
  if (kept) return kept;
  const res = await fetch(request);
  if (res.ok && res.status === 200) {
    const copy = res.clone();
    void cache.put(request.url, copy).catch(() => {});
  }
  return res;
}
