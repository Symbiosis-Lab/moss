// moss holds `About 2.md` and `About (1).md` back beside `About.md` as a cloud drive's copy of it, unless each has a uid of
// its own (moss: build/render/drive_copies.rs). No drive syncs this folder, so here such a name is always a page the reader
// made. A name marked `(conflicted copy …)` moss holds back whatever its uid, here as in the app.
const NUMBERED = /(?: \d+| \(\d+\))(?=\.md$)/;
const uidFor = (f) => [...f].reduce((h, c) => Math.imul(h ^ c.codePointAt(0), 16777619) >>> 0, 2166136261).toString(16).padStart(8, '0');

/** What the engine reads for each file: the reader's own text, with a uid added to the files of such a pair that have none. */
export function asOwnPages(texts) {
  const pairs = new Set(Object.keys(texts).flatMap((f) => { const original = f.replace(NUMBERED, ''); return original !== f && original in texts ? [f, original] : []; }));
  return (f, t) => {
    if (!pairs.has(f)) return t;
    const head = /^---\n(?:[\s\S]*?\n)?---(?:\n|$)/.exec(t)?.[0];
    if (!head) return `---\nuid: ${uidFor(f)}\n---\n\n${t}`;
    return /^uid:/m.test(head) ? t : `---\nuid: ${uidFor(f)}\n${t.slice(4)}`;
  };
}
