"""Gate for a design-reference source card and the pages it touches.

Usage: python3 -I gate.py <card.md> [other.md ...]
Checks (all files): no hard-wrapped prose paragraph; every relative link resolves; no quotation longer than 200 chars.
Checks (card, first argument): header fields present; required sections present; the asset table has a Basis column
whose every value is observed, inferred or stated.
Exit 1 and print each failure as file:line: reason.
"""
import os, re, sys

HEADER = ["Source:", "Kinds:", "Retrieval terms:", "Status:", "Evidence:"]
SECTIONS = ["## Architecture", "## Assets", "## Style", "## Implementation", "## Reuse boundaries"]
fails = []


def fail(f, n, why):
    fails.append(f"{f}:{n}: {why}")


def prose(line):
    s = line.strip()
    return bool(s) and not re.match(r"^([#>|`]|[-*+] |\d+\. |<!--|\*\*[^*]+:\*\*|_[^_]+:_)", s)


def common(path):
    lines = open(path, encoding="utf-8").read().split("\n")
    fence = False
    for i, l in enumerate(lines, 1):
        if l.strip().startswith("```"):
            fence = not fence
            continue
        if fence:
            continue
        if prose(l) and i < len(lines) and prose(lines[i]) and not l.endswith(("  ", "\\")):
            fail(path, i, "hard-wrapped paragraph (one paragraph must be one line)")
        for target in re.findall(r"\]\(([^)\s]+)\)", l):
            if re.match(r"^(https?:|mailto:|#)", target):
                continue
            p = os.path.normpath(os.path.join(os.path.dirname(path), target.split("#")[0]))
            if not os.path.exists(p):
                fail(path, i, f"broken relative link {target}")
        for q in re.findall(r"“([^”]*)”|\"([^\"]{40,})\"", l):
            text = q[0] or q[1]
            if len(text) > 200:
                fail(path, i, f"quotation of {len(text)} chars (max 200)")
    return lines


def card(path, lines):
    for h in HEADER:
        if h not in "\n".join(lines[:8]):
            fail(path, 1, f"header field missing: {h}")
    for s in SECTIONS:
        if not any(l.startswith(s) for l in lines):
            fail(path, 1, f"section missing: {s}")
    start = next((i for i, l in enumerate(lines) if l.startswith("## Assets")), None)
    if start is None:
        return
    rows = []
    for i in range(start + 1, len(lines)):
        if lines[i].startswith("## "):
            break
        if lines[i].startswith("|"):
            rows.append((i + 1, [c.strip() for c in lines[i].strip("|").split("|")]))
    if not rows:
        fail(path, start + 1, "Assets section has no table")
        return
    head = [c.lower() for c in rows[0][1]]
    if "basis" not in head:
        fail(path, rows[0][0], "asset table needs a Basis column")
        return
    k = head.index("basis")
    for n, cells in rows[2:]:
        v = cells[k].lower() if k < len(cells) else ""
        if not re.fullmatch(r"(observed|inferred|stated)(, (observed|inferred|stated))*", v):
            fail(path, n, f"Basis must be observed/inferred/stated, got '{v}'")


if len(sys.argv) < 2:
    print("usage: gate.py <card.md> [other.md ...]", file=sys.stderr)
    sys.exit(2)
files = sys.argv[1:]
for j, f in enumerate(files):
    ls = common(f)
    if j == 0:
        card(f, ls)
print("\n".join(fails) if fails else f"gate: pass ({len(files)} files)")
sys.exit(1 if fails else 0)
