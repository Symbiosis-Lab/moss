/**
 * Harness for the email-arming gate: the shipped `DeployHandler`, the shipped
 * composer panel view and the shipped panel manager, over a bridge that
 * answers from a table and keeps every call on `__mossCalls` and every notice's text on `__mossNotices`. The composer is its own webview in the app, so "the
 * composer opened" is the `open_email_composer` command reaching the bridge.
 *
 * `window.emailArming.publish(draft)` presses Publish on a post with only the
 * newsletter on, in a folder that is already published; `draft` is what
 * `get_article_email_defaults` says of the page.
 */
import '../../../../app/platform/desktop-host';
import { ActionPanelManager } from '@symbiosis-lab/moss-ui/ui/editor/action-panel-manager';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { EmailComposerPanelView, registerEmailComposerPanel } from '../../../../app/editor/email-composer-panel-view';
import { DeployHandler } from '../../../../app/workflows/deploy/deploy-handler';

type Call = { cmd: string; args?: unknown };
const calls: Call[] = [];
const notices: string[] = [];
eventBus.on(Events.PUSH_NOTICE, (notice: { reason: string }) => notices.push(notice.reason));
let answers: Record<string, unknown> = {};

// Claim the desktop shell, so the platform seam calls this bridge and not the HTTP carrier.
Object.assign(globalThis, {
  __mossCalls: calls,
  __mossNotices: notices,
  __TAURI__: { core: {} },
  __TAURI_INTERNALS__: {
    invoke: async (cmd: string, args?: unknown): Promise<unknown> => {
      calls.push({ cmd, args });
      return answers[cmd] ?? null;
    },
    transformCallback: () => 0,
  },
});

const FOLDER = '/gate/folder';
const POST = 'posts/hello.md';
const SITE = 'https://gate.mosspub.com';

function publish(draft: boolean): void {
  answers = {
    get_deploy_config: { site_id: 'gate', deploy_method: 'moss' },
    get_deploy_targets: { current: 'moss', targets: [{ id: 'moss', name: 'moss', published: true }] },
    get_deployment_status: { has_deployment: true, url: SITE, deployed_at: '2026-01-01T00:00:00Z', dns_target: null, metadata: null },
    get_pending_removals: [],
    list_stale_sources: [],
    ready_to_publish_folder: null,
    get_article_email_defaults: { title: 'Hello', preview: 'A post.', article_path: POST, site_email_local_part: 'gate', draft },
    email_get_send_record: null,
    is_builtin_channel_installed: true,
    email_list_subscribers: [{ email: 'reader@example.com', status: 'confirmed', scope: '' }],
    email_site_langs: [],
  };
  const button = document.createElement('button');
  button.className = 'moss-deploy-button';
  document.body.append(button);
  registerEmailComposerPanel(new EmailComposerPanelView(), new ActionPanelManager());
  new DeployHandler('.moss-deploy-button', FOLDER);
  eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ['email'], isOnArticle: true, articleSourcePath: POST });
  // The handler enables the button once it has read the folder's publish state.
  const press = (): void => (button.disabled ? void setTimeout(press, 20) : button.click());
  press();
}

(window as unknown as { emailArming: { publish: typeof publish } }).emailArming = { publish };
