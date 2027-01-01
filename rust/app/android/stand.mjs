// The server for try.sh, with nobody having anything left in Firestore.
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { createServer } from 'node:http';
createServer((req, res) => {
  const list = req.method === 'POST';
  res.writeHead(list ? 200 : 404, { 'Content-Type': 'application/json' }).end(list ? '[]' : '{}');
}).listen(8092, '127.0.0.1');
spawn('target/debug/reminote-api', { stdio: 'inherit', env: {
  ...process.env, AUTH_EMULATOR: '1', FIREBASE_PROJECT: 'demo-reminote', PORT: '8787', REMINOTE_DATA: mkdtempSync('/tmp/reminote-'), FIRESTORE_URL: 'http://127.0.0.1:8092',
} });
