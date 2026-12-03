/**
 * site-id-setup — subdomain rules and the subdomain field.
 *
 * Two things live here and nothing else:
 *
 *  - the slug rules (`slugify`, `domainToSiteId`, `RESERVED_SITE_IDS`, the
 *    length bounds, `validateSlugSync`) — pure functions, imported by the
 *    first-publish modal and its tests;
 *  - `createSubdomainField` — the InlineEdit construction, slug-rewrite,
 *    IME handling and availability check for the "my-blog.mosspub.com" row.
 *
 * The first-publish surface is one form that grows through its phases
 * (`publish-form.ts`) rather than a step that gets re-rendered.
 *
 * The modal's Publish button is the single commit point; the InlineEdit Save
 * button is suppressed via CSS in the `.first-publish-form` context.
 *
 * The availability check is INJECTED (structural Result type, same pattern as
 * `ui/email-verify.ts`) so this module — and `publish-form.ts` above it — stay
 * off the bindings/tauri importer allowlist; that baseline is shrink-only, and
 * the workflow controller (`first-publish-modal.ts`) is the one seam that owns
 * the real `commands` object.
 */

import { InlineEdit } from "@symbiosis-lab/moss-ui/ui/components/inline-edit";
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

export type ResultLike<T> =
  | { status: 'ok'; data: T }
  | { status: 'error'; error: string };

export interface SiteIdCommands {
  checkSiteIdAvailable(siteId: string): Promise<ResultLike<boolean>>;
}

// ---------------------------------------------------------------------------
// Subdomain validity rules — cross-tier invariants.
//
// These three constants (MIN_LENGTH, MAX_LENGTH, RESERVED) must stay in sync
// with their server-side counterparts or the server will reject a slug the UI
// cheerfully said was fine:
//   - `crates/moss-build/src/deploy.rs::validate_site_id` (3..=63, no leading/trailing `-`)
//   - the seta server's equivalent (checked server-side on site claim)
// TODO: consolidate into a single source (e.g. generated from moss-core via
// WASM, or a shared `@symbiosis-lab/moss-ui/ui/lib/subdomain-rules.ts` consumed by both).
// Currently the drift is guarded only by this comment. One divergence is
// already live: `slugify` below leaves a one- or two-character slug, where the
// Rust `derive_site_id_from_root` pads it to `site-<name>` so it passes
// validation. Same field, two answers.
// ---------------------------------------------------------------------------

/** Minimum subdomain length. */
export const SUBDOMAIN_MIN_LENGTH = 3;

/** Maximum DNS label length (RFC 1035). */
export const SUBDOMAIN_MAX_LENGTH = 63;

/** Reserved site IDs. */
export const RESERVED_SITE_IDS = new Set([
  "api", "staging", "www", "moss", "mail", "ftp", "admin", "static",
]);

/**
 * Strings come from the central app-shell registry (@symbiosis-lab/moss-ui/ui/i18n) —
 * a local en/zh table here would collapse Simplified and Traditional
 * Chinese. Same shape as the old table so call sites are unchanged.
 */
function getStrings() {
  return {
    subdomainLabelWithDomain: (domain: string, host: string) =>
      t('publish.subdomain_label_domain', { domain, host }),
    subdomainUnavailable: t('publish.unavailable'),
    subdomainTooShort: t('publish.too_short').replace('{n}', String(SUBDOMAIN_MIN_LENGTH)),
    subdomainReserved: t('publish.reserved'),
    subdomainStripped: t('publish.only_chars'),
    checkFailed: t('publish.check_failed'),
    siteIdAriaLabel: t('schema.site_id_aria_label'),
    siteIdPlaceholder: t('schema.site_id_placeholder'),
  };
}

/**
 * Slugify a string for use as a subdomain.
 * Lowercase, replace non-alnum with hyphens, collapse hyphens, trim edges,
 * cap at SUBDOMAIN_MAX_LENGTH and re-trim (an end-trim of hyphens handles the
 * case where the cap landed on a hyphen boundary).
 */
export function slugify(input: string): string {
  return input
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .replace(/-{2,}/g, "-")
    .slice(0, SUBDOMAIN_MAX_LENGTH)
    .replace(/-+$/, "");
}

