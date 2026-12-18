/**
 * Domain Payment Widget Tests
 *
 * The widget was rebuilt around a 5-field form:
 * Country (select) / Name / Phone / Street, + City (conditional).
 * City appears when country ≠ US (only US derives city from postal). Stripe Payment Element
 * mounts with every billingDetails subfield set to 'never' except
 * postalCode: 'auto'. The /register payload uses
 * `{ name, phone, address1, country, city? }`. Server fetches the
 * full billing address from Stripe itself — we no longer ship
 * `billing_address` in saved-card responses.
 */

import { vi, describe, it, expect, beforeEach, afterEach, Mock } from 'vitest';

/**
 * Type-safe mock factory that validates call signatures at runtime.
 */
function createTypedMock<T extends (...args: unknown[]) => unknown>(
  expectedArgCount: number,
  name: string,
): Mock<T> {
  return vi.fn((...args: unknown[]) => {
    if (args.length !== expectedArgCount) {
      throw new Error(
        `Mock ${name} expected ${expectedArgCount} arguments, got ${args.length}. ` +
          `Args: ${JSON.stringify(args)}`,
      );
    }
  }) as Mock<T>;
}


// Mock Tauri commands
vi.mock('../../../bindings', () => ({
  commands: {
    isStripeConfigured: createTypedMock(1, 'isStripeConfigured'),
    getStripePublishableKey: createTypedMock(1, 'getStripePublishableKey'),
    initiateDomainPurchase: createTypedMock(2, 'initiateDomainPurchase'),
    completeDomainPurchase: createTypedMock(4, 'completeDomainPurchase'),
    getStoredPaymentMethod: createTypedMock(0, 'getStoredPaymentMethod'),
    chargeSavedForDomain: createTypedMock(4, 'chargeSavedForDomain'),
    getPaymentMethodBilling: createTypedMock(1, 'getPaymentMethodBilling'),
    // Last-registrant cache — best-effort call after successful purchase.
    saveLastRegistrant: vi.fn(() => Promise.resolve({ status: 'ok', data: null })),
  },
}));

// Mock Stripe Payment Element
const mockPaymentElement = {
  mount: vi.fn(),
  destroy: vi.fn(),
  on: vi.fn(),
};

const mockStripeElements = {
  create: vi.fn(() => mockPaymentElement),
  submit: vi.fn(() => Promise.resolve({})),
};

const mockStripe = {
  elements: vi.fn(() => mockStripeElements),
  confirmPayment: vi.fn(),
  handleNextAction: vi.fn(),
};

vi.mock('@stripe/stripe-js', () => ({
  loadStripe: vi.fn(() => Promise.resolve(mockStripe)),
}));

import { DomainPaymentWidget, type PaymentWidgetOptions } from '../domain-payment-widget';
import { commands } from '../../../bindings';
import { loadStripe } from '@stripe/stripe-js';

/**
 * Fill all required registrant fields. If the current country needs City,
 * fill that too. Dispatches input events so the widget state picks up the
 * changes.
 */
function fillRegistrantForm(container: HTMLElement): void {
  const nameInput = container.querySelector('#registrant-name') as HTMLInputElement;
  const phoneInput = container.querySelector('#registrant-phone') as HTMLInputElement;
  const streetInput = container.querySelector('#registrant-street') as HTMLInputElement;
  const cityInput = container.querySelector('#registrant-city') as HTMLInputElement | null;

  nameInput.value = 'John Doe';
  nameInput.dispatchEvent(new Event('input'));
  phoneInput.value = '+1 555 123 4567';
  phoneInput.dispatchEvent(new Event('input'));
  streetInput.value = '123 Main St';
  streetInput.dispatchEvent(new Event('input'));
  if (cityInput) {
    cityInput.value = 'Berlin';
    cityInput.dispatchEvent(new Event('input'));
  }
}

/** Return the last element of an array, or undefined. (Avoid Array.prototype.at — requires ES2022 lib.) */
function last<T>(xs: readonly T[]): T | undefined {
  return xs.length > 0 ? xs[xs.length - 1] : undefined;
}

/**
 * Build a default options object. Default countryHint is 'US' so the City
 * field is hidden by default (matching the old 2-field test behavior for
 * tests that don't care about city).
 */
function makeDefaultOptions(overrides: Partial<PaymentWidgetOptions> = {}): PaymentWidgetOptions {
  return {
    domain: 'example.com',
    price: 12.99,
    currency: 'yr',
    verifiedEmail: 'alice@example.com',
    folderPath: '/tmp/test-folder',
    countryHint: 'US',
    onSuccess: vi.fn(),
    onCancel: vi.fn(),
    onError: vi.fn(),
    onProcessing: vi.fn(),
    ...overrides,
  };
}

