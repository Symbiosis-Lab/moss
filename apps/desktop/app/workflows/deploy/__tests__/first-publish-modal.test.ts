/**
 * FirstPublishModal tests — one morphing surface.
 *
 * The modal is no longer a wizard: it is a single form that grows through
 * `email → awaiting → site → publishing → live`. The highest-value tests here
 * are the MORPH INVARIANTS — that the email input is the same DOM node in
 * every phase, and that focus never escapes the modal container — because
 * those are what a future "just re-render it" refactor would silently break.
 *
 * Phase is read from `data-phase` on `.first-publish-form`.
 */

import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import {
  vi,
  describe,
  it,
  expect,
  beforeEach,
  afterEach,
  type Mock,
} from "vitest";

// Mock bindings
vi.mock("../../../bindings", () => ({
  commands: {
    linkEmailToIdentity: vi.fn().mockResolvedValue({
      status: "ok",
      data: {},
    }),
    requestEmailVerification: vi.fn().mockResolvedValue({
      status: "ok",
      data: null,
    }),
    checkEmailVerification: vi.fn().mockResolvedValue({
      status: "ok",
      data: { status: "pending", email: null },
    }),
    setupMossHost: vi.fn().mockResolvedValue({
      status: "ok",
      data: { kind: "registered", site_id: "test-site" },
    }),
    pushSite: vi.fn().mockResolvedValue({
      status: "ok",
      data: { status: "success", url: "https://test-site.mosspub.com", files_uploaded: 5, files_removed: 0 },
    }),
    getHostingEnvironment: vi.fn().mockResolvedValue({
      site_suffix: ".mosspub.com",
      host: "moss hosting",
      is_production: true,
      environment: "production",
      site_name: null,
      default_site_id: "some-folder",
    }),
    checkSiteIdAvailable: vi.fn().mockResolvedValue({
      status: "ok",
      data: true,
    }),
    getDeployConfig: vi.fn().mockResolvedValue({
      status: "ok",
      data: { domain: null, site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    }),
    // reconcileIdentityEmailIfNeeded replaces getIdentity in loadEnvironmentInfo.
    // Default: not_attempted (no linked email).
    reconcileIdentityEmailIfNeeded: vi.fn().mockResolvedValue({
      status: "ok",
      data: { identity: null, state: { kind: "not_attempted" } },
    }),
    setDeployTarget: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    getServerRows: vi.fn().mockResolvedValue({
      status: "ok",
      data: { server: { user: "deploy", host: "example.com", folder: "/var/www/html" }, address: "https://www.example.com/", key: "ssh-ed25519 AAAA my-blog" },
    }),
    saveServer: vi.fn(),
    saveServerAddress: vi.fn(),
    checkServer: vi.fn().mockResolvedValue({
      status: "ok",
      data: { steps: [{ kind: "write", passed: true, text: "", refusal: null }], trust: null, authorized_key: null },
    }),
  },
}));

// Mock invoke (for Tauri commands)
const mockInvoke = vi.fn();
vi.mock("../../../platform/invoke", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

// Mock Tauri event listener
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

// The push-success branch now hands off to showPublishReceipt (publish-receipt.ts)
// instead of the removed `live` phase / walked-away ack toast — mocked so tests
// can assert it was called without depending on that module's own DOM building.
// awaitReceiptArming: resolved immediately (the FIRST_PUBLISH_COMPLETE listener's arming chain races this module's own
// pushSite() await); these tests don't exercise deploy-handler.ts's registry,
// so there is nothing real to await.
vi.mock("../publish-receipt", () => ({
  showPublishReceipt: vi.fn(),
  awaitReceiptArming: vi.fn().mockResolvedValue(undefined),
}));

import { FirstPublishModal, routeFirstPublishPush } from "../first-publish-modal";
import { showPublishReceipt, awaitReceiptArming } from "../publish-receipt";
import { commands } from "../../../bindings";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { slugify, domainToSiteId, RESERVED_SITE_IDS } from "../site-id-setup";
import { RESEND_COOLDOWN_MS } from "@symbiosis-lab/moss-ui/ui/shared/ui/resend-control";

// ── Selectors ───────────────────────────────────────────────────────────────

const form = () => document.querySelector(".first-publish-form") as HTMLElement;
const phase = () => form()?.dataset.phase;
const emailInput = () => document.querySelector(".fp-email-input") as HTMLInputElement;
const primary = () => document.querySelector(".fp-primary") as HTMLButtonElement;
const slugInput = () => document.querySelector(".moss-inline-edit__input") as HTMLInputElement;
const notice = () => document.querySelector(".fp-notice") as HTMLElement;
const caption = () => document.querySelector(".fp-caption") as HTMLElement;
const seal = () => document.querySelector(".fp-seal") as HTMLElement;
const siteCaption = () => document.querySelector(".fp-site-caption") as HTMLElement;
/** Which status line the dot loader currently sits in, or null when stopped. */
const loaderSlot = () =>
  document.querySelector(".fp-loader")?.parentElement?.className ?? null;
const resendBtn = () => document.querySelector('[data-action="resend"]') as HTMLButtonElement;

const LINKED = {
  status: "ok",
  data: { identity: { pubkey: "abc", email: "user@example.com" }, state: { kind: "server_linked" } },
};

describe("FirstPublishModal", () => {
  let modal: FirstPublishModal;

  /** Open and wait for the reconcile to settle (CTA revealed). */
  async function openSettled(folder = "/path/to/my-blog"): Promise<void> {
    modal = new FirstPublishModal(folder);
    modal.open();
    await vi.waitFor(() => {
      expect(form().dataset.resolving).toBeUndefined();
    });
  }

  /**
   * Open with fake timers installed FIRST.
   *
   * The verification poller (3s) and the escalation beats are both scheduled
   * when the surface enters `awaiting`, so swapping the clock afterwards leaves
   * them running against the real one and nothing ever fires. Every test that
   * needs a poll tick, a beat, or the 30s resend cooldown must open this way —
   * otherwise it blocks on wall-clock seconds.
   */
  async function openSettledFake(folder = "/path/to/my-blog"): Promise<void> {
    vi.useFakeTimers();
    await openSettled(folder);
  }

  /** One 3s POLL_INTERVAL_MS tick, plus slack for the awaited round trip. */
  const POLL_TICK_MS = 3_100;

  /** Type an address and send the link; lands on `awaiting`. */
  async function sendLink(address = "test@example.com"): Promise<void> {
    emailInput().value = address;
    emailInput().dispatchEvent(new Event("input", { bubbles: true }));
    primary().click();
    await vi.waitFor(() => {
      expect(phase()).toBe("awaiting");
    });
  }

  beforeEach(() => {
    document.body.innerHTML = "";
    document.documentElement.lang = "en";
    vi.clearAllMocks();
    mockInvoke.mockReset();
    // Default: no domain, no linked email
    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: null, site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue({
      status: "ok",
      data: { identity: null, state: { kind: "not_attempted" } },
    });
    // `clearAllMocks` clears CALLS, not implementations — a test that stubbed
    // a rejection or a hanging promise would otherwise poison every later one.
    (commands.checkSiteIdAvailable as Mock).mockResolvedValue({ status: "ok", data: true });
    (commands.setupMossHost as Mock).mockResolvedValue({ status: "ok", data: "test-site" });
    (commands.requestEmailVerification as Mock).mockResolvedValue({ status: "ok", data: null });
    (commands.checkEmailVerification as Mock).mockResolvedValue({
      status: "ok",
      data: { status: "pending", email: null },
    });
    (commands.pushSite as Mock).mockResolvedValue({
      status: "ok",
      data: {
        status: "success",
        url: "https://test-site.mosspub.com",
        files_uploaded: 5,
        files_removed: 0,
      },
    });
    (commands.getHostingEnvironment as Mock).mockResolvedValue({
      site_suffix: ".mosspub.com",
      host: "moss hosting",
      is_production: true,
      environment: "production",
      site_name: null,
      default_site_id: "some-folder",
    });
  });

  afterEach(() => {
    setLocale("en");
    modal?.destroy();
    document.body.innerHTML = "";
    eventBus.clear();
    // Always restore real timers — ensures fake timers from one test
    // don't bleed into the next if an assertion fails before useRealTimers.
    vi.useRealTimers();
    // A test that holds awaitReceiptArming open (the race-condition test)
    // must not leave later tests' publishes parked forever.
    (awaitReceiptArming as Mock).mockResolvedValue(undefined);
  });

  // ---- Unit: domainToSiteId derivation ----

  describe("domainToSiteId", () => {
    it("strips the final TLD from a simple domain", () => {
      expect(domainToSiteId("mira-vale.example")).toBe("mira-vale");
    });

    it("strips only the final label from a multi-label domain", () => {
      // blog.example.com → blog-example (NOT blog)
      expect(domainToSiteId("blog.example.com")).toBe("blog-example");
    });

    it("strips only the final label from a two-part TLD", () => {
      // foo.co.uk → foo-co (the very last label ".uk" is stripped, ".co" stays)
      expect(domainToSiteId("foo.co.uk")).toBe("foo-co");
    });

    it("slugifies the result", () => {
      expect(domainToSiteId("My-Blog.com")).toBe("my-blog");
    });

    it("returns slugified input for a bare hostname with no dot", () => {
      expect(domainToSiteId("localdomain")).toBe("localdomain");
    });
  });

  // ---- Unit: slugify ----

  describe("slugify", () => {
    it("lowercases and replaces spaces with hyphens", () => {
      expect(slugify("My Cool Blog")).toBe("my-cool-blog");
    });

    it("collapses multiple hyphens", () => {
      expect(slugify("a--b---c")).toBe("a-b-c");
    });

    it("strips leading/trailing hyphens", () => {
      expect(slugify("-foo-")).toBe("foo");
    });

    it("caps at 63 chars and removes trailing hyphen after cap", () => {
      const long = "a".repeat(62) + "-foo";
      const result = slugify(long);
      expect(result.length).toBeLessThanOrEqual(63);
      expect(result.endsWith("-")).toBe(false);
    });
  });

  it("RESERVED_SITE_IDS is exported from site-id-setup", () => {
    expect(RESERVED_SITE_IDS).toBeInstanceOf(Set);
    expect(RESERVED_SITE_IDS.has("admin")).toBe(true);
    expect(RESERVED_SITE_IDS.has("moss")).toBe(true);
  });

  // ---- THE MORPH INVARIANTS ----
  // These are the tests that catch a future "just re-render it" regression.

  describe("morph invariants", () => {
    it("keeps the SAME email input node across email → awaiting → site", async () => {
      await openSettledFake("/path/to/test-site");
      const before = emailInput();

      await sendLink();
      expect(emailInput()).toBe(before);

      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "ok",
        data: { status: "verified", email: "test@example.com" },
      });
      await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
      expect(phase()).toBe("site");

      expect(emailInput()).toBe(before);
    });

    it("makes the email input readonly while awaiting — it is never removed", async () => {
      await openSettled("/path/to/test-site");
      expect(emailInput().readOnly).toBe(false);
      const before = emailInput();
      await sendLink();
      expect(document.body.contains(before)).toBe(true);
      expect(before.readOnly).toBe(true);
      expect(before.value).toBe("test@example.com");
    });

    it("does not show the subdomain field until the email is confirmed", async () => {
      await openSettled("/path/to/test-site");
      expect((document.querySelector(".fp-subdomain") as HTMLElement).hidden).toBe(true);
      await sendLink();
      expect((document.querySelector(".fp-subdomain") as HTMLElement).hidden).toBe(true);
    });

    it("reveals the subdomain field and moves focus to it after verification", async () => {
      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "ok",
        data: { status: "verified", email: "test@example.com" },
      });
      await openSettledFake("/path/to/test-site");
      await sendLink();

      await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
      expect(phase()).toBe("site");
      expect((document.querySelector(".fp-subdomain") as HTMLElement).hidden).toBe(false);
      expect(document.activeElement).toBe(slugInput());
    });

    it("keeps focus inside the modal container across every phase transition", async () => {
      // Driven by CLICKS, not Enter: on the click path focus sits on the CTA,
      // which `awaiting` and `live` remove. A removed focused element drops
      // focus to <body> — outside the container — where BaseModal's
      // keydown-scoped trap can no longer catch the next Tab.
      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "ok",
        data: { status: "verified", email: "test@example.com" },
      });
      await openSettledFake("/path/to/test-site");
      const container = form().closest(".moss-modal") as HTMLElement;

      emailInput().value = "test@example.com";
      emailInput().dispatchEvent(new Event("input", { bubbles: true }));
      primary().focus();
      primary().click();
      await vi.waitFor(() => expect(phase()).toBe("awaiting"));
      expect(container.contains(document.activeElement)).toBe(true);

      await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
      expect(phase()).toBe("site");
      expect(container.contains(document.activeElement)).toBe(true);

      primary().focus();
      primary().click();
      // Push success now closes the surface and hands off to the receipt —
      // there is no `live` phase left to keep focus inside; the invariant
      // this test guards ends at `site`.
      await vi.waitFor(() => expect(modal.isOpen()).toBe(false));
    });

    it("keeps the CTA FOCUSABLE while publishing", async () => {
      // Losing focus here drops it out of the container-scoped focus trap, with
      // Tab then walking the app underneath a modal that is still on screen.
      // `disabled` would do exactly that: the spec unfocuses
      // an element that becomes non-focusable while focused, and the Linux and
      // Windows shells focus a button on click.
      //
      // NOTE: jsdom does not implement unfocus-on-disable, so the activeElement
      // assertion below would pass even with the bug present. The load-bearing
      // assertion is `disabled === false`; the real behaviour is confirmed by
      // hand during visual verification.
      (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
      (commands.setupMossHost as Mock).mockReturnValue(new Promise(() => {}));
      await openSettled("/path/to/test-site");
      await vi.waitFor(() => expect(phase()).toBe("site"));
      const container = form().closest(".moss-modal") as HTMLElement;

      primary().focus();
      primary().click();
      await vi.waitFor(() => expect(phase()).toBe("publishing"));

      expect(primary().disabled).toBe(false);
      expect(primary().getAttribute("aria-disabled")).toBe("true");
      expect(container.contains(document.activeElement)).toBe(true);
    });

    it("freezes the subdomain field while publishing, without disabling it", async () => {
      // The form freezes in `publishing`; the field the registration runs
      // against must stop accepting input. Same constraint as the CTA above:
      // `aria-disabled` + `readonly`, never the `disabled` property, or focus
      // leaves the trap.
      (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
      (commands.setupMossHost as Mock).mockReturnValue(new Promise(() => {}));
      await openSettled("/path/to/test-site");
      await vi.waitFor(() => expect(phase()).toBe("site"));
      expect(slugInput().readOnly).toBe(false);
      expect(slugInput().getAttribute("aria-disabled")).toBeNull();

      primary().click();
      await vi.waitFor(() => expect(phase()).toBe("publishing"));

      expect(slugInput().readOnly).toBe(true);
      expect(slugInput().getAttribute("aria-disabled")).toBe("true");
      expect(slugInput().disabled).toBe(false);
    });

    it("gives the busy CTA a short label of its own, not the caption's sentence", async () => {
      // The caption's own string would be the same sentence twice, and wide
      // enough to grow the button mid-flight.
      (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
      (commands.setupMossHost as Mock).mockReturnValue(new Promise(() => {}));
      await openSettled("/path/to/test-site");
      await vi.waitFor(() => expect(phase()).toBe("site"));

      primary().click();
      await vi.waitFor(() => expect(phase()).toBe("publishing"));

      expect(primary().textContent).toBe("Publishing…");
      // The narration sits under the FIELD being registered, in the slot the
      // field's hint occupies the rest of the time — not on the address row's
      // status line three rows up, which is empty here.
      expect(siteCaption().textContent).toBe("Setting up your site…");
      expect(caption().textContent).toBe("");
      expect(primary().textContent).not.toBe(siteCaption().textContent);
      expect(loaderSlot()).toContain("fp-site-status");
    });

    it("states the confirmation ONCE — as the mark after the address, in no words at all", async () => {
      (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
      await openSettled("/path/to/test-site");
      await vi.waitFor(() => expect(phase()).toBe("site"));

      expect(emailInput().value).toBe("user@example.com");
      expect(seal().dataset.state).toBe("confirmed");
      // A "Confirmed." line under a check mark restates a glyph the user is
      // already looking at, and it sits exactly where the next instruction
      // should be. The status row collapses out entirely rather than blanking.
      expect(caption().textContent).toBe("");
      expect(caption().closest(".fp-status")!.hasAttribute("hidden")).toBe(true);
      // The mark trails the address; nothing precedes the input.
      expect(emailInput().previousElementSibling).toBeNull();
      expect(emailInput().nextElementSibling).toBe(seal());
    });

    it("flags an error notice on the root so the reason can read above the remedy", async () => {
      // The notice is a permanent aria-live region and never moves in the DOM;
      // the root flag is what CSS `order` keys off to put the reason for a
      // bounce above the advice and the button, instead of below both.
      await openSettled("/path/to/test-site");
      expect(form().dataset.notice).toBeUndefined();

      emailInput().value = "nope";
      emailInput().dispatchEvent(new Event("input", { bubbles: true }));
      primary().click();
      expect(form().dataset.notice).toBe("error");
      expect(notice().dataset.tone).toBe("error");

      emailInput().dispatchEvent(new Event("input", { bubbles: true }));
      expect(form().dataset.notice).toBeUndefined();
    });
  });

  // ---- Opening + the resolving sub-phase ----

  it("opens at data-phase=email data-resolving=true, with no CTA and no focus stolen", () => {
    const before = document.activeElement;
    modal = new FirstPublishModal("/path/to/my-blog");
    modal.open();

    expect(phase()).toBe("email");
    expect(form().dataset.resolving).toBe("true");
    expect(primary().hidden).toBe(true);
    expect(document.activeElement).toBe(before);
  });

  it("settles into email: CTA appears and the email input takes focus", async () => {
    await openSettled();
    expect(primary().hidden).toBe(false);
    expect(primary().textContent).toBe("Sign in my-blog to moss hosting");
    expect(document.activeElement).toBe(emailInput());
  });

  it("InlineEdit mounts with the env suffix and the BACKEND-minted site ID", async () => {
    // The seed is `default_site_id` from getHostingEnvironment — the same answer
    // `moss deploy` mints — never a client-side basename split of the folder path.
    await openSettled("/path/to/my-blog");
    expect(document.querySelector(".moss-inline-edit__suffix")?.textContent).toBe(".mosspub.com");
    expect(slugInput().value).toBe("some-folder");
  });

  // ---- Locale ----
  // Strings come from the app-shell i18n registry (set via initLocale() from
  // window.__MOSS_LOCALE__ in production), not from documentElement.lang.

  it("zh-hans locale renders Simplified copy", async () => {
    setLocale("zh-hans");
    await openSettled();
    // 设置你的站点 (Simplified setup title)
    expect(form().textContent).toContain("将 my-blog 发布到 moss hosting");
    expect(form().textContent).toContain("将 my-blog 登录到 moss hosting");
    await sendLink();
    expect(form().textContent).toContain("请打开邮件中的链接。");
  });

  it("zh-hant locale renders Traditional copy", async () => {
    setLocale("zh-hant");
    await openSettled();
    // 設定你的網站 — regression guard: zh-hant must not get the Simplified
    // branch via a startsWith("zh") bucket. (Site=網站 per glossary; was 站點.)
    expect(form().textContent).toContain("將 my-blog 發佈到 moss hosting");
    expect(form().textContent).toContain("將 my-blog 登入 moss hosting");
    await sendLink();
    expect(form().textContent).toContain("請開啟電子郵件中的連結。");
  });

  it("en locale renders English copy", async () => {
    setLocale("en");
    await openSettled();
    expect(form().textContent).toContain("Publish my-blog to moss hosting");
    expect(form().textContent).toContain("We'll email you a sign-in link.");
    await sendLink();
    expect(form().textContent).toContain("Open the link in your email.");
  });

  // ---- The host it names is the folder's environment ----

  it("on a local server, nothing in the window says mosspub.com: the title, the button and the domain label name localhost", async () => {
    const local = { site_suffix: ".localhost", host: "localhost", is_production: false, environment: "local", site_name: null, default_site_id: "my-blog" };
    (commands.getHostingEnvironment as Mock).mockResolvedValue(local);
    await openSettled();
    expect(document.querySelector(".fp-title")?.textContent).toContain("localhost");
    expect(primary().textContent).toContain("localhost");
    expect(form().textContent).not.toContain("mosspub.com");
    modal.destroy();
    document.body.innerHTML = "";

    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: "example.org", site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    await openSettled();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    expect(form().textContent).toContain("Your localhost address, forwarding to example.org");
    expect(form().textContent).not.toContain("mosspub.com");
  });

  // ---- Site-ID suggestion priority (via async env load) ----

  it("priority 1: derives site-ID from domain (TLD stripped)", async () => {
    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: "mira-vale.example", site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });
    (commands.getHostingEnvironment as Mock).mockResolvedValue({
      site_suffix: ".mosspub.com",
      environment: "production",
      site_name: "Some Title",
    });

    modal = new FirstPublishModal("/path/to/some-folder");
    modal.open();

    await vi.waitFor(() => {
      expect(slugInput()?.value).toBe("mira-vale");
    });
  });

  it("priority 1: blog.example.com → blog-example", async () => {
    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: "blog.example.com", site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });

    modal = new FirstPublishModal("/path/to/some-folder");
    modal.open();

    await vi.waitFor(() => {
      expect(slugInput()?.value).toBe("blog-example");
    });
  });

  it("priority 2: falls back to resolvedSiteName when no domain", async () => {
    (commands.getHostingEnvironment as Mock).mockResolvedValue({
      site_suffix: ".mosspub.com",
      environment: "production",
      site_name: "My Cool Site",
    });

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();

    await vi.waitFor(() => {
      expect(slugInput()?.value).toBe("my-cool-site");
    });
  });

  it("priority 3: folder name comes from the backend-emitted site ID, not a client split", async () => {
    // The site ID is irreversible external state at seta; `moss deploy` mints it via
    // `derive_site_id_from_root`. The modal must AGREE by reading `default_site_id`,
    // not by re-slugifying a hand-split basename. Prove that by returning a value the
    // old `folderPath.split(...).pop()` + slugify would NEVER produce.
    (commands.getHostingEnvironment as Mock).mockResolvedValue({
      site_suffix: ".mosspub.com",
      host: "mosspub.com",
      is_production: true,
      environment: "production",
      site_name: null,
      default_site_id: "site-from-backend",
    });

    modal = new FirstPublishModal("/path/to/my-blog");
    modal.open();

    await vi.waitFor(() => {
      expect(slugInput()?.value).toBe("site-from-backend");
    });
  });

  it("priority 4: falls back to my-blog when all sources empty (immediate)", () => {
    modal = new FirstPublishModal("");
    modal.open();
    expect(slugInput()?.value).toBe("my-blog");
  });

  it("skips reserved domain-derived suggestion and falls back to site name", async () => {
    // "moss.com" → "moss" which is reserved → should fall back to site name
    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: "moss.com", site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });
    (commands.getHostingEnvironment as Mock).mockResolvedValue({
      site_suffix: ".mosspub.com",
      environment: "production",
      site_name: "My Real Site",
    });

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();

    await vi.waitFor(() => {
      expect(slugInput()?.value).toBe("my-real-site");
    });
  });

  // ---- Async re-render guard: a dirty form is not clobbered ----

  it("dirty form: the async env load does not overwrite what the user typed", async () => {
    let resolveEnv!: (v: null) => void;
    const envPromise = new Promise<null>((res) => { resolveEnv = res; });
    (commands.getHostingEnvironment as Mock).mockReturnValue(envPromise);
    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: "example.com", site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();

    slugInput().value = "my-typed-value";
    slugInput().dispatchEvent(new Event("input", { bubbles: true }));

    resolveEnv(null);
    await Promise.resolve();
    await Promise.resolve();

    expect(slugInput().value).toBe("my-typed-value");
  });

  // ---- Domain-present framing ----

  it("domain present: title shows 'Publish to {domain}' and the field gets its label", async () => {
    (commands.getDeployConfig as Mock).mockResolvedValue({
      status: "ok",
      data: { domain: "mira-vale.example", site_id: null, deploy_method: null, dns_configured: false, dns_configured_at: null, last_deployment_url: null, last_deployment_at: null, dns_target: null },
    });

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();

    await vi.waitFor(() => {
      expect(document.querySelector(".fp-title")?.textContent).toBe("Publish to mira-vale.example");
    });
    const label = document.querySelector(".first-publish-form .moss-label");
    expect(label?.textContent).toContain("forwarding to mira-vale.example");
    expect(label?.textContent).toContain("Your moss hosting address");
  });

  it("no domain: title shows 'Publish {folder} to moss hosting' immediately and no field label", () => {
    modal = new FirstPublishModal("/path/to/folder");
    modal.open();
    expect(document.querySelector(".fp-title")?.textContent).toBe("Publish folder to moss hosting");
    expect(document.querySelector(".fp-subdomain-field .moss-label")).toBeNull();
  });

  // ---- The linked-email fast path ----

  it("linked email: settles at data-phase=site with no send-link CTA", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();

    await vi.waitFor(() => {
      expect(phase()).toBe("site");
    });
    expect(primary().textContent).toBe("Publish");
    expect(emailInput().value).toBe("user@example.com");
    expect(emailInput().readOnly).toBe(true);
    expect(commands.requestEmailVerification).not.toHaveBeenCalled();
  });

  it("FAST-PATH GUARD: a LATE reconcile does not hijack a live awaiting surface", async () => {
    // Without the `phase === 'email' && !isDirty()` guard, a reconcile that
    // lands after the user sent a link jumps straight to `site`: the poller is
    // orphaned and the user picks a subdomain for an address they never
    // confirmed.
    let settleReconcile!: (v: unknown) => void;
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockReturnValue(
      new Promise((res) => {
        settleReconcile = res;
      }),
    );

    vi.useFakeTimers();
    modal = new FirstPublishModal("/path/to/folder");
    modal.open();
    await sendLink("typed@example.com");
    const pollsBefore = (commands.checkEmailVerification as Mock).mock.calls.length;

    settleReconcile(LINKED);
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    expect(phase()).toBe("awaiting");
    expect(emailInput().value).toBe("typed@example.com");
    // The poller is still alive.
    await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
    expect((commands.checkEmailVerification as Mock).mock.calls.length).toBeGreaterThan(pollsBefore);
  });

  it("'Use a different address' returns to an editable, selected email field", async () => {
    await openSettled("/path/to/test-site");
    await sendLink();
    (document.querySelector(".fp-disclosure-toggle") as HTMLButtonElement).click();
    (document.querySelector(".fp-other-address") as HTMLButtonElement).click();

    await vi.waitFor(() => expect(phase()).toBe("email"));
    expect(emailInput().readOnly).toBe(false);
    expect(emailInput().value).toBe("test@example.com");
    expect(document.activeElement).toBe(emailInput());
  });

  // ---- Send link ----

  it("send link: requests verification once and moves to awaiting", async () => {
    await openSettled("/path/to/test-site");
    await sendLink();
    expect(commands.requestEmailVerification).toHaveBeenCalledTimes(1);
    expect(commands.requestEmailVerification).toHaveBeenCalledWith(
      "test@example.com",
      expect.any(String),
    );
    // Waiting is narrated by the loader on the line that explains it, not by a
    // mark beside the address — the address has nothing to report yet.
    expect(seal().dataset.state).toBe("none");
    expect(loaderSlot()).toContain("fp-status");
  });

  it("send link while new accounts are limited: the awaiting step says so, and not otherwise", async () => {
    (commands.requestEmailVerification as Mock).mockResolvedValue({ status: "ok", data: { new_accounts_limited: true } });
    await openSettled("/path/to/test-site");
    await sendLink();
    expect(phase()).toBe("awaiting");
    expect(notice().textContent).toBe("New accounts are limited today.");
  });

  it("send link with new accounts open: the awaiting step has no limit line", async () => {
    (commands.requestEmailVerification as Mock).mockResolvedValue({ status: "ok", data: { new_accounts_limited: false } });
    await openSettled("/path/to/test-site");
    await sendLink();
    expect(phase()).toBe("awaiting");
    expect(notice().textContent).not.toContain("limited");
  });

  it("an invalid address never reaches the network", async () => {
    await openSettled("/path/to/test-site");
    emailInput().value = "not-an-email";
    emailInput().dispatchEvent(new Event("input", { bubbles: true }));
    primary().click();
    await Promise.resolve();

    expect(commands.requestEmailVerification).not.toHaveBeenCalled();
    expect(phase()).toBe("email");
    expect(notice().textContent).toContain("valid email");
  });

  it("a send failure stays on email and shows the server message", async () => {
    (commands.requestEmailVerification as Mock).mockResolvedValue({
      status: "error",
      error: "Failed to send email",
    });
    await openSettled("/path/to/test-site");
    emailInput().value = "test@example.com";
    emailInput().dispatchEvent(new Event("input", { bubbles: true }));
    primary().click();

    await vi.waitFor(() => {
      expect(notice().textContent).toBe("Failed to send email");
    });
    expect(phase()).toBe("email");
    expect(primary().disabled).toBe(false);
  });

  // ---- Publish from `site` ----

  it("emits FIRST_PUBLISH_COMPLETE even when the push fails after registration", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.pushSite as Mock).mockResolvedValue({ status: "error", error: "Server error" });

    const listener = vi.fn();
    eventBus.on(Events.FIRST_PUBLISH_COMPLETE, listener);

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();

    await vi.waitFor(() => {
      expect(listener).toHaveBeenCalledWith(expect.objectContaining({ method: "moss" }));
    });
    expect(modal.isOpen()).toBe(false);
  });

  it("a registration error returns to the editable site phase with the reason", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.setupMossHost as Mock).mockResolvedValue({
      status: "error",
      error: "Permission denied (403)",
    });

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();

    await vi.waitFor(() => {
      expect(notice().textContent).toContain("403");
    });
    expect(phase()).toBe("site");
    expect(notice().dataset.tone).toBe("error");
  });

  it("a server that forgot the folder's sign-in brings back the window's own sign-in, never a command to type", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.setupMossHost as Mock).mockResolvedValue({ status: "ok", data: { kind: "sign_in_again" } });

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();

    await vi.waitFor(() => expect(phase()).toBe("email"));
    expect(notice().textContent).toBe(t("publish.sign_in_again"));
    expect(emailInput().value).toBe("user@example.com");
    expect(form().textContent).not.toContain("moss publish");
    expect(modal.isOpen()).toBe(true);
  });

  // ---- Subdomain field behaviour ----

  it("slugifies as the user types, capping at 63 characters", async () => {
    await openSettled("/path/to/test");
    const input = slugInput();

    // A trailing separator stays while typing, so the next word can follow it.
    input.value = "My Cool Blog ";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(input.value).toBe("my-cool-blog-");

    input.value = "";
    for (const ch of "William Blake-poems") {
      input.value += ch;
      input.dispatchEvent(new Event("input", { bubbles: true }));
    }
    expect(input.value).toBe("william-blake-poems");

    input.value = "Hello!World";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(input.value).toBe("hello-world");

    input.value = "a".repeat(100);
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(input.value.length).toBe(63);

    input.value = "a".repeat(62) + "-foo";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(input.value.endsWith("-")).toBe(false);
  });

  it("skips normalization while IME is composing, then commits a valid slug", async () => {
    await openSettled("/path/to/test");
    const input = slugInput();

    input.value = "blog的";
    input.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
    expect(input.value).toBe("blog的");

    input.dispatchEvent(new Event("compositionend", { bubbles: true }));
    expect(input.value).toBe("blog");
  });

  it("validateSync: rejects a too-short slug via the InlineEdit status", async () => {
    await openSettled("/path/to/test");
    const input = slugInput();
    input.value = "ab";
    input.dispatchEvent(new FocusEvent("focus"));
    input.dispatchEvent(new FocusEvent("blur"));

    const status = document.querySelector(".moss-inline-edit__status") as HTMLElement;
    expect(status.textContent).toMatch(/3/);
    expect(status.classList.contains("--error")).toBe(true);
  });

  it("validateSync: rejects a reserved slug via the InlineEdit status", async () => {
    await openSettled("/path/to/test");
    const input = slugInput();
    input.value = "admin";
    input.dispatchEvent(new FocusEvent("focus"));
    input.dispatchEvent(new FocusEvent("blur"));

    const status = document.querySelector(".moss-inline-edit__status") as HTMLElement;
    expect(status.textContent).toContain("reserved");
    expect(status.classList.contains("--error")).toBe(true);
  });

  it("a taken subdomain stops Publish before it registers anything", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.checkSiteIdAvailable as Mock).mockResolvedValue({ status: "ok", data: false });

    modal = new FirstPublishModal("/path/to/test-site");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();

    await vi.waitFor(() => {
      expect(commands.checkSiteIdAvailable).toHaveBeenCalled();
    });
    await Promise.resolve();
    expect(commands.setupMossHost).not.toHaveBeenCalled();
    expect(phase()).toBe("site");
  });

  it("a new name typed after Not available is checked as typed, and one Publish goes on", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.checkSiteIdAvailable as Mock).mockImplementation(async (slug: string) =>
      ({ status: "ok", data: slug === "free-name" }));

    modal = new FirstPublishModal("/path/to/test-site");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();
    const status = () => document.querySelector(".moss-inline-edit__status") as HTMLElement;
    await vi.waitFor(() => expect(status().textContent).toBe(t("publish.unavailable")));
    expect(commands.setupMossHost).not.toHaveBeenCalled();

    slugInput().value = "free-name";
    slugInput().dispatchEvent(new Event("input", { bubbles: true }));
    await vi.waitFor(() => expect(commands.checkSiteIdAvailable).toHaveBeenLastCalledWith("free-name"));
    await vi.waitFor(() => expect(status().textContent).toBe(""));
    expect(status().classList.contains("--error")).toBe(false);

    primary().click();
    await vi.waitFor(() => expect(commands.setupMossHost).toHaveBeenCalledTimes(1));
  });

  it("a too-short subdomain stops Publish before the availability check", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    modal = new FirstPublishModal("/path/to/test");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    (commands.checkSiteIdAvailable as Mock).mockClear();

    slugInput().value = "ab";
    slugInput().dispatchEvent(new Event("input", { bubbles: true }));
    primary().click();
    await Promise.resolve();

    expect(commands.checkSiteIdAvailable).not.toHaveBeenCalled();
    expect(commands.setupMossHost).not.toHaveBeenCalled();
    expect(phase()).toBe("site");
  });

  // ---- Dismissal ----

  it("closes during publishing — by Escape and by an explicit offer", async () => {
    // `publishing` used to veto light-dismiss. It never protected the
    // registration (which does not depend on this surface); it locked the whole
    // shell instead, because the scrim is `inset: 0` at --z-modal and sits over
    // the divider, the Edit button and everything else. A first upload runs for
    // minutes, so this phase is the one that most needs a way out.
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    // Hang the registration so `publishing` is observable.
    (commands.setupMossHost as Mock).mockReturnValue(new Promise(() => {}));

    modal = new FirstPublishModal("/path/to/folder");
    modal.open();
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();
    await vi.waitFor(() => expect(phase()).toBe("publishing"));

    // Escape and the backdrop are not discoverable while a frozen label is the
    // only thing on screen, so the phase carries a visible offer too.
    const background = form().querySelector<HTMLButtonElement>(".fp-background")!;
    expect(background.hidden).toBe(false);

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(modal.isOpen()).toBe(false);
  });

  it("a publish that lands after the surface was dismissed reports through a receipt", async () => {
    // Dismissing `publishing` does not cancel the publish, so the result has
    // to arrive somewhere. showPublishReceipt is called unconditionally now —
    // it no longer matters whether the surface is still open when the push
    // settles, unlike the old isOpen()-gated `live` phase / ack-toast split.
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    let finishPush!: (v: unknown) => void;
    (commands.pushSite as Mock).mockReturnValue(new Promise((r) => (finishPush = r)));
    const routed = vi.fn(() => commands.pushSite());
    routeFirstPublishPush(routed);

    await openSettled("/path/to/folder");
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();
    await vi.waitFor(() => expect(phase()).toBe("publishing"));

    modal.close();
    finishPush({
      status: "ok",
      data: { status: "success", url: "https://test-site.mosspub.com", files_uploaded: 5, files_removed: 0, generation_id: "gen-first" },
    });

    await vi.waitFor(() => expect(showPublishReceipt).toHaveBeenCalled());
    // The push is the routed one, and the receipt names its generation, so a
    // copy of it that arrives after the next publish starts still finds this run.
    expect(routed).toHaveBeenCalledTimes(1);
    expect(showPublishReceipt).toHaveBeenCalledWith(expect.objectContaining({ generation_id: "gen-first" }));
    expect(showPublishReceipt).toHaveBeenCalledWith(
      // This surface's receipt always names `target: "moss"` and
      // opens `live: "checking"`, same as `PublishReceipt::from_moss_push` —
      // the burst always runs after a successful commit, so a pending Live
      // row (not `unverifiable`) is what the frontend's own row builder
      // renders here (`r.live !== 'unverifiable'`).
      expect.objectContaining({
        url: "https://test-site.mosspub.com",
        first_publish: true,
        target: "moss",
        live: "checking",
      }),
    );
    expect(document.querySelector(".first-publish-success")).toBeNull();
  });

  it("waits for the newsletter arming chain even when pushSite resolves first", async () => {
    // The real race: the FIRST_PUBLISH_COMPLETE listener's own
    // resolveEmailSendIntent chain (mocked here as `awaitReceiptArming`) runs
    // independently of this module's own pushSite() await. Make pushSite
    // resolve FIRST and hold the arming chain open — if the receipt renders
    // before arming settles, the newsletter state it depends on is silently
    // dropped for this publish.
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    let finishPush!: (v: unknown) => void;
    (commands.pushSite as Mock).mockReturnValue(new Promise((r) => (finishPush = r)));
    let resolveArming!: () => void;
    (awaitReceiptArming as Mock).mockReturnValue(new Promise<void>((r) => (resolveArming = r)));

    await openSettled("/path/to/folder");
    await vi.waitFor(() => expect(phase()).toBe("site"));
    primary().click();
    await vi.waitFor(() => expect(phase()).toBe("publishing"));

    finishPush({
      status: "ok",
      data: { status: "success", url: "https://test-site.mosspub.com", files_uploaded: 5, files_removed: 0 },
    });

    // pushSite has now resolved — give the microtask queue a couple of turns
    // and confirm the receipt has NOT rendered yet, because the arming chain
    // (awaitReceiptArming) is still open.
    await Promise.resolve();
    await Promise.resolve();
    expect(showPublishReceipt).not.toHaveBeenCalled();

    resolveArming();
    await vi.waitFor(() => expect(showPublishReceipt).toHaveBeenCalled());
  });

  it("offers the background exit ONLY while publishing", async () => {
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.setupMossHost as Mock).mockReturnValue(new Promise(() => {}));
    await openSettled("/path/to/folder");
    await vi.waitFor(() => expect(phase()).toBe("site"));

    const background = () => form().querySelector<HTMLButtonElement>(".fp-background")!;
    expect(background().hidden).toBe(true);

    primary().click();
    await vi.waitFor(() => expect(phase()).toBe("publishing"));
    expect(background().hidden).toBe(false);

    // And it is the close path, not a second publish trigger.
    background().click();
    expect(modal.isOpen()).toBe(false);
  });

  it("Escape closes the modal from the email phase", async () => {
    await openSettled();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(modal.isOpen()).toBe(false);
  });

  // ---- CTA busy feedback ----
  // The click handler spans network round-trips. The button must reflect that
  // instantly: aria-disabled + aria-busy synchronously, restored on failure,
  // and re-entrant clicks ignored.
  //
  // Busy is deliberately NOT the `disabled` property: an element that becomes
  // non-focusable while focused is unfocused, which would drop activeElement
  // to <body> — outside the modal and outside its focus trap.

  describe("CTA busy feedback", () => {
    function deferred<T>() {
      let resolve!: (v: T) => void;
      const promise = new Promise<T>((r) => (resolve = r));
      return { promise, resolve };
    }

    it("enters busy state synchronously on click", async () => {
      const send = deferred<unknown>();
      (commands.requestEmailVerification as Mock).mockReturnValue(send.promise);

      await openSettled("/path/to/folder");
      emailInput().value = "tester@example.com";
      emailInput().dispatchEvent(new Event("input"));
      primary().click();

      // Synchronously after click — before any network promise settles.
      expect(primary().getAttribute("aria-disabled")).toBe("true");
      expect(primary().getAttribute("aria-busy")).toBe("true");
      // Still focusable: the trap must keep working through the round trip.
      expect(primary().disabled).toBe(false);

      send.resolve({ status: "ok", data: null });
    });

    it("restores the button when the send fails", async () => {
      (commands.requestEmailVerification as Mock).mockResolvedValue({
        status: "error",
        error: "network down",
      });

      await openSettled("/path/to/folder");
      emailInput().value = "tester@example.com";
      emailInput().dispatchEvent(new Event("input"));
      primary().click();

      await vi.waitFor(() => expect(primary().getAttribute("aria-disabled")).toBeNull());
      expect(primary().getAttribute("aria-busy")).toBeNull();
      expect(primary().textContent).toBe("Sign in folder to moss hosting");
    });

    it("ignores clicks while busy (no duplicate magic links)", async () => {
      const send = deferred<unknown>();
      (commands.requestEmailVerification as Mock).mockReturnValue(send.promise);

      await openSettled("/path/to/folder");
      emailInput().value = "tester@example.com";
      emailInput().dispatchEvent(new Event("input"));
      primary().click();
      primary().click();
      await vi.waitFor(() => {
        expect(commands.requestEmailVerification).toHaveBeenCalledTimes(1);
      });
      primary().click();
      await new Promise((r) => setTimeout(r, 0));
      expect(commands.requestEmailVerification).toHaveBeenCalledTimes(1);

      send.resolve({ status: "ok", data: null });
    });
  });

  // ---- Liveness: nothing may write phase onto a closed modal ----

  it("a verification landing AFTER close does not poison the next open's fast path", async () => {
    // pollVerification calls stop() BEFORE awaiting linkEmailToIdentity, so
    // onVerified can fire against a modal the user already closed. Writing
    // phase='site' there survives close()'s reset and disables the linked-email
    // fast path FOREVER after — a returning user is asked to verify an address
    // the server already knows.
    let releaseLink!: () => void;
    (commands.linkEmailToIdentity as Mock).mockReturnValue(
      new Promise<void>((r) => (releaseLink = () => r())),
    );
    vi.useFakeTimers();
    await openSettled("/path/to/test-site");
    await sendLink();
    (commands.checkEmailVerification as Mock).mockResolvedValue({
      status: "ok",
      data: { status: "verified", email: "test@example.com" },
    });
    await vi.advanceTimersByTimeAsync(4_000);

    modal.close();
    releaseLink();
    await vi.advanceTimersByTimeAsync(10);

    // Reopen with a server-linked identity: the fast path must still fire.
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockResolvedValue(LINKED);
    (commands.linkEmailToIdentity as Mock).mockResolvedValue({ status: "ok", data: {} });
    modal.open();
    await vi.advanceTimersByTimeAsync(700);
    expect(phase()).toBe("site");
  });

  it("bounds the resolving window: a hung reconcile still yields a usable form", async () => {
    // reconcileIdentityEmailIfNeeded reaches whoami, which has a 5s timeout of
    // its own. Until the surface settles there is no CTA and activeElement is
    // still behind the modal, outside its focus trap — so the wait is capped.
    (commands.reconcileIdentityEmailIfNeeded as Mock).mockReturnValue(new Promise(() => {}));
    vi.useFakeTimers();
    modal = new FirstPublishModal("/path/to/test-site");
    modal.open();
    expect(form().dataset.resolving).toBe("true");
    expect(primary().hidden).toBe(true);

    await vi.advanceTimersByTimeAsync(700);
    expect(form().dataset.resolving).toBeUndefined();
    expect(primary().hidden).toBe(false);
    expect(document.activeElement).toBe(emailInput());
  });

  // ---- Escalation: three calm beats inside seta's 5-minute budget ----

  describe("escalation while awaiting", () => {
    const disclosure = () => document.querySelector(".fp-disclosure") as HTMLElement;
    const adviceEl = () => document.querySelector(".fp-advice") as HTMLElement;

    /** Reach `awaiting` with fake timers ALREADY installed. */
    async function awaitingWithFakeTimers(): Promise<void> {
      await openSettledFake("/path/to/test-site");
      await sendLink();
    }

    it("stays silent at t=0 and offers help at 20s", async () => {
      await awaitingWithFakeTimers();
      expect(disclosure().hidden).toBe(true);
      // Silent, but not inert: the loader says the modal is waiting on the
      // inbox rather than sitting there having forgotten about it.
      expect(loaderSlot()).toContain("fp-status");

      await vi.advanceTimersByTimeAsync(19_000);
      expect(disclosure().hidden).toBe(true);

      await vi.advanceTimersByTimeAsync(2_000);
      expect(disclosure().hidden).toBe(false);
      // An offer, not an alarm: nothing expanded, nothing else changed.
      expect(adviceEl().hidden).toBe(true);
      expect(seal().dataset.state).toBe("none");
    });

    it("auto-expands the advice once at 75s", async () => {
      await awaitingWithFakeTimers();
      await vi.advanceTimersByTimeAsync(74_000);
      expect(adviceEl().hidden).toBe(true);

      await vi.advanceTimersByTimeAsync(2_000);
      expect(adviceEl().hidden).toBe(false);
    });

    it("never re-opens advice the user closed — the auto-expand is cancelled", async () => {
      await awaitingWithFakeTimers();
      await vi.advanceTimersByTimeAsync(21_000);
      const toggle = document.querySelector(".fp-disclosure-toggle") as HTMLButtonElement;
      toggle.click(); // open
      toggle.click(); // and close again — a deliberate choice
      expect(adviceEl().hidden).toBe(true);

      await vi.advanceTimersByTimeAsync(60_000);
      expect(adviceEl().hidden).toBe(true);
    });

    it("drops its timers when the phase moves on", async () => {
      await awaitingWithFakeTimers();
      // Verification lands before the first beat.
      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "ok",
        data: { status: "verified", email: "test@example.com" },
      });
      await vi.advanceTimersByTimeAsync(4_000);
      expect(phase()).toBe("site");

      await vi.advanceTimersByTimeAsync(90_000);
      // No stale beat expanded advice over a surface that has moved on.
      expect(adviceEl().hidden).toBe(true);
      expect(disclosure().hidden).toBe(true);
    });

    // ---- ~300s: the one honest dead end ----

    it("an expired link stays on awaiting, keeps the address, and enables resend", async () => {
      await awaitingWithFakeTimers();
      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "error",
        error: "expired",
      });
      await vi.advanceTimersByTimeAsync(4_000);

      // NOT a reset to `email`: the user most likely walked away to fetch their
      // phone, and a blank form plus a dead link explains neither.
      expect(phase()).toBe("awaiting");
      expect(emailInput().value).toBe("test@example.com");
      expect(seal().dataset.state).toBe("none");
      expect(adviceEl().hidden).toBe(false);
      expect(resendBtn().getAttribute("aria-disabled")).toBeNull();

      // ONE channel carries the reason. Writing it to the caption AND the
      // notice printed the same sentence twice on one screen — grey above the
      // advice, red below it — and announced it in two live regions.
      expect(caption().textContent).toContain("expired");
      expect(caption().dataset.tone).toBe("error");
      expect(notice().textContent).toBe("");

      // Nothing is on its way, so nothing may claim to be loading.
      expect(loaderSlot()).toBeNull();
    });

    it("a successful resend after expiry clears the expiry narration", async () => {
      await awaitingWithFakeTimers();
      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "error",
        error: "expired",
      });
      await vi.advanceTimersByTimeAsync(4_000);
      expect(caption().textContent).toContain("expired");

      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "ok",
        data: { status: "pending", email: null },
      });
      resendBtn().click();
      await vi.advanceTimersByTimeAsync(100);

      // The new link is pending, so the surface must say so. Leaving "That
      // link expired. Send a new one." above a valid link — in a live region —
      // sends the user straight into seta's per-address 429.
      expect(caption().textContent).toContain("Open the link in your email.");
      expect(caption().dataset.tone).toBeUndefined();
      // A link IS on its way again, so the loader runs again.
      expect(loaderSlot()).toContain("fp-status");
      // ...and the beats restart for the new link.
      expect(disclosure().hidden).toBe(false);
    });

    // ---- bounced: ready receiver, dormant until seta sends it ----

    it("a bounced address returns to an editable field with the reason", async () => {
      await awaitingWithFakeTimers();
      (commands.checkEmailVerification as Mock).mockResolvedValue({
        status: "ok",
        data: { status: "bounced", email: null },
      });
      await vi.advanceTimersByTimeAsync(4_000);

      expect(phase()).toBe("email");
      expect(emailInput().readOnly).toBe(false);
      expect(emailInput().value).toBe("test@example.com");
      expect(seal().dataset.state).toBe("bounced");
      expect(notice().dataset.tone).toBe("error");

      // Terminal means terminal: the poll is dead.
      (commands.checkEmailVerification as Mock).mockClear();
      await vi.advanceTimersByTimeAsync(12_000);
      expect(commands.checkEmailVerification).not.toHaveBeenCalled();
    });
  });

  // ---- Resend must re-target the poller, never kill it ----
  // The resend button is the main
  // thing a waiting user reaches for, and seta's 25s per-address cooldown
  // makes a 429 the COMMON outcome of clicking it early.

  describe("resend", () => {
    /**
     * Reach `awaiting` with the resend button live, by living through the real
     * client cooldown on a fake clock rather than short-circuiting it.
     *
     * Calling the form's own `enableResend()` to skip the 30s wait would leave
     * the cooldown itself — the thing that keeps an ordinary
     * Resend click off seta's 25s 429 — unexercised. Advancing the
     * fake clock is both faster than a real-timer wait and honest about
     * what the user goes through.
     */
    async function reachAwaiting(): Promise<void> {
      await openSettledFake("/path/to/test-site");
      await sendLink();
      // 30s: the client cooldown expires, and the 20s escalation beat has
      // already revealed the disclosure that houses the button.
      await vi.advanceTimersByTimeAsync(RESEND_COOLDOWN_MS);
      // Expand the disclosure so the button is reachable.
      (document.querySelector(".fp-disclosure-toggle") as HTMLButtonElement).click();
      expect(resendBtn().getAttribute("aria-disabled")).toBeNull();
    }

    it("surfaces a resend failure in the notice region", async () => {
      await reachAwaiting();
      (commands.requestEmailVerification as Mock).mockResolvedValueOnce({
        status: "error",
        error: "A verification email was just sent — check your inbox.",
      });
      resendBtn().click();

      await vi.advanceTimersByTimeAsync(10);
      expect(notice().textContent).toContain("A verification email was just sent");
      expect(notice().dataset.tone).toBe("error");
    });

    it("a FAILED resend leaves the poller running (the original link still works)", async () => {
      await reachAwaiting();
      (commands.checkEmailVerification as Mock).mockClear();
      (commands.requestEmailVerification as Mock).mockResolvedValueOnce({
        status: "error",
        error: "cooling down",
      });
      resendBtn().click();
      await vi.advanceTimersByTimeAsync(10);
      expect(commands.requestEmailVerification).toHaveBeenCalledTimes(2);

      await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
      expect((commands.checkEmailVerification as Mock).mock.calls.length).toBeGreaterThan(0);
    });

    it("a SUCCESSFUL resend polls the NEW session id and never the old one", async () => {
      await reachAwaiting();
      await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
      expect((commands.checkEmailVerification as Mock).mock.calls.length).toBeGreaterThan(0);
      const oldSessionId = (commands.checkEmailVerification as Mock).mock.calls[0][0] as string;

      resendBtn().click();
      await vi.advanceTimersByTimeAsync(10);
      expect(commands.requestEmailVerification).toHaveBeenCalledTimes(2);
      const newSessionId = (commands.requestEmailVerification as Mock).mock.calls[1][1] as string;
      expect(newSessionId).not.toBe(oldSessionId);

      (commands.checkEmailVerification as Mock).mockClear();
      await vi.advanceTimersByTimeAsync(POLL_TICK_MS);
      const polled = (commands.checkEmailVerification as Mock).mock.calls.map((c) => c[0]);
      expect(polled).toContain(newSessionId);
      expect(polled).not.toContain(oldSessionId);
    });
  });
});

