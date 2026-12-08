/**
 * Domain Flow State Machine
 *
 * Manages the state transitions for the domain search & purchase flow
 * in the Overview settings section.
 *
 * State machine:
 *   Empty -> Searching -> [EmailGate] -> Checkout -> Propagating -> Active
 *
 * No "Selected" intermediate state -- clicking an available domain goes
 * directly to checkout (or email gate if unverified).
 */

export type DomainFlowState =
  | { phase: 'empty' }
  | { phase: 'searching'; query: string }
  | { phase: 'email-gate'; domain: string; price: number }
  | { phase: 'checkout'; domain: string; price: number }
  | { phase: 'propagating'; domain: string }
  | { phase: 'active'; domain: string }
  | { phase: 'error'; domain: string; price: number; message: string; refunded?: boolean };

export type DomainFlowPhase = DomainFlowState['phase'];

/**
 * Determine the initial state from the current domain deployment config.
 * The parameter shape matches DomainDeploymentConfig from bindings.ts:
 *   dns_configured is optional (boolean | undefined)
 *   dns_target can be any truthy object (DnsTarget) or null
 */
export function initialState(config: {
  domain: string | null;
  dnsConfigured?: boolean;
  dnsConfiguredAt: string | null;
  dnsTarget: unknown;
} | null): DomainFlowState {
  if (!config || !config.domain) {
    return { phase: 'empty' };
  }

  if (config.dnsConfigured) {
    return { phase: 'active', domain: config.domain };
  }

  if (config.dnsConfiguredAt && config.dnsTarget) {
    return { phase: 'propagating', domain: config.domain };
  }

  // Domain configured but DNS not set up -- treat as active (Issue state
  // is handled by the status badge, not the flow state)
  return { phase: 'active', domain: config.domain };
}

/**
 * Transition: user clicks an available domain in the dropdown.
 * Goes to email-gate if unverified, checkout if verified.
 */
export function selectForPurchase(
  current: DomainFlowState,
  domain: string,
  price: number,
  emailVerified: boolean,
): DomainFlowState {
  // Valid from searching, empty, or active (user can search from any of
  // these). Also valid from email-gate: the domain combo stays live while
  // the inline verify widget occupies the purchase slot, so the user can
  // pick a different domain mid-gate — the gate must follow the new
  // selection or a later emailVerified() re-enters checkout carrying the
  // FIRST domain's {domain, price}. From checkout onward it stays a no-op
  // (the payment widget owns the slot).
  if (
    current.phase !== 'searching' &&
    current.phase !== 'empty' &&
    current.phase !== 'active' &&
    current.phase !== 'email-gate'
  ) {
    return current;
  }
  if (!emailVerified) {
    return { phase: 'email-gate', domain, price };
  }
  return { phase: 'checkout', domain, price };
}

/**
 * Transition: email verification completed during email-gate.
 * Moves from email-gate to checkout.
 */
export function emailVerified(current: DomainFlowState): DomainFlowState {
  if (current.phase === 'email-gate') {
    return { phase: 'checkout', domain: current.domain, price: current.price };
  }
  return current;
}

/**
 * Transition: user cancels checkout or email-gate.
 * Returns to empty or active depending on whether a domain was previously active.
 */
export function cancelCheckout(current: DomainFlowState, activeDomain: string | null): DomainFlowState {
  if (current.phase === 'checkout' || current.phase === 'email-gate') {
    return activeDomain
      ? { phase: 'active', domain: activeDomain }
      : { phase: 'empty' };
  }
  return current;
}

/**
 * Transition: payment succeeded, domain is being set up.
 */
export function paymentSucceeded(current: DomainFlowState): DomainFlowState {
  if (current.phase === 'checkout') {
    return { phase: 'propagating', domain: current.domain };
  }
  return current;
}

/**
 * Transition: payment or registration failed.
 */
export function paymentFailed(
  current: DomainFlowState,
  message: string,
  refunded?: boolean,
): DomainFlowState {
  if (current.phase === 'checkout') {
    return { phase: 'error', domain: current.domain, price: current.price, message, refunded };
  }
  return current;
}

/**
 * Transition: DNS propagation completed.
 */
export function propagationComplete(current: DomainFlowState): DomainFlowState {
  if (current.phase === 'propagating') {
    return { phase: 'active', domain: current.domain };
  }
  return current;
}

/**
 * Transition: user dismisses error state.
 */
export function dismissError(current: DomainFlowState, activeDomain: string | null): DomainFlowState {
  if (current.phase === 'error') {
    return activeDomain
      ? { phase: 'active', domain: activeDomain }
      : { phase: 'empty' };
  }
  return current;
}

/**
 * Transition: user retries checkout from an error state.
 * Goes back to checkout using the domain and price from the failed attempt.
 */
export function retryCheckout(current: DomainFlowState): DomainFlowState {
  if (current.phase === 'error') {
    return { phase: 'checkout', domain: current.domain, price: current.price };
  }
  return current;
}

/**
 * Transition: user clicks an owned domain during search.
 * Moves directly from searching to active.
 */
export function switchToOwnedDomain(current: DomainFlowState, domain: string): DomainFlowState {
  if (current.phase === 'searching') {
    return { phase: 'active', domain };
  }
  return current;
}

/**
 * Check whether the info grid (Location, Account rows) should be visible.
 * Grid is hidden during checkout and email-gate phases.
 */
export function showsInfoGrid(state: DomainFlowState): boolean {
  return state.phase !== 'checkout' && state.phase !== 'email-gate';
}

/**
 * Check whether the checkout/email-gate view should be visible.
 */
export function showsCheckoutView(state: DomainFlowState): boolean {
  return state.phase === 'checkout' || state.phase === 'email-gate';
}

/**
 * Check whether the flow is in an active checkout or email-gate phase.
 * Use this predicate wherever code needs to know "are we mid-purchase?" —
 * keeps the phase set in one place.
 */
export function isInCheckout(state: DomainFlowState): boolean {
  return state.phase === 'checkout' || state.phase === 'email-gate';
}
