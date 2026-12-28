// Sample paths are written below the engine's site root.
export function samplePages(sample, folder) {
  const pages = folder ? sample : { 'index.md': sample };
  if (!pages || typeof pages['index.md'] !== 'string') throw new Error('Missing sample index.md');
  for (const [path, text] of Object.entries(pages)) {
    if (typeof text !== 'string' || !path.endsWith('.md') || /[\\\0]/.test(path) ||
        path.split('/').some(part => !part || part === '.' || part === '..')) {
      throw new Error('Invalid sample page: ' + path);
    }
  }
  return pages;
}
