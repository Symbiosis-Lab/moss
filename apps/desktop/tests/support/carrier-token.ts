import { readFileSync } from 'node:fs';
import { isAbsolute } from 'node:path';
import type { Readable } from 'node:stream';

const PREFIX = 'HTTP carrier token file: ';

/** Attach before waiting for readiness; poll the returned reader until nonempty.
 * The producer announces a JSON-encoded absolute path after publication, even
 * in quiet mode. Each pipe has its own UTF-8 decoder and incomplete line.
 */
export function discoverCarrierToken(stdout: Readable, stderr: Readable): () => string | undefined {
  let tokenPath: string | undefined;
  let invalidAnnouncement = false;
  for (const stream of [stdout, stderr]) {
    let pending = '';
    stream.setEncoding('utf8');
    stream.on('data', (chunk: string) => {
      pending += chunk;
      let end: number;
      while ((end = pending.indexOf('\n')) !== -1) {
        const line = pending.slice(0, end).replace(/\r$/, '');
        pending = pending.slice(end + 1);
        if (!line.startsWith(PREFIX)) continue;
        try {
          const path: unknown = JSON.parse(line.slice(PREFIX.length));
          if (typeof path !== 'string' || !isAbsolute(path)) throw new Error();
          tokenPath = path;
        } catch {
          invalidAnnouncement = true;
        }
      }
    });
  }

  return () => {
    // Never include the announcement or file contents in diagnostics.
    if (invalidAnnouncement) throw new Error('Invalid HTTP carrier token file announcement');
    if (!tokenPath) return undefined;
    try {
      return readFileSync(tokenPath, 'utf8').trim() || undefined;
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return undefined;
      throw new Error('Unable to read announced HTTP carrier token file');
    }
  };
}
