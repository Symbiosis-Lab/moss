import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { UnlinkedFoldersModal } from '../publish-preflight-modal';
import type { UnlinkedFoldersModalOptions } from '../publish-preflight-modal';

const letters = { folder: 'Letters', home: 'Letters/index.md', step_in: null };
const notes = { folder: 'Notes', home: 'Notes/index.md', step_in: null };

const row = () => document.querySelector<HTMLElement>('.moss-publish-preflight-row')!;
const answers = () => [...row().querySelectorAll('button')];
const failure = () => row().querySelector('[role="alert"]')?.textContent ?? null;

describe('UnlinkedFoldersModal', () => {
  let modal: UnlinkedFoldersModal;
  const open = (onAnswer: UnlinkedFoldersModalOptions['onAnswer']) => {
    modal = new UnlinkedFoldersModal({ folders: [letters, notes], onAnswer, onPublish: vi.fn() });
    modal.open();
  };

  beforeEach(() => setLocale('en'));
  afterEach(() => modal.close());

  it.each([
    ['not written', async () => null],
    ['refused with an error', async () => { throw new Error('refused'); }],
    ['still unanswered after the build', async () => [letters, notes]],
  ])('says so and offers both answers again when the answer was %s', async (_, onAnswer) => {
    open(onAnswer);
    answers()[0]!.click();
    await vi.waitFor(() => expect(answers().map((b) => b.disabled)).toEqual([false, false]));
    expect(answers()[0]!.hasAttribute('aria-busy')).toBe(false);
    expect(failure()).toBe("That didn't go through. Try again.");
  });

  it('drops the failure once another try is under way, and it stays gone when that one is saved', async () => {
    const onAnswer = vi.fn().mockResolvedValueOnce(null).mockResolvedValueOnce([notes]);
    open(onAnswer);
    answers()[0]!.click();
    await vi.waitFor(() => expect(failure()).not.toBeNull());
    answers()[0]!.click();
    expect(failure()).toBeNull();
    await vi.waitFor(() => expect(answers()).toEqual([]));
    expect(row().textContent).toContain('Links shown');
    expect(failure()).toBeNull();
  });
});
