/**
 * Opens a plugin's login when a build reports it needs one
 * (`PluginNeedsConnection`), at most once per folder and plugin in a session,
 * so a rebuild never re-opens a login the person closed. When a panel is
 * already open (the editor), the open is skipped and still counted: login
 * always opens the browser panel on top. The plugin's Settings row stays the
 * way in either way.
 */
export class LoginAutoOpen {
  private readonly opened = new Set<string>();

  constructor(
    private readonly panelOpen: () => boolean,
    private readonly connect: (plugin: string) => Promise<unknown>,
    private readonly onError: (e: unknown) => void,
  ) {}

  /** A different folder gets its own auto-open. */
  reset(): void {
    this.opened.clear();
  }

  needsConnection(projectPath: string, plugin: string): void {
    const key = `${projectPath}\n${plugin}`;
    if (this.opened.has(key)) return;
    this.opened.add(key);
    if (this.panelOpen()) return;
    this.connect(plugin).catch(this.onError);
  }
}
