import { describe, it, expect } from 'vitest';
import {
  initialState,
  selectForPurchase,
  emailVerified,
  cancelCheckout,
  paymentSucceeded,
  paymentFailed,
  propagationComplete,
  dismissError,
  retryCheckout,
  switchToOwnedDomain,
  showsInfoGrid,
  showsCheckoutView,
  type DomainFlowState,
} from '../domain-flow-state';

describe('DomainFlowState', () => {
  // ── initialState ──────────────────────────────────────────────────

  describe('initialState', () => {
    it('returns empty when config is null', () => {
      expect(initialState(null)).toEqual({ phase: 'empty' });
    });

    it('returns empty when config has no domain', () => {
      expect(
        initialState({ domain: null, dnsConfigured: false, dnsConfiguredAt: null, dnsTarget: null }),
      ).toEqual({ phase: 'empty' });
    });

    it('returns active when domain has DNS configured', () => {
      expect(
        initialState({
          domain: 'example.com',
          dnsConfigured: true,
          dnsConfiguredAt: '2024-01-01',
          dnsTarget: 'target.example.com',
        }),
      ).toEqual({ phase: 'active', domain: 'example.com' });
    });

    it('returns propagating when DNS is configured but not yet resolved', () => {
      expect(
        initialState({
          domain: 'example.com',
          dnsConfigured: false,
          dnsConfiguredAt: '2024-01-01',
          dnsTarget: 'target.example.com',
        }),
      ).toEqual({ phase: 'propagating', domain: 'example.com' });
    });

    it('returns active when domain exists but no DNS target (Issue state)', () => {
      expect(
        initialState({
          domain: 'example.com',
          dnsConfigured: false,
          dnsConfiguredAt: null,
          dnsTarget: null,
        }),
      ).toEqual({ phase: 'active', domain: 'example.com' });
    });
  });

  // ── selectForPurchase ─────────────────────────────────────────────

  describe('selectForPurchase', () => {
    it('goes to checkout when email is verified', () => {
      const result = selectForPurchase(
        { phase: 'searching', query: 'myblog' },
        'myblog.com',
        12.99,
        true,
      );
      expect(result).toEqual({ phase: 'checkout', domain: 'myblog.com', price: 12.99 });
    });

    it('goes to email-gate when email is NOT verified', () => {
      const result = selectForPurchase(
        { phase: 'searching', query: 'myblog' },
        'myblog.com',
        12.99,
        false,
      );
      expect(result).toEqual({ phase: 'email-gate', domain: 'myblog.com', price: 12.99 });
    });

    it('works from empty and active states (user searched from these)', () => {
      expect(selectForPurchase({ phase: 'empty' }, 'a.com', 10, true))
        .toEqual({ phase: 'checkout', domain: 'a.com', price: 10 });
      expect(selectForPurchase({ phase: 'active', domain: 'old.com' }, 'a.com', 10, true))
        .toEqual({ phase: 'checkout', domain: 'a.com', price: 10 });
    });

    it('re-targets the gate when a different domain is picked mid-email-gate', () => {
      // The domain combo stays live while the inline verify widget occupies
      // the purchase slot; the gate must follow the newest selection or a
      // later emailVerified() enters checkout carrying the FIRST domain.
      const result = selectForPurchase(
        { phase: 'email-gate', domain: 'first.com', price: 10 },
        'second.com',
        20,
        false,
      );
      expect(result).toEqual({ phase: 'email-gate', domain: 'second.com', price: 20 });
    });

    it('no-ops from checkout, propagating, and error states', () => {
      const states: DomainFlowState[] = [
        { phase: 'checkout', domain: 'x.com', price: 5 },
        { phase: 'propagating', domain: 'z.com' },
        { phase: 'error', domain: 'e.com', price: 5, message: 'fail' },
      ];
      for (const state of states) {
        expect(selectForPurchase(state, 'myblog.com', 12.99, true)).toBe(state);
      }
    });
  });

  // ── emailVerified ─────────────────────────────────────────────────

  describe('emailVerified', () => {
    it('transitions email-gate to checkout preserving domain and price', () => {
      const result = emailVerified({ phase: 'email-gate', domain: 'a.com', price: 9.99 });
      expect(result).toEqual({ phase: 'checkout', domain: 'a.com', price: 9.99 });
    });

    it('is no-op when not in email-gate', () => {
      const state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 9.99 };
      expect(emailVerified(state)).toBe(state);
    });
  });

  // ── cancelCheckout ────────────────────────────────────────────────

  describe('cancelCheckout', () => {
    it('returns empty from checkout when no active domain', () => {
      expect(
        cancelCheckout({ phase: 'checkout', domain: 'a.com', price: 12 }, null),
      ).toEqual({ phase: 'empty' });
    });

    it('returns active from checkout when active domain exists', () => {
      expect(
        cancelCheckout({ phase: 'checkout', domain: 'a.com', price: 12 }, 'old.com'),
      ).toEqual({ phase: 'active', domain: 'old.com' });
    });

    it('returns empty from email-gate when no active domain', () => {
      expect(
        cancelCheckout({ phase: 'email-gate', domain: 'a.com', price: 12 }, null),
      ).toEqual({ phase: 'empty' });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'searching', query: 'x' };
      expect(cancelCheckout(state, null)).toBe(state);
    });
  });

  // ── paymentSucceeded ──────────────────────────────────────────────

  describe('paymentSucceeded', () => {
    it('transitions checkout to propagating', () => {
      const result = paymentSucceeded({ phase: 'checkout', domain: 'a.com', price: 12 });
      expect(result).toEqual({ phase: 'propagating', domain: 'a.com' });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'searching', query: 'x' };
      expect(paymentSucceeded(state)).toBe(state);
    });
  });

  // ── paymentFailed ─────────────────────────────────────────────────

  describe('paymentFailed', () => {
    it('transitions checkout to error with message and preserves price', () => {
      const result = paymentFailed(
        { phase: 'checkout', domain: 'a.com', price: 12 },
        'Card declined',
      );
      expect(result).toEqual({
        phase: 'error',
        domain: 'a.com',
        price: 12,
        message: 'Card declined',
        refunded: undefined,
      });
    });

    it('includes refund status when provided', () => {
      const result = paymentFailed(
        { phase: 'checkout', domain: 'a.com', price: 12 },
        'Registration failed',
        true,
      );
      expect(result).toEqual({
        phase: 'error',
        domain: 'a.com',
        price: 12,
        message: 'Registration failed',
        refunded: true,
      });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'empty' };
      expect(paymentFailed(state, 'fail')).toBe(state);
    });
  });

  // ── propagationComplete ───────────────────────────────────────────

  describe('propagationComplete', () => {
    it('transitions propagating to active', () => {
      const result = propagationComplete({ phase: 'propagating', domain: 'a.com' });
      expect(result).toEqual({ phase: 'active', domain: 'a.com' });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'active', domain: 'a.com' };
      expect(propagationComplete(state)).toBe(state);
    });
  });

  // ── dismissError ──────────────────────────────────────────────────

  describe('dismissError', () => {
    it('returns empty when no active domain', () => {
      expect(
        dismissError({ phase: 'error', domain: 'a.com', price: 12, message: 'fail' }, null),
      ).toEqual({ phase: 'empty' });
    });

    it('returns active when active domain exists', () => {
      expect(
        dismissError({ phase: 'error', domain: 'a.com', price: 12, message: 'fail' }, 'old.com'),
      ).toEqual({ phase: 'active', domain: 'old.com' });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 12 };
      expect(dismissError(state, null)).toBe(state);
    });
  });

  // ── retryCheckout ───────────────────────────────────────────────────

  describe('retryCheckout', () => {
    it('transitions error back to checkout preserving domain and price', () => {
      const result = retryCheckout({ phase: 'error', domain: 'a.com', price: 12, message: 'fail' });
      expect(result).toEqual({ phase: 'checkout', domain: 'a.com', price: 12 });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 12 };
      expect(retryCheckout(state)).toBe(state);
    });
  });

  // ── switchToOwnedDomain ────────────────────────────────────────────

  describe('switchToOwnedDomain', () => {
    it('transitions from searching to active with the owned domain', () => {
      const result = switchToOwnedDomain({ phase: 'searching', query: 'myblog' }, 'myblog.com');
      expect(result).toEqual({ phase: 'active', domain: 'myblog.com' });
    });

    it('is no-op from other phases', () => {
      const state: DomainFlowState = { phase: 'empty' };
      expect(switchToOwnedDomain(state, 'myblog.com')).toBe(state);
    });
  });

  // ── showsInfoGrid / showsCheckoutView ─────────────────────────────

  describe('showsInfoGrid', () => {
    it('returns true for empty', () => {
      expect(showsInfoGrid({ phase: 'empty' })).toBe(true);
    });

    it('returns true for searching', () => {
      expect(showsInfoGrid({ phase: 'searching', query: 'x' })).toBe(true);
    });

    it('returns false for email-gate', () => {
      expect(showsInfoGrid({ phase: 'email-gate', domain: 'a.com', price: 12 })).toBe(false);
    });

    it('returns false for checkout', () => {
      expect(showsInfoGrid({ phase: 'checkout', domain: 'a.com', price: 12 })).toBe(false);
    });

    it('returns true for propagating', () => {
      expect(showsInfoGrid({ phase: 'propagating', domain: 'a.com' })).toBe(true);
    });

    it('returns true for active', () => {
      expect(showsInfoGrid({ phase: 'active', domain: 'a.com' })).toBe(true);
    });

    it('returns true for error', () => {
      expect(showsInfoGrid({ phase: 'error', domain: 'a.com', price: 12, message: 'fail' })).toBe(true);
    });
  });

  describe('showsCheckoutView', () => {
    it('returns true for checkout', () => {
      expect(showsCheckoutView({ phase: 'checkout', domain: 'a.com', price: 12 })).toBe(true);
    });

    it('returns true for email-gate', () => {
      expect(showsCheckoutView({ phase: 'email-gate', domain: 'a.com', price: 12 })).toBe(true);
    });

    it('returns false for other phases', () => {
      expect(showsCheckoutView({ phase: 'empty' })).toBe(false);
      expect(showsCheckoutView({ phase: 'searching', query: 'x' })).toBe(false);
      expect(showsCheckoutView({ phase: 'active', domain: 'a.com' })).toBe(false);
    });
  });

  // ── Full flow integration ─────────────────────────────────────────

  describe('full flow: empty -> checkout -> propagating -> active', () => {
    it('walks through the happy path', () => {
      let state: DomainFlowState = { phase: 'empty' };

      // 1. Select available domain (verified user) — combo manages search internally
      state = selectForPurchase(state, 'myblog.com', 12.99, true);
      expect(state.phase).toBe('checkout');
      expect(showsInfoGrid(state)).toBe(false);
      expect(showsCheckoutView(state)).toBe(true);

      // 3. Payment succeeds
      state = paymentSucceeded(state);
      expect(state.phase).toBe('propagating');
      expect(showsInfoGrid(state)).toBe(true);

      // 4. Propagation completes
      state = propagationComplete(state);
      expect(state).toEqual({ phase: 'active', domain: 'myblog.com' });
    });
  });

  describe('full flow: empty -> email-gate -> checkout -> active', () => {
    it('walks through the unverified user path', () => {
      let state: DomainFlowState = { phase: 'empty' };

      // 1. Select available domain (unverified user) — combo manages search internally
      state = selectForPurchase(state, 'myblog.com', 12.99, false);
      expect(state.phase).toBe('email-gate');
      expect(showsInfoGrid(state)).toBe(false);

      // 3. Email verified
      state = emailVerified(state);
      expect(state.phase).toBe('checkout');
      expect(showsCheckoutView(state)).toBe(true);

      // 4. Payment succeeds
      state = paymentSucceeded(state);
      expect(state.phase).toBe('propagating');

      // 5. Propagation completes
      state = propagationComplete(state);
      expect(state).toEqual({ phase: 'active', domain: 'myblog.com' });
    });
  });

  describe('cancel paths', () => {
    it('cancel from checkout returns to empty', () => {
      let state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 12 };
      state = cancelCheckout(state, null);
      expect(state).toEqual({ phase: 'empty' });
    });

    it('cancel from checkout returns to previous active domain', () => {
      let state: DomainFlowState = { phase: 'checkout', domain: 'new.com', price: 12 };
      state = cancelCheckout(state, 'old.com');
      expect(state).toEqual({ phase: 'active', domain: 'old.com' });
    });

    it('cancel from email-gate returns to empty', () => {
      let state: DomainFlowState = { phase: 'email-gate', domain: 'a.com', price: 12 };
      state = cancelCheckout(state, null);
      expect(state).toEqual({ phase: 'empty' });
    });
  });

  describe('error flow', () => {
    it('checkout -> error -> dismiss -> empty', () => {
      let state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 12 };
      state = paymentFailed(state, 'Card declined');
      expect(state.phase).toBe('error');
      state = dismissError(state, null);
      expect(state).toEqual({ phase: 'empty' });
    });

    it('checkout -> error with refund -> dismiss -> active', () => {
      let state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 12 };
      state = paymentFailed(state, 'Registration failed', true);
      expect(state.phase).toBe('error');
      if (state.phase === 'error') {
        expect(state.refunded).toBe(true);
      }
      state = dismissError(state, 'old.com');
      expect(state).toEqual({ phase: 'active', domain: 'old.com' });
    });

    it('checkout -> error -> retry -> checkout (preserves domain and price)', () => {
      let state: DomainFlowState = { phase: 'checkout', domain: 'a.com', price: 12 };
      state = paymentFailed(state, 'Card declined');
      expect(state.phase).toBe('error');
      state = retryCheckout(state);
      expect(state).toEqual({ phase: 'checkout', domain: 'a.com', price: 12 });
    });
  });
});
