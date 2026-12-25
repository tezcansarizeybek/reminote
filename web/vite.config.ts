import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { defineConfig, type Plugin } from 'vite';

// The Reminote API (rust/api) for `npm run dev`; the README has the commands.
const API = process.env.REMINOTE_API ?? 'http://127.0.0.1:8787';

// The same /api routes nginx serves in production (deploy/nginx.conf at the repository root), for `npm run dev`.
const HOSTS = ['yemek.com', 'www.nefisyemektarifleri.com', 'www.themealdb.com', 'www.bbcgoodfood.com', 'www.allrecipes.com', 'www.lezzet.com.tr', 'www.ardaninmutfagi.com'];

const devApi = (): Plugin => ({
  name: 'reminote-dev-api',
  configureServer(server) {
    server.middlewares.use(async (req, res, next) => {
      const url = req.url ?? '';
      try {
        if (url.startsWith('/api/fetch/') && req.method === 'GET') {
          const [, , , host, ...rest] = url.split('/');
          if (!HOSTS.includes(host)) return void ((res.statusCode = 404), res.end());
          const upstream = await fetch(`https://${host}/${rest.join('/')}`, { redirect: 'manual', headers: { 'User-Agent': req.headers['user-agent'] ?? '' } });
          res.statusCode = upstream.status;
          res.setHeader('Content-Type', upstream.headers.get('content-type') ?? 'text/plain');
          return void res.end(Buffer.from(await upstream.arrayBuffer()));
        }
        if (url === '/api/nvidia/chat/completions' && req.method === 'POST') {
          // As nginx does: the API approves the sign-in, then the key from the environment is added.
          const check = await fetch(`${API}/api/auth/ai`, { headers: { Authorization: String(req.headers.authorization ?? '') } });
          if (check.status !== 204 || !process.env.NVIDIA_API_KEY) return void ((res.statusCode = 403), res.end());
          const chunks: Buffer[] = [];
          for await (const c of req) chunks.push(c as Buffer);
          const upstream = await fetch('https://integrate.api.nvidia.com/v1/chat/completions', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${process.env.NVIDIA_API_KEY}` },
            body: Buffer.concat(chunks),
          });
          res.statusCode = upstream.status;
          res.setHeader('Content-Type', 'application/json');
          return void res.end(Buffer.from(await upstream.arrayBuffer()));
        }
      } catch {
        res.statusCode = 502;
        return void res.end();
      }
      next();
    });
  },
});

/** Writes .gz next to each text asset, so nginx serves them as they are (gzip_static) instead of compressing per request. */
const precompress = (): Plugin => ({
  name: 'reminote-precompress',
  apply: 'build',
  closeBundle() {
    // The Android app (npm run android) ships files as they are, and Android would see `x.js.gz` as a second `x.js`.
    if (process.env.npm_lifecycle_event?.startsWith('android') || process.env.REMINOTE_NO_GZIP) return;
    const walk = (dir: string): void => {
      for (const name of readdirSync(dir)) {
        const file = join(dir, name);
        if (statSync(file).isDirectory()) walk(file);
        else if (/\.(js|mjs|css|html|json|svg|wasm|txt)$/.test(name) && statSync(file).size > 1024) {
          writeFileSync(`${file}.gz`, gzipSync(readFileSync(file), { level: 9 }));
        }
      }
    };
    walk('dist');
  },
});

/** One id per build: written to dist/version.json and built into the page, so an open page can tell a newer one is live. */
const BUILD = String(Date.now());
const buildId = (emulator: boolean): Plugin => ({
  name: 'reminote-build-id',
  apply: 'build',
  generateBundle() {
    this.emitFile({ type: 'asset', fileName: 'version.json', source: JSON.stringify({ build: BUILD }) });
  },
  // The page carries it too: the desktop app serves files like version.json from its own copy,
  // but always asks the site for the page first.
  transformIndexHtml: () => [{ tag: 'meta', attrs: { name: emulator ? 'reminote-emulator' : 'reminote-build', content: BUILD }, injectTo: 'head' }],
});

export default defineConfig(({mode}) => ({
  define: { __BUILD__: JSON.stringify(BUILD) },
  plugins: [devApi(), precompress(), buildId(mode === 'emulator')],
  server: {
    proxy: {
      // Everything else under /api goes to the API, the event stream included.
      '^/api/(?!fetch/|nvidia/)': { target: API, changeOrigin: false },
    },
  },
  build: {
    rollupOptions: {
      input: ['index.html', 'desktop-signin.html', 'desktop-island.html'],
      output: {
        // Static hosts already serve .js as JavaScript. PDF.js still loads the worker as a module.
        assetFileNames: (asset) => asset.names.some((name) => name.endsWith('.mjs'))
          ? 'assets/[name]-[hash].js'
          : 'assets/[name]-[hash][extname]',
      },
    },
  },
}));
