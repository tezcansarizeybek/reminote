// Puts web/src/code.ts and its languages into code/: vite build --config rust/app/web/code.config.mjs --outDir <folder>
import { fileURLToPath } from 'node:url';
const web = fileURLToPath(new URL('../../../web/', import.meta.url));
export default {
  root: web,
  base: './',
  configFile: false,
  publicDir: false,
  logLevel: 'warn',
  build: {
    emptyOutDir: false,
    modulePreload: false,
    rollupOptions: {
      input: `${web}src/code.ts`,
      preserveEntrySignatures: 'strict',
      output: { format: 'es', entryFileNames: 'code/main.js', chunkFileNames: 'code/[name]-[hash].js' },
    },
  },
};
