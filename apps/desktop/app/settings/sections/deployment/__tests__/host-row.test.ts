/**
 * Unit tests for the deploy-target Host row.
 *
 * The row is always a dropdown — even with one target — so the control
 * never shape-shifts when a second target appears.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { createHostRow, mapDeployTargets } from '../host-row';
import type { HostTarget, SetDeployTargetResultLike } from '../host-row';
import type { DeployTargets, Result } from '../../../../bindings';

const MOSS_ONLY: HostTarget[] = [{ id: 'moss', label: 'moss hosting' }];
const TWO_TARGETS: HostTarget[] = [
  { id: 'moss', label: 'moss hosting' },
  { id: 'github', label: 'GitHub' },
];

const okSelect = async (): Promise<SetDeployTargetResultLike | undefined> => ({ status: 'ok' });

function mount(opts?: {
  targets?: HostTarget[];
  currentId?: string;
  onSelect?: (id: string) => Promise<SetDeployTargetResultLike | undefined>;
  onAddHost?: () => void;
}) {
  const row = createHostRow({
    getTargets: async () => ({
      targets: opts?.targets ?? MOSS_ONLY,
      currentId: opts?.currentId ?? 'moss',
    }),
    onSelect: opts?.onSelect ?? okSelect,
    onAddHost: opts?.onAddHost ?? (() => {}),
  });
  document.body.appendChild(row.el);
  return row;
}

/** Flush microtasks so runGuarded settles. */
const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

