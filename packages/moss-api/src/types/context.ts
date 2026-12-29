/**
 * Hook context types - data provided to plugins during hook execution
 *
 * Note: Paths (project_path, moss_dir, output_dir) are NOT included here.
 * Plugins should use the filesystem APIs (readFile, writeFile, etc.)
 * and plugin storage APIs (readPluginFile, writePluginFile, etc.)
 * which automatically resolve paths from the internal context.
 */

import type { ProjectInfo } from "./plugin.js";
// `import type` is erased at compile time, so this does not create a runtime cycle.
import type { TriggerContext } from "../utils/messaging.js";

/**
 * Base context shared by all hooks
 *
 * Contains only business data - no paths.
 * Use readFile(), writeFile() for project files.
 * Use readPluginFile(), writePluginFile() for plugin storage.
 *
 * @category Hook contexts
 */
export interface BaseContext {
  project_info: ProjectInfo;
  config: Record<string, unknown>;
}

/**
 * Context for before_build hook (process capability)
 *
 * `trigger` is stamped by moss: the plugin reads it to declare task
 * intent via `startTask`, it does NOT guess it. Onboarding card → "onboarding_flow"
 * (drives the ambient hairline); every build/preview rebuild → "background".
 * Optional for backward compatibility; absent ⇒ treat as "background".
 *
 * `site_config` is the site's `.moss/config.toml` as a plain JSON object, so a
 * plugin can read tables it documents (for example `[map.layers.<name>]`).
 * It is read-only and `{}` when the site has no config file. Withheld: the
 * `[plugins]` table (your own settings arrive as `config`) and every key,
 * at any depth, whose name contains token, secret, password, passwd, api_key,
 * apikey, credential or private_key. Absent on moss versions before it was added.
 *
 * @category Hook contexts
 */
export interface ProcessContext extends BaseContext {
  trigger?: TriggerContext;
  site_config?: Record<string, unknown>;
}

/**
 * Context for the deploy hook (deployer plugins)
 *
 * @category Hook contexts
 */
export interface DeployContext extends BaseContext {
  /** The files to deploy, relative to `site_dir`. */
  site_files: string[];
  /**
   * Absolute path of a read-only directory holding exactly `site_files`,
   * made for this hook call and removed when it returns. Read the site here
   * (pass it as `executeBinary`'s `workingDir`, or to `tar -C`), not through
   * `readSiteFile`, whose tree the next build can advance mid-publish.
   * Set from moss 0.15.20: a plugin that reads it declares
   * `min_moss_version` "0.15.20", and should stop if it is missing rather
   * than fall back to the project folder.
   */
  site_dir?: string;
  /**
   * Absolute path beside `site_dir` to pass to git as `GIT_INDEX_FILE`, so
   * staging `site_dir` leaves the project's own index alone. Not created
   * until git writes it; removed with `site_dir`. Set from moss 0.15.20.
   */
  index_file?: string;
  /** Custom domain from .moss/config.toml [deployment] section (if configured) */
  domain?: string;
}

/**
 * Context for configure_domain hook (custom domain setup on deploy platform)
 *
 * Called after DNS records are configured via moss-oracle. Allows deploy plugins
 * to perform platform-specific domain setup (e.g., GitHub Pages CNAME configuration).
 *
 * This is NOT a separate capability - it's an optional hook on Deploy-capable plugins.
 *
 * ## Idempotency Contract
 *
 * The domain orchestrator calls this hook at multiple lifecycle points:
 * 1. After DNS records are configured (site may not be live yet)
 * 2. After the site is verified live via HTTP 200
 *
 * **Plugins MUST implement this hook as idempotent.** The plugin should:
 * - Check current platform state
 * - Do only the next needed step
 * - Return success as a no-op if already fully configured
 *
 * Example (GitHub Pages):
 * - Call 1: Sets CNAME file via API
 * - Call 2: Verifies CNAME is set, enforces HTTPS via API
 * - Call 3+: Both already done, returns success without changes
 *
 * @category Hook contexts
 */
export interface ConfigureDomainContext extends BaseContext {
  /** The custom domain being configured (e.g., "example.com") */
  domain: string;
  /** Deployment information from the last deploy */
  deployment: DeploymentInfo;
}

/**
 * Context for the optional `check_setup` hook (deploy plugins).
 *
 * Deliberately not a {@link BaseContext}: this runs on the Publish click,
 * before the build, so it carries no project scan — only where the folder is,
 * the plugin's resolved settings, and what the user just submitted.
 *
 * `action` is what makes the probe a conversation rather than a verdict. The
 * first call arrives without one; submitting a blocker's form calls the same
 * hook again with that blocker's `id` as `action` and the form's `values`,
 * and the plugin does the work and answers with the next state. Every call is
 * cold — re-derive the current step from durable state, never from memory.
 *
 * ```typescript
 * export async function check_setup(ctx: SetupContext): Promise<HookResult> {
 *   if (ctx.action === "start_daemon") await startDaemon();
 *   if (await daemonIsUp()) return { success: true, setup: { status: "ready" } };
 *   return {
 *     success: true,
 *     setup: {
 *       status: "blocked",
 *       blockers: [{
 *         id: "start_daemon",
 *         message:
 *           "The IPFS daemon isn't running. It keeps running after moss quits.",
 *         form: { fields: [], submit: "Start it" },
 *       }],
 *     },
 *   };
 * }
 * ```
 *
 * @category Hook contexts
 */
