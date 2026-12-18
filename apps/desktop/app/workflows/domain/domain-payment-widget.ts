/**
 * Domain Payment Widget — five-field checkout (Country, Name, Phone, Street, City*)
 *
 * City is required for every country EXCEPT US. For US, the server derives
 * city/state from the ZIP code (collected by Stripe's Payment Element as
 * the lone AVS anchor). For CA and AU the server only derives state/province,
 * so the user still types city. See `COUNTRIES_WITH_FULL_GEO_LOOKUP` below.
 *
 * Country lives in our widget because Stripe's `change` events don't expose
 * billing country pre-submit. Changing the country re-mounts the Payment
 * Element with the new `defaultValues.country` so Stripe can surface
 * country-specific methods (e.g. SEPA, iDEAL).
 *
 * Prefill order for country: options.countryHint (CF-IPCountry) →
 * navigator.language → 'US'.
 */

import { loadStripe, Stripe, StripeElements, StripePaymentElement } from '@stripe/stripe-js';
import { info, warn, error } from '@symbiosis-lab/moss-ui/ui/log';
import { commands, type RegistrantContact } from '../../bindings';
import { isDarkTheme } from '@symbiosis-lab/moss-ui/ui/shared/theme';
import { ISO_COUNTRIES } from './iso-countries';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

export type PaymentMethod = 'card';

/**
 * Countries where the server derives BOTH city and state from the postal
 * code, so the widget can omit the City input.
 *
 * Only US qualifies: we ship a ZIP→city+state map for ~41,000 US codes.
 * For CA and AU, the server derives state only (province from postal-letter
 * for CA, state from postcode-range for AU); the user still types city.
 */
const COUNTRIES_WITH_FULL_GEO_LOOKUP = new Set(['US']);

export interface PaymentWidgetOptions {
  domain: string;
  price?: number;
  currency: string;
  verifiedEmail: string;
  /**
   * Absolute path to the moss project folder.
   * Used to resolve the hosting environment so the correct Stripe publishable
   * key is fetched (production: build-time key, non-production: fetched from
   * the pointed-at backend).
   */
  folderPath: string;
  /** ISO 3166-1 alpha-2 from CF-IPCountry, used to default the country dropdown. */
  countryHint?: string | null;
  /** Optional in-session prefills (do not persist). */
  prefillName?: string;
  prefillPhone?: string;
  prefillStreet?: string;
  prefillCity?: string;
  onSuccess: (domain: string, saveError: string | null) => void;
  onCancel: () => void;
  onError: (error: string, refunded?: boolean) => void;
  /** True from Buy until the charge fails; on success onSuccess follows instead. */
  onProcessing: (processing: boolean) => void;
}

interface StoredCard {
  id: string;
  last4: string;
  expMonth: number;
  expYear: number;
  brand: string;
}

interface WidgetRegistrantState {
  country: string;  // ISO-2; default from countryHint or navigator.language or 'US'
  name: string;
  phone: string;
  street: string;
  city: string;     // populated only when country ∉ {US, CA, AU}
}

interface PaymentWidgetState {
  storedCard: StoredCard | null;
  isProcessing: boolean;
  isSwappingCard: boolean;
  error: string | null;
  stripeConfigured: boolean;
  registrant: WidgetRegistrantState;
  registrantErrors: Partial<Record<keyof WidgetRegistrantState, string>>;
  clientSecret: string | null;
  paymentIntentId: string | null;
}

/**
 * Set of ISO 3166-1 alpha-2 codes we actually ship in the country dropdown.
 * `defaultCountry()` validates against this so stray 2-letter strings
 * (e.g. 'UK' from an upstream system — not a valid ISO-2 code; the right
 * code is 'GB') don't silently default the form to the first option (AF).
 */
const ISO_COUNTRY_CODES: Set<string> = new Set(ISO_COUNTRIES.map(c => c.code));

function defaultCountry(hint: string | null | undefined): string {
  const fromHint = (hint || '').trim().toUpperCase();
  if (fromHint.length === 2 && ISO_COUNTRY_CODES.has(fromHint)) return fromHint;
  const navLang = typeof navigator !== 'undefined' ? navigator.language : '';
  const fromNav = (navLang.split('-')[1] || '').toUpperCase();
  if (fromNav.length === 2 && ISO_COUNTRY_CODES.has(fromNav)) return fromNav;
  return 'US';
}

