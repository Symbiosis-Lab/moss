// Path matching utilities for preview system
// All functions are pure - no side effects, no DOM dependencies

/**
 * Whether an output path the watcher names (`deleted_paths`, the old side of
 * `moved_output_paths`) is the page on screen. Both are keys under the
 * staging dir, so only a leading slash can differ: an output `.md` is a
 * page's markdown copy, never the page.
 */
export function pathMatchesCurrentPage(outputPath: string, currentHtmlPath: string): boolean {
  return outputPath.replace(/^\/+/, '') === currentHtmlPath.replace(/^\/+/, '');
}

/**
 * Extract relative path from a preview URL.
 *
 * @param url - Full URL (e.g., "http://localhost:3000/blog/post.html")
 * @returns Relative path (e.g., "blog/post.html") or null if invalid
 */
export function extractPathFromUrl(url: string): string | null {
  try {
    const urlObj = new URL(url);
    let pathname = urlObj.pathname;

    // Remove leading slash
    if (pathname.startsWith('/')) {
      pathname = pathname.substring(1);
    }

    // Decode percent-encoded characters to match backend format
    // Backend sends filesystem paths (decoded), browser URLs are encoded
    pathname = decodeURIComponent(pathname);

    // Normalize empty path or root index to "index.html"
    if (pathname === '' || pathname === 'index.html') {
      return 'index.html';
    }

    // Normalize directory paths: "slug/" → "slug/index.html"
    // Browser shows "/slug/" for pretty URLs, but backend hash keys use "slug/index.html"
    if (pathname.endsWith('/')) {
      return pathname + 'index.html';
    }

    return pathname;
  } catch {
    return null;
  }
}

/**
 * Build a preview URL from port and optional path.
 *
 * @param port - Server port number
 * @param path - Optional path (e.g., "blog/post.html")
 * @returns Full URL (e.g., "http://localhost:3000/blog/post.html")
 */
export function buildPreviewUrl(port: number, path?: string): string {
  const base = `http://localhost:${port}`;
  if (!path || path === 'index.html') {
    return base;
  }
  return `${base}/${path}`;
}

