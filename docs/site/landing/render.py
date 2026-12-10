"""The landing page's data and its checks (docs/designs/landing.md).

The page is a React app in web/ (Vite and Motion), prerendered to
docs/site/landing.html with landing.js and landing.css beside it; all three
are built by `npm run build` in web/ and committed, so the site's build needs
no npm. This script feeds it and checks it:

    python3 -I docs/site/landing/render.py --data    # write web/src/gen.json
    python3 -I docs/site/landing/render.py --check   # fail if gen.json is
                                                     # stale, or if the page
                                                     # strays from capture.txt

gen.json holds what the page takes from the rest of the repository:
  agents    brand/agents/<stem>.svg, kept to viewBox, fill and fill-rule
  mark      the Cyber mark, from brand/hippo-mark.svg
  receipt   the revert receipt in capture.txt

  version   the release, from Cargo.toml, so a version bump leaves gen.json
            stale and asks for a build

--check also fails unless landing.html's build stamp (written by
web/scripts/prerender.mjs) matches the app's inputs and the built files, so
a change to the app without `npm run build`, or a built file changed by
hand, is caught without npm; and it reads every element of landing.html
marked data-cap (the command console and the module scenes) and fails unless
each of its lines, with clock times, dates and ids masked, is part of a line
of capture.txt (capture.sh writes it).
"""
import hashlib
import html
import json
import re
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parents[2]
out_path = root / "docs/site/landing.html"


def fail(msg):
    print(f"landing: {msg}", file=sys.stderr)
    sys.exit(1)


def agent(stem):
    svg = (root / "brand/agents" / f"{stem}.svg").read_text().strip()
    m = re.match(r"<svg([^>]*)>(.*)</svg>", svg, re.S)
    attrs, inner = m.group(1), m.group(2)
    keep = " ".join(
        a for a in re.findall(r'[\w-]+="[^"]*"', attrs)
        if a.split("=")[0] in ("viewBox", "fill", "fill-rule")
    )
    return f'<svg {keep} aria-hidden="true" focusable="false">{inner}</svg>'


AGENTS = ["claude-code", "codex", "gemini-cli", "deepseek", "cursor", "opencode", "muse", "command-code"]


def data():
    mark = (root / "brand/hippo-mark.svg").read_text().strip()
    mpath = re.search(r'<path d="([^"]+)"', mark).group(1)
    mark_svg = (
        '<svg class="mark" viewBox="6 6 52 52" fill="currentColor" aria-hidden="true" '
        f'focusable="false"><path d="{mpath}"/></svg>'
    )
    receipt = re.search(r"^\$ cyber revert (\S+)$", (here / "capture.txt").read_text(), re.M)
    if not receipt:
        fail("capture.txt has no cyber revert line")
    version = re.search(r'^version = "([^"]+)"', (root / "Cargo.toml").read_text(), re.M)
    if not version:
        fail("Cargo.toml has no version line")
    d = {
        "agents": {stem: agent(stem) for stem in AGENTS},
        "mark": mark_svg,
        "receipt": receipt.group(1),
        "version": version.group(1),
    }
    return json.dumps(d, indent=1, ensure_ascii=False) + "\n"


MONTHS = "January|February|March|April|May|June|July|August|September|October|November|December"
DAYS = "Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday"


def mask(text):
    text = re.sub(rf"\b({DAYS}) \d{{1,2}} ({MONTHS})\b", "<DAY>", text)
    text = re.sub(r"\b(Mon|Tue|Wed|Thu|Fri|Sat|Sun) \d{1,2} [A-Z][a-z]{2} \d{4}\b", "<DATE>", text)
    text = re.sub(r"\b\d{4}-\d{2}-\d{2}\b", "<YMD>", text)
    text = re.sub(r"\b\d{2}:\d{2}\b", "<HM>", text)
    text = re.sub(r"\b[0-9A-HJKMNP-TV-Z]{26}\b", "<ULID>", text)
    text = re.sub(r"\b\d+ s\b", "<S>", text)
    text = re.sub(r"\b\d+\.\d KB\b", "<KB>", text)
    return text


def check_capture(page):
    cap_lines = [mask(line.strip()) for line in (here / "capture.txt").read_text().splitlines()]
    bad = []
    seen = 0
    for m in re.finditer(r"<(\w+)[^>]*\bdata-cap\b[^>]*>(.*?)</\1>", page, re.S):
        text = html.unescape(re.sub(r"<[^>]+>", "", m.group(2)))
        for line in text.splitlines():
            line = " ".join(line.split())
            if not line:
                continue
            seen += 1
            want = mask(line)
            if not any(want in " ".join(c.split()) for c in cap_lines):
                bad.append(line)
    if not seen:
        fail("no data-cap text on the page")
    if bad:
        fail("console lines not in capture.txt:\n  " + "\n  ".join(bad))
    return seen


# The app's inputs; the same list as web/scripts/prerender.mjs's.
INPUTS = ["shell.html", "vite.config.ts", "tsconfig.json", "package.json", "package-lock.json", "scripts/prerender.mjs"]


def sha(b):
    return hashlib.sha256(b).hexdigest()


def stamp():
    web = here / "web"
    src = [p.relative_to(web) for p in (web / "src").rglob("*") if p.is_file()]
    files = INPUTS + [p.as_posix() for p in src if not any(part.startswith(".") for part in p.parts)]
    inputs = sha("".join(f"{f}\0{sha((web / f).read_bytes())}\n" for f in sorted(files)).encode())
    site = root / "docs/site"
    return (
        f"<!-- landing build: inputs {inputs}; "
        f"landing.js {sha((site / 'landing.js').read_bytes())}; "
        f"landing.css {sha((site / 'landing.css').read_bytes())} -->"
    )


gen_path = here / "web/src/gen.json"
fresh = data()
if "--check" in sys.argv[1:]:
    if not gen_path.exists() or gen_path.read_text() != fresh:
        fail("docs/site/landing/web/src/gen.json is stale; run npm run build in docs/site/landing/web")
    if not out_path.exists():
        fail("docs/site/landing.html is missing; run npm run build in docs/site/landing/web")
    page = out_path.read_text()
    if page.count('<script src="landing.js" defer></script>') != 1 or ' style="' in page or "<style" in page:
        fail("landing.html must load landing.js once, deferred, and carry no style attribute or element")
    for f in ("landing.js", "landing.css"):
        if not (root / "docs/site" / f).exists():
            fail(f"docs/site/{f} is missing; run npm run build in docs/site/landing/web")
    if stamp() not in page:
        fail("landing.html, landing.js or landing.css is not the build of docs/site/landing/web as it is; run npm run build there")
    if "data:" in (root / "docs/site/landing.css").read_text():
        fail("landing.css inlines a data: URL, which font-src 'self' and img-src 'self' block")
    n = check_capture(page)
    print(f"landing: gen.json is fresh, the build stamp matches, and {n} console lines in landing.html are in capture.txt")
else:
    gen_path.write_text(fresh)
    print(f"wrote {gen_path.relative_to(root)}")
