"""Inventory of a Framer-published page.

Usage: python3 -I phase0.py <page.html> <outdir> [--head] [--modules]

Writes:
  outline.tsv   depth, breakpoints visible, tag, data-framer-name (document order, named layers only)
  media.tsv     source (html|module), type, breakpoints, bytes (with --head), chapter (nearest depth<=4 named layer),
                nearest named layer, URL — the input media_probe.py reads
  modules.txt   unique .mjs / .json URLs
With --modules, downloads every module into <outdir>/modules/ and appends the media URLs that appear only in
code (source=module, no layer): a page bundle can reference more media than its HTML.
Breakpoints: P/T/D/W in ascending min-width (phone, tablet, desktop, wide), read from the page's @media rules.
Framer server-renders every breakpoint variant; an element inside an `ssr-variant`
wrapper is visible only on breakpoints not named by its `hidden-*` classes.
"""
import html.parser, re, sys, os, urllib.request, collections

def clean(s):
    """A TSV cell cannot hold a tab or newline."""
    return re.sub(r"[\t\r\n]", " ", s)


def breakpoints(h):
    """Map each `.hidden-*` class to P/T/D/W by the min-width of the @media rule that hides it."""
    rules = re.findall(r"@media\s*\(([^{]*)\)\s*\{\s*\.(hidden-[a-z0-9]+)", h)
    found = {}
    for query, cls in rules:
        m = re.search(r"min-width:\s*(\d+)", query)
        found.setdefault(cls, int(m.group(1)) if m else 0)
    ordered = sorted(found.items(), key=lambda kv: kv[1])
    if not ordered:
        print("no Framer breakpoint classes found; every element is counted visible at all breakpoints", file=sys.stderr)
    elif len(ordered) != 4:
        listing = ", ".join(f"{cls} (min-width {w})" for cls, w in ordered)
        print(f"error: expected 4 Framer breakpoint classes, found {len(ordered)}: {listing}", file=sys.stderr)
        sys.exit(2)
    return {cls: letter for letter, (cls, _) in zip("PTDW", ordered)}


UA = {"User-Agent": "Mozilla/5.0 reference-research"}
MEDIA_RE = re.compile(r"https://framerusercontent\.com/(?:images|assets)/[A-Za-z0-9_-]+\.(?:png|jpe?g|webp|gif|svg|mp4|webm|mov)")
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}
ASSET_RE = re.compile(r"https://framerusercontent\.com/(?:images|assets)/[A-Za-z0-9_-]+\.(?:png|jpe?g|webp|gif|svg|mp4|webm|mov|woff2?)|https://fonts\.gstatic\.com/[^\"' )]+\.woff2")


class P(html.parser.HTMLParser):
    def __init__(self, hidden):
        super().__init__(convert_charrefs=True)
        self.hidden = hidden  # hashed class -> breakpoint letter, from breakpoints()
        self.stack = []  # (tag, name or None, visible-set)
        self.outline = []
        self.assets = collections.OrderedDict()
        self.in_body = False

    def visible(self):
        return self.stack[-1][2] if self.stack else frozenset("PTDW")

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "body":
            self.in_body = True
        vis = self.visible()
        cls = a.get("class") or ""
        if "ssr-variant" in cls.split():
            vis = vis - {v for k, v in self.hidden.items() if k in cls.split()}
        name = a.get("data-framer-name")
        if self.in_body and name:
            depth = sum(1 for s in self.stack if s[1])
            self.outline.append((depth, "".join(b for b in "PTDW" if b in vis), tag, name))
        if self.in_body:
            blob = " ".join(v for v in a.values() if v)
            for u in ASSET_RE.findall(blob):
                self.add(u, vis)
        if tag in VOID:
            return
        self.stack.append((tag, name, vis))

    def add(self, u, vis):
        named = [s[1] for s in self.stack if s[1]]
        rec = self.assets.setdefault(u, {"bp": set(), "layer": named[-1] if named else "", "chapter": named[min(len(named), 4) - 1] if named else ""})
        rec["bp"] |= set(vis)

    def handle_endtag(self, tag):
        for i in range(len(self.stack) - 1, -1, -1):
            if self.stack[i][0] == tag:
                del self.stack[i:]
                return


def kind(u):
    ext = u.rsplit(".", 1)[-1].lower()
    return {"jpeg": "jpg"}.get(ext, ext)


def head(u):
    try:
        r = urllib.request.urlopen(urllib.request.Request(u, method="HEAD", headers=UA), timeout=20)
        return r.headers.get("Content-Length") or "?"
    except Exception as e:
        return "ERR:" + type(e).__name__


def main():
    page, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    h = open(page, encoding="utf-8", errors="replace").read()
    hidden = breakpoints(h)
    print("breakpoint classes:", hidden)
    p = P(hidden)
    p.feed(h)
    with open(os.path.join(out, "outline.tsv"), "w") as f:
        f.write("depth\tbp\ttag\tname\n")
        for d, bp, tag, name in p.outline:
            f.write(f"{d}\t{bp}\t{tag}\t{clean(name)}\n")
    mods = sorted(set(re.findall(r"https://framer(?:usercontent)?\.com/[^\"' ]+\.(?:mjs|json)", h)))
    with open(os.path.join(out, "modules.txt"), "w") as f:
        f.write("\n".join(mods) + "\n")
    rows = [("html", u, r["bp"], r["chapter"], r["layer"]) for u, r in p.assets.items()]
    if "--modules" in sys.argv:
        os.makedirs(os.path.join(out, "modules"), exist_ok=True)
        seen = set(p.assets)
        for m in mods:
            body = urllib.request.urlopen(urllib.request.Request(m, headers=UA), timeout=60).read()
            open(os.path.join(out, "modules", m.rsplit("/", 1)[-1]), "wb").write(body)
            for u in sorted(set(MEDIA_RE.findall(body.decode("utf-8", "replace"))) - seen):
                seen.add(u)
                rows.append(("module", u, set(), "", ""))
    with open(os.path.join(out, "media.tsv"), "w") as f:
        f.write("source\ttype\tbp\tbytes\tchapter\tlayer\turl\n")
        for source, u, bps, chapter, layer in rows:
            size = head(u) if "--head" in sys.argv else ""
            bp = "".join(b for b in "PTDW" if b in bps)
            f.write(f"{source}\t{kind(u)}\t{bp}\t{size}\t{clean(chapter)}\t{clean(layer)}\t{u}\n")
    c = collections.Counter((r[0], kind(r[1])) for r in rows)
    print("named layers:", len(p.outline), "| media:", dict(c), "| modules:", len(mods))


main()
