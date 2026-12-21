/**
 * Which starters get a preloaded guest iframe, given how many starters
 * exist and which one is currently previewed.
 *
 * Every available starter gets its own guest the instant the picker opens
 * — a poster, and a live iframe once its starter is `ready`, so there is a
 * memory cost per guest, but below the cap it buys an instant, flicker-free
 * switch between any two cards. Past the cap, only the previewed starter
 * and its immediate neighbours get one — enough that Up/Down always lands
 * on an already-present guest, without holding a live page per starter in
 * a list nobody but the previewed neighbourhood is looking at.
 */
export const PRELOAD_CAP = 6;

export function preloadIndices(previewedIndex: number, count: number, cap: number = PRELOAD_CAP): number[] {
  if (count <= cap) {
    return Array.from({ length: count }, (_, i) => i);
  }
  const indices: number[] = [];
  for (const i of [previewedIndex - 1, previewedIndex, previewedIndex + 1]) {
    if (i >= 0 && i < count) indices.push(i);
  }
  return indices;
}
