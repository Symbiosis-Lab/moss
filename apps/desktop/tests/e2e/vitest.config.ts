import { defineConfig } from 'vitest/config';
import { resolve } from 'path';

export default defineConfig({
  test: {
    root: resolve(__dirname),
    include: ['tests/**/*.test.ts'],
    testTimeout: 180000, // 3 minutes for CLI tests
    hookTimeout: 60000,
    teardownTimeout: 60000, // 60 seconds for teardown
    // Use threads pool with single thread to avoid worker timeout issues
    // with long-running CLI tests that spawn subprocesses (spawnSync with Tauri)
    pool: 'threads',
    poolOptions: {
      threads: {
        singleThread: true,
        isolate: false,
      },
    },
    coverage: {
      provider: 'v8',
      reporter: ['text', 'lcov'],
      reportsDirectory: '../../coverage/cli',
    },
  },
});
