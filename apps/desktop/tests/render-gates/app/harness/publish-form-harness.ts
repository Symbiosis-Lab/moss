/**
 * Browser harness for the first-publish morphing surface.
 *
 * Mounts the REAL `renderPublishForm` inside the REAL modal container classes,
 * with the network seams stubbed, so a render gate can drive actual phase
 * transitions in a real engine. jsdom cannot do any of this: it has no layout,
 * no transitions, and — the reason the focus fix exists — it does not implement
 * the HTML rule that a focused element which becomes non-focusable is unfocused.
 *
 * Bundled by `first-publish-visual.spec.ts` with esbuild at test time; it is
 * never part of the app build.
 */

import {
  renderPublishForm,
  type PublishFormHandle,
  type Phase,
} from '../../../../app/workflows/deploy/publish-form';

interface HarnessApi {
  form: PublishFormHandle;
  modal: HTMLElement;
  /** Drive a phase directly (screenshot fixtures). String-typed so the spec can
   *  pass a phase name it read from a table without importing `Phase`. */
  setPhase(p: string): Promise<void>;
  /** The bounced dead end: `email` + error notice + ⊘ seal. */
  showBounced(): Promise<void>;
  /** The expired-link dead end: still `awaiting`, reason in the caption. */
  showExpired(): Promise<void>;
  /** Resolve the pending onPublish so `publishing` can finish. */
  finishPublish(): void;
  calls: {
    sendLink: number;
    publish: number;
    resend: number;
    background: number;
  };
}

declare global {
  interface Window {
    harness: HarnessApi;
  }
}

const modal = document.createElement('div');
// Exactly what FirstPublishModal's constructor + BaseModal produce.
modal.className = 'moss-modal moss-modal--publish moss-modal--publish-form visible';
const inner = document.createElement('div');
inner.className = 'first-publish-modal';
modal.appendChild(inner);
document.body.appendChild(modal);

const calls = { sendLink: 0, publish: 0, resend: 0, background: 0 };
let releasePublish: (() => void) | null = null;

const form = renderPublishForm({
  commands: {
    checkSiteIdAvailable: async () => ({ status: 'ok', data: true }),
  },
  subdomainSuffix: '.mosspub.com',
  host: 'mosspub.com',
  folderName: 'My Blog',
  initialEmail: 'mira@example.com',
  initialSubdomain: 'my-blog',
  morphTarget: modal,
  onSendLink: async () => {
    calls.sendLink += 1;
    await form.setPhase('awaiting');
    form.armResend();
  },
  onResend: async () => {
    calls.resend += 1;
    return { ok: true };
  },
  onPublish: async () => {
    calls.publish += 1;
    await form.setPhase('publishing');
    // Stay in flight, like setupMossHost + pushSite: the point of the
    // `publishing` phase is that it lasts.
    await new Promise<void>((resolve) => {
      releasePublish = resolve;
    });
  },
  onEditEmail: () => {
    void form.setPhase('email').then(() => form.focusEmail(true));
  },
  onBackground: () => {
    calls.background += 1;
  },
});

inner.appendChild(form.el);
form.settle();

window.harness = {
  form,
  modal,
  setPhase: (p) => {
    return form.setPhase(p as Phase);
  },
  async showBounced() {
    await form.setPhase('email');
    form.setSeal('bounced');
    form.setCaption('Check the spelling, then send a new link.');
    form.setNotice({ tone: 'error', text: "That address didn't accept the link." });
  },
  /** Mirrors FirstPublishModal.handleExpired() exactly. */
  async showExpired() {
    await form.setPhase('awaiting');
    form.setNotice(null);
    form.setCaption('That link expired. Send a new one.', 'error');
    form.setWaiting(null);
    form.setSeal('none');
    form.showDisclosure();
    form.expandDisclosure();
    form.enableResend();
  },
  finishPublish() {
    releasePublish?.();
    releasePublish = null;
  },
  calls,
};
