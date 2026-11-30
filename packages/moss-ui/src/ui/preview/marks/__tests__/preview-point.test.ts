/**
 * The shell's half of pointing: the label it draws and the toggle's command.
 */
import { describe, expect, test, vi } from 'vitest';
import { isPointPick, isPointSticky, onPointSticky, pointLabel, setPointSticky } from '../preview-point';

describe('pointLabel', () => {
  test('names the thing, its file and its line', () => {
    expect(pointLabel({ kind: 'body-line', line: 2, element: 'h1' }, 'posts/index.md')).toBe('Heading · index.md:2');
    expect(pointLabel({ kind: 'body-range', startLine: 4, endLine: 9, element: 'section.moss-hero' }, 'index.md')).toBe('Hero · index.md:4–9');
    expect(pointLabel({ kind: 'body-line', line: 7, element: 'p', path: 'notes/first.md' }, 'index.md')).toBe('Paragraph · first.md:7');
  });

  test('counts the frontmatter the editor shows as fields, so the line is the line in the file', () => {
    expect(pointLabel({ kind: 'body-line', line: 1, element: 'h2' }, 'index.md', 3)).toBe('Heading · index.md:4');
    expect(pointLabel({ kind: 'body-range', startLine: 5, endLine: 9, element: 'div.moss-grid' }, 'index.md', 3)).toBe('Columns · index.md:8–12');
  });

  test('a field is named by itself and has no line; a page alone names its file', () => {
    expect(pointLabel({ kind: 'frontmatter', field: 'date' }, 'index.md')).toBe('date · index.md');
    expect(pointLabel({ kind: 'page', path: 'about.md' }, 'index.md')).toBe('Page · about.md');
    expect(pointLabel({ kind: 'body-line', line: 3, element: 'li' }, null)).toBe('Line');
  });
});

test('isPointPick takes only a pick with a target', () => {
  expect(isPointPick({ type: 'moss-point-pick', target: { kind: 'body-line', line: 1 } })).toBe(true);
  expect(isPointPick({ type: 'moss-point-pick' })).toBe(false);
  expect(isPointPick({ type: 'moss-source-target', target: { kind: 'body-line' } })).toBe(false);
});

test('the toggle command tells its listeners once per change', () => {
  const heard = vi.fn();
  const off = onPointSticky(heard);
  setPointSticky(true);
  setPointSticky(true);
  expect(isPointSticky()).toBe(true);
  setPointSticky(false);
  off();
  setPointSticky(true);
  expect(heard.mock.calls).toEqual([[true], [false]]);
  setPointSticky(false);
});
