/**
 * Shared test helpers for deployment section tests.
 *
 * NOTE: vi.hoisted + vi.mock declarations CANNOT be shared here because
 * vitest's mock hoisting is per-file. Each test file must declare its own
 * mocks. This module only provides non-hoisted helper utilities.
 */

import { vi } from 'vitest';
import type { DeploymentSection } from '../deployment';
import type { HostingEnvironmentInfo } from '../../../bindings';

/**
 * Drain background-poll microtasks that fire after mount()/refresh().
 *
 * The settings sections paint local data synchronously, then fetch network
 * data in a fire-and-forget Promise (runInitialPoll / runBackgroundSync). Tests
 * that assert on network-derived DOM must flush those microtasks first.
 *
 * All deployment section tests run under `vi.useFakeTimers()`, so
 * `setTimeout(resolve, 0)` would never fire — `vi.runAllTimersAsync()` advances
 * the fake timer queue AND flushes pending Promise microtasks.
 */
export async function flushPromises(): Promise<void> {
  await vi.runAllTimersAsync();
}

/**
 * A valid `HostingEnvironmentInfo` for mocks. The real binding returns this
 * type DIRECTLY (flat — no Result wrapper), with field `site_suffix`. Tests
 * must mirror that shape so they stay faithful to production behaviour.
 */
export const HOSTING_ENV_OK: HostingEnvironmentInfo = {
  site_suffix: '.mosspub.com',
  host: 'mosspub.com',
  is_production: false,
  environment: 'staging',
  site_name: null,
  default_site_id: 'test-site',
};

/** Shared setup for the Spotlight combo `mountDomain` helper.
 *  Each test file must supply the mock setup (identity, deployment, domain status)
 *  before calling this.
 */
export async function mountDomainSection(
  DeploymentSectionClass: typeof DeploymentSection,
  mockSetup: {
    mockGetIdentity: ReturnType<typeof import('vitest').vi.fn>;
    mockGetDeploymentStatus: ReturnType<typeof import('vitest').vi.fn>;
    mockGetDomainStatus: ReturnType<typeof import('vitest').vi.fn>;
    mockGetDomainStatusForHost: ReturnType<typeof import('vitest').vi.fn>;
    mockGetHostingEnvironment?: ReturnType<typeof import('vitest').vi.fn>;
  },
  opts?: { domain?: string | null },
): Promise<{ section: DeploymentSection; container: HTMLElement }> {
  const { mockGetIdentity, mockGetDeploymentStatus, mockGetDomainStatus, mockGetDomainStatusForHost, mockGetHostingEnvironment } = mockSetup;

  // Default the hosting-environment mock to the correct flat shape so callers
  // don't each have to re-add it. runInitialPoll() reads `site_suffix`.
  mockGetHostingEnvironment?.mockResolvedValue(HOSTING_ENV_OK);

  mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: 'a@b.com', verified: true } });
  mockGetDeploymentStatus.mockResolvedValue({
    status: 'ok',
    data: { has_deployment: false, url: null, deployed_at: null },
  });
  mockGetDomainStatus.mockResolvedValue({
    status: 'ok',
    data: {
      domain: opts?.domain ?? null,
      dns_configured: false,
      dns_configured_at: null,
      deploy_method: null,
      last_deployment_url: null,
      last_deployment_at: null,
      dns_target: null,
      site_id: 's1',
    },
  });
  mockGetDomainStatusForHost.mockResolvedValue({
    status: 'ok',
    data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null },
  });

  const container = document.createElement('div');
  document.body.appendChild(container);
  const section = new DeploymentSectionClass('/some/path');
  await section.mount(container);
  return { section, container };
}

/** One run of the open picker between its separators: the group label (a note
 *  leading the run, if any), the row labels, and all the run's text. */
export interface MenuGroup { label: string | null; names: string[]; text: string }

/** The open ctx-menu split at its separators. */
export function menuGroups(): MenuGroup[] {
  const menu = document.querySelector('.ctx-menu');
  if (!menu) return [];
  const out: MenuGroup[] = [];
  let cur: MenuGroup = { label: null, names: [], text: '' };
  const flush = (): void => { if (cur.text) out.push(cur); cur = { label: null, names: [], text: '' }; };
  for (const el of Array.from(menu.children)) {
    if (el.getAttribute('role') === 'separator') { flush(); continue; }
    if (el.classList.contains('ctx-hint') && cur.text === '') cur.label = el.textContent;
    else if (el.classList.contains('ctx-item')) cur.names.push(el.querySelector('.ctx-label')?.textContent ?? '');
    cur.text += `${el.textContent} `;
  }
  flush();
  return out;
}

/** The group a label heads, e.g. `groupLabelled('EXACT MATCH')`. */
export function groupLabelled(label: string): MenuGroup | undefined {
  return menuGroups().find((g) => g.label === label);
}

/** Labels of the picker's groups, which show only once two or more groups do. */
export function sectionLabels(): string[] {
  return menuGroups().filter((g) => g.label !== null && g.names.length > 0).map((g) => g.label as string);
}

/** Everything the open picker says. */
export function menuText(): string {
  return document.querySelector('.ctx-menu')?.textContent ?? '';
}

/** Close any picker or confirm menu a test left open, the way the user would. */
export function closeOpenMenus(): void {
  for (let i = 0; i < 3 && document.querySelector('.ctx-menu'); i++) {
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  }
}
