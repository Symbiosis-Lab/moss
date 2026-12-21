/**
 * EmailComposerPanelView — PanelView implementation for the email composer.
 * Opens the composer surface in the action-panel slot via
 * `commands.openEmailComposer(articleId, deployedUrl)`, which navigates the
 * editor webview to `editor.html?compose=...` (a fresh document load that
 * re-runs editor-main.ts init() → mounts the composer surface).
 *
 * The composer auto-saves the draft, so `hasUnsavedChanges()` returns
 * false — switching away never blocks. `flush()` runs the editor's flush-save
 * handshake first, because `unmount()` destroys the webview.
 */

import { emit } from '../platform/listen';
import { commands } from '../bindings';
import { error, debug } from '@symbiosis-lab/moss-ui/ui/log';
import type { ActionPanelManager } from "@symbiosis-lab/moss-ui/ui/editor/action-panel-manager";
import { flushEditor } from '../platform/editor-flush';
import type { PanelView } from "@symbiosis-lab/moss-ui/ui/editor/panel-view";

export class EmailComposerPanelView implements PanelView {
  private articleId: string | null = null;
  private deployedUrl = '';

  /** Set the target article + deployed URL before calling mount(). */
  setArticle(articleId: string, deployedUrl: string): void {
    this.articleId = articleId;
    this.deployedUrl = deployedUrl;
  }

  mount(): void {
    if (!this.articleId) return;
    debug('[EmailComposerPanelView] Mounting composer');
    commands.openEmailComposer(this.articleId, this.deployedUrl).catch((err) => {
      error(
        `[EmailComposerPanelView] Failed to open composer: ${err instanceof Error ? err.message : String(err)}`,
      );
      // The composer surface never rendered (the navigate command rejected), so
      // its teardown skip-emit can't fire. Signal the Ship conductor that this
      // room produced no send, so the ring advances instead of hanging to the
      // 90s safety timer. No-op when not shipping (the listener is gated).
      void emit('email-room-skipped', {});
    });
  }

  unmount(): void {
    debug('[EmailComposerPanelView] Unmounting composer');
    // The webview dies with no time to say it was shut.
    void emit('email-room-closed', {});
    commands.closeActionPanel().catch(() => {
      // Ignore — panel may already be closed.
    });
  }

  async flush(): Promise<void> {
    await flushEditor();
  }

  hasUnsavedChanges(): boolean {
    return false; // draft auto-saves
  }
}

let registered: { view: EmailComposerPanelView; manager: ActionPanelManager } | null = null;

/** Called once from app.ts after the view and the ActionPanelManager exist. */
export function registerEmailComposerPanel(view: EmailComposerPanelView, manager: ActionPanelManager): void {
  registered = { view, manager };
}

/** Shut the composer as Esc in it does: it saves the draft, stops the publish and closes, or stays for a send in flight. */
export function shutEmailComposer(): void {
  void emit('email-room-shut', {});
}

/**
 * Open the email composer in the action panel. Routes through the
 * ActionPanelManager so it unmounts the editor (if open) + prompts on unsaved
 * before mounting the composer. No-op if not registered.
 */
export async function openEmailComposerPanel(articleId: string, deployedUrl: string): Promise<boolean> {
  if (!registered) return false;
  registered.view.setArticle(articleId, deployedUrl);
  // switchTo resolves false when the user declines the current view's
  // "discard unsaved changes?" prompt — the composer then never mounts. The
  // caller (Ship conductor) relies on this to settle the email ring segment
  // instead of hanging on a compose room that never opened, so it MUST await:
  // an unawaited Promise is always truthy and reports a room that never was.
  return registered.manager.switchTo(registered.view);
}