describe("FirstPublishModal, your own server", () => {
  async function openWith(publishViaHost?: () => void): Promise<FirstPublishModal> {
    const m = new FirstPublishModal("/path/to/my-blog", { publishViaHost });
    m.open();
    await vi.waitFor(() => expect(document.querySelector<HTMLElement>(".first-publish-form")?.dataset.resolving).toBeUndefined());
    return m;
  }
  const q = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel);

  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("offers the switch only where a publish can follow it", async () => {
    const m = await openWith();
    expect(q('[data-action="publish-server-instead"]')).toBeNull();
    m.close();
  });

  it("swaps the form for the server rows, then publishes through the host and closes", async () => {
    const publishViaHost = vi.fn();
    const m = await openWith(publishViaHost);
    q<HTMLButtonElement>('[data-action="publish-server-instead"]')!.click();
    await vi.waitFor(() => expect(q('[data-action="server-check"]')).not.toBeNull());
    expect(commands.setDeployTarget).toHaveBeenCalledWith("server");
    expect(q<HTMLElement>(".first-publish-form")!.hidden).toBe(true);

    q<HTMLButtonElement>('[data-action="server-check"]')!.click();
    await vi.waitFor(() => expect(q<HTMLButtonElement>('[data-action="server-publish"]')!.disabled).toBe(false));
    q<HTMLButtonElement>('[data-action="server-publish"]')!.click();
    expect(publishViaHost).toHaveBeenCalledOnce();
    expect(m.isOpen()).toBe(false);
  });

  it("opens straight on the server rows for a folder that chose its own server", async () => {
    const m = new FirstPublishModal("/path/to/my-blog", { publishViaHost: vi.fn(), onServer: true });
    m.open();
    await vi.waitFor(() => expect(q('[data-field="server-server"]')).not.toBeNull());
    expect(q<HTMLElement>(".first-publish-form")!.hidden).toBe(true);
    m.close();
  });
});