export class DomainPaymentWidget {
  private container: HTMLElement;
  private options: PaymentWidgetOptions;
  private state: PaymentWidgetState;

  // Stripe Elements
  private stripe: Stripe | null = null;
  private elements: StripeElements | null = null;
  private paymentElement: StripePaymentElement | null = null;

  constructor(container: HTMLElement, options: PaymentWidgetOptions) {
    this.container = container;
    this.options = options;
    this.state = {
      storedCard: null,
      isProcessing: false,
      isSwappingCard: false,
      error: null,
      stripeConfigured: false,
      registrant: {
        country: defaultCountry(options.countryHint),
        name: options.prefillName ?? '',
        phone: options.prefillPhone ?? '',
        street: options.prefillStreet ?? '',
        city: options.prefillCity ?? '',
      },
      registrantErrors: {},
      clientSecret: null,
      paymentIntentId: null,
    };

    this.initialize();
  }

  private async initialize(): Promise<void> {
    try {
      this.state.stripeConfigured = await commands.isStripeConfigured(this.options.folderPath);
    } catch (e) {
      error(`[PAY] Failed to check Stripe configuration: ${e instanceof Error ? e.message : String(e)}`);
      this.state.stripeConfigured = false;
    }

    if (this.state.stripeConfigured) {
      await this.initializeStripe();
      // Load stored PM first — if the user has a saved card we skip creating
      // a new-card PaymentIntent (charging happens server-side via
      // chargeSavedForDomain; an init-time intent would orphan).
      await this.loadStoredPaymentMethod();
      if (this.stripe && !this.state.storedCard) {
        await this.createPaymentIntent();
      }
    } else {
      await this.loadStoredPaymentMethod();
    }

    this.render();
  }

  /**
   * Create payment intent and get client secret for Payment Element.
   * Also picks up the server's country_hint (CF-IPCountry) when present,
   * unless the caller already supplied one via options.
   */
  private async createPaymentIntent(): Promise<void> {
    try {
      info('[PAY] Creating payment intent for Payment Element...');
      const intentResult = await commands.initiateDomainPurchase({
        domain: this.options.domain,
        years: 1,
        payment_method: 'card',
        contact: null,
        whois_privacy: true,
      }, this.options.folderPath);

      if (intentResult.status === 'error') {
        throw new Error(intentResult.error);
      }

      const paymentIntent = intentResult.data;
      if (!paymentIntent.stripe_client_secret) {
        throw new Error(t('domain.error_init_payment'));
      }

      this.state.clientSecret = paymentIntent.stripe_client_secret;
      this.state.paymentIntentId = paymentIntent.id;

      // Honor server-supplied country_hint (CF-IPCountry) when the caller
      // didn't already prime us with one.
      if (paymentIntent.country_hint && !this.options.countryHint) {
        this.state.registrant.country = defaultCountry(paymentIntent.country_hint);
      }

      if (!this.options.price && paymentIntent.amount) {
        this.options.price = paymentIntent.amount;
        this.render();
        if (this.state.clientSecret) {
          this.mountStripePaymentElement();
        }
      }

      info(`[PAY] Payment intent created: ${paymentIntent.id.slice(0, 16)}`);
    } catch (e) {
      error(`[PAY] Failed to create payment intent: ${e instanceof Error ? e.message : String(e)}`);
      this.state.error = e instanceof Error ? e.message : t('domain.error_init_payment');
    }
  }

  private async initializeStripe(): Promise<void> {
    try {
      const publishableKeyResult = await commands.getStripePublishableKey(this.options.folderPath);
      if (publishableKeyResult.status === 'error') {
        error(`[PAY] Failed to get Stripe publishable key: ${publishableKeyResult.error}`);
        this.state.error = t('domain.error_not_configured');
        return;
      }

      this.stripe = await loadStripe(publishableKeyResult.data);
      if (!this.stripe) {
        error('[PAY] loadStripe returned null — check publishable key and network');
        this.state.error = t('domain.error_form_load');
      }
    } catch (e) {
      error(`[PAY] Failed to initialize Stripe: ${e instanceof Error ? e.message : String(e)}`);
      this.state.error = t('domain.error_form_load');
    }
  }