describe('DomainPaymentWidget', () => {
  let container: HTMLElement;
  let widget: DomainPaymentWidget | null;
  let defaultOptions: PaymentWidgetOptions;

  beforeEach(() => {
    vi.clearAllMocks();
    mockStripeElements.create.mockReturnValue(mockPaymentElement);
    mockStripeElements.submit.mockResolvedValue({});

    container = document.createElement('div');
    document.body.appendChild(container);

    defaultOptions = makeDefaultOptions();
  });

  afterEach(() => {
    widget?.destroy();
    widget = null;
    container.remove();
  });

  // ── Structural form (5-field layout) ─────────────────────────────

  describe('Registrant form structure', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(false);
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
    });

    it('renders Country, Name, Phone, Street fields for US (no City)', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'US' }));

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('#registrant-country')).toBeTruthy();
      expect(container.querySelector('#registrant-name')).toBeTruthy();
      expect(container.querySelector('#registrant-phone')).toBeTruthy();
      expect(container.querySelector('#registrant-street')).toBeTruthy();
      expect(container.querySelector('#registrant-city')).toBeNull();
    });

    it('reveals City field for Germany (only US derives city from postal)', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'DE' }));

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-city')).toBeTruthy();
      });

      expect(container.querySelector('#registrant-country')).toBeTruthy();
      expect(container.querySelector('#registrant-name')).toBeTruthy();
      expect(container.querySelector('#registrant-phone')).toBeTruthy();
      expect(container.querySelector('#registrant-street')).toBeTruthy();
    });

    it('shows City for Canada (server derives state-only from postal letter)', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'CA' }));

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('#registrant-city')).toBeTruthy();
    });

    it('shows City for Australia (server derives state-only from postcode range)', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'AU' }));

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('#registrant-city')).toBeTruthy();
    });

    it('renders the Contact Privacy link with .moss-link class', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      const link = container.querySelector('.moss-payment-privacy a.moss-link') as HTMLAnchorElement | null;
      expect(link).not.toBeNull();
      expect(link!.getAttribute('href')).toBe('https://opensrs.com/products/security/contact-privacy/');
      expect(link!.getAttribute('target')).toBe('_blank');
    });

    it('uses data-tooltip for per-field info icons, never native title', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'US' }));

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      // US shows 4 required fields (country/name/phone/street), each with a tooltip icon.
      const tooltipIcons = container.querySelectorAll('.moss-tooltip-icon[data-tooltip]');
      expect(tooltipIcons.length).toBeGreaterThanOrEqual(4);

      // No native title attributes on the registrant section — those would render
      // browser/OS bubbles that bypass moss's portal tooltip system.
      const titled = container.querySelector('.moss-registrant-section [title]');
      expect(titled).toBeNull();
    });

    it('does NOT render "Registering as:" email display row', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('.moss-registrant-email-display')).toBeNull();
      expect(container.querySelector('.moss-registrant-email-value')).toBeNull();
    });

    it('does NOT render payment method tabs', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('.moss-payment-methods')).toBeNull();
      expect(container.querySelector('[data-method="card"]')).toBeNull();
    });

    it('does NOT render save card checkbox', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('#save-card')).toBeNull();
      expect(container.querySelector('.moss-form-checkbox')).toBeNull();
    });

    it('does NOT render price breakdown header', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.querySelector('.moss-payment-header')).toBeNull();
      expect(container.querySelector('.moss-payment-domain')).toBeNull();
      expect(container.querySelector('.moss-payment-price')).toBeNull();
      expect(container.querySelector('.moss-payment-title')).toBeNull();
    });

    it('names the domain being bought, with its price, on the Buy button', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      const submitBtn = container.querySelector('.moss-payment-submit') as HTMLButtonElement;
      expect(submitBtn).not.toBeNull();
      expect(submitBtn.textContent?.trim()).toBe('Buy example.com for $12.99');
    });

    it('disables spellcheck on text inputs (keeps native autofill hints)', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      const nameInput = container.querySelector('#registrant-name') as HTMLInputElement;
      const phoneInput = container.querySelector('#registrant-phone') as HTMLInputElement;
      const streetInput = container.querySelector('#registrant-street') as HTMLInputElement;

      expect(nameInput.getAttribute('spellcheck')).toBe('false');
      expect(phoneInput.getAttribute('spellcheck')).toBe('false');
      expect(streetInput.getAttribute('spellcheck')).toBe('false');
    });
  });

  // ── Country change toggles City + re-mounts Stripe Element ────────

  describe('Country change re-render', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
    });

    it('adds City when switching US → DE and removes it when switching back', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'US' }));

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-country')).toBeTruthy();
      });
      expect(container.querySelector('#registrant-city')).toBeNull();

      const select = container.querySelector<HTMLSelectElement>('#registrant-country')!;
      select.value = 'DE';
      select.dispatchEvent(new Event('change'));

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-city')).toBeTruthy();
      });

      // Switch back to US — City should disappear.
      const selectAfter = container.querySelector<HTMLSelectElement>('#registrant-country')!;
      selectAfter.value = 'US';
      selectAfter.dispatchEvent(new Event('change'));

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-city')).toBeNull();
      });
    });

    it('re-mounts the Payment Element with the new defaultValues.country', async () => {
      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'US' }));

      await vi.waitFor(() => {
        expect(mockPaymentElement.mount).toHaveBeenCalled();
      });

      const mountsBefore = mockPaymentElement.mount.mock.calls.length;
      const destroysBefore = mockPaymentElement.destroy.mock.calls.length;

      const select = container.querySelector<HTMLSelectElement>('#registrant-country')!;
      select.value = 'DE';
      select.dispatchEvent(new Event('change'));

      await vi.waitFor(() => {
        expect(mockPaymentElement.mount.mock.calls.length).toBeGreaterThan(mountsBefore);
      });

      // Previous Payment Element was destroyed before the re-mount.
      expect(mockPaymentElement.destroy.mock.calls.length).toBeGreaterThan(destroysBefore);

      // Most recent create() call reflects the new country.
      const lastCreateArgs = last(mockStripeElements.create.mock.calls as unknown as unknown[][]);
      expect(lastCreateArgs).toBeDefined();
      const lastCreateOpts = lastCreateArgs![1] as {
        defaultValues: { billingDetails: { address: { country: string } } };
      };
      expect(lastCreateOpts.defaultValues.billingDetails.address.country).toBe('DE');
    });
  });

  // ── Stripe initialization ────────────────────────────────────────

  describe('Stripe initialization', () => {
    it('initializes Stripe when configured', async () => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(loadStripe).toHaveBeenCalledWith('pk_test_123');
      });
    });

    it('surfaces an error banner when loadStripe returns null', async () => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_broken',
      });
      (loadStripe as Mock).mockResolvedValueOnce(null);
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        const errorEl = container.querySelector('.moss-payment-error');
        expect(errorEl?.textContent).toMatch(/failed to load/i);
      });

      // Should NOT have created an orphan PaymentIntent when stripe is null.
      expect(commands.initiateDomainPurchase).not.toHaveBeenCalled();
    });

    it('shows unconfigured message when Stripe is not configured', async () => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(false);
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      expect(container.textContent).toContain('Card payments are not configured');
    });

    it('mounts Payment Element with every billingDetails field "never" except postalCode', async () => {
      // The widget collects country/name/phone/street/city
      // itself, so Stripe's billingDetails fields are all set to 'never'. Only
      // postalCode is 'auto' — it's the AVS anchor Stripe must collect.
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'US' }));

      await vi.waitFor(() => {
        expect(mockStripeElements.create).toHaveBeenCalledWith(
          'payment',
          expect.objectContaining({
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
                address: { country: 'US' },
              },
            },
          }),
        );
      });
    });

    it('configures Stripe with light theme', async () => {
      document.documentElement.setAttribute('data-theme', 'light');
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(mockStripe.elements).toHaveBeenCalledWith(
          expect.objectContaining({
            appearance: expect.objectContaining({
              theme: 'stripe',
            }),
          }),
        );
      });
    });

    it('configures Stripe with dark theme', async () => {
      document.documentElement.setAttribute('data-theme', 'dark');
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(mockStripe.elements).toHaveBeenCalledWith(
          expect.objectContaining({
            appearance: expect.objectContaining({
              theme: 'night',
            }),
          }),
        );
      });
    });
  });

  // ── Payment flow (new-card) ──────────────────────────────────────

  describe('Payment flow', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
    });

    it('blocks submit until all required registrant fields are filled', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      // Submit without filling form
      const submitBtn = container.querySelector('.moss-payment-submit') as HTMLButtonElement;
      submitBtn.click();

      await vi.waitFor(() => {
        const err = container.querySelector('.moss-payment-error') as HTMLElement | null;
        expect(err?.textContent).toMatch(/fill in all required fields/i);
      });
      expect(mockStripe.confirmPayment).not.toHaveBeenCalled();
    });

    it('passes every "never" field in billing_details to confirmPayment (US)', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: {
          id: 'pi_test_123',
          status: 'succeeded',
          payment_method: 'pm_test_123',
        },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'US' }));

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(mockStripe.confirmPayment).toHaveBeenCalled();
      });

      const confirmArgs = last(mockStripe.confirmPayment.mock.calls)![0] as {
        confirmParams: {
          payment_method_data: {
            billing_details: {
              name: string;
              email: string;
              phone: string;
              address: { country: string; line1: string; city: string; state: string };
            };
          };
        };
      };
      const billing = confirmArgs.confirmParams.payment_method_data.billing_details;
      expect(billing.name).toBe('John Doe');
      expect(billing.email).toBe('alice@example.com');
      expect(billing.phone).toBe('+1 555 123 4567');
      expect(billing.address.country).toBe('US');
      expect(billing.address.line1).toBe('123 Main St');
      // US uses ZIP-lookup → city is shipped as '' for the server to fill.
      expect(billing.address.city).toBe('');
      expect(billing.address.state).toBe('');
    });

    it.each([null, 'disk full'])('completes the US purchase for its folder (save error %s)', async (save_error) => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: { id: 'pi_test_123', status: 'succeeded', payment_method: 'pm_test_123' },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error },
      });

      const opts = makeDefaultOptions({ countryHint: 'US' });
      widget = new DomainPaymentWidget(container, opts);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(commands.completeDomainPurchase).toHaveBeenCalled();
      });

      const [piId, domain, registrant, folder] = last((commands.completeDomainPurchase as Mock).mock.calls)!;
      expect(folder).toBe('/tmp/test-folder');
      expect(piId).toBe('pi_test_123');
      expect(domain).toBe('example.com');
      expect(registrant).toEqual({
        name: 'John Doe',
        phone: '+1 555 123 4567',
        address1: '123 Main St',
        country: 'US',
      });
      expect(registrant).not.toHaveProperty('city');
      expect(registrant).not.toHaveProperty('full_name');
      expect(registrant).not.toHaveProperty('email');
      expect(registrant).not.toHaveProperty('state');
      expect(registrant).not.toHaveProperty('postal_code');
      expect(registrant).not.toHaveProperty('address');

      await vi.waitFor(() => {
        expect(opts.onSuccess).toHaveBeenCalledWith('example.com', save_error);
      });
    });

    it('calls /register with city included for non-US country', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: { id: 'pi_test_123', status: 'succeeded', payment_method: 'pm_test_123' },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, makeDefaultOptions({ countryHint: 'DE' }));

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-city')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(commands.completeDomainPurchase).toHaveBeenCalled();
      });

      const [, , registrant] = last((commands.completeDomainPurchase as Mock).mock.calls)!;
      expect(registrant).toEqual({
        name: 'John Doe',
        phone: '+1 555 123 4567',
        address1: '123 Main St',
        country: 'DE',
        city: 'Berlin',
      });
    });

    it('accepts requires_capture status (phase 2 manual capture)', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: {
          id: 'pi_test_capture',
          status: 'requires_capture',
          payment_method: 'pm_test_123',
        },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(commands.completeDomainPurchase).toHaveBeenCalled();
      });
      expect(defaultOptions.onSuccess).toHaveBeenCalledWith('example.com', null);
    });

    it('rejects unexpected PI status and shows error', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: { status: 'requires_action', payment_method: 'pm_test_123' },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        const err = container.querySelector('.moss-payment-error') as HTMLElement | null;
        expect(err?.textContent).toContain('requires_action');
      });
      expect(commands.completeDomainPurchase).not.toHaveBeenCalled();
    });

    it('shows error when payment fails', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        error: { message: 'Your card was declined' },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(container.textContent).toContain('Your card was declined');
      });
      // The section locks its search from Buy until the charge settles.
      expect(defaultOptions.onProcessing).toHaveBeenNthCalledWith(1, true);
      expect(defaultOptions.onProcessing).toHaveBeenLastCalledWith(false);
    });

    // Stripe's deferred-payment integration requires elements.submit() to run
    // before confirmPayment(). Without it, Stripe rejects with
    // "elements.submit() must be called before stripe.confirmPayment()".
    it('calls elements.submit() before stripe.confirmPayment()', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: { id: 'pi_test_123', status: 'succeeded', payment_method: 'pm_test_123' },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(mockStripe.confirmPayment).toHaveBeenCalled();
      });

      expect(mockStripeElements.submit).toHaveBeenCalled();
      const submitOrder = mockStripeElements.submit.mock.invocationCallOrder[0];
      const confirmOrder = mockStripe.confirmPayment.mock.invocationCallOrder[0];
      expect(submitOrder).toBeLessThan(confirmOrder);
    });

    it('aborts payment and surfaces error when elements.submit() rejects', async () => {
      mockStripeElements.submit.mockResolvedValueOnce({
        error: { message: 'Your card number is incomplete.' },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(container.textContent).toContain('Your card number is incomplete.');
      });

      expect(mockStripe.confirmPayment).not.toHaveBeenCalled();
      expect(commands.completeDomainPurchase).not.toHaveBeenCalled();
    });

    // Structured warn() lines for Send Logs operators.
    // Plain message-only logs lose Stripe's machine-readable error code; the
    // structured form lets us tell card_declined from validation_error from
    // expired_card without parsing English.
    it('logs structured warn line on elements.submit error (Stripe code/type)', async () => {
      const { warn: logWarn } = await import('@symbiosis-lab/moss-ui/ui/log');
      mockStripeElements.submit.mockResolvedValueOnce({
        error: {
          message: 'Your card number is incomplete.',
          code: 'incomplete_number',
          type: 'validation_error',
        },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);
      await vi.waitFor(() => expect(container.querySelector('.moss-payment-submit')).toBeTruthy());
      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();
      await vi.waitFor(() => expect(container.textContent).toContain('Your card number is incomplete.'));

      const calls = (logWarn as Mock).mock.calls.map((c) => String(c[0]));
      const submitFailLine = calls.find((s) => s.startsWith('[PAY] elements.submit failed:'));
      expect(submitFailLine).toBeDefined();
      const payload = JSON.parse(submitFailLine!.replace('[PAY] elements.submit failed: ', ''));
      expect(payload.code).toBe('incomplete_number');
      expect(payload.type).toBe('validation_error');
      // pi16 comes from cached state.paymentIntentId (set by initiateDomainPurchase
      // mock as 'pi_test_123' — 11 chars, so slice(0,16) returns it unchanged).
      // Asserting the exact value detects regressions in pi16 derivation.
      expect(payload.pi16).toBe('pi_test_123');
    });

    it('logs structured warn line on confirmPayment error (Stripe code/decline_code)', async () => {
      const { warn: logWarn } = await import('@symbiosis-lab/moss-ui/ui/log');
      mockStripe.confirmPayment.mockResolvedValueOnce({
        error: {
          message: 'Your card was declined',
          code: 'card_declined',
          decline_code: 'generic_decline',
          type: 'card_error',
        },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);
      await vi.waitFor(() => expect(container.querySelector('.moss-payment-submit')).toBeTruthy());
      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();
      await vi.waitFor(() =>
        expect((logWarn as Mock).mock.calls.some((c) =>
          String(c[0]).startsWith('[PAY] confirmPayment failed:'))
        ).toBe(true)
      );

      const calls = (logWarn as Mock).mock.calls.map((c) => String(c[0]));
      const confirmFailLine = calls.find((s) => s.startsWith('[PAY] confirmPayment failed:'));
      const payload = JSON.parse(confirmFailLine!.replace('[PAY] confirmPayment failed: ', ''));
      expect(payload.code).toBe('card_declined');
      expect(payload.decline_code).toBe('generic_decline');
      expect(payload.type).toBe('card_error');
      // pi16 from cached state.paymentIntentId (confirmedIntent is `never` here
      // because the discriminated union narrowed on stripeError truthy).
      expect(payload.pi16).toBe('pi_test_123');
    });

    it('logs invariant "[PAY] elements.submit ok" on the success path (regression sentinel)', async () => {
      // Absence of this line in shipped logs detects the bug
      // where submit() is not called at all. Keep this test even though
      // the bug is currently fixed — the sentinel is the safety net.
      const { info: logInfo } = await import('@symbiosis-lab/moss-ui/ui/log');
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: { id: 'pi_test_123', status: 'succeeded', payment_method: 'pm_test_123' },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);
      await vi.waitFor(() => expect(container.querySelector('.moss-payment-submit')).toBeTruthy());
      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => expect(mockStripe.confirmPayment).toHaveBeenCalled());

      const infoCalls = (logInfo as Mock).mock.calls.map((c) => String(c[0]));
      expect(infoCalls).toContain('[PAY] elements.submit ok');
    });
  });

  // ── Cancel ───────────────────────────────────────────────────────

  describe('Cancel', () => {
    it('calls onCancel when cancel button is clicked', async () => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(false);
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-cancel')).toBeTruthy();
      });

      const cancelBtn = container.querySelector('.moss-payment-cancel') as HTMLButtonElement;
      cancelBtn.click();

      expect(defaultOptions.onCancel).toHaveBeenCalled();
    });
  });

  // ── Registration error with refund status ────────────────────────

  describe('Registration error with refund', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: {
          id: 'pi_test_123',
          status: 'succeeded',
          payment_method: 'pm_test_123',
        },
      });
    });

    it('shows refunded message', async () => {
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'error', error: 'Domain no longer available', refunded: true },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(container.textContent).toContain('Registration failed');
        expect(container.textContent).toContain('Your payment has been refunded.');
      });
      expect(container.querySelector('.moss-refund-success')).toBeTruthy();
    });

    it('shows contact support message when neither refunded nor canceled', async () => {
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'error', error: 'System error', refunded: false },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(container.textContent).toContain('Registration failed');
        expect(container.textContent).toContain('Please contact support for a refund.');
      });
      expect(container.querySelector('.moss-refund-pending')).toBeTruthy();
    });

    it('shows pending-authorization message when canceled (phase 2 manual capture)', async () => {
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          status: 'error',
          error: 'Domain registration failed',
          refunded: false,
          canceled: true,
        },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(container.textContent).toContain('Registration failed');
        expect(container.textContent).toContain('Your card was not charged');
        expect(container.textContent).toContain('pending authorization');
      });
      expect(container.querySelector('.moss-refund-success')).toBeTruthy();
    });
  });

  // ── Prefill registrant name/phone ────────────────────────────────

  describe('Prefill registrant name/phone', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(false);
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
    });

    it('applies prefillName and prefillPhone to inputs on mount', async () => {
      widget = new DomainPaymentWidget(container, {
        ...defaultOptions,
        prefillName: 'Alice Alpha',
        prefillPhone: '+15550100',
      });

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-name')).toBeTruthy();
      });

      const nameInput = container.querySelector('#registrant-name') as HTMLInputElement;
      const phoneInput = container.querySelector('#registrant-phone') as HTMLInputElement;
      expect(nameInput.value).toBe('Alice Alpha');
      expect(phoneInput.value).toBe('+15550100');
    });

    it('leaves inputs empty and does not error when prefill props are omitted', async () => {
      const consoleErrorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('#registrant-name')).toBeTruthy();
      });

      const nameInput = container.querySelector('#registrant-name') as HTMLInputElement;
      const phoneInput = container.querySelector('#registrant-phone') as HTMLInputElement;
      expect(nameInput.value).toBe('');
      expect(phoneInput.value).toBe('');
      expect(consoleErrorSpy).not.toHaveBeenCalled();

      consoleErrorSpy.mockRestore();
    });
  });

  // ── saveLastRegistrant ───────────────────────────────────────────

  describe('saveLastRegistrant on success', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
    });

    it('calls saveLastRegistrant with submitted name + phone after successful purchase', async () => {
      mockStripe.confirmPayment.mockResolvedValue({
        paymentIntent: {
          id: 'pi_test_123',
          status: 'succeeded',
          payment_method: 'pm_test_123',
        },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-submit')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(defaultOptions.onSuccess).toHaveBeenCalledWith('example.com', null);
      });

      expect(commands.saveLastRegistrant).toHaveBeenCalledWith('John Doe', '+1 555 123 4567');
    });
  });

  // ── Cleanup ──────────────────────────────────────────────────────

  describe('Cleanup', () => {
    it('destroys payment element on destroy', async () => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_test_123',
          domain: 'example.com',
          amount: 12.99,
          stripe_client_secret: 'pi_test_123_secret_abc',
        },
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(mockPaymentElement.mount).toHaveBeenCalled();
      });

      widget.destroy();
      expect(mockPaymentElement.destroy).toHaveBeenCalled();
      expect(container.innerHTML).toBe('');
    });
  });

  // ── loaderror handling ───────────────────────────────────────────

  describe('Payment Element loaderror', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_1',
          domain: 'example.com',
          amount: 21.99,
          currency: 'USD',
          stripe_client_secret: 'pi_1_secret',
        },
      });
    });

    it('does not re-mount on loaderror and resets clientSecret', async () => {
      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        const calls = mockPaymentElement.on.mock.calls;
        expect(calls.some((c) => c[0] === 'loaderror')).toBe(true);
      });

      const loadErrorHandler = mockPaymentElement.on.mock.calls.find(
        (c) => c[0] === 'loaderror',
      )![1] as (event: { error?: { message?: string } }) => void;

      const mountSpy = vi.spyOn(
        widget as unknown as { mountStripePaymentElement: () => Promise<void> },
        'mountStripePaymentElement',
      );
      const mountCallsBefore = mockPaymentElement.mount.mock.calls.length;

      loadErrorHandler({ error: { message: 'Terminal state' } });

      expect(mountSpy).not.toHaveBeenCalled();
      expect(mockPaymentElement.mount.mock.calls.length).toBe(mountCallsBefore);
      expect((widget as unknown as { state: { clientSecret: string | null } }).state.clientSecret).toBeNull();
      const errEl = container.querySelector('.moss-payment-error') as HTMLElement;
      expect(errEl).not.toBeNull();
      expect(errEl.textContent).toContain('Terminal state');
      // Error visibility uses reserved-space opacity (no layout shift), not display.
      expect(errEl.style.opacity).toBe('1');
    });
  });

  // ── Saved card (server-side charge) ──────────────────────────────

  describe('Saved card flow (chargeSavedForDomain)', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({
        status: 'ok',
        data: { id: 'pm_1', last4: '4242', exp_month: 12, exp_year: 2030, brand: 'Visa' },
      });
    });

    it('renders stored card row instead of card form', async () => {
      (commands.chargeSavedForDomain as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          status: 'requires_capture',
          payment_intent_id: 'pi_1',
          client_secret: 'pi_1_secret',
          price_cents: 2199,
        },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-stored-card')).toBeTruthy();
      });

      // Saved-card path should NOT create a PaymentIntent up-front.
      expect(commands.initiateDomainPurchase).not.toHaveBeenCalled();
      expect(container.querySelector('#payment-element')).toBeNull();
      expect(container.textContent).toContain('4242');
    });

    it('clicking Buy calls chargeSavedForDomain (requires_capture) and proceeds to /register', async () => {
      // The server returns requires_capture (manual capture). Widget must
      // accept it and proceed directly to completeDomainPurchase. No
      // billing_address is returned by chargeSavedForDomain — the server
      // fetches it from Stripe itself during /register.
      (commands.chargeSavedForDomain as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          status: 'requires_capture',
          payment_intent_id: 'pi_1',
          client_secret: 'pi_1_secret',
          price_cents: 2199,
        },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-stored-card')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(commands.chargeSavedForDomain).toHaveBeenCalledWith('pm_1', 'example.com', 1, '/tmp/test-folder');
      });

      await vi.waitFor(() => {
        expect(commands.completeDomainPurchase).toHaveBeenCalled();
      });

      const [piId, domain, registrant, folder] = last((commands.completeDomainPurchase as Mock).mock.calls)!;
      expect(folder).toBe('/tmp/test-folder');
      expect(piId).toBe('pi_1');
      expect(domain).toBe('example.com');
      expect(registrant).toEqual({
        name: 'John Doe',
        phone: '+1 555 123 4567',
        address1: '123 Main St',
        country: 'US',
      });

      expect(defaultOptions.onSuccess).toHaveBeenCalledWith('example.com', null);
      // No lazy PaymentIntent creation when user never clicked "Change".
      expect(commands.initiateDomainPurchase).not.toHaveBeenCalled();
      // The server fetches billing from Stripe; widget never asks seta for it.
      expect(commands.getPaymentMethodBilling).not.toHaveBeenCalled();
    });

    it('legacy succeeded status also proceeds to /register (transitional rollout)', async () => {
      (commands.chargeSavedForDomain as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          status: 'succeeded',
          payment_intent_id: 'pi_legacy',
          client_secret: 'pi_legacy_secret',
          price_cents: 2199,
        },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-stored-card')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(commands.completeDomainPurchase).toHaveBeenCalled();
      });
      const [piId] = last((commands.completeDomainPurchase as Mock).mock.calls)!;
      expect(piId).toBe('pi_legacy');
      expect(commands.getPaymentMethodBilling).not.toHaveBeenCalled();
    });

    it('requires_action triggers handleNextAction, then proceeds to /register', async () => {
      (commands.chargeSavedForDomain as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          status: 'requires_action',
          payment_intent_id: 'pi_2',
          client_secret: 'pi_2_secret',
          price_cents: 2199,
        },
      });
      mockStripe.handleNextAction.mockResolvedValue({
        paymentIntent: { id: 'pi_2', status: 'requires_capture' },
      });
      (commands.completeDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: { status: 'success', domain: 'example.com', save_error: null },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-stored-card')).toBeTruthy();
      });

      fillRegistrantForm(container);
      (container.querySelector('.moss-payment-submit') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(mockStripe.handleNextAction).toHaveBeenCalledWith({ clientSecret: 'pi_2_secret' });
      });

      await vi.waitFor(() => {
        expect(commands.completeDomainPurchase).toHaveBeenCalled();
      });

      const [piId, , registrant] = last((commands.completeDomainPurchase as Mock).mock.calls)!;
      expect(piId).toBe('pi_2');
      expect(registrant).toEqual({
        name: 'John Doe',
        phone: '+1 555 123 4567',
        address1: '123 Main St',
        country: 'US',
      });
      // /register fetches billing server-side; widget does not.
      expect(commands.getPaymentMethodBilling).not.toHaveBeenCalled();
    });
  });

  // ── Change button reentrancy ─────────────────────────────────────

  describe('Change card button', () => {
    beforeEach(() => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({
        status: 'ok',
        data: { id: 'pm_1', last4: '4242', exp_month: 12, exp_year: 2030, brand: 'Visa' },
      });
    });

    it('double-clicking Change only creates one PaymentIntent', async () => {
      let resolveIntent!: (v: unknown) => void;
      const pending = new Promise((r) => {
        resolveIntent = r;
      });
      (commands.initiateDomainPurchase as Mock).mockReturnValue(pending);

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-change-card')).toBeTruthy();
      });

      const changeBtn = container.querySelector('.moss-change-card') as HTMLButtonElement;
      changeBtn.click();
      changeBtn.click();
      changeBtn.click();

      resolveIntent({
        status: 'ok',
        data: {
          id: 'pi_change',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_change_secret',
        },
      });

      await vi.waitFor(() => {
        expect(container.querySelector('#payment-element')).toBeTruthy();
      });

      expect(commands.initiateDomainPurchase).toHaveBeenCalledTimes(1);
    });

    it('does not show "Processing..." on submit button after swap completes', async () => {
      // The bug fired AFTER createPaymentIntent resolved: the click handler
      // called render() while it had set isProcessing=true as a re-entrancy
      // guard, painting the submit as "Processing..." even though no charge
      // was in flight. We wait for #payment-element (the post-await render
      // that produces the new-card form) before asserting.
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'ok',
        data: {
          id: 'pi_change',
          domain: 'example.com',
          amount: 12.99,
          currency: 'USD',
          stripe_client_secret: 'pi_change_secret',
        },
      });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-change-card')).toBeTruthy();
      });

      (container.querySelector('.moss-change-card') as HTMLButtonElement).click();

      await vi.waitFor(() => {
        expect(container.querySelector('#payment-element')).toBeTruthy();
      });

      const submit = container.querySelector('.moss-payment-submit') as HTMLButtonElement;
      expect(submit.textContent?.trim()).not.toBe('Processing...');
      expect(submit.disabled).toBe(false);
    });
  });

  // ── Error during init ────────────────────────────────────────────

  describe('Error handling', () => {
    it('displays error when initiateDomainPurchase fails', async () => {
      (commands.isStripeConfigured as Mock).mockResolvedValue(true);
      (commands.getStripePublishableKey as Mock).mockResolvedValue({
        status: 'ok',
        data: 'pk_test_123',
      });
      (commands.initiateDomainPurchase as Mock).mockResolvedValue({
        status: 'error',
        error: 'Failed to create payment intent',
      });
      (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });

      widget = new DomainPaymentWidget(container, defaultOptions);

      await vi.waitFor(() => {
        expect(container.querySelector('.moss-payment-widget')).toBeTruthy();
      });

      await vi.waitFor(() => {
        expect(container.textContent).toContain('Failed to create payment intent');
      });
    });
  });
});

