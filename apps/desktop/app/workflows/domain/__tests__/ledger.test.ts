/**
 * The ledger renderer — the Domain row's glass back.
 *
 * Each test below traces to a design decision. The markup is
 * not the subject; the rules are — the rail's continuity, the field rules on
 * `at`/`detail`, and the read-only guarantee.
 */

import { describe, it, expect } from 'vitest';
import { renderLedger } from '../ledger';
import type { Step } from '../types';

/** Parse the rendered string into a real DOM so assertions read as behaviour. */
function mount(html: string): HTMLElement {
  const host = document.createElement('div');
  host.innerHTML = html;
  return host;
}

const STAMP = '<button class="moss-domain-stamp" type="button">checked 8 seconds ago</button>';

/** The acceleration leg mid-flight. */
const LEG: Step[] = [
  { label: 'Cloudflare hostname created', state: 'done', at: '2:44 pm' },
  { label: 'Waiting for the three records below', state: 'active', detail: 'none found yet' },
  { label: 'Verifying you own example.com', state: 'waiting' },
  { label: 'Certificate at the edge', state: 'waiting' },
];

describe('renderLedger — the rail', () => {
  it('draws every step with the same markup, so the rail can span full step height', () => {
    // The rail is a per-step ::before over the step's whole box, not a fixed
    // segment hung off the glyph — otherwise the tall active step (the one
    // carrying a detail line) opens a gap underneath exactly where it matters.
    const steps = mount(renderLedger({ steps: LEG }, { tone: 'pending' })).querySelectorAll(
      '.moss-domain-step',
    );
    expect(steps).toHaveLength(4);
    for (const step of steps) {
      expect(step.querySelector('.moss-domain-step-glyph')).not.toBeNull();
      expect(step.querySelector('.moss-domain-step-label')).not.toBeNull();
    }
  });

  it('marks the rail end with an explicit last class, not :last-child', () => {
    // The stamp foots the same container, so :last-child is the button and the
    // rail would run past the final dot into empty space.
    const el = mount(renderLedger({ steps: LEG }, { tone: 'pending', stampHtml: STAMP }));
    const last = el.querySelectorAll('.moss-domain-step--last');
    expect(last).toHaveLength(1);
    expect(last[0].textContent).toContain('Certificate at the edge');

    const container = el.querySelector('.moss-domain-ledger')!;
    expect(container.lastElementChild!.matches('.moss-domain-step')).toBe(false);
    expect(container.lastElementChild!.matches('.moss-domain-stamp')).toBe(true);
  });

  it('marks a single step as both first and last so the rail is not drawn at all', () => {
    const el = mount(renderLedger({ steps: [{ label: 'Only', state: 'active' }] }, { tone: 'ok' }));
    const step = el.querySelector('.moss-domain-step')!;
    expect(step.classList.contains('moss-domain-step--last')).toBe(true);
    expect(step.previousElementSibling).toBeNull();
  });
});

describe('renderLedger — step states', () => {
  it('emits exactly one state class per step (done / active / waiting)', () => {
    const el = mount(renderLedger({ steps: LEG }, { tone: 'pending' }));
    const classes = [...el.querySelectorAll('.moss-domain-step')].map((s) =>
      [...s.classList].filter((c) => c.startsWith('moss-domain-step--') && c !== 'moss-domain-step--last'),
    );
    expect(classes).toEqual([
      ['moss-domain-step--done'],
      ['moss-domain-step--active'],
      ['moss-domain-step--waiting'],
      ['moss-domain-step--waiting'],
    ]);
  });

  it('gives a waiting step a plain glyph — the 3px dot is CSS, never an outline element', () => {
    // An outline reads as a control, and a column of empty rings was most of
    // the visual noise. Nothing extra is emitted for a waiting step.
    const el = mount(renderLedger({ steps: LEG }, { tone: 'pending' }));
    const waiting = el.querySelectorAll('.moss-domain-step--waiting')[0];
    expect(waiting.querySelector('.moss-domain-step-glyph')!.innerHTML).toBe('');
    expect(waiting.children).toHaveLength(2); // glyph + label, nothing else
  });

  it('carries the tone on the container, so a warn ledger can drop the accent ring', () => {
    // An accent ring on the active step reads as "progressing", which is a lie
    // in the warn state — there the step is stuck.
    const el = mount(renderLedger({ steps: LEG }, { tone: 'warn' }));
    expect(el.querySelector('.moss-domain-ledger')!.classList.contains('moss-domain-ledger--warn')).toBe(
      true,
    );
  });
});