  private async loadStoredPaymentMethod(): Promise<void> {
    try {
      const result = await commands.getStoredPaymentMethod();
      if (result.status === 'ok' && result.data) {
        const stored = result.data;
        if (stored.last4 && stored.id) {
          this.state.storedCard = {
            id: stored.id,
            last4: stored.last4,
            expMonth: stored.exp_month || 0,
            expYear: stored.exp_year || 0,
            // Store the raw Stripe brand (may be empty); the display fallback
            // label is resolved via t() at render time, not baked in here.
            brand: stored.brand || '',
          };
        }
        this.render();
      }
    } catch (e) {
      error(`[PAY] Failed to load stored payment method: ${e instanceof Error ? e.message : String(e)}`);
    }
  }

  /**
   * Render the five-field registrant form + privacy line + payment form.
   */
  private render(): void {
    const country = this.state.registrant.country;
    const needsCityInput = !COUNTRIES_WITH_FULL_GEO_LOOKUP.has(country);
    const countryOptions = ISO_COUNTRIES.map(({ code, name }) =>
      `<option value="${code}"${code === country ? ' selected' : ''}>${this.escapeHtml(name)}</option>`,
    ).join('');

    this.container.innerHTML = `
      <div class="moss-payment-widget">
        <div class="moss-registrant-section">
          <div class="moss-registrant-field">
            <label class="moss-registrant-label" for="registrant-country">
              ${t('domain.label_country')} <span class="required">*</span>
              <span class="moss-tooltip-icon" data-tooltip-position="top" data-tooltip="${this.escapeHtml(t('domain.tooltip_country'))}">ⓘ</span>
            </label>
            <select id="registrant-country" class="moss-registrant-select">${countryOptions}</select>
          </div>
          <div class="moss-registrant-field">
            <label class="moss-registrant-label" for="registrant-name">
              ${t('domain.label_name')} <span class="required">*</span>
              <span class="moss-tooltip-icon" data-tooltip-position="top" data-tooltip="${this.escapeHtml(t('domain.tooltip_name'))}">ⓘ</span>
            </label>
            <input type="text" id="registrant-name" class="moss-registrant-input"
                   value="${this.escapeHtml(this.state.registrant.name)}"
                   placeholder="${this.escapeHtml(t('domain.placeholder_name'))}"
                   autocomplete="name" autocapitalize="words" spellcheck="false">
          </div>
          <div class="moss-registrant-field">
            <label class="moss-registrant-label" for="registrant-phone">
              ${t('domain.label_phone')} <span class="required">*</span>
              <span class="moss-tooltip-icon" data-tooltip-position="top" data-tooltip="${this.escapeHtml(t('domain.tooltip_phone'))}">ⓘ</span>
            </label>
            <input type="tel" id="registrant-phone" class="moss-registrant-input"
                   value="${this.escapeHtml(this.state.registrant.phone)}"
                   placeholder="${this.escapeHtml(t('domain.phone_placeholder'))}"
                   autocomplete="tel" autocapitalize="off" spellcheck="false">
          </div>
          <div class="moss-registrant-field">
            <label class="moss-registrant-label" for="registrant-street">
              ${t('domain.label_street')} <span class="required">*</span>
              <span class="moss-tooltip-icon" data-tooltip-position="top" data-tooltip="${this.escapeHtml(t('domain.tooltip_street'))}">ⓘ</span>
            </label>
            <input type="text" id="registrant-street" class="moss-registrant-input"
                   value="${this.escapeHtml(this.state.registrant.street)}"
                   placeholder="${this.escapeHtml(t('domain.placeholder_street'))}"
                   autocomplete="address-line1" autocapitalize="words" spellcheck="false">
          </div>
          ${needsCityInput ? `
            <div class="moss-registrant-field">
              <label class="moss-registrant-label" for="registrant-city">
                ${t('domain.label_city')} <span class="required">*</span>
                <span class="moss-tooltip-icon" data-tooltip-position="top" data-tooltip="${this.escapeHtml(t('domain.tooltip_city'))}">ⓘ</span>
              </label>
              <input type="text" id="registrant-city" class="moss-registrant-input"
                     value="${this.escapeHtml(this.state.registrant.city)}"
                     placeholder="${this.escapeHtml(t('domain.placeholder_city'))}"
                     autocomplete="address-level2" autocapitalize="words" spellcheck="false">
            </div>
          ` : ''}
        </div>

        <div class="moss-payment-privacy">
          ${t('domain.privacy_disclosure', { link: `<a class="moss-link" href="https://opensrs.com/products/security/contact-privacy/" target="_blank" rel="noreferrer">${this.escapeHtml(t('domain.privacy_link_text'))}</a>` })}
        </div>

        <div class="moss-payment-form">
          ${this.renderPaymentForm()}
        </div>

        <div class="moss-payment-error" style="${this.state.error ? 'opacity:1' : ''}">${this.state.error ? this.escapeHtml(this.state.error) : ''}</div>

        <div class="moss-payment-actions">
          <button class="moss-payment-cancel" ${this.state.isProcessing ? 'disabled' : ''}>
            ${t('domain.cancel')}
          </button>
          <button class="moss-payment-submit" ${this.state.isProcessing || this.state.isSwappingCard || !this.state.stripeConfigured ? 'disabled' : ''}>
            ${this.state.isProcessing ? t('domain.processing') : (this.options.price ? t('domain.buy_for_price', { domain: this.options.domain, price: `$${this.options.price.toFixed(2)}` }) : t('domain.buy', { domain: this.options.domain }))}
          </button>
        </div>
      </div>
    `;

    this.setupEventListeners();
    this.setupRegistrantListeners();

    if (this.state.clientSecret && !this.state.storedCard) {
      this.mountStripePaymentElement();
    }
  }

