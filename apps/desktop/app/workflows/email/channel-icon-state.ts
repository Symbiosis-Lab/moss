/**
 * Per-article in-memory state for the email channel icon toggle.
 *
 * Per the v1 newsletter design: there is NO `send_email` frontmatter
 * field. The email-channel icon in the editor titlebar is itself the per-publish
 * toggle. Clicking the icon flips a boolean stored here, keyed by article id.
 * The deploy-handler consults this map at publish time to decide whether to
 * open the send modal (icon armed) or publish web-only (icon disarmed).
 *
 * In-memory by design — state resets on app restart. The icon is a composer
 * surface, not a persisted document property; persisting it would either
 * surprise the user ("why is this still armed days later?") or leak into
 * frontmatter where it has no semantic home.
 *
 * Article id convention follows the rest of the email pipeline: the
 * relative file path/slug as used by `emailSendArticle` and `getArticleEmailDefaults`.
 */

const armed: Map<string, boolean> = new Map();

/**
 * Read whether the email channel is currently armed for `articleId`. Returns
 * `false` for any article we've never seen (the safe default — publish
 * proceeds web-only when the user hasn't explicitly opted in).
 */
export function getEmailIconState(articleId: string): boolean {
  return armed.get(articleId) === true;
}

/**
 * Has this article ever been touched via `setEmailIconState`? Lets consumers
 * (e.g. the flyout-override path in deploy-handler) distinguish "icon
 * explicitly disarmed by user" (`getEmailIconState === false`,
 * `hasEmailIconState === true`) from "user never interacted with the icon"
 * (`getEmailIconState === false`, `hasEmailIconState === false`).
 *
 * Without this distinction, an unconditional override of the flyout's
 * checkbox-derived value disarms the moss-hosted email path for users who
 * opted in via the flyout checkbox but never touched the titlebar icon.
 */
export function hasEmailIconState(articleId: string): boolean {
  return armed.has(articleId);
}

/**
 * Set the armed/disarmed state for `articleId`. Pass `false` to clear without
 * losing the per-article entry; tests rely on the round-trip. Use
 * `resetEmailIconState()` to drop the whole map.
 */
export function setEmailIconState(articleId: string, value: boolean): void {
  armed.set(articleId, value);
}

/**
 * Drop every entry. Intended for tests and for "session reset" hooks (e.g. on
 * folder switch the next session starts disarmed — matches the per-session
 * spec).
 */
export function resetEmailIconState(): void {
  armed.clear();
}