/** `slugify` while typing: one trailing hyphen stays, so "william-" can become "william-blake". */
function slugifyTyping(input: string): string {
  const slugged = slugify(input);
  return slugged && /[^a-z0-9]$/.test(input.toLowerCase()) && slugged.length < SUBDOMAIN_MAX_LENGTH ? `${slugged}-` : slugged;
}

/**
 * Derive a site-ID suggestion from a custom domain.
 *
 * Rule: drop the final dot-segment (TLD) and slugify the remainder,
 * joining labels with hyphens.
 *
 *   "mira-vale.example"       → "mira-vale"
 *   "blog.example.com"  → "blog-example"
 *   "foo.co.uk"         → "foo-co"   (only the very last label is stripped)
 *
 * This is intentionally simple: we strip exactly one label from the end,
 * regardless of public-suffix rules. The result is used only as a suggestion
 * — the user can always edit it.
 */
export function domainToSiteId(domain: string): string {
  const parts = domain.split(".");
  if (parts.length <= 1) return slugify(domain);
  // Drop the last segment (TLD), join the rest with hyphens, then slugify.
  const withoutTld = parts.slice(0, -1).join("-");
  return slugify(withoutTld);
}

/**
 * Sync validation for a slug value.
 * Returns an error string when invalid, or null when the value passes all
 * static rules. Used by InlineEdit's validateSync and by the Publish button's
 * at-click guard.
 */
export function validateSlugSync(value: string): string | null {
  const s = getStrings();
  const slugged = slugify(value);
  if (!slugged || slugged.length < SUBDOMAIN_MIN_LENGTH) {
    return s.subdomainTooShort;
  }
  if (RESERVED_SITE_IDS.has(slugged)) {
    return `"${slugged}" ${s.subdomainReserved}`;
  }
  // If the raw value had invalid chars that would be stripped, surface a hint.
  if (/[^a-zA-Z0-9-]/.test(value)) {
    return s.subdomainStripped;
  }
  return null;
}

export interface SubdomainFieldOptions {
  /** Injected backend seam — see the module header. */
  commands: SiteIdCommands;
  initialValue: string;
  suffix: string;
  /** The host the suffix is under, as the label names it. */
  host: string;
  /** When present, renders the domain-aware label above the field. */
  domain?: string;
  /** Enter in the input commits through the surface's primary CTA. */
  onEnter?: () => void;
  /** Fired on the first keystroke, so the surface can go dirty. */
  onDirty?: () => void;
}

export interface SubdomainField {
  el: HTMLElement;
  inlineEdit: InlineEdit;
  value(): string;
  setValue(v: string): void;
  setHost(host: string, suffix: string): void;
  setDomain(domain: string | null): void;
  /**
   * Freeze the field while something is running against it (the `publishing`
   * phase). `aria-disabled` + `readonly`, NOT the `disabled` property: an
   * element that becomes non-focusable while focused is unfocused, which would
   * drop activeElement to <body>, outside a modal that is deliberately
   * undismissable for the whole round trip.
   */
  setInert(on: boolean): void;
  focus(): void;
  /**
   * Validate + check availability at click time. Errors are surfaced through
   * InlineEdit's own status slot (its single feedback channel), so a `false`
   * result means "already explained on screen".
   */
  checkAvailable(): Promise<{ ok: true; slug: string } | { ok: false }>;
  destroy(): void;
}

/**
 * Build the "my-blog . mosspub.com" row: an InlineEdit in explicit-save mode
 * with slug rewriting, IME-safe normalisation, and an availability check.
 */