describe('createHostRow', () => {
  let row: ReturnType<typeof createHostRow> | null = null;

  beforeEach(() => {
    document.body.innerHTML = '';
  });

  afterEach(() => {
    row?.destroy();
    row = null;
    document.body.innerHTML = '';
  });

  it('a seeded row names the real target before any fetch resolves', () => {
    // No refresh(), no flush — the first frame is the assertion. Without the
    // seed the trigger reads the literal 'moss' until getTargets lands.
    row = createHostRow({
      getTargets: async () => ({ targets: TWO_TARGETS, currentId: 'github' }),
      initial: { targets: TWO_TARGETS, currentId: 'github' },
      onSelect: okSelect,
      onAddHost: () => {},
    });
    document.body.appendChild(row.el);

    const trigger = row.el.querySelector('[data-action="host-trigger"]');
    expect(trigger!.textContent).toContain('GitHub');
  });

  it('renders the current target as the trigger value', async () => {
    row = mount();
    await row.refresh();

    const trigger = row.el.querySelector('[data-action="host-trigger"]');
    expect(trigger).not.toBeNull();
    expect(trigger!.textContent).toContain('moss hosting');
    expect(trigger!.getAttribute('aria-expanded')).toBe('false');
  });

  it('is a dropdown even with a single target — menu shows the target and Add a host', async () => {
    row = mount();
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();

    const menu = document.querySelector('.ctx-menu');
    expect(menu).not.toBeNull();
    const options = menu!.querySelectorAll('.ctx-item');
    expect(options.length).toBe(2); // moss hosting + the add item
    expect(options[0].textContent).toContain('moss hosting');
    expect(options[0].getAttribute('aria-current')).toBe('true');
    // The add affordance is a LABELED row, set apart from the hosts by a rule.
    const add = options[1] as HTMLElement;
    expect(add.getAttribute('data-action')).toBe('add-host');
    expect(add.textContent).toContain('Add a host');
    expect(menu!.querySelector('[role="separator"]')).not.toBeNull();
  });

  it('lists every target with the current one selected', async () => {
    row = mount({ targets: TWO_TARGETS, currentId: 'github' });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();

    const options = document.querySelectorAll('.ctx-item');
    expect(options.length).toBe(3);
    const github = Array.from(options).find((o) => o.textContent?.includes('GitHub'));
    expect(github?.getAttribute('aria-current')).toBe('true');
    const moss = Array.from(options).find((o) => o.textContent?.includes('moss hosting'));
    expect(moss?.hasAttribute('aria-current')).toBe(false);
  });

  it('selecting a target calls onSelect, closes the menu, updates the trigger', async () => {
    const onSelect = vi.fn(okSelect);
    row = mount({ targets: TWO_TARGETS, currentId: 'moss', onSelect });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    const github = Array.from(document.querySelectorAll('.ctx-item')).find((o) =>
      o.textContent?.includes('GitHub'),
    ) as HTMLElement;
    github.click();

    expect(onSelect).toHaveBeenCalledWith('github');
    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(row.el.querySelector('[data-action="host-trigger"]')!.textContent).toContain('GitHub');
  });

  it('Add a host… calls onAddHost and closes the menu', async () => {
    const onAddHost = vi.fn();
    row = mount({ onAddHost });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    const add = document.querySelector('[data-action="add-host"]') as HTMLElement;
    add.click();

    expect(onAddHost).toHaveBeenCalledOnce();
    expect(document.querySelector('.ctx-menu')).toBeNull();
  });

  it('Escape closes the menu without selecting', async () => {
    const onSelect = vi.fn(okSelect);
    row = mount({ targets: TWO_TARGETS, onSelect });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    expect(document.querySelector('.ctx-menu')).not.toBeNull();

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));

    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(onSelect).not.toHaveBeenCalled();
  });

  describe('keyboard (the shared ctx-menu model)', () => {
    const key = (k: string): void => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
    };
    const focused = (): string | null =>
      (document.activeElement as HTMLElement | null)?.getAttribute('data-action') ?? null;

    async function openByKeyboard(onSelect = vi.fn(okSelect), onAddHost = vi.fn()) {
      row = mount({ targets: TWO_TARGETS, currentId: 'moss', onSelect, onAddHost });
      await row.refresh();
      const trigger = row.el.querySelector('[data-action="host-trigger"]') as HTMLElement;
      trigger.focus();
      trigger.click(); // detail 0: what Enter or Space on a focused button dispatches
      return { trigger, onSelect, onAddHost };
    }

    it('opening from the keyboard lands on the first row; arrows move and wrap, Home/End jump', async () => {
      await openByKeyboard();
      expect(focused()).toBe('host:moss');
      key('ArrowDown');
      expect(focused()).toBe('host:github');
      key('ArrowDown');
      expect(focused()).toBe('add-host');
      key('ArrowDown');
      expect(focused()).toBe('host:moss'); // wraps
      key('ArrowUp');
      expect(focused()).toBe('add-host');
      key('Home');
      expect(focused()).toBe('host:moss');
      key('End');
      expect(focused()).toBe('add-host');
    });

    it('Enter picks the focused host and closes; Space does the same', async () => {
      const { onSelect } = await openByKeyboard();
      key('ArrowDown');
      key('Enter');
      expect(onSelect).toHaveBeenCalledWith('github');
      expect(document.querySelector('.ctx-menu')).toBeNull();

      const second = vi.fn();
      row!.destroy();
      document.body.innerHTML = '';
      await openByKeyboard(undefined, second);
      key('End');
      key(' ');
      expect(second).toHaveBeenCalledOnce();
    });

    it('Escape closes and focus returns to the trigger', async () => {
      const { trigger, onSelect } = await openByKeyboard();
      key('ArrowDown');
      key('Escape');
      expect(document.querySelector('.ctx-menu')).toBeNull();
      expect(document.activeElement).toBe(trigger);
      expect(trigger.getAttribute('aria-expanded')).toBe('false');
      expect(onSelect).not.toHaveBeenCalled();
    });

    it('a pointer click opens without taking focus from the trigger', async () => {
      row = mount({ targets: TWO_TARGETS });
      await row.refresh();
      const trigger = row.el.querySelector('[data-action="host-trigger"]') as HTMLElement;
      trigger.focus();
      trigger.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
      expect(document.querySelector('.ctx-menu')).not.toBeNull();
      expect(document.activeElement).toBe(trigger);
    });

    it('clicking the trigger again closes the menu', async () => {
      const { trigger } = await openByKeyboard();
      trigger.click();
      expect(document.querySelector('.ctx-menu')).toBeNull();
    });
  });

  it('pressing outside closes the menu', async () => {
    row = mount();
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    expect(document.querySelector('.ctx-menu')).not.toBeNull();

    await new Promise((r) => setTimeout(r, 0)); // outside-listener attaches on a timeout
    // mousedown, not click: the shared dismisser closes on the press, so the
    // menu is gone before the mouse comes back up.
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));

    expect(document.querySelector('.ctx-menu')).toBeNull();
  });

  it('a failed persist reverts the trigger to the previous host (error-result shape)', async () => {
    // setDeployTarget resolves `{status:'error'}` — runGuarded alone never
    // sees it, so without the explicit `.status` check the trigger keeps
    // claiming a host that never saved.
    const onSelect = vi.fn(
      async (): Promise<SetDeployTargetResultLike> => ({ status: 'error', error: 'disk full' }),
    );
    row = mount({ targets: TWO_TARGETS, currentId: 'moss', onSelect });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    const github = Array.from(document.querySelectorAll('.ctx-item')).find((o) =>
      o.textContent?.includes('GitHub'),
    ) as HTMLElement;
    github.click();
    await flush();

    expect(onSelect).toHaveBeenCalledWith('github');
    const trigger = row.el.querySelector('[data-action="host-trigger"]')!;
    expect(trigger.textContent).toContain('moss hosting');
    expect(trigger.textContent).not.toContain('GitHub');
  });

  it('a REJECTED persist also reverts the trigger (bindings rethrow shape)', async () => {
    const onSelect = vi.fn(async (): Promise<SetDeployTargetResultLike> => {
      throw new Error('ipc down');
    });
    row = mount({ targets: TWO_TARGETS, currentId: 'moss', onSelect });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    const github = Array.from(document.querySelectorAll('.ctx-item')).find((o) =>
      o.textContent?.includes('GitHub'),
    ) as HTMLElement;
    github.click();
    await flush();

    const trigger = row.el.querySelector('[data-action="host-trigger"]')!;
    expect(trigger.textContent).toContain('moss hosting');
    expect(trigger.textContent).not.toContain('GitHub');
  });

  it('two overlapping failed persists cannot interleave into a host nobody persisted', async () => {
    // With three targets A→B→C: click B (persist hangs), then click C
    // (persist hangs), then both fail. A stale failure must not clobber the
    // newer click (B's failure is a no-op while C owns the trigger), and the
    // final revert must land on the last id the BACKEND confirmed — A — not
    // on B, which is just an earlier optimistic paint that never persisted
    // either. The unguarded version showed B while the backend still held A.
    const THREE: HostTarget[] = [
      { id: 'moss', label: 'moss hosting' },
      { id: 'github', label: 'GitHub' },
      { id: 'onionpress', label: 'OnionPress' },
    ];
    const settles: Array<(v: SetDeployTargetResultLike) => void> = [];
    const onSelect = vi.fn(
      (): Promise<SetDeployTargetResultLike> => new Promise((r) => settles.push(r)),
    );
    row = mount({ targets: THREE, currentId: 'moss', onSelect });
    await row.refresh();

    const pick = (label: string): void => {
      (row!.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
      const item = Array.from(document.querySelectorAll('.ctx-item')).find((o) =>
        o.textContent?.includes(label),
      ) as HTMLElement;
      item.click();
    };

    pick('GitHub'); // persist B in flight
    pick('OnionPress'); // persist C in flight; trigger paints C

    settles[0]({ status: 'error', error: 'backend down' }); // B fails late
    await flush();
    const trigger = (): string =>
      row!.el.querySelector('[data-action="host-trigger"]')!.textContent ?? '';
    expect(trigger()).toContain('OnionPress'); // C still owns the trigger

    settles[1]({ status: 'error', error: 'backend down' }); // C fails too
    await flush();
    expect(trigger()).toContain('moss hosting'); // backend truth, not paint B
    expect(trigger()).not.toContain('GitHub');
    expect(trigger()).not.toContain('OnionPress');
  });

  it('a persist failing after destroy() leaves the detached trigger alone', async () => {
    let reject: (e: unknown) => void = () => {};
    const onSelect = vi.fn(
      (): Promise<SetDeployTargetResultLike> => new Promise((_res, rej) => { reject = rej; }),
    );
    row = mount({ targets: TWO_TARGETS, currentId: 'moss', onSelect });
    await row.refresh();

    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    const github = Array.from(document.querySelectorAll('.ctx-item')).find((o) =>
      o.textContent?.includes('GitHub'),
    ) as HTMLElement;
    github.click();
    row.destroy();
    reject(new Error('too late'));
    await flush();
    // No revert-write into a detached node: the optimistic label just stays.
    expect(row.el.querySelector('[data-action="host-trigger"]')!.textContent).toContain('GitHub');
  });

  it('a REJECTED targets read never throws out of refresh — the row stays usable', async () => {
    const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
    row = createHostRow({
      getTargets: async () => {
        throw new Error('get_deploy_targets exploded');
      },
      onSelect: okSelect,
      onAddHost: () => {},
    });
    document.body.appendChild(row.el);

    // Callers fire this as `void row.refresh()`; a rejection would surface as
    // an unhandled promise rejection and abandon the row mid-render.
    await expect(row.refresh()).resolves.toBeUndefined();
    expect(spy).toHaveBeenCalled();

    // The trigger still opens (last-known targets, "Add a host…" reachable).
    (row.el.querySelector('[data-action="host-trigger"]') as HTMLElement).click();
    expect(document.querySelector('[data-action="add-host"]')).not.toBeNull();
  });

  it('a targets read that resolves after destroy() does not write to a detached node', async () => {
    let settle: (v: { targets: HostTarget[]; currentId: string }) => void = () => {};
    row = createHostRow({
      getTargets: () => new Promise((r) => { settle = r; }),
      onSelect: okSelect,
      onAddHost: () => {},
    });
    document.body.appendChild(row.el);
    const pending = row.refresh();

    row.destroy();
    settle({ targets: TWO_TARGETS, currentId: 'github' });
    await pending;

    expect(row.el.querySelector('[data-action="host-trigger"]')!.textContent).not.toContain(
      'GitHub',
    );
  });
});

