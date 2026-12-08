import { describe, it, expect } from 'vitest';
import { parseEventsJsonl } from '../analytics-events';
import type { EventRow } from '../analytics-events';

describe('parseEventsJsonl', () => {
  it('keeps one row per id when a sync replays a page after a crash', () => {
    const line = (id: number) => JSON.stringify({ id, ts: 1000 + id, path: '/p' });
    // Page 1 appended, crash before the cursor moved, page 1 fetched and appended again, then page 2.
    const raw = [1, 2, 3, 1, 2, 3, 4].map(line).join('\n') + '\n';
    expect(parseEventsJsonl(raw).map((e) => e.id)).toEqual([1, 2, 3, 4]);
  });

  it('returns [] for an empty string', () => {
    expect(parseEventsJsonl('')).toEqual([]);
  });

  it('parses a single valid line with a trailing newline', () => {
    const line = JSON.stringify({ id: 1, ts: 1000, path: '/home' }) + '\n';
    const result = parseEventsJsonl(line);
    expect(result).toHaveLength(1);
    expect(result[0].id).toBe(1);
    expect(result[0].ts).toBe(1000);
    expect(result[0].path).toBe('/home');
  });

  it('parses a single valid line without a trailing newline', () => {
    const line = JSON.stringify({ id: 2, ts: 2000, path: '/about' });
    const result = parseEventsJsonl(line);
    expect(result).toHaveLength(1);
    expect(result[0].id).toBe(2);
  });

  it('parses two valid lines and returns them in file order', () => {
    const lines = [
      JSON.stringify({ id: 1, ts: 1000, path: '/a' }),
      JSON.stringify({ id: 2, ts: 2000, path: '/b' }),
    ].join('\n');
    const result = parseEventsJsonl(lines);
    expect(result).toHaveLength(2);
    expect(result[0].id).toBe(1);
    expect(result[1].id).toBe(2);
  });

  it('skips a malformed line in the middle, returns other events', () => {
    const lines = [
      JSON.stringify({ id: 1, ts: 1000, path: '/a' }),
      '{not valid json',
      JSON.stringify({ id: 3, ts: 3000, path: '/c' }),
    ].join('\n');
    const result = parseEventsJsonl(lines);
    expect(result).toHaveLength(2);
    expect(result[0].id).toBe(1);
    expect(result[1].id).toBe(3);
  });

  it('skips a line with valid JSON but missing `id` field', () => {
    const line = JSON.stringify({ ts: 1000, path: '/home' });
    expect(parseEventsJsonl(line)).toEqual([]);
  });

  it('skips a line where `id` has the wrong type (string instead of number)', () => {
    const line = JSON.stringify({ id: '42', ts: 1000, path: '/home' });
    expect(parseEventsJsonl(line)).toEqual([]);
  });

  it('skips a line where `ts` has the wrong type', () => {
    const line = JSON.stringify({ id: 1, ts: '1000', path: '/home' });
    expect(parseEventsJsonl(line)).toEqual([]);
  });

  it('skips a line where `path` has the wrong type', () => {
    const line = JSON.stringify({ id: 1, ts: 1000, path: 42 });
    expect(parseEventsJsonl(line)).toEqual([]);
  });

  it('skips blank lines (empty or whitespace only)', () => {
    const lines = [
      JSON.stringify({ id: 1, ts: 1000, path: '/a' }),
      '',
      '   ',
      JSON.stringify({ id: 2, ts: 2000, path: '/b' }),
    ].join('\n');
    const result = parseEventsJsonl(lines);
    expect(result).toHaveLength(2);
  });

  it('defaults all optional fields to null when absent', () => {
    const line = JSON.stringify({ id: 1, ts: 1000, path: '/home' });
    const result = parseEventsJsonl(line);
    expect(result).toHaveLength(1);
    const e = result[0];
    expect(e.referrer).toBeNull();
    expect(e.country).toBeNull();
    expect(e.browser).toBeNull();
    expect(e.os).toBeNull();
    expect(e.screen).toBeNull();
    expect(e.utmSource).toBeNull();
    expect(e.utmMedium).toBeNull();
    expect(e.event).toBeNull();
  });

  it('round-trips a fully populated event exactly', () => {
    const full: EventRow = {
      id: 42,
      ts: 1776000000,
      path: '/articles/hello-world',
      referrer: 'https://twitter.com',
      country: 'US',
      browser: 'Chrome',
      os: 'macOS',
      screen: 'desktop',
      utmSource: 'newsletter',
      utmMedium: 'email',
      event: 'click',
      visitor: 'a1b2c3d4e5f60718',
      utmCampaign: 'spring',
      kind: 'click',
      scroll: null,
      visible: null,
    };
    const line = JSON.stringify(full);
    const result = parseEventsJsonl(line);
    expect(result).toHaveLength(1);
    expect(result[0]).toEqual(full);
  });

  it('skips lines where the parsed value is a JSON array (not an object)', () => {
    const line = JSON.stringify([1, 2, 3]);
    expect(parseEventsJsonl(line)).toEqual([]);
  });

  it('skips lines where the parsed value is a JSON string', () => {
    const line = JSON.stringify('hello');
    expect(parseEventsJsonl(line)).toEqual([]);
  });

  it('skips lines where the parsed value is null', () => {
    expect(parseEventsJsonl('null')).toEqual([]);
  });
});

describe('visitor field', () => {
  it('keeps a string visitor code and nulls a missing or non-string one', () => {
    const raw = [
      '{"id":1,"ts":100,"path":"/","visitor":"a1b2c3d4e5f60718"}',
      '{"id":2,"ts":101,"path":"/","visitor":null}',
      '{"id":3,"ts":102,"path":"/"}',
      '{"id":4,"ts":103,"path":"/","visitor":42}',
    ].join('\n');
    expect(parseEventsJsonl(raw).map((r) => r.visitor)).toEqual([
      'a1b2c3d4e5f60718',
      null,
      null,
      null,
    ]);
  });
});

describe('row kind', () => {
  it('reads a row without a kind the way the server types it: no event is a pageview, an event is a click', () => {
    const raw = [
      '{"id":1,"ts":100,"path":"/","event":null}',
      '{"id":2,"ts":101,"path":"/","event":"signup"}',
    ].join('\n');
    expect(parseEventsJsonl(raw).map((r) => r.kind)).toEqual(['pageview', 'click']);
  });

  it('leaves out a row whose kind this app has no table for', () => {
    expect(parseEventsJsonl('{"id":1,"ts":100,"path":"/","kind":"search"}')).toEqual([]);
  });

  it('keeps the kind, scroll, time on screen and campaign the server sent', () => {
    const raw = '{"id":1,"ts":100,"path":"/a","event":null,"kind":"engage","scroll":75,"visible":"10-30s","utmCampaign":"spring"}';
    const [row] = parseEventsJsonl(raw);
    expect(row).toMatchObject({ kind: 'engage', scroll: 75, visible: '10-30s', utmCampaign: 'spring' });
  });
});
