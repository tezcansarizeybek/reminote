// Puts web/src/rich.ts and what it needs into one rich.js: vite build --config rust/app/web/rich.config.mjs --outDir <folder>
import { fileURLToPath } from 'node:url';
const web = fileURLToPath(new URL('../../../web/', import.meta.url));
export default {
  root: web,
  configFile: false,
  publicDir: false,
  logLevel: 'warn',
  build: {
    emptyOutDir: false,
    lib: { entry: `${web}src/rich.ts`, formats: ['es'], fileName: () => 'rich.js' },
  },
};
