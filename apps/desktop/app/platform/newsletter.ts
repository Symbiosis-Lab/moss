/**
 * Platform seam for the Subscribers tab's Newsletter service row: the site's
 * service line and seta's connection record, and the installed plugins that
 * are newsletter services.
 */

import type { commands } from '../bindings';

export type {
  ConnectAnswer, Connection, Credential, ListPick, NewsletterPart, NewsletterRefusal, NewsletterStatus, ReplacedKey,
  Result, Sender, SenderAnswer, SenderSource, ServiceList,
} from '../bindings';

/** The generated commands the row calls; subscribers.ts hands them in. */
export type NewsletterCommands = Pick<typeof commands,
  'newsletterStatus' | 'newsletterSetService' | 'newsletterConnect' | 'newsletterPickSender' | 'newsletterDisconnect'
  | 'getInstalledPluginConfigs'>;
