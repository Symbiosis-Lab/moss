// The one owner of "replace what sits between two marker comments", for the
// scripts that generate a block inside a hand-written document.

/** `doc` with everything from `start` through `end` replaced by `block`; throws when the markers are missing or out of order. */
export function replaceMarkedBlock(doc, block, start, end) {
  const a = doc.indexOf(start);
  const b = doc.indexOf(end);
  if (a < 0 || b < a) throw new Error(`marker block not found: expected ${start} … ${end}`);
  return doc.slice(0, a) + block + doc.slice(b + end.length);
}
