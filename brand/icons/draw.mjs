// Draws Cyber's mark and icons as SVG (docs/designs/cyber-mark.md).
//
//   node brand/icons/draw.mjs
//
// Writes, from the geometry below and nothing else:
//   brand/cyber-mark.svg         the mark, currentColor (cyber-theme includes it)
//   brand/cyber-mark-dark.svg    the mark in #F4F4F4, for dark backgrounds
//   brand/cyber-mark-light.svg   the mark in #0B0B0B, for light backgrounds
//   brand/cyber-icon.svg         the page icon: the 16-pixel cut on graphite
//   brand/cyber-mark-16.svg      the 16-pixel cut, currentColor
//   brand/cyber-app-icon.svg     the macOS app icon, 1024 px
//   brand/icons/app-icon-16.svg  the app icon's flat 16 px drawing
//   brand/icons/app-icon-32.svg  the app icon's flat 32 px drawing
// The file names keep "cyber" where code includes them by path (rename.md,
// Phase 2). No dependencies; the output is the same on every run, and CI
// checks the committed files against it (brand/icons/check.mjs).

import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const brand = join(dirname(fileURLToPath(import.meta.url)), "..");
const write = (name, text) => writeFileSync(join(brand, name), text.trim() + "\n");
const n = (v) => +v.toFixed(2);

// ---- The mark, on a 64-unit grid. Every edge is on an even unit. ----
const BODY = "M24 14H54V22H26V42H54V50H24L18 44V20Z"; // a C, outer left corners cut 45° by 6
const DIE = "M34 26H44V38H32V28Z"; // 12 square, pin-1 corner cut by 2
const PIN_X = [28, 36, 44]; // pins above and below: centred on the arms
const PIN_Y = [24, 32, 40]; // pins on the left: centred on the bar
const PINS = [
  ...PIN_X.map((c) => `M${c - 2} 6h4v8h-4Z M${c - 2} 50h4v8h-4Z`),
  ...PIN_Y.map((c) => `M10 ${c - 2}h8v4h-8Z`),
].join(" ");
const MARK_D = `${BODY} ${DIE} ${PINS}`;
// The mark spans x 10 to 54 and y 6 to 58; its files crop to the square
// around it, so it sits flush with text beside it.
export const MARK_VIEW = "6 6 52 52";
export { MARK_D };

const mark = (fill, label = true) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${MARK_VIEW}" fill="${fill}"${
    label ? ' role="img" aria-label="Cyber"' : ""
  }><path d="${MARK_D}"/></svg>`;

// ---- The 16-pixel cut, drawn pixel by pixel. ----
const CUT = (() => {
  const on = new Set();
  const fill = (x0, y0, x1, y1) => {
    for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) on.add(`${x},${y}`);
  };
  fill(4, 3, 14, 5); // top arm
  fill(4, 11, 14, 13); // bottom arm
  fill(4, 5, 6, 11); // left bar
  on.delete("4,3"); // cut corners
  on.delete("4,12");
  fill(8, 6, 12, 10); // die
  for (const c of [6, 11]) {
    fill(c, 1, c + 1, 3); // top pins
    fill(c, 13, c + 1, 15); // bottom pins
  }
  for (const r of [5, 10]) fill(2, r, 4, r + 1); // left pins
  // One path, a row run at a time.
  let d = "";
  for (let y = 0; y < 16; y++) {
    for (let x = 0; x < 16; x++) {
      if (!on.has(`${x},${y}`) || on.has(`${x - 1},${y}`)) continue;
      let w = 1;
      while (on.has(`${x + w},${y}`)) w++;
      d += `M${x} ${y}h${w}v1h-${w}Z`;
    }
  }
  return d;
})();

const cut16 = (fill) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="${fill}" shape-rendering="crispEdges" role="img" aria-label="Cyber"><path d="${CUT}"/></svg>`;

// ---- The page icon: the cut on a graphite square, edge to edge. ----
const pageIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" role="img" aria-label="Cyber">
<rect width="16" height="16" rx="3.5" fill="#141414"/>
<path d="${CUT}" fill="#F4F4F4" shape-rendering="crispEdges"/>
</svg>`;

// ---- The app icon. ----
// Apple's macOS grid: an 824-pixel superellipse (exponent 5) in a 1024 canvas.
function squircle(cx, cy, a, e = 5, steps = 240) {
  let d = "";
  for (let i = 0; i <= steps; i++) {
    const t = (i / steps) * 2 * Math.PI;
    const c = Math.cos(t);
    const s = Math.sin(t);
    const x = cx + a * Math.sign(c) * Math.abs(c) ** (2 / e);
    const y = cy + a * Math.sign(s) * Math.abs(s) ** (2 / e);
    d += `${i ? "L" : "M"}${n(x)} ${n(y)}`;
  }
  return d + "Z";
}
const SQ = squircle(512, 512, 412);

const DIE_GREEN = "#79DC62";
function appIcon(uid) {
  const s = 10.4;
  const depth = 2.2;
  const ox = n(512 - 32 * s);
  const oy = n(512 - (32 + depth / 2) * s);
  const steps = [1, 2, 3, 4, 5, 6].map((k) => n((depth * k) / 6));
  const slab = (d, fill) => steps.map((dy) => `<path d="${d}" transform="translate(0 ${dy})" fill="${fill}"/>`).join("");
  const lit = (d, fill, id, rim) =>
    `<clipPath id="${id}${uid}"><path d="${d}"/></clipPath><path d="${d}" fill="${fill}"/><path d="${d}" fill="none" stroke="#FFFFFF" stroke-opacity="${rim}" stroke-width=".7" clip-path="url(#${id}${uid})"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" role="img" aria-label="Cyber">