  /**
   * Mount Stripe Payment Element. We pass `fields.billingDetails` with every
   * subfield set to 'never' except postalCode ('auto'), because our widget
   * collects the rest. Per Stripe's strict contract, every 'never' field
   * MUST be supplied in `confirmParams.payment_method_data.billing_details`
   * (see `chargeNewCard`).
   *
   * Re-mount (on country change) uses destroy() alone — NOT unmount() first;
   * calling unmount leaves a zombie wrapper. After destroy, clear the
   * container's innerHTML defensively.
   */
  private mountStripePaymentElement(): void {
    if (!this.stripe || !this.state.clientSecret) {
      warn('[PAY] Stripe or client secret not available');
      return;
    }

    const paymentElementContainer = this.container.querySelector<HTMLElement>('#payment-element');
    if (!paymentElementContainer) {
      return;
    }

    if (this.paymentElement) {
      this.paymentElement.destroy();
      this.paymentElement = null;
    }
    paymentElementContainer.innerHTML = '';

    this.elements = this.stripe.elements({
      clientSecret: this.state.clientSecret,
      appearance: this.getStripeAppearance(),
    });

    this.paymentElement = this.elements.create('payment', {
      fields: {
        billingDetails: {
          name: 'never',
          email: 'never',
          phone: 'never',
          address: {
            country: 'never',
            postalCode: 'auto',
            line1: 'never',
            city: 'never',
            state: 'never',
          },
        },
      },
      defaultValues: {
        billingDetails: {
          address: { country: this.state.registrant.country },
        },
      },
    });

    this.paymentElement.mount(paymentElementContainer);

    this.paymentElement.on('change', (event) => {
      if (event.complete) {
        this.state.error = null;
      }
      const errorEl = this.container.querySelector<HTMLElement>('.moss-payment-error');
      if (errorEl) {
        errorEl.textContent = this.state.error || '';
        errorEl.style.opacity = this.state.error ? '1' : '';
      }
    });

    this.paymentElement.on('loaderror', (event: { error?: { message?: string } }) => {
      const message = event.error?.message ?? t('domain.error_load_form');
      error(`[PAY] Payment Element loaderror: ${message}`);
      this.state.error = message;
      this.state.clientSecret = null;
      const errorEl = this.container.querySelector<HTMLElement>('.moss-payment-error');
      if (errorEl) {
        errorEl.textContent = message;
        errorEl.style.opacity = '1';
      }
    });
  }

