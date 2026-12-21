/**
 * Tests for project-open hook coordinator wiring in runBootHooks.
 *
 * Verifies that opening a project delegates to `commands.runProjectOpenHooks`
 * rather than calling `pull_site_data_if_hosted` directly.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

// ---------------------------------------------------------------------------
// Hoist mock state so vi.mock factories can reference it
// ---------------------------------------------------------------------------
const { mockRunProjectOpenHooks } = vi.hoisted(() => ({
  mockRunProjectOpenHooks: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Mock the full bindings module; only the command under test is defined.
// ---------------------------------------------------------------------------
vi.mock('../bindings', () => ({
  commands: {
    runProjectOpenHooks: mockRunProjectOpenHooks,
    // other commands that app.ts may invoke during initialization:
    getDeployConfig: vi.fn().mockResolvedValue({ status: 'error', error: 'unused' }),
    getDeploymentStatus: vi.fn().mockResolvedValue({ status: 'error' }),
    getDomainStatus: vi.fn().mockResolvedValue({ status: 'error' }),
    getFeaturesTogle: vi.fn().mockResolvedValue({ status: 'error' }),
  },
}));

// ---------------------------------------------------------------------------
// Minimal stubs for heavy modules imported by app.ts
// ---------------------------------------------------------------------------
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(),
  info: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn(),
}));
vi.mock('../platform/invoke', () => ({ invoke: vi.fn() }));
vi.mock('../platform/listen', () => ({ listen: vi.fn(), emit: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn().mockReturnValue({ onCloseRequested: vi.fn(), onResized: vi.fn() }) }));
vi.mock('../platform/build', () => ({
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: '/tmp/site' }),
}));
vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({ PreviewManager: vi.fn().mockImplementation(() => ({ initialize: vi.fn(), refresh: vi.fn(), navigateTo: vi.fn(), getCurrentUrl: vi.fn().mockReturnValue(null), setOnEmptyFolder: vi.fn(), setEditsOnPreview: vi.fn() })) }));
vi.mock('../workflows/publication/publication-manager', () => ({ PublicationManager: vi.fn().mockImplementation(() => ({ initialize: vi.fn() })) }));
vi.mock('../settings/settings-modal', () => ({
  SettingsModal: vi.fn().mockImplementation(() => ({
    initialize: vi.fn(),
    registerSection: vi.fn(),
    unregisterSection: vi.fn(),
    getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
    close: vi.fn(),
  })),
}));
vi.mock('../settings/sections/deployment', () => ({
  DeploymentSection: vi.fn(),
  _resetAssignableDomainsCache: vi.fn(),
}));
vi.mock('../settings/sections/plugin', () => ({ PluginSection: vi.fn() }));
vi.mock('../settings/sections/plugin-catalog', () => ({ PluginCatalogSection: vi.fn() }));
vi.mock('../settings/sections/subscribers', () => ({ SubscribersSection: vi.fn() }));
vi.mock('../settings/sections/analytics', () => ({ AnalyticsSection: vi.fn() }));
vi.mock('../settings/sections/services', () => ({ ServicesSection: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => ({ initializeLinkHandler: vi.fn() }));
vi.mock('../divider', () => ({
  initializeDivider: vi.fn(), isDividerOpen: vi.fn().mockReturnValue(false), showDivider: vi.fn(), hideDivider: vi.fn(),
  getDividerPosition: vi.fn(), updateDividerPosition: vi.fn(),
  setOnSnapClose: vi.fn(), setOnSnapFull: vi.fn(), setOnEdgeRestore: vi.fn(), resyncActionPanelEdge: vi.fn(),
}));
vi.mock('../action-panel-titlebar', () => ({
  showActionPanelTitlebar: vi.fn(),
  hideActionPanelTitlebar: vi.fn(),
}));
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({ eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }, Events: {} }));
vi.mock("@symbiosis-lab/moss-ui/ui/editor/action-panel-manager", () => ({ ActionPanelManager: vi.fn().mockImplementation(() => ({})) }));
vi.mock("@symbiosis-lab/moss-ui/ui/editor/editor-panel-view", () => ({ EditorPanelView: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/components/tooltip', () => ({ initTooltips: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager', () => ({
  showToast: vi.fn(),
  showAck: vi.fn(),
  showOrUpdateToast: vi.fn(),
  updateToast: vi.fn(),
  removeToastById: vi.fn(),
  _clearTrackedToasts: vi.fn(),
}));

// Import after mocks
import { commands } from '../bindings';
import { MossApp } from '../app';

// ---------------------------------------------------------------------------
// Helper: create a MossApp instance with the minimal DOM it needs
// ---------------------------------------------------------------------------
function setupDOM(): void {
  document.body.innerHTML = `
    <div class="moss-app" id="moss-app">
      <div id="moss-titlebar">
        <div class="moss-titlebar-traffic-light-space"></div>
        <div id="moss-titlebar-plugin-section" style="display:none;"><span id="moss-plugin-title"></span></div>
        <div id="moss-titlebar-divider" style="display:none;"></div>
        <button id="moss-edit-button"></button>
        <button id="btn-nav-back"></button>
        <span id="moss-url-text">/</span>
        <button id="btn-nav-forward"></button>
      </div>
      <div id="moss-preview-container"><iframe id="moss-preview-iframe"></iframe></div>
    </div>`;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------
describe('runBootHooks coordinator wiring', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockRunProjectOpenHooks.mockResolvedValue({
      status: 'ok',
      data: {
        pull_site_data: { kind: 'skipped', reason: 'not moss-hosted' },
        migrate_legacy_config: { kind: 'skipped', reason: 'no migrations registered' },
        reconcile_identity: { kind: 'skipped', reason: 'no reconcile registered' },
        reconcile_identity_outcome: null,
      },
    });
  });

  it('calls runProjectOpenHooks instead of pull_site_data_if_hosted', async () => {
    setupDOM();
    const app = new MossApp();

    // runBootHooks returns early when settingsModal is null.
    // Inject a mock modal so the coordinator call under test actually runs.
    const mockModal = {
      registerSection: vi.fn(),
      unregisterSection: vi.fn(),
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
      close: vi.fn(),
    };
    (app as unknown as Record<string, unknown>).settingsModal = mockModal;

    // Trigger the path that calls runBootHooks.
    // The method is private, so we call it via any (acceptable in tests).
    await (app as unknown as { runBootHooks(): Promise<void> })
      .runBootHooks();

    expect(vi.mocked(commands.runProjectOpenHooks)).toHaveBeenCalledTimes(1);
  });

  it('registers AnalyticsSection when pull_site_data is ok', async () => {
    setupDOM();
    const app = new MossApp();

    // Need a settingsModal so registerSection can be called
    const mockModal = {
      registerSection: vi.fn(),
      unregisterSection: vi.fn(),
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
      close: vi.fn(),
    };
    // Inject via initialize flow — instead just set private field via any
    (app as unknown as Record<string, unknown>).settingsModal = mockModal;

    mockRunProjectOpenHooks.mockResolvedValue({
      status: 'ok',
      data: {
        pull_site_data: { kind: 'ok', summary: 'pulled site data for my-site' },
        migrate_legacy_config: { kind: 'skipped', reason: '—' },
        reconcile_identity: { kind: 'skipped', reason: '—' },
        reconcile_identity_outcome: null,
      },
    });

    await (app as unknown as { runBootHooks(): Promise<void> })
      .runBootHooks();

    expect(mockModal.registerSection).toHaveBeenCalledTimes(1);
  });

  it('does not register AnalyticsSection when pull_site_data is skipped', async () => {
    setupDOM();
    const app = new MossApp();

    const mockModal = {
      registerSection: vi.fn(),
      unregisterSection: vi.fn(),
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
      close: vi.fn(),
    };
    (app as unknown as Record<string, unknown>).settingsModal = mockModal;

    mockRunProjectOpenHooks.mockResolvedValue({
      status: 'ok',
      data: {
        pull_site_data: { kind: 'skipped', reason: 'site not moss-hosted' },
        migrate_legacy_config: { kind: 'skipped', reason: '—' },
        reconcile_identity: { kind: 'skipped', reason: '—' },
        reconcile_identity_outcome: null,
      },
    });

    await (app as unknown as { runBootHooks(): Promise<void> })
      .runBootHooks();

    expect(mockModal.registerSection).not.toHaveBeenCalled();
  });

  // Analytics must always register when the project is moss-hosted (pull kind
  // !== 'skipped') so transient server failures don't produce an empty tab.
  it('registers AnalyticsSection when pull_site_data fails with "not authorized"', async () => {
    setupDOM();
    const app = new MossApp();

    const mockModal = {
      registerSection: vi.fn(),
      unregisterSection: vi.fn(),
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
      close: vi.fn(),
    };
    (app as unknown as Record<string, unknown>).settingsModal = mockModal;

    mockRunProjectOpenHooks.mockResolvedValue({
      status: 'ok',
      data: {
        pull_site_data: { kind: 'failed', error: 'Not authorized for this site' },
        migrate_legacy_config: { kind: 'skipped', reason: '—' },
        reconcile_identity: { kind: 'skipped', reason: '—' },
        reconcile_identity_outcome: null,
      },
    });

    await (app as unknown as { runBootHooks(): Promise<void> })
      .runBootHooks();

    expect(mockModal.registerSection).toHaveBeenCalledTimes(1);
  });

  it('registers AnalyticsSection when pull_site_data fails with a generic error', async () => {
    setupDOM();
    const app = new MossApp();

    const mockModal = {
      registerSection: vi.fn(),
      unregisterSection: vi.fn(),
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
      close: vi.fn(),
    };
    (app as unknown as Record<string, unknown>).settingsModal = mockModal;

    mockRunProjectOpenHooks.mockResolvedValue({
      status: 'ok',
      data: {
        pull_site_data: { kind: 'failed', error: 'Network timeout' },
        migrate_legacy_config: { kind: 'skipped', reason: '—' },
        reconcile_identity: { kind: 'skipped', reason: '—' },
        reconcile_identity_outcome: null,
      },
    });

    await (app as unknown as { runBootHooks(): Promise<void> })
      .runBootHooks();

    expect(mockModal.registerSection).toHaveBeenCalledTimes(1);
  });
});
