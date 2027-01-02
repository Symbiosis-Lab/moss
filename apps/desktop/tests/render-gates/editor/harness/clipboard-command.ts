import type { Page } from '@playwright/test';

/**
 * Copy or Cut as the page answers it, without the system clipboard: WebKit on a
 * Mac writes the person's own, so a spec never presses the real keys or runs the
 * real command there. The answer is what would be copied: the page's own text when
 * it took the event over (none, if it only refused), otherwise the selection it left.
 */
export const clipboardCommand = (page: Page, type: 'copy' | 'cut', target = 'body') => page.evaluate(([kind, sel]) => {
  const clipboardData = new DataTransfer();
  const event = new ClipboardEvent(kind, { clipboardData, bubbles: true, cancelable: true });
  document.querySelector(sel)!.dispatchEvent(event);
  return event.defaultPrevented ? clipboardData.getData('text/plain') : window.getSelection()!.toString();
}, [type, target]);
