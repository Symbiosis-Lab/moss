import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { RemovedAddressModal, hostOf } from '../publish-preflight-modal';
import type { PendingRemoval, PendingRemovals, ProposedRedirect } from '../../../platform/fs';

const generated: PendingRemoval = { path: 'essay/index.html', address: '/essay/', cause: { kind: 'generated' } };
const moved: PendingRemoval = { path: 'old/index.html', address: '/old/', cause: { kind: 'moved', to: '/new/' } };
const kept: PendingRemoval = { path: 'notes.html', address: '/notes.html', cause: { kind: 'still_in_folder', source: 'notes.md' } };
const opened: PendingRemoval = { path: 'letters/index.html', address: '/letters/', cause: { kind: 'opened' } };
const inInbox: PendingRemoval = { path: 'essays/on-rivers/index.html', address: '/essays/on-rivers/', cause: { kind: 'in_inbox', source: 'essays/on-rivers.md' } };

/** The engine's answer for `removals`: one redirect per moved page unless `redirects` groups them. */
function pendingOf(removals: PendingRemoval[], redirects?: ProposedRedirect[]): PendingRemovals {
  return {
    removals,
    redirects: redirects ?? removals.flatMap((r) => r.cause.kind === 'moved' ? [{ from: r.address, to: r.cause.to, paths: [r.path] }] : []),
  };
}

type Redirect = (from: string, to: string) => Promise<PendingRemovals | null>;

function open(
  removals: PendingRemoval[] | PendingRemovals,
  host = 'www.example.com',
  onAccept: (p: string[]) => Promise<boolean> = async () => true,
  onRedirect: Redirect = async () => null,
  onCleared: () => void = () => {},
): RemovedAddressModal {
  const pending = Array.isArray(removals) ? pendingOf(removals) : removals;
  const modal = new RemovedAddressModal({ pending, host, onAccept, onRedirect, onCleared });
  modal.open();
  return modal;
}

const rows = () => [...document.querySelectorAll('.moss-publish-preflight-row')];
const text = (row: Element, sel: string) => row.querySelector(sel)?.textContent;
const key = (name: string) => document.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true }));

describe('hostOf', () => {
  it('reads the host from the site address, or says nothing', () => {
    expect(hostOf('https://www.example.com/blog')).toBe('www.example.com');
    expect(hostOf('www.example.com')).toBe('www.example.com');
    expect(hostOf('')).toBe('');
    expect(hostOf(null)).toBe('');
  });
});