export interface SetupContext {
  /** Absolute path to the project folder about to be published */
  project_path: string;
  /** The plugin's resolved plain settings (declared defaults ∪ saved values) */
  settings: Record<string, unknown>;
  /** @deprecated The same map as {@link SetupContext.settings}, pre-contract name. */
  config: Record<string, unknown>;
  /** The id of the blocker whose form was submitted, absent on the first call */
  action?: string;
  /** The submitted form values riding with `action`; empty for a button */
  values?: Record<string, unknown>;
}

/**
 * One post of a copy, ready to post: plain text, with every address in it, in
 * order, for networks that mark links up.
 *
 * @category Copies
 */
export interface CopyPart {
  text: string;
  links: string[];
}

/** A picture for the channel to upload with a plain-text copy. @category Copies */
export interface CopyPicture {
  /** Absolute source address of the picture's bytes. */
  url: string;
  alt: string;
}

/** A copy's id and address on its network. @category Copies */
export interface CopyRef {
  id: string;
  url: string;
}

/**
 * One piece of a long article: a run of HTML, or a picture (absolute `url`) between runs.
 *
 * @category Copies
 */
export type ArticleBlock = { html: string } | { picture: { url: string; alt: string } };

/**
 * The one copy a channel's `publish_copy`, `update_copy`, `find_copy` or `delete_copy`
 * receives, already shaped to the limits its manifest declares
 * under `contributes.channel.syndication`.
 *
 * @category Copies
 */
export interface CopyJob {
  op: "publish" | "update" | "find" | "delete";
  channel: string;
  /** The same on every send of this post to this channel, on every computer. */
  idempotency_key: string;
  /**
   * The site the post lives on: `post.url` is built on `url` (absolute, no trailing slash); `name` falls back to its host.
   * `icon` is the absolute URL of the largest square raster of at least 256 px, present only when the site has its own icon.
   */
  site: { url: string; name: string; icon?: string };
  /** The original the copy points back to; `url` is absolute, `title` empty for an untitled post. */
  post: { url: string; source_path: string; title: string; lang?: string | null; date?: string | null; tags?: string[] };
  /** Payload fields may be absent for a lookup whose copy no longer fits. */
  form?: "short" | "thread" | "long" | "teaser";
  parts?: CopyPart[];
  /** Upload attachments for plain copies. Long articles own images in HTML, with no duplicate attachments. */
  pictures?: CopyPicture[];
  /** Included HTML image occurrences for long articles; attachment entries for other forms. */
  included_pictures?: number;
  /** Pictures omitted by the channel's image limit. */
  omitted_pictures?: number;

  teaser?: { title: string; description: string; url: string; cover?: string | null } | null;
  article?: {
    title: string;
    html: string;
    /** The page as written, in plain text: no title and no link back. */
    text?: string;
    description?: string | null;
    cover?: string | null;
    /**
     * `html` as an editor is given it, split at its pictures in reading order:
     * head elements, a leading h1 repeating the title and footnote back-links
     * removed, embeds as links, a heading over the notes. Formula pictures stay inline.
     */
    blocks?: ArticleBlock[];
  } | null;
  /** The copy already on the network (for an update or lookup), or the draft a hand-off left there. */
  previous?: (CopyRef & { parts?: CopyRef[] }) | null;
  /** The channel's resolved settings. */
  config: Record<string, unknown>;
}

/**
 * A copy hook's answer, in {@link HookResult.copy}: the copy's id and address;
 * or, with `success: false`, why the network refused; or a hand-off, a copy
 * the author posts by hand (`text` to paste at `open_url`) or a draft on the
 * network for the author to publish (empty `text`, the draft's `id`).
 *
 * `find_copy` answers the copy, a hand-off still waiting, or `absent: true`.
 * Any other answer, an empty one included, leaves whether the copy exists
 * unknown, and only `absent` lets moss send it again. `update_copy` may also
 * answer `absent: true`: moss forgets the copy, takes its link off the
 * page and turns the channel off for it. An edit the
 * network will not take (past its edit window or revision limit) is
 * `success: false` with `refused.cause: "locked"`, said only on the network's
 * explicit refusal; the copy then stays as posted.
 *
 * @category Copies
 */
