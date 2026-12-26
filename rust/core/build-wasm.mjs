// Compiles rust/core and puts it next to the web client's sources (npm run core in web/).
import { execFileSync } from 'node:child_process';
import { copyFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const root = join(import.meta.dirname, '..', '..');
const target = 'wasm32-unknown-unknown';
execFileSync('cargo', ['build', '--release', '--locked', '--target', target, '-p', 'reminote-core'], {
  cwd: root,
  stdio: 'inherit',
  // Panic messages carry source paths: keep this computer's folders out of the file.
  env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: `--remap-path-prefix=${homedir()}=~` },
});
copyFileSync(join(root, 'target', target, 'release', 'reminote_core.wasm'), join(root, 'web', 'src', 'core.wasm'));