  private getStripeAppearance(): object {
    const dark = isDarkTheme();
    return {
      theme: dark ? 'night' : 'stripe',
      variables: {
        colorPrimary: dark ? '#4a7c4a' : '#2d5a2d',
        colorBackground: dark ? '#1a1816' : '#faf8f5',
        colorText: dark ? '#e8e6e3' : '#2c2825',
        colorTextSecondary: dark ? '#b8b5b0' : '#5d5853',
        colorTextPlaceholder: dark ? '#6a6560' : '#b5b0ab',
        colorDanger: '#c85450',
        fontFamily: '-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif',
        borderRadius: '6px',
      },
    };
  }

  private renderPaymentForm(): string {
    if (!this.state.stripeConfigured) {
      return `
        <div class="moss-card-form">
          <div class="moss-stripe-not-configured">
            <p>${t('domain.card_not_configured')}</p>
            <p>${t('domain.card_setup_credentials')}</p>
          </div>
        </div>
      `;
    }

    if (this.state.storedCard) {
      return `
        <div class="moss-stored-card">
          <div class="moss-stored-card-info">
            <span class="card-brand">${this.escapeHtml(this.state.storedCard.brand || t('domain.card_brand_fallback'))}</span>
            <span class="card-number">&bull;&bull;&bull;&bull; &bull;&bull;&bull;&bull; &bull;&bull;&bull;&bull; ${this.state.storedCard.last4}</span>
            <span class="card-expiry">${t('domain.card_expires', { date: `${this.state.storedCard.expMonth}/${this.state.storedCard.expYear}` })}</span>
          </div>
          <button class="moss-change-card" type="button">${t('domain.change_card')}</button>
        </div>
      `;
    }

    if (!this.state.clientSecret) {
      return `
        <div class="moss-card-form">
          <div class="moss-payment-loading">
            <span class="moss-spinner"></span>
            ${t('domain.loading_payment_form')}
          </div>
        </div>
      `;
    }

    return `
      <div class="moss-card-form">
        <div class="moss-form-field">
          <div id="payment-element" class="moss-stripe-element">
            <!-- Stripe Payment Element will be mounted here -->
          </div>
          <p class="moss-payment-disclosure">${t('domain.card_save_disclosure')}</p>
        </div>
      </div>
    `;
  }

  private setupEventListeners(): void {
    const cancelBtn = this.container.querySelector('.moss-payment-cancel');
    if (cancelBtn) {
      cancelBtn.addEventListener('click', () => {
        this.cancel();
      });
    }

    const submitBtn = this.container.querySelector('.moss-payment-submit');
    if (submitBtn) {
      submitBtn.addEventListener('click', () => {
        this.processCardPayment();
      });
    }

    const changeCardBtn = this.container.querySelector('.moss-change-card');
    if (changeCardBtn) {
      changeCardBtn.addEventListener('click', async () => {
        // Re-entrancy guard for repeated Change clicks (a slow PaymentIntent
        // round-trip leaves the button live until render() swaps it out). We
        // deliberately don't use `isProcessing` here — that flag drives the
        // submit button's "Processing..." label and disabled state, and would
        // light up before the user has entered the new card.
        if (this.state.isSwappingCard) return;
        this.state.isSwappingCard = true;
        try {
          this.state.storedCard = null;
          if (this.stripe && !this.state.clientSecret) {
            await this.createPaymentIntent();
          }
        } finally {
          // Clear BEFORE the final render so the submit button reflects the
          // settled state (enabled, "Buy for $X") instead of the in-flight
          // disabled state that would persist until the next re-render.
          this.state.isSwappingCard = false;
        }
        this.render();
      });
    }
  }

  /**
   * Setup registrant form listeners for all five fields. Country change
   * re-renders the widget (which toggles the city field AND re-mounts the
   * Stripe Payment Element with the new defaultValues.country).
   */
  private setupRegistrantListeners(): void {
    const inputFields: Array<[Exclude<keyof WidgetRegistrantState, 'country'>, string]> = [
      ['name', 'registrant-name'],
      ['phone', 'registrant-phone'],
      ['street', 'registrant-street'],
      ['city', 'registrant-city'],
    ];
    for (const [key, id] of inputFields) {
      const el = this.container.querySelector<HTMLInputElement>(`#${id}`);
      if (!el) continue;
      el.addEventListener('input', () => {
        this.state.registrant[key] = el.value;
        delete this.state.registrantErrors[key];
      });
    }

    const countryEl = this.container.querySelector<HTMLSelectElement>('#registrant-country');
    if (countryEl) {
      countryEl.addEventListener('change', () => {
        this.state.registrant.country = countryEl.value;
        delete this.state.registrantErrors.country;
        // Full re-render toggles the City field AND re-mounts the Stripe
        // Payment Element with the new defaultValues.country (triggered by
        // render() → mountStripePaymentElement()).
        this.render();
      });
    }
  }