describe('renderLedger — only a finished step has a time, only the active one has a detail', () => {
  it('renders at on a done step and detail on the active step', () => {
    const el = mount(renderLedger({ steps: LEG }, { tone: 'pending' }));
    expect(el.querySelector('.moss-domain-step--done .moss-domain-step-at')!.textContent).toBe(
      '2:44 pm',
    );
    expect(el.querySelector('.moss-domain-step--active .moss-domain-step-detail')!.textContent).toBe(
      'none found yet',
    );
  });

  it('drops a detail handed in on a done step rather than rendering it', () => {
    // The observation is what the probe sees NOW; beside a finished line it reads as still-checking.
    const el = mount(
      renderLedger(
        { steps: [{ label: 'DNS records written', state: 'done', at: '11:03 am', detail: '4 records' }] },
        { tone: 'pending' },
      ),
    );
    expect(el.querySelector('.moss-domain-step-detail')).toBeNull();
    expect(el.textContent).not.toContain('4 records');
    expect(el.querySelector('.moss-domain-step-at')!.textContent).toBe('11:03 am');
  });

  it('drops a detail handed in on a waiting step', () => {
    const el = mount(
      renderLedger(
        { steps: [{ label: 'HTTPS certificate', state: 'waiting', detail: 'not started' }] },
        { tone: 'pending' },
      ),
    );
    expect(el.querySelector('.moss-domain-step-detail')).toBeNull();
  });

  it('drops a timestamp handed in on a step that has not finished', () => {
    const el = mount(
      renderLedger(
        { steps: [{ label: 'Requesting certificate', state: 'active', at: '3:04 pm' }] },
        { tone: 'pending' },
      ),
    );
    expect(el.querySelector('.moss-domain-step-at')).toBeNull();
  });
});

describe('renderLedger — read-only, and the stamp is the one exception', () => {
  it('emits nothing focusable or clickable of its own', () => {
    // You watch the movement, you do not operate it.
    const el = mount(renderLedger({ steps: LEG }, { tone: 'pending' }));
    expect(el.querySelectorAll('button, a, input, [tabindex], [role]')).toHaveLength(0);
  });

  it('foots the handed-in stamp inside the same container', () => {
    // The stamp says how fresh THESE observations are, so it belongs to the
    // ledger rather than to the pill row.
    const el = mount(renderLedger({ steps: LEG }, { tone: 'pending', stampHtml: STAMP }));
    const stamp = el.querySelector('.moss-domain-stamp')!;
    expect(stamp.closest('.moss-domain-ledger')).not.toBeNull();
    expect(el.querySelectorAll('button')).toHaveLength(1);
  });

  it('renders with no stamp at all when none is supplied', () => {
    const el = mount(renderLedger({ steps: LEG }, { tone: 'ok' }));
    expect(el.querySelectorAll('button')).toHaveLength(0);
  });

  it('draws nothing when there are no steps — a settled state rests', () => {
    // And that includes the stamp: it would claim a freshness for observations
    // that do not exist.
    expect(renderLedger({ steps: [] }, { tone: 'ok', stampHtml: STAMP })).toBe('');
  });
});

describe('renderLedger — escaping', () => {
  it('escapes every interpolated field', () => {
    const el = mount(
      renderLedger(
        {
          steps: [
            {
              label: '<img src=x onerror=alert(1)>',
              state: 'active',
              detail: 'resolves to "203.0.113.9" & <not> here',
            },
            { label: 'done', state: 'done', at: '<b>2:44</b>' },
          ],
        },
        { tone: 'pending' },
      ),
    );
    expect(el.querySelector('img')).toBeNull();
    expect(el.querySelector('b')).toBeNull();
    expect(el.querySelector('.moss-domain-step-label')!.textContent).toBe(
      '<img src=x onerror=alert(1)>',
    );
    expect(el.querySelector('.moss-domain-step-detail')!.textContent).toBe(
      'resolves to "203.0.113.9" & <not> here',
    );
    expect(el.querySelector('.moss-domain-step-at')!.textContent).toBe('<b>2:44</b>');
  });
});
