/**
 * Tests for showActionPanelTitlebar / hideActionPanelTitlebar class management.
 *
 * Both functions also toggle `body.moss-action-panel-below-titlebar`, which
 * gates the below_titlebar-only CSS rules (opaque titlebar background +
 * spinner-overlay visibility; the iframe-inset gate was removed by
 * the stable shell — the inset via --action-panel-width is universal
 * now). These tests pin the open→close symmetry so we don't end up with the
 * body class stuck on after the action panel closes.
 */

import { describe, test, expect, beforeEach, afterEach, vi } from 'vitest';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
vi.mock('../platform/invoke', () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));
import { invoke } from '../platform/invoke';
import { showActionPanelTitlebar, hideActionPanelTitlebar, setPanelSkip } from '../action-panel-titlebar';
import { showLoginFailureOverlay, hideLoginFailureOverlay } from '../login-failure-overlay';

describe('showActionPanelTitlebar / hideActionPanelTitlebar', () => {
  beforeEach(() => {
    document.body.innerHTML = `
      <div class="moss-titlebar" id="moss-titlebar">
        <div class="moss-titlebar-plugin-section" id="moss-titlebar-plugin-section" style="display: none;">
          <span id="moss-plugin-title"></span>
        </div>
        <div class="moss-titlebar-divider" id="moss-titlebar-divider" style="display: none;"></div>
      </div>
      <div class="moss-preview-container"></div>
    `;
    document.body.className = '';
  });

  afterEach(() => {
    hideActionPanelTitlebar();
    document.body.innerHTML = '';
    document.body.className = '';
    vi.restoreAllMocks();
  });

  test('show adds the moss-action-panel-below-titlebar body class', () => {
    showActionPanelTitlebar('Plugin Title');
    expect(document.body.classList.contains('moss-action-panel-below-titlebar')).toBe(true);
  });

  test('show populates plugin-title text and reveals the section', () => {
    showActionPanelTitlebar('Plugin Title');
    const titleEl = document.getElementById('moss-plugin-title');
    const section = document.getElementById('moss-titlebar-plugin-section') as HTMLElement;
    expect(titleEl?.textContent).toBe('Plugin Title');
    expect(section.style.display).toBe('flex');
  });

  test('the preview button brings the split back', async () => {
    localStorage.setItem('moss-divider-position', '620');
    showActionPanelTitlebar('Page', null);
    document.querySelector<HTMLElement>('[data-action="show-preview"]')!.click();
    await Promise.resolve();
    expect(invoke).toHaveBeenCalledWith('set_panel_full_width', { full: false, restorePosition: 620 });
  });

  test('hide removes the body class', () => {
    showActionPanelTitlebar('Plugin Title');
    hideActionPanelTitlebar();
    expect(document.body.classList.contains('moss-action-panel-below-titlebar')).toBe(false);
  });

  test('hide hides the plugin-title section and divider', () => {
    showActionPanelTitlebar('Plugin Title');
    hideActionPanelTitlebar();
    const section = document.getElementById('moss-titlebar-plugin-section') as HTMLElement;
    const divider = document.getElementById('moss-titlebar-divider') as HTMLElement;
    expect(section.style.display).toBe('none');
    expect(divider.style.display).toBe('none');
  });

  test('open→close cycle leaves no stale state', () => {
    showActionPanelTitlebar('First');
    showActionPanelTitlebar('Second');  // Switching panels (re-show)
    hideActionPanelTitlebar();
    expect(document.body.classList.contains('moss-action-panel-below-titlebar')).toBe(false);
    expect(document.body.className).toBe('');  // No leftover classes
  });

  test('hide is idempotent (safe to call without prior show)', () => {
    expect(() => hideActionPanelTitlebar()).not.toThrow();
    expect(document.body.classList.contains('moss-action-panel-below-titlebar')).toBe(false);
  });

  test('hide clears the title text, so nothing can flash a closed panel name', () => {
    showActionPanelTitlebar('Your site is on IPFS');
    hideActionPanelTitlebar();
    expect(document.getElementById('moss-plugin-title')?.textContent).toBe('');
  });


  describe("a publish's Skip", () => {
    afterEach(() => setPanelSkip(null));
    const skips = () => [...document.querySelectorAll<HTMLButtonElement>('.moss-panel-chrome__skip')];

    test.each(['page first', 'place first'])('names its place once and is pressed once (%s)', (order) => {
      const skip = vi.fn();
      if (order === 'page first') showActionPanelTitlebar('Substack');
      setPanelSkip({ name: 'Substack', skip, published: () => {} });
      if (order === 'place first') showActionPanelTitlebar('Substack');
      expect(skips()).toHaveLength(1);
      expect(skips()[0].getAttribute('aria-label')).toContain('Substack');
      skips()[0].click();
      skips()[0].click();
      expect(skip).toHaveBeenCalledTimes(1);
    });

    test('Published sits before Skip, says the draft is out and leaves the place in the run', () => {
      const published = vi.fn(), skip = vi.fn();
      showActionPanelTitlebar('Substack');
      setPanelSkip({ name: 'Substack', skip, published });
      const buttons = [...document.querySelectorAll<HTMLButtonElement>('.moss-panel-chrome__published, .moss-panel-chrome__skip')];
      expect(buttons.map((b) => b.textContent)).toEqual([t('copies.action.published'), t('copies.action.skip')]);
      expect(buttons[0].getAttribute('aria-label')).toBe(t('copies.action.published_place', { name: 'Substack' }));
      buttons[0].click();
      expect([published.mock.calls.length, skip.mock.calls.length]).toEqual([1, 0]);
      expect(buttons.every((b) => b.disabled)).toBe(true);
    });

    test('goes when no place is open', () => {
      showActionPanelTitlebar('Substack');
      setPanelSkip({ name: 'Substack', skip: () => {}, published: () => {} });
      setPanelSkip(null);
      expect(skips()).toHaveLength(0);
    });
  });

  describe('toolbar Reload', () => {
    const pressReload = async () => {
      document.querySelector<HTMLButtonElement>('[data-action="reload"]')!.click();
      await vi.waitFor(() => expect(invoke).toHaveBeenCalled());
    };

    beforeEach(() => { vi.mocked(invoke).mockReset().mockResolvedValue(undefined); });
    afterEach(() => hideLoginFailureOverlay());

    test('asks the host to reload and clears the failure view, which would cover the reloaded page', async () => {
      showActionPanelTitlebar('Matters', 'matters');
      await showLoginFailureOverlay('offline', 'blog.example.test');
      await pressReload();
      expect(invoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'reload' });
      expect(document.querySelector('.moss-login-failure-overlay--visible')).toBeNull();
    });
  });
});