  /**
   * Validate all required registrant fields.
   */
  private validateRegistrant(): boolean {
    const errors: Partial<Record<keyof WidgetRegistrantState, string>> = {};
    const { registrant } = this.state;

    if (!registrant.country.trim()) errors.country = t('domain.validation_required');
    if (!registrant.name.trim()) errors.name = t('domain.validation_required');
    if (!registrant.phone.trim()) errors.phone = t('domain.validation_required');
    if (!registrant.street.trim()) errors.street = t('domain.validation_required');
    else if (registrant.street.trim().length > 64) errors.street = t('domain.validation_max64');
    if (!COUNTRIES_WITH_FULL_GEO_LOOKUP.has(registrant.country) && !registrant.city.trim()) {
      errors.city = t('domain.validation_required');
    }

    this.state.registrantErrors = errors;
    if (Object.keys(errors).length > 0) {
      this.state.error = t('domain.validation_fill_all');
      this.highlightInvalidFields(errors);
      return false;
    }
    return true;
  }

  private highlightInvalidFields(errors: Partial<Record<keyof WidgetRegistrantState, string>>): void {
    const fieldMap: Record<keyof WidgetRegistrantState, string> = {
      country: 'registrant-country',
      name: 'registrant-name',
      phone: 'registrant-phone',
      street: 'registrant-street',
      city: 'registrant-city',
    };

    for (const id of Object.values(fieldMap)) {
      const el = this.container.querySelector(`#${id}`) as HTMLElement | null;
      if (el) {
        el.style.borderColor = '';
        el.removeAttribute('data-validation-error');
      }
    }

    for (const field of Object.keys(errors)) {
      const id = fieldMap[field as keyof WidgetRegistrantState];
      const el = this.container.querySelector(`#${id}`) as HTMLElement | null;
      if (el) {
        el.style.borderColor = 'var(--moss-error)';
        el.setAttribute('data-validation-error', 'true');
      }
    }

    const errorEl = this.container.querySelector<HTMLElement>('.moss-payment-error');
    if (errorEl) {
      errorEl.textContent = this.state.error || '';
      errorEl.style.opacity = this.state.error ? '1' : '';
    }
  }

  /**
   * Process card payment: confirm Stripe (new card) or charge saved card,
   * then POST /register with the new {name, phone, address1, country, city?}
   * shape (server fetches billing address from Stripe itself).
   */
  private async processCardPayment(): Promise<void> {
    info('[PAY] 1. Validating registrant...');
    if (!this.validateRegistrant()) {
      info(`[PAY] Validation failed: ${JSON.stringify(this.state.registrantErrors)}`);
      return;
    }

    if (!this.state.storedCard && (!this.stripe || !this.elements)) {
      info('[PAY] Stripe not ready');
      this.state.error = t('domain.error_system_not_ready');
      this.render();
      return;
    }

    this.setProcessing(true);
    this.state.error = null;

    const submitBtn = this.container.querySelector('.moss-payment-submit') as HTMLButtonElement;
    if (submitBtn) {
      submitBtn.disabled = true;
      submitBtn.textContent = t('domain.processing');
    }

    try {
      const { paymentIntentId } = this.state.storedCard
        ? await this.chargeSavedCard()
        : await this.chargeNewCard();

      info('[PAY] Completing domain purchase...');

      const needsCity = !COUNTRIES_WITH_FULL_GEO_LOOKUP.has(this.state.registrant.country);
      const registrantPayload: RegistrantContact = {
        name: this.state.registrant.name,
        phone: this.state.registrant.phone,
        address1: this.state.registrant.street,
        country: this.state.registrant.country,
        ...(needsCity ? { city: this.state.registrant.city } : {}),
      };

      const completeResult = await commands.completeDomainPurchase(
        paymentIntentId,
        this.options.domain,
        registrantPayload,
        this.options.folderPath,
      );

      if (completeResult.status === 'error') {
        throw new Error(completeResult.error);
      }

      if (completeResult.data.status === 'error') {
        const purchaseError = completeResult.data;
        error(`[PAY] Domain registration failed: ${JSON.stringify({
          error: purchaseError.error,
          refunded: purchaseError.refunded,
          canceled: purchaseError.canceled,
          pi16: this.state.paymentIntentId?.slice(0, 16) ?? null,
        })}`);
        this.setProcessing(false);
        this.showRegistrationError(
          purchaseError.error,
          purchaseError.refunded ?? false,
          purchaseError.canceled ?? false,
        );
        this.options.onError(purchaseError.error, purchaseError.refunded);
        return;
      }

      if (completeResult.data.status === 'payment_pending') {
        this.state.error = completeResult.data.message;
        this.render();
        return;
      }
      this.handlePaymentSuccess(completeResult.data.domain, completeResult.data.save_error);
    } catch (e) {
      const errName = e instanceof Error ? e.name : 'unknown';
      const errMsg = e instanceof Error ? e.message : String(e);
      error(`[PAY] Payment error: ${JSON.stringify({
        name: errName,
        message: errMsg,
        pi16: this.state.paymentIntentId?.slice(0, 16) ?? null,
      })}`);
      this.setProcessing(false);
      this.state.error = e instanceof Error ? e.message : t('domain.error_payment_failed');
      this.render();
    }
  }

