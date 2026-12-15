#!/usr/bin/env python3
"""Check what scripts/render.sh wrote: a real image and a sane element tree for each.

    python3 -I check-renders.py <output dir> <scale> <number of renders>

The checks are the ones that catch a blank or broken render without a person:
the PNG has the window's size at the scale, is not one flat colour, and the tree
has no Rune warnings and holds the top bar and the section tabs.
"""
import json
import struct
import sys
import zlib
from pathlib import Path

WINDOW = (1280, 760)
# Home's collapsed layout is rendered at the window's least size (880 by 600).
SMALL = (880, 600)
PARTS = (1440, 1000)
PANEL = (420, 440)


def png_size(data):
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    return struct.unpack(">II", data[16:24])


def distinct_colours(data):
    """The number of distinct values among a sample of the PNG's decoded bytes (the console look is
    greys, so the sample is large enough to reach the edges and the text)."""
    pos, idat = 8, b""
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos : pos + 8])
        if kind == b"IDAT":
            idat += data[pos + 8 : pos + 8 + n]
        pos += 12 + n
    raw = zlib.decompress(idat)
    return len(set(raw[:: max(1, len(raw) // 65536)]))


def keys(tree):
    out = []
    for el in tree.get("elements", []):
        if isinstance(el, dict) and el.get("key"):
            out.append(el["key"])
    return out


STEPS = ("Install", "Agents", "Read", "Draft", "Keep", "Hooks", "Nightly")
FOOT = 72
RETURN_PRESSES = (
    "welcome-hello",
    "welcome-arriving",
    "welcome-done",
    "welcome-install",
    "welcome-engine",
    "welcome-detect",
    "welcome-keep",
)
RETURN_HELD = ("welcome-keep-rest", "welcome-keep-stopped")


def find(node, key):
    if not isinstance(node, dict):
        return None
    if node.get("key") == key:
        return node
    for child in node.get("children", []):
        hit = find(child, key)
        if hit:
            return hit
    return None


def welcome_frame(png, tree, size, scale):
    """The frame every Welcome step shares: the mark, the word and (from 1 100 points wide) the
    version in the top bar, the step bar from Install on and never on Hello, the footer fixed at 72
    points across the window's foot with the resume line and the main button (a return keycap in it
    only where Return presses it), and the headline first in the words, on the same top line as
    the evidence."""
    problems = []
    root = tree.get("accessibility", {})
    hello = png.name.startswith(("welcome-hello", "welcome-arriving", "welcome-done"))
    bar = find(root, "welcome/capsule")
    if hello:
        if bar:
            problems.append(f"{png.name}: Hello shows the step bar")
    elif not bar:
        problems.append(f"{png.name}: no step bar (Setup steps)")
    else:
        got = tuple(c.get("name", "").split(",")[0] for c in bar.get("children", []))
        if bar.get("name") != "Setup steps" or got != STEPS:
            problems.append(f"{png.name}: the step bar names {got}")
    top = find(root, "welcome/top-bar")
    if not top or not find(top, "welcome/brand"):
        problems.append(f"{png.name}: no mark and word in the top bar")
    elif (find(top, "welcome/version") is not None) != (size[0] >= 1100):
        problems.append(f"{png.name}: the version chip is wrong for a {size[0]}-point window")
    foot = find(root, "welcome/foot")
    drawn = any(
        e.get("key") == "welcome/primary/return" and "welcome%2Ffoot" in e.get("path", "")
        for e in tree.get("elements", [])
    )
    presses = png.name.startswith(RETURN_PRESSES) and not png.name.startswith(RETURN_HELD)
    if foot and drawn != presses:
        problems.append(f"{png.name}: the return keycap is not where Return presses the primary")
    if not foot:
        problems.append(f"{png.name}: no footer")
    elif [round(v) for v in foot["bounds"]] != [0, size[1] - FOOT, size[0], FOOT]:
        problems.append(f"{png.name}: the footer is at {foot['bounds']}")
    for key in ("welcome/primary",) + (() if png.name.startswith("welcome-done") else ("welcome/resume",)):
        if not find(foot, key):
            problems.append(f"{png.name}: no {key} in the footer")
    headline = find(root, "welcome/headline")
    panel = find(root, "welcome/evidence-panel")
    if not headline or not panel:
        problems.append(f"{png.name}: no headline or evidence panel")
    elif round(headline["bounds"][1]) != round(panel["bounds"][1]):
        problems.append(f"{png.name}: the words and the evidence start on different lines")
    elif find(foot, "welcome/leave") is None and not png.name.startswith(
        ("welcome-keep", "welcome-deliver-done", "welcome-deliver-seen", "welcome-done")
    ):
        problems.append(f"{png.name}: no leave button in the footer")
    return problems


STILL = "Your agents remember."


def hello_name(png, tree):
    """Hello's second line reads as the still sentence in every render. Under Reduce Motion it is that
    sentence drawn still; otherwise it is the typed name and its caret, drawn over the same line."""
    problems = []
    root = tree.get("accessibility", {})
    drawn = keys(tree)
    still = "-still-" in png.name
    first = find(root, "welcome/headline")
    then = find(root, "welcome/headline/then")
    if not first or first.get("name") != "Correct an agent once.":
        problems.append(f"{png.name}: Hello's headline is not 'Correct an agent once.'")
    if not then or then.get("name") != STILL:
        problems.append(f"{png.name}: Hello's second line does not read '{STILL}'")
    for key in ("welcome/headline/name", "welcome/headline/caret"):
        if (key in drawn) == still:
            problems.append(f"{png.name}: {key} is {'drawn' if still else 'missing'}")
    return problems


def main():
    out, scale, expected = Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
    problems = []
    pngs = sorted(out.glob("*.png"))
    if len(pngs) != expected:
        problems.append(f"expected {expected} renders, found {len(pngs)}")
    for png in pngs:
        data = png.read_bytes()
        size = png_size(data)
        if png.name.startswith("menu-panel"):
            want = PANEL
        elif png.name.startswith("home-small") or "-small-" in png.name:
            want = SMALL
        elif png.name.startswith("parts"):
            want = PARTS
        else:
            want = WINDOW
        if size != (want[0] * scale, want[1] * scale):
            problems.append(f"{png.name}: size {size}")
        if distinct_colours(data) < 8:
            problems.append(f"{png.name}: looks blank")
        tree = json.loads(png.with_suffix(".json").read_text())
        if tree.get("warnings"):
            problems.append(f"{png.name}: Rune warnings {tree['warnings']}")
        names = json.dumps(tree.get("accessibility", {}))
        # An open sheet is modal: the tree holds the sheet alone, behind it nothing is reachable.
        if png.name.startswith("welcome"):
            leaves = {
                "welcome-counting": "Skip drafting",
                "welcome-ranked": "Skip drafting",
                "welcome-draft": "Stop drafting",
                "welcome-draft-start": "Skip drafting",
                "welcome-keep": "Review hooks",
                "welcome-keep-rest": "Review hooks",
                "welcome-keep-stopped": "Review hooks",
                "welcome-keep-done": "Review hooks",
                "welcome-deliver": "Skip hooks",
                "welcome-deliver-done": "Set a schedule",
                "welcome-deliver-seen": "Set a schedule",
                "welcome-schedule": "Skip nightly",
            }
            leaf = max((k for k in leaves if png.name.startswith(k)), key=len, default=None)
            leave = leaves.get(leaf, "Skip setup")
            resume = '"Quit any time. Cyber picks up here."'
            if png.name.startswith("welcome-keep") and not png.name.startswith("welcome-keep-done"):
                resume = json.dumps("\u2190 \u2192 to move \u00b7 \u232b dismiss \u00b7 E edit")
            needs = (f'"{leave}"', resume)
            if png.name.startswith("welcome-done"):
                needs = ('"Open Cyber"', '"Read the docs"')
            engine = {
                "welcome-engine-old": ("Cyber needs an update.", "Update engine", "Check again"),
                "welcome-engine-broken": ("Cyber didn't start.", "Try again", "Details"),
                "welcome-install": ("Add Cyber to your terminal.", "Add to terminal", "Copy line"),
                "welcome-install-brew": ("Cyber needs an update.", "Update engine", "Check again"),
                "welcome-install-translocated": ("Move Cyber to Applications.", "Add to terminal"),
            }
            kind = max((k for k in engine if png.name.startswith(k)), key=len, default=None)
            if kind:
                needs += tuple(f'"{w}"' for w in engine[kind])
            problems += welcome_frame(png, tree, want, scale)
            if png.name.startswith("welcome-hello"):
                problems += hello_name(png, tree)
        elif png.name.startswith("menu-panel"):
            needs = ('"Open Cyber"', '"Quit Cyber"')
        elif png.name.startswith("search"):
            needs = ('"Search"',)
        elif png.name.startswith("memory-narrow-sheet"):
            needs = ('"Done"',)
        elif png.name.startswith(("memory-narrow", "activity-narrow")):
            needs = ('"Sections"', '"Search"')
        elif png.name.startswith("home-checks"):
            needs = ('"Run checks"',)
        elif png.name.startswith("home-rules"):
            needs = ('"Done"',)
        elif png.name.startswith(("loadout-sheet", "sheet-zoom", "settings-instincts-sheet", "settings-instincts-undo")):
            # The chip sheets are modal too; Cancel is their first button.
            needs = ('"Cancel"',)
            if png.name.startswith("loadout-sheet-on"):
                needs += ('"Turn on chips"',)
        else:
            if "-zoom-out-small-" in png.name:
                needs = ('"Sections"', '"Search"', '"Repositories"')
                if png.name.startswith("settings"):
                    needs = ('"Search"',)
            elif "-small-" in png.name:
                needs = ('"Show sidebar"', '"Search"')
            else:
                needs = ('"Sections"', '"Search"', '"Repositories"')
            if png.name.startswith("loadout-empty-off"):
                needs += ('"Chips are off.', '"Turn on chips"')
            elif png.name.startswith("loadout-empty-on"):
                needs += ('"Make your first chip.', '"New chip"')
        for need in needs:
            if need not in names:
                problems.append(f"{png.name}: no {need} in the accessibility tree")
    for p in problems:
        print("FAIL", p)
    if problems:
        sys.exit(1)
    print(f"ok: {len(pngs)} renders checked")


main()
