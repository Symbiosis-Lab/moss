/**
 * Base interface for settings sections.
 *
 * Each section (Overview, Deploy, Theme, plugin sections) implements this
 * interface. The SettingsModal mounts one section at a time into its content
 * area.
 */
export interface SettingsSection {
  /** Unique identifier for this section (e.g., "overview", "deploy", "theme") */
  id: string;

  /**
   * Row text for a section the rail does not know about ahead of time — a
   * plugin's page. Built-in sections leave this unset: their rows are declared
   * in SETTINGS_TABS with a translated label.
   */
  tabLabel?: string;

  /** Mount the section's DOM into the provided container element */
  mount(container: HTMLElement): Promise<void>;

  /** Unmount the section: remove DOM, event listeners, etc. */
  unmount(): void;

  /** Optional: bring one plugin's settings into view, when a link named the plugin and this page draws it. */
  reveal?(pluginId: string): void;

  /** Optional: refresh the section's data (e.g., after folder switch) */
  refresh?(): Promise<void>;
}