describe('RemovedAddressModal', () => {
  beforeEach(() => {
    setLocale('en');
    document.body.innerHTML = '';
  });
  afterEach(() => {
    document.querySelectorAll('.moss-modal, .moss-modal-backdrop').forEach((n) => n.remove());
  });

  it('uses the preflight modal structure and one row per removal', () => {
    open([generated, moved, kept]);
    expect(document.querySelector('.moss-modal--confirm.moss-modal--publish-preflight')).not.toBeNull();
    expect(rows()).toHaveLength(3);
    expect(document.querySelector('.moss-publish-preflight-rows')?.getAttribute('aria-label'))
      .toBe('Pages that will go offline');
  });

  it('prints host plus the engine address, and a cause per kind', () => {
    open([generated, moved, kept]);
    const [a, b, c] = rows();
    expect(text(a!, 'code.moss-publish-preflight-reference')).toBe('www.example.com/essay/');
    expect(text(a!, '.moss-publish-preflight-cause')).toBe('No longer published');
    expect(text(b!, 'code.moss-publish-preflight-reference')).toBe('www.example.com/old/');
    expect(text(b!, '.moss-publish-preflight-cause')).toBe('Moved to /new/, and the old link has no redirect');
    expect(text(c!, 'code.moss-publish-preflight-reference')).toBe('www.example.com/notes.html');
    expect(text(c!, '.moss-publish-preflight-cause')).toBe('Still in your folder, but no longer published');
  });

  it('prints the bare address when the host is unknown', () => {
    open([generated], '');
    expect(text(rows()[0]!, 'code')).toBe('/essay/');
  });

  it('counts pages in the title, singular and plural, with no body under it', () => {
    open([generated]);
    expect(document.querySelector('.moss-modal-title')?.textContent).toBe('1 page will go offline');
    expect(document.querySelector('.moss-modal-body')).toBeNull();
    document.querySelectorAll('.moss-modal, .moss-modal-backdrop').forEach((n) => n.remove());
    open([generated, kept]);
    expect(document.querySelector('.moss-modal-title')?.textContent).toBe('2 pages will go offline');
  });

  it('speaks Chinese', () => {
    setLocale('zh-hans');
    open([generated, moved]);
    expect(document.querySelector('.moss-modal-title')?.textContent).toBe('2 个页面将下线');
    expect(document.querySelector('.moss-modal-body')).toBeNull();
    expect(text(rows()[1]!, '.moss-publish-preflight-cause')).toBe('已移到 /new/，旧链接没有跳转');
    expect(document.querySelector('[data-action="cancel"]')?.textContent).toBe('取消');
    expect(document.querySelector('[data-action="publish-anyway"]')?.textContent).toBe('仍然发布');
  });

  it('says a members-only address will be open to everyone, not that it will go offline', () => {
    open([opened]);
    expect(document.querySelector('.moss-modal-title')?.textContent)
      .toBe('After this publish, 1 address for members only will be open to everyone.');
    expect(document.querySelector('.moss-modal-body')?.textContent)
      .toBe('To keep it for members, set members on the page, or under cascade on its folder home page.');
    expect(document.querySelector('.moss-publish-preflight-rows')?.getAttribute('aria-label'))
      .toBe('Addresses that will be open to everyone');
    expect(text(rows()[0]!, 'code')).toBe('www.example.com/letters/');
    expect(rows()[0]!.querySelector('.moss-publish-preflight-cause')).toBeNull();
    expect(document.body.textContent).not.toContain('Not found');
  });

  it('leads with the opened addresses, then counts the lost pages under their own heading', async () => {
    const onAccept = vi.fn(async () => true);
    open([generated, opened, moved], 'www.example.com', onAccept);
    expect(document.querySelector('.moss-modal-title')?.textContent)
      .toBe('After this publish, 1 address for members only will be open to everyone.');
    const items = [...document.querySelectorAll('.moss-publish-preflight-rows > li')];
    expect(items.map((li) => li.querySelector('code')?.textContent ?? li.textContent)).toEqual([
      'www.example.com/letters/',
      '2 pages will go offline',
      'www.example.com/essay/',
      'www.example.com/old/',
    ]);
    expect(document.querySelector('.moss-publish-preflight-rows')?.getAttribute('aria-label'))
      .toBe('Addresses that will be open to everyone · Pages that will go offline');
    document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!.click();
    await vi.waitFor(() => expect(onAccept).toHaveBeenCalledWith(['essay/index.html', 'letters/index.html', 'old/index.html']));
  });

  it("says a page in a form's inbox is public, and gives both ways out", async () => {
    const onAccept = vi.fn(async () => true);
    open([inInbox], 'www.example.com', onAccept);
    expect(document.querySelector('.moss-modal-title')?.textContent).toBe("1 page in a form's inbox is public on your site");
    expect(document.querySelector('.moss-modal-body')?.textContent).toBe('An inbox is private. Publish to take this page offline, or move its file out of the inbox to keep it public.');
    expect(text(rows()[0]!, 'code')).toBe('www.example.com/essays/on-rivers/');
    expect(rows()[0]!.textContent).toContain('essays/on-rivers.md');
    expect(document.body.textContent).not.toContain('Still in your folder');
    const accept = document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!;
    expect(accept.textContent).toBe('Publish');
    accept.click();
    await vi.waitFor(() => expect(onAccept).toHaveBeenCalledWith(['essays/on-rivers/index.html']));
  });

  it('leads with the inbox, and drops each lower heading once its section is empty', async () => {
    open([moved, opened, inInbox], 'www.example.com', undefined, async () => pendingOf([opened, inInbox]));
    const visible = () => [...document.querySelectorAll<HTMLElement>('.moss-publish-preflight-rows > li')]
      .filter((li) => !li.hidden).map((li) => li.querySelector('code')?.textContent ?? li.textContent);
    expect(visible()).toEqual([
      'www.example.com/essays/on-rivers/',
      'After this publish, 1 address for members only will be open to everyone.',
      'www.example.com/letters/',
      '1 page will go offline',
      'www.example.com/old/',
    ]);
    expect(document.querySelector('[data-action="publish-anyway"]')?.textContent).toBe('Publish anyway');
    document.querySelector<HTMLButtonElement>('[data-action="redirect"]')!.click();
    await vi.waitFor(() => expect(visible()).not.toContain('1 page will go offline'));
    expect(visible()).toContain('After this publish, 1 address for members only will be open to everyone.');
  });

  it('words the opened case in Chinese', () => {
    setLocale('zh-hans');
    open([opened, { ...opened, path: 'map/rows.csv', address: '/map/rows.csv' }]);
    expect(document.querySelector('.moss-modal-title')?.textContent).toBe('发布后，2 个仅限会员的地址会对所有人公开。');
    expect(document.querySelector('.moss-modal-body')?.textContent)
      .toBe('要继续仅限会员，在每个页面上设置 members，或在它们所在文件夹首页的 cascade 下设置。');
    expect(rows().map((row) => text(row, 'code'))).toEqual(['www.example.com/letters/', 'www.example.com/map/rows.csv']);
  });

  it('Cancel and Escape close without accepting', () => {
    const onAccept = vi.fn(async () => true);
    open([generated], 'www.example.com', onAccept);
    document.querySelector<HTMLButtonElement>('[data-action="cancel"]')!.click();
    expect(document.querySelector('.moss-modal--publish-preflight.visible')).toBeNull();
    open([generated], 'www.example.com', onAccept);
    key('Escape');
    expect(document.querySelector('.moss-modal--publish-preflight.visible')).toBeNull();
    expect(onAccept).not.toHaveBeenCalled();
  });

  it('Publish anyway accepts exactly the rows shown, once, and closes', async () => {
    const onAccept = vi.fn(async () => true);
    const modal = open([generated, moved], 'www.example.com', onAccept);
    const go = document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!;
    go.click();
    go.click(); // disabled while in flight
    await vi.waitFor(() => expect(modal.isOpen()).toBe(false));
    expect(onAccept).toHaveBeenCalledTimes(1);
    expect(onAccept).toHaveBeenCalledWith(['essay/index.html', 'old/index.html']);
  });

  it('cannot be dismissed while the acceptance is in flight', async () => {
    let finish!: (ok: boolean) => void;
    const modal = open([generated], 'www.example.com', () => new Promise<boolean>((r) => { finish = r; }));
    document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!.click();
    key('Escape');
    document.querySelector<HTMLElement>('.moss-modal-backdrop')!.click();
    expect(modal.isOpen()).toBe(true);
    expect(document.querySelector<HTMLButtonElement>('[data-action="cancel"]')!.disabled).toBe(true);
    finish(true);
    await vi.waitFor(() => expect(modal.isOpen()).toBe(false));
  });

  it('stays open and dismissable again when the acceptance is not recorded', async () => {
    const modal = open([generated], 'www.example.com', async () => false);
    const go = document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!;
    go.click();
    await vi.waitFor(() => expect(go.disabled).toBe(false));
    expect(modal.isOpen()).toBe(true);
    key('Escape');
    expect(modal.isOpen()).toBe(false);
  });

  describe('Redirect', () => {
    const movedB: PendingRemoval = { path: 'old/b/index.html', address: '/old/b/', cause: { kind: 'moved', to: '/new/b/' } };
    const folder: ProposedRedirect = { from: '/old/', to: '/new/', paths: ['old/index.html', 'old/b/index.html'] };
    const redirectButtons = () => [...document.querySelectorAll<HTMLButtonElement>('[data-action="redirect"]')];

    it('offers one Redirect per proposed line, and none where there is nowhere to send', () => {
      open(pendingOf([generated, moved, movedB, kept], [folder]));
      expect(document.querySelector('.moss-modal-title')?.textContent).toBe('4 pages will go offline');
      expect(rows().map((row) => text(row, 'code'))).toEqual(['www.example.com/essay/', 'www.example.com/old/', 'www.example.com/notes.html']);
      expect(text(rows()[1]!, '.moss-publish-preflight-cause')).toBe('2 pages moved to /new/, and the old links have no redirect');
      expect(redirectButtons()).toHaveLength(1);
      expect(rows()[1]!.contains(redirectButtons()[0]!)).toBe(true);
    });

    it('writes the line and, once nothing is pending, closes and carries on with the publish, accepting nothing', async () => {
      let finish!: (fresh: PendingRemovals) => void;
      const onRedirect = vi.fn<Redirect>(() => new Promise((r) => { finish = r; }));
      const onAccept = vi.fn(async () => true);
      const onCleared = vi.fn();
      const modal = open(pendingOf([moved, movedB], [folder]), 'www.example.com', onAccept, onRedirect, onCleared);
      const button = redirectButtons()[0]!;
      button.click();
      expect(onRedirect).toHaveBeenCalledWith('/old/', '/new/');
      expect(button.disabled).toBe(true);
      expect(button.getAttribute('aria-busy')).toBe('true');
      expect(onCleared).not.toHaveBeenCalled();
      finish(pendingOf([]));
      await vi.waitFor(() => expect(modal.isOpen()).toBe(false));
      expect(onCleared).toHaveBeenCalledTimes(1);
      expect(onAccept).not.toHaveBeenCalled();
    });

    it('carries on once when two redirects in flight both leave nothing pending', async () => {
      const finishes: Array<(fresh: PendingRemovals) => void> = [];
      const onCleared = vi.fn();
      open([moved, movedB], 'www.example.com', async () => true, () => new Promise((r) => { finishes.push(r); }), onCleared);
      redirectButtons().forEach((b) => b.click());
      expect(finishes).toHaveLength(2);
      finishes.forEach((finish) => finish(pendingOf([])));
      await vi.waitFor(() => expect(onCleared).toHaveBeenCalled());
      await Promise.resolve();
      expect(onCleared).toHaveBeenCalledTimes(1);
    });

    it('keeps Publish anyway, and accepts only what is still lost, while other rows remain', async () => {
      const onAccept = vi.fn(async () => true);
      open([generated, moved], 'www.example.com', onAccept, async () => pendingOf([generated]));
      redirectButtons()[0]!.click();
      await vi.waitFor(() => expect(redirectButtons()).toHaveLength(0));
      const go = document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!;
      expect(go.textContent).toBe('Publish anyway');
      go.click();
      await vi.waitFor(() => expect(onAccept).toHaveBeenCalledWith(['essay/index.html']));
    });

    it('counts only the pages still going offline once a row is redirected', async () => {
      open([generated, moved], 'www.example.com', async () => true, async () => pendingOf([generated]));
      expect(document.querySelector('.moss-modal-title')?.textContent).toBe('2 pages will go offline');
      redirectButtons()[0]!.click();
      await vi.waitFor(() => expect(document.querySelector('.moss-modal-title')?.textContent).toBe('1 page will go offline'));
    });

    it('recounts the lost heading under the opened title', async () => {
      open([opened, generated, moved], 'www.example.com', async () => true, async () => pendingOf([opened, generated]));
      redirectButtons()[0]!.click();
      await vi.waitFor(() => expect(redirectButtons()).toHaveLength(0));
      const items = [...document.querySelectorAll('.moss-publish-preflight-rows > li')];
      expect(items[1]!.textContent).toBe('1 page will go offline');
      expect(document.querySelector('.moss-modal-title')?.textContent)
        .toBe('After this publish, 1 address for members only will be open to everyone.');
    });

    const shownHeadings = () => [...document.querySelectorAll<HTMLLIElement>('.moss-publish-preflight-rows > li:not(.moss-publish-preflight-row)')]
      .filter((li) => !li.hidden).map((li) => li.textContent);
    const openedB: PendingRemoval = { path: 'letters/b/index.html', address: '/letters/b/', cause: { kind: 'opened' } };
    const keepOpened = (removal: PendingRemoval): ProposedRedirect => ({ from: removal.address, to: '/kept/', paths: [removal.path] });

    it('drops the offline heading, never counting zero, once every offline row is redirected', async () => {
      open([opened, moved], 'www.example.com', async () => true, async () => pendingOf([opened]));
      redirectButtons()[0]!.click();
      await vi.waitFor(() => expect(redirectButtons()).toHaveLength(0));
      expect(shownHeadings()).toEqual([]);
      expect(document.body.textContent).not.toContain('0 pages');
      expect(document.querySelector('.moss-modal-title')?.textContent)
        .toBe('After this publish, 1 address for members only will be open to everyone.');
      expect(text(rows()[1]!, '.moss-publish-preflight-cause')).toBe('Redirects to /new/');
    });

    it('titles the modal as the remaining section alone once the first section empties', async () => {
      open(pendingOf([opened, generated], [keepOpened(opened)]), 'www.example.com', async () => true, async () => pendingOf([generated]));
      redirectButtons()[0]!.click();
      await vi.waitFor(() => expect(redirectButtons()).toHaveLength(0));
      expect(document.querySelector('.moss-modal-title')?.textContent).toBe('1 page will go offline');
      expect(document.querySelector('.moss-modal-body')).toBeNull();
      expect(shownHeadings()).toEqual([]);
      expect(rows()).toHaveLength(2);
    });

    it('rewrites the body in the singular when two opened addresses become one', async () => {
      open(pendingOf([opened, openedB], [keepOpened(openedB)]), 'www.example.com', async () => true, async () => pendingOf([opened]));
      expect(document.querySelector('.moss-modal-body')?.textContent)
        .toBe('To keep them for members, set members on each page, or under cascade on their folder home page.');
      redirectButtons()[0]!.click();
      await vi.waitFor(() => expect(document.querySelector('.moss-modal-body')?.textContent)
        .toBe('To keep it for members, set members on the page, or under cascade on its folder home page.'));
    });

    it.each([
      ['still pending', async () => pendingOf([moved])],
      ['not written', async () => null],
      ['refused with an error', async () => { throw new Error('refused'); }],
    ])('stays open, says so and offers the button again when the redirect was %s', async (_, onRedirect: Redirect) => {
      const onCleared = vi.fn();
      const modal = open([moved], 'www.example.com', async () => true, onRedirect, onCleared);
      const button = redirectButtons()[0]!;
      button.click();
      await vi.waitFor(() => expect(button.disabled).toBe(false));
      expect(button.isConnected).toBe(true);
      expect(text(rows()[0]!, '.moss-publish-preflight-cause')).toBe('Moved to /new/, and the old link has no redirect');
      expect(text(rows()[0]!, '[role="alert"]')).toBe("That didn't go through. Try again.");
      expect(modal.isOpen()).toBe(true);
      expect(onCleared).not.toHaveBeenCalled();

      button.click();
      expect(rows()[0]!.querySelector('[role="alert"]')).toBeNull();
    });
  });
});
