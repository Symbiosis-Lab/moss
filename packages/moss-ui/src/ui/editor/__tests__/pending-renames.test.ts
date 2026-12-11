import { describe, test, expect } from 'vitest';
import { PendingRenames } from '../session/pending-renames';

const deferred = () => {
  let resolve!: () => void;
  let reject!: (e: Error) => void;
  const promise = new Promise<void>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
};
const tick = () => new Promise((r) => setTimeout(r, 0));

describe('PendingRenames spans', () => {
  test('the hold counts open spans: it lifts only when both overlapping spans end', async () => {
    const moves = new PendingRenames();
    const first = deferred();
    const second = deferred();
    void moves.during([{ from: 'a.md', to: 'b.md' }], () => first.promise);
    void moves.during([{ from: 'a.md', to: 'b.md' }], () => second.promise);
    expect(moves.isOpen).toBe(true);
    first.resolve();
    await tick();
    expect(moves.isOpen).toBe(true);
    second.resolve();
    await tick();
    expect(moves.isOpen).toBe(false);
  });

  test('a span over no pairs still holds', async () => {
    const moves = new PendingRenames();
    const open = deferred();
    const seen: boolean[] = [];
    moves.subscribe(() => seen.push(moves.isOpen));
    void moves.during([], () => open.promise);
    open.resolve();
    await tick();
    expect(seen).toEqual([true, false]);
  });

  test('a rejected command removes its moves: an outside event at the destination gets through', async () => {
    const moves = new PendingRenames();
    await expect(moves.during([{ from: 'a.md', to: 'b.md' }], () => Promise.reject(new Error('refused')))).rejects.toThrow('refused');
    expect(moves.isInFlight('b.md')).toBe(false);
    expect(moves.swallows(['b.md'], [])).toBe(false);
  });

  test('a command that reports failure removes its moves too', async () => {
    const moves = new PendingRenames();
    await moves.during([{ from: 'a.md', to: 'b.md' }], async () => ({ status: 'error' }), (r) => r.status === 'ok');
    expect(moves.isInFlight('b.md')).toBe(false);
  });

  test('a landed move awaits its echo, which retires it', async () => {
    const moves = new PendingRenames();
    await moves.during([{ from: 'a.md', to: 'b.md' }], async () => {});
    expect(moves.isOpen).toBe(false);
    expect(moves.movingFrom('b.md')).toBeNull();
    expect(moves.swallows([], [['a.md', 'b.md']])).toBe(true);
    expect(moves.swallows(['b.md'], [])).toBe(false);
  });

  test('the backstop retires a move whose echo never comes', async () => {
    const moves = new PendingRenames(5);
    await moves.during([{ from: 'a.md', to: 'b.md' }], async () => {});
    expect(moves.isInFlight('b.md')).toBe(true);
    await new Promise((r) => setTimeout(r, 20));
    expect(moves.isInFlight('b.md')).toBe(false);
  });
});

describe('PendingRenames folder moves', () => {
  test("a folder move swallows a descendant's echo by mapping it through the pair", async () => {
    const moves = new PendingRenames();
    await moves.during([{ from: 'posts', to: 'essays' }], async () => {});
    expect(moves.swallows([], [['posts/a.md', 'essays/a.md']])).toBe(true);
    // The descendant's echo does not stand for its siblings': the folder still awaits its own.
    expect(moves.isInFlight('essays/b.md')).toBe(true);
    expect(moves.swallows([], [['posts', 'essays']])).toBe(true);
    expect(moves.isInFlight('essays/b.md')).toBe(false);
  });

  test('a rename of an unrelated path under a similar prefix is not swallowed', async () => {
    const moves = new PendingRenames();
    await moves.during([{ from: 'posts', to: 'essays' }], async () => {});
    expect(moves.swallows([], [['posts-old/a.md', 'posts-new/a.md']])).toBe(false);
  });

  test('movingFrom maps a descendant of a running folder move back to its source', () => {
    const moves = new PendingRenames();
    void moves.during([{ from: 'posts', to: 'essays' }], () => new Promise(() => {}));
    expect(moves.movingFrom('essays/a.md')).toBe('posts/a.md');
    expect(moves.movingFrom('essays')).toBe('posts');
    expect(moves.movingFrom('elsewhere/a.md')).toBeNull();
  });

  test('matching is NFC-normalized for every query', async () => {
    const moves = new PendingRenames();
    const nfc = 'caf\u00e9';
    const nfd = 'cafe\u0301';
    void moves.during([{ from: nfc, to: 'tea' }], () => new Promise(() => {}));
    expect(moves.isInFlight(`${nfd}/a.md`)).toBe(true);
    expect(moves.movingFrom('tea/a.md')).toBe(`${nfc}/a.md`);
    expect(moves.swallows([], [[`${nfd}/a.md`, 'tea/a.md']])).toBe(true);
    expect(moves.swallows([], [[nfd, 'tea']])).toBe(true);
    expect(moves.isInFlight('tea')).toBe(false);
  });
});