  /**
   * Server-side charge against the saved card via seta.
   *
   * The success status is `requires_capture`
   * (manual capture, captured after /register succeeds). The legacy
   * `succeeded` status is still accepted for transitional safety. The
   * response no longer ships `billing_address` — the server fetches it
   * itself during /register — so we discard whatever the field returns.
   */
  private async chargeSavedCard(): Promise<{ paymentIntentId: string }> {
    const stored = this.state.storedCard;
    if (!stored) throw new Error(t('domain.error_no_saved_card'));

    info('[PAY] Charging saved card via chargeSavedForDomain...');
    const result = await commands.chargeSavedForDomain(stored.id, this.options.domain, 1, this.options.folderPath);
    if (result.status === 'error') throw new Error(result.error);
    const data = result.data;

    const successStatuses = ['requires_capture', 'succeeded'];
    if (successStatuses.includes(data.status)) {
      return { paymentIntentId: data.payment_intent_id };
    }

    if (data.status === 'requires_action') {
      if (!this.stripe) throw new Error(t('domain.error_system_not_ready'));
      info('[PAY] Saved-card charge requires SCA — handing off to handleNextAction...');
      const actionResult = await this.stripe.handleNextAction({ clientSecret: data.client_secret });
      if (actionResult?.error) {
        throw new Error(actionResult.error.message || t('domain.error_authentication_failed'));
      }
      const pi = actionResult?.paymentIntent;
      // After SCA, manual-capture intents land in `requires_capture`. Accept
      // `succeeded` too for auto-capture legacy / mixed-rollout states.
      if (pi?.status !== 'requires_capture' && pi?.status !== 'succeeded') {
        throw new Error(t('domain.error_not_completed', { status: pi?.status ?? 'unknown' }));
      }
      return { paymentIntentId: pi.id };
    }

    throw new Error(t('domain.error_unexpected_status', { status: data.status }));
  }

