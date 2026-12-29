import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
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

const officeTypes: Record<string, string> = {
  js: 'text/javascript', css: 'text/css', html: 'text/html', json: 'application/json', svg: 'image/svg+xml', wasm: 'application/wasm', png: 'image/png', gif: 'image/gif', cur: 'image/x-icon',
};
/** The full Office editor, put together by office/pack.mjs, with the headers it has on the server (deploy/nginx.conf). */
const devOffice = (): Plugin => ({
  name: 'reminote-office',
  configureServer(server) {
    server.middlewares.use('/office', (req, res) => {
      const root = resolve('../office/dist');
      const file = resolve(root, `.${decodeURIComponent((req.url ?? '/').split('?')[0])}`);
      if (!file.startsWith(root + sep) || !existsSync(file) || !statSync(file).isFile()) { res.statusCode = 404; return void res.end(); }
      res.setHeader('Content-Type', officeTypes[file.split('.').pop()!] ?? 'application/octet-stream');
      res.setHeader('Access-Control-Allow-Origin', '*');
      const policy = /add_header Content-Security-Policy "(sandbox allow-scripts[^"]*)"/.exec(readFileSync('../deploy/nginx.conf', 'utf8'))![1];
      res.setHeader('Content-Security-Policy', policy);
      res.end(readFileSync(file));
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

/** Big parts that need the network anyway or are rarely used; opened once, they are kept too. */
const LATER = /ort-wasm|tesseract|worker|heic|pdf|mediabunny|island|fridge-|transcription|desktop-/i;
/** The service worker with this build's files; other languages are kept once they are chosen. */
const offlineCopy = (): Plugin => ({
  name: 'reminote-offline',
  apply: 'build',
  enforce: 'post',
  generateBundle(_, bundle) {
    const languages = new Set(readdirSync('src/locales').map((f) => f.replace(/\.json$/, '')).filter((l) => l !== 'tr'));
    // What the page cannot start without, whatever it is called.
    const needed = new Set<string>();
    const need = (name: string) => {
      const chunk = bundle[name];
      if (needed.has(name) || chunk?.type !== 'chunk') return;
      needed.add(name);
      chunk.imports.forEach(need);
      chunk.viteMetadata?.importedCss.forEach((css) => needed.add(css));
    };
    for (const f of Object.values(bundle)) if (f.type === 'chunk' && f.isEntry && f.facadeModuleId?.endsWith('/index.html')) need(f.fileName);
    if (!needed.size) this.error('offline copy: the entry of index.html was not found');
    const files = Object.values(bundle).filter((f) => needed.has(f.fileName) || (/^assets\/.*\.(js|css|wasm)$/.test(f.fileName) && !LATER.test(f.fileName)
      && !(f.type === 'chunk' && languages.has(f.name)))).map((f) => `/${f.fileName}`);
    const source = readFileSync('src/sw.js', 'utf8').replace('__BUILD__', BUILD)
      .replace("['__FILES__']", JSON.stringify([...files, '/icon.png', '/icon-192.png', '/manifest.json']));
    this.emitFile({ type: 'asset', fileName: 'sw.js', source });
  },
});

export default defineConfig(({mode}) => ({
  define: { __BUILD__: JSON.stringify(BUILD) },
  plugins: [devApi(), devOffice(), precompress(), buildId(mode === 'emulator'), offlineCopy()],
  server: {
    // Test pages and the pack of the Office editor change without the page being concerned.
    watch: { ignored: ['**/android/**', '**/dist/**'] },
    proxy: {
      // Everything else under /api goes to the API, the event stream included.
      '^/api/(?!fetch/|nvidia/)': { target: API, changeOrigin: false },
    },
  },
  build: {
    rollupOptions: {
      input: ['index.html', 'desktop-signin.html', 'desktop-island.html', 'desktop-shelf.html'],
      output: {
        // Static hosts already serve .js as JavaScript. PDF.js still loads the worker as a module.
        assetFileNames: (asset) => asset.names.some((name) => name.endsWith('.mjs'))
          ? 'assets/[name]-[hash].js'
          : 'assets/[name]-[hash][extname]',
      },
    },
  },
}));
