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
import { askAtOpen, initFolderTrust, resetFolderTrust, setTrust } from "../../folder-trust/folder-trust";
import type { CarriedPlugin } from "../../../bindings";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { getEmailIconState, setEmailIconState, hasEmailIconState } from "../../email/channel-icon-state";
import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

const trustCommands = vi.hoisted(() => ({ setFolderTrust: vi.fn(), getFolderTrust: vi.fn() }));
vi.mock("../../../platform/plugin-trust", () => trustCommands);
// Once for the file: each call adds a chip listener and a locale subscription.
initFolderTrust(() => "/Users/a/Sites/Notes");

// Mock Tauri invoke. The default plugin list matches the fixture DOM's
// test-syndicator button: loadPluginButtons RECONCILES live buttons against
// the backend list (pill morph), so a fixture button for a channel the
// backend doesn't report would be scaled out and detached mid-test.
const { chosen } = vi.hoisted(() => ({ chosen: new Map<string, string>() }));
const choices = () => [...chosen].map(([channel, origin]) => ({ channel, origin, on: !["left-out", "live-before", "not-included", "unknown"].includes(origin) }));

vi.mock("../../../platform/invoke", () => ({
  invoke: vi.fn().mockImplementation((cmd: string, args?: Record<string, unknown>) => {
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

  // The lamp is four states and no more: no badge / hollow ring / filled dot /
  // amber dot. These cover the two seams the deploy handler calls — the
  // override (the website's "nothing to publish" verdict) and the error set —
  // plus the precedence between them and the user's own selection.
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

    test("an unselected channel shows no badge, whatever override is parked on it", async () => {
      await publicationManager.initialize();
      // syncWebsiteLamp leaves 'current' in the override map,
      // and the chip would then wear a filled green dot AFTER the user switched the
      // channel off — because the override was consulted before selection.
      publicationManager.setSyndicatorLamp("test-syndicator", "current");
      expect(badge("test-syndicator")).toBeNull();

      flip("test-syndicator");
      expect(shape("test-syndicator")).toBe("dot");

      flip("test-syndicator");
      expect(badge("test-syndicator")).toBeNull();
    });

    test("an error outranks the override but not the user's selection", async () => {
      await publicationManager.initialize();
      flip("test-syndicator");
      publicationManager.setSyndicatorLamp("test-syndicator", "current");
      publicationManager.setChannelError("test-syndicator");

      expect(shape("test-syndicator")).toBe("dot");
      expect(badge("test-syndicator")?.classList.contains("channel-icon-badge--attention")).toBe(true);

      flip("test-syndicator");
      expect(badge("test-syndicator")).toBeNull();
    });

    test("clearing the error returns the chip to its derived lamp", async () => {
      await publicationManager.initialize();
      flip("test-syndicator");
      publicationManager.setChannelError("test-syndicator");
      expect(badge("test-syndicator")?.classList.contains("channel-icon-badge--attention")).toBe(true);

      publicationManager.clearChannelError("test-syndicator");
      expect(badge("test-syndicator")?.classList.contains("channel-icon-badge--attention")).toBe(false);
      expect(shape("test-syndicator")).toBe("circle");
    });

    test("an error survives navigating to another article", async () => {
      await publicationManager.initialize();
      flip("test-syndicator");
      publicationManager.setChannelError("test-syndicator");

      // Navigation wipes conductor overrides — a stale verdict about the page
      // you just left. It must NOT wipe the amber: a broken channel is broken
      // whichever article you are looking at, and a failure you can navigate
      // away from is a failure nobody fixes.
      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: "/another/",
        isArticle: true,
        sourcePath: "/tmp/another.md",
        syndicated: [],
      });
      await Promise.resolve();

      expect(badge("test-syndicator")?.classList.contains("channel-icon-badge--attention")).toBe(true);
    });

    test("the website's verdict survives navigation; a syndicator's does not", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');
      flip("test-syndicator");
      publicationManager.setSyndicatorLamp("website", "current");
      publicationManager.setSyndicatorLamp("test-syndicator", "current");

      eventBus.emit(Events.PREVIEW_URL_CHANGED, {
        pending: null,
        urlPath: "/another/",
        isArticle: true,
        sourcePath: "/tmp/another.md",
        syndicated: [],
      });
      await Promise.resolve();

      // "Is anything waiting to publish" is a question about the SITE, and
      // nothing recomputes it on navigation — wiping it here dropped a fully
      // published site back to the ring on the first click in the preview.
      expect(badgeIn(websiteButton)?.dataset.shape).toBe("dot");
      // A syndicator's verdict really was about the page you just left.
      expect(shape("test-syndicator")).toBe("circle");
    });

    test("a lamp change repaints the chip's words, not just its badge", async () => {
      await publicationManager.initialize();
      // Syndicator tooltips written only by the navigation handler would let
      // setChannelError repaint the dot amber and leave the sentence
      // beside it describing the previous state until the user navigated.
      flip("test-syndicator");
      const chip = document.querySelector('.moss-syndication-button[data-platform="test-syndicator"]');
      const before = chip?.getAttribute("data-tooltip");

      publicationManager.setChannelError("test-syndicator");
      expect(chip?.getAttribute("data-tooltip")).not.toBe(before);
      expect(chip?.getAttribute("data-tooltip")).toContain(" · ");
    });

    // The website button is a SIBLING of the syndicator container, so a
    // container-scoped querySelector silently returns null for it. That is
    // exactly what setSyndicatorLamp used to do: the map was updated and the
    // chip was never repainted, leaving the website lamp a full interaction
    // behind — a ring on a fully published site, a dot on a channel the user
    // had just switched off.
    test("setSyndicatorLamp repaints the WEBSITE chip, which lives outside the container", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');
      expect(websiteButton?.closest("#moss-syndication-buttons")).toBeNull();

      publicationManager.setSyndicatorLamp("website", "current");
      expect(badgeIn(websiteButton)?.dataset.shape).toBe("dot");

      publicationManager.setSyndicatorLamp("website", null);
      expect(badgeIn(websiteButton)?.dataset.shape).toBe("circle");
    });

    test("setChannelError repaints the website chip too", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');

      publicationManager.setChannelError("website");
      expect(badgeIn(websiteButton)?.classList.contains("channel-icon-badge--attention")).toBe(true);

      publicationManager.clearChannelError("website");
      expect(badgeIn(websiteButton)?.classList.contains("channel-icon-badge--attention")).toBe(false);
    });

    test("the chip's tooltip names its lamp state in words", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');

      // `current` and `attention` are one disc in two hues at 14px. The
      // sentence is what carries the state for a reader who cannot resolve
      // that difference.
      publicationManager.setSyndicatorLamp("website", "current");
      const uptodate = websiteButton?.getAttribute("data-tooltip");
      publicationManager.setSyndicatorLamp("website", null);
      const waiting = websiteButton?.getAttribute("data-tooltip");
      publicationManager.setChannelError("website");
      const broken = websiteButton?.getAttribute("data-tooltip");

      expect(new Set([uptodate, waiting, broken]).size).toBe(3);
      for (const text of [uptodate, waiting, broken]) expect(text).toContain("Website");
      // The two same-shaped states are the ones that have to say which they are.
      expect(uptodate).toContain(" · ");
      expect(broken).toContain(" · ");
    });

    test("the website chip's accessible name is its hover text, in the current locale", async () => {
      await publicationManager.initialize();
      const websiteButton = document.querySelector<HTMLElement>('.moss-syndication-button[data-platform="website"]');

      publicationManager.setSyndicatorLamp("website", null);
      expect(websiteButton?.getAttribute("aria-label")).toBe(websiteButton?.getAttribute("data-tooltip"));
      expect(websiteButton?.getAttribute("aria-label")).toContain("changes waiting to publish");

      setLocale("zh-hans");
      try {
        expect(websiteButton?.getAttribute("aria-label")).toBe(websiteButton?.getAttribute("data-tooltip"));
        expect(websiteButton?.getAttribute("aria-label")).toContain("有改动待发布");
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

    test("a post's channel reads as its record says: a copy is a dot, named is a ring, off has none", async () => {
      chosen.set('matters', 'copied');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--dot')).not.toBeNull());
      expect(button().getAttribute('data-tooltip')).toContain('up to date');

      chosen.set('matters', 'post');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge--circle')).not.toBeNull());

      chosen.set('matters', 'left-out');
      onPost();
      await vi.waitFor(() => expect(button().querySelector('.channel-icon-badge')).toBeNull());
    });

    test("a channel that cannot take the page says the engine's reason and offers no toggle", async () => {
      const reason = 'the page is reached only by its link (`search_engines: false`)';
      const readChannels = invokeMock.getMockImplementation()!;
      invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
        cmd === 'read_post_channels'
          ? Promise.resolve([{ channel: 'matters', on: false, origin: 'unavailable', reason }])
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
      expect(soleManager.getEnabledPlatforms()).toContain('website');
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

    test("website button shows a circle badge when enabled with syndicators", async () => {
      await publicationManager.initialize();

      const websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]') as HTMLButtonElement;

      // Website defaults to enabled — badge mounted in the channel icon
      expect(websiteButton.classList.contains('enabled')).toBe(true);
      expect(websiteButton.querySelector('.channel-icon-badge--circle')).not.toBeNull();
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
      vi.mocked(invoke).mockImplementation((cmd: string, args?: Record<string, unknown>) => Promise.resolve(cmd === 'set_post_channel' ? [{ channel: args!.channel, on: args!.on, origin: 'post' }] : []) as never);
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
      // Armed == outline ring, identical to a selected, un-syndicated URL channel.
      expect(badge!.classList.contains('channel-icon-badge--circle')).toBe(true);
      // NOT the old divergent filled dot / one-off accent "armed" glyph.
      expect(badge!.classList.contains('channel-icon-badge--dot')).toBe(false);
    });

    // Email is the ONE channel that cannot use deriveLamp — its answer is
    // behind an IPC call, so refreshEmailLamp reimplements the precedence by
    // hand. That is exactly where the website's bug came from, so each rung
    // gets its own test rather than trusting the shape of the code.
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
        expect(emailBadge()?.dataset.shape).toBe('circle');

        // Same channel, an article the backend says already went out.
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) =>
          cmd === 'email_article_lamp'
            ? Promise.resolve({ has_draft: false, sent: true })
            : base(cmd, payload));
        await navigate('/posts/b.html');
        emailManager.togglePlatform('email');
        await settle();
        expect(emailBadge()?.dataset.shape).toBe('dot');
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
        expect(emailBadge()?.dataset.shape).toBe('dot');

        // Return with the lamp query hanging: the cache must answer — a blink
        // to the hollow ring here is the bug this cache exists to prevent.
        vi.mocked(invoke).mockImplementation((cmd: string, payload?: any) =>
          cmd === 'email_article_lamp' ? new Promise(() => {}) : base(cmd, payload));
        await navigate('/posts/b.html');
        await navigate('/posts/a.html');
        expect(emailBadge()?.dataset.shape).toBe('dot');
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
        emailManager.togglePlatform('email');
        await settle();

        emailManager.setChannelError('email');
        await settle();
        const badge = emailBadge();
        expect(badge?.dataset.shape).toBe('dot');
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
