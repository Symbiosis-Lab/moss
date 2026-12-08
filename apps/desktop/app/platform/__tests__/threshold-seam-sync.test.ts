// Pins preview/threshold/seam.ts's hand-declared wire twins to the desktop's
// generated bindings types: mutual assignability in both directions, checked
// by tsc on every run. If the Rust wire module changes shape, `pnpm run
// bindings` regenerates, and this file stops compiling until seam.ts follows.
// The command ports are checked where the desktop fills them (desktop-host.ts).

import { describe, test, expect } from 'vitest';
import type * as bindings from '../../bindings';
import type * as seam from "@symbiosis-lab/moss-ui/ui/preview/threshold/seam";
import type { GuardDecision } from '@symbiosis-lab/moss-ui/ui/host';

/** Exact mutual assignability, not mere overlap. */
type MutuallyAssignable<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;

// Each assertion fails tsc — not just this test at runtime — on any drift.
const rootClass: MutuallyAssignable<seam.RootClass, bindings.RootClass> = true;
const nestedRootInfo: MutuallyAssignable<seam.NestedRootInfo, bindings.NestedRootInfo> = true;
const nestedRootsReport: MutuallyAssignable<seam.NestedRootsReport, bindings.NestedRootsReport> =
  true;
const suggestedSite: MutuallyAssignable<seam.SuggestedSite, bindings.SuggestedSite> = true;
const thresholdPrompt: MutuallyAssignable<seam.ThresholdPrompt, bindings.ThresholdPrompt> = true;
const guardDecision: MutuallyAssignable<GuardDecision, bindings.GuardDecision> = true;

describe('seam.ts twins stay bit-identical to the generated bindings', () => {
  test('every wire type is mutually assignable (compile-time gate)', () => {
    expect([
      rootClass,
      nestedRootInfo,
      nestedRootsReport,
      suggestedSite,
      thresholdPrompt,
      guardDecision,
    ]).toEqual([true, true, true, true, true, true]);
  });
});
