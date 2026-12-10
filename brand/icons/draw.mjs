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
//   brand/cyber-app-icon.svg     the macOS app icon, 1024 px, in 3D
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

const DIE_GREEN = { t: "#79DC62", l: "#3F8F31", r: "#25581D" };

function ground(uid, glow) {
  return `<defs>
<linearGradient id="bg${uid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#202020"/><stop offset=".55" stop-color="#0E0E0E"/><stop offset="1" stop-color="#060606"/></linearGradient>
<radialGradient id="glow${uid}" cx="50%" cy="58%" r="45%"><stop offset="0" stop-color="#5FB346" stop-opacity="${glow}"/><stop offset="1" stop-color="#000" stop-opacity="0"/></radialGradient>
<clipPath id="clip${uid}"><path d="${SQ}"/></clipPath>
<filter id="blur${uid}" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="14"/></filter>
<linearGradient id="top${uid}" gradientUnits="userSpaceOnUse" x1="0" y1="300" x2="0" y2="760"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#D4D4D4"/></linearGradient>
</defs>
<path d="${SQ}" transform="translate(0 14)" fill="#000" opacity=".55" filter="url(#blur${uid})"/>
<path d="${SQ}" fill="url(#bg${uid})"/>`;
}
const rim = `<path d="${SQ}" fill="none" stroke="#FFFFFF" stroke-opacity=".12" stroke-width="3" transform="translate(512 512) scale(.996) translate(-512 -512)"/>`;

// The chip in 3D: each part is a prism, tilted a little toward the viewer.
const PARTS = (() => {
  const p = [];
  const body = [
    [[24, 14], [54, 14], [54, 22], [18, 22], [18, 20]],
    [[18, 22], [26, 22], [26, 42], [18, 42]],
    [[18, 42], [54, 42], [54, 50], [24, 50], [18, 44]],
  ];
  for (const pts of body) p.push({ pts, top: 0, bottom: -7, kind: "body" });
  p.push({ pts: [[34, 26], [44, 26], [44, 38], [32, 38], [32, 28]], top: 3.5, bottom: -7, kind: "die" });
  for (const c of PIN_X) {
    p.push({ pts: [[c - 2, 6], [c + 2, 6], [c + 2, 14], [c - 2, 14]], top: -3, bottom: -7, kind: "pin" });
    p.push({ pts: [[c - 2, 50], [c + 2, 50], [c + 2, 58], [c - 2, 58]], top: -3, bottom: -7, kind: "pin" });
  }
  for (const c of PIN_Y) {
    p.push({ pts: [[10, c - 2], [18, c - 2], [18, c + 2], [10, c + 2]], top: -3, bottom: -7, kind: "pin" });
  }
  return p;
})();

function inside([px, py], poly) {
  let c = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i];
    const [xj, yj] = poly[j];
    if (yi > py !== yj > py && px < ((xj - xi) * (py - yi)) / (yj - yi) + xi) c = !c;
  }
  return c;
}

function appIcon3d(uid) {
  const s = 10.2;
  const cx = 512 - 33 * s; // the mark's centre, nudged right for the tilt
  const cy = 512 - 32 * s * 0.74 - 14;
  const P = (x, y, z) => [cx + x * s - z * s * 0.3, cy + y * s * 0.74 - z * s * 0.66];
  const pts = (a) => a.map(([x, y]) => `${n(x)},${n(y)}`).join(" ");
  const colour = {
    body: { t: `url(#top${uid})`, l: "#8F8F8F", r: "#3C3C3C" },
    pin: { t: "#CFCFCF", l: "#7A7A7A", r: "#333333" },
    die: DIE_GREEN,
  };
  const sides = [];
  for (const part of PARTS) {
    const a = part.pts;
    for (let i = 0; i < a.length; i++) {
      const A = a[i];
      const B = a[(i + 1) % a.length];
      let nx = B[1] - A[1];
      let ny = -(B[0] - A[0]);
      const len = Math.hypot(nx, ny);
      nx /= len;
      ny /= len;
      const mid = [(A[0] + B[0]) / 2, (A[1] + B[1]) / 2];
      if (inside([mid[0] + nx * 0.05, mid[1] + ny * 0.05], a)) {
        nx = -nx;
        ny = -ny;
      }
      if (!(ny > 0.5 || nx > 0.5)) continue; // only faces turned toward the viewer
      const face = ny > 0.5 ? "l" : "r";
      sides.push({
        depth: mid[1] * 2 - mid[0] * 0.3 + (part.kind === "die" ? 1 : 0),
        poly: [P(A[0], A[1], part.top), P(B[0], B[1], part.top), P(B[0], B[1], part.bottom), P(A[0], A[1], part.bottom)],
        fill: colour[part.kind][face],
      });
    }
  }
  sides.sort((a, b) => a.depth - b.depth);
  const tops = [...PARTS].sort((a, b) => a.top - b.top);
  const shadow = PARTS.map((p) => `<polygon points="${pts(p.pts.map(([x, y]) => P(x + 1.5, y + 1.5, -7)))}"/>`).join("");
  let grid = "";
  for (let k = -40; k <= 110; k += 6) {
    const [a, b, c, d] = [P(k, -40, -7), P(k, 110, -7), P(-40, k, -7), P(110, k, -7)];
    grid += `<line x1="${n(a[0])}" y1="${n(a[1])}" x2="${n(b[0])}" y2="${n(b[1])}"/><line x1="${n(c[0])}" y1="${n(c[1])}" x2="${n(d[0])}" y2="${n(d[1])}"/>`;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" role="img" aria-label="Cyber">
${ground(uid, 0.22)}
<g clip-path="url(#clip${uid})">
<rect width="1024" height="1024" fill="url(#glow${uid})"/>
<g stroke="#FFFFFF" stroke-opacity=".055" stroke-width="2">${grid}</g>
<g fill="#000" opacity=".75" filter="url(#blur${uid})">${shadow}</g>
${sides.map((f) => `<polygon points="${pts(f.poly)}" fill="${f.fill}"/>`).join("\n")}
${tops
  .map(
    (p) =>
      `<polygon points="${pts(p.pts.map(([x, y]) => P(x, y, p.top)))}" fill="${colour[p.kind].t}"${
        p.kind === "pin" ? "" : ' stroke="#FFFFFF" stroke-opacity=".5" stroke-width="1.5"'
      }/>`,
  )
  .join("\n")}
</g>
${rim}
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
      ? `<path d="${CUT}" fill="#F4F4F4"/><path d="M8 6h4v4h-4Z" fill="${DIE_GREEN.t}"/>`
      : `<path d="${BODY} ${PINS}" fill="#F4F4F4"/><path d="${DIE}" fill="${DIE_GREEN.t}"/>`;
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
  write("cyber-app-icon.svg", appIcon3d("a"));
  write("icons/app-icon-16.svg", appIconFlat(16));
  write("icons/app-icon-32.svg", appIconFlat(32));
}
