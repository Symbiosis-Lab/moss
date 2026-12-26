/**
 * Composer context — everything the email composer surface needs to render
 * (FROM/TO, subject/preview/body, scope, URLs), gathered from the article id +
 * the just-deployed URL via existing commands.
 *
 * Shared module: the action-panel composer surface gathers + renders it; the
 * publish's receipt and the email chip count a post's readers with
 * `postAudience`, the composer's own rule, so all three say one number.
 */

import { showAck } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { followSend } from "../../editor/email-send-follow";
import { formatSendSummary } from "./audience-display";
import { commands, type EmailAudience, type Subscriber } from "../../bindings";
import { info } from "@symbiosis-lab/moss-ui/ui/log";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { countDeliverable } from "./audience-display";

export interface ComposerContext {
  projectPath: string;
  articleId: string;
  fromName: string;
  accountEmail: string;
  /**
   * The local-part of the mosspub sending address: `{siteEmailLocalPart}@mosspub.com`.
   * Derived from the site id (Rust `email_local_part`). Falls back to
   * `"newsletter"` when no deployment exists yet so the composer always opens.
   */
  siteEmailLocalPart: string;
  audienceCount: number;
  /** Which subscribers the send targets ("en"/"zh"/...) or "" for all/single-lang. */
  audienceScope: string;
  /** The article's own path-derived scope — drives Rust FROM-name + recents. */
  articleScope: string;
  subject: string;
  preview: string;
  body: string;
  /** Addresses the saved draft leaves out of the send. */
  leftOut: string[];
  /** The post is for members only and the draft may still have text for members only. */
  mayHoldMembersText: boolean;
  siteBaseUrl: string;
  siteName: string;
  /**
   * The raw deliverable-eligible subscriber list used by the audience menu
   *. Populated by `gatherComposerContext`; defaults to [] on error.
   */
  subscribers: Subscriber[];
  /**
   * Named language sections for this site — drives human-readable scope names
   * in the TO pill and audience menu. Populated via
   * `emailSiteLangs`; defaults to [] when the command is unavailable.
   */
  emailAudiences: EmailAudience[];
  /**
   * Language audience entries for this site, from `emailSiteLangs()`. Used by the
   * TO row multi-group select. Defaults to [] on error; single-group
   * sites (length ≤ 1) render plain read-only text instead of a `<select>`.
   */
  siteLangs: EmailAudience[];
}

/** The site's declared language sections, or null when they cannot be read. */
export async function readSiteLangs(projectPath: string): Promise<EmailAudience[] | null> {
  try {
    const r = await commands.emailSiteLangs(projectPath);
    return r.status === "ok" ? r.data : null;
  } catch {
    return null;
  }
}

/**
 * The article's language section: its first folder when the site declares that
 * folder as a language (`emailSiteLangs`), else "" (every subscriber). A folder
 * whose name only looks like a language code, such as a newsletter in `td/`, is
 * not one. The list is the one every build writes, preview builds included,
 * and the site's subscribe forms file readers under it, so a section the list
 * lacks has no readers of its own. `siteLangs` null means the list could not be
 * read: the name pattern decides then, so a failed read never widens a send.
 */
export function deriveScopeFromPath(articlePath: string, siteLangs: readonly EmailAudience[] | null): string {
  const segments = articlePath.split("/").filter(Boolean);
  if (segments.length < 2) return "";
  const first = segments[0];
  if (siteLangs === null) return /^[a-z]{2,3}(-[A-Z]{2})?$/.test(first) ? first : "";
  return siteLangs.some((l) => l.scope !== "" && l.scope === first) ? first : "";
}

/**
 * The subscriber list as a send will find it. The service adds an imported
 * reader as `unverified`, and Send waits for those still uploading, so they
 * count from the start. Null when the list cannot be read.
 */
