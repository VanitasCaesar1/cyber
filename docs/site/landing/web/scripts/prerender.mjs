// Writes docs/site/landing.html: the shell (web/shell.html) with the whole
// page rendered into it by the server build (.ssr/server.js), and a stamp of
// what it was built from. render.py --check recomputes the stamp, so a change
// to the app without a rebuild, or a built file changed by hand, fails the
// site's build.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, relative, sep } from 'node:path';

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const web = here('..');
const site = here('../../..');

// The app's inputs, the same list as render.py's: everything under src/ and
// the build's own files, by path relative to web/, in byte order; dotfiles
// (.DS_Store) are left out, as git leaves them out.
const INPUTS = ['shell.html', 'vite.config.ts', 'tsconfig.json', 'package.json', 'package-lock.json', 'scripts/prerender.mjs'];
function walk(dir) {
  return readdirSync(dir, { withFileTypes: true }).filter((e) => !e.name.startsWith('.')).flatMap((e) => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]));
}
const sha = (buf) => createHash('sha256').update(buf).digest('hex');
const files = [...INPUTS, ...walk(join(web, 'src')).map((f) => relative(web, f).split(sep).join('/'))].sort();
const inputs = sha(files.map((f) => `${f}\0${sha(readFileSync(join(web, f)))}\n`).join(''));
const stamp = `<!-- landing build: inputs ${inputs}; landing.js ${sha(readFileSync(join(site, 'landing.js')))}; landing.css ${sha(readFileSync(join(site, 'landing.css')))} -->`;

const { render } = await import(here('../.ssr/server.js'));
const shell = readFileSync(here('../shell.html'), 'utf8');
// A function, so `$` in the page is never read as a replacement pattern.
const app = render();
const html = shell.replace('<!--app-->', () => app).replace('</head>', () => `${stamp}\n</head>`);
if (/ style="|<style/.test(html)) throw new Error('the rendered page has a style attribute or element');
writeFileSync(join(site, 'landing.html'), html);
console.log(`wrote docs/site/landing.html (${html.length} bytes)`);
