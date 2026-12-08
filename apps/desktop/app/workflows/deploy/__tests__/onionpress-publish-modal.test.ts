/**
 * OnionPressPublishModal — the seta-parity first-publish wizard for the
 * OnionPress (Tor) host.
 *
 * Sibling of FirstPublishModal (isolation): pick an onion name → deploy →
 * success on the .onion address. Covered here:
 *   - up-front /status gate → empty state when OnionPress is down
 *   - name step live availability (check) + suggest + client-side validation
 *   - claim (register) → deploy → success; FIRST_PUBLISH_COMPLETE emit
 *   - success screen renders the .onion address + copy + View on Tor
 *   - register/deploy failure paths
 *
 * The command surface is injected as plain fakes — no bindings/invoke mock.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { OnionPressPublishModal } from '../onionpress-publish-modal';
import type {
  OnionPressCommands,
  OnionNameCheck,
  OnionNameRegister,
  OnionNameSuggest,
  OnionStatus,
  OnionDeployOutcome,
  PublishVerdict,
  Result,
  StackStartProgress,
} from '../onionpress-commands';
import { eventBus, Events, type FirstPublishCompleteEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

vi.mock('../../../feedback/app-feedback', () => ({
  suppressFeedbackToast: vi.fn(),
  releaseFeedbackToast: vi.fn(),
}));
import { suppressFeedbackToast, releaseFeedbackToast } from '../../../feedback/app-feedback';

const ok = <T>(data: T): Result<T> => ({ status: 'ok', data });

interface FakeConfig {
  status?: OnionStatus;
  /** What a recovery attempt (start + provision) yields. */
  ensureReady?: { installed: boolean; running: boolean };
  /** Status returned AFTER a successful recovery, when it differs. */
  statusAfterReady?: OnionStatus;
  suggest?: OnionNameSuggest;
  /** Folder-derived prefill (backend `derive_site_id_from_root`). */
  defaultName?: string;
  check?: (name: string) => OnionNameCheck;
  register?: (name: string) => OnionNameRegister;
  deploy?: OnionDeployOutcome;
}

function fakeDeps(cfg: FakeConfig = {}): OnionPressCommands & {
  calls: { register: string[]; check: string[] };
  /** Fire a publish-verdict at whatever the modal subscribed (no-op before open). */
  fireVerdict: (v: PublishVerdict) => void;
  verdictUnsubscribed: () => boolean;
} {
  const calls = { register: [] as string[], check: [] as string[] };
  let recovered = false;
  let verdictCb: ((v: PublishVerdict) => void) | null = null;
  let unsubscribed = false;
  return {
    calls,
    fireVerdict: (v) => verdictCb?.(v),
    verdictUnsubscribed: () => unsubscribed,
    subscribePublishVerdict: vi.fn((cb: (v: PublishVerdict) => void) => {
      verdictCb = cb;
      unsubscribed = false;
      return () => {
        unsubscribed = true;
        verdictCb = null;
      };
    }),
    onionpressStatusProbe: vi.fn(async () => {
      if (recovered && cfg.statusAfterReady) return ok(cfg.statusAfterReady);
      return ok(cfg.status ?? { running: true, onion_address: null });
    }),
    onionpressEnsureReady: vi.fn(async () => {
      recovered = true;
      return ok(cfg.ensureReady ?? { installed: true, running: true });
    }),
    onionpressNameSuggest: vi.fn(async () => ok(cfg.suggest ?? { name: '' })),
    onionpressDefaultName: vi.fn(async () => ok({ name: cfg.defaultName ?? '' })),
    onionpressNameCheck: vi.fn(async (name: string) => {
      calls.check.push(name);
      return ok(
        cfg.check?.(name) ?? { available: true, reason: '', suggestions: [], reachable: true },
      );
    }),
    onionpressNameRegister: vi.fn(async (name: string) => {
      calls.register.push(name);
      return ok(
        cfg.register?.(name) ?? {
          ok: true,
          name,
          address: `${name}abc.onion`,
          url: `http://${name}abc.onion/`,
        },
      );
    }),
    onionpressOpenUrl: vi.fn(async () => ok({ opened_with: 'tor-browser' })),
    deploy: vi.fn(
      async () =>
        cfg.deploy ?? { ok: true, url: null, message: null },
    ),
  };
}

/** Flush pending macrotasks (debounce timers) + microtasks. */
const flush = () => new Promise<void>((r) => setTimeout(r, 0));

function open(
  deps: OnionPressCommands,
  extra: Partial<{
    mode: 'publish' | 'claim';
    onClaimed: () => void;
  }> = {},
): OnionPressPublishModal {
  const modal = new OnionPressPublishModal('/tmp/site', {
    deps,
    checkDebounceMs: 0,
    ...extra,
  });
  modal.open();
  return modal;
}

const q = (sel: string) => document.querySelector(sel);
const txt = (sel: string) => document.querySelector(sel)?.textContent ?? '';

