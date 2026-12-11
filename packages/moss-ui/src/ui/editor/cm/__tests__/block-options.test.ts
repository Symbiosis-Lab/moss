import { describe, expect, test } from 'vitest';
import { blockOptionRows } from '../block-options';

const rowNames = (line: string) => blockOptionRows(line).map((r) => r.label);
const pick = (line: string, row: string, choice: string) => {
  const r = blockOptionRows(line).find((x) => x.label === row);
  const c = r?.choices.find((x) => x.label === choice);
  if (!c) throw new Error(`no ${row} / ${choice} on ${line}`);
  return c.apply(line);
};
const pressed = (line: string, row: string) =>
  blockOptionRows(line).find((x) => x.label === row)?.choices.filter((c) => c.pressed).map((c) => c.label);

describe('blockOptionRows', () => {
  test('each block gets the rows its catalog entry has values for', () => {
    expect(rowNames(':::grid')).toEqual(['Per line', 'Width', 'Scroll sideways']);
    expect(rowNames(':::gallery')).toEqual(['Per line', 'Width']);
    expect(rowNames(':::hero')).toEqual(['Width']);
    expect(rowNames(':::details')).toEqual([]);
    expect(rowNames('plain text')).toEqual([]);
  });

  test('width choices are named in plain words', () => {
    expect(blockOptionRows(':::grid')[1].choices.map((c) => c.label)).toEqual(['Text', 'Wide', 'Page', 'Screen']);
  });

  test('choosing Wide on a grid adds it beside the count', () => {
    expect(pick(':::grid {per-line=3}', 'Width', 'Wide')).toBe(':::grid {per-line=3 wide}');
  });

  test('an option the panel does not know is kept as written', () => {
    expect(pick(':::grid {per-line=3 .plate label="Two words"}', 'Width', 'Page'))
      .toBe(':::grid {per-line=3 .plate label="Two words" page}');
    expect(pick(':::grid {.plate}', 'Scroll sideways', 'On')).toBe(':::grid {.plate scroll}');
  });

  test('one width replaces any other, and Text removes it', () => {
    expect(pick(':::grid {wide}', 'Width', 'Screen')).toBe(':::grid {screen}');
    expect(pick(':::grid {full per-line=2}', 'Width', 'Text')).toBe(':::grid {per-line=2}');
  });

  test('the last width written is the one shown, as the build reads it', () => {
    expect(pressed(':::grid {wide screen}', 'Width')).toEqual(['Screen']);
    expect(pressed(':::grid {full}', 'Width')).toEqual(['Screen']);
    expect(pressed(':::grid', 'Width')).toEqual(['Text']);
  });

  test('a count is written where it already is', () => {
    expect(pick(':::grid 3 {wide}', 'Per line', '4')).toBe(':::grid 4 {wide}');
    expect(pick(':::grid {per-line=2}', 'Per line', '5')).toBe(':::grid {per-line=5}');
    expect(pick(':::grid', 'Per line', '2')).toBe(':::grid {per-line=2}');
    expect(pressed(':::grid 3', 'Per line')).toEqual(['3']);
    expect(pressed(':::grid {per-line=3}', 'Per line')).toEqual(['3']);
    expect(pressed(':::grid {per-line=1:2}', 'Per line')).toEqual(['2']);
    expect(pressed(':::grid 1:2:1', 'Per line')).toEqual(['3']);
    // The count already shown leaves a ratio as typed; another count replaces it.
    expect(pick(':::grid {per-line=1:2}', 'Per line', '2')).toBe(':::grid {per-line=1:2}');
    expect(pick(':::grid 1:2:1 {wide}', 'Per line', '3')).toBe(':::grid 1:2:1 {wide}');
    expect(pick(':::grid {per-line=1:2}', 'Per line', '4')).toBe(':::grid {per-line=4}');
    // Only the first word after the name is a count, as the parser reads it.
    expect(pressed(':::grid wide 3', 'Per line')).toEqual([]);
  });

  test('a gallery that lays itself out in rows or a marquee has no Per line', () => {
    expect(rowNames(':::gallery rows')).toEqual(['Width']);
    expect(rowNames(':::gallery marquee 4')).toEqual(['Width']);
    expect(rowNames(':::gallery 4')).toEqual(['Per line', 'Width']);
  });

  test('a gallery reads a count only as a whole number, so a ratio there presses nothing', () => {
    expect(pressed(':::gallery 1:2', 'Per line')).toEqual([]);
    expect(pressed(':::gallery {per-line=1:2}', 'Per line')).toEqual([]);
    expect(pressed(':::gallery 3', 'Per line')).toEqual(['3']);
  });

  test('Scroll sideways off removes the flag', () => {
    expect(pick(':::grid {scroll wide}', 'Scroll sideways', 'Off')).toBe(':::grid {wide}');
    expect(pressed(':::grid {scroll}', 'Scroll sideways')).toEqual(['On']);
  });

  test('settings that run over several lines get no panel rather than a broken rewrite', () => {
    expect(rowNames(':::grid {per-line=3')).toEqual([]);
  });
});
