/** The Newsletter service row's ties to the app: seta through the folder's commands, the installed plugins, the dialogs. */

import { getLocale, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { mossConfirm } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';
import { showAck } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import type { NewsletterCommands } from '../../../platform/newsletter';
import { confirmRemove, fillVersionRow, removePlugin } from '../plugin';
import { mountNewsletterService, type NewsletterServiceDeps, type ServicePlugin } from './newsletter-service';

export interface NewsletterServiceHooks {
  onAttention(lit: boolean): void;
  moreServices(): void;
}

export function newsletterServiceDeps(commands: NewsletterCommands, projectPath: string, hooks: NewsletterServiceHooks): NewsletterServiceDeps {
  return {
    locale: getLocale(),
    status: () => commands.newsletterStatus(projectPath),
    plugins: async (): Promise<ServicePlugin[]> => {
      const r = await commands.getInstalledPluginConfigs();
      if (r.status !== 'ok') return [];
      return r.data.flatMap(({ plugin_id: id, plugin_name: name, account, provider, translations }) => {
        const part = provider.find((p) => p.part === 'newsletter');
        return account?.kind === 'key' && part?.newsletter && part.needs
          ? [{ id, name, key: account, needs: part.needs, newsletter: part.newsletter, translations }] : [];
      });
    },
    setService: (name) => commands.newsletterSetService(projectPath, name),
    connect: (key, list) => commands.newsletterConnect(projectPath, key, list),
    pickSender: (sender) => commands.newsletterPickSender(projectPath, sender),
    disconnect: () => commands.newsletterDisconnect(projectPath),
    moreServices: hooks.moreServices,
    confirmDisconnect: (message) => mossConfirm(message, { confirmLabel: t('newsletter_service.disconnect'), destructive: true }),
    version: (el, pluginId) => void fillVersionRow(el, pluginId),
    confirmRemove,
    remove: removePlugin,
    toast: (what) => showAck(what),
    onAttention: hooks.onAttention,
  };
}

export function mountServiceRow(row: HTMLElement, commands: NewsletterCommands, projectPath: string,
  hooks: NewsletterServiceHooks = { onAttention: () => {}, moreServices: () => {} }): void {
  mountNewsletterService(row, newsletterServiceDeps(commands, projectPath, hooks));
}