describe('OnionPressPublishModal', () => {
  let modal: OnionPressPublishModal | null = null;

  beforeEach(() => {
    document.body.innerHTML = '';
  });
  afterEach(() => {
    modal?.destroy();
    modal = null;
    document.body.innerHTML = '';
  });

  it('a down receiver is STARTED by moss, not handed back to the user', async () => {
    // moss installed the stack, so moss starts it. The user is never told to
    // go run OnionPress themselves.
    const deps = fakeDeps({
      status: { running: false, onion_address: null },
      ensureReady: { installed: true, running: true },
      statusAfterReady: { running: true, onion_address: null },
    });
    modal = open(deps);
    await flush();

    expect(deps.onionpressEnsureReady).toHaveBeenCalledOnce();
    expect(q('.onionpress-empty')).toBeNull();
    expect(q('[data-slot="onion-name"]')).not.toBeNull();
  });

  it('falls back to the empty state only when the stack is NOT installed', async () => {
    const deps = fakeDeps({
      status: { running: false, onion_address: null },
      ensureReady: { installed: false, running: false },
    });
    modal = open(deps);
    await flush();

    expect(q('.onionpress-empty')).not.toBeNull();
    // Copy points at installing, since starting is moss's job, not the user's.
    expect(txt('.onionpress-empty h2')).toContain('Install OnionPress');
    expect(q('[data-action="retry-probe"]')).not.toBeNull();
    expect(q('[data-slot="onion-name"]')).toBeNull();
    expect(deps.deploy).not.toHaveBeenCalled();
  });

  it('surfaces the empty state when recovery runs but the receiver stays down', async () => {
    const deps = fakeDeps({
      status: { running: false, onion_address: null },
      ensureReady: { installed: true, running: false },
    });
    modal = open(deps);
    await flush();

    expect(deps.onionpressEnsureReady).toHaveBeenCalledOnce();
    expect(q('.onionpress-empty')).not.toBeNull();
    expect(deps.deploy).not.toHaveBeenCalled();
  });

  it('retry re-probes and reaches the name step once OnionPress is up', async () => {
    let running = false;
    const deps = fakeDeps();
    (deps.onionpressStatusProbe as ReturnType<typeof vi.fn>).mockImplementation(
      async () => ok({ running, onion_address: null }),
    );
    modal = open(deps);
    await flush();
    expect(q('.onionpress-empty')).not.toBeNull();

    running = true;
    (q('[data-action="retry-probe"]') as HTMLElement).click();
    await flush();

    expect(q('[data-slot="onion-name"]')).not.toBeNull();
    expect(q('.onionpress-empty')).toBeNull();
  });

  it('a running receiver behind the pinned release routes through ensure-ready', async () => {
    // An old stack that is already up must not short-circuit into publishing
    // on its old pin — ensure-ready is what applies the update (and falls
    // back to the old install when the download can't be delivered).
    const deps = fakeDeps({
      status: { running: true, onion_address: null, update_available: true },
      ensureReady: { installed: true, running: true },
      statusAfterReady: { running: true, onion_address: null },
    });
    modal = open(deps);
    await flush();

    expect(deps.onionpressEnsureReady).toHaveBeenCalledOnce();
    expect(q('.onionpress-empty')).toBeNull();
    expect(q('[data-slot="onion-name"]')).not.toBeNull();
  });

  it('claim mode never routes a running stack through the update', async () => {
    // Registering a name for an already-published site neither needs nor
    // expects a stack replacement — a naming dialog must not quit a live site.
    const deps = fakeDeps({
      status: { running: true, onion_address: 'abcdef.onion', update_available: true },
    });
    modal = open(deps, { mode: 'claim' });
    await flush();

    expect(deps.onionpressEnsureReady).not.toHaveBeenCalled();
    expect(q('[data-slot="onion-name"]')).not.toBeNull();
  });

  it('prefills a suggested name and checks its availability on open', async () => {
    const deps = fakeDeps({ suggest: { name: 'sunflower' } });
    modal = open(deps);
    await flush(); // probe → name
    await flush(); // suggest prefill → check

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    expect(input.value).toBe('sunflower');
    expect(deps.onionpressNameSuggest).toHaveBeenCalled();
    expect(txt('[data-slot="availability"]')).toContain('Available');
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
  });

  it('does not check an obviously-invalid name (client-side gate)', async () => {
    const deps = fakeDeps();
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'ab'; // too short
    input.dispatchEvent(new Event('input'));
    await flush();

    expect(deps.calls.check).not.toContain('ab');
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);
    // The status line must say what's wrong, not just repeat the resting hint
    // — the two must render distinct text.
    expect(txt('[data-slot="availability"]')).not.toBe(t('onionpress.name.rules'));
    expect(txt('[data-slot="availability"]')).toBe(t('onionpress.name.error.too_short'));
  });

  it('claim → register → deploy → success renders the .onion + copy + View on Tor', async () => {
    const events: FirstPublishCompleteEvent[] = [];
    const unsub = eventBus.on<FirstPublishCompleteEvent>(
      Events.FIRST_PUBLISH_COMPLETE,
      (e) => events.push(e),
    );

    const deps = fakeDeps({
      register: (name) => ({
        ok: true,
        name,
        address: `${name}xyz.onion`,
        url: `http://${name}xyz.onion/`,
      }),
      deploy: { ok: true, url: 'http://freenamexyz.onion/', message: null },
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush(); // availability check

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush(); // register → deploying
    await flush(); // deploy → success

    expect(deps.calls.register).toEqual(['freename']);
    expect(deps.deploy).toHaveBeenCalledOnce();

    // Success screen.
    expect(q('.onionpress-success')).not.toBeNull();
    expect(txt('[data-slot="onion-address"]')).toBe('freenamexyz.onion');
    expect(q('.moss-copy-line .moss-copy-btn')).not.toBeNull();
    expect(q('[data-action="view-on-tor"]')).not.toBeNull();

    // FIRST_PUBLISH_COMPLETE fired with the onion method + url.
    expect(events).toHaveLength(1);
    expect(events[0].method).toBe('onionpress');
    expect(events[0].url).toBe('http://freenamexyz.onion/');
    unsub();
  });

  it('Skip publishes with no name — no register call, success screen has no name block', async () => {
    const events: FirstPublishCompleteEvent[] = [];
    const unsub = eventBus.on<FirstPublishCompleteEvent>(
      Events.FIRST_PUBLISH_COMPLETE,
      (e) => events.push(e),
    );

    const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
    modal = open(deps);
    await flush();

    (q('[data-action="skip-name"]') as HTMLButtonElement).click();
    await flush(); // deploy → success

    expect(deps.calls.register).toEqual([]);
    expect(deps.onionpressNameRegister).not.toHaveBeenCalled();
    expect(deps.deploy).toHaveBeenCalledOnce();

    expect(q('.onionpress-success')).not.toBeNull();
    expect(q('[data-slot="onion-name-claimed"]')).toBeNull(); // gated on nameValue
    expect(txt('[data-slot="onion-address"]')).toBe('anon123.onion');

    // FIRST_PUBLISH_COMPLETE still fires — a skipped name is still a first publish.
    expect(events).toHaveLength(1);
    expect(events[0].method).toBe('onionpress');
    unsub();
  });

  describe('the publish verdict drives the success screen', () => {
    // One binary answer, never a prediction. The title carries the verdict;
    // the subline exists only while there is something left to say. The
    // verdicts come from the supervisor's publish-verdict stream — the modal
    // runs no probe loop of its own, so what it says can never diverge from
    // the advisory behind it.
    const verdict = (
      state: PublishVerdict['state'],
      extra: Partial<PublishVerdict> = {},
    ): PublishVerdict => ({
      target: 'onionpress',
      folder: '/test/folder',
      state,
      origin: 'publish',
      generation: 'moss-123',
      url: 'http://anon123.onion/',
      http_code: null,
      bootstrap_pct: null,
      pages: [],
      ...extra,
    });

    const deployToSuccess = async (deps: ReturnType<typeof fakeDeps>) => {
      modal = open(deps);
      await flush();
      (q('[data-action="skip-name"]') as HTMLButtonElement).click();
      await flush(); // deploy → success
    };

    it('renders checking until a verdict lands — never a liveness claim on no evidence', async () => {
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      expect(txt('.onionpress-success h2')).toBe(t('onionpress.success.title_checking'));
      expect(txt('[data-slot="success-subline"]')).toBe(t('onionpress.success.subline_checking'));
    });

    it('says the site is live when the live verdict lands, and drops the subline', async () => {
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      deps.fireVerdict(verdict('live'));

      expect(txt('.onionpress-success h2')).toBe(t('onionpress.success.title'));
      expect(q('[data-slot="success-subline"]')).toBeNull(); // title said it all
    });

    it('a checking verdict mid-bootstrap names Tor with its progress', async () => {
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      deps.fireVerdict(verdict('checking', { bootstrap_pct: 45 }));

      expect(txt('.onionpress-success h2')).toBe(t('onionpress.success.title_checking'));
      expect(txt('[data-slot="success-subline"]')).toBe(
        t('onionpress.success.subline_tor_connecting', { pct: '45' }),
      );
    });

    it('an unreachable verdict renders the diagnosis plus the keep-watching promise', async () => {
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      deps.fireVerdict(verdict('unreachable', { http_code: 'down' }));

      // Still the success screen — a service diagnosis, not an error state.
      expect(q('.onionpress-success')).not.toBeNull();
      expect(txt('.onionpress-success h2')).toBe(t('onionpress.success.title_not_live'));
      const subline = txt('[data-slot="success-subline"]');
      expect(subline).toContain(t('publish_verify.diag_down'));
      expect(subline).toContain(t('publish_verify.modal_keep_watching'));
    });

    it('a later live verdict recovers a terminal screen in place', async () => {
      // The keep-watching promise made good: the supervisor's watch outlives
      // the terminal verdict, and the screen upgrades without a reopen.
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      deps.fireVerdict(verdict('unreachable', { http_code: 'takeover' }));
      expect(txt('.onionpress-success h2')).toBe(t('onionpress.success.title_not_live'));

      deps.fireVerdict(verdict('live'));
      expect(txt('.onionpress-success h2')).toBe(t('onionpress.success.title'));
      expect(q('[data-slot="success-subline"]')).toBeNull();
    });

    it('runs no probe loop of its own — /status serves only the up-front gate', async () => {
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      const atSuccess = (deps.onionpressStatusProbe as ReturnType<typeof vi.fn>).mock.calls.length;
      await flush();
      await flush();
      expect((deps.onionpressStatusProbe as ReturnType<typeof vi.fn>).mock.calls.length).toBe(
        atSuccess,
      );
    });

    it('close() unsubscribes from the verdict stream — nothing left running', async () => {
      const deps = fakeDeps({ deploy: { ok: true, url: 'http://anon123.onion/', message: null } });
      await deployToSuccess(deps);

      expect(deps.verdictUnsubscribed()).toBe(false);
      modal!.close();
      expect(deps.verdictUnsubscribed()).toBe(true);
    });
  });

  describe('the name field opens prefilled from the folder', () => {
    it('fills the input with the backend-derived name and checks it', async () => {
      const deps = fakeDeps({ defaultName: 'my-blog' });
      modal = open(deps);
      await flush();

      expect((q('.onionpress-name-input') as HTMLInputElement).value).toBe('my-blog');
      // A prefill is a draft, not a claim: it goes through the same
      // availability check a typed name does.
      expect(deps.calls.check).toContain('my-blog');
    });

    it('does not prefill a folder name that is not a legal onion name', async () => {
      // `ab` is a fine site id but is under the 5-char onion minimum; offering
      // it would arm Claim with something the registry must reject.
      const deps = fakeDeps({ defaultName: 'ab' });
      modal = open(deps);
      await flush();

      expect((q('.onionpress-name-input') as HTMLInputElement).value).toBe('');
      expect(deps.calls.check).toHaveLength(0);
    });

    it('leaves the field empty when the folder name cannot be resolved', async () => {
      const deps = fakeDeps();
      (deps.onionpressDefaultName as ReturnType<typeof vi.fn>).mockRejectedValueOnce(
        new Error('no hosting environment'),
      );
      modal = open(deps);
      await flush();

      expect(q('.onionpress-name-input')).not.toBeNull();
      expect((q('.onionpress-name-input') as HTMLInputElement).value).toBe('');
    });

    it('paints the checking state when the step OPENS on a prefilled name', async () => {
      // The ordering the rest of this block accidentally inverts, and the one
      // the app always takes: `onionpressDefaultName` is a local backend call,
      // while the probe is an HTTP /status against OnionPress that may have to
      // install and start the whole stack first. So the prefill lands LONG before the name step paints, and the
      // check that step kicks is the only thing between the user and a Claim
      // button that is simply dead.
      //
      // Kicked from inside renderName() it would run against a subtree still
      // detached from contentEl — every write runCheck() made (the checking
      // caption, the dots, the disabled reason) would be swallowed by setStatus's
      // `if (!row || !el) return`, and the row would sit on its construction-time
      // rules hint for the whole round trip.
      let openProbe!: (v: Result<OnionStatus>) => void;
      let openCheck!: (v: Result<OnionNameCheck>) => void;
      const deps = fakeDeps({ defaultName: 'my-blog' });
      (deps.onionpressStatusProbe as ReturnType<typeof vi.fn>).mockReturnValueOnce(
        new Promise((r) => {
          openProbe = r;
        }),
      );
      // Hold the verdict too, so the in-flight frame can actually be read.
      (deps.onionpressNameCheck as ReturnType<typeof vi.fn>).mockReturnValueOnce(
        new Promise((r) => {
          openCheck = r;
        }),
      );

      modal = open(deps);
      await flush(); // prefill resolves; the name step has NOT painted yet
      openProbe(ok({ running: true, onion_address: null }));
      await flush(); // name step paints, already carrying the prefilled name

      const row = q('[data-slot="availability-row"]') as HTMLElement;
      const caption = q('[data-slot="availability"]') as HTMLElement;
      expect((q('.onionpress-name-input') as HTMLInputElement).value).toBe('my-blog');
      expect(row.dataset.state).toBe('checking');
      expect(caption.textContent).toBe(t('onionpress.name.checking'));
      expect(caption.getAttribute('aria-busy')).toBe('true');
      expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);

      openCheck(ok({ available: true, reason: '', suggestions: [], reachable: true }));
      await flush();
      expect(row.dataset.state).toBe('ok');
      expect(caption.textContent).toBe(t('publish.available'));
      expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
    });

    it('never clobbers a name the user typed while the prefill was in flight', async () => {
      let release!: (v: unknown) => void;
      const deps = fakeDeps();
      (deps.onionpressDefaultName as ReturnType<typeof vi.fn>).mockReturnValueOnce(
        new Promise((r) => {
          release = r;
        }),
      );
      modal = open(deps);
      await flush();

      const input = q('.onionpress-name-input') as HTMLInputElement;
      input.value = 'chosen-by-hand';
      input.dispatchEvent(new Event('input'));
      release(ok({ name: 'from-folder' }));
      await flush();

      expect(input.value).toBe('chosen-by-hand');
    });
  });

  it('groups Claim and Skip into one action cluster', async () => {
    modal = open(fakeDeps());
    await flush();

    const cluster = q('.first-publish-cta-cluster');
    expect(cluster).not.toBeNull();
    expect(cluster!.querySelector('[data-action="claim-publish"]')).not.toBeNull();
    expect(cluster!.querySelector('[data-action="skip-name"]')).not.toBeNull();
  });

  it('offers the onion name as a copyable share link, not bare text', async () => {
    // The name and the address are independent identifiers with different
    // audiences, so the name needs its own copy affordance — it is not a short
    // form of the address that a user can derive from it.
    const deps = fakeDeps({ defaultName: 'freename' });
    modal = open(deps);
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();
    await flush();

    const row = q('[data-slot="onion-name-claimed"]')!.parentElement!;
    expect(row.querySelector('button')).not.toBeNull();
  });

  it('mutes the plugin deploy toast while it owns the outcome, and unmutes on close', async () => {
    // On first publish the modal and the plugin toast collided: the modal
    // carries the address, copy button and "View on Tor", none of which a
    // toast can offer. Steady-state publishes (no modal) must still toast.
    modal = open(fakeDeps());
    await flush();
    expect(suppressFeedbackToast).toHaveBeenCalledWith('onionpress-deploy');

    modal.close();
    expect(releaseFeedbackToast).toHaveBeenCalledWith('onionpress-deploy');
  });

  it('Skip is not offered in claim mode — there is nothing left to skip', async () => {
    const deps = fakeDeps();
    modal = open(deps, { mode: 'claim' });
    await flush();

    expect(q('[data-action="skip-name"]')).toBeNull();
    expect(txt('[data-action="claim-publish"]')).toBe(t('onionpress.name.claim_only'));
  });

  it('claim mode registers a name WITHOUT redeploying and fires onClaimed', async () => {
    const onClaimed = vi.fn();
    const deps = fakeDeps({
      register: (name) => ({
        ok: true,
        name,
        address: `${name}xyz.onion`,
        url: `http://${name}xyz.onion/`,
      }),
    });
    modal = open(deps, { mode: 'claim', onClaimed });
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();

    expect(deps.calls.register).toEqual(['freename']);
    expect(deps.deploy).not.toHaveBeenCalled(); // the site is already live
    expect(onClaimed).toHaveBeenCalledOnce();

    expect(q('.onionpress-success')).not.toBeNull();
    expect(txt('h2')).toBe(t('onionpress.claim.title'));
    expect(txt('[data-slot="onion-name-claimed"]')).toBe('freename');
    expect(txt('[data-slot="onion-address"]')).toBe('freenamexyz.onion');
  });

  it('shows the name bare but copies a URL that actually resolves', async () => {
    // Display ≠ copy, and both halves are load-bearing. Bare on screen: shown
    // host-slash-slug, a pasted copy gets linkified by the recipient's chat
    // app into a live link that dead-ends without Tor. Full URL on the
    // clipboard: a bare word typed into an address bar is a search, not a
    // visit, so the copy is the only mechanically useful form.
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });

    const deps = fakeDeps({
      register: (name) => ({
        ok: true,
        name,
        address: `${name}xyz.onion`,
        url: `http://${name}xyz.onion/`,
      }),
    });
    modal = open(deps, { mode: 'claim', onClaimed: vi.fn() });
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();

    expect(txt('[data-slot="onion-name-claimed"]')).toBe('freename');

    const nameLine = q('[data-slot="onion-name-claimed"]')?.parentElement;
    (nameLine?.querySelector('button') as HTMLButtonElement).click();
    await flush();

    expect(writeText).toHaveBeenCalledWith('https://onionpress.org/freename');
  });

  it('register failure keeps the user on the name step with error + suggestions', async () => {
    const deps = fakeDeps({
      register: () => ({ ok: false, error: 'Name just taken', suggestions: ['other1'] }),
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();

    expect(q('[data-slot="onion-name"]')).not.toBeNull(); // still on name step
    expect(txt('[data-slot="availability"]')).toContain('Name just taken');
    expect(q('[data-slot="suggestions"]')?.textContent).toContain('other1');
    expect(deps.deploy).not.toHaveBeenCalled();
    // The STEP must come back — input and suggestions usable — but Claim
    // itself stays off: this exact name was just proven taken, same contract
    // as a bad availability check. A fresh available check re-arms it.
    expect((q('[data-slot="onion-name"]') as HTMLInputElement).disabled).toBe(false);
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);

    const chip = q('[data-slot="suggestions"] button') as HTMLButtonElement;
    chip.click();
    await flush();
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
  });

  it('an unreachable registry does NOT read as "taken" — claiming stays possible', async () => {
    // With Tor blocked the CLI flattens a curl failure into
    // available:false, which would otherwise make every name look taken.
    const deps = fakeDeps({
      check: () => ({ available: false, reason: 'curl_rc_97', suggestions: [], reachable: false }),
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
    // And it must not accuse the name of being taken, nor leak the raw code.
    expect(txt('[data-slot="availability"]')).not.toContain('curl_rc_97');
  });

  it('a failed check invoke never leaves the step stuck on Checking', async () => {
    const deps = fakeDeps();
    (deps.onionpressNameCheck as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('ipc down'));
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    expect(txt('[data-slot="availability"]')).not.toContain('Checking');
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
  });

  it('an unreachable check while Tor is still bootstrapping keeps Claim off with the real reason', async () => {
    // check/register are the same binary over the same transport — if Tor
    // itself hasn't bootstrapped, "you can still claim it" is false, not
    // just unhelpful. The status probe's bootstrap_pct is what distinguishes
    // this from "registry unreachable but Tor is fine" (the next test).
    const deps = fakeDeps({
      status: { running: true, onion_address: null, bootstrap_pct: 5 },
      check: () => ({ available: false, reason: '', suggestions: [], reachable: false }),
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    await flush(); // the status probe is a second await beyond the name check

    expect(txt('[data-slot="availability"]')).toContain('5%');
    expect(txt('[data-slot="availability"]')).not.toContain(t('onionpress.name.check_unavailable'));
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);
  });

  it('an unreachable check with Tor fully bootstrapped falls back to the advisory, unblocked path', async () => {
    const deps = fakeDeps({
      status: { running: true, onion_address: null, bootstrap_pct: 100 },
      check: () => ({ available: false, reason: '', suggestions: [], reachable: false }),
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    await flush();

    expect(txt('[data-slot="availability"]')).toBe(t('onionpress.name.check_unavailable'));
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
  });

  it('a rejected status probe during resolveUnreachable also falls back to the advisory path', async () => {
    // The probe can fail too (not just the name check) — that must not strand
    // Claim disabled forever.
    const deps = fakeDeps({
      check: () => ({ available: false, reason: '', suggestions: [], reachable: false }),
    });
    modal = open(deps);
    await flush(); // reach the name step on the default (successful) probe

    // Only NOW make the probe fail — resolveUnreachable's probe, not the
    // up-front liveness gate that got the modal into the name step.
    (deps.onionpressStatusProbe as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error('ipc down'),
    );

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    await flush();

    expect(txt('[data-slot="availability"]')).toBe(t('onionpress.name.check_unavailable'));
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
  });

  it('retyping during the status probe supersedes the stale bootstrapping result', async () => {
    // The probe is a second await nested inside runCheck's onOk — a keystroke
    // landing in that window must not let a stale probe re-arm/re-disable
    // Claim out from under the newer check.
    const resolvers: Array<(v: Result<OnionStatus>) => void> = [];
    const deps = fakeDeps({
      check: () => ({ available: false, reason: '', suggestions: [], reachable: false }),
    });
    modal = open(deps);
    await flush(); // reach the name step on the default (successful) probe

    // Only NOW route the probe through controllable promises — resolveUnreachable's
    // probe, not the up-front liveness gate that got the modal into the name step.
    (deps.onionpressStatusProbe as ReturnType<typeof vi.fn>).mockImplementation(
      () => new Promise<Result<OnionStatus>>((r) => resolvers.push(r)),
    );

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush(); // name check resolves, resolveUnreachable's first probe is now in flight

    // Supersede it: a fresh keystroke starts a new check before the probe answers.
    input.value = 'freename2';
    input.dispatchEvent(new Event('input'));
    await flush(); // second check also resolves unreachable and starts its own probe

    expect(resolvers.length).toBe(2);
    // Now let the FIRST (stale) probe resolve as "still bootstrapping".
    resolvers[0](ok({ running: true, onion_address: null, bootstrap_pct: 5 }));
    await flush();

    // The stale probe must not have clobbered the newer check's own outcome.
    expect(txt('[data-slot="availability"]')).not.toContain('5%');
  });

  it('a genuinely taken name still blocks, says WHY, and shows suggestions', async () => {
    const deps = fakeDeps({
      check: () => ({
        available: false,
        reason: 'Not available',
        suggestions: ['alt1'],
        reachable: true,
      }),
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'takenname';
    input.dispatchEvent(new Event('input'));
    await flush();

    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);
    // A disabled button is not a reason. The registry's own words go on the row.
    expect(txt('[data-slot="availability"]')).toContain('Not available');
    expect(q('[data-slot="suggestions"]')?.textContent).toContain('alt1');
  });

  it('a rejected register invoke also leaves the step retryable', async () => {
    const deps = fakeDeps();
    (deps.onionpressNameRegister as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: 'error',
      error: 'receiver unreachable',
    });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();

    expect(txt('[data-slot="availability"]')).toContain('receiver unreachable');
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
    expect(deps.deploy).not.toHaveBeenCalled();
  });

  it('success shows the claimed NAME alongside the full address', async () => {
    // The name is the identity the user chose; the address is the universal
    // fallback. Showing only the address (the old behaviour) hides what they
    // picked and what to share.
    const deps = fakeDeps();
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();
    await flush();

    expect(txt('[data-slot="onion-name-claimed"]')).toBe('freename');
    expect(txt('[data-slot="onion-address"]')).toContain('.onion');
  });

  it('View on Tor routes through the Tor-capable opener, not the default browser', async () => {
    const deps = fakeDeps();
    modal = open(deps);
    await flush();
    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush(); await flush();

    (q('[data-action="view-on-tor"]') as HTMLButtonElement).click();
    await flush();

    expect(deps.onionpressOpenUrl).toHaveBeenCalledOnce();
    expect((deps.onionpressOpenUrl as ReturnType<typeof vi.fn>).mock.calls[0][0]).toContain('.onion');
    expect(q('[data-slot="view-error"]')).toBeNull();
  });

  it('reports WHY the onion could not be opened, without hiding the address', async () => {
    const deps = fakeDeps();
    (deps.onionpressOpenUrl as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: 'error',
      error: 'Tor Browser is not installed',
    });
    modal = open(deps);
    await flush();
    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush(); await flush();

    (q('[data-action="view-on-tor"]') as HTMLButtonElement).click();
    await flush();

    expect(txt('[data-slot="view-error"]')).toContain('Tor Browser is not installed');
    // The publish still succeeded — the address must remain on screen.
    expect(txt('[data-slot="onion-address"]')).toContain('.onion');
  });

  it('deploy failure surfaces an error + retry without emitting completion', async () => {
    const events: FirstPublishCompleteEvent[] = [];
    const unsub = eventBus.on<FirstPublishCompleteEvent>(
      Events.FIRST_PUBLISH_COMPLETE,
      (e) => events.push(e),
    );

    const deps = fakeDeps({ deploy: { ok: false, url: null, message: 'receiver refused' } });
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();
    await flush();

    expect(txt('[data-slot="deploy-error"]')).toContain('receiver refused');
    expect(q('[data-action="retry-deploy"]')).not.toBeNull();
    expect(events).toHaveLength(0);
    unsub();
  });

  // ── Every async path resolves the surface it made busy ───────────────────
  //
  // Each of these mocks a REJECTED invoke. The generated bindings wrapper
  // rethrows when the backend error is an `Error`, so a rejection is an
  // ordinary outcome here — and each one used to strand a spinner or a
  // disabled button with no way forward.

  it('a rejected startup probe still recovers instead of spinning forever', async () => {
    const deps = fakeDeps();
    (deps.onionpressStatusProbe as ReturnType<typeof vi.fn>)
      .mockRejectedValueOnce(new Error('ipc down'))
      .mockResolvedValue(ok({ running: true, onion_address: null }));
    modal = open(deps);
    await flush();
    await flush();

    expect(q('.onionpress-loading')).toBeNull();
    expect(q('[data-slot="onion-name"]')).not.toBeNull();
  });

  it('a rejected ensure-ready reports a start failure instead of a stuck spinner', async () => {
    const deps = fakeDeps({ status: { running: false, onion_address: null } });
    (deps.onionpressEnsureReady as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error('stack start failed'),
    );
    modal = open(deps);
    await flush();
    await flush();

    expect(q('.onionpress-loading')).toBeNull();
    expect(q('.onionpress-empty')).not.toBeNull();
    expect(txt('.onionpress-empty h2')).toBe(t('onionpress.start_failed.title'));
    expect(q('[data-action="retry-probe"]')).not.toBeNull();
  });

  it('a confirming probe that has not caught up reports a START failure, not "install it"', async () => {
    // The plain startup race: ensure_ready reports the stack installed AND
    // running, then the confirming /status probe still says not-running because
    // the receiver has not bound its port yet. Telling the user to install
    // software that is already installed and running is flatly wrong.
    const deps = fakeDeps({
      status: { running: false, onion_address: null },
      ensureReady: { installed: true, running: true },
      statusAfterReady: { running: false, onion_address: null },
    });
    modal = open(deps);
    await flush();
    await flush();

    expect(q('.onionpress-empty')).not.toBeNull();
    expect(txt('.onionpress-empty h2')).toBe(t('onionpress.start_failed.title'));
    expect(txt('.onionpress-empty-body')).toBe(t('onionpress.start_failed.body'));
    // The install prompt must NOT be what a running-but-slow stack shows.
    expect(txt('.onionpress-empty h2')).not.toBe(t('onionpress.empty.title'));
  });

  it('a rejected claim hands the Claim button back (the adapter chains a 2nd invoke)', async () => {
    // handleClaim awaits register, and the adapter awaits setDeploymentSiteUrl
    // inside it — a rejection from either used to leave Claim disabled under a
    // permanent "Checking…".
    const deps = fakeDeps();
    (deps.onionpressNameRegister as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error('could not persist site_url'),
    );
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();

    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
    expect(txt('[data-slot="availability"]')).toContain('could not persist site_url');
    expect(txt('[data-slot="availability"]')).not.toContain(t('onionpress.name.checking'));
    expect(deps.deploy).not.toHaveBeenCalled();
  });

  it('a rejected deploy shows the error + Retry instead of a spinner that never resolves', async () => {
    const deps = fakeDeps();
    (deps.deploy as ReturnType<typeof vi.fn>).mockRejectedValue(new Error('plugin host crashed'));
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();
    await flush();

    expect(txt('[data-slot="deploy-error"]')).toContain('plugin host crashed');
    expect(q('[data-action="retry-deploy"]')).not.toBeNull();
    expect(q('.first-publish-spinner')).toBeNull();
  });

  it('a rejected open reports it in place and re-arms View on Tor', async () => {
    const deps = fakeDeps();
    (deps.onionpressOpenUrl as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error('no Tor-capable browser'),
    );
    modal = open(deps);
    await flush();
    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush(); await flush();

    (q('[data-action="view-on-tor"]') as HTMLButtonElement).click();
    await flush();

    expect(txt('[data-slot="view-error"]')).toContain('no Tor-capable browser');
    expect((q('[data-action="view-on-tor"]') as HTMLButtonElement).disabled).toBe(false);
    expect(txt('[data-slot="onion-address"]')).toContain('.onion');
  });

  // ── The claiming latch (double-claim guard) ───────────────────────────────

  // If the input/Suggest/chips stay live during a slow register, runCheck's
  // success path re-enables Claim, and a second click claims a SECOND name in
  // the global OnionHeaven registry and fires a second deploy.
  it('the name step is inert mid-register — a completed check cannot re-arm Claim', async () => {
    const registered: string[] = [];
    const settle: Array<(v: Result<OnionNameRegister>) => void> = [];
    const deps = fakeDeps();
    (deps.onionpressNameRegister as ReturnType<typeof vi.fn>).mockImplementation(
      (name: string) => {
        registered.push(name);
        return new Promise((r) => settle.push(r));
      },
    );
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    const claim = () => q('[data-action="claim-publish"]') as HTMLButtonElement;
    claim().click(); // register now in flight
    expect(claim().disabled).toBe(true);
    expect((q('[data-slot="onion-name"]') as HTMLInputElement).disabled).toBe(true);

    // Drive an availability check to completion
    // mid-register (a success path calling setClaimEnabled(true) would re-enable it).
    input.dispatchEvent(new Event('input'));
    await flush();
    expect(claim().disabled).toBe(true); // still latched

    claim().click(); // disabled → must not start a second register
    await flush();

    for (const r of settle) {
      r(ok({ ok: true, name: 'freename', address: 'freenameabc.onion', url: 'http://freenameabc.onion/' }));
    }
    await flush();
    await flush();

    expect(registered).toEqual(['freename']); // register called exactly once
    expect(deps.deploy).toHaveBeenCalledTimes(1); // deploy fired exactly once
    expect(q('.onionpress-success')).not.toBeNull();
  });

  it('a suggestion resolving mid-register does not touch the input or re-check', async () => {
    let settleSuggest: (v: Result<OnionNameSuggest>) => void = () => {};
    let settleRegister: (v: Result<OnionNameRegister>) => void = () => {};
    const deps = fakeDeps();
    (deps.onionpressNameSuggest as ReturnType<typeof vi.fn>).mockImplementation(
      () => new Promise((r) => { settleSuggest = r; }),
    );
    (deps.onionpressNameRegister as ReturnType<typeof vi.fn>).mockImplementation(
      () => new Promise((r) => { settleRegister = r; }),
    );
    modal = open(deps);
    await flush();
    await flush(); // the open-time prefill's suggest is STILL in flight (deferred)

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();

    (q('[data-action="claim-publish"]') as HTMLButtonElement).click(); // register in flight
    settleSuggest(ok({ name: 'othername' })); // the prefill lands mid-register
    await flush();

    expect(input.value).toBe('freename'); // the claimed name is untouched
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);

    settleRegister(ok({ ok: true, name: 'freename', address: 'f.onion', url: 'http://f.onion/' }));
    await flush();
    await flush();
    expect(deps.calls.check).not.toContain('othername');
  });

  // ── Light-dismiss suppression while a claim/deploy is in flight ───────────

  it('backdrop/Escape cannot dismiss the wizard mid-deploy; success screen can', async () => {
    let settleDeploy!: (v: OnionDeployOutcome) => void;
    const deps = fakeDeps();
    (deps.deploy as ReturnType<typeof vi.fn>).mockReturnValue(
      new Promise((r) => { settleDeploy = r; }),
    );
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush(); // register done → deploying (deploy still pending)

    // A dismiss here would drop FIRST_PUBLISH_COMPLETE and lose the claimed
    // name forever (the success screen is the only place it is ever shown).
    (document.querySelector('.moss-modal-backdrop') as HTMLElement).click();
    expect(modal!.isOpen()).toBe(true);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(modal!.isOpen()).toBe(true);

    settleDeploy({ ok: true, url: 'http://freenameabc.onion/', message: null });
    await flush();
    expect(q('.onionpress-success')).not.toBeNull();

    // The publish is complete — light dismiss works again.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(modal!.isOpen()).toBe(false);
  });

  it('backdrop/Escape cannot dismiss mid-register either', async () => {
    let settleRegister: (v: Result<OnionNameRegister>) => void = () => {};
    const deps = fakeDeps();
    (deps.onionpressNameRegister as ReturnType<typeof vi.fn>).mockImplementation(
      () => new Promise((r) => { settleRegister = r; }),
    );
    modal = open(deps);
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    (document.querySelector('.moss-modal-backdrop') as HTMLElement).click();
    expect(modal!.isOpen()).toBe(true);

    // A FAILED register releases the latch — dismiss works again.
    settleRegister({ status: 'error', error: 'receiver unreachable' });
    await flush();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(modal!.isOpen()).toBe(false);
  });

  it('a FAILED deploy (error + Retry on screen) stays dismissible', async () => {
    const deps = fakeDeps({ deploy: { ok: false, url: null, message: 'receiver refused' } });
    modal = open(deps);
    await flush();
    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
    await flush();
    await flush();
    expect(q('[data-action="retry-deploy"]')).not.toBeNull();

    // Nothing is in flight; Escape must not trap the user on the error screen.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(modal!.isOpen()).toBe(false);
  });

  it('a rejected name suggestion leaves the name step usable', async () => {
    const deps = fakeDeps();
    (deps.onionpressNameSuggest as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error('suggest unavailable'),
    );
    modal = open(deps);
    await flush();
    await flush();

    const input = q('[data-slot="onion-name"]') as HTMLInputElement;
    expect(input).not.toBeNull();
    input.value = 'freename';
    input.dispatchEvent(new Event('input'));
    await flush();
    expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);
  });

  describe('the visible checking state on the name step', () => {
    const row = () => q('[data-slot="availability-row"]') as HTMLElement;
    const caption = () => q('[data-slot="availability"]') as HTMLElement;

    it('a keystroke demotes a stale verdict SYNCHRONOUSLY — before the debounce', async () => {
      // The bug this kills: for the 250ms debounce window the row kept saying
      // "Available" (with Claim enabled) about a name no longer in the box.
      const deps = fakeDeps();
      modal = open(deps);
      await flush();

      const input = q('[data-slot="onion-name"]') as HTMLInputElement;
      input.value = 'freename';
      input.dispatchEvent(new Event('input'));

      // Synchronously, no flush: checking is already showing, Claim already off.
      expect(row().dataset.state).toBe('checking');
      expect(caption().textContent).toBe(t('onionpress.name.checking'));
      expect(caption().getAttribute('aria-busy')).toBe('true');
      expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);

      await flush(); // debounce + check resolve
      expect(row().dataset.state).toBe('ok');
      expect(caption().textContent).toBe(t('publish.available'));
      expect(caption().getAttribute('aria-busy')).toBeNull();
      expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(false);

      // Retype over the verdict: the demotion runs again, synchronously.
      input.value = 'freename2';
      input.dispatchEvent(new Event('input'));
      expect(row().dataset.state).toBe('checking');
      expect((q('[data-action="claim-publish"]') as HTMLButtonElement).disabled).toBe(true);

      // Emptying the field falls back to the rules hint, not a phantom check.
      input.value = '';
      input.dispatchEvent(new Event('input'));
      expect(row().dataset.state).toBe('hint');
      expect(caption().textContent).toBe(t('onionpress.name.rules'));
    });

    it('rapid retyping collapses into ONE steady checking write — no flicker, no spam', async () => {
      const deps = fakeDeps();
      modal = open(deps);
      await flush();

      const input = q('[data-slot="onion-name"]') as HTMLInputElement;
      input.value = 'freename';
      input.dispatchEvent(new Event('input'));
      await flush(); // → Available

      const mo = new MutationObserver(() => {});
      mo.observe(caption(), { childList: true, characterData: true, subtree: true });
      for (const v of ['freenamex', 'freenamexy', 'freenamexyz']) {
        input.value = v;
        input.dispatchEvent(new Event('input'));
      }
      // One mutation: Available → Checking availability. The second and third
      // keystrokes found identical text and the guarded write skipped them.
      expect(mo.takeRecords().length).toBe(1);
      mo.disconnect();
    });

    it('the dots are an aria-hidden sibling outside the live region', async () => {
      const deps = fakeDeps();
      modal = open(deps);
      await flush();

      const dots = row().querySelector('.moss-checking-dots')!;
      expect(dots).not.toBeNull();
      expect(dots.getAttribute('aria-hidden')).toBe('true');
      expect(caption().contains(dots)).toBe(false);
      expect(dots.parentElement).toBe(row());
      // And the disabled Claim button carries the narration for AT.
      expect(
        (q('[data-action="claim-publish"]') as HTMLButtonElement).getAttribute('aria-describedby'),
      ).toBe(caption().id);
    });

    it('a claim narrates as claiming, then hands the row to the verdict', async () => {
      let settleRegister!: (v: Result<OnionNameRegister>) => void;
      const deps = fakeDeps();
      (deps.onionpressNameRegister as ReturnType<typeof vi.fn>).mockImplementation(
        () => new Promise((r) => { settleRegister = r; }),
      );
      modal = open(deps);
      await flush();

      const input = q('[data-slot="onion-name"]') as HTMLInputElement;
      input.value = 'freename';
      input.dispatchEvent(new Event('input'));
      await flush();

      (q('[data-action="claim-publish"]') as HTMLButtonElement).click();
      expect(row().dataset.state).toBe('checking');
      expect(caption().textContent).toBe(t('onionpress.name.claiming'));

      settleRegister(ok({ ok: false, error: 'Name just taken', suggestions: [] }));
      await flush();
      expect(row().dataset.state).toBe('bad');
      expect(caption().textContent).toContain('Name just taken');
      expect(caption().getAttribute('aria-busy')).toBeNull();
    });
  });

  describe("the 'starting' step narrates the stack task's live progress", () => {
    it('mirrors the feed under the spinner and unsubscribes once ensure-ready settles', async () => {
      let resolveReady!: (v: Result<{ installed: boolean; running: boolean }>) => void;
      const deps = fakeDeps({
        status: { running: false, onion_address: null },
        statusAfterReady: { running: true, onion_address: null },
      });
      (deps.onionpressEnsureReady as ReturnType<typeof vi.fn>).mockImplementation(
        () => new Promise((r) => (resolveReady = r)),
      );
      let push: ((p: StackStartProgress | null) => void) | null = null;
      const unsubscribe = vi.fn();
      deps.subscribeStackProgress = vi.fn((cb) => {
        push = cb;
        cb(null); // the store's current reading: nothing reporting yet
        return unsubscribe;
      });
      modal = open(deps);
      await flush(); // probe (down) → 'starting', ensure-ready pending

      // No task reporting yet: static label, empty hidden step line.
      const step = () => q('[data-slot="starting-step"]') as HTMLElement;
      expect(step()).not.toBeNull();
      expect(step().hidden).toBe(true);

      push!({ pct: 34, detail: { step: 'pulling', bytesDone: 43e6, bytesTotal: 210e6, pct: null } });
      expect(step().hidden).toBe(false);
      expect(step().textContent).toBe('Pulling images (43 MB / 210 MB)…');

      push!({ pct: 72, detail: { step: 'waiting', bytesDone: null, bytesTotal: null, pct: 45 } });
      expect(step().textContent).toBe('Waiting for Tor to bootstrap — 45%');

      // The task leaving the feed empties the line rather than freezing stale text.
      push!(null);
      expect(step().hidden).toBe(true);

      resolveReady({ status: 'ok', data: { installed: true, running: true } });
      await flush();
      expect(unsubscribe).toHaveBeenCalledOnce();
    });

    it('deps without the optional feed keep the static starting label', async () => {
      let resolveReady!: (v: Result<{ installed: boolean; running: boolean }>) => void;
      const deps = fakeDeps({ status: { running: false, onion_address: null } });
      (deps.onionpressEnsureReady as ReturnType<typeof vi.fn>).mockImplementation(
        () => new Promise((r) => (resolveReady = r)),
      );
      modal = open(deps);
      await flush();

      expect(txt('.onionpress-loading p')).toContain(t('onionpress.starting'));
      expect((q('[data-slot="starting-step"]') as HTMLElement).hidden).toBe(true);

      resolveReady({ status: 'ok', data: { installed: true, running: true } });
      await flush();
    });
  });
});
