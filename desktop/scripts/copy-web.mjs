// Copies the built web app into desktop/web (the offline copy shipped with the app) and writes
// site.json with the site's address, taken from REMINOTE_SITE or VITE_SITE_URL in web/.env.production.
import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
rmSync(here('../web'), { recursive: true, force: true });
cpSync(here('../../web/dist'), here('../web'), { recursive: true });

const envFile = here('../../web/.env.production');
const fromEnv = existsSync(envFile) ? readFileSync(envFile, 'utf8').match(/^VITE_SITE_URL=(.+)$/m)?.[1].trim() : '';
const origin = (process.env.REMINOTE_SITE || fromEnv || '').replace(/\/$/, '');
if (!origin) {
  console.error('No site address: set VITE_SITE_URL in web/.env.production or REMINOTE_SITE.');
  process.exit(1);
}
writeFileSync(here('../site.json'), JSON.stringify({ origin }) + '\n');
console.log(`web copied, site ${origin}`);
