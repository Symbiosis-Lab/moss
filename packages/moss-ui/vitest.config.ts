import { defineConfig } from 'vitest/config';

// The UI's tests that touch no DOM run in node; every other UI test gets jsdom.
const UI_NODE_TESTS = [
  'src/ui/__tests__/css-btn-hover.test.ts',
  'src/ui/editor/__tests__/markdown-parity.test.ts',
  'src/ui/__tests__/backdrop-divider-coverage.test.ts',
  'src/ui/__tests__/latest-wins-sender.test.ts',
  'src/ui/context/event-bus.test.ts',
  'src/ui/editor/__tests__/asset-bust.test.ts',
  'src/ui/editor/__tests__/asset-registry-generated.test.ts',
  'src/ui/editor/__tests__/awaiting.test.ts',
  'src/ui/editor/__tests__/cm-editor-resolve-image.test.ts',
  'src/ui/editor/__tests__/cm-os-drop-caret.test.ts',
  'src/ui/editor/__tests__/editor-file-changed-merge.test.ts',
  'src/ui/editor/__tests__/editor-file-events.test.ts',
  'src/ui/editor/__tests__/editor-main-active-id.test.ts',
  'src/ui/editor/__tests__/editor-main-source-normalization.test.ts',
  'src/ui/editor/__tests__/editor-panel-view.test.ts',
  'src/ui/editor/__tests__/entry-registry-active-path.test.ts',
  'src/ui/editor/__tests__/entry-registry.test.ts',
  'src/ui/editor/tree/__tests__/selection.test.ts',
  'src/ui/editor/__tests__/file-types.test.ts',
  'src/ui/editor/__tests__/frontmatter-store.test.ts',
  'src/ui/editor/__tests__/heading-routing.test.ts',
  'src/ui/editor/__tests__/narrator.test.ts',
  'src/ui/editor/tree/__tests__/spine-projection.test.ts',
  'src/ui/editor/__tests__/os-drag-in.test.ts',
  'src/ui/editor/__tests__/path-domain.test.ts',
  'src/ui/editor/__tests__/preview-follower.test.ts',
  'src/ui/editor/tree/__tests__/spine-allocator.test.ts',
  'src/ui/editor/tree/__tests__/edit-gate.test.ts',
  'src/ui/editor/__tests__/slash-strings-leakage.test.ts',
  'src/ui/preview/__tests__/app-op-dispatch.test.ts',
  'src/ui/preview/__tests__/path-matcher.test.ts',
  'src/ui/preview/__tests__/path-utils.test.ts',
  'src/ui/preview/__tests__/preview-actions.test.ts',
  'src/ui/preview/__tests__/preview-state.test.ts',
  'src/ui/preview/__tests__/shell-marker.test.ts',
  'src/ui/preview/progress/__tests__/upload-format.test.ts',
  'src/ui/preview/progress/progress-panel-stage.test.ts',
  'src/ui/styles/__tests__/notice-detail-wrap.test.ts',
  'src/ui/__tests__/toast-shelf-position.test.ts',
  'src/ui/i18n/__tests__/channel-name.test.ts',
  'src/ui/i18n/__tests__/interpolate.test.ts',
  'src/ui/i18n/__tests__/lang-names.test.ts',
  'src/ui/i18n/__tests__/on-locale-change.test.ts',
  'src/ui/i18n/__tests__/rust-keys-parity.test.ts',
  'src/ui/i18n/no-untranslated-leakage.test.ts',
  'src/ui/shared/ui/__tests__/guarded-async.test.ts',
  'src/ui/shared/ui/toast/__tests__/task-toast-subscriber.test.ts',
  'src/ui/styles/__tests__/pill-primitives.test.ts',
  'src/ui/styles/__tests__/severity-contrast.test.ts',
  'src/ui/utils/__tests__/chrome-theme.test.ts',
];
const UI_TESTS = ['src/ui/**/*.test.ts'];
const UI_SETUP = ['./src/ui/test-setup-ui.ts'];

/** As build-demo.mjs loads the demo's sample pages. */
const MARKDOWN_AS_TEXT = {
  name: 'markdown-as-text',
  transform: (code: string, id: string) => (id.endsWith('.md') ? `export default ${JSON.stringify(code)}` : undefined),
};

export default defineConfig({
  test: {
    globals: true,
    maxWorkers: 8,
    projects: [
      { extends: true, plugins: [MARKDOWN_AS_TEXT], test: { name: 'contract', environment: 'node', include: ['src/__tests__/**/*.test.ts', 'src/demo/**/*.test.ts'] } },
      { extends: true, test: { name: 'scripts', environment: 'node', include: ['scripts/__tests__/**/*.test.mjs'] } },
      { extends: true, test: { name: 'browser', environment: 'jsdom', include: ['src/browser/**/*.test.ts'], setupFiles: UI_SETUP } },
      { extends: true, test: { name: 'ui-node', environment: 'node', include: UI_NODE_TESTS, setupFiles: UI_SETUP } },
      {
        extends: true,
        test: { name: 'ui-dom', environment: 'jsdom', include: UI_TESTS, exclude: UI_NODE_TESTS, setupFiles: UI_SETUP },
      },
    ],
  },
});
