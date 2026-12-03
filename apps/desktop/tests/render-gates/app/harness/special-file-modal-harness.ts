/**
 * Mounts the shipped special-file dialog for one kind in one locale.
 */

import { askAboutSpecialFile } from "@symbiosis-lab/moss-ui/ui/editor/session/special-file-modal";
import type { SpecialFileKind } from "@symbiosis-lab/moss-ui/ui/editor/session/special-file";
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';

(window as unknown as { specialFileHarness: unknown }).specialFileHarness = {
  show(kind: SpecialFileKind, locale: AppLocale): void {
    setLocale(locale);
    void askAboutSpecialFile(kind);
  },
};
