/**
 * The countdown after a sign-in works. The host keeps the signed-in page in
 * view (`SignInClosing`); this asks it to draw the drop over that page with
 * "Signed in · closing in 3, 2, 1" in the person's language, and at the dot to slide the panel shut. The host owns the drop and
 * its clock, and closes only the page it counted down over.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

export interface DropLook { words: string | null; said: string | null }

/** The host's half: draw the drop and resolve at the dot (true while the page is still open), then close. */
export interface SignInHost {
  drop(look: DropLook): Promise<boolean>;
  close(): Promise<void>;
}

export async function countDownSignIn(host: SignInHost): Promise<void> {
  const reached = await host.drop({
    words: t('login.closing.in', { n: '{n}' }),
    said: t('login.closing.said', { n: 3 }),
  });
  if (reached) await host.close();
}