async function readersOfASend(folderPath: string): Promise<Subscriber[] | null> {
  // In this order: the list is refreshed before a reader stops counting as awaited.
  const waited = await commands.emailAwaitedReaders(folderPath);
  const subs = await commands.emailListSubscribers(folderPath);
  if (subs.status !== "ok") return null;
  const uploading = new Set(waited.status === "ok" ? waited.data : []);
  return subs.data.map((s) => (s.status === "queued" && uploading.has(s.email) ? { ...s, status: "unverified" } : s));
}

/**
 * Who one send of this post reaches: deliverable subscribers in its language
 * section (every subscriber outside one), from the local copy of the list;
 * null when the list cannot be read. `post` is the post's path in the folder;
 * null counts the whole list.
 */
export async function postAudience(folderPath: string, post: string | null): Promise<{ count: number; scope: string } | null> {
  try {
    const [subs, langs] = await Promise.all([readersOfASend(folderPath), readSiteLangs(folderPath)]);
    if (!subs) return null;
    const scope = post ? deriveScopeFromPath(post, langs) : "";
    return { count: countDeliverable(subs, scope).total, scope };
  } catch {
    return null;
  }
}

/** Upper bound on a pull: a publish click awaits it, and a slow network must not hold the publish. */
const SUBSCRIBER_PULL_TIMEOUT_MS = 4000;

/**
 * Best-effort pull of the server's subscriber list into the local copy, which
 * lags it (form sign-ups reach the server first). A pull that lands says so on
 * `EMAIL_SUBSCRIBERS_CHANGED`, which every count on screen repaints from.
 * Never throws; on a timeout or a failure the local copy stands.
 */
export async function pullSubscribers(folderPath: string): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const timeout = new Promise<null>((resolve) => {
      timer = setTimeout(() => resolve(null), SUBSCRIBER_PULL_TIMEOUT_MS);
    });
    // The announcement rides the sync itself, so a pull that lands after the
    // wait gave up still repaints every count.
    const sync = commands.emailSyncSubscribers(folderPath)
      .catch((e) => ({ status: "error" as const, error: e instanceof Error ? e.message : String(e) }))
      .then((r) => {
        if (r.status === "ok") eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
        else void info(`[subscribers] pull failed, using the local copy: ${r.error}`);
        return r;
      });
    if ((await Promise.race([sync, timeout])) === null) void info("[subscribers] pull timed out, using the local copy");
  } finally {
    if (timer !== undefined) clearTimeout(timer);
  }
}

/**
 * Gather the composer context. Best-effort — every piece falls back to a sane
 * default so the composer always opens. The draft is the source of
 * truth for subject/preview/body; it is seeded from the post defaults on first
 * open. The article markdown is never written.
 */