export interface CopyOutcome {
  /** What the copy is edited by. An id equal to `url` says it can't be: moss leaves such a posted copy as it is. */
  id?: string;
  url?: string;
  /** A thread's later parts, in order. */
  parts?: CopyRef[];
  handoff?: { text: string; open_url?: string; id?: string };
  /**
   * `find_copy` only, beside `handoff`: the network was asked for the draft by the id in `previous`, and called it
   * a draft, neither published nor scheduled. For a copy in an `editor` form, moss calls `update_copy` only after
   * this answer, from a channel whose manifest declares `finds_drafts`, or where its `signals` can tell.
   */
  draft?: boolean;
  /** `find_copy` or `update_copy`: the network says there is no such copy. */
  absent?: boolean;
  /**
   * What the site should carry so the network can tie this copy back to it. moss
   * reads it on every build: `page_link` goes in the head of the copied page and
   * `site_file` is written under `.well-known/`. Only `site.standard.document`
   * (an `at:` href) and `.well-known/site.standard.publication` are accepted.
   */
  verify?: {
    page_link?: { rel: string; href: string };
    site_file?: { path: string; body: string };
  };
  /** `copy_account` only: the account the channel is signed in to, as an id that stays the same while it is that account. */
  account?: string;
  /** `copy_account` only: the account as a person knows it (`@ada`), for display; never compared. */
  name?: string;
  /**
   * `copy_account` only: a definite answer that the channel has no usable session or
   * credential (it was read and holds none, or the service refused authentication).
   * A read that failed, or is not available on this host, is `success: false` instead.
   */
  signed_out?: boolean;
  /** `copy_account` only: nobody is signed in, and a stored credential, such as an access token, sends the copies without a session. */
  no_session?: boolean;
  /** `cut`: the network's editor left out part of the text; its `cut` is about how many characters, from `EditorFillAnswer.cut`. */
  refused?: { cause: "auth" | "content" | "rate" | "network" | "locked" | "cut" | "unknown"; message?: string; cut?: number };
}

/**
 * What a channel's optional `copy_account` receives. It answers which account
 * the channel is signed in to, in {@link CopyOutcome.account}; moss keeps it
 * on each copy, and leaves a copy sent from another account alone.
 *
 * @category Copies
 */
export interface AccountQuery {
  channel: string;
  /** The channel's resolved settings. */
  config: Record<string, unknown>;
}

/**
 * Deployment result information
 *
 * @category Hook contexts
 */
export interface DeploymentInfo {
  method: string;
  url: string;
  deployed_at: string;
  metadata: Record<string, string>;
  /** DNS target for custom domain configuration */
  dns_target?: DnsTarget;
  /**
   * Every way to reach what was just published. moss keeps these in the
   * deployment record and lists them in the deploy tab whenever it is open,
   * so an address returned here outlives the toast that announced it.
   */
  addresses?: DeployAddress[];
}

/**
 * What one address IS, which decides how moss offers it.
 *
 * A kind moss does not recognise still renders — as a labelled row with its
 * value — so a plugin may name one outside this list.
 *
 * @category Hook contexts
 */
export type AddressKind = "cid" | "ipns" | "gateway" | "domain";

/**
 * One way to reach the published site.
 *
 * A publish usually produces several: the CID that names these exact bytes,
 * the IPNS name that will name the next ones too, the gateway URL that makes
 * either reachable from a browser.
 *
 * Give an address a `url` when it opens in a browser, a `value` when it is
 * also (or only) worth copying — moss shows both when both are given, a
 * copy button when only `value` is set, and an open link when only `url` is.
 *
 * @category Hook contexts
 */
export interface DeployAddress {
  kind: AddressKind | (string & {});
  /** Shown verbatim as the row's label, e.g. "IPFS CID". */
  label: string;
  /** Openable in a browser. */
  url?: string;
  /** The literal string to copy — beside `url`, or on its own. */
  value?: string;
  /** One line of context shown beside it, e.g. "Public gateway, may be slow". */
  note?: string;
}

/**
 * A single DNS record provided by deploy plugins
 *
 * @category Hook contexts
 */
export interface DnsRecord {
  /** Record type: "A", "AAAA", "CNAME", "TXT", etc. */
  record_type: string;
  /** Record name, relative to the connected domain: "@" for the domain itself, "www", etc. */
  name: string;
  /** Record value: IP address or hostname */
  value: string;
  /** Optional TTL in seconds */
  ttl?: number;
}

/**
 * DNS configuration provided by deploy plugins
 *
 * Plugins are responsible for generating the appropriate DNS records
 * for their platform, written for a whole domain such as `example.com`. For a
 * name inside one, such as `blog.example.com`, moss uses the target of the
 * `www` CNAME as the name's own and leaves the "@" rows out.
 *
 * @category Hook contexts
 */
export interface DnsTarget {
  /** List of DNS records to configure */
  records: DnsRecord[];
}
