import { describe, it, expect } from 'vitest';
import {
  pathMatchesCurrentPage,
  extractPathFromUrl,
  buildPreviewUrl,
} from '../path-matcher';

describe('pathMatchesCurrentPage', () => {
  it('matches the same output key', () => {
    expect(pathMatchesCurrentPage('blog/post/index.html', 'blog/post/index.html')).toBe(true);
    expect(pathMatchesCurrentPage('images/photo.jpg', 'images/photo.jpg')).toBe(true);
  });

  it('ignores leading slashes on either side', () => {
    expect(pathMatchesCurrentPage('/blog/post.html', 'blog/post.html')).toBe(true);
    expect(pathMatchesCurrentPage('blog/post.html', '/blog/post.html')).toBe(true);
  });

  it('does not take a markdown copy for its page', () => {
    expect(pathMatchesCurrentPage('about/index.md', 'about/index.html')).toBe(false);
    expect(pathMatchesCurrentPage('index.md', 'index.html')).toBe(false);
    expect(pathMatchesCurrentPage('blog/post.md', 'blog/post.html')).toBe(false);
  });

  it('does not match another key', () => {
    expect(pathMatchesCurrentPage('blog/other.html', 'blog/post.html')).toBe(false);
  });
});

describe('extractPathFromUrl', () => {
  // One table, not 17 one-line `it`s across five sub-describes. Every case was
  // the same shape — one URL in, one path (or null) out — so the sub-describe
  // headings were carrying the only information the test names did not, and
  // they are preserved here as the first column.
  it.each([
    ['valid URL',      'http://localhost:3000/blog/post.html',            'blog/post.html'],
    ['nested path',    'http://localhost:8080/blog/2024/01/post.html',    'blog/2024/01/post.html'],
    ['other port',     'http://localhost:8080/about.html',                'about.html'],

    ['root → index',   'http://localhost:3000/',                          'index.html'],
    ['no path → index','http://localhost:3000',                           'index.html'],
    ['explicit index', 'http://localhost:3000/index.html',                'index.html'],

    // Browser shows "/slug/" for pretty URLs; the backend uses "slug/index.html".
    ['pretty dir',     'http://localhost:3000/blog/',                     'blog/index.html'],
    ['nested dir',     'http://localhost:3000/blog/2024/',                'blog/2024/index.html'],
    ['CJK dir',        'http://localhost:3000/%E6%96%87%E7%AB%A0/',       '文章/index.html'],

    ['not a URL',      'not-a-url',                                       null],
    ['empty string',   '',                                                null],
    ['relative path',  'blog/post.html',                                  null],

    ['percent CJK',    'http://localhost:3000/%E6%96%87%E7%AB%A0/post.html', '文章/post.html'],
    ['deep CJK',
     'http://localhost:3000/%E6%96%87%E7%AB%A0/%E6%97%A0%E5%90%8D%E4%B9%8B%E6%97%85/1-%E4%BB%8E%E5%8C%97%E5%B2%B8%E7%81%AF%E5%A1%94%E5%87%BA%E5%8F%91.html',
     '文章/无名之旅/1-从北岸灯塔出发.html'],
    ['%20 spaces',     'http://localhost:3000/my%20folder/post.html',     'my folder/post.html'],
    ['escaped &',      'http://localhost:3000/path%26with%26ampersands.html', 'path&with&ampersands.html'],
    // Literal (already-decoded) characters must pass through, not double-decode.
    ['literal CJK',    'http://localhost:3000/文章/post.html',            '文章/post.html'],
  ])('%s: %s', (_label, url, expected) => {
    expect(extractPathFromUrl(url)).toBe(expected);
  });
});

describe('buildPreviewUrl', () => {
  it('builds URL with port only', () => {
    expect(buildPreviewUrl(3000)).toBe('http://localhost:3000');
  });

  it('builds URL with path', () => {
    expect(buildPreviewUrl(3000, 'blog/post.html')).toBe('http://localhost:3000/blog/post.html');
  });

  it('builds URL with nested path', () => {
    expect(buildPreviewUrl(8080, 'blog/2024/01/post.html')).toBe('http://localhost:8080/blog/2024/01/post.html');
  });

  it('handles index.html path by returning base URL', () => {
    expect(buildPreviewUrl(3000, 'index.html')).toBe('http://localhost:3000');
  });

  it('handles undefined path', () => {
    expect(buildPreviewUrl(3000, undefined)).toBe('http://localhost:3000');
  });

  it('handles empty path', () => {
    expect(buildPreviewUrl(3000, '')).toBe('http://localhost:3000');
  });
});
