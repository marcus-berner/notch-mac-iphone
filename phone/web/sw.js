// Keeps a copy of the page so the app still opens when the computer is off. Your data is never cached here.
// The helper puts a code made from the page files in place of VERSION, so any change is a new version by itself.
const NAME = 'notch-VERSION';
const FILES = ['/', '/app.css', '/apple-ui.css', '/app.js', '/manifest.webmanifest', '/icon-180.png'];

self.addEventListener('install', e => e.waitUntil(caches.open(NAME).then(c => c.addAll(FILES)).then(() => self.skipWaiting())));
self.addEventListener('activate', e => e.waitUntil((async () => {
  const old = (await caches.keys()).filter(n => n !== NAME);
  await Promise.all(old.map(n => caches.delete(n)));
  await self.clients.claim();
  if (!old.length) return;
  // An open page still runs the old version, so load it again. Not awaited, the load itself waits for this to end.
  for (const c of await self.clients.matchAll({ type: 'window' })) c.navigate(c.url).catch(() => { });
})()));
// Always the saved set, never one old file next to a new one. A new version comes in whole, through install.
self.addEventListener('fetch', e => {
  const path = new URL(e.request.url).pathname;
  if (e.request.method !== 'GET' || !FILES.includes(path)) return;
  e.respondWith(caches.open(NAME).then(c => c.match(path)).then(saved => saved || fetch(e.request)));
});
