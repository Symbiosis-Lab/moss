/**
 * Settings UI utilities — thin factory functions that wrap design system
 * primitives for consistent element creation across settings sections.
 *
 * Uses classes from src/styles/shared/primitives.css:
 *   .moss-field, .moss-field--inline, .moss-label, .moss-input,
 *   .moss-setting-row, .moss-setting-row__body, .moss-setting-row__label,
 *   .moss-setting-row__description, .moss-input--inline
 *
 * And from src/style.css:
 *   .moss-status-indicator, .moss-status-active
 */

/** Horizontal label + value row (read-only info display). */
export function createInfoRow(label: string, value: string | HTMLElement): HTMLElement {
  const row = document.createElement('div');
  row.className = 'moss-field moss-field--inline';

  const labelEl = document.createElement('span');
  labelEl.className = 'moss-label';
  labelEl.textContent = label;
  row.appendChild(labelEl);

  let body: HTMLElement;
  if (typeof value === 'string') {
    body = document.createElement('span');
    body.textContent = value;
  } else {
    body = value;
  }
  // Inside `.moss-info-grid` the row is `display: contents`, so the body is
  // the grid item — and `.moss-field-body` is what lets a long value wrap
  // instead of widening the column (primitives.css).
  body.classList.add('moss-field-body');
  row.appendChild(body);

  return row;
}

/**
 * Vertical label + input wrapper (editable form field).
 *
 * Adds `.moss-input` to the element unless it already has a class of its own.
 */
export function createFormField(label: string, input: HTMLElement): HTMLElement {
  const field = document.createElement('div');
  field.className = 'moss-field';

  const labelEl = document.createElement('label');
  labelEl.className = 'moss-label';
  labelEl.textContent = label;
  field.appendChild(labelEl);

  if (input.classList.length === 0) {
    input.classList.add('moss-input');
  }
  field.appendChild(input);

  return field;
}

/** Small colored dot indicating active/inactive status. */
export function createStatusIndicator(active: boolean): HTMLElement {
  const dot = document.createElement('span');
  dot.className = active
    ? 'moss-status-indicator moss-status-active'
    : 'moss-status-indicator';
  return dot;
}

/** Status badge — small colored pill for domain/deploy status. */
export function createStatusBadge(
  text: string,
  color: 'green' | 'yellow' | 'red'
): HTMLElement {
  const badge = document.createElement('span');
  badge.className = `moss-status-badge moss-status-badge--${color}`;
  badge.textContent = text;
  return badge;
}

/**
 * Uniform setting row — the `.moss-toggle` grammar generalized: label +
 * optional description on the left, an arbitrary control on the right.
 * Styling is shared with `.moss-toggle` via comma selectors in
 * styles/shared/primitives.css. Used by the launcher App Settings so select,
 * button, and switch controls all align on one vertical axis.
 */
export function createSettingRow(
  label: string,
  description: string | undefined,
  control: HTMLElement,
): HTMLElement {
  const row = document.createElement('div');
  row.className = 'moss-setting-row';

  const body = document.createElement('div');
  body.className = 'moss-setting-row__body';

  const labelEl = document.createElement('span');
  labelEl.className = 'moss-setting-row__label';
  labelEl.textContent = label;
  body.appendChild(labelEl);

  if (description) {
    const descEl = document.createElement('span');
    descEl.className = 'moss-setting-row__description';
    descEl.textContent = description;
    body.appendChild(descEl);
  }

  row.appendChild(body);
  row.appendChild(control);
  return row;
}