  /**
   * Client-side charge against a newly-entered card via the Payment Element.
   *
   * Because every billingDetails subfield (except postalCode) is set to
   * 'never' in the mount config, Stripe requires us to supply them ALL in
   * confirmParams.payment_method_data.billing_details. We pass empty strings
   * for address fields the server fills from ZIP (city only for US; state
   * for US/CA/AU).
   */
  private async chargeNewCard(): Promise<{ paymentIntentId: string }> {
    if (!this.stripe || !this.elements) {
      throw new Error(t('domain.error_system_not_ready'));
    }
    if (!this.state.clientSecret) {
      throw new Error(t('domain.error_not_initialized'));
    }
    info('[PAY] Confirming payment with Stripe...');

    const { error: submitError } = await this.elements.submit();
    if (submitError) {
      // Structured log for Send Logs operators. Stripe enums (code/type) are
      // PII-safe; pi16 is null because the intent isn't confirmed yet.
      warn(`[PAY] elements.submit failed: ${JSON.stringify({
        code: submitError.code,
        type: submitError.type,
        pi16: this.state.paymentIntentId?.slice(0, 16) ?? null,
      })}`);
      throw new Error(submitError.message || t('domain.error_validation_failed'));
    }
    // Invariant log: absence of this in shipped logs detects
    // the bug where submit() is not called at all.
    info('[PAY] elements.submit ok');

    const r = this.state.registrant;

    const { error: stripeError, paymentIntent: confirmedIntent } = await this.stripe.confirmPayment({
      elements: this.elements,
      clientSecret: this.state.clientSecret,
      confirmParams: {
        payment_method_data: {
          billing_details: {
            name: r.name,
            email: this.options.verifiedEmail,
            phone: r.phone,
            address: {
              country: r.country,
              line1: r.street,
              city: r.city || '',   // empty for US only; server fills from ZIP
              state: '',             // server fills
              // postal_code: injected by Stripe's postal-code field
            },
          },
        },
        return_url: window.location.href,
      },
      redirect: 'if_required',
    });
    if (stripeError) {
      // confirmedIntent is narrowed to `never` here by the discriminated
      // union; read from cached widget state instead.
      warn(`[PAY] confirmPayment failed: ${JSON.stringify({
        code: stripeError.code,
        type: stripeError.type,
        decline_code: stripeError.decline_code,
        pi16: this.state.paymentIntentId?.slice(0, 16) ?? null,
      })}`);
      throw new Error(stripeError.message || t('domain.error_payment_failed'));
    }
    // Manual capture lands in 'requires_capture'; auto-capture legacy in 'succeeded'.
    const validStatuses = ['requires_capture', 'succeeded'];
    if (!confirmedIntent || !validStatuses.includes(confirmedIntent.status)) {
      throw new Error(t('domain.error_not_successful', { status: confirmedIntent?.status ?? 'unknown' }));
    }
    return { paymentIntentId: confirmedIntent.id };
  }

  private setProcessing(processing: boolean): void {
    this.state.isProcessing = processing;
    this.options.onProcessing(processing);
  }

  private handlePaymentSuccess(domain: string, saveError: string | null): void {
    // Best-effort: cache Name + Phone so next purchase prefills them.
    void commands.saveLastRegistrant(
      this.state.registrant.name,
      this.state.registrant.phone,
    ).catch(() => {});
    this.options.onSuccess(domain, saveError);
  }

  private showRegistrationError(
    errorMessage: string,
    refunded: boolean,
    canceled: boolean,
  ): void {
    let refundMessage: string;
    let refundClass: string;
    if (canceled) {
      refundMessage = t('domain.refund_not_charged');
      refundClass = 'moss-refund-success';
    } else if (refunded) {
      refundMessage = t('domain.refund_refunded');
      refundClass = 'moss-refund-success';
    } else {
      refundMessage = t('domain.refund_contact_support');
      refundClass = 'moss-refund-pending';
    }

    this.container.innerHTML = `
      <div class="moss-payment-widget moss-payment-error-state">
        <div class="moss-payment-error">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <circle cx="12" cy="12" r="10"/>
            <line x1="12" y1="8" x2="12" y2="12"/>
            <line x1="12" y1="16" x2="12.01" y2="16"/>
          </svg>
          <div class="moss-payment-error-details">
            <span class="moss-payment-error-message">${t('domain.registration_failed')}</span>
            <span class="moss-payment-error-reason">${this.escapeHtml(errorMessage)}</span>
            <span class="moss-payment-refund-status ${refundClass}">${this.escapeHtml(refundMessage)}</span>
          </div>
        </div>
        <button class="moss-payment-cancel">${t('domain.close')}</button>
      </div>
    `;

    const closeBtn = this.container.querySelector('.moss-payment-cancel');
    if (closeBtn) {
      closeBtn.addEventListener('click', () => {
        this.options.onCancel();
      });
    }
  }

  private cancel(): void {
    this.options.onCancel();
  }

  private escapeHtml(text: string): string {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
  }

  public destroy(): void {
    if (this.paymentElement) {
      this.paymentElement.destroy();
      this.paymentElement = null;
    }
    this.container.innerHTML = '';
  }
}
