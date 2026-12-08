/**
 * Mounts the shipped PublicationManager over the rail's markup and opens a post
 * whose channels the stubbed engine answers (`tauri-stub/channel-chips-core.ts`).
 */
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { PublicationManager } from '../../../../app/workflows/publication/publication-manager';

// The app's invoke routes to the Tauri core (the stub) only inside Tauri.
(globalThis as { __TAURI__?: { core: object } }).__TAURI__ = { core: {} };

document.body.innerHTML = `
  <div class="moss-control-panel" style="position: absolute; top: 120px; right: 24px">
    <div class="moss-syndication-buttons" id="moss-syndication-buttons"></div>
  </div>`;
initTooltips();

const manager = new PublicationManager('moss-syndication-buttons');
void manager.initialize().then(() => {
  (manager as unknown as { folderPath: string }).folderPath = '/site';
  eventBus.emit(Events.PREVIEW_URL_CHANGED, {
    pending: null, urlPath: 'posts/hello', sourcePath: '/site/posts/hello.md',
    isArticle: true, syndicated: [], takeover: null,
  });
});
