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
import { commands, type ChannelChoice, type PluginInfo, type ResumeDraft } from '../../bindings';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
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
import { refusalWords } from '../deploy/receipt-copies';
import { channelDecision, channelQuestion, copyOf, sameDraft, type ChannelAsk, type ChannelMark, type Decision, type Target, type Token } from './channel-mark';
import { mossAlert, mossChoose } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';
import { openCopyMenu } from './copy-menu';
import { checkCopies } from '../../platform/copies';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { onMossEvent } from '@symbiosis-lab/moss-ui/ui/utils/moss-events';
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

/** A send of this channel's copy alone, a refused or uncertain one too. */
const retry = (channel: string) => ({ channel, kind: 'retry' as const });

/**
 * Globe glyph for the website button. Inlined here rather than fetched via
 * `get_channel_icon` because website is not a registry channel — it's the
 * primary publish destination and predates the syndicator pipeline.
 */
const WEBSITE_GLYPH_SVG = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/><path d="M2 12h20"/></svg>`;

/**
 * The website button with its globe ChannelIcon mounted. The badge is set later by
 * applyButtonState based on enabled/deploying state.
 */
export function mountWebsiteGlobe(): HTMLElement | null {
  const button = document.querySelector<HTMLElement>('.moss-syndication-button[data-platform="website"]');
  button?.appendChild(createChannelIcon({ iconSvg: WEBSITE_GLYPH_SVG, fallbackLetter: 'W' }));
  return button;
}

export interface PublicationState {
  website: boolean;
  [pluginName: string]: boolean;
}

/** What a question's answer sets going at once. */
export interface PublishNow {
  publish(): void;
  /** Send this post's copy to these networks, and nothing else. */
  sendOnly(...targets: Array<{ channel: string } & Target>): void;
}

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
  private now: PublishNow | null = null;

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
  /** The draft the running send took from the person's choice: it stays marked on while it is that channel's draft. */
  private takenDraft?: ResumeDraft;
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

  /** What the last publish left, from the change set only the deploy handler holds: `changed` lists the pages edited since, null while that is unknown. */
  private site: { current: boolean; changed: ReadonlySet<string> | null } = { current: false, changed: null };
  /** Publish again was answered for a site with nothing new. */
  private siteAgain = false;
  /** The website or newsletter whose last send failed. Not wiped on navigation: a failure you can navigate away from is one nobody fixes. */
  private channelErrors: Map<string, 'failed' | 'unreachable'> = new Map();
  /** Whether each post's newsletter went out, so a seen post paints its mark
   * at once instead of blinking for the IPC round-trip. */
  private emailSent: Map<string, boolean> = new Map();
  private unsubscribeUrlChanged: (() => void) | null = null;
  private unsubscribeEmailSubscribersChanged: (() => void) | null = null;
  private fileChanged: Promise<() => void> | null = null;
  private signInClosing: Promise<() => void> | null = null;

  // Project path for backend commands that need it (e.g. email channel
  // tooltip needs to know which folder to query). Set via setFolderPath()
  // by app.ts on `config-ready` and `build-config-changed` events.
  private folderPath: string | null = null;
  /** The resolved article-id for the email lamp query. */
  private currentArticleId: string | null = null;
  private unsubscribeEmailSendResult: (() => void) | null = null;
  private unsubscribeLocale: (() => void) | null = null;
  private unsubscribeSettings: (() => void) | null = null;
  private unsubscribeTrust: (() => void) | null = null;
  private loading: Promise<void> = Promise.resolve();

  constructor(containerId: string = 'moss-syndication-buttons') {
    const container = document.getElementById(containerId);
    if (!container) {
      throw new Error(`Publication container '${containerId}' not found`);
    }
    this.container = container;

    // Get the website button (now outside the syndication-buttons container)
    this.websiteButton = mountWebsiteGlobe();
  }

  /**
   * Set callback for when a channel's settings are requested
   * (right-click on a channel button).
   */
  setSettingsClickHandler(handler: (platform: string) => void): void {
    this.onSettingsClick = handler;
  }

  setPublishNow(now: PublishNow): void {
    this.now = now;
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
    // A `syndicated:` edited on disk changes the page's channels with no navigation.
    this.fileChanged = onMossEvent('FileChanged', ({ payload }) => {
      const page = this.choicePage();
      if (page && payload.modified_paths?.includes(page.source)) void this.choices.refresh();
    });
    // A sign-in anywhere can change any network's account.
    this.signInClosing = onMossEvent('SignInClosing', () => this.forgetAccounts());

    // Subscribe to email-channel state changes so the email button tooltip
    // (audience count / send mode) refreshes without polling.
    this.subscribeToEmailStateChanges();

    // Subscribed before the listing, which can wait on files still in the cloud.
    // An Allow anywhere changes which channels the loader refuses.
    this.unsubscribeTrust = onTrustChange(() => void this.repaintChannels());
    // applyStaticStrings does not rewrite lamp words, so repaint them here.
    this.unsubscribeLocale = onLocaleChange(() => this.paintChannels());

    // Load plugin buttons dynamically
    await this.loadPluginButtons();

    this.unsubscribeSettings = eventBus.on(Events.SETTINGS_MODAL_CLOSED, () => this.forgetAccounts());

    // Apply initial states (including website button)
    this.applyStates();

    // Refresh email button tooltip once buttons exist. setFolderPath may
    // have been called before initialize() — if so the path is set; if
    // not, this is a no-op and the later setFolderPath call will refresh.
    void this.refreshEmailButtonTooltip();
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
        const source = data.isArticle ? data.sourcePath : null;
        const opened = source !== this.currentSourcePath;
        if (opened) {
          this.beginVisit();
          this.currentArticleId = null;
        }
        this.currentSourcePath = source;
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
        this.applyStates();
        void this.choices.refresh();
        if (opened) void this.checkThenRemove();
      }
    );
    window.addEventListener('online', this.onOnline);
  }

  private readonly onOnline = (): void => void this.checkThenRemove();

  /** Check the copies, then run a removal that waited for the network. */
  private async checkThenRemove(): Promise<void> {
    const visit = this.choices.visit;
    if (!(await this.checkCopies()) || visit !== this.choices.visit) return;
    const waiting = this.choices.removing();
    if (waiting.length) this.now?.sendOnly(...waiting.map(retry));
  }

  /**
   * Forget the page's copies their networks no longer have. Offline nothing is
   * asked and nothing changes. True when the page is still the one checked.
   */
  async checkCopies(): Promise<boolean> {
    const page = this.choicePage();
    if (!navigator.onLine || !page || (this.choices.settled && !this.choices.hasCopy())) return false;
    const visit = this.choices.visit;
    const res = await checkCopies(page.folder, page.source);
    if (visit !== this.choices.visit) return false;
    if (!this.choices.settled || (res.status === 'ok' && res.data.length)) await this.choices.refresh();
    return visit === this.choices.visit && this.choices.settled;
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
    this.choices.forgetAccounts();
    void this.choices.refresh();
  }

  private forgetAccounts(): void {
    this.choices.forgetAccounts();
    this.applyStates();
  }

  private isCopyChannel(platform: string): boolean {
    return platform !== 'website' && platform !== 'email';
  }

  private beginVisit(): void {
    this.choices.reset();
  }

  /** The page behind this page's channel buttons. */
  private choicePage(): ChoicePage | null {
    return this.folderPath && this.isOnArticle && this.currentSourcePath ? postPage(this.folderPath, this.currentSourcePath) : null;
  }

  /** A selected draft the page no longer holds, or a selection the file turned off, is dropped. */
  private paintChoices(choices: ChannelChoice[]): void {
    for (const choice of choices) {
      const intent = this.choices.intentOf(choice.channel);
      if (intent.kind === 'selected' && (!choice.on || (intent.draft && !sameDraft(choice.resume_draft, intent.draft)))) {
        this.choices.begin(choice.channel);
      }
    }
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
    // A delivered send is known before the backend is asked again; one with
    // no deliveries lets the backend answer.
    this.unsubscribeEmailSendResult = eventBus.on<EmailSendResultEvent>(
      Events.EMAIL_SEND_RESULT,
      (result) => {
        if (this.currentArticleId) {
          if (result.sent > 0) this.emailSent.set(this.currentArticleId, true);
          else this.emailSent.delete(this.currentArticleId);
        }
        this.applyStates();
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
    if (this.folderPath !== folderPath) {
      this.beginVisit();
      this.emailSent.clear();
    }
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
    await updateEmailButtonTooltip(button, this.folderPath, this.currentArticleId, this.markOf('email').lamp);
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
        const { lamp } = this.markOf(platform);
        const name = this.getPluginDisplayName(platform);
        setLampTooltip(button, lampTooltip(name, lamp, this.choices.of(platform)?.resume_draft ? undefined : this.choices.originOf(platform)));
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

    // Right-click a channel → its copy's menu when it has one, else that
    // channel's settings section. Reaches settings even on
    // .syndicator-disabled buttons (they keep pointer events for exactly this
    // + tooltips).
    this.container.addEventListener('contextmenu', (event) => {
      const target = event.target as HTMLElement;
      const button = target.closest('.moss-syndication-button') as HTMLButtonElement;
      if (!button) return;
      const platform = button.dataset.platform;
      if (!platform) return;
      event.preventDefault();
      const choice = this.isCopyChannel(platform) ? this.choices.of(platform) : undefined;
      const copy = choice && copyOf(choice);
      const visit = this.choices.visit;
      if (copy && this.choices.settled) {
        return openCopyMenu(event, this.getPluginDisplayName(platform), copy, {
          remove: () => void this.changeRemoval(platform, visit, true),
          keep: () => void this.changeRemoval(platform, visit, false),
          settings: () => this.openChannelSettings(platform),
        });
      }
      this.openChannelSettings(platform);
    });
  }

  /** Delete the copy on its network: now when online, else once the network returns. */
  private async changeRemoval(platform: string, visit: number, remove: boolean): Promise<void> {
    if (visit !== this.choices.visit) return;
    const result = await this.choices.remove(platform, remove);
    if (result.kind !== 'committed' || visit !== this.choices.visit) return;
    if (remove && navigator.onLine && this.choices.of(platform)?.rest.at === 'removing') this.now?.sendOnly(retry(platform));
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
   * A channel button's click. A gray or amber channel answers with a question,
   * and a second post waiting to go is taken back. Otherwise it turns on or
   * off: a copy channel's choice lives in the post's own
   * file, its `syndicate:`. The website and email stay a per-publish choice in
   * memory.
   */
  togglePlatform(platform: string): void {
    if (!this.isCopyChannel(platform)) {
      const { ask, second } = this.markOf(platform);
      if (ask) return void this.ask(platform, ask, null);
      if (second) {
        this.siteAgain = false;
        return this.applyStates();
      }
      return this.turn(platform, !this.state[platform]);
    }
    if (!this.choices.settled) {
      const visit = this.choices.visit;
      void this.choices.refresh().then((result) => {
        if (visit !== this.choices.visit) return;
        // A simultaneous refresh can supply the answer for this visit.
        if (result === 'failed') showToast({ what: t('channels.load_failed'), severity: 'Blocking' });
        else if (this.choices.settled) this.togglePlatform(platform);
      });
      return;
    }
    const { click } = this.decisionOf(platform);
    // Every press ends the one before it on this channel.
    const press = this.choices.begin(platform);
    if (click === 'off') {
      this.takenDraft = undefined;
      this.choices.hold(press, { kind: 'saving', t: press, on: false });
      this.applyStates();
      void this.choices.toggle(platform, false).then(() => this.drop(press));
    } else if (click === 'take-back') {
      void this.choices.again(platform, false);
    } else if (click === 'enable') {
      void this.enable(press);
    } else if (click === 'turn-on') {
      void this.choices.toggle(platform, true).then((result) => {
        if (result.kind === 'committed') void this.askToSignIn(press);
      });
    } else {
      void this.ask(platform, click.ask, press);
    }
  }

  /** Turning a channel on while nobody is signed in to it asks to sign in, the one moment the sign-in matters. */
  private async askToSignIn(press: Token): Promise<void> {
    const platform = press.channel;
    if (!this.rows.get(platform)?.login_capable) return;
    const out = await this.accountOut(platform);
    if (!out || !this.choices.owns(press)) return;
    this.choices.setAccount(platform, true);
    await this.ask(platform, { about: 'signed-out', failed: false }, press);
  }

  /** A publish with nothing it can send opens the question of the first of these that waits for the author. */
  askFirst(platforms: readonly string[]): void {
    for (const platform of platforms) {
      const { lamp, ask } = this.markOf(platform);
      if (lamp === 'attention' && ask) return void this.ask(platform, ask, this.isCopyChannel(platform) ? this.choices.begin(platform) : null);
    }
  }

  /**
   * Turn on a channel whose copy opens the network's editor, holds a draft, or
   * whose state is unread. The account is checked first where it matters; only
   * this press can select the draft, and only Publish can send it.
   */
  private async enable(press: Token): Promise<void> {
    const channel = press.channel;
    const choice = this.choices.of(channel);
    if (!choice) return;
    const target = choice.resume_draft ?? null;
    const resend = choice.rest.at === 'needs' && !target;
    const checks = !!target || (!!this.rows.get(channel)?.login_capable && !!choice.opens_editor);
    if (checks) {
      this.choices.hold(press, { kind: 'checking', t: press });
      this.applyStates();
      let account = await this.account(channel);
      if (!this.choices.owns(press)) return;
      if (account?.state === 'signed-out' || account?.state === 'no-account') {
        const connected = await commands.connectAccount(channel, {}).catch(() => null);
        if (!this.choices.owns(press)) return;
        account = connected?.status === 'ok' ? await this.account(channel) : null;
        if (!this.choices.owns(press)) return;
      }
      if (account?.state !== 'signed-in' || (target && account.verified_id !== target.account)) {
        this.drop(press);
        if (!account || account.state === 'unread' || (target && account.state === 'signed-in' && !account.verified_id)) {
          this.openChannelSettings(channel);
        } else if (account.state === 'signed-in') {
          void mossAlert(t('pubmgr.linkedin.article_account'));
        }
        return;
      }
      this.choices.setAccount(channel, false);
    }
    if (resend) {
      this.choices.hold(press, { kind: 'saving', t: press, on: true });
      this.applyStates();
      const saved = (await this.choices.again(channel, true)).kind === 'committed';
      if (!this.choices.owns(press)) return;
      if (!saved || this.choices.of(channel)?.rest.at !== 'goes') return this.drop(press);
    }
    if (!checks) return this.drop(press);
    const current = this.choices.of(channel);
    if (!sameDraft(current?.resume_draft, target)) return this.drop(press);
    const on = (current?.on && !this.choices.writing) || (await this.choices.toggle(channel, true)).kind === 'committed';
    if (!this.choices.owns(press)) return;
    const confirmed = this.choices.of(channel);
    if (on && confirmed?.on && sameDraft(confirmed.resume_draft, target)) this.choices.hold(press, { kind: 'selected', t: press, draft: target });
    else this.choices.hold(press, { kind: 'idle' });
    this.applyStates();
  }

  /** The press is over: the channel rests as its file says. */
  private drop(press: Token): void {
    if (this.choices.hold(press, { kind: 'idle' })) this.applyStates();
  }

  private turn(platform: string, newState: boolean): void {
    if (this.isCopyChannel(platform)) {
      void this.choices.toggle(platform, newState);
      return;
    }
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

  /** `press`: the one that opened the question; null for the website and email, which hold no page choice. */
  private async ask(platform: string, asked: ChannelAsk, press: Token | null): Promise<void> {
    const source = this.currentSourcePath;
    const name = platform === 'website' ? t('pubmgr.website.label') : this.getPluginDisplayName(platform);
    const { title, body, choices } = channelQuestion(await this.dated(asked), name);
    const act = choices[await mossChoose(title, choices.map(([label]) => label), body)]?.[1] ?? 'cancel';
    if (typeof act === 'object') return openExternal(act.open).catch((e) => warn(`[publication] not opened: ${e}`));
    // The answer was about the press, on the visit, it was asked on.
    if (act === 'cancel' || (press ? !this.choices.owns(press) : source !== this.currentSourcePath)) return;
    if (act === 'leave-out') return this.turn(platform, false);
    if (act === 'sign-in' && press) return this.signIn(press, asked.about === 'signed-out' && asked.failed);
    if (platform === 'website') {
      this.state.website = true;
      // A site already up to date goes out only when it is asked for again.
      this.siteAgain = this.site.current;
      if (act !== 'try-again') return this.applyStates();
    }
    if (!this.isCopyChannel(platform)) {
      // Until the failure is cleared the channel waits for an answer, and a publish leaves it out.
      this.clearChannelError(platform);
      return this.now?.publish();
    }
    if (act === 'again') { await this.choices.again(platform, true); return; }
    this.now?.sendOnly(retry(platform));
  }

  /** When and where it went out, for the two channels whose record is not in the page's choices. */
  private async dated(ask: ChannelAsk): Promise<ChannelAsk> {
    if (!this.folderPath) return ask;
    try {
      if (ask.about === 'site') {
        const res = await commands.getDeploymentStatus(this.folderPath);
        if (res.status === 'ok') return { ...ask, url: res.data.url, since: res.data.deployed_at };
      } else if (ask.about === 'mail' && this.currentArticleId) {
        const res = await commands.emailGetSendRecord(this.folderPath, this.currentArticleId);
        if (res.status === 'ok' && res.data) return { ...ask, since: res.data.sent_at };
      }
    } catch (e) {
      warn(`[publication] no date for the question: ${e}`);
    }
    return ask;
  }

  /** A copy that failed for want of the sign-in goes out after it; one that only waited turns green. */
  private async signIn(press: Token, failed: boolean): Promise<void> {
    const platform = press.channel;
    const res = await commands.connectAccount(platform, {}).catch(() => null);
    if (!this.choices.owns(press)) return;
    // Some networks ask for a server or a key first, which their settings hold.
    if (res?.status !== 'ok') return this.openChannelSettings(platform);
    // A window closed without signing in is `ok` too; only the account says which it was.
    const out = (await this.accountOut(platform)) ?? false;
    if (!this.choices.owns(press)) return;
    this.choices.setAccount(platform, out);
    this.applyStates();
    if (!out && failed && this.markOf(platform).ask?.about === 'failed') this.now?.sendOnly(retry(platform));
  }

  /** Ask a network's account once, where a sign-in is all that stands between its copy and the next publish. */
  private async readAccount(platform: string): Promise<void> {
    if (!this.rows.get(platform)?.login_capable) return;
    const { lamp, ask } = this.markOf(platform);
    if (lamp !== 'pending' && ask?.about !== 'signed-out') return;
    if (await this.choices.readAccount(platform, () => this.accountOut(platform))) this.applyStates();
  }

  private async account(platform: string) {
    const answer = await commands.channelAccount(platform).catch(() => null);
    return answer?.status === 'ok' ? answer.data : null;
  }

  /** Whether nobody is signed in to a network; null where its account can't be read. */
  private async accountOut(platform: string): Promise<boolean | null> {
    const state = (await this.account(platform))?.state;
    if (state === 'signed-out' || state === 'no-account') return true;
    return state === 'signed-in' ? false : null;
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
      const res = await commands.getArticleEmailDefaults(this.folderPath, this.currentSourcePath);
      if (res.status === 'ok' && res.data.article_path) setEmailIconState(res.data.article_path, value);
    } catch (e) {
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

    const isEnabled = this.isEnabled(platform);
    button.classList.toggle('enabled', isEnabled);
    button.setAttribute('aria-pressed', isEnabled.toString());

    if (!channelIcon) return;
    const { lamp } = this.markOf(platform);
    updateChannelIconBadge(channelIcon, channelBadge(lamp));
    button.classList.toggle('already-out', lamp === 'current');
    if (platform === 'email') {
      void this.refreshEmailButtonTooltip();
      void this.readEmailSent();
      return;
    }
    const choice = this.choices.of(platform);
    // A press being answered, or one that checks the account itself, needs no read here.
    if (this.isCopyChannel(platform) && !choice?.resume_draft && this.choices.intentOf(platform).kind === 'idle' && this.decisionOf(platform).click !== 'enable') void this.readAccount(platform);
    // A "navigate to an article first" chip outranks the lamp; its tooltip is updateSyndicatorDisabledState's.
    if (!button.classList.contains('syndicator-disabled')) {
      const name = platform === 'website' ? t('pubmgr.website.label') : this.getPluginDisplayName(platform);
      const rest = choice?.rest;
      const refused = rest?.at === 'needs' && rest.failed ? refusalWords(rest.cause ?? 'unknown', rest.reason ?? '', name) : '';
      const lampWords = lampTooltip(name, lamp, choice?.resume_draft ? undefined : this.choices.originOf(platform));
      setLampTooltip(button, refused ? `${lampWords} · ${refused}` : lampWords);
    }
  }

  /** A channel's mark and what its click asks, from its own record. */
  private markOf(platform: string): ChannelMark {
    const on = this.state[platform] ?? false;
    const failed = on ? this.channelErrors.get(platform) : undefined;
    if (platform === 'website') {
      if (failed) return { lamp: 'attention', ask: { about: 'site-failed', unreachable: failed === 'unreachable' } };
      if (on && (!this.site.current || this.siteAgain)) return { lamp: 'pending', second: this.siteAgain };
      return this.site.current ? { lamp: 'current', ask: { about: 'site', url: null, since: null } } : { lamp: 'off' };
    }
    // A channel that can't take this page has no mark.
    if (!this.isOnArticle || this.rows.get(platform)?.refusal) return { lamp: 'off' };
    if (platform === 'email') {
      if (this.currentArticleId && this.emailSent.get(this.currentArticleId)) return { lamp: 'current', ask: { about: 'mail', since: null } };
      if (failed) return { lamp: 'attention', ask: { about: 'mail-failed' } };
      return { lamp: on ? 'pending' : 'off' };
    }
    return this.decisionOf(platform).mark;
  }

  /** A copy channel's button, from its page choice, this visit's press and its account. */
  private decisionOf(platform: string): Decision {
    const choice = this.choices.of(platform);
    return channelDecision({
      choice,
      edited: this.pageEdited(),
      account: this.choices.accountOf(platform),
      intent: this.choices.intentOf(platform),
      taken: this.takenDraft,
      editor: !!this.rows.get(platform)?.login_capable && !!choice?.opens_editor,
    });
  }

  private pageEdited(): boolean | null {
    const page = this.choicePage();
    return page && this.site.changed ? this.site.changed.has(page.source) : null;
  }

  /** The deploy handler's word on what the last publish left. The same `changed` object means the same set. */
  setSite(current: boolean, changed: ReadonlySet<string> | null): void {
    if (current === this.site.current && changed === this.site.changed) return;
    this.site = { current, changed };
    if (!current) this.siteAgain = false;
    this.paintChannels();
  }

  /** The website's or newsletter's last send failed, or the site stopped answering. */
  setChannelError(platform: string, why: 'failed' | 'unreachable'): void {
    this.channelErrors.set(platform, why);
    this.applyStates();
  }

  /** Taken off when the channel is published to again. */
  clearChannelError(platform: string): void {
    if (this.channelErrors.delete(platform)) this.applyStates();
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

  /** Whether this post's newsletter went out is behind an IPC call; a new answer repaints. */
  private async readEmailSent(): Promise<void> {
    const article = this.currentArticleId;
    if (!this.folderPath || !article) return;
    try {
      const res = await commands.emailArticleLamp(this.folderPath, article);
      if (res.status !== 'ok' || this.emailSent.get(article) === res.data.sent) return;
      this.emailSent.set(article, res.data.sent);
      this.applyStates();
    } catch {
      /* leave the current mark */
    }
  }

  /**
   * Notify deploy handler to update its disabled state via EventBus
   */
  /** What the next publish is for: the green places. A website already up to date is live for the copies to link to, so it stays home, on or off, as its look says. */
  private goesOut(): string[] {
    return Object.keys(this.state).filter((p) => this.markOf(p).lamp === 'pending' && (this.isCopyChannel(p) ? !!this.decisionOf(p).target : this.isEnabled(p)));
  }

  private notifyDeployHandler(): void {
    const going = this.goesOut();
    const copies = this.isOnArticle ? Object.keys(this.state).filter((p) => this.isCopyChannel(p)).map((p) => [p, this.decisionOf(p)] as const) : [];
    const due = this.isOnArticle ? going.filter((p) => p !== 'website') : [];
    const asking = Object.keys(this.state).map((p) => ({ channel: p, mark: this.markOf(p) })).filter(({ mark }) => mark.lamp === 'attention')
      .map(({ channel, mark }) => ({ channel, signedOut: mark.ask?.about === 'signed-out' }));
    const resume = copies.map(([p, d]) => (going.includes(p) ? d.target : undefined)).find((target) => target?.kind === 'resume');
    eventBus.emit<SyndicationStateChangedEvent>(Events.SYNDICATION_STATE_CHANGED, {
      enabledPlatforms: going,
      isOnArticle: this.isOnArticle,
      // Forward the navigation-resolved source so the deploy-handler's email
      // send consumes it directly (no url→source re-derivation at publish).
      articleSourcePath: this.currentSourcePath,
      visit: this.choices.visit,
      copiesDue: due,
      editors: due.filter((p) => this.choices.of(p)?.opens_editor),
      asking,
      anyOn: this.getEnabledPlatforms().length > 0,
      ...(resume?.kind === 'resume' ? { resumeDraft: resume.draft } : {}),
      // A channel the post is set for that this publish won't send waits for the author, so the send names its channels.
      byName: asking.some((a) => a.signedOut) || copies.some(([p, d]) => d.target?.kind === 'resume'
        || this.choices.intentOf(p).kind !== 'idle' || !!this.choices.of(p)?.resume_draft || (!!this.choices.of(p)?.on && !d.pressed)),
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
    return Object.fromEntries(Object.keys(this.state).map((p) => [p, this.isEnabled(p)])) as PublicationState;
  }

  /**
   * Get list of enabled platforms
   */
  getEnabledPlatforms(): string[] {
    return Object.keys(this.state).filter((platform) => this.isEnabled(platform));
  }

  /**
   * Check if a platform is enabled
   */
  isEnabled(platform: string): boolean {
    if (this.isCopyChannel(platform)) return this.decisionOf(platform).pressed;
    return this.state[platform] ?? false;
  }

  /** The send took the selected draft: the press is spent, and the lamp stays lit while that draft waits in its editor. */
  consumeDraft(source: string | null, selected: ResumeDraft): void {
    if (this.currentSourcePath !== source) return;
    for (const p of Object.keys(this.state)) {
      const intent = this.choices.intentOf(p);
      if (intent.kind !== 'selected' || intent.draft !== selected) continue;
      this.choices.begin(p);
      this.takenDraft = selected;
      this.applyStates();
    }
  }

  /**
   * Reload plugin buttons for a new folder
   * Called when switching to a different website
   */
  async reloadPlugins(): Promise<void> {
    this.beginVisit();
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
    this.unsubscribeSettings?.();
    this.unsubscribeSettings = null;
    this.unsubscribeTrust?.();
    this.unsubscribeTrust = null;
    this.unsubscribeUrlChanged?.();
    this.unsubscribeUrlChanged = null;
    void this.fileChanged?.then((off) => off());
    this.fileChanged = null;
    void this.signInClosing?.then((off) => off());
    this.signInClosing = null;
    window.removeEventListener('online', this.onOnline);
    this.unsubscribeEmailSubscribersChanged?.();
    this.unsubscribeEmailSubscribersChanged = null;
    this.unsubscribeEmailSendResult?.();
    this.unsubscribeEmailSendResult = null;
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
