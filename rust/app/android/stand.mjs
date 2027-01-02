// The server for try.sh, with nobody having anything left in Firestore, and a stand-in for the page that asks Google:
// like web/src/desktop-signin.ts it posts the answer to the app.
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { createServer, request } from 'node:http';
createServer((req, res) => {
  const list = req.method === 'POST';
  res.writeHead(list ? 200 : 404, { 'Content-Type': 'application/json' }).end(list ? '[]' : '{}');
}).listen(8092, '127.0.0.1');
spawn('target/debug/reminote-api', { stdio: 'inherit', env: {
  ...process.env, AUTH_EMULATOR: '1', FIREBASE_PROJECT: 'demo-reminote', PORT: '8787', REMINOTE_DATA: mkdtempSync('/tmp/reminote-'), FIRESTORE_URL: 'http://127.0.0.1:8092',
} });
const page = `<!doctype html><meta name=viewport content="width=device-width"><form method=post><button>Sign in as Deniz</button></form><script>
const asked = new URLSearchParams(location.hash.slice(1)), form = document.forms[0];
form.action = 'http://127.0.0.1:' + asked.get('port') + '/';
const fields = { state: asked.get('state'), id_token: JSON.stringify({ sub: 'deniz', email: 'deniz@example.test', email_verified: true }) };
for (const [name, value] of Object.entries(fields)) form.append(Object.assign(document.createElement('input'), { type: 'hidden', name, value }));
</script>`;
createServer((req, res) => {
  if (req.url === '/desktop-signin.html') return res.writeHead(200, { 'Content-Type': 'text/html' }).end(page);
  const on = request({ port: 8787, path: req.url, method: req.method, headers: req.headers }, (r) => {
    res.writeHead(r.statusCode, r.headers);
    res.flushHeaders();
    r.pipe(res);
  });
  on.on('error', () => res.destroy());
  res.on('close', () => on.destroy());
  req.pipe(on);
}).listen(8786, '127.0.0.1');
