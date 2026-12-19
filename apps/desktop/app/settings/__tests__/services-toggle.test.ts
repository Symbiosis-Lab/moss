/**
 * Tests for toggle switch styling in ServicesSection.
 *
 * Verifies that toggles use design system primitives (.moss-toggle* classes)
 * instead of inline styles, and render correctly in both ON and OFF states.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

// Use vi.hoisted() for mock variables referenced in vi.mock() factories
const { mockInvoke } = vi.hoisted(() => ({
  mockInvoke: vi.fn(),
}));

vi.mock('../../platform/invoke', () => ({
  invoke: mockInvoke,
}));

import { SERVICES, ServicesSection } from '../sections/services';

describe('ServicesSection toggle styling', () => {
  let container: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    container = document.createElement('div');
    document.body.appendChild(container);

    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === 'get_features_toggle') {
        return Promise.resolve({
          comments: true,
          rss_footer: false,
        });
      }
      return Promise.resolve();
    });
  });

  async function mountSection(): Promise<void> {
    const section = new ServicesSection({ projectPath: '/tmp/test-site' });
    await section.mount(container);
  }

  function getSwitches(): HTMLElement[] {
    return Array.from(container.querySelectorAll('[role="switch"]')) as HTMLElement[];
  }

  it('renders toggle switches with role="switch"', async () => {
    await mountSection();
    const switches = getSwitches();
    expect(switches.length).toBe(SERVICES.length);
  });

  it('sets aria-checked based on toggle state', async () => {
    await mountSection();
    const switches = getSwitches();
    // comments=on; a key the backend map omits reads off.
    expect(switches[0].getAttribute('aria-checked')).toBe('true');
    expect(switches[1].getAttribute('aria-checked')).toBe('false');
    expect(switches[2].getAttribute('aria-checked')).toBe('false');
    expect(switches[3].getAttribute('aria-checked')).toBe('false');
  });

  describe('OFF state — uses .moss-toggle__switch class (no active modifier)', () => {
    it('switch track has moss-toggle__switch class but not active', async () => {
      await mountSection();
      const offSwitch = getSwitches()[1]; // rss_footer = off
      expect(offSwitch.classList.contains('moss-toggle__switch')).toBe(true);
      expect(offSwitch.classList.contains('active')).toBe(false);
    });

    it('switch track has no inline background style (uses CSS class)', async () => {
      await mountSection();
      const offSwitch = getSwitches()[1];
      expect(offSwitch.style.background).toBe('');
      expect(offSwitch.style.cssText).toBe('');
    });
  });

  describe('ON state — uses .moss-toggle__switch.active class', () => {
    it('switch track has moss-toggle__switch and active classes', async () => {
      await mountSection();
      const onSwitch = getSwitches()[0]; // comments = on
      expect(onSwitch.classList.contains('moss-toggle__switch')).toBe(true);
      expect(onSwitch.classList.contains('active')).toBe(true);
    });

    it('switch track has no inline background style (uses CSS class)', async () => {
      await mountSection();
      const onSwitch = getSwitches()[0];
      expect(onSwitch.style.background).toBe('');
      expect(onSwitch.style.cssText).toBe('');
    });
  });

  describe('no hardcoded colors', () => {
    it('does not use any hardcoded hex colors in toggle markup', async () => {
      await mountSection();
      const rows = container.querySelectorAll('.moss-toggle');
      for (const row of rows) {
        expect((row as HTMLElement).style.cssText).not.toMatch(/#[0-9a-fA-F]{3,6}/);
      }
    });

    it('uses .moss-toggle primitive class on each service row', async () => {
      await mountSection();
      const toggleRows = container.querySelectorAll('.moss-toggle');
      expect(toggleRows.length).toBe(SERVICES.length);
    });
  });

  describe('primitive structure', () => {
    it('each toggle has a .moss-toggle__body with label and description', async () => {
      await mountSection();
      const bodies = container.querySelectorAll('.moss-toggle__body');
      expect(bodies.length).toBe(SERVICES.length);
    });

    it('there is no Analytics row: analytics follows hosting', async () => {
      await mountSection();
      expect(container.querySelector('[data-service="analytics"]')).toBeNull();
      const labels = Array.from(container.querySelectorAll('.moss-toggle__label'), (l) => l.textContent);
      expect(labels).toEqual(['Comments', 'RSS feed', 'Published with moss', 'Floating navigation', 'Quote cards', 'Search box']);
    });
  });

  it('toggles never render a pre-deploy or hosting hint banner', async () => {
    await mountSection();
    expect(container.querySelector('.moss-section__description')).toBeNull();
  });
});