// ── Off-session consent disclosure ───────────────────────────────
// New-card flow must tell the user their card will be saved for renewal
// before Stripe's setup_future_usage attaches it to the customer.

describe('Off-session consent disclosure', () => {
  let container: HTMLElement;
  let widget: DomainPaymentWidget | null;
  let defaultOptions: PaymentWidgetOptions;

  beforeEach(() => {
    vi.clearAllMocks();
    container = document.createElement('div');
    document.body.appendChild(container);
    widget = null;
    defaultOptions = {
      domain: 'example.com',
      price: 21.99,
      currency: 'USD',
      verifiedEmail: 'user@example.com',
      countryHint: 'US',
      folderPath: '/tmp/test-folder',
      onSuccess: vi.fn(),
      onCancel: vi.fn(),
      onError: vi.fn(),
      onProcessing: vi.fn(),
    };
    (commands.isStripeConfigured as Mock).mockResolvedValue(true);
    (commands.getStripePublishableKey as Mock).mockResolvedValue({
      status: 'ok',
      data: 'pk_test_123',
    });
  });

  afterEach(() => {
    if (widget) {
      widget.destroy();
      widget = null;
    }
    document.body.removeChild(container);
  });

  it('shows the disclosure when the Payment Element is mounted (new-card path)', async () => {
    (commands.getStoredPaymentMethod as Mock).mockResolvedValue({ status: 'ok', data: null });
    (commands.initiateDomainPurchase as Mock).mockResolvedValue({
      status: 'ok',
      data: {
        id: 'pi_new',
        domain: 'example.com',
        amount: 21.99,
        currency: 'USD',
        stripe_client_secret: 'pi_new_secret',
      },
    });

    widget = new DomainPaymentWidget(container, defaultOptions);

    await vi.waitFor(() => {
      expect(container.querySelector('#payment-element')).toBeTruthy();
    });

    const disclosure = container.querySelector('.moss-payment-disclosure');
    expect(disclosure).toBeTruthy();
    expect(disclosure?.textContent).toMatch(/saved for future renewals/i);
  });

  it('hides the disclosure when a saved card is shown (saved-card path)', async () => {
    (commands.getStoredPaymentMethod as Mock).mockResolvedValue({
      status: 'ok',
      data: { id: 'pm_1', last4: '4242', exp_month: 12, exp_year: 2030, brand: 'Visa' },
    });

    widget = new DomainPaymentWidget(container, defaultOptions);

    await vi.waitFor(() => {
      expect(container.querySelector('.moss-stored-card')).toBeTruthy();
    });

    expect(container.querySelector('.moss-payment-disclosure')).toBeNull();
  });
});