export async function gatherComposerContext(
  projectPath: string,
  articleId: string,
  deployedUrl: string,
): Promise<ComposerContext> {
  // Site name + base url, parsed from the deployed URL.
  let siteName = articleId.split("/")[0] || "site";
  let siteBaseUrl = deployedUrl;
  try {
    const u = new URL(deployedUrl);
    siteBaseUrl = `${u.protocol}//${u.host}`;
    const firstLabel = u.hostname.split(".")[0];
    if (firstLabel) siteName = firstLabel;
  } catch {
    /* keep fallbacks */
  }

  // Article email defaults: the From local part, and the subject and preview
  // used only if the draft below cannot be read. `articleId` IS the
  // project-relative source path, which get_article_email_defaults consumes
  // directly — no URL→source re-derivation.
  let seedSubject = "";
  let seedPreview = "";
  let siteEmailLocalPart = "newsletter";
  try {
    const defaults = await commands.getArticleEmailDefaults(projectPath, articleId);
    if (defaults.status === "ok") {
      seedSubject = defaults.data.title;
      seedPreview = defaults.data.preview;
      if (defaults.data.site_email_local_part) {
        siteEmailLocalPart = defaults.data.site_email_local_part;
      }
    }
  } catch {
    /* fallbacks */
  }

  // The draft is the source of truth — seed it on first open, else load it.
  let subject = seedSubject;
  let preview = seedPreview;
  let body = "";
  let leftOut: string[] = [];
  let mayHoldMembersText = false;
  try {
    const draftRes = await commands.emailDraftGetOrSeed(projectPath, articleId);
    if (draftRes.status === "ok") {
      subject = draftRes.data.subject;
      preview = draftRes.data.preview;
      body = draftRes.data.body;
      leftOut = draftRes.data.left_out ?? [];
      mayHoldMembersText = draftRes.data.may_hold_members_text;
    }
  } catch {
    /* fall back to the seed defaults */
  }

  // Writer identity for the FROM line.
  // Seed fromName from the site-id slug (siteEmailLocalPart) so the
  // editable "From" name defaults to the site's identity, not the URL hostname.
  // `siteName` is still available for URL-parsing purposes (siteBaseUrl).
  let fromName = siteEmailLocalPart;
  let accountEmail = "";
  try {
    const idRes = await commands.getIdentity();
    if (idRes.status === "ok" && idRes.data?.email) accountEmail = idRes.data.email;
  } catch {
    /* leave defaults */
  }

  // Named language sections — drives human-readable scope names in the TO pill
  // and audience menu. Also drives the multi-group select.
  // Gracefully degrades to [] when unavailable.
  const langs = await readSiteLangs(projectPath);
  const emailAudiences: EmailAudience[] = langs ?? [];
  const siteLangs: EmailAudience[] = langs ?? [];

  // Audience count + scope: deriveScopeFromPath is the authoritative SSOT for
  // this surface. emailGetSendMode is deprecated here — it was
  // overwriting the path-derived scope, causing stale send-mode state to shadow
  // the correct path-derived scope on every composer open.
  const articleScope = deriveScopeFromPath(articleId, langs);
  let audienceCount = 0;
  const audienceScope = articleScope;
  let subscribers: Subscriber[] = [];
  try {
    const readers = await readersOfASend(projectPath);
    if (readers) {
      subscribers = readers;
      // Count deliverable for the path-derived scope (empty = all subscribers).
      audienceCount = countDeliverable(subscribers, articleScope).total;
    }
  } catch {
    /* keep zeros */
  }

  return {
    projectPath,
    articleId,
    fromName,
    accountEmail,
    siteEmailLocalPart,
    audienceCount,
    audienceScope,
    articleScope,
    subject,
    preview,
    body,
    leftOut,
    mayHoldMembersText,
    siteBaseUrl,
    siteName,
    subscribers,
    emailAudiences,
    siteLangs,
  };
}

const resumed = new Set<string>();
/** The service has no record of the letter. Its other 404s are about the site or the route. */
const NO_SUCH_LETTER = /: 404 - not_found$/;

/**
 * Takes up the status line of letters an earlier run left sending, for those
 * held or with days still to go. Once per folder: a letter sent in this run has its line.
 */
export async function resumeSends(folder: string): Promise<void> {
  if (resumed.has(folder)) return;
  resumed.add(folder);
  const unfinished = await commands.emailUnfinishedSends(folder);
  if (unfinished.status !== "ok") return;
  await Promise.all(unfinished.data.map(async ({ send_id: sendId, audience }) => {
    const check = () => commands.emailSendProgress(folder, sendId);
    let now = await check();
    // The app often opens before the network is back.
    for (let wait = 15_000; now.status !== "ok"; wait = Math.min(wait * 2, 600_000)) {
      if (NO_SUCH_LETTER.test(now.error)) return;
      await new Promise((again) => setTimeout(again, wait));
      now = await check();
    }
    const held = Boolean(now.data.held_reason);
    if (!held && (now.data.state !== "sending" || (now.data.days_left ?? 0) < 2)) return;
    const { recipient_count: sent, audience_size: total, days_left: daysLeft } = now.data;
    followSend({
      sendId, check, sent, total: total ?? sent, daysLeft, held,
      onSent: (count) => showAck(formatSendSummary(count, audience, [], [], new Date()), { persistent: true }),
      onStopped: () => { /* the status line says so */ },
    });
  }));
}
