/** Mounts the shipped composition ring and tooltip text on a publish pill. */

import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { CompositionRing, type CompositionCounts } from '../../../../app/workflows/deploy/composition-ring';
import { formatChangeSetTooltip } from '../../../../app/workflows/deploy/change-set-summary';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';

const SEND_ICON =
  '<svg class="moss-publish-icon-send" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z"></path><path d="m21.854 2.147-10.94 10.939"></path></svg>';

function show(counts: CompositionCounts, locale: 'en' | 'zh-hans' = 'zh-hans'): void {
  setLocale(locale);
  document.body.innerHTML = '';
  document.documentElement.dataset.theme = 'light';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'moss-publish-button moss-glass-pill';
  button.style.position = 'absolute';
  button.style.left = '60px';
  button.style.top = '40px';
  button.innerHTML = SEND_ICON;
  button.dataset.tooltip = formatChangeSetTooltip(counts, true, 'moss hosting');
  button.dataset.tooltipPosition = 'right';
  document.body.appendChild(button);
  new CompositionRing(button).set(counts);
  initTooltips();
}

(window as unknown as { pillRingHarness: { show: typeof show } }).pillRingHarness = { show };
