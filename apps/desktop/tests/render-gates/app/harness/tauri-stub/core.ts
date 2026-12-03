/**
 * Stub for `@tauri-apps/api/core` — the IPC boundary, and the only thing the
 * launcher-settings gate replaces. `get_app_config` answers with the defaults
 * the real backend ships, and `get_terminal_path` as an installed Windows build
 * does, so the settings form is measured with its fifth row, its tallest form;
 * every other command is a no-op, because the gate measures layout, not
 * persistence. `update_line` and `about_section` answer with what the harness
 * put in `__mossUpdateLine` and `__mossAboutSection`. The answer about crash
 * reports is yes unless the harness set `__mossReports`, which also saves.
 */
type Reports = { answer: boolean | null; save(answer: boolean): Promise<void> };
const reports = (): Reports | undefined => (globalThis as { __mossReports?: Reports }).__mossReports;

export async function invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  if (cmd === 'get_app_config') {
    return {
      auto_update: 'notify', language: 'en', language_source: 'auto',
      experimental: {}, send_reports: reports() ? reports()!.answer : true,
    };
  }
  if (cmd === 'set_send_reports') return reports()?.save(args!.answer as boolean);
  if (cmd === 'get_terminal_path') return true;
  // Whatever line the harness set (`__mossUpdateLine`), or none.
  if (cmd === 'update_line') return (globalThis as { __mossUpdateLine?: unknown }).__mossUpdateLine ?? null;
  if (cmd === 'about_section') return (globalThis as { __mossAboutSection?: unknown }).__mossAboutSection ?? null;
  return undefined;
}