<defs>
<linearGradient id="bg${uid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#262626"/><stop offset=".5" stop-color="#111111"/><stop offset="1" stop-color="#070707"/></linearGradient>
<radialGradient id="sheen${uid}" cx="50%" cy="0%" r="75%"><stop offset="0" stop-color="#FFFFFF" stop-opacity=".09"/><stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/></radialGradient>
<radialGradient id="ambient${uid}" cx="50%" cy="54%" r="42%"><stop offset="0" stop-color="#5FB346" stop-opacity=".16"/><stop offset="1" stop-color="#5FB346" stop-opacity="0"/></radialGradient>
<clipPath id="clip${uid}"><path d="${SQ}"/></clipPath>
<filter id="drop${uid}" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="14"/></filter>
<filter id="soft${uid}" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="1.6"/></filter>
<filter id="halo${uid}" x="-150%" y="-150%" width="400%" height="400%"><feGaussianBlur stdDeviation="5"/></filter>
<linearGradient id="face${uid}" gradientUnits="userSpaceOnUse" x1="0" y1="14" x2="0" y2="50"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#D2D2D2"/></linearGradient>
<linearGradient id="pin${uid}" gradientUnits="userSpaceOnUse" x1="0" y1="6" x2="0" y2="58"><stop offset="0" stop-color="#C9C9C9"/><stop offset="1" stop-color="#A3A3A3"/></linearGradient>
<linearGradient id="side${uid}" gradientUnits="userSpaceOnUse" x1="0" y1="6" x2="0" y2="61"><stop offset="0" stop-color="#7C7C7C"/><stop offset="1" stop-color="#424242"/></linearGradient>
<linearGradient id="die${uid}" gradientUnits="userSpaceOnUse" x1="0" y1="26" x2="0" y2="38"><stop offset="0" stop-color="#9AEE80"/><stop offset="1" stop-color="#5FBF48"/></linearGradient>
</defs>
<path d="${SQ}" transform="translate(0 14)" fill="#000" opacity=".55" filter="url(#drop${uid})"/>
<path d="${SQ}" fill="url(#bg${uid})"/>
<g clip-path="url(#clip${uid})">
<rect width="1024" height="1024" fill="url(#sheen${uid})"/>
<rect width="1024" height="1024" fill="url(#ambient${uid})"/>
<g transform="translate(${ox} ${oy}) scale(${s})">
<path d="${MARK_D}" transform="translate(0 ${n(depth + 1.6)})" fill="#000" opacity=".8" filter="url(#soft${uid})"/>
<path d="${DIE}" fill="#5FB346" opacity=".7" filter="url(#halo${uid})"/>
${slab(`${BODY} ${PINS}`, `url(#side${uid})`)}
${slab(DIE, "#2E6B25")}
${lit(PINS, `url(#pin${uid})`, "pins", 0.22)}
${lit(BODY, `url(#face${uid})`, "body", 0.55)}
${lit(DIE, `url(#die${uid})`, "dief", 0.55)}
</g>
</g>
<path d="${SQ}" fill="none" stroke="#FFFFFF" stroke-opacity=".12" stroke-width="3" transform="translate(512 512) scale(.996) translate(-512 -512)"/>
</svg>`;
}

// At 16 and 32 pixels the icon is flat and fills its square, so the drawing
// lands on whole pixels: the 16-pixel cut at 16, the 64-unit mark at 32 (two
// units a pixel). Depth turns to noise at that size, and Apple's 824-of-1024
// inset would put the art between pixels.
function appIconFlat(px) {
  const vb = px <= 16 ? 16 : 64;
  const r = vb * (3.5 / 16);
  const art =
    px <= 16
      ? `<path d="${CUT}" fill="#F4F4F4"/><path d="M8 6h4v4h-4Z" fill="${DIE_GREEN}"/>`
      : `<path d="${BODY} ${PINS}" fill="#F4F4F4"/><path d="${DIE}" fill="${DIE_GREEN}"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${vb} ${vb}" shape-rendering="crispEdges" role="img" aria-label="Cyber">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#202020"/><stop offset="1" stop-color="#060606"/></linearGradient></defs>
<rect width="${vb}" height="${vb}" rx="${r}" fill="url(#g)" shape-rendering="geometricPrecision"/>
${art}
</svg>`;
}

// Run as a script, it writes the files; imported (brand/icons/check.mjs), it
// only gives the geometry.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  write("cyber-mark.svg", mark("currentColor"));
  write("cyber-mark-dark.svg", mark("#F4F4F4"));
  write("cyber-mark-light.svg", mark("#0B0B0B"));
  write("cyber-icon.svg", pageIcon);
  write("cyber-mark-16.svg", cut16("currentColor"));
  write("cyber-app-icon.svg", appIcon("a"));
  write("icons/app-icon-16.svg", appIconFlat(16));
  write("icons/app-icon-32.svg", appIconFlat(32));
}
