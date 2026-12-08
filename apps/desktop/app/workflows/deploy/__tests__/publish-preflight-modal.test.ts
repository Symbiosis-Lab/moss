import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import {
  PublishPreflightModal,
  openPublishPreflightIfBroken,
} from '../publish-preflight-modal';

const projection = {
  build_generation: 14,
  missing_references: [
  {
    source_path: 'posts/dweb.md',
    reference: 'images/lost.jpg',
    source_span: { start_byte: 41, end_byte: 56, line: 8 },
    source_revision: 'a'.repeat(64),
  },
  {
    source_path: 'posts/dweb.md',
    reference: 'images/lost.jpg',
    source_span: { start_byte: 93, end_byte: 108, line: 19 },
    source_revision: 'a'.repeat(64),
  },
  {
    source_path: 'posts/archive.md',
    reference: 'cover.png',
    source_span: { start_byte: 4, end_byte: 13, line: 2 },
    source_revision: 'b'.repeat(64),
  },
  ],
};

function container(): HTMLElement {
  const element = document.querySelector<HTMLElement>('.moss-modal--publish-preflight.visible');
  if (!element) throw new Error('publish preflight modal is not open');
  return element;
}

function key(target: HTMLElement, name: string, shiftKey = false): void {
  target.dispatchEvent(new KeyboardEvent('keydown', {
    key: name,
    shiftKey,
    bubbles: true,
    cancelable: true,
  }));
}

