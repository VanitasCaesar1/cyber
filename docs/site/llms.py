"""Writes the site's files for language models (https://llmstxt.org).

    python3 -I docs/site/llms.py <docs/site> <out>

From the docs' sources (docs/site/src, in the order of SUMMARY.md) it writes:

    out/llms.txt         the project in one paragraph, then every docs page
                         as a link to its Markdown copy, under SUMMARY.md's
                         part headings
    out/llms-full.txt    every docs page, whole, in that order
    out/docs/<page>.md   each page's Markdown beside its HTML, with mdBook's
                         {{#include}} lines replaced by the file they name

It then checks that every link in llms.txt names a file it wrote.
"""

import re
import sys
from pathlib import Path

SITE = "https://cyber.vestapowered.in/"
INCLUDE = re.compile(r"^\{\{#include\s+([^}\s]+)\s*\}\}\s*$", re.M)
LINK = re.compile(r"\[([^\]]+)\]\(([^)]+\.md)\)")


def expand(path: Path) -> str:
    text = path.read_text(encoding="utf-8")

    def one(m: re.Match) -> str:
        target = (path.parent / m.group(1)).resolve()
        if not target.is_file():
            sys.exit(f"llms: {path} includes {m.group(1)}, which does not exist")
        return expand(target)

    return INCLUDE.sub(one, text)


def outline(summary: str):
    part = None
    for line in summary.splitlines():
        if line.startswith("# ") and line.strip() != "# Summary":
            part = line[2:].strip()
            continue
        m = LINK.search(line)
        if m:
            yield part, m.group(1), m.group(2)


def first_sentence(text: str) -> str:
    for block in re.split(r"\n\s*\n", text):
        block = block.strip()
        if not block or block.startswith(("#", "|", "```", "<", "-", "*", ">")):
            continue
        plain = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", " ".join(block.split()))
        plain = plain.replace("**", "")
        for sentence in re.findall(r".+?[.!?](?=\s|$)", plain) or [plain]:
            sentence = sentence.strip()
            if len(sentence) >= 40:
                return sentence if len(sentence) <= 200 else sentence[:197].rstrip() + "..."
    return ""


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit("usage: llms.py <docs/site> <out>")
    site, out = Path(sys.argv[1]), Path(sys.argv[2])
    src = site / "src"
    pages = list(outline((src / "SUMMARY.md").read_text(encoding="utf-8")))
    intro = expand(src / "introduction.md")

    index = [
        "# Cyber",
        "",
        "> One brain, many agents. Cyber reads the sessions your coding agents "
        "(Claude Code, Codex, Cursor, Gemini CLI, OpenCode and others) leave on "
        "your machine, drafts rules from the corrections you made, has a second "
        "model check each rule, and starts every new session with the rules you kept. "
        "It runs locally, is written in Rust and is MIT licensed.",
        "",
        "Every page below is the Markdown source of a page of the docs at "
        f"{SITE}docs/. All of them in one file: {SITE}llms-full.txt. "
        "Source and releases: https://github.com/VanitasCaesar1/cyber.",
    ]
    full = []
    written = set()
    part_seen = object()
    for part, title, rel in pages:
        text = expand(src / rel).rstrip() + "\n"
        dest = out / "docs" / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(text, encoding="utf-8")
        written.add(f"docs/{rel}")
        if part != part_seen:
            index += ["", f"## {part or 'Overview'}", ""]
            part_seen = part
        about = first_sentence(text)
        index.append(f"- [{title}]({SITE}docs/{rel})" + (f": {about}" if about else ""))
        full += [f"<!-- {SITE}docs/{rel} -->", "", text, ""]

    (out / "llms.txt").write_text("\n".join(index) + "\n", encoding="utf-8")
    (out / "llms-full.txt").write_text("\n".join(full), encoding="utf-8")

    for url in re.findall(r"\]\((https://[^)]+)\)", (out / "llms.txt").read_text(encoding="utf-8")):
        rel = url[len(SITE):] if url.startswith(SITE) else None
        if rel is None or rel not in written or not (out / rel).is_file():
            sys.exit(f"llms: llms.txt links {url}, which the build did not write")
    if not intro.strip():
        sys.exit("llms: the introduction is empty")
    print(f"llms: llms.txt with {len(pages)} pages, llms-full.txt, and a Markdown copy of each page")


if __name__ == "__main__":
    main()
