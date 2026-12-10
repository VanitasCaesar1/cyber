// Checks that every copy of Cyber's mark is the mark (docs/designs/cyber-mark.md).
//
//   node brand/icons/check.mjs [repository root]
//
// The mark is drawn by brand/icons/draw.mjs; CI runs it and fails when the
// committed SVGs differ. This checks the copies inlined in pages, which
// draw.mjs doesn't write: each must carry the mark's path exactly, and the
// cyber drawing the mark replaced must appear nowhere.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { MARK_D } from "./draw.mjs";

const root = process.argv[2] || ".";
const read = (f) => readFileSync(join(root, f), "utf8");
const CYBER = "M2167 3229"; // the start of the cyber's path

// Each file that inlines the mark, and how many times.
const copies = {
  "brand/cyber-mark.svg": 1,
  "brand/share-card.html": 1,
  "docs/site/landing.html": 2,
  "docs/site/theme/index.hbs": 1,
  "docs/site/demo/demo.js": 1,
};
const errors = [];
for (const [file, want] of Object.entries(copies)) {
  const text = read(file);
  const got = text.split(`d="${MARK_D}"`).length - 1;
  if (got !== want) errors.push(`${file}: the mark's path ${got} times, expected ${want}`);
  if (text.includes(CYBER)) errors.push(`${file}: still draws the cyber`);
}
for (const file of ["brand/cyber-mark-dark.svg", "brand/cyber-mark-light.svg", "brand/cyber-icon.svg", "README.md"]) {
  if (read(file).includes(CYBER)) errors.push(`${file}: still draws the cyber`);
}
if (errors.length) {
  for (const e of errors) console.error(`check.mjs: ${e}`);
  process.exit(1);
}
const n = Object.values(copies).reduce((a, b) => a + b, 0);
console.log(`mark: ${n} copies in ${Object.keys(copies).length} files, each the mark drawn by brand/icons/draw.mjs; no cyber left`);
