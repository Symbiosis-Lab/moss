import { accessSync, constants } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const packageDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const engine = path.join(packageDir, 'bin', 'moss');
try { accessSync(engine, constants.X_OK); }
catch {
  process.stderr.write('Missing bin/moss. Build a darwin-arm64 engine and run `MOSS_ENGINE_PATH=/path/to/moss npm run build` before packaging. The extension never downloads its engine.\n');
  process.exitCode = 1;
}