describe('mapDeployTargets — wiring get_deploy_targets to the Host row', () => {
  it('maps {id,name}→{id,label} and current→currentId', () => {
    const res: Result<DeployTargets, string> = {
      status: 'ok',
      data: {
        targets: [
          { id: 'moss', name: 'moss hosting', published: false },
          { id: 'onionpress', name: 'OnionPress', published: true },
        ],
        current: 'onionpress',
      },
    };
    expect(mapDeployTargets(res)).toEqual({
      targets: [
        { id: 'moss', label: 'moss hosting' },
        { id: 'onionpress', label: 'OnionPress' },
      ],
      currentId: 'onionpress',
    });
  });

  it('falls back to a moss-only row on a command error (control still renders)', () => {
    const res: Result<DeployTargets, string> = { status: 'error', error: 'no project open' };
    const mapped = mapDeployTargets(res);
    expect(mapped.currentId).toBe('moss');
    expect(mapped.targets).toHaveLength(1);
    expect(mapped.targets[0].id).toBe('moss');
  });

  it('falls back to a moss-only row on an undefined/malformed result (never throws)', () => {
    for (const bad of [undefined, null, { status: 'ok' } as unknown]) {
      const mapped = mapDeployTargets(bad as Result<DeployTargets, string> | null | undefined);
      expect(mapped.currentId).toBe('moss');
      expect(mapped.targets.map((tgt) => tgt.id)).toEqual(['moss']);
    }
  });
});
