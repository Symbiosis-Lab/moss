/**
 * Wire test: MossApp must construct + start a DeploymentTabDot when a
 * project opens, and tear down + re-create on folder switch.
 *
 * Catches regressions where:
 *  - the listener is never registered (silent stale dot, like the original bug)
 *  - the listener is registered against the wrong event
 *  - folder switch leaks the previous listener
 *
 * These can't be caught by `deployment-tab-dot.test.ts` alone because that
 * file exercises the controller in isolation; the assembly happens in app.ts.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';

const {
  mockRunProjectOpenHooks,
  mockListen,
  mockDeploymentSetupGetSnapshot,
  mockGetDeploymentStatus,
  mockGetDomainStatus,
} = vi.hoisted(() => ({
  mockRunProjectOpenHooks: vi.fn(),
  mockListen: vi.fn(),
  mockDeploymentSetupGetSnapshot: vi.fn(),
  mockGetDeploymentStatus: vi.fn(),
  mockGetDomainStatus: vi.fn(),
}));

vi.mock('../bindings', () => ({
  commands: {
    runProjectOpenHooks: mockRunProjectOpenHooks,
    deploymentSetupGetSnapshot: mockDeploymentSetupGetSnapshot,
    getDeploymentStatus: mockGetDeploymentStatus,
    getDomainStatus: mockGetDomainStatus,
    getDeployConfig: vi.fn().mockResolvedValue({ status: 'error', error: 'unused' }),
    getFeaturesTogle: vi.fn().mockResolvedValue({ status: 'error' }),
  },
}));

vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(),
  info: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn(),
}));
vi.mock('../platform/invoke', () => ({ invoke: vi.fn() }));
vi.mock('../platform/listen', () => ({
  listen: (...a: unknown[]) => mockListen(...a),
  emit: vi.fn(),
}));
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: vi
    .fn()
    .mockReturnValue({ onCloseRequested: vi.fn(), onResized: vi.fn() }),
}));
vi.mock('../platform/build', () => ({
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: '/tmp/site' }),
}));
vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({
  PreviewManager: vi.fn().mockImplementation(() => ({
    initialize: vi.fn(),
    refresh: vi.fn(),
    navigateTo: vi.fn(),
    getCurrentUrl: vi.fn().mockReturnValue(null),
    setOnEmptyFolder: vi.fn(),
    setEditsOnPreview: vi.fn(),
  })),
}));
vi.mock('../workflows/publication/publication-manager', () => ({
  PublicationManager: vi
    .fn()
    .mockImplementation(() => ({ initialize: vi.fn() })),
}));
vi.mock('../settings/sections/deployment', () => ({
  DeploymentSection: vi.fn(),
  _resetAssignableDomainsCache: vi.fn(),
}));
vi.mock('../settings/sections/plugin', () => ({ PluginSection: vi.fn() }));
vi.mock('../settings/sections/plugin-catalog', () => ({
  PluginCatalogSection: vi.fn(),
}));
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
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() },
  Events: {},
}));
vi.mock("@symbiosis-lab/moss-ui/ui/editor/action-panel-manager", () => ({
  ActionPanelManager: vi.fn().mockImplementation(() => ({ close: vi.fn() })),
}));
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
vi.mock('../identity/reconcile-store', () => ({
  reconcileStore: { reset: vi.fn(), set: vi.fn() },
}));
vi.mock('../settings/settings-modal', () => ({
  SettingsModal: vi.fn().mockImplementation(() => ({
    initialize: vi.fn(),
    registerSection: vi.fn(),
    unregisterSection: vi.fn(),
    getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
    close: vi.fn(),
    destroy: vi.fn(),
  })),
}));

import { MossApp } from '../app';

describe('MossApp deployment-tab-dot wiring', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockListen.mockResolvedValue(() => {});
    mockDeploymentSetupGetSnapshot.mockResolvedValue({
      status: 'ok',
      data: null,
    });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'error' });
    mockGetDomainStatus.mockResolvedValue({ status: 'error' });
    mockRunProjectOpenHooks.mockResolvedValue({
      status: 'ok',
      data: {
        pull_site_data: { kind: 'skipped', reason: '—' },
        migrate_legacy_config: { kind: 'skipped', reason: '—' },
        reconcile_identity: { kind: 'skipped', reason: '—' },
        reconcile_identity_outcome: null,
      },
    });
  });

  // Drives the private startDeploymentTabDot() — equivalent to what runs at
  // app init and on folder switch.
  async function callStart(app: MossApp): Promise<void> {
    await (
      app as unknown as { startDeploymentTabDot(): Promise<void> }
    ).startDeploymentTabDot();
  }

  it('subscribes to deployment-setup-state on project open', async () => {
    const app = new MossApp();
    (app as unknown as Record<string, unknown>).settingsModal = {
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
    };

    await callStart(app);

    expect(mockListen).toHaveBeenCalledWith(
      'deployment-setup-state',
      expect.any(Function),
    );
  });

  it('tears down the previous listener and re-subscribes on folder switch', async () => {
    const app = new MossApp();
    (app as unknown as Record<string, unknown>).settingsModal = {
      getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
    };

    const firstUnlisten = vi.fn();
    mockListen.mockResolvedValueOnce(firstUnlisten);
    await callStart(app);

    expect(firstUnlisten).not.toHaveBeenCalled();
    expect(mockListen).toHaveBeenCalledTimes(1);

    // Simulate folder switch — same call site app.ts uses.
    const secondUnlisten = vi.fn();
    mockListen.mockResolvedValueOnce(secondUnlisten);
    await callStart(app);

    expect(firstUnlisten).toHaveBeenCalledTimes(1);
    expect(mockListen).toHaveBeenCalledTimes(2);
  });

  it('destroy() unsubscribes the live listener', async () => {
    const app = new MossApp();
    const updateDot = vi.fn();
    (app as unknown as Record<string, unknown>).settingsModal = {
      getTabs: vi.fn().mockReturnValue({ updateDot }),
      destroy: vi.fn(),
    };

    const unlisten = vi.fn();
    mockListen.mockResolvedValueOnce(unlisten);
    await callStart(app);

    app.destroy();

    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});
