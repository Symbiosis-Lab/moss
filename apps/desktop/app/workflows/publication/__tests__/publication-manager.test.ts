/**
 * Unit tests for PublicationManager UI redesign
 *
 * Tests for:
 * - Website button is marked as primary (has 'primary' class)
 * - Click behavior: click toggles, right-click opens the channel's settings
 * - Tab-merge visual state when settings panel opens
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { PublicationManager } from "../publication-manager";
import { DeployHandler } from "../../deploy/deploy-handler";
import { forgetRun, PublishReceiptModal } from '../../deploy/publish-receipt';
import { askAtOpen, initFolderTrust, resetFolderTrust, setTrust } from "../../folder-trust/folder-trust";
import type { CarriedPlugin } from "../../../bindings";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { getEmailIconState, setEmailIconState, hasEmailIconState } from "../../email/channel-icon-state";
import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

const trustCommands = vi.hoisted(() => ({ setFolderTrust: vi.fn(), getFolderTrust: vi.fn() }));
vi.mock("../../../platform/plugin-trust", () => trustCommands);
const mossEventHandlers = vi.hoisted(() => new Map<string, Set<(msg: { kind: string; payload: unknown }) => void>>());
vi.mock("@symbiosis-lab/moss-ui/ui/utils/moss-events", () => ({
  subscribePublishVerdict: () => () => {},
  onMossEvent: (kind: string, handler: (msg: { kind: string; payload: unknown }) => void) => {
    const set = mossEventHandlers.get(kind) ?? new Set();
    set.add(handler);
    mossEventHandlers.set(kind, set);
    return Promise.resolve(() => set.delete(handler));
  },
}));
const fireMossEvent = (kind: string, payload: unknown) => mossEventHandlers.get(kind)?.forEach((h) => h({ kind, payload }));
// Once for the file: each call adds a chip listener and a locale subscription.
initFolderTrust(() => "/Users/a/Sites/Notes");

// Mock Tauri invoke. The default plugin list matches the fixture DOM's
// test-syndicator button: loadPluginButtons RECONCILES live buttons against
// the backend list (pill morph), so a fixture button for a channel the
// backend doesn't report would be scaled out and detached mid-test.
const { chosen } = vi.hoisted(() => ({ chosen: new Map<string, string>() }));
const OUT = { at: "out", url: "https://x.example/1", since: "2026-12-03T10:00:00Z", scheduled: false };
const choices = () => [...chosen].map(([channel, origin]) => ({
  channel, origin, on: !["left-out", "live-before", "not-included", "unknown"].includes(origin),
  rest: origin === "copied" ? OUT : { at: "goes", second: false }, edit_goes: origin !== "copied",
}));

vi.mock("../../../platform/invoke", () => ({
  Channel: class {},
  invoke: vi.fn().mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === 'email_unfinished_sends') return Promise.resolve([]);
    if (cmd === 'read_post_channels') return Promise.resolve(choices());
    if (cmd === 'set_post_channel') {
      chosen.set(args!.channel as string, args!.on ? 'post' : 'left-out');
      return Promise.resolve(choices());
    }
    if (cmd === 'get_syndicator_plugins') {
      return Promise.resolve([
        { name: 'test-syndicator', version: '1.0.0', capabilities: ['syndicate'] },
      ]);
    }
    if (cmd === 'is_builtin_channel_installed') {
      return Promise.resolve(false);
    }
    return Promise.resolve();
  }),
}));

describe("PublicationManager", () => {
  let publicationManager: PublicationManager;

  test("asks for letters still sending when a folder opens", async () => {
    const { invoke } = await import("../../../platform/invoke");
    publicationManager.setFolderPath("/tmp/letters-still-sending");
    expect(invoke).toHaveBeenCalledWith("email_unfinished_sends", { projectPath: "/tmp/letters-still-sending" });
  });

  beforeEach(() => {
    chosen.clear();
    // Setup DOM with website button having 'primary' class for larger size
    document.body.innerHTML = `
      <div class="moss-control-panel" id="moss-panel">
        <!-- Website Button (primary destination - larger) -->
        <button
          class="moss-syndication-button moss-syndication-button-primary"
          data-platform="website"
          data-tooltip="Website"
          aria-label="Website"
        >
        </button>

        <!-- Syndication Buttons container -->
        <div class="moss-syndication-buttons" id="moss-syndication-buttons">
          <!-- Test syndicator button (mirrors structure built by addPluginButton) -->
          <button
            class="moss-syndication-button"
            data-platform="test-syndicator"
            data-tooltip="Test Syndicator"
          >
            <div class="channel-icon">
              <div class="channel-icon-glyph"></div>
            </div>
          </button>
        </div>
      </div>
    `;

    publicationManager = new PublicationManager('moss-syndication-buttons');
  });

  afterEach(() => {
    publicationManager.destroy();
    document.body.innerHTML = '';
    vi.clearAllMocks();
  });

  describe("Button Visual Hierarchy", () => {
    test("website button has 'primary' class", () => {
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');
      expect(websiteButton?.classList.contains('moss-syndication-button-primary')).toBe(true);
    });

    test("syndicator buttons do NOT have 'primary' class", () => {
      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]');
      expect(syndicatorButton?.classList.contains('moss-syndication-button-primary')).toBe(false);
    });
  });

  describe("Click Zone Behavior", () => {
    test("clicking main button area toggles enable state", async () => {
      await publicationManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;
      expect(publicationManager.isEnabled('website')).toBe(true); // Default enabled

      // Click the main button area (not settings icon)
      websiteButton.click();

      expect(publicationManager.isEnabled('website')).toBe(false);
    });

    test("right-clicking website button calls settings handler, not toggle", async () => {
      await publicationManager.initialize();

      const settingsHandler = vi.fn();
      publicationManager.setSettingsClickHandler(settingsHandler);

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;

      // Initial state
      expect(publicationManager.isEnabled('website')).toBe(true);

      const ctxEvent = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      websiteButton.dispatchEvent(ctxEvent);

      // Settings handler should be called; the native menu is suppressed
      expect(settingsHandler).toHaveBeenCalledWith('website');
      expect(ctxEvent.defaultPrevented).toBe(true);

      // State should NOT have changed (right-click doesn't toggle)
      expect(publicationManager.isEnabled('website')).toBe(true);
    });
  });

  describe("Syndicator Disabled State", () => {
    test("syndicator buttons are disabled when not on article page", async () => {
      await publicationManager.initialize();

      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]') as HTMLButtonElement;

      // Emit event indicating we're not on an article
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });

      // Uses CSS class for visual disable, NOT the HTML disabled attribute —
      // a real `disabled` would swallow clicks on the settings icon too
      // (see "Settings accessible on disabled syndicator buttons" below).
      expect(syndicatorButton.classList.contains('syndicator-disabled')).toBe(true);
      expect(syndicatorButton.disabled).toBe(false);
    });

    test("syndicator buttons show tooltip when disabled", async () => {
      await publicationManager.initialize();

      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]') as HTMLButtonElement;

      // Emit event indicating we're not on an article
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });

      expect(syndicatorButton.getAttribute('data-tooltip')).toBe('Navigate to an article to syndicate');
      expect(syndicatorButton.getAttribute('data-tooltip-style')).toBe('muted');
    });

    test("website button is NOT disabled when not on article page", async () => {
      await publicationManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;

      // Emit event indicating we're not on an article
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });

      // Website button should NOT be affected
      expect(websiteButton.classList.contains('syndicator-disabled')).toBe(false);
      expect(websiteButton.disabled).toBe(false);
    });
  });

  describe("Right-Click Settings Behavior", () => {
    test("right-clicking a syndicator calls handler with syndicator platform", async () => {
      await publicationManager.initialize();

      const settingsHandler = vi.fn();
      publicationManager.setSettingsClickHandler(settingsHandler);

      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]') as HTMLButtonElement;

      const ctxEvent = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      syndicatorButton.dispatchEvent(ctxEvent);

      // Should open settings for the syndicator (and not toggle it)
      expect(settingsHandler).toHaveBeenCalledWith('test-syndicator');
      expect(publicationManager.isEnabled('test-syndicator')).toBe(false);
    });
  });

  // A network's mark is its own record's (see "networks" below); these cover
  // what the deploy handler tells the rail of the website.
  describe("Channel lamp", () => {
    const badgeIn = (button: Element | null): HTMLElement | null =>
      button?.querySelector<HTMLElement>(".channel-icon-badge") ?? null;
    const badge = (platform: string): HTMLElement | null =>
      badgeIn(document.querySelector(`.moss-syndication-button[data-platform="${platform}"]`));
    const shape = (platform: string): string | undefined => badge(platform)?.dataset.shape;
    /** The chip's choice as the backend answers it. */
    const flip = (platform: string): void => {
      (publicationManager as unknown as { folderPath: string }).folderPath = "/tmp";
      if (publicationManager.isEnabled(platform)) chosen.delete(platform);
      else chosen.set(platform, "post");
      (publicationManager as unknown as { paintChoices(c: unknown[]): void }).paintChoices(choices());
    };

    const website = () => document.querySelector<HTMLButtonElement>('.moss-syndication-button[data-platform="website"]')!;
    const answer = async (n: number) => {
      const button = () => document.querySelector<HTMLButtonElement>(`.moss-modal--confirm [data-action="choice-${n}"]`);
      await vi.waitFor(() => expect(button()).not.toBeNull());
      button()!.click();
      await vi.waitFor(() => expect(button()).toBeNull());
    };

    test("the website is gray with its check once nothing waits, on or off, and green after an edit", async () => {
      await publicationManager.initialize();
      expect(badgeIn(website())?.dataset.shape).toBe("dot");
      publicationManager.setSite(true, new Set());
      expect(badgeIn(website())?.dataset.shape).toBe("check");
      expect(website().classList.contains("already-out")).toBe(true);

      publicationManager.setSite(false, new Set(["a.md"]));
      expect(badgeIn(website())?.dataset.shape).toBe("dot");
      expect(website().classList.contains("already-out")).toBe(false);
      website().click();
      expect(badgeIn(website())).toBeNull();
      publicationManager.setSite(true, new Set());
      expect(badgeIn(website())?.dataset.shape).toBe("check");
    });

    test("Publish again turns the website green, and a click takes that back", async () => {
      await publicationManager.initialize();
      publicationManager.setSite(true, new Set());
      website().click();
      expect(publicationManager.isEnabled("website")).toBe(true);
      await answer(1);
      await vi.waitFor(() => expect(badgeIn(website())?.dataset.shape).toBe("dot"));
      website().click();
      expect(badgeIn(website())?.dataset.shape).toBe("check");
    });

    test("a click on a failed website asks nothing, sends nothing and leaves it ready for the next publish", async () => {
      await publicationManager.initialize();
      const now = { publish: vi.fn(), sendOnly: vi.fn() };
      publicationManager.setPublishNow(now);
      publicationManager.setChannelError("website", "failed");
      website().click();
      await new Promise((done) => setTimeout(done, 50));
      expect(document.querySelector('.moss-modal--confirm')).toBeNull();
      expect(now.publish).not.toHaveBeenCalled();
    });

    test("setChannelError repaints the website chip too", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');

      publicationManager.setChannelError("website", "failed");
      expect(badgeIn(websiteButton)?.classList.contains("channel-icon-badge--attention")).toBe(true);

      publicationManager.clearChannelError("website");
      expect(badgeIn(websiteButton)?.classList.contains("channel-icon-badge--attention")).toBe(false);
    });

    test("the chip's tooltip names its lamp state in words", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');

      publicationManager.setSite(true, new Set());
      const uptodate = websiteButton?.getAttribute("data-tooltip");
      publicationManager.setSite(false, new Set());
      const waiting = websiteButton?.getAttribute("data-tooltip");
      publicationManager.setChannelError("website", "failed");
      const broken = websiteButton?.getAttribute("data-tooltip");

      expect(new Set([uptodate, waiting, broken]).size).toBe(3);
      for (const text of [uptodate, waiting, broken]) expect(text).toContain("Website");
      expect(uptodate).toContain(" · ");
      expect(broken).toContain(" · ");
    });

    test("the website chip's accessible name is its hover text, in the current locale", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector<HTMLElement>('.moss-syndication-button[data-platform="website"]');

      expect(websiteButton?.getAttribute("aria-label")).toBe(websiteButton?.getAttribute("data-tooltip"));
      expect(websiteButton?.getAttribute("aria-label")).toContain("goes out with the next publish");

      setLocale("zh-hans");
      try {
        expect(websiteButton?.getAttribute("aria-label")).toBe(websiteButton?.getAttribute("data-tooltip"));
        expect(websiteButton?.getAttribute("aria-label")).toContain("随下次发布发出");
      } finally {
        setLocale("en");
      }
    });

    test("a chip disabled off-article announces the navigate hint, not its stale lamp", async () => {
      await publicationManager.initialize();
      flip("test-syndicator");
      const chip = document.querySelector<HTMLElement>('.moss-syndication-button[data-platform="test-syndicator"]');

      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: "/about",
        sourcePath: "/path/to/about.md",
        isArticle: false,
        syndicated: [],
      });
      await Promise.resolve();

      expect(chip?.classList.contains("syndicator-disabled")).toBe(true);
      expect(chip?.getAttribute("aria-label")).toBe(chip?.getAttribute("data-tooltip"));
      expect(chip?.getAttribute("aria-label")).toContain("Navigate to an article");
    });
  });

  describe("Channel icon loading", () => {
    test("plugin channel icons load via get_channel_icon — one icon path for every source", async () => {
      const { invoke } = await import("../../../platform/invoke");
      const calls: Array<[string, unknown]> = [];
      vi.mocked(invoke).mockImplementation((cmd: string, args?: unknown) => {
        calls.push([cmd, args]);
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([{
            name: 'matters',
            version: '1.0.0',
            capabilities: ['syndicate'],
            icon_path: '/abs/path/to/icon.svg',
            domain: 'matters.town',
          }]);
        }
        if (cmd === 'get_channel_icon') {
          return Promise.resolve('<svg viewBox="0 0 24 24"><path d="M1 1"/></svg>');
        }
        return Promise.resolve();
      });

      const manager = new PublicationManager('moss-syndication-buttons');
      try {
        await manager.initialize();

        expect(calls).toContainEqual(['get_channel_icon', { channelId: 'matters' }]);
        expect(calls.some(([cmd]) => cmd === 'load_plugin_icon')).toBe(false);

        const button = document.querySelector('.moss-syndication-button[data-platform="matters"]');
        expect(button?.querySelector('svg')).not.toBeNull();
      } finally {
        manager.destroy();
      }
    });
  });

  describe("Pill morph reconcile", () => {
    test("reloadPlugins keeps surviving nodes, scales new in, scales removed out", async () => {
      vi.useFakeTimers();
      try {
        const { invoke } = await import("../../../platform/invoke");
        const plugins = (names: string[]) =>
          names.map((name) => ({ name, version: '1.0.0', capabilities: ['syndicate'] }));
        let list = plugins(['test-syndicator']);
        vi.mocked(invoke).mockImplementation((cmd: string) => {
          if (cmd === 'get_syndicator_plugins') return Promise.resolve(list);
          if (cmd === 'get_channel_icon') return Promise.resolve('<svg viewBox="0 0 24 24"></svg>');
          if (cmd === 'is_builtin_channel_installed') return Promise.resolve(false);
          return Promise.resolve();
        });
        await publicationManager.initialize();
        const survivor = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]');
        expect(survivor).not.toBeNull();

        // Install: matters appears; the survivor keeps its DOM node (a morph,
        // not a re-render — replacing a node severs visual continuity).
        list = plugins(['test-syndicator', 'matters']);
        await publicationManager.reloadPlugins();
        expect(document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]')).toBe(survivor);
        const matters = document.querySelector('.moss-syndication-button[data-platform="matters"]');
        expect(matters).not.toBeNull();
        // The enter start-state class is dropped synchronously after a forced
        // reflow: the resting pose is the end state, never the tween.
        expect(matters!.classList.contains('channel-enter')).toBe(false);

        // Uninstall: matters wears the leave end state, then detaches (the
        // 400ms fallback stands in for transitionend, which jsdom never fires).
        list = plugins(['test-syndicator']);
        await publicationManager.reloadPlugins();
        const leaving = document.querySelector('.moss-syndication-button[data-platform="matters"]');
        expect(leaving!.classList.contains('channel-leave')).toBe(true);
        vi.advanceTimersByTime(500);
        expect(document.querySelector('.moss-syndication-button[data-platform="matters"]')).toBeNull();
      } finally {
        vi.useRealTimers();
      }
    });
  });

  describe("A channel's button reads and writes the page's files", () => {
    let manager: PublicationManager;
    let invokeMock: ReturnType<typeof vi.fn>;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      invokeMock = vi.mocked(invoke) as unknown as ReturnType<typeof vi.fn>;
      invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'get_syndicator_plugins') return Promise.resolve([{ name: 'matters', version: '1.0.0', capabilities: ['syndicate'], domain: 'matters.town' }]);
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'load_plugin_icon' || cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        if (cmd === 'read_post_channels') return Promise.resolve(choices());
        if (cmd === 'set_post_channel') {
          chosen.set(args!.channel as string, args!.on ? 'post' : 'left-out');
          return Promise.resolve(choices());
        }
        return Promise.resolve();
      });
      manager = new PublicationManager('moss-syndication-buttons');
      await manager.initialize();
      (manager as unknown as { folderPath: string }).folderPath = '/site';
    });

    afterEach(() => manager.destroy());

    const button = () => document.querySelector('.moss-syndication-button[data-platform="matters"]') as HTMLButtonElement;
    const onPost = () => eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/hello', sourcePath: '/site/posts/hello.md', isArticle: true, syndicated: [], takeover: null });
    const onFolder = () => eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/', sourcePath: '/site/posts/index.md', isArticle: false, syndicated: [], takeover: null });
    const callsOf = (cmd: string) => invokeMock.mock.calls.filter(([c]) => c === cmd).map(([, a]) => a);

    test("a post's channel reads as its record says: a copy is a check, named is a dot, off has none", async () => {
      chosen.set('matters', 'copied');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--check')).not.toBeNull());
      expect(button().getAttribute('data-tooltip')).toContain('up to date');

      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--dot')).not.toBeNull());

      chosen.set('matters', 'left-out');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge')).toBeNull());
    });

    test("an address added to or taken out of syndicated: on disk changes the mark without opening the page again", async () => {
      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--dot')).not.toBeNull());

      chosen.set('matters', 'copied');
      fireMossEvent('FileChanged', { modified_paths: ['posts/other.md'] });
      await Promise.resolve();
      expect(button().querySelector('.channel-icon-badge--dot')).not.toBeNull();

      fireMossEvent('FileChanged', { modified_paths: ['posts/hello.md'] });
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--check')).not.toBeNull());

      chosen.set('matters', 'post');
      fireMossEvent('FileChanged', { modified_paths: ['posts/hello.md'] });
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--dot')).not.toBeNull());
    });

    test("the change a click writes to the page's file does not repaint the mark from a read taken before the write", async () => {
      chosen.set('matters', 'left-out');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge')).toBeNull());

      let finish!: () => void;
      const base = invokeMock.getMockImplementation()!;
      invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'set_post_channel') return new Promise((resolve) => { finish = () => resolve(base(cmd, args)); });
        return base(cmd, args);
      });
      button().click();
      await vi.waitFor(() => expect(finish).toBeDefined());
      // The watcher names the page while the write is still in flight; a read now sees the file before it.
      fireMossEvent('FileChanged', { modified_paths: ['posts/hello.md'] });
      finish();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--dot')).not.toBeNull());
    });

    describe("a gray or amber network", () => {
      const now = { publish: vi.fn(), sendOnly: vi.fn() };
      let account: unknown;
      let closed: boolean;
      let unreadable: boolean;
      let state: { on: boolean; rest: Record<string, unknown>; edit_goes: boolean };
      let sent: Array<{ enabledPlatforms: string[]; copiesDue?: string[]; byName?: boolean }>;
      let off: () => void;
      const FAILED = { at: 'needs', failed: true, url: null, reason: 'x', cause: 'network' };

      beforeEach(async () => {
        now.publish.mockClear(); now.sendOnly.mockClear();
        account = { state: 'signed-in', name: null, verified_id: 'synthetic' };
        closed = false;
        unreadable = false;
        state = { on: true, rest: OUT, edit_goes: false };
        const answer = () => Promise.resolve([{ channel: 'matters', origin: 'post', ...state }]);
        const base = invokeMock.getMockImplementation()!;
        invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
          if (cmd === 'get_syndicator_plugins') return Promise.resolve([{ name: 'matters', login_capable: true }]);
          if (cmd === 'read_post_channels') return answer();
          if (cmd === 'set_post_channel') { state.on = args!.on as boolean; return answer(); }
          if (cmd === 'post_again') { if (args!.again) state.on = true; state.rest = args!.again ? { at: 'goes', second: state.rest.at !== 'needs' } : OUT; return answer(); }
          if (cmd === 'channel_account') return account ? Promise.resolve(account) : Promise.reject(new Error('offline'));
          if (cmd === 'connect_account') { if (!closed) account = unreadable ? null : { state: 'signed-in', name: null, verified_id: 'synthetic' }; return Promise.resolve(null); }
          return base(cmd, args);
        });
        await manager.reloadPlugins();
        manager.setPublishNow(now);
        sent = [];
        off = eventBus.on(Events.SYNDICATION_STATE_CHANGED, (e) => { sent.push(e as never); });
      });
      afterEach(() => { off(); document.querySelectorAll('.moss-modal, .moss-modal-backdrop').forEach((e) => e.remove()); });

      const shape = () => button().querySelector<HTMLElement>('.channel-icon-badge')?.dataset.shape;
      const shows = (s: string | undefined) => vi.waitFor(() => expect(shape()).toBe(s));
      const pick = async (label: string) => {
        const find = () => [...document.querySelectorAll<HTMLButtonElement>('.moss-modal--confirm button')].find((b) => b.textContent === label);
        await vi.waitFor(() => expect(find()).toBeDefined());
        find()!.click();
      };

      test("a new page cannot send the previous page's channels while it loads", async () => {
        state.rest = { at: 'goes', second: false };
        onPost();
        await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['matters']));
        eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/other', sourcePath: '/site/posts/other.md', isArticle: true, syndicated: [], takeover: null });
        expect(sent.at(-1)?.copiesDue).toEqual([]);
        await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['matters']));
      });

      test("an unreadable page drops its targets and a click cannot write a guess", async () => {
        state.rest = { at: 'goes', second: false };
        onPost();
        await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['matters']));
        const base = invokeMock.getMockImplementation()!;
        invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
          cmd === 'read_post_channels' ? Promise.reject('unreadable') : base(cmd, args));
        manager.refreshChannels();
        await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual([]));
        const before = callsOf('read_post_channels').length;
        button().click();
        await vi.waitFor(() => expect(callsOf('read_post_channels').length).toBeGreaterThan(before));
        expect(callsOf('set_post_channel')).toEqual([]);
        expect(now.sendOnly).not.toHaveBeenCalled();
      });

      describe("a copy's menu", () => {
        let online: boolean;
        let gone: unknown[];
        const REMOVING = { at: 'removing', url: OUT.url };
        const item = (id: string) => document.querySelector<HTMLElement>(`[data-action="${id}"]`);
        const items = () => [...document.querySelectorAll<HTMLElement>('[data-action]')].map((e) => e.dataset.action).filter((a) => !a!.startsWith('choice-'));
        const rightClick = () => button().dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));

        beforeEach(() => {
          online = true;
          gone = [];
          Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => online });
          const previous = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'remove_copy') { state.on = !args!.remove; state.rest = args!.remove ? REMOVING : OUT; return Promise.resolve([{ channel: 'matters', origin: 'post', ...state }]); }
            // A forgotten copy leaves the page and turns its channel off.
            if (cmd === 'check_copies') { if (gone.length) { state.on = false; state.rest = { at: 'goes', second: false }; } return Promise.resolve(gone); }
            return previous(cmd, args);
          });
        });
        afterEach(() => {
          Reflect.deleteProperty(navigator, 'onLine');
          document.querySelectorAll('.ctx-menu').forEach((e) => e.remove());
        });

        test("a posted copy's right-click offers Open copy and Remove copy, and settings stay reachable", async () => {
          onPost();
          await shows('check');
          rightClick();
          await vi.waitFor(() => expect(items()).toEqual(['open-copy', 'remove-copy', 'settings']));
        });

        test("a failed removal never starts a send", async () => {
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'remove_copy') return Promise.reject('its copies are being sent');
            return base(cmd, args);
          });
          onPost();
          await shows('check');
          rightClick();
          await vi.waitFor(() => expect(item('remove-copy')).not.toBeNull());
          item('remove-copy')!.click();
          const reads = callsOf('read_post_channels').length;
          await pick(t('pubmgr.copy.delete'));
          await vi.waitFor(() => expect(callsOf('remove_copy')).toHaveLength(1));
          await vi.waitFor(() => expect(callsOf('read_post_channels').length).toBeGreaterThan(reads));
          expect(now.sendOnly).not.toHaveBeenCalled();
        });

        test("Remove copy deletes it after one confirm, at once when online", async () => {
          onPost();
          await shows('check');
          rightClick();
          await vi.waitFor(() => expect(item('remove-copy')).not.toBeNull());
          item('remove-copy')!.click();
          await vi.waitFor(() => expect(document.querySelector('.moss-modal--confirm')?.textContent).toContain('Its replies and likes go with it.'));
          await pick(t('pubmgr.copy.delete'));
          await vi.waitFor(() => expect(callsOf('remove_copy')).toEqual([{ folderPath: '/site', source: 'posts/hello.md', channel: 'matters', remove: true }]));
          await vi.waitFor(() => expect(now.sendOnly.mock.calls).toEqual([[{ channel: 'matters', kind: 'retry' }]]));
        });

        test("offline, a removal waits amber and can be kept; back online it runs", async () => {
          online = false;
          onPost();
          await shows('check');
          expect(callsOf('check_copies')).toEqual([]);
          rightClick();
          await vi.waitFor(() => expect(item('remove-copy')).not.toBeNull());
          item('remove-copy')!.click();
          await pick(t('pubmgr.copy.delete'));
          await shows('circle');
          expect(now.sendOnly).not.toHaveBeenCalled();

          rightClick();
          await vi.waitFor(() => expect(items()).toEqual(['open-copy', 'keep-copy', 'settings']));
          online = true;
          window.dispatchEvent(new Event('online'));
          await vi.waitFor(() => expect(now.sendOnly.mock.calls).toEqual([[{ channel: 'matters', kind: 'retry' }]]));
          expect(callsOf('check_copies')).toEqual([{ folderPath: '/site', source: 'posts/hello.md' }]);
        });

        test("back online, every removal that waited runs, in one send", async () => {
          online = false;
          state.on = false;
          state.rest = REMOVING;
          const previous = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'get_syndicator_plugins') return Promise.resolve([{ name: 'matters', login_capable: true }, { name: 'bluesky', login_capable: true }]);
            if (cmd === 'read_post_channels') return Promise.resolve(['matters', 'bluesky'].map((channel) => ({ channel, origin: 'post', ...state })));
            return previous(cmd, args);
          });
          await manager.reloadPlugins();
          onPost();
          await shows('circle');
          online = true;
          window.dispatchEvent(new Event('online'));
          await vi.waitFor(() => expect(now.sendOnly.mock.calls).toEqual([[{ channel: 'matters', kind: 'retry' }, { channel: 'bluesky', kind: 'retry' }]]));
        });

        test("Keep the copy takes the removal back", async () => {
          online = false;
          state.on = false;
          state.rest = REMOVING;
          onPost();
          await shows('circle');
          rightClick();
          await vi.waitFor(() => expect(item('keep-copy')).not.toBeNull());
          item('keep-copy')!.click();
          await vi.waitFor(() => expect(callsOf('remove_copy')).toEqual([{ folderPath: '/site', source: 'posts/hello.md', channel: 'matters', remove: false }]));
          await shows('check');
        });

        test("a page opened online asks whether its copies are still there, and repaints a forgotten one", async () => {
          gone = [{ channel: 'matters' }];
          onPost();
          await vi.waitFor(() => expect(callsOf('check_copies')).toEqual([{ folderPath: '/site', source: 'posts/hello.md' }]));
          await shows(undefined);
        });

        /** Publish awaits this check, so a page without a copy must not wait on the network. */
        test("a page with no copy asks no network before Publish", async () => {
          state.on = true;
          state.rest = { at: 'goes', second: false };
          onPost();
          await shows('dot');
          await vi.waitFor(() => expect(callsOf('check_copies')).toHaveLength(1));
          expect(await manager.checkCopies()).toBe(false);
          expect(callsOf('check_copies')).toHaveLength(1);
        });
      });

      test("a refused copy shows its reason on the channel's mark and opens no dialog", async () => {
        state.rest = FAILED;
        onPost();
        await vi.waitFor(() => expect(button().getAttribute('data-tooltip')).toContain('try again when you’re online'));
        expect(document.querySelector('.moss-modal')).toBeNull();
        expect(button().getAttribute('aria-pressed')).toBe('true');
      });

      describe("pressing a channel whose copy state is unknown", () => {
        const unread = async () => {
          state.on = false;
          state.rest = { at: 'needs', failed: false, url: null, reason: null, cause: null };
          let finish!: () => void;
          const gate = new Promise<void>((done) => { finish = done; });
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
            if (cmd !== 'post_again') return base(cmd, args);
            await gate;
            state.on = true;
            state.rest = { at: 'goes', second: true };
            return [{ channel: 'matters', origin: 'post', ...state }];
          });
          onPost();
          await vi.waitFor(() => expect(callsOf('read_post_channels')).not.toHaveLength(0));
          await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('false'));
          return finish;
        };

        test("second press before post_again returns leaves channel off", async () => {
          const finish = await unread();
          button().click();
          await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
          button().click();
          finish();
          await vi.waitFor(() => expect(callsOf('set_post_channel')).toEqual([expect.objectContaining({ on: false })]));
          expect(button().getAttribute('aria-pressed')).toBe('false');
          expect(sent.at(-1)?.copiesDue).toEqual([]);
        });

        test("leaving and returning does not re-arm the old press", async () => {
          const finish = await unread();
          button().click();
          await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
          eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/other', sourcePath: '/site/posts/other.md', isArticle: true, syndicated: [], takeover: null });
          onPost();
          finish();
          await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('false'));
          expect(callsOf('set_post_channel')).toEqual([]);
        });

        test("failed post_again does not trigger a follow-up enable", async () => {
          await unread();
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'post_again') return Promise.reject('its copies are being sent');
            return base(cmd, args);
          });
          button().click();
          await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
          await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('false'));
          expect(callsOf('set_post_channel')).toEqual([]);
        });

        test("the press answers at once, and Send waits for the write", async () => {
          const finish = await unread();
          button().click();
          await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('true'));
          expect(shape()).toBe('dot');
          expect(sent.at(-1)?.copiesDue).toEqual([]);
          finish();
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['matters']));
          expect(callsOf('set_post_channel')).toEqual([]);
        });

        test("a page left during the write is never written to", async () => {
          const finish = await unread();
          button().click();
          await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
          eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/other', sourcePath: '/site/posts/other.md', isArticle: true, syndicated: [], takeover: null });
          finish();
          await new Promise((done) => setTimeout(done, 30));
          expect(callsOf('set_post_channel')).toEqual([]);
        });
      });

      test("turning on a channel whose last copy state is unknown enables Send with no dialog", async () => {
        state.on = false;
        state.rest = { at: 'needs', failed: false, url: null, reason: null, cause: null };
        onPost();
        await vi.waitFor(() => expect(callsOf('read_post_channels')).not.toHaveLength(0));
        await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('false'));
        button().click();
        await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['matters']));
        expect(state.on).toBe(true);
        expect(callsOf('post_again')).toHaveLength(1);
        expect(document.querySelector('.moss-modal')).toBeNull();
      });

      test("a chosen channel whose copy is unread shows off, and its tooltip says it may be out already", async () => {
        const tooltip = () => button().getAttribute('data-tooltip');
        state.on = true;
        state.rest = { at: 'goes', second: false };
        onPost();
        await vi.waitFor(() => expect(tooltip()).toContain('Click to remove'));
        state.rest = { at: 'needs', failed: false, url: null, reason: null, cause: null };
        manager.refreshChannels();
        await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('false'));
        expect(tooltip()).toContain('may already be there');
        expect(tooltip()).toContain('Click to include');
        state.rest = { at: 'looks' };
        manager.refreshChannels();
        await vi.waitFor(() => expect(button().getAttribute('aria-pressed')).toBe('true'));
        expect(tooltip()).toContain('may already be there · moss checks before posting');
        expect(tooltip()).not.toContain('{name}');
      });

      describe("LinkedIn with a recorded article", () => {
        const linkedin = () => document.querySelector<HTMLButtonElement>('.moss-syndication-button[data-platform="linkedin"]')!;
        const shown = async (named: boolean, kind: 'known' | 'blocked' | 'new' = 'known') => {
          state.on = named;
          state.rest = kind === 'new' ? { at: 'goes', second: false } : { at: 'needs', failed: false, url: 'https://www.linkedin.com/article/edit/12345/', reason: null, cause: null };
          const choice = () => [{ channel: 'linkedin', origin: state.on ? 'post' : 'left-out', ...state, opens_editor: true }];
          const previous = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'get_syndicator_plugins') return Promise.resolve([{ name: 'linkedin', login_capable: true }]);
            if (cmd === 'read_post_channels') return Promise.resolve(choice());
            if (cmd === 'set_post_channel') { state.on = args!.on as boolean; return Promise.resolve(choice()); }
            if (cmd === 'post_again') { state.rest = { at: 'goes', second: false }; return Promise.resolve(choice()); }
            return previous(cmd, args);
          });
          await manager.reloadPlugins();
          onPost();
          await vi.waitFor(() => expect(sent.at(-1)).toMatchObject({ enabledPlatforms: ['website'] }));
          await vi.waitFor(() => expect(callsOf('read_post_channels')).not.toHaveLength(0));
          expect(linkedin().getAttribute('aria-pressed')).toBe('false');
        };

        test("sign-in happens on enable once and disabling never asks or sends", async () => {
          account = { state: 'signed-out', name: null };
          await shown(false);
          linkedin().click();
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['linkedin']));
          expect(callsOf('connect_account')).toHaveLength(1);
          const checks = callsOf('channel_account').length;
          account = { state: 'signed-out', name: null };
          linkedin().click();
          expect(linkedin().getAttribute('aria-pressed')).toBe('false');
          expect(sent.at(-1)).toMatchObject({ enabledPlatforms: ['website'], copiesDue: [] });
          expect(callsOf('channel_account')).toHaveLength(checks);
          expect(callsOf('connect_account')).toHaveLength(1);
          expect(state.on).toBe(false);
          expect(now.sendOnly).not.toHaveBeenCalled();
        });

        test("ordinary LinkedIn asks on enable and stays quiet on disable", async () => {
          account = { state: 'signed-out', name: null };
          await shown(false, 'new');
          linkedin().click();
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['linkedin']));
          expect(callsOf('connect_account')).toHaveLength(1);
          expect(now.sendOnly).not.toHaveBeenCalled();
          const checks = callsOf('channel_account').length;
          account = { state: 'signed-out', name: null };
          linkedin().click();
          await vi.waitFor(() => expect(state.on).toBe(false));
          expect(callsOf('channel_account')).toHaveLength(checks);
          expect(callsOf('connect_account')).toHaveLength(1);
        });

        test("a finished enable does not outlive its send: an unconfirmed copy is unlit and a click sends anew", async () => {
          await shown(false, 'new');
          linkedin().click();
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['linkedin']));
          state.rest = { at: 'needs', failed: false, url: null, reason: null, cause: null };
          manager.refreshChannels();
          await vi.waitFor(() => expect(linkedin().getAttribute('aria-pressed')).toBe('false'));
          linkedin().click();
          await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
        });

        test.each(['unknown', 'closed', 'write-failed'])("an enable left %s turns nothing on", async (why) => {
          await shown(false);
          const settings = vi.fn();
          manager.setSettingsClickHandler(settings);
          const base = invokeMock.getMockImplementation()!;
          if (why === 'unknown') account = null;
          if (why === 'closed') { closed = true; account = { state: 'signed-out', name: null }; }
          if (why === 'write-failed') invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
            cmd === 'set_post_channel' || cmd === 'post_again' ? Promise.reject(new Error('write failed')) : base(cmd, args));
          const asked = callsOf('channel_account').length;
          linkedin().click();
          await vi.waitFor(() => expect(callsOf('channel_account').length).toBeGreaterThan(asked));
          if (why === 'write-failed') await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
          await vi.waitFor(() => expect(linkedin().getAttribute('aria-pressed')).toBe('false'));
          expect(callsOf('connect_account')).toHaveLength(why === 'closed' ? 1 : 0);
          expect(settings).toHaveBeenCalledTimes(why === 'unknown' ? 1 : 0);
          expect(sent.at(-1)?.copiesDue).toEqual([]);
          expect(state.on).toBe(false);
          expect(now.sendOnly).not.toHaveBeenCalled();
        });

        test("a handoff whose state is unknown turns on without a dialog and sends again", async () => {
          await shown(true, 'blocked');
          linkedin().click();
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['linkedin']));
          expect(callsOf('post_again')).toHaveLength(1);
          expect(state.on).toBe(true);
          expect(document.querySelector('.moss-modal')).toBeNull();
        });

        test("disabling during the enable save leaves the page file off", async () => {
          await shown(false);
          let finish!: () => void;
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'set_post_channel' && args?.on) return new Promise((resolve) => {
              finish = () => resolve(base(cmd, args));
            });
            return base(cmd, args);
          });
          linkedin().click();
          await vi.waitFor(() => expect(finish).toBeDefined());
          linkedin().click();
          expect(linkedin().getAttribute('aria-pressed')).toBe('false');
          expect(callsOf('set_post_channel')).toHaveLength(1);
          finish();
          await vi.waitFor(() => expect(callsOf('set_post_channel')).toHaveLength(2));
          expect(state.on).toBe(false);
          expect(sent.at(-1)?.copiesDue).toEqual([]);
          expect(now.sendOnly).not.toHaveBeenCalled();
        });

        test.each(['known', 'new'] as const)("reenabling a %s LinkedIn copy during its OFF save leaves the file on", async (kind) => {
          await shown(false, kind);
          linkedin().click();
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['linkedin']));
          const base = invokeMock.getMockImplementation()!;
          let finish!: () => void;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'set_post_channel' && !args?.on) return new Promise((resolve) => {
              finish = () => resolve(base(cmd, args));
            });
            return base(cmd, args);
          });
          linkedin().click();
          await vi.waitFor(() => expect(finish).toBeDefined());
          linkedin().click();
          await new Promise((done) => setTimeout(done));
          expect(sent.at(-1)?.copiesDue).toEqual([]);
          finish();
          await vi.waitFor(() => expect(callsOf('set_post_channel').map((args) => args.on)).toEqual([true, false, true]));
          expect(state.on).toBe(true);
          expect(sent.at(-1)?.copiesDue).toEqual(['linkedin']);
          expect(now.sendOnly).not.toHaveBeenCalled();
        });

        test.each([
          ['the account read', 'channel_account', 1],
          ['the sign-in', 'connect_account', 1],
          ['the account read after it', 'channel_account', 2],
          ['the write', 'set_post_channel', 1],
        ] as const)("turned off during %s, the draft is never selected", async (_, cmd, nth) => {
          account = { state: 'signed-out', name: null };
          await shown(false);
          let calls = 0;
          let release!: () => void;
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((c: string, args?: Record<string, unknown>) =>
            c === cmd && (c !== 'set_post_channel' || args?.on) && ++calls === nth
              ? new Promise((resolve) => { release = () => resolve(base(c, args)); })
              : base(c, args));
          linkedin().click();
          await vi.waitFor(() => expect(release).toBeDefined());
          linkedin().click();
          const signIns = () => invokeMock.mock.calls.filter(([c]) => c === 'connect_account').length;
          const signInsAtOff = signIns();
          release();
          await new Promise((done) => setTimeout(done, 20));
          await vi.waitFor(() => expect(state.on).toBe(false));
          expect(linkedin().getAttribute('aria-pressed')).toBe('false');
          expect(sent.at(-1)?.copiesDue).toEqual([]);
          expect(now.sendOnly).not.toHaveBeenCalled();
          expect(signIns()).toBe(signInsAtOff);
        });

        test("a selection that ends after the page was left and opened again stays off", async () => {
          await shown(false);
          let release!: () => void;
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((c: string, args?: Record<string, unknown>) =>
            c === 'channel_account' ? new Promise((resolve) => { release = () => resolve(base(c, args)); }) : base(c, args));
          linkedin().click();
          await vi.waitFor(() => expect(release).toBeDefined());
          eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/other', sourcePath: '/site/posts/other.md', isArticle: true, syndicated: [], takeover: null });
          onPost();
          release();
          await new Promise((done) => setTimeout(done, 20));
          expect(linkedin().getAttribute('aria-pressed')).toBe('false');
          expect(callsOf('set_post_channel')).toEqual([]);
        });

        test.each(['disable', 'navigate'])("a late signed-out answer after %s cannot prompt or turn the channel on", async (cancel) => {
          await shown(false);
          let finish!: (answer: unknown) => void;
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
            cmd === 'channel_account' ? new Promise((resolve) => { finish = resolve; }) : base(cmd, args));
          linkedin().click();
          await vi.waitFor(() => expect(finish).toBeDefined());
          if (cancel === 'disable') linkedin().click();
          else { onFolder(); onPost(); }
          finish({ state: 'signed-out', name: null });
          await new Promise((done) => setTimeout(done));
          expect(callsOf('connect_account')).toEqual([]);
          expect(sent.at(-1)?.copiesDue).toEqual([]);
          expect(state.on).toBe(false);
          expect(now.sendOnly).not.toHaveBeenCalled();
        });
      });

      test("a posted article is gray, no publish is for it, and Post again makes it go until a click takes that back", async () => {
        onPost();
        await shows('check');
        expect(button().classList.contains('already-out')).toBe(true);
        expect(sent.at(-1)).toMatchObject({ enabledPlatforms: ['website'], copiesDue: [] });

        button().click();
        await pick('Post again');
        await shows('dot');
        expect(callsOf('set_post_channel')).toEqual([]);
        expect(sent.at(-1)).toMatchObject({ enabledPlatforms: ['website', 'matters'], copiesDue: ['matters'] });

        button().click();
        await shows('check');
        expect(now.sendOnly).not.toHaveBeenCalled();
      });

      test("an edit of this page, not of another, turns a posted article green", async () => {
        state.edit_goes = true;
        manager.setSite(false, new Set(['posts/other.md']));
        onPost();
        await shows('check');
        manager.setSite(false, new Set(['posts/hello.md']));
        expect(shape()).toBe('dot');
      });

      test("a click on a failed copy asks nothing and makes it due, sending nothing; a second click turns it off", async () => {
        state.rest = FAILED;
        onPost();
        await shows('bang');
        expect(sent.at(-1)).toMatchObject({ enabledPlatforms: ['website'] });
        button().click();
        await vi.waitFor(() => expect(callsOf('post_again')).toEqual([expect.objectContaining({ channel: 'matters', again: true })]));
        expect(document.querySelector('.moss-modal--confirm')).toBeNull();
        expect(now.sendOnly).not.toHaveBeenCalled();
        await shows('dot');
        button().click();
        await vi.waitFor(() => expect(state.on).toBe(false));
      });

      test("signed out, a copy that is due turns amber; turning it off never asks, turning it on asks to sign in, sending nothing", async () => {
        account = { state: 'signed-out', name: null };
        state.rest = { at: 'goes', second: false };
        onPost();
        await shows('bang');
        expect(sent.at(-1)).toMatchObject({ enabledPlatforms: ['website'], byName: true });
        button().click();
        await vi.waitFor(() => expect(state.on).toBe(false));
        await shows(undefined);
        expect(document.querySelector('.moss-modal--confirm')).toBeNull();
        button().click();
        await pick('Sign in');
        await shows('dot');
        expect(state.on).toBe(true);
        expect(now.sendOnly).not.toHaveBeenCalled();
      });

      test("a publish the sign-in held asks to sign in, and signing in leaves the copy due", async () => {
        account = { state: 'signed-out', name: null };
        state.rest = { at: 'goes', second: false };
        onPost();
        await shows('bang');
        manager.askFirst(['website', 'matters']);
        await pick('Sign in');
        await shows('dot');
        expect(state.on).toBe(true);
      });

      test("a sign-in whose account cannot be read afterwards keeps asking to sign in", async () => {
        account = { state: 'signed-out', name: null };
        unreadable = true;
        state.rest = { at: 'goes', second: false };
        onPost();
        await shows('bang');
        manager.askFirst(['website', 'matters']);
        await pick('Sign in');
        await vi.waitFor(() => expect(account).toBeNull());
        await new Promise((r) => setTimeout(r, 0));
        expect(shape()).toBe('bang');
      });

      test("a publish held for no sign-in asks nothing", async () => {
        state.rest = { at: 'goes', second: false };
        onPost();
        await shows('dot');
        manager.askFirst(['matters']);
        await new Promise((r) => setTimeout(r, 0));
        expect(document.querySelector('.moss-modal--confirm')).toBeNull();
      });

      describe("Publish on a site already up to date", () => {
        let handler: DeployHandler;
        const publish = () => document.querySelector<HTMLButtonElement>('.moss-deploy-button')!;

        const open = async (on: boolean, rest: Record<string, unknown> = { at: 'goes', second: false }, edited = 0) => {
          account = { state: rest.at === 'goes' ? 'signed-out' : 'signed-in', name: null };
          state = { on, rest, edit_goes: true };
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
            if (cmd === 'get_syndicator_plugins') return Promise.resolve([{ name: 'substack', login_capable: true }]);
            if (cmd === 'read_post_channels') return Promise.resolve([{ channel: 'substack', origin: 'post', ...state }]);
            if (cmd === 'get_deployment_status') return Promise.resolve({ has_deployment: true, url: 'https://x.example', deployed_at: null, dns_target: null, metadata: null });
            if (cmd === 'list_stale_sources') return Promise.resolve([]);
            if (cmd === 'get_pending_removals') return Promise.resolve({ removals: [] });
            if (cmd === 'send_copies') return Promise.resolve({ answer: 'sent', copies: [{ source_path: (args as { request: { only_source: string } }).request.only_source, channel: 'substack', outcome: 'posted', url: 'https://substack.example/p/1', write_back: null }] });
            if (cmd === 'get_deploy_config') return Promise.resolve({ site_id: 'my-site', deploy_method: 'github-pages' });
            if (cmd === 'get_publish_change_set') return Promise.resolve({ classified: true, added: 0, edited, deleted: 0, restyled: 0, assets: 0, flat_upload: 0, flat_remove: 0, removed_assets: 0, pages: [], removed: [] });
            return base(cmd, args);
          });
          await manager.reloadPlugins();
          window.mossPublicationManager = manager;
          document.body.insertAdjacentHTML('beforeend', '<button class="moss-deploy-button"></button>');
          handler = new DeployHandler('.moss-deploy-button', '/site');
          manager.setPublishNow({ publish: () => handler.publish(), sendOnly: (...targets) => handler.sendOnly(...targets) });
          onPost();
          await vi.waitFor(() => expect(sent.at(-1)).toMatchObject({ isOnArticle: true, enabledPlatforms: edited ? ['website'] : [] }));
        };
        afterEach(() => { handler.destroy(); PublishReceiptModal.getOpen()?.stepAside(); forgetRun(); Reflect.deleteProperty(window, 'mossPublicationManager'); });

        test("with only a signed-out network on, a press asks to sign in", async () => {
          await open(true);
          await vi.waitFor(() => expect(publish().getAttribute('data-tooltip')).toBe('Signed out of Substack'));
          expect(publish().disabled).toBe(false);
          publish().click();
          await pick('Sign in');
          await vi.waitFor(() => expect(sent.at(-1)?.copiesDue).toEqual(['substack']));
          expect(callsOf('connect_account')).toHaveLength(1);
        });

        test("with only a failed network on, a press asks, and Try again sends it once", async () => {
          await open(true, FAILED);
          await vi.waitFor(() => expect(publish().getAttribute('data-tooltip')).toContain('Couldn’t reach Substack'));
          expect(publish().disabled).toBe(false);
          publish().click();
          await pick('Try again');
          await vi.waitFor(() => expect(callsOf('send_copies')).toHaveLength(1));
          expect(callsOf('send_copies')[0]).toMatchObject({ request: { retry: ['substack'] } });
        });

        test.each([['up to date', 0], ['changed', 1]])("with a failed website that is %s, a press asks, and Try again publishes it once", async (_, edited) => {
          await open(false, undefined, edited);
          manager.setChannelError('website', 'failed');
          expect(publish().disabled).toBe(false);
          expect(publish().getAttribute('data-tooltip')).toContain('needs your answer');
          publish().click();
          await pick('Try again');
          await vi.waitFor(() => expect(callsOf('deploy_site')).toHaveLength(1));
          expect(document.querySelector('.moss-modal--confirm')).toBeNull();
        });

        test("with every network on already posted, it is disabled and says nothing is waiting", async () => {
          await open(true, { at: 'out', url: 'https://substack.example/p/1', since: null, scheduled: false });
          await vi.waitFor(() => expect(manager.getEnabledPlatforms()).toEqual(['website', 'substack']));
          expect(publish().disabled).toBe(true);
          expect(publish().getAttribute('data-tooltip')).toBe('Nothing to publish');
        });

        test("with only the website on, it is disabled and says nothing is waiting", async () => {
          await open(false);
          expect(publish().disabled).toBe(true);
          expect(publish().getAttribute('data-tooltip')).toBe('Nothing to publish');
        });

        test("with the website off too, it says no channel is selected", async () => {
          await open(false, undefined, 1);
          manager.togglePlatform('website');
          expect(manager.getEnabledPlatforms()).toEqual([]);
          expect(publish().disabled).toBe(true);
          expect(publish().getAttribute('data-tooltip')).toBe('No publish channel selected');
        });
      });

      test.each(['matters', 'substack', 'xcom', 'bluesky', 'threads', 'mastodon'])("%s, signed out: turning it off never asks, turning it on asks to sign in", async (channel) => {
        account = { state: 'signed-out', name: null };
        state.rest = { at: 'goes', second: false };
        const base = invokeMock.getMockImplementation()!;
        invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
          if (cmd === 'get_syndicator_plugins') return Promise.resolve([{ name: channel, login_capable: true }]);
          if (cmd === 'read_post_channels') return Promise.resolve([{ channel, origin: 'post', ...state }]);
          if (cmd === 'set_post_channel') { state.on = args!.on as boolean; return Promise.resolve([{ channel, origin: 'post', ...state }]); }
          return base(cmd, args);
        });
        await manager.reloadPlugins();
        onPost();
        const own = () => document.querySelector<HTMLButtonElement>(`.moss-syndication-button[data-platform="${channel}"]`)!;
        await vi.waitFor(() => expect(own().querySelector<HTMLElement>('.channel-icon-badge')?.dataset.shape).toBe('bang'));
        own().click();
        await vi.waitFor(() => expect(state.on).toBe(false));
        await new Promise((done) => setTimeout(done));
        expect(document.querySelector('.moss-modal--confirm')).toBeNull();
        own().click();
        await pick('Sign in');
        await vi.waitFor(() => expect(callsOf('connect_account')).toHaveLength(1));
        expect(state.on).toBe(true);
      });

      test("a copy refused for want of the sign-in is made due by the sign-in and sent by the next publish, not by the icon", async () => {
        account = { state: 'signed-out', name: null };
        state.rest = { ...FAILED, cause: 'auth' };
        onPost();
        await shows('bang');
        button().click();
        await pick('Sign in');
        await vi.waitFor(() => expect(callsOf('post_again')).toEqual([expect.objectContaining({ channel: 'matters', again: true })]));
        expect(now.sendOnly).not.toHaveBeenCalled();
      });

      test("a copy that failed for another reason, with nobody signed in, asks to sign in first, and signing in sends nothing", async () => {
        account = { state: 'signed-out', name: null };
        state.rest = { ...FAILED };
        onPost();
        await vi.waitFor(() => expect(callsOf('channel_account').length).toBeGreaterThan(0));
        button().click();
        await pick('Sign in');
        await vi.waitFor(() => expect(callsOf('connect_account')).toHaveLength(1));
        await vi.waitFor(() => expect(callsOf('post_again')).toHaveLength(1));
        expect(now.sendOnly).not.toHaveBeenCalled();
      });

      test("choices refused while the channel is being sent show their message once, not once per press", async () => {
        const base = invokeMock.getMockImplementation()!;
        invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
          cmd === 'set_post_channel' ? Promise.reject(new Error('its copies are being sent')) : base(cmd, args));
        document.body.insertAdjacentHTML('beforeend', '<div id="moss-toast-container"></div>');
        state.rest = { at: 'goes', second: false };
        state.on = false;
        onPost();
        await shows(undefined);
        for (let i = 0; i < 3; i++) {
          button().click();
          await vi.waitFor(() => expect(callsOf('set_post_channel')).toHaveLength(i + 1));
          await new Promise((done) => setTimeout(done, 20));
        }
        expect([...document.querySelectorAll('#moss-toast-container > *')].filter((t) => t.textContent?.includes("couldn't be saved"))).toHaveLength(1);
      });

      test("a click on a failed copy before the account is read waits for it, and never asks about the failure when signed out", async () => {
        let finish!: (answer: unknown) => void;
        const base = invokeMock.getMockImplementation()!;
        invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
          cmd === 'channel_account' ? new Promise((resolve) => { finish = resolve; }) : base(cmd, args));
        state.rest = { ...FAILED };
        onPost();
        await vi.waitFor(() => expect(finish).toBeDefined());
        button().click();
        await new Promise((done) => setTimeout(done));
        expect(document.querySelector('.moss-modal--confirm')).toBeNull();
        finish({ state: 'signed-out', name: null });
        await pick('Sign in');
        expect([...document.querySelectorAll('.moss-modal--confirm button')].map((b) => b.textContent)).not.toContain('Try again');
      });

      test.each([['signed-out'], ['no-account']])("a sign-in window closed without signing in sends nothing and leaves the mark amber: %s", async (left) => {
        const opened = vi.fn();
        manager.setSettingsClickHandler(opened);
        account = { state: left, name: null };
        closed = true;
        state.rest = { ...FAILED, cause: 'auth' };
        onPost();
        await shows('bang');
        const asked = callsOf('channel_account').length;
        button().click();
        await pick('Sign in');
        await vi.waitFor(() => expect(callsOf('channel_account')).toHaveLength(asked + 1));
        await new Promise((done) => setTimeout(done));
        expect(now.sendOnly).not.toHaveBeenCalled();
        expect(opened).not.toHaveBeenCalled();
        expect(shape()).toBe('bang');
      });

      test("a sign-in whose account can't be read counts as one", async () => {
        account = { state: 'signed-out', name: null };
        state.rest = { ...FAILED, cause: 'auth' };
        onPost();
        await shows('bang');
        account = null;
        closed = true;
        button().click();
        await pick('Sign in');
        await vi.waitFor(() => expect(callsOf('post_again')).toEqual([expect.objectContaining({ channel: 'matters', again: true })]));
        expect(now.sendOnly).not.toHaveBeenCalled();
      });

      describe("an answer that arrives after the person moved on", () => {
        /** Hold each call of `cmd` that `when` picks until released; `release` answers with `answer`, or as the fake would have. */
        const hold = (cmd: string, when: (args?: Record<string, unknown>) => boolean = () => true) => {
          const held: Array<(answer?: unknown) => void> = [];
          const base = invokeMock.getMockImplementation()!;
          invokeMock.mockImplementation((c: string, args?: Record<string, unknown>) =>
            c === cmd && when(args)
              ? new Promise((resolve) => held.push((answer) => resolve(answer === undefined ? base(c, args) : answer)))
              : base(c, args));
          return {
            waiting: () => vi.waitFor(() => expect(held.length).toBeGreaterThan(0)),
            release: (answer?: unknown) => held.splice(0).forEach((go) => go(answer)),
          };
        };
        const tick = () => new Promise((done) => setTimeout(done, 20));
        const otherPost = () => eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: 'posts/other', sourcePath: '/site/posts/other.md', isArticle: true, syndicated: [], takeover: null });

        test("turning a channel off while its account is read asks nothing", async () => {
          state.on = false;
          state.rest = { at: 'goes', second: false };
          onPost();
          await shows(undefined);
          const reading = hold('channel_account');
          button().click();
          await reading.waiting();
          const leaving = hold('set_post_channel', (args) => !args?.on);
          button().click();
          await leaving.waiting();
          reading.release({ state: 'signed-out', name: null });
          await tick();
          expect(document.querySelector('.moss-modal--confirm')).toBeNull();
          leaving.release();
          await vi.waitFor(() => expect(state.on).toBe(false));
        });

        test("leaving a copy out while its sign-in is open sends nothing", async () => {
          account = { state: 'signed-out', name: null };
          state.rest = { ...FAILED, cause: 'auth' };
          onPost();
          await shows('bang');
          const signing = hold('connect_account');
          button().click();
          await pick('Sign in');
          await signing.waiting();
          const leaving = hold('set_post_channel', (args) => !args?.on);
          button().click();
          await pick('Leave out');
          await leaving.waiting();
          account = { state: 'signed-in', name: null, verified_id: 'synthetic' };
          signing.release(null);
          await tick();
          expect(now.sendOnly).not.toHaveBeenCalled();
          leaving.release();
        });

        test("a sign-in that ends after the page was left and opened again sends nothing", async () => {
          account = { state: 'signed-out', name: null };
          state.rest = { ...FAILED, cause: 'auth' };
          onPost();
          await shows('bang');
          const signing = hold('connect_account');
          button().click();
          await pick('Sign in');
          await signing.waiting();
          otherPost();
          onPost();
          await shows('bang');
          account = { state: 'signed-in', name: null, verified_id: 'synthetic' };
          signing.release(null);
          await tick();
          expect(now.sendOnly).not.toHaveBeenCalled();
          expect(document.querySelector('.moss-modal--confirm')).toBeNull();
        });


        test("a sign-in finished elsewhere turns an amber copy green without opening the page again", async () => {
          account = { state: 'signed-out', name: null };
          state.rest = { at: 'goes', second: false };
          onPost();
          await shows('bang');
          account = { state: 'signed-in', name: null, verified_id: 'synthetic' };
          fireMossEvent('SignInClosing', { panel: 'sign-in' });
          await shows('dot');
        });
      });

      test.each([[null], [{ state: 'unread', name: null, bound: true, why: null }]])("an account that could not be read is not amber: %j", async (answer) => {
        account = answer;
        state.rest = { at: 'goes', second: false };
        onPost();
        await vi.waitFor(() => expect(callsOf('channel_account')).toHaveLength(1));
        await shows('dot');
      });

      test("the account is asked again once settings close, and never where nothing is to send", async () => {
        onPost();
        await shows('check');
        expect(callsOf('channel_account')).toEqual([]);
        state.rest = { at: 'goes', second: false };
        manager.refreshChannels();
        await shows('dot');
        account = { state: 'no-account' };
        eventBus.emit(Events.SETTINGS_MODAL_CLOSED, {});
        await shows('bang');
      });
    });

    test("a channel that cannot take the page says the engine's reason and offers no toggle", async () => {
      const reason = 'the page is reached only by its link (`search_engines: false`)';
      const readChannels = invokeMock.getMockImplementation()!;
      invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
        cmd === 'read_post_channels'
          ? Promise.resolve([{ channel: 'matters', on: false, origin: 'unavailable', reason, rest: OUT, edit_goes: false }])
          : readChannels(cmd, args));
      onPost();
      await vi.waitFor(() => expect(button().classList.contains('syndicator-disabled')).toBe(true));
      expect(button().getAttribute('data-tooltip')).toBe(`Matters · ${reason}`);
      expect(button().getAttribute('aria-label')).toBe(`Matters · ${reason}`);

      button().click();
      await Promise.resolve();
      expect(callsOf('set_post_channel')).toEqual([]);
      expect(manager.isEnabled('matters')).toBe(false);

      invokeMock.mockImplementation(readChannels);
      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(button().classList.contains('syndicator-disabled')).toBe(false));
      expect(button().getAttribute('data-tooltip')).not.toContain(reason);
    });

    test("the publish button hears which of the post's places a publish would still send to", async () => {
      let due: string[] | undefined;
      const unsub = eventBus.on(Events.SYNDICATION_STATE_CHANGED, (data: { copiesDue?: string[] }) => { due = data.copiesDue; });
      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(due).toEqual(['matters']));
      chosen.set('matters', 'copied');
      onPost();
      await vi.waitFor(() => expect(due).toEqual([]));
      onFolder();
      await vi.waitFor(() => expect(due).toEqual([]));
      unsub();
    });

    test("with the website up to date, a send to a green channel leaves the website home", async () => {
      let going: string[] | undefined;
      const unsub = eventBus.on(Events.SYNDICATION_STATE_CHANGED, (data: { enabledPlatforms: string[] }) => { going = data.enabledPlatforms; });
      manager.setSite(true, new Set());
      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(going).toEqual(['matters']));
      manager.setSite(false, new Set(['posts/hello.md']));
      await vi.waitFor(() => expect(going).toEqual(['website', 'matters']));
      unsub();
    });

    test("a click on a post writes the post, by its path in the folder, and paints the answer", async () => {
      onPost();
      await vi.waitFor(() => expect(callsOf('read_post_channels').length).toBeGreaterThan(0));
      button().click();
      await vi.waitFor(() => expect(manager.isEnabled('matters')).toBe(true));
      expect(callsOf('set_post_channel')).toEqual([expect.objectContaining({ folderPath: '/site', source: 'posts/hello.md', channel: 'matters', on: true })]);
    });

    test("a slower read never paints over the page that replaced it", async () => {
      let answerFirst!: (v: unknown) => void;
      const answers = invokeMock.getMockImplementation()!;
      invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'read_post_channels' && !answerFirst) return new Promise((resolve) => { answerFirst = resolve; });
        return answers(cmd, args);
      });
      onPost();
      await vi.waitFor(() => expect(answerFirst).toBeDefined());
      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(manager.isEnabled('matters')).toBe(true));
      answerFirst([]);
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(manager.isEnabled('matters')).toBe(true);
    });

    test("a folder's page, the home page included, greys a network the way it greys the email, and a click writes nothing", async () => {
      onPost();
      await vi.waitFor(() => expect(button().classList.contains('syndicator-disabled')).toBe(false));
      onFolder();
      await vi.waitFor(() => expect(button().classList.contains('syndicator-disabled')).toBe(true));
      expect(button().getAttribute('data-tooltip')).toBe(t('pubmgr.channel.tooltip.navigateToArticle'));
      button().click();
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(callsOf('set_post_channel')).toEqual([]);
      expect(manager.isEnabled('matters')).toBe(false);
    });
  });

  describe("Website-only (no syndicators)", () => {
    // No syndicator buttons in the container. The old sole-channel special
    // case (click = open settings, neutral visuals, forced-enabled) was
    // removed with the corner 3-dot: the pill's persistent gear owns the
    // settings entry, so the website button is an honest toggle everywhere.
    let soleManager: PublicationManager;

    beforeEach(async () => {
      // Reset invoke mock to default (no syndicator plugins) — the Syndication
      // Status Badge block overrides this to return a matters plugin, and
      // vi.clearAllMocks() only clears call counts, not the implementation.
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === 'get_syndicator_plugins') return Promise.resolve([]);
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(false);
        return Promise.resolve();
      });

      // Override DOM with empty syndicator container
      document.body.innerHTML = `
        <div class="moss-control-panel" id="moss-panel">
          <button
            class="moss-syndication-button moss-syndication-button-primary"
            data-platform="website"
            data-tooltip="Website"
            aria-label="Website"
          >
          </button>
          <div class="moss-syndication-buttons" id="moss-syndication-buttons">
            <!-- Empty: no syndicator plugins installed -->
          </div>
        </div>
      `;

      soleManager = new PublicationManager('moss-syndication-buttons');
    });

    afterEach(() => {
      soleManager.destroy();
    });

    test("clicking website button toggles even with no syndicators", async () => {
      const settingsHandler = vi.fn();
      soleManager.setSettingsClickHandler(settingsHandler);
      await soleManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;

      // Default: website enabled, shown with toggle visuals
      expect(soleManager.isEnabled('website')).toBe(true);
      expect(websiteButton.classList.contains('enabled')).toBe(true);

      // Click toggles (no settings shortcut anymore — the gear covers that)
      websiteButton.click();
      expect(settingsHandler).not.toHaveBeenCalled();
      expect(soleManager.isEnabled('website')).toBe(false);
    });

    test("SYNDICATION_STATE_CHANGED event includes website by default", async () => {
      await soleManager.initialize();

      let capturedPlatforms: string[] = [];
      const unsub = eventBus.on(Events.SYNDICATION_STATE_CHANGED, (data: any) => {
        capturedPlatforms = data.enabledPlatforms;
      });

      // Trigger applyStates via a preview URL change
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });

      expect(capturedPlatforms).toContain('website');
      unsub();
    });

    test("right-click still reaches settings with no syndicators", async () => {
      const settingsHandler = vi.fn();
      soleManager.setSettingsClickHandler(settingsHandler);
      await soleManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;
      websiteButton.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));

      expect(settingsHandler).toHaveBeenCalledWith('website');
    });
  });

  describe("togglePlatform does not call backend (in-memory only)", () => {
    test("togglePlatform does NOT invoke any Tauri command for website platform", async () => {
      // Re-mock invoke to throw so any accidental backend call blows up loudly.
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_syndicator_plugins") return [];
        if (cmd === "is_builtin_channel_installed") return false;
        // Any other command (toggle_syndicator_hook etc) should throw
        throw new Error(`per-page toggle must not call the backend (got: ${cmd})`);
      });

      await publicationManager.initialize();

      // Replace mock with a strict thrower now that initialize is done
      const backendCall = vi.fn(async (cmd: string) => {
        throw new Error(`per-page toggle must not call the backend (got: ${cmd})`);
      });
      vi.mocked(invoke).mockImplementation(backendCall as typeof invoke);

      // togglePlatform is now synchronous — no await needed
      publicationManager.togglePlatform("website");

      // Should not have called the backend at all
      expect(backendCall).not.toHaveBeenCalled();
    });

    test("togglePlatform updates in-memory state without backend call", async () => {
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_syndicator_plugins") return [];
        if (cmd === "is_builtin_channel_installed") return false;
        return undefined;
      });

      await publicationManager.initialize();
      vi.mocked(invoke).mockClear();

      const before = publicationManager.isEnabled("website");
      publicationManager.togglePlatform("website");
      expect(publicationManager.isEnabled("website")).toBe(!before);

      // Still no backend calls
      expect(vi.mocked(invoke)).not.toHaveBeenCalled();
    });
  });

  describe("Multi-Channel Regressions", () => {
    // Verify that existing toggle behavior is preserved when syndicators are present.
    // Uses the default DOM from the outer beforeEach (has test-syndicator).

    test("clicking website button toggles when syndicators exist", async () => {
      await publicationManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;
      expect(publicationManager.isEnabled('website')).toBe(true);

      websiteButton.click();
      expect(publicationManager.isEnabled('website')).toBe(false);

      websiteButton.click();
      expect(publicationManager.isEnabled('website')).toBe(true);
    });

    test("website button shows a dot when enabled with syndicators", async () => {
      await publicationManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;

      // Website defaults to enabled — badge mounted in the channel icon
      expect(websiteButton.classList.contains('enabled')).toBe(true);
      expect(websiteButton.querySelector('.channel-icon-badge--dot')).not.toBeNull();
    });

    test("website tooltip names the channel (not 'Website settings') with syndicators", async () => {
      await publicationManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;
      expect(websiteButton.getAttribute('data-tooltip')).toContain('Website');
    });
  });

  describe("Settings accessible on disabled syndicator buttons", () => {
    test("right-clicking a disabled syndicator still triggers settings handler", async () => {
      await publicationManager.initialize();

      const settingsHandler = vi.fn();
      publicationManager.setSettingsClickHandler(settingsHandler);

      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]') as HTMLButtonElement;

      // Navigate away from article to trigger disabled state
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });

      // Verify button is visually disabled
      expect(syndicatorButton.classList.contains('syndicator-disabled')).toBe(true);

      // Right-click the disabled button
      syndicatorButton.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));

      // Settings handler should still fire even though syndicator is disabled
      expect(settingsHandler).toHaveBeenCalledWith('test-syndicator');
    });

    test("clicking disabled syndicator button (not settings) does NOT toggle platform", async () => {
      await publicationManager.initialize();

      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]') as HTMLButtonElement;

      // Navigate away from article to trigger disabled state
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });

      // Verify button is visually disabled
      expect(syndicatorButton.classList.contains('syndicator-disabled')).toBe(true);

      // Record current state
      const stateBefore = publicationManager.isEnabled('test-syndicator');

      // Click the button body (not the settings icon)
      syndicatorButton.click();

      // State should NOT have changed
      expect(publicationManager.isEnabled('test-syndicator')).toBe(stateBefore);
    });

    test("re-enabling syndicator removes disabled class and allows toggle again", async () => {
      await publicationManager.initialize();

      const syndicatorButton = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]') as HTMLButtonElement;

      // Disable by navigating away
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/about',
        sourcePath: null,
        isArticle: false,
      });
      expect(syndicatorButton.classList.contains('syndicator-disabled')).toBe(true);

      // Re-enable by navigating to article
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/posts/hello',
        sourcePath: '/path/to/posts/hello.md',
        isArticle: true,
      });
      expect(syndicatorButton.classList.contains('syndicator-disabled')).toBe(false);
      expect(syndicatorButton.disabled).toBe(false);

      // Should be able to toggle now
      (publicationManager as unknown as { folderPath: string }).folderPath = '/path/to';
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation((cmd: string, args?: Record<string, unknown>) => Promise.resolve(cmd === 'set_post_channel' ? [{ channel: args!.channel, on: args!.on, origin: 'post', rest: { at: 'goes', second: false }, edit_goes: true }] : []) as never);
      const stateBefore = publicationManager.isEnabled('test-syndicator');
      syndicatorButton.click();
      await vi.waitFor(() => expect(publicationManager.isEnabled('test-syndicator')).toBe(!stateBefore));
    });
  });

  describe("Email icon re-derives on article switch", () => {
    /**
     * `applyButtonState` reads `state.email` to paint
     * the icon, but `state.email` is never re-synced from the per-article map
     * when the user navigates between articles. Toggling icon on article A,
     * navigating to B, then back to A leaves the icon stuck on A's last
     * toggled value across the round-trip — the UI no longer communicates
     * what the publish path will actually do.
     *
     * These tests exercise the re-derive seam in `setupPreviewUrlListener`:
     *   - Touched article: icon mirrors the stored toggle value.
     *   - Untouched article: icon restores the channel install default.
     */
    let emailManager: PublicationManager;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      // `get_article_email_defaults` is invoked via the camelCase wrapper in
      // bindings.ts → `TAURI_INVOKE("get_article_email_defaults", ...)`, so
      // intercept by the snake-case command name. Each URL maps to its own
      // article_path so the in-memory map keys differently per article.
      vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) => {
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([{
            name: 'email',
            version: '1.0.0',
            capabilities: ['syndicate'],
          }]);
        }
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'load_plugin_icon') return Promise.reject(new Error('no icon'));
        if (cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        if (cmd === 'get_article_email_defaults') {
          // Mirror sourcePath into article_path so each navigation keys a
          // distinct entry in channel-icon-state's per-article map.
          // NOTE: the binding calls TAURI_INVOKE("get_article_email_defaults",
          // { folderPath, sourcePath }) — `urlPath` was never in the payload
          // so `payload?.urlPath` always yielded '' (collapsing all articles
          // onto the same map key and breaking the per-article isolation).
          const sourcePath: string = payload?.sourcePath ?? '';
          return Promise.resolve({
            title: 'T',
            preview: 'P',
            article_path: sourcePath.replace(/^\//, ''),
          });
        }
        // email-tab tooltip / email policy lookups — return defaults so the
        // refresh doesn't crash the test path. `email_get_send_mode` is
        // wrapped by the binding as `{status:"ok",data:<raw>}`, so the raw
        // payload must be a valid EmailSendMode (not null).
        if (cmd === 'email_list_subscribers') return Promise.resolve([]);
        if (cmd === 'email_unfinished_sends') return Promise.resolve([]);
        // `email_article_lamp` is wrapped by the binding as `{status:"ok",data:<raw>}`
        // → raw must be a valid ArticleLamp. Neither sent nor drafted, so an
        // armed (toggled-on) icon resolves through the "armed" lamp state.
        if (cmd === 'email_article_lamp') return Promise.resolve({ has_draft: false, sent: false });
        return Promise.resolve();
      });

      // Reset the per-article icon-state Map between tests.
      const { resetEmailIconState } = await import('../../email/channel-icon-state');
      resetEmailIconState();

      // Same DOM as the outer describe (website + test-syndicator) so the
      // sole-channel branch isn't hit; the email button gets added inside
      // the syndication container.
      document.body.innerHTML = `
        <div class="moss-control-panel" id="moss-panel">
          <button
            class="moss-syndication-button moss-syndication-button-primary"
            data-platform="website"
            data-tooltip="Website"
          >
          </button>
          <div class="moss-syndication-buttons" id="moss-syndication-buttons"></div>
        </div>
      `;

      emailManager = new PublicationManager('moss-syndication-buttons');
      // setFolderPath BEFORE initialize so loadPluginButtons can run first;
      // the URL listener needs `folderPath` set for syncEmailIconStateForCurrentArticle
      // to fire.
      emailManager.setFolderPath('/tmp/project');
      await emailManager.initialize();
    });

    afterEach(() => {
      emailManager.destroy();
    });

    test("untouched articles default email off; toggling arms per-article", async () => {
      // Land on article A (untouched) → email defaults OFF (website-only default).
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/posts/a.html',
        sourcePath: '/path/to/posts/a.md',
        isArticle: true,
        syndicated: [],
      });
      for (let i = 0; i < 6; i++) await Promise.resolve();
      // A is untouched → install default is now false.
      expect(emailManager.isEnabled('email')).toBe(false);

      // User toggles email ON for A.
      emailManager.togglePlatform('email');
      for (let i = 0; i < 4; i++) await Promise.resolve();
      expect(emailManager.isEnabled('email')).toBe(true);

      // Navigate to article B (untouched) → restores the OFF default.
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/posts/b.html',
        sourcePath: '/path/to/posts/b.md',
        isArticle: true,
        syndicated: [],
      });
      for (let i = 0; i < 6; i++) await Promise.resolve();
      expect(emailManager.isEnabled('email')).toBe(false);

      // Navigate back to article A (touched) → mirrors the stored ON value.
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/posts/a.html',
        sourcePath: '/path/to/posts/a.md',
        isArticle: true,
        syndicated: [],
      });
      for (let i = 0; i < 6; i++) await Promise.resolve();
      expect(emailManager.isEnabled('email')).toBe(true);

      // Skip on another post leaves this one's chip; Skip on this one turns it off.
      emailManager.skipEmail('path/to/posts/b.md');
      expect(emailManager.isEnabled('email')).toBe(true);
      emailManager.skipEmail('path/to/posts/a.md');
      expect(emailManager.isEnabled('email')).toBe(false);
      expect(getEmailIconState('path/to/posts/a.md')).toBe(false);
    });

    test("an armed email channel shows the same outline ring as every other selected channel (not a filled dot)", async () => {
      // Regression: email's "selected/armed" state must not render a filled
      // accent dot while every other selected channel renders an outline ring.
      // Both are the "armed" state and must resolve to the identical badge.
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: '/posts/a.html',
        sourcePath: '/path/to/posts/a.md',
        isArticle: true,
        syndicated: [],
      });
      for (let i = 0; i < 8; i++) await Promise.resolve();

      // Arm email for this article.
      emailManager.togglePlatform('email');
      for (let i = 0; i < 8; i++) await Promise.resolve();
      expect(emailManager.isEnabled('email')).toBe(true);

      const emailButton = document.querySelector(
        '.moss-syndication-button[data-platform="email"]',
      ) as HTMLButtonElement;
      const badge = emailButton.querySelector('.channel-icon-badge');
      expect(badge).not.toBeNull();
      // As a network that goes out is marked.
      expect(badge!.classList.contains('channel-icon-badge--dot')).toBe(true);
    });

    // Whether the newsletter went out is behind an IPC call.
    describe('the same four states, resolved through IPC', () => {
      const emailBadge = () =>
        document
          .querySelector('.moss-syndication-button[data-platform="email"]')
          ?.querySelector('.channel-icon-badge') as HTMLElement | null;
      const settle = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };

      test('an unselected email chip has no badge, whatever the backend says', async () => {
        const { invoke } = await import('../../../platform/invoke');
        const base = vi.mocked(invoke).getMockImplementation()!;
        // The backend says this article WAS sent — the strongest possible
        // "paint me a dot" answer. Selection still outranks it.
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) =>
          cmd === 'email_article_lamp'
            ? Promise.resolve({ has_draft: true, sent: true })
            : base(cmd, payload));

        await settle();
        expect(emailManager.isEnabled('email')).toBe(false);
        expect(emailBadge()).toBeNull();
      });

      test('a sent article fills the dot; an unsent one stays a ring', async () => {
        const { invoke } = await import('../../../platform/invoke');
        const base = vi.mocked(invoke).getMockImplementation()!;
        const navigate = async (urlPath: string) => {
          eventBus.emit(Events.PREVIEW_URL_CHANGED, {
            pending: null,
            urlPath, sourcePath: `/path/to${urlPath.replace('.html', '.md')}`,
            isArticle: true, syndicated: [],
          });
          await settle();
        };

        // The default mock answers `sent: false` — selected, nothing sent yet.
        await navigate('/posts/a.html');
        emailManager.togglePlatform('email');
        await settle();
        expect(emailBadge()?.dataset.shape).toBe('dot');

        // Same channel, an article the backend says already went out.
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) =>
          cmd === 'email_article_lamp'
            ? Promise.resolve({ has_draft: false, sent: true })
            : base(cmd, payload));
        await navigate('/posts/b.html');
        emailManager.togglePlatform('email');
        await settle();
        expect(emailBadge()?.dataset.shape).toBe('check');
      });

      test('returning to a seen article paints its cached lamp before the IPC answers', async () => {
        const { invoke } = await import('../../../platform/invoke');
        const base = vi.mocked(invoke).getMockImplementation()!;
        const navigate = async (urlPath: string) => {
          eventBus.emit(Events.PREVIEW_URL_CHANGED, {
            pending: null,
            urlPath, sourcePath: `/path/to${urlPath.replace('.html', '.md')}`,
            isArticle: true, syndicated: [],
          });
          await settle();
        };

        // First visit: the backend says sent → dot, and the answer is cached.
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) =>
          cmd === 'email_article_lamp'
            ? Promise.resolve({ has_draft: false, sent: true })
            : base(cmd, payload));
        await navigate('/posts/a.html');
        emailManager.togglePlatform('email');
        await settle();
        expect(emailBadge()?.dataset.shape).toBe('check');

        // Return with the lamp query hanging: the cache must answer — a blink
        // to the hollow ring here is the bug this cache exists to prevent.
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) =>
          cmd === 'email_article_lamp' ? new Promise(() => {}) : base(cmd, payload));
        await navigate('/posts/b.html');
        await navigate('/posts/a.html');
        expect(emailBadge()?.dataset.shape).toBe('check');
      });

      test("the chip counts the readers a send of this post reaches, as the receipt does", async () => {
        const { invoke } = await import('../../../platform/invoke');
        const base = vi.mocked(invoke).getMockImplementation()!;
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) => {
          if (cmd === 'email_list_subscribers') {
            return Promise.resolve([
              { email: 'a@example.org', status: 'confirmed', scope: 'en' },
              { email: 'b@example.org', status: 'confirmed', scope: 'zh' },
            ]);
          }
          if (cmd === 'email_site_langs') return Promise.resolve([{ scope: 'en', lang: 'English' }, { scope: 'zh', lang: '中文' }]);
          return base(cmd, payload);
        });
        eventBus.emit(Events.PREVIEW_URL_CHANGED, {
          pending: null, urlPath: '/zh/a.html', sourcePath: '/zh/a.md',
          isArticle: true, syndicated: [],
        });
        emailManager.togglePlatform('email');
        const tip = () => document.querySelector('.moss-syndication-button[data-platform="email"]')?.getAttribute('data-tooltip') ?? '';
        await vi.waitFor(() => expect(tip()).toContain(t('pubmgr.email.tooltip.scopeOne', { scope: 'zh', count: 1 })));
      });

      test('a failed send turns the email chip amber, and says so in words', async () => {
        eventBus.emit(Events.PREVIEW_URL_CHANGED, { pending: null, urlPath: '/posts/a.html', sourcePath: '/path/to/posts/a.md', isArticle: true, syndicated: [] });
        await settle();
        emailManager.togglePlatform('email');
        await settle();

        emailManager.setChannelError('email', 'failed');
        await settle();
        const badge = emailBadge();
        expect(badge?.dataset.shape).toBe('bang');
        expect(badge?.classList.contains('channel-icon-badge--attention')).toBe(true);
        // The audience tooltip is written by a different, async path. It must
        // not be the last writer, or an amber dot ends up captioned "0
        // subscribers" and names nothing.
        const tooltip = document
          .querySelector('.moss-syndication-button[data-platform="email"]')
          ?.getAttribute('data-tooltip');
        expect(tooltip).toContain(' · ');

        emailManager.clearChannelError('email');
        await settle();
        expect(emailBadge()?.classList.contains('channel-icon-badge--attention')).toBe(false);
      });
    });
  });

  describe("a channel that came with the folder and waits for consent", () => {
    // The trust dialog and the catalog tile allow a plugin; the rail must
    // follow, and its question must have an answer on the rail itself.
    let manager: PublicationManager;
    let allowed = false;
    let iconDelay: Promise<void> = Promise.resolve();
    const substacks = () =>
      document.querySelectorAll<HTMLButtonElement>('.moss-syndication-button[data-platform="substack"]');
    const substack = () => substacks()[0];
    const waiting: CarriedPlugin = { id: "substack", display_name: "Substack", deploys: false, waiting: true };

    beforeEach(async () => {
      allowed = false;
      iconDelay = Promise.resolve();
      localStorage.clear();
      document.body.insertAdjacentHTML("beforeend", `<button id="moss-plugins-chip" hidden></button>`);
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'get_syndicator_plugins') {
          return [
            {
              name: 'substack',
              version: '0.1.0',
              capabilities: ['syndicate'],
              refusal: allowed ? null : { kind: 'untrusted' },
            },
          ];
        }
        if (cmd === 'read_post_channels') return [];
        if (cmd === 'get_channel_icon') {
          await iconDelay;
          throw new Error('no icon');
        }
        return undefined;
      });
      trustCommands.setFolderTrust.mockReset().mockImplementation(async (trusted: boolean) => {
        allowed = trusted;
        return { status: "ok", data: null };
      });
      trustCommands.getFolderTrust.mockReset().mockImplementation(async () => ({
        status: "ok",
        data: { answer: allowed, plugins: [{ ...waiting, waiting: !allowed }] },
      }));

      manager = new PublicationManager('moss-syndication-buttons');
      await manager.initialize();
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: "/notes/one/",
        isArticle: true,
        sourcePath: "/tmp/one.md",
        syndicated: [],
      });
    });

    afterEach(() => {
      manager.destroy();
      resetFolderTrust();
    });

    test("is lifted on the rail as soon as the folder is trusted, without reopening it", async () => {
      expect(substack().classList.contains('syndicator-disabled')).toBe(true);

      await setTrust(true);
      await vi.waitFor(() => expect(substack().classList.contains('syndicator-disabled')).toBe(false));
      expect(substack().hasAttribute('data-tooltip-style')).toBe(false);
      expect(substack().getAttribute('aria-label')).toBe(substack().getAttribute('data-tooltip'));
    });

    test("asks the folder's question when clicked, after the first ask was declined", async () => {
      const cancel = () => document.querySelector<HTMLButtonElement>('.moss-modal-actions [data-action="cancel"]');
      askAtOpen({ answer: null, plugins: [waiting] });
      await vi.waitFor(() => expect(cancel()).not.toBeNull());
      cancel()!.click();
      await vi.waitFor(() => expect(trustCommands.setFolderTrust).toHaveBeenCalledWith(false));
      await vi.waitFor(() => expect(cancel()).toBeNull());

      substack().click();
      await vi.waitFor(() => expect(cancel()).not.toBeNull());
      cancel()!.click();
    });

    test("keeps one button per channel when a folder switch and a trust change reload together", async () => {
      // A channel the rail does not have yet, so both reloads would add it.
      substack().remove();
      let release!: () => void;
      iconDelay = new Promise((r) => { release = r; });
      const reload = manager.reloadPlugins();
      resetFolderTrust();
      release();
      await reload;
      await vi.waitFor(() => expect(substacks()).toHaveLength(1));
      await new Promise((r) => setTimeout(r, 0));
      expect(substacks()).toHaveLength(1);
    });
  });

  describe("a channel the registry withdrew", () => {
    // The rail is the surface the user actually watches. Dropping a revoked
    // channel from it makes their publish button vanish mid-session with the
    // explanation living in a Settings tab they have no reason to open.
    let manager: PublicationManager;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([
            {
              name: 'matters',
              version: '1.0.0',
              capabilities: ['syndicate'],
              refusal: { kind: 'revoked', reason: 'leaked reader email addresses' },
            },
            { name: 'github', version: '1.0.0', capabilities: ['syndicate'] },
          ]);
        }
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        return Promise.resolve();
      });

      manager = new PublicationManager('moss-syndication-buttons');
      await manager.initialize();
    });

    afterEach(() => manager.destroy());

    test("is still on the rail, disabled, and says why — while its neighbours are untouched", () => {
      const matters = document.querySelector<HTMLButtonElement>(
        '.moss-syndication-button[data-platform="matters"]',
      );
      const github = document.querySelector<HTMLButtonElement>(
        '.moss-syndication-button[data-platform="github"]',
      );
      expect(matters, "the button is disabled, never removed").not.toBeNull();

      expect(matters!.classList.contains('syndicator-disabled')).toBe(true);
      expect(github!.classList.contains('syndicator-disabled')).toBe(false);

      // On both the sighted and the assistive channel: the default label says
      // "toggle syndication", an action this button no longer performs.
      const expected =
        'Matters was withdrawn by the plugin registry and will not run: leaked reader email addresses';
      expect(matters!.getAttribute('data-tooltip')).toBe(expected);
      expect(matters!.getAttribute('aria-label')).toBe(expected);
    });

    test("cannot be toggled by clicking it", () => {
      const matters = document.querySelector<HTMLButtonElement>(
        '.moss-syndication-button[data-platform="matters"]',
      )!;
      matters.click();
      expect(matters.classList.contains('enabled')).toBe(false);
    });
  });

  describe("a channel built for a newer moss", () => {
    // The same vanishing button, for the other reason the loader refuses: the
    // rail asked only about withdrawal, so a plugin whose min_moss_version
    // outran the host disappeared with no sentence anywhere.
    let manager: PublicationManager;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([
            {
              name: 'matters',
              version: '2.0.0',
              capabilities: ['syndicate'],
              refusal: { kind: 'incompatible', needs: '99.0.0', host: '0.11.7' },
            },
          ]);
        }
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        return Promise.resolve();
      });

      manager = new PublicationManager('moss-syndication-buttons');
      await manager.initialize();
    });

    afterEach(() => manager.destroy());

    test("is disabled with its own sentence, not the withdrawal one", () => {
      const matters = document.querySelector<HTMLButtonElement>(
        '.moss-syndication-button[data-platform="matters"]',
      );
      expect(matters, "the button is disabled, never removed").not.toBeNull();
      expect(matters!.classList.contains('syndicator-disabled')).toBe(true);

      // The sentence itself is asserted once, in the catalog suite where it is
      // composed. What is the rail's own to get wrong is that both attributes
      // carry it, and that it is the floor sentence rather than the withdrawal.
      const tooltip = matters!.getAttribute('data-tooltip')!;
      expect(tooltip).toContain('needs moss 99.0.0');
      expect(tooltip).not.toContain('withdrawn');
      expect(matters!.getAttribute('aria-label')).toBe(tooltip);
    });
  });

  describe("a channel moss does not ship", () => {
    // The rail resolved every name through `channelName(id)` alone. A plugin
    // installed from the registry can have no `channels.name.<id>` key, so it
    // wore a Title-Cased id and logged a missing-key warning on every render —
    // a bug report for a channel behaving exactly as designed.
    let manager: PublicationManager;
    let warn: ReturnType<typeof vi.spyOn>;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([
            {
              name: 'stranger',
              version: '1.0.0',
              capabilities: ['syndicate'],
              display_name: 'Stranger Publishing',
              refusal: { kind: 'revoked', reason: 'withdrawn' },
            },
          ]);
        }
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        return Promise.resolve();
      });

      warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
      manager = new PublicationManager('moss-syndication-buttons');
      await manager.initialize();
    });

    afterEach(() => {
      warn.mockRestore();
      manager.destroy();
    });

    test("wears the publisher's name, not a Title-Cased id, and warns about nothing", () => {
      const stranger = document.querySelector<HTMLButtonElement>(
        '.moss-syndication-button[data-platform="stranger"]',
      )!;
      // Read off the refusal tooltip because that is where the rail spells a
      // channel's name out: "Stranger" is what the id Title-Cases to, so this
      // fails against the one-argument resolver.
      expect(stranger.getAttribute('data-tooltip')).toContain('Stranger Publishing');
      expect(warn).not.toHaveBeenCalledWith(
        expect.stringContaining('channels.name.stranger'),
      );
    });
  });

  describe("website-only selection default", () => {
    let mgr: PublicationManager;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      // Installed syndicator present — proves the default is unselected even
      // when the channel IS installed.
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([
            { name: 'matters', version: '1.0.0', capabilities: ['syndicate'] },
          ]);
        }
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'load_plugin_icon') return Promise.reject(new Error('no icon'));
        if (cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        return Promise.resolve();
      });

      document.body.innerHTML = `
        <div class="moss-control-panel" id="moss-panel">
          <button
            class="moss-syndication-button moss-syndication-button-primary"
            data-platform="website"
            data-tooltip="Website"
          >
          </button>
          <div class="moss-syndication-buttons" id="moss-syndication-buttons"></div>
        </div>
      `;

      mgr = new PublicationManager('moss-syndication-buttons');
      await mgr.initialize();
    });

    afterEach(() => {
      mgr.destroy();
    });

    test("website is selected and installed syndicators are unselected by default", () => {
      expect(mgr.isEnabled('website')).toBe(true);
      expect(mgr.isEnabled('matters')).toBe(false);
    });

    test("an installed syndicator button has no enabled class and no badge by default", () => {
      const mattersButton = document.querySelector(
        '.moss-syndication-button[data-platform="matters"]',
      ) as HTMLButtonElement;
      expect(mattersButton).not.toBeNull();
      expect(mattersButton.classList.contains('enabled')).toBe(false);
      expect(mattersButton.querySelector('.channel-icon-badge')).toBeNull();
    });
  });

  describe("folder switch resets to website-only", () => {
    let mgr: PublicationManager;

    beforeEach(async () => {
      const { invoke } = await import("../../../platform/invoke");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === 'get_syndicator_plugins') {
          return Promise.resolve([
            { name: 'matters', version: '1.0.0', capabilities: ['syndicate'] },
          ]);
        }
        if (cmd === 'is_builtin_channel_installed') return Promise.resolve(true);
        if (cmd === 'load_plugin_icon') return Promise.reject(new Error('no icon'));
        if (cmd === 'get_channel_icon') return Promise.reject(new Error('no icon'));
        return Promise.resolve();
      });

      document.body.innerHTML = `
        <div class="moss-control-panel" id="moss-panel">
          <button
            class="moss-syndication-button moss-syndication-button-primary"
            data-platform="website"
            data-tooltip="Website"
          >
          </button>
          <div class="moss-syndication-buttons" id="moss-syndication-buttons"></div>
        </div>
      `;

      mgr = new PublicationManager('moss-syndication-buttons');
      await mgr.initialize();
    });

    afterEach(() => {
      mgr.destroy();
    });

    test("website re-asserts as selected after a folder switch", async () => {
      // User turns website off in the current folder.
      mgr.togglePlatform('website');
      expect(mgr.isEnabled('website')).toBe(false);

      // Switching folders reloads plugins → website-only default returns.
      await mgr.reloadPlugins();
      expect(mgr.isEnabled('website')).toBe(true);
    });

    test("reloadPlugins clears the per-article email arm map", async () => {
      // Arm an article directly via the email-state module.
      setEmailIconState('posts/x.md', true);
      expect(hasEmailIconState('posts/x.md')).toBe(true);

      await mgr.reloadPlugins();

      expect(hasEmailIconState('posts/x.md')).toBe(false);
    });
  });

});
