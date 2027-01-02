// Puts web/src/fridge-worker.ts into fridge.js, with what runs the model beside it:
// vite build --config rust/app/web/fridge.config.mjs --outDir <folder>
import { fileURLToPath } from 'node:url';
const web = fileURLToPath(new URL('../../../web/', import.meta.url));
export default {
  root: web,
  configFile: false,
  publicDir: false,
  logLevel: 'warn',
  build: {
    emptyOutDir: false,
    modulePreload: false,
    chunkSizeWarningLimit: 4000,
    rollupOptions: {
      input: `${web}src/fridge-worker.ts`,
      output: { format: 'es', entryFileNames: 'fridge.js', inlineDynamicImports: true, assetFileNames: 'models-[name]-[hash][extname]' },
    },
  },
};
