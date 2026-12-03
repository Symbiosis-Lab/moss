/**
 * showDivider()/hideDivider() maintain the body-level `moss-action-panel-open`
 * signal in lockstep with divider visibility. CSS uses this class to inset the
 * view-zone overlay backdrop so the draggable divider stays grabbable under the
 * settings / first-publish scrim.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

vi.mock('../platform/invoke', () => ({ invoke: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

import { initializeDivider, showDivider, hideDivider } from '../divider';

describe('action-panel body class follows the divider', () => {
  beforeEach(() => {
    document.body.className = '';
    document.body.innerHTML = '<div id="moss-webview-divider"></div>';
    initializeDivider();
  });

  afterEach(() => {
    document.body.innerHTML = '';
    document.body.className = '';
  });

  test('showDivider adds moss-action-panel-open to the body', () => {
    expect(document.body.classList.contains('moss-action-panel-open')).toBe(false);
    showDivider();
    expect(document.body.classList.contains('moss-action-panel-open')).toBe(true);
  });

  test('hideDivider removes moss-action-panel-open from the body', () => {
    showDivider();
    hideDivider();
    expect(document.body.classList.contains('moss-action-panel-open')).toBe(false);
  });
});