export function createSubdomainField(options: SubdomainFieldOptions): SubdomainField {
  const s = getStrings();

  const el = document.createElement("div");
  el.className = "moss-field fp-subdomain-field";

  let label: HTMLElement | null = null;
  let host = options.host;
  let shownDomain: string | null = null;
  const applyDomain = (domain: string | null | undefined): void => {
    shownDomain = domain ?? null;
    if (domain) {
      if (!label) {
        label = document.createElement("label");
        label.className = "moss-label";
        el.insertBefore(label, el.firstChild);
      }
      label.textContent = s.subdomainLabelWithDomain(domain, host);
    } else if (label) {
      label.remove();
      label = null;
    }
  };
  applyDomain(options.domain);

  const inlineEdit = new InlineEdit({
    validationMode: 'explicit-save',
    slug: true,
    suffix: options.suffix,
    initialValue: options.initialValue,
    ariaLabel: s.siteIdAriaLabel,
    placeholder: s.siteIdPlaceholder,
    validateSync: (raw: string) => validateSlugSync(raw),
    validateAsync: async (v: string): Promise<'available' | 'taken' | string> => {
      const slugged = slugify(v);
      try {
        const r = await options.commands.checkSiteIdAvailable(slugged);
        if (r.status === 'ok') {
          // Return the localized unavailable string (not the 'taken' sentinel)
          // so InlineEdit displays the i18n message via its "other string → error"
          // branch rather than the hardcoded English "That ID is already taken."
          return r.data ? 'available' : s.subdomainUnavailable;
        }
        return r.error ?? s.checkFailed;
      } catch {
        return s.checkFailed;
      }
    },
    onCommit: () => {
      options.onDirty?.();
    },
  });

  // Normalise the input value as the user types (slug-rewrite in place).
  // InlineEdit does not do slug rewriting internally — we add an 'input' listener.
  const onInput = (e: Event): void => {
    if ((e as InputEvent).isComposing) return;
    options.onDirty?.();
    const raw = inlineEdit.input.value;
    const slugged = slugifyTyping(raw);
    if (raw !== slugged) {
      const caret = inlineEdit.input.selectionStart ?? raw.length;
      const validBeforeCaret = slugifyTyping(raw.slice(0, caret)).length;
      inlineEdit.input.value = slugged;
      const newCaret = Math.min(validBeforeCaret, slugged.length);
      inlineEdit.input.setSelectionRange(newCaret, newCaret);
    }
  };
  const onCompositionEnd = (): void => {
    options.onDirty?.();
    inlineEdit.input.value = slugify(inlineEdit.input.value);
  };
  const onKeydown = (e: KeyboardEvent): void => {
    if (e.isComposing) return;
    // Enter goes through the surface's single commit point, not InlineEdit's
    // own (CSS-hidden) Save button.
    if (e.key === 'Enter' && options.onEnter) options.onEnter();
  };

  inlineEdit.input.addEventListener('input', onInput);
  inlineEdit.input.addEventListener('compositionend', onCompositionEnd);
  inlineEdit.input.addEventListener('keydown', onKeydown);

  el.appendChild(inlineEdit.el);

  /** Push a validation error through InlineEdit's own status pipeline. */
  const surfaceThroughInlineEdit = (): void => {
    inlineEdit.input.focus();
    inlineEdit.input.dispatchEvent(new FocusEvent('blur'));
  };

  return {
    el,
    inlineEdit,
    value: () => slugify(inlineEdit.input.value),
    setValue: (v: string) => inlineEdit.setValue(v),
    setHost(next: string, suffix: string) {
      host = next;
      const suffixEl = inlineEdit.el.querySelector('.moss-inline-edit__suffix');
      if (suffixEl) suffixEl.textContent = suffix;
      applyDomain(shownDomain);
    },
    setDomain: applyDomain,
    setInert(on: boolean) {
      inlineEdit.input.readOnly = on;
      if (on) {
        el.setAttribute('aria-disabled', 'true');
        inlineEdit.input.setAttribute('aria-disabled', 'true');
      } else {
        el.removeAttribute('aria-disabled');
        inlineEdit.input.removeAttribute('aria-disabled');
      }
    },
    focus() {
      inlineEdit.input.focus();
      inlineEdit.input.select();
    },
    async checkAvailable() {
      const raw = inlineEdit.input.value;
      if (validateSlugSync(raw) !== null) {
        surfaceThroughInlineEdit();
        return { ok: false as const };
      }
      const slugged = slugify(raw);
      let available = false;
      try {
        const r = await options.commands.checkSiteIdAvailable(slugged);
        if (r.status === 'ok') {
          available = r.data;
        } else {
          surfaceThroughInlineEdit();
          return { ok: false as const };
        }
      } catch {
        // Network error — let the server be the one to reject.
        available = false;
      }
      if (!available) {
        surfaceThroughInlineEdit();
        return { ok: false as const };
      }
      return { ok: true as const, slug: slugged };
    },
    destroy() {
      inlineEdit.input.removeEventListener('input', onInput);
      inlineEdit.input.removeEventListener('compositionend', onCompositionEnd);
      inlineEdit.input.removeEventListener('keydown', onKeydown);
      inlineEdit.destroy();
    },
  };
}
