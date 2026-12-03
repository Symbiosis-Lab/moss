/**
 * Publication Manager - Handles publication channel toggles
 *
 * Manages the UI and state for publication buttons (website + syndicators)
 * Tracks which channels are enabled/disabled for publishing
 *
 * Dynamically discovers and loads syndicator plugins from .moss/plugins/
 */

import { invoke } from '../../platform/invoke';
import { warn, error } from '@symbiosis-lab/moss-ui/ui/log';
import { commands, type ChannelChoice, type PluginInfo } from '../../bindings';
import { t, channelName, refusalTooltip, onLocaleChange } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { askTrust, onTrustChange } from '../folder-trust/folder-trust';
import {
  eventBus,
  Events,
  type PreviewUrlChangedEvent,
  type SyndicationStateChangedEvent,
  type EmailSubscribersChangedEvent,
  type EmailSendResultEvent,
} from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { createChannelIcon, updateChannelIconBadge } from '@symbiosis-lab/moss-ui/ui/components/channel-icon';
import { channelBadge, lampTooltip, type ChannelLampState } from './channel-badge';
import { ChannelChoices, postPage, type ChoicePage } from './channel-choices';
import { postAudience } from '../email/composer-context';
import {
  getEmailIconState,
  hasEmailIconState,
  setEmailIconState,
  resetEmailIconState,
} from '../email/channel-icon-state';

/** The lamp words are both the hover text and the accessible name; badge and words are two renderings of one lamp, so they repaint together and cannot disagree. */
function setLampTooltip(button: HTMLElement, text: string): void {
  button.setAttribute('data-tooltip', text);
  button.setAttribute('aria-label', text);
}

/**
 * Globe glyph for the website button. Inlined here rather than fetched via
 * `get_channel_icon` because website is not a registry channel — it's the
 * primary publish destination and predates the syndicator pipeline.
 */
