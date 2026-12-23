/**
 * Where a new page goes: the folder of the page that is open, or the folder
 * shown last, whatever the frozen breadcrumb still says.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';
import { installPointerEventPolyfill, installCSSEscapePolyfill, priv, dir, file, enterDirMode } from './test-helpers';

installPointerEventPolyfill();
installCSSEscapePolyfill();

const { mockListTree } = vi.hoisted(() => ({ mockListTree: vi.fn() }));

vi.mock('../../../engine', () => ({
  engine: {
    listTree: mockListTree,
    getProjectPath: vi.fn().mockResolvedValue({ status: 'ok', data: '/Users/me/Sites/blog' }),
    resolveUrlForFile: vi.fn().mockResolvedValue({ status: 'ok', data: '/' }),
  },
}));

import { FileTree } from '../controller';
import { EntryRegistry } from '../../entry-registry';
import { resolveCreateTarget } from '../../path-domain';

const ROOT = '/Users/me/Sites/blog';

describe('the folder a new page is created in', () => {
  let fileTree: FileTree;
  let container: HTMLElement;

  const target = (): string => {
    const anchor = fileTree.createAnchor!;
    return resolveCreateTarget(anchor.path, anchor.isDir);
  };

  beforeEach(async () => {
    mockListTree.mockResolvedValue({
      status: 'ok',
      data: dir(ROOT, [
        file('index.md'),
        dir('獎項', [dir('獎項/漫畫獎', [file('獎項/漫畫獎/漫畫獎.md')])]),
        dir('drafts', []),
        dir('.moss', [file('.moss/theme.css')]),
      ], { name: 'blog' }),
    });
    fileTree = new FileTree(new EntryRegistry());
    container = document.createElement('div');
    document.body.appendChild(container);
    await fileTree.mount(container, ROOT, false);
    fileTree.highlight(`${ROOT}/index.md`);
    enterDirMode(fileTree);
  });

  afterEach(() => {
    fileTree.unmount();
    container.remove();
  });

  test('is the open page\'s, while the tree is open and the breadcrumb stays put', () => {
    const crumbs = [...priv(fileTree).view.anchor];
    fileTree.highlight(`${ROOT}/獎項/漫畫獎/漫畫獎.md`);
    expect(priv(fileTree).view.anchor).toEqual(crumbs);
    expect(target()).toBe('獎項/漫畫獎');
  });

  test('is a folder without a page once it is shown, until a page is opened', () => {
    fileTree.highlight(`${ROOT}/獎項/漫畫獎/漫畫獎.md`);
    (fileTree as unknown as { showFolder(rel: string): void }).showFolder('drafts');
    expect(target()).toBe('drafts');
    fileTree.highlight(`${ROOT}/獎項/漫畫獎/漫畫獎.md`);
    expect(target()).toBe('獎項/漫畫獎');
  });

  test('is never inside .moss', () => {
    fileTree.highlight(`${ROOT}/.moss/theme.css`);
    expect(target()).toBe('');
  });
});
