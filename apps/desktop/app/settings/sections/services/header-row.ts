import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createPillSelect } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';

let seq = 0;

/** The Features tab's `[site].header` row. A refused save puts the stored choice back. */
export function createHeaderRow(stored: string, save: (value: string) => Promise<boolean>): HTMLElement {
  let current = stored;
  const row = document.createElement('div');
  row.className = 'moss-services-row';
  row.dataset.service = 'header';
  const controls = document.createElement('div');
  controls.className = 'moss-field moss-field--inline';
  const label = document.createElement('span');
  label.className = 'moss-label';
  label.id = `moss-header-label-${++seq}`;
  label.textContent = t('services.header.label');
  const select = createPillSelect({
    options: (['brand', 'nav', 'none'] as const).map((value) => ({ value, label: t(`services.header.${value}`) })),
    value: current,
    ariaLabelledBy: label.id,
    onChange: async (value) => {
      if (await save(value)) current = value;
      else select.value = current;
    },
  });
  controls.append(label, select);
  row.appendChild(controls);
  return row;
}
