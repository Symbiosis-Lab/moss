// Mock for @tauri-apps/plugin-fs used in the composer visual harness.
// editor-main.ts imports `stat` from this package to check file modification
// times. The composer harness never triggers that code path, but the module
// must resolve so Vite's bundler doesn't error on the import.

export async function stat(_path: string): Promise<{
  size: number;
  mtime: Date | null;
  atime: Date | null;
  birthtime: Date | null;
  readonly: boolean;
  isFile: boolean;
  isDirectory: boolean;
  isSymlink: boolean;
}> {
  return {
    size: 0,
    mtime: null,
    atime: null,
    birthtime: null,
    readonly: false,
    isFile: false,
    isDirectory: false,
    isSymlink: false,
  };
}
