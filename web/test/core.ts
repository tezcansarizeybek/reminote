// Loaded before the tests (node --import): Node cannot fetch the file the way the app does.
import { readFileSync } from 'node:fs';
import { loadCore } from '../src/core.ts';

await loadCore(readFileSync(new URL('../src/core.wasm', import.meta.url)));
