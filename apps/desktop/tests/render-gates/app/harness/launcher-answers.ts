/**
 * What the launcher's gates are answered over the stubbed IPC. `get_app_config`
 * answers with the defaults the real backend ships, and `get_terminal_path` as an
 * installed Windows build does, so the settings form is measured with its fifth
 * row, its tallest form. `update_line` and `about_section` answer with what the
 * harness put in `__mossUpdateLine` and `__mossAboutSection`. The answer about
 * crash reports is yes unless the harness set `__mossReports`, which also saves.
 */
import { answer } from './tauri-stub/core';

type Reports = { answer: boolean | null; save(answer: boolean): Promise<void> };
const store = globalThis as { __mossReports?: Reports; __mossUpdateLine?: unknown; __mossAboutSection?: unknown };

answer('get_app_config', () => ({
  auto_update: 'notify', language: 'en', language_source: 'auto',
  experimental: {}, send_reports: store.__mossReports ? store.__mossReports.answer : true,
}));
answer('set_send_reports', (args) => store.__mossReports?.save(args.answer as boolean));
answer('get_terminal_path', () => true);
answer('update_line', () => store.__mossUpdateLine ?? null);
answer('about_section', () => store.__mossAboutSection ?? null);