describe('PublishPreflightModal', () => {
  beforeEach(() => {
    setLocale('en');
    document.body.innerHTML = '';
  });

  afterEach(() => {
    document.querySelectorAll('.moss-modal, .moss-modal-backdrop').forEach((node) => node.remove());
    vi.restoreAllMocks();
  });

  it('announces the report first and keeps title focus inside the modal trap', () => {
    const invoker = document.createElement('button');
    document.body.appendChild(invoker);
    invoker.focus();
    const modal = new PublishPreflightModal({ projection, onOpenAtLine: vi.fn() });
    modal.open();

    const dialog = container();
    const title = dialog.querySelector<HTMLElement>('.moss-modal-title')!;
    const firstOpen = dialog.querySelector<HTMLElement>('[data-action="open-at-line"]')!;
    const close = dialog.querySelector<HTMLElement>('[data-action="close"]')!;
    expect(title.textContent).toBe("Unable to publish: 3 references aren't in your folder.");
    expect(title.tabIndex).toBe(-1);
    expect(dialog.getAttribute('aria-labelledby')).toBe(title.id);
    expect(document.activeElement).toBe(title);

    key(title, 'Tab');
    expect(document.activeElement).toBe(firstOpen);
    title.focus();
    key(title, 'Tab', true);
    expect(document.activeElement).toBe(close);

    key(title, 'Enter');
    expect(modal.isOpen()).toBe(false);
    expect(document.activeElement).toBe(invoker);
  });

  it('renders one flat row for every occurrence and forwards its exact row payload', () => {
    const onOpenAtLine = vi.fn();
    const modal = new PublishPreflightModal({ projection, onOpenAtLine });
    modal.open();

    const rows = container().querySelectorAll('.moss-publish-preflight-row');
    expect(rows).toHaveLength(3);
    expect(rows[0].querySelector('code')?.textContent).toBe('images/lost.jpg');
    expect(rows[1].textContent).toContain('Line 19');
    expect(rows[0].textContent).toContain('Open at line 8');

    (rows[1].querySelector('[data-action="open-at-line"]') as HTMLButtonElement).click();
    expect(onOpenAtLine).toHaveBeenCalledOnce();
    expect(onOpenAtLine).toHaveBeenCalledWith({
      path: 'posts/dweb.md',
      buildGeneration: 14,
      sourceRevision: 'a'.repeat(64),
      sourceSpan: { start_byte: 93, end_byte: 108, line: 19 },
    });
    expect(modal.isOpen()).toBe(false);
    expect(document.activeElement).not.toBe(rows[1].querySelector('[data-action="open-at-line"]'));
  });

  it('stops on links to drafts with the same row and an Open action', () => {
    const onOpenAtLine = vi.fn();
    const draftsOnly = {
      build_generation: 15,
      missing_references: [],
      drafts_linked: [
        { source_path: 'about/team.md', reference: '/notes/wip/', draft_source: 'notes/wip.md', empty: false, line: 7 },
        { source_path: 'about/team.md', reference: '/notes/other/', draft_source: 'notes/other.md', empty: false, line: null },
      ],
    };
    expect(openPublishPreflightIfBroken(draftsOnly, onOpenAtLine)).toBe(true);

    const dialog = container();
    expect(dialog.querySelector('.moss-modal-title')?.textContent).toBe('Unable to publish: 2 links go to drafts.');
    expect(dialog.textContent).toContain("Drafts aren't published. Remove the link or the draft marker, then publish again.");
    const rows = dialog.querySelectorAll('.moss-publish-preflight-row');
    expect(rows).toHaveLength(2);
    expect(rows[0].querySelector('code')?.textContent).toBe('/notes/wip/');
    expect(rows[0].textContent).toContain('Line 7');
    expect(rows[1].textContent).not.toContain('Line ');
    expect(rows[1].querySelector('[data-action="open-at-line"]')?.textContent).toBe('Open');

    (rows[0].querySelector('[data-action="open-at-line"]') as HTMLButtonElement).click();
    expect(onOpenAtLine).toHaveBeenCalledWith({ path: 'about/team.md', buildGeneration: 15 });
  });

  it('a report with missing files and draft links shows both titles', () => {
    openPublishPreflightIfBroken({
      ...projection,
      drafts_linked: [{ source_path: 'a.md', reference: '/wip/', draft_source: 'wip.md', empty: false, line: 3 }],
    }, vi.fn());
    const text = container().textContent ?? '';
    expect(text).toContain("Unable to publish: 3 references aren't in your folder.");
    expect(text).toContain('Unable to publish: 1 link goes to a draft.');
    expect(container().querySelectorAll('.moss-publish-preflight-row')).toHaveLength(4);
  });

  it('a link to an empty page is never called a link to a draft', () => {
    openPublishPreflightIfBroken({
      build_generation: 1,
      missing_references: [],
      drafts_linked: [
        { source_path: 'a.md', reference: '/new/', draft_source: 'new.md', empty: true, line: 3 },
        { source_path: 'a.md', reference: '/wip/', draft_source: 'wip.md', empty: false, line: 4 },
      ],
    }, vi.fn());
    const dialog = container();
    expect(dialog.querySelector('.moss-modal-title')?.textContent).toBe('Unable to publish: 1 link goes to a draft.');
    expect(dialog.textContent).toContain('Unable to publish: 1 link goes to an empty page.');
    expect(dialog.textContent).toContain("Empty pages aren't published. Remove the link or write the page, then publish again.");
    const rows = [...dialog.querySelectorAll('.moss-publish-preflight-row')].map((row) => row.querySelector('code')?.textContent);
    expect(rows).toEqual(['/wip/', '/new/']);
  });

  it('a clean projection does not open', () => {
    expect(openPublishPreflightIfBroken({ build_generation: 1, missing_references: [], drafts_linked: [] }, vi.fn())).toBe(false);
  });

  it('only offers Close, while Escape also restores the publish invoker', () => {
    const invoker = document.createElement('button');
    document.body.appendChild(invoker);
    invoker.focus();
    const modal = new PublishPreflightModal({ projection, onOpenAtLine: vi.fn() });
    modal.open();

    const dialog = container();
    expect(dialog.querySelectorAll('.moss-modal-actions button')).toHaveLength(1);
    expect(dialog.querySelector('[data-action="close"]')?.textContent).toBe('Close');
    expect(dialog.textContent).not.toContain('Publish anyway');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(modal.isOpen()).toBe(false);
    expect(document.activeElement).toBe(invoker);
  });

  it('does not steal Enter from a focused row action', () => {
    let modal: PublishPreflightModal;
    const onOpenAtLine = vi.fn(() => expect(modal.isOpen()).toBe(false));
    modal = new PublishPreflightModal({ projection, onOpenAtLine });
    modal.open();

    const rowAction = container().querySelector<HTMLButtonElement>('[data-action="open-at-line"]')!;
    rowAction.focus();
    key(rowAction, 'Enter');
    rowAction.click(); // jsdom does not perform a button's native Enter click.
    expect(onOpenAtLine).toHaveBeenCalledWith({
      path: 'posts/dweb.md',
      buildGeneration: 14,
      sourceRevision: 'a'.repeat(64),
      sourceSpan: { start_byte: 41, end_byte: 56, line: 8 },
    });
    expect(modal.isOpen()).toBe(false);
  });
});
