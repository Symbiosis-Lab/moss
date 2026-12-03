/**
 * Tests for the email channel-icon toggle state module.
 *
 * There is no `send_email: true|false`
 * frontmatter — the channel icon in the editor titlebar IS the per-publish
 * toggle. Clicking the icon flips an in-memory boolean per article-id; on
 * publish, the deploy-handler reads that boolean to decide whether to open
 * the send modal or publish web-only.
 *
 * State is per-session (in-memory Map). Lost on app restart, by design —
 * keeps composer surface ephemeral and avoids drifting frontmatter.
 */

import { describe, it, expect, beforeEach } from "vitest";
import {
  getEmailIconState,
  hasEmailIconState,
  setEmailIconState,
  resetEmailIconState,
} from "../channel-icon-state";

describe("email channel icon toggle", () => {
  beforeEach(() => {
    // Reset module-level Map so tests don't bleed state into one another.
    resetEmailIconState();
  });

  it("returns false by default for an unknown article", () => {
    expect(getEmailIconState("post-1")).toBe(false);
  });

  it("round-trips set + get", () => {
    setEmailIconState("post-1", true);
    expect(getEmailIconState("post-1")).toBe(true);
    setEmailIconState("post-1", false);
    expect(getEmailIconState("post-1")).toBe(false);
  });

  it("is per-article (post-1 toggle does not affect post-2)", () => {
    setEmailIconState("post-1", true);
    expect(getEmailIconState("post-2")).toBe(false);
    expect(getEmailIconState("post-1")).toBe(true);
  });

  it("resetEmailIconState clears all entries (per-session semantics)", () => {
    setEmailIconState("post-1", true);
    setEmailIconState("post-2", true);
    resetEmailIconState();
    expect(getEmailIconState("post-1")).toBe(false);
    expect(getEmailIconState("post-2")).toBe(false);
  });

  it("getEmailIconState returns false but hasEmailIconState differentiates touched-vs-never-touched", () => {
    // Never-touched article: both predicates report "not armed" / "not seen".
    // Consumer (deploy-handler) MUST NOT override the flyout checkbox here —
    // doing so would disarm the moss-hosted email opt-in path.
    expect(getEmailIconState("untouched-post")).toBe(false);
    expect(hasEmailIconState("untouched-post")).toBe(false);

    // Explicitly disarmed: user clicked the icon off. The override SHOULD
    // apply here — icon is the source of truth once touched.
    setEmailIconState("disarmed-post", false);
    expect(getEmailIconState("disarmed-post")).toBe(false);
    expect(hasEmailIconState("disarmed-post")).toBe(true);

    // Explicitly armed: trivially distinguished by getEmailIconState alone,
    // but hasEmailIconState should also flag it as touched.
    setEmailIconState("armed-post", true);
    expect(getEmailIconState("armed-post")).toBe(true);
    expect(hasEmailIconState("armed-post")).toBe(true);

    // resetEmailIconState clears the touched bit too.
    resetEmailIconState();
    expect(hasEmailIconState("disarmed-post")).toBe(false);
    expect(hasEmailIconState("armed-post")).toBe(false);
  });
});
