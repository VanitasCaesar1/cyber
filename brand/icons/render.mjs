// Renders Cyber's icons and share card from their SVG and HTML sources
// (docs/designs/cyber-mark.md). macOS only, because of iconutil.
//
//   node brand/icons/draw.mjs      # the SVGs, first
//   node brand/icons/render.mjs    # then the PNGs and the .icns
//
// Needs playwright-core at the version brand/icons/package.json pins, and its
// WebKit:
//   npm install --prefix brand/icons && npx --prefix brand/icons playwright-core install webkit
// or PLAYWRIGHT_CORE=<path to playwright-core's index.mjs> for an install
// elsewhere. Writes:
//   app/cyber-app/assets/Cyber.icns         the app icon (app/scripts/bundle.sh)
//   plugins/codex/assets/icon.png           256 px, the Codex plugin's logo
//   plugins/codex/assets/composer-icon.png  64 px, flat, its composer icon
//   docs/assets/card-site.png               the site's share card, 2400 x 1260
// The PNG bytes depend on the WebKit build; nothing checks them in CI, so run
// this whenever draw.mjs's output or the share card changes.

import { execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const brand = join(root, "brand");
const { webkit } = await import(process.env.PLAYWRIGHT_CORE || "playwright-core");

const browser = await webkit.launch();
const page = await browser.newPage({ deviceScaleFactor: 1 });

// One SVG file to one PNG of px × px, on a transparent ground.
async function png(svgFile, px, out) {
  const svg = readFileSync(svgFile, "utf8");
  const src = "data:image/svg+xml;base64," + Buffer.from(svg).toString("base64");
  await page.setViewportSize({ width: px, height: px });
  await page.setContent(
    `<html><body style="margin:0;background:transparent"><img src="${src}" width="${px}" height="${px}" style="display:block"></body></html>`,
  );
  await page.waitForFunction(() => document.images[0].complete);
  writeFileSync(out, await page.screenshot({ omitBackground: true, clip: { x: 0, y: 0, width: px, height: px } }));
}

// The .icns: flat drawings at the 16 and 32 point 1x sizes and at 16 @2x,
// the 3D icon from 64 pixels up.
const icon3d = join(brand, "cyber-app-icon.svg");
const flat16 = join(brand, "icons/app-icon-16.svg");
const flat32 = join(brand, "icons/app-icon-32.svg");
const work = mkdtempSync(join(tmpdir(), "cyber-icons-"));
const set = join(work, "Cyber.iconset");
mkdirSync(set);
const sizes = [
  ["icon_16x16.png", 16, flat16],
  ["icon_16x16@2x.png", 32, flat32],
  ["icon_32x32.png", 32, flat32],
  ["icon_32x32@2x.png", 64, icon3d],
  ["icon_128x128.png", 128, icon3d],
  ["icon_128x128@2x.png", 256, icon3d],
  ["icon_256x256.png", 256, icon3d],
  ["icon_256x256@2x.png", 512, icon3d],
  ["icon_512x512.png", 512, icon3d],
  ["icon_512x512@2x.png", 1024, icon3d],
];
for (const [name, px, src] of sizes) await png(src, px, join(set, name));
const assets = join(root, "app/cyber-app/assets");
mkdirSync(assets, { recursive: true });
execFileSync("iconutil", ["-c", "icns", set, "-o", join(assets, "Cyber.icns")]);

// The Codex plugin: its logo in 3D, and a flat composer icon, which Codex
// draws small, where depth turns to noise.
await png(icon3d, 256, join(root, "plugins/codex/assets/icon.png"));
await png(flat32, 64, join(root, "plugins/codex/assets/composer-icon.png"));

// The share card, at 2x, once its web fonts have loaded.
const card = await browser.newPage({ deviceScaleFactor: 2, viewport: { width: 1200, height: 630 } });
await card.goto(pathToFileURL(join(brand, "share-card.html")).href);
await card.evaluate(() => document.fonts.ready);
// A card set in a fallback face must not be committed: fail unless both
// faces loaded from docs/site/fonts/.
const faces = await card.evaluate(() => [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family));
for (const family of ["Geist", "Geist Mono"]) {
  if (!faces.some((f) => f.replace(/"/g, "") === family)) throw new Error(`render.mjs: the share card's ${family} did not load`);
}
await card.waitForFunction(() => [...document.images].every((i) => i.complete && i.naturalWidth > 0));
writeFileSync(join(root, "docs/assets/card-site.png"), await card.screenshot());

await browser.close();
rmSync(work, { recursive: true, force: true });
console.log("wrote Cyber.icns, the Codex plugin icon and the share card");