const WEBSITE_GLYPH_SVG = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/><path d="M2 12h20"/></svg>`;

export interface PublicationState {
  website: boolean;
  [pluginName: string]: boolean;
}

// PluginState no longer has enabled field - syndicator state is in hooks config

export class PublicationManager {
  /**
   * What the backend last said about each channel on the rail, by id.
   *
   * The whole row rather than a field per question, because more than one
   * render reads it — why a button is disabled, and what to call it — and one
   * map is what stops those from describing two different channel lists.
   * Rebuilt, not merged, from every `get_syndicator_plugins` result: a
   * revocation the registry lifts has to be able to clear the disabled state.
   */
  private rows = new Map<string, PluginInfo>();

  private state: PublicationState = {
    website: true, // Website enabled by default
  };

  private container: HTMLElement;
  private websiteButton: HTMLElement | null = null;
  private onSettingsClick: ((platform: string) => void) | null = null;

  // Track whether the current preview is on a syndicatable article
  private isOnArticle: boolean = false;
  private currentUrlPath: string = "";
  /**
   * Absolute source file of the current article, resolved ONCE at the
   * navigation boundary (PREVIEW_URL_CHANGED.sourcePath). This is the canonical
   * "what article is shown" identity that downstream consumers (email defaults,
   * the deploy-handler send) read — instead of each re-deriving the source from
   * the preview URL. Null when not on an article.
   */
  private currentSourcePath: string | null = null;
  private choices = new ChannelChoices({
    page: () => this.choicePage(),
    paint: (choices) => this.paintChoices(choices),
  });

  /**
   * Per-channel selection default — the value `state[platform]` is reset to
   * when navigating to an article the user has never explicitly toggled.
   * Seeded by `addPluginButton`; for every syndicator channel it is `false`
   * (website-only default), so untouched
   * articles start unselected. Used by the article-switch handler in
   * `setupPreviewUrlListener`. Keyed by platform/plugin name; absent for the
   * built-in `website` platform (its default is hard coded `true` in the state
   * initializer).
   */
  private channelInstallDefault: Record<string, boolean> = {};

  /**
   * Lamp overrides from the deploy handler, for states this manager cannot
   * derive — chiefly the website's current/pending verdict, which is the
   * change set, which only that handler holds. Absent = derive from the
   * channel's own record.
   */
  private conductorLamps: Map<string, ChannelLampState> = new Map();
  /**
   * Channels whose last publish attempt failed → the amber lamp. Not wiped on
   * navigation; only `clearChannelError` (publishing there again) takes it off.
   */
  private channelErrors: Set<string> = new Set();
  /** Email's resolved lamp, so its audience tooltip can name the state too. */
  private emailLamp: ChannelLampState = 'off';
  /** Backend answers per article-id, so navigating back to a seen article
   * paints its real lamp at once instead of blinking hollow for the IPC
   * round-trip. Keyed per article because sent-status IS per-article — a
   * neighbour's lamp would be a lie, so a first visit still waits. */
  private emailLampByArticle: Map<string, ChannelLampState> = new Map();
  private unsubscribeUrlChanged: (() => void) | null = null;
  private unsubscribeEmailSubscribersChanged: (() => void) | null = null;

  // Project path for backend commands that need it (e.g. email channel
  // tooltip needs to know which folder to query). Set via setFolderPath()
  // by app.ts on `config-ready` and `build-config-changed` events.
  private folderPath: string | null = null;
  /** The resolved article-id for the email lamp query. */
  private currentArticleId: string | null = null;
  private unsubscribeEmailSendResult: (() => void) | null = null;
  private unsubscribeLocale: (() => void) | null = null;
  private unsubscribeTrust: (() => void) | null = null;
  private loading: Promise<void> = Promise.resolve();

  constructor(containerId: string = 'moss-syndication-buttons') {
    const container = document.getElementById(containerId);
    if (!container) {
      throw new Error(`Publication container '${containerId}' not found`);
    }
    this.container = container;

    // Get the website button (now outside the syndication-buttons container)
    this.websiteButton = document.querySelector('.moss-syndication-button[data-platform="website"]');

    // Mount the globe ChannelIcon. The badge is set later by applyButtonState
    // based on enabled/deploying state.
    if (this.websiteButton) {
      const globe = createChannelIcon({
        iconSvg: WEBSITE_GLYPH_SVG,
        fallbackLetter: 'W',
      });
      this.websiteButton.appendChild(globe);
    }
  }

  /**
   * Set callback for when a channel's settings are requested
   * (right-click on a channel button).
   */
  setSettingsClickHandler(handler: (platform: string) => void): void {
    this.onSettingsClick = handler;
  }

  /**
   * Initialize publication manager
   * Sets up event listeners and loads plugin buttons
   */
  async initialize(): Promise<void> {
    // Setup click handlers for website button (outside container)
    this.setupWebsiteButtonHandler();

    // Setup click handlers for syndicator buttons (inside container)
    this.setupButtonHandlers();

    // Subscribe to preview URL changes to enable/disable syndicator buttons
    this.setupPreviewUrlListener();

    // Subscribe to email-channel state changes so the email button tooltip
    // (audience count / send mode) refreshes without polling.
    this.subscribeToEmailStateChanges();

    // Load plugin buttons dynamically
    await this.loadPluginButtons();

    // An Allow anywhere changes which channels the loader refuses.
    this.unsubscribeTrust = onTrustChange(() => void this.repaintChannels());

    // Apply initial states (including website button)
    this.applyStates();

    // Refresh email button tooltip once buttons exist. setFolderPath may
    // have been called before initialize() — if so the path is set; if
    // not, this is a no-op and the later setFolderPath call will refresh.
    void this.refreshEmailButtonTooltip();

    // applyStaticStrings does not rewrite lamp words, so repaint them here.
    this.unsubscribeLocale = onLocaleChange(() => this.paintChannels());
  }

  /**
   * Subscribe to PREVIEW_URL_CHANGED events to track if current page is an article
   */
  private setupPreviewUrlListener(): void {
    this.unsubscribeUrlChanged = eventBus.on<PreviewUrlChangedEvent>(
      Events.PREVIEW_URL_CHANGED,
      (data) => {
        // No answer yet keeps what is known about the page on screen; a new page with none names no article.
        if (data.pending === 'lookup' && data.urlPath === this.currentUrlPath) return;
        this.currentUrlPath = data.urlPath;
        this.isOnArticle = data.isArticle;
        // Capture the source resolved at the navigation boundary so downstream
        // consumers read it instead of re-deriving from the URL. Null off-article.
        this.currentSourcePath = data.isArticle ? data.sourcePath : null;
        if (!data.isArticle) this.currentArticleId = null;
        this.updateSyndicatorDisabledState();
        // Re-derive the email icon's armed/disarmed UI state from the
        // per-article map BEFORE applyStates paints the button. Without this
        // re-derive, toggling the icon on article A and navigating to B
        // leaves the icon visually stuck on A's toggled value, so the icon
        // no longer communicates what the publish path will actually do.
        // See deploy-handler.ts for the corresponding gate: when
        // `!hasEmailIconState(articleId)` the flyout checkbox value wins,
        // so the icon UI must match the channel's selection default (which the
        // un-touched flyout flow effectively defers to — `state.email` seeds
        // `false` at button creation because only website is selected by
        // default; see channels.md).
        void this.syncEmailIconStateForCurrentArticle();
        // A new page is not the page a prior ship syndicated — drop any
        // conductor lamp override so a stale `current` from the last publish
        // doesn't bleed onto this article's chips. (The conductor clears its
        // own when the ship settles; this covers navigating away mid-ship.)
        //
        // The WEBSITE override is exempt: it is a fact about the site, not the
        // page, and nothing re-runs `syncWebsiteLamp` on navigation — clearing
        // it dropped a published site back to the ring on the first preview
        // click. `channelErrors` is exempt too: a failure you can navigate
        // away from is one nobody fixes.
        for (const p of [...this.conductorLamps.keys()]) {
          if (p !== 'website') this.conductorLamps.delete(p);
        }
        this.applyStates();
        void this.choices.refresh();
      }
    );
  }

  /** Re-read the channels and repaint each one's state, so a refusal lifted since the last read is lifted here too. */
  private async repaintChannels(): Promise<void> {
    await this.loadPluginButtons();
    this.paintChannels();
  }

  /** Each channel's enabled state, words and badge, from what is already known. */
  private paintChannels(): void {
    this.updateSyndicatorDisabledState();
    this.applyStates();
  }

  /** Repaint this page's channels; a send or a receipt fix can change them without a navigation. */
  refreshChannels(): void {
    void this.choices.refresh();
  }

  private isCopyChannel(platform: string): boolean {
    return platform !== 'website' && platform !== 'email';
  }

  /** The page behind this page's channel buttons. */
  private choicePage(): ChoicePage | null {
    return this.folderPath && this.isOnArticle && this.currentSourcePath ? postPage(this.folderPath, this.currentSourcePath) : null;
  }

  private paintChoices(choices: ChannelChoice[]): void {
    for (const p of Object.keys(this.state)) {
      if (this.isCopyChannel(p)) this.state[p] = false;
    }
    for (const { channel, on } of choices) this.state[channel] = on;
    this.choices.note(choices);
    if (this.isOnArticle) this.updateSyndicatorDisabledState();
    this.applyStates();
  }

  /**
   * Resolve the current preview URL to an article path and reflect the
   * per-article icon-state map into `this.state.email`. Called by the URL
   * listener whenever navigation lands on a new article.
   *
   * - Touched (`hasEmailIconState`): mirror the stored value.
   * - Untouched (`!hasEmailIconState`): restore the channel selection default
   *   so the icon does not carry the last article's toggled value across
   *   navigation (always `false` for syndicators — website-only default).
   *
   * Best-effort: any failure (no folder, command error, non-article page,
   * email channel not installed) is swallowed — the existing `state.email`
   * stays in place. We do NOT redraw here; the caller (`setupPreviewUrlListener`)
   * runs `applyStates()` immediately after, and async resolution chains its
   * own redraw via `applyButtonState` in the same tick once the data lands.
   */
  private async syncEmailIconStateForCurrentArticle(): Promise<void> {
    // No email channel button means nothing to sync. Avoids a needless IPC
    // round-trip on every navigation when email isn't installed.
    if (!('email' in this.state)) return;
    if (!this.folderPath) return;
    if (!this.isOnArticle || !this.currentSourcePath) return;
    try {
      const res = await commands.getArticleEmailDefaults(
        this.folderPath,
        this.currentSourcePath,
      );
      if (res.status !== 'ok' || !res.data.article_path) return;
      const articleId = res.data.article_path;
      this.currentArticleId = articleId;
      if (hasEmailIconState(articleId)) {
        this.state.email = getEmailIconState(articleId);
      } else {
        // Untouched article: restore the channel selection default.
        // `channelInstallDefault.email` is seeded `false` by addPluginButton
        // (website-only default — see channels.md), so an untouched article
        // starts with email unselected. Falls back to the current value if the
        // default wasn't recorded (e.g. addPluginButton hasn't run yet).
        const installDefault = this.channelInstallDefault.email;
        if (installDefault !== undefined) {
          this.state.email = installDefault;
        }
      }
      // Paint the email button with the just-resolved state. applyStates()
      // already ran in the synchronous handler path with the pre-await value,
      // so this re-application brings the button in line with the resolved
      // article-id mapping.
      this.applyStates();
    } catch {
      /* non-fatal — leave state.email untouched */
    }
  }

  /**
   * Subscribe to email-channel state changes (subscriber list mutations and
   * send-mode changes) so the email button's `data-tooltip` always reflects
   * the current audience + send mode. Without this the tooltip would only
   * refresh on folder switch or page navigation.
   */
  private subscribeToEmailStateChanges(): void {
    // After a send completes, flip the email lamp to sent ✓. A
    // delivered send updates the cache first, so refreshEmailLamp's pre-IPC
    // paint cannot replay the pre-send 'pending' it now knows to be stale; a
    // send with no deliveries drops the entry and lets the backend re-answer.
    this.unsubscribeEmailSendResult = eventBus.on<EmailSendResultEvent>(
      Events.EMAIL_SEND_RESULT,
      (result) => {
        if (this.currentArticleId) {
          if (result.sent > 0) this.emailLampByArticle.set(this.currentArticleId, 'current');
          else this.emailLampByArticle.delete(this.currentArticleId);
        }
        void this.refreshEmailLamp();
      },
    );
    this.unsubscribeEmailSubscribersChanged = eventBus.on<EmailSubscribersChangedEvent>(
      Events.EMAIL_SUBSCRIBERS_CHANGED,
      () => {
        void this.refreshEmailButtonTooltip();
      },
    );
  }

  /**
   * Set the active project path. Triggers an immediate email-tooltip refresh
   * so the audience count is correct as soon as the folder is known. Called
   * by app.ts on `config-ready` (first run) and `build-config-changed`
   * (folder switch).
   */
  setFolderPath(folderPath: string): void {
    if (this.folderPath !== folderPath) this.emailLampByArticle.clear();
    this.folderPath = folderPath;
    void this.refreshEmailButtonTooltip();
  }

  /**
   * Refresh the email button's `data-tooltip`: who a send of this post reaches,
   * then its lamp in words. Skips when the button is absent (channel not
   * installed), no folder is set, or the chip is syndicator-disabled — there
   * the "Navigate to an article…" hint outranks everything.
   */
  private async refreshEmailButtonTooltip(): Promise<void> {
    const button = this.buttonFor('email');
    if (!button) return;
    if (!this.folderPath) return;
    if (button.classList.contains('syndicator-disabled')) return;
    await updateEmailButtonTooltip(button, this.folderPath, this.currentArticleId, this.emailLamp);
  }

  /**
   * Present a channel the loader will not run, and say whether it is one. Called both when a
   * button is built and by the disabled sweep — the sweep only fires on
   * navigation, so a rail rendered once would otherwise show a revoked channel
   * as an ordinary one.
   *
   * Reuses `syndicator-disabled` rather than adding a state: it already blocks
   * the toggle while leaving right-click settings and the tooltip alive, which
   * is what a plugin the user may want to REMOVE needs. `attention` was not
   * reused — it already means "the last publish failed".
   */
  private applyRefusedState(button: HTMLButtonElement, platform: string): boolean {
    const row = this.rows.get(platform);
    if (!row?.refusal) return false;

    const name = this.getPluginDisplayName(platform);
    const text = refusalTooltip(row.refusal, name);
    button.classList.add('syndicator-disabled');
    button.setAttribute('data-tooltip', text);
    button.setAttribute('data-tooltip-style', 'muted');
    // aria-label too: the default one says "toggle syndication", an action
    // this button no longer performs.
    button.setAttribute('aria-label', text);
    return true;
  }

  private updateSyndicatorDisabledState(): void {
    const syndicatorButtons = this.container.querySelectorAll<HTMLButtonElement>('.moss-syndication-button');

    syndicatorButtons.forEach(button => {
      const platform = button.dataset.platform;
      if (!platform) return;

      // Don't disable the website button - it's for deployment, not syndication
      if (platform === 'website') return;

      // Withdrawn outranks the on-article test — it is true wherever the user
      // stands.
      if (this.applyRefusedState(button, platform)) return;

      const reason = this.choices.reasonOf(platform);
      if (this.isOnArticle && reason !== undefined) {
        // The engine's word on why this page cannot go there; no toggle would change it.
        button.classList.add('syndicator-disabled');
        const name = this.getPluginDisplayName(platform);
        setLampTooltip(button, reason ? t('pubmgr.lamp.tooltip_short', { name, state: reason }) : name);
        button.setAttribute('data-tooltip-style', 'muted');
      } else if (this.isOnArticle) {
        button.classList.remove('syndicator-disabled');
        const lamp = this.deriveLamp(platform, this.state[platform] ?? false);
        const name = this.getPluginDisplayName(platform);
        setLampTooltip(button, lampTooltip(name, lamp, this.choices.originOf(platform)));
        button.removeAttribute('data-tooltip-style');
      } else {
        // Every channel sends an article and nothing else, the email as much as
        // a network. A class, not `disabled`, so right-click settings still work.
        button.classList.add('syndicator-disabled');
        setLampTooltip(button, t('pubmgr.channel.tooltip.navigateToArticle'));
        button.setAttribute('data-tooltip-style', 'muted');
      }
    });

    // Email button gets a richer tooltip (audience + send mode) when enabled.
    // refreshEmailButtonTooltip is a no-op on the disabled branch, so the
    // "Navigate to an article…" hint above stays in place.
    void this.refreshEmailButtonTooltip();
  }

  /**
   * Setup click + right-click handlers for website button (outside container)
   */
  private setupWebsiteButtonHandler(): void {
    if (!this.websiteButton) {
      warn('⚠️ [PublicationManager] Website button not found');
      return;
    }

    this.websiteButton.addEventListener('click', () => {
      // Toggle website state
      this.togglePlatform('website');
    });

    // Right-click → deployment settings (the expert path; the corner 3-dot
    // and the sole-channel click-opens-settings special case are gone — the
    // pill's persistent gear is the primary entry).
    this.websiteButton.addEventListener('contextmenu', (event) => {
      event.preventDefault();
      this.openChannelSettings('website');
    });
  }

  /**
   * Setup click + right-click handlers for syndicator buttons (inside container)
   */
  private setupButtonHandlers(): void {
    this.container.addEventListener('click', (event) => {
      const target = event.target as HTMLElement;
      const button = target.closest('.moss-syndication-button') as HTMLButtonElement;
      if (!button) return;

      const platform = button.dataset.platform;
      if (!platform) return;

      // A channel off until the folder is trusted asks the folder's question.
      if (this.rows.get(platform)?.refusal?.kind === 'untrusted') {
        void askTrust();
        return;
      }

      // Block toggle action on disabled syndicators (right-click settings
      // is handled by the contextmenu listener below)
      if (button.classList.contains('syndicator-disabled')) return;

      // Toggle platform state
      this.togglePlatform(platform);
    });

    // Right-click a channel → that channel's settings section. Reaches
    // settings even on .syndicator-disabled buttons (they keep pointer
    // events for exactly this + tooltips).
    this.container.addEventListener('contextmenu', (event) => {
      const target = event.target as HTMLElement;
      const button = target.closest('.moss-syndication-button') as HTMLButtonElement;
      if (!button) return;
      const platform = button.dataset.platform;
      if (!platform) return;
      event.preventDefault();
      this.openChannelSettings(platform);
    });
  }

  /**
   * Open the settings modal at this platform's section (right-click path)
   */
  private openChannelSettings(platform: string): void {
    if (this.onSettingsClick) {
      this.onSettingsClick(platform);
    }
  }

  /**
   * A channel button's click. A copy channel's choice lives in the post's own
   * file, its `syndicate:`. The website and email stay a per-publish choice in
   * memory.
   */
  togglePlatform(platform: string): void {
    if (this.isCopyChannel(platform)) {
      void this.choices.toggle(platform, !this.state[platform]);
      return;
    }
    const newState = !this.state[platform];
    this.state[platform] = newState;

    // The email channel button IS the per-publish toggle for
    // the email send. When the user clicks it on an article page, mirror the
    // new state into the per-article armed map so the deploy-handler's
    // `hasEmailIconState(articleId)` check in resolveEmailSendIntent actually
    // sees a "touched" entry. Without this write, the icon visually toggles but
    // the article keeps the default-armed behaviour instead of the user's
    // explicit choice. We resolve the article id via the same `get_article_email_defaults`
    // command the deploy-handler uses so the two surfaces agree on what
    // "this article" means.
    if (platform === 'email' && this.isOnArticle && this.folderPath) {
      void this.armEmailIconForCurrentArticle(newState);
    }

    this.applyStates();
  }

  /**
   * Resolve the current article (via its navigation-resolved source file) and
   * stamp the `channel-icon-state` map with the user's just-clicked toggle value.
   *
   * Best-effort: any failure (no folder, command error, non-article page) is
   * swallowed — the visual toggle still updates via the normal `applyStates`
   * path, and the deploy-handler's override stays untouched (preserves the
   * "never touched" semantics so the flyout checkbox stays authoritative).
   */
  private async armEmailIconForCurrentArticle(value: boolean): Promise<void> {
    if (!this.folderPath || !this.currentSourcePath) return;
    try {
      const res = await commands.getArticleEmailDefaults(
        this.folderPath,
        this.currentSourcePath,
      );
      if (res.status === 'ok' && res.data.article_path) {
        setEmailIconState(res.data.article_path, value);
      }
    } catch (e) {
      /* non-fatal — leave the per-article map untouched */
      console.warn(`[publication] armEmailIconForCurrentArticle failed (non-fatal): ${e}`);
    }
  }

  /** Skip on a post's email: its chip is off, as a click would turn it. */
  skipEmail(articleId: string): void {
    setEmailIconState(articleId, false);
    if (this.currentArticleId !== articleId) return;
    this.state.email = false;
    this.applyStates();
  }

  /**
   * Apply enabled/disabled states to all buttons
   */
  private applyStates(): void {
    // Apply state to website button (outside container)
    if (this.websiteButton) {
      this.applyButtonState(this.websiteButton as HTMLButtonElement, 'website');
    }

    // Apply state to syndicator buttons (inside container)
    const buttons = this.container.querySelectorAll<HTMLButtonElement>('.moss-syndication-button');
    buttons.forEach(button => {
      const platform = button.dataset.platform;
      if (!platform) return;
      this.applyButtonState(button, platform);
    });

    // Notify deploy handler of state change
    this.notifyDeployHandler();
  }

  /**
   * Apply state to a single button. Both website and syndicator buttons
   * share this path: the button hosts a ChannelIcon, and the badge is the
   * channel's status indicator.
   */
  private applyButtonState(button: HTMLButtonElement, platform: string): void {
    const channelIcon = button.querySelector<HTMLElement>('.channel-icon');

    const isEnabled = this.state[platform] ?? false;
    button.classList.toggle('enabled', isEnabled);
    button.setAttribute('aria-pressed', isEnabled.toString());

    if (channelIcon) {
      if (platform === 'email') {
        // The email rail lamp needs a backend answer, so it is queried async
        // and paints itself (tooltip included) when it lands.
        void this.refreshEmailLamp();
      } else {
        const lamp = this.deriveLamp(platform, isEnabled);
        updateChannelIconBadge(channelIcon, channelBadge(lamp));
        // A "navigate to an article first" chip outranks the lamp; its tooltip is updateSyndicatorDisabledState's.
        if (!button.classList.contains('syndicator-disabled')) {
          const name = platform === 'website'
            ? t('pubmgr.website.label') : this.getPluginDisplayName(platform);
          setLampTooltip(button, lampTooltip(name, lamp, this.choices.originOf(platform)));
        }
      }
    }
  }

  /**
   * Resolve a channel's lamp. Selection is the OUTERMOST gate, deliberately: a
   * chip the user switched off shows no badge whatever its history says.
   * Consulting the override first is how an unchecked website button ended up
   * wearing a filled "published" dot. Then amber-until-republished, then the
   * override, then the channel's own record (`syndicated:` frontmatter; for
   * the website, `syncWebsiteLamp`'s change-set verdict).
   */
  private deriveLamp(platform: string, isEnabled: boolean): ChannelLampState {
    if (!isEnabled) return 'off';
    if (this.channelErrors.has(platform)) return 'attention';
    return this.conductorLamps.get(platform)
      ?? (this.choices.isCopied(platform) ? 'current' : 'pending');
  }

  /**
   * Override a channel's lamp from the deploy handler; `null` clears it.
   * In-flight progress is deliberately NOT expressible: a chip flickering through four glyphs
   * would only echo the ship ring beside it. The ring owns
   * progress; the chip answers one question at rest — would publishing here do
   * anything. Routed through `applyButtonState` so one paint path renders every
   * state; public because the conductor reaches in via the app-shell global.
   */
  setSyndicatorLamp(platform: string, lamp: ChannelLampState | null): void {
    if (lamp === null) {
      this.conductorLamps.delete(platform);
    } else {
      this.conductorLamps.set(platform, lamp);
    }
    const button = this.buttonFor(platform);
    if (button) this.applyButtonState(button, platform);
  }

  /** Mark a channel as needing attention — its last publish attempt failed. */
  setChannelError(platform: string): void {
    this.channelErrors.add(platform);
    const button = this.buttonFor(platform);
    if (button) this.applyButtonState(button, platform);
  }

  /** Clear the amber lamp. Called when a channel is published to again. */
  clearChannelError(platform: string): void {
    if (!this.channelErrors.delete(platform)) return;
    const button = this.buttonFor(platform);
    if (button) this.applyButtonState(button, platform);
  }

  /**
   * The button for a channel. The website's lives OUTSIDE `this.container` — a
   * SIBLING of `#moss-syndication-buttons` in index.html — so a container-
   * scoped lookup silently returned null for it and its lamp was written to
   * the map and never painted: the chip lagged a whole interaction behind its
   * own state, ringed on a published site, dotted on a channel just unchecked.
   */
  private buttonFor(platform: string): HTMLButtonElement | null {
    if (platform === 'website') return this.websiteButton as HTMLButtonElement | null;
    return this.container.querySelector<HTMLButtonElement>(
      `.moss-syndication-button[data-platform="${platform}"]`,
    );
  }

  /**
   * Refresh the email channel's rail lamp — the same four states in the same
   * order as everywhere else. Email is the one channel that cannot use
   * `deriveLamp`: its "did this article go out" answer is behind an IPC call,
   * so it resolves here and re-finds the icon after the await, which a
   * concurrent rebuild would otherwise strand on a stale node.
   */
  private async refreshEmailLamp(): Promise<void> {
    const apply = (lamp: ChannelLampState) => {
      const changed = lamp !== this.emailLamp;
      this.emailLamp = lamp;
      if (changed) this.notifyDeployHandler();
      const icon = this.buttonFor('email')?.querySelector<HTMLElement>('.channel-icon');
      if (icon) updateChannelIconBadge(icon, channelBadge(lamp));
      // The audience tooltip is written elsewhere and asynchronously; re-run
      // it so the words behind an amber dot are never the previous state's.
      void this.refreshEmailButtonTooltip();
    };
    // Selection first, without waiting on the backend: an unselected channel
    // has no badge whatever its send history says.
    if (!this.state.email) return apply('off');
    if (this.channelErrors.has('email')) return apply('attention');
    if (!this.folderPath || !this.currentArticleId) return apply('pending');
    const captured = this.currentArticleId;
    // Last answer for THIS article paints while the fresh one is fetched.
    apply(this.emailLampByArticle.get(captured) ?? 'pending');
    try {
      const res = await commands.emailArticleLamp(this.folderPath, captured);
      // The article may have switched during the IPC round-trip, or the user
      // may have unchecked the channel — drop a stale result rather than paint
      // article A's lamp onto article B, or any lamp onto an unselected chip.
      if (this.currentArticleId !== captured || !this.state.email) return;
      if (res.status !== 'ok') return;
      // `has_draft` no longer drives a badge — selection is the outermost gate
      // for email too — but it still shows in the button's own tooltip.
      const lamp = res.data.sent ? 'current' : 'pending';
      this.emailLampByArticle.set(captured, lamp);
      apply(lamp);
    } catch {
      /* leave the current lamp */
    }
  }

  /**
   * Notify deploy handler to update its disabled state via EventBus
   */
  private notifyDeployHandler(): void {
    eventBus.emit<SyndicationStateChangedEvent>(Events.SYNDICATION_STATE_CHANGED, {
      enabledPlatforms: this.getEnabledPlatforms(),
      isOnArticle: this.isOnArticle,
      // Forward the navigation-resolved source so the deploy-handler's email
      // send consumes it directly (no url→source re-derivation at publish).
      articleSourcePath: this.currentSourcePath,
      copiesDue: this.copiesDue(),
    });
  }

  /** The post's chosen places, other than the site, whose lamp says a publish would send there. */
  private copiesDue(): string[] {
    if (!this.isOnArticle) return [];
    return this.getEnabledPlatforms().filter((p) => {
      if (p === 'website') return false;
      const lamp = p === 'email' ? this.emailLamp : this.deriveLamp(p, true);
      return lamp === 'pending' || lamp === 'attention';
    });
  }

  /**
   * Load channel buttons dynamically
   *
   * Discovers all active channels (built-in + plugin syndicators) and creates
   * buttons with their icons. All channels load icons via get_channel_icon,
   * regardless of source.
   */
  private loadPluginButtons(): Promise<void> {
    // One reconcile at a time: each picks its survivors from the DOM the last one left.
    const run = () => this.loadOnce();
    this.loading = this.loading.then(run, run);
    return this.loading;
  }

  private async loadOnce(): Promise<void> {
    try {
      // Fetch all active syndicator channels from backend
      const plugins = await invoke<PluginInfo[]>('get_syndicator_plugins');
      await this.reconcileButtons(plugins);
    } catch (err) {
      error(`❌ [PublicationManager] Failed to load channel buttons: ${err instanceof Error ? err.message : String(err)}`);
      // Gracefully degrade - syndication UI still works, just without channel buttons
    }
  }

  /**
   * Diff the live buttons against the current channel list — the pill MORPHS
   * instead of re-rendering. Stale buttons scale out, new buttons scale in,
   * survivors keep their DOM node (badge state repainted by applyStates).
   * Per-button animation only runs when the container already held channels:
   * the initial population appears with the pill itself, not as N staggered
   * scale-ins.
   */
  private async reconcileButtons(plugins: PluginInfo[]): Promise<void> {
    this.rows.clear();
    for (const p of plugins) this.rows.set(p.name, p);

    const wanted = new Set(plugins.map((p) => p.name));
    const survivors = new Map<string, HTMLButtonElement>();
    let hadButtons = false;
    for (const btn of Array.from(
      this.container.querySelectorAll<HTMLButtonElement>('.moss-syndication-button'),
    )) {
      // A button already scaling out stays on its way out.
      if (btn.classList.contains('channel-leave')) continue;
      hadButtons = true;
      const platform = btn.dataset.platform;
      if (platform && wanted.has(platform) && !survivors.has(platform)) {
        survivors.set(platform, btn);
      } else {
        this.removeButtonAnimated(btn);
      }
    }

    for (let i = 0; i < plugins.length; i++) {
      const plugin = plugins[i];
      if (survivors.has(plugin.name)) {
        // Kept node; reseed the per-page selection defaults the full
        // re-render reseeds via addPluginButton (see the seeding
        // comments there).
        this.state[plugin.name] ??= false;
        this.channelInstallDefault[plugin.name] = false;
        continue;
      }
      // New channel: insert before the first survivor that follows it in
      // backend order, so the pill keeps the backend's ordering.
      let before: HTMLButtonElement | null = null;
      for (let j = i + 1; j < plugins.length && !before; j++) {
        before = survivors.get(plugins[j].name) ?? null;
      }
      await this.addPluginButton(plugin, { animate: hadButtons, before });
    }

    for (const btn of Array.from(
      this.container.querySelectorAll<HTMLButtonElement>('.moss-syndication-button'),
    )) {
      if (btn.dataset.platform) this.applyRefusedState(btn, btn.dataset.platform);
    }
  }

  /**
   * Add a single channel button to the UI
   */
  private async addPluginButton(
    plugin: PluginInfo,
    opts?: { animate?: boolean; before?: HTMLButtonElement | null },
  ): Promise<void> {
    try {
      const button = document.createElement('button');
      button.className = 'moss-syndication-button';
      button.dataset.platform = plugin.name;
      button.setAttribute('aria-label', t('pubmgr.channel.aria.toggleSyndication', { name: this.getPluginDisplayName(plugin.name) }));
      button.setAttribute('data-tooltip', this.getPluginDisplayName(plugin.name));

      // Load icon content. get_channel_icon is the one icon path for every
      // channel source (builtin → installed plugin → bundled fallback);
      // a failure falls back to the letter glyph.
      let iconSvg: string | null = null;
      try {
        iconSvg = await invoke<string>('get_channel_icon', {
          channelId: plugin.name
        });
      } catch (err) {
        warn(`⚠️ [PublicationManager] Failed to load icon for ${plugin.name}, using fallback: ${err instanceof Error ? err.message : String(err)}`);
      }

      // Per-page "Enabled" intent is in-memory and defaults to UNSELECTED for
      // every syndicator channel: a freshly opened folder publishes web-only,
      // and the user opts into each channel per publish by clicking its icon.
      // Only the website channel is selected by default. Button *presence* is
      // governed by get_syndicator_plugins (the installed channels) above —
      // not by this seed.
      this.state[plugin.name] = false;

      // The article-switch handler re-derives `state.email` from this channel
      // default on untouched articles. Website-only default means it is false,
      // matching the per-article armed map's own `false` default in
      // channel-icon-state.ts.
      this.channelInstallDefault[plugin.name] = false;

      // Mount the channel glyph. Badge is set by applyButtonState below.
      const channelIcon = createChannelIcon({
        iconSvg,
        fallbackLetter: this.getPluginDisplayName(plugin.name),
      });
      button.appendChild(channelIcon);

      // Add to container. `before` places a reconciled button in backend
      // order; `animate` scales the new button in — its 36px slot eases open
      // via .channel-enter, so the top-anchored pill grows downward smoothly
      // instead of jumping the buttons below it (reduced motion jump-cuts).
      if (opts?.animate) {
        button.classList.add('channel-enter');
        this.insertButton(button, opts?.before ?? null);
        void button.offsetWidth; // commit the collapsed start state
        button.classList.remove('channel-enter');
      } else {
        this.insertButton(button, opts?.before ?? null);
      }
    } catch (err) {
      error(`❌ [PublicationManager] Failed to add ${plugin.name} button: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  private insertButton(button: HTMLButtonElement, before: Element | null): void {
    if (before) {
      this.container.insertBefore(button, before);
    } else {
      this.container.appendChild(button);
    }
  }

  /**
   * Scale a channel button out and detach it (the reverse morph of
   * .channel-enter). Removal waits for the height transition so siblings and
   * the pill's centered height ease; reduced motion (or a lost transitionend)
   * falls back to immediate/timed removal.
   */
  private removeButtonAnimated(button: HTMLButtonElement): void {
    const reduced =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduced) {
      button.remove();
      return;
    }
    button.classList.add('channel-leave');
    let removed = false;
    const detach = () => {
      if (removed) return;
      removed = true;
      button.remove();
    };
    button.addEventListener('transitionend', (e) => {
      if (e.propertyName === 'height') detach();
    });
    // Fallback: transitions can be suppressed (test DOM, display:none pill).
    window.setTimeout(detach, 400);
  }

  /**
   * Convert a channel id to its localized display name for tooltips/aria.
   *
   * Single source: the i18n `channelName` resolver (`channels.name.<id>`), so
   * a Chinese user sees Chinese channel names and no hardcoded English string
   * reaches the UI. A plugin moss does not ship can have no key, so its
   * publisher's name is passed as the fallback — without it the rail showed a
   * Title-Cased id and logged a console warning per button per navigation,
   * for a channel that is working exactly as intended.
   */
  getPluginDisplayName(pluginName: string): string {
    return channelName(pluginName, this.rows.get(pluginName)?.display_name ?? null);
  }

  /**
   * Get current publication state
   */
  getState(): PublicationState {
    return { ...this.state };
  }

  /**
   * Get list of enabled platforms
   */
  getEnabledPlatforms(): string[] {
    return Object.entries(this.state)
      .filter(([_, enabled]) => enabled)
      .map(([platform]) => platform);
  }

  /**
   * Check if a platform is enabled
   */
  isEnabled(platform: string): boolean {
    return this.state[platform] ?? false;
  }

  /**
   * Reload plugin buttons for a new folder
   * Called when switching to a different website
   */
  async reloadPlugins(): Promise<void> {
    // Buttons are NOT cleared here: loadPluginButtons reconciles the live
    // buttons against the new channel list, so an install/uninstall morphs
    // the pill (new button scales in, removed scales out) instead of
    // re-rendering every node.

    // Reset to website-only on every folder open/switch: website re-asserts as
    // selected, and all syndicator channels start unselected (seeded in
    // addPluginButton). This intentionally drops any prior-folder website
    // toggle — "only website is selected by default". See channels.md.
    this.state = { website: true };

    // Clear the per-article email arm map so a re-preview starts clean.
    resetEmailIconState();

    await this.repaintChannels();

    // Notify subscribers that plugin buttons have been reloaded
    // This allows plugin-installer to recreate its "+" button
    eventBus.emit(Events.PLUGINS_RELOADED, {});
  }

  /**
   * Cleanup resources
   */
  destroy(): void {
    this.unsubscribeLocale?.();
    this.unsubscribeLocale = null;
    this.unsubscribeTrust?.();
    this.unsubscribeTrust = null;
    this.unsubscribeUrlChanged?.();
    this.unsubscribeUrlChanged = null;
    this.unsubscribeEmailSubscribersChanged?.();
    this.unsubscribeEmailSubscribersChanged = null;
    this.unsubscribeEmailSendResult?.();
    this.unsubscribeEmailSendResult = null;
  }

  /**
   * Check if currently viewing an article that can be syndicated
   */
  isViewingArticle(): boolean {
    return this.isOnArticle;
  }

}

/**
 * The email button's tooltip: who a send of this post reaches (the composer's
 * count, `postAudience`), then its lamp in words. A failed read leaves the
 * tooltip as it was. Tooltips go through `data-tooltip=`, never `title=`.
 */
async function updateEmailButtonTooltip(
  button: HTMLElement, projectPath: string, post: string | null, lamp: ChannelLampState,
): Promise<void> {
  const audience = await postAudience(projectPath, post);
  if (!audience) return;
  const { count, scope } = audience;
  const tooltip = scope === ''
    ? t(count === 1 ? 'pubmgr.email.tooltip.allOne' : 'pubmgr.email.tooltip.allMany', { count })
    : count === 0
      ? t('pubmgr.email.tooltip.scopeSkipped', { scope })
      : t(count === 1 ? 'pubmgr.email.tooltip.scopeOne' : 'pubmgr.email.tooltip.scopeMany', { scope, count });
  setLampTooltip(button, lampTooltip(tooltip, lamp));
  button.removeAttribute('title');
}
