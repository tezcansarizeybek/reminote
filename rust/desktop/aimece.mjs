// Builds AImece and the native windows for the installer; `tauri build --config tauri.bundle.json` runs it before the app itself.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const host = /^host: (.+)$/m.exec(execFileSync('rustc', ['-vV'], { encoding: 'utf8' }))[1].trim();
const target = process.env.TAURI_ENV_TARGET_TRIPLE || host;
const exe = target.includes('windows') ? '.exe' : '';
execFileSync('cargo', ['build', '--locked', '--release', '-p', 'aimece', '-p', 'reminote-native', '--target', target], { cwd: root, stdio: 'inherit' });
mkdirSync(new URL('binaries/', import.meta.url), { recursive: true });
// Its own name, so that it does not meet a separately installed AImece.
copyFileSync(`${root}target/${target}/release/aimece${exe}`, new URL(`binaries/reminote-aimece-${target}${exe}`, import.meta.url));
copyFileSync(`${root}target/${target}/release/reminote-native${exe}`, new URL(`binaries/reminote-native-${target}${exe}`, import.meta.url));
