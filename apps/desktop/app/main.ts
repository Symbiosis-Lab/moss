// moss Tauri App - Main Frontend Entry Point
// Lean entry point that coordinates all subsystems

// Install the console + uncaught-error bridge FIRST, before any other module
// has a chance to fire console.error or throw an unhandled rejection.
import { installLogBridge } from '@symbiosis-lab/moss-ui/ui/lib/install-log-bridge';
installLogBridge('app-shell');

// The host record is filled before any UI module reads it.
import './platform/desktop-host';

import { error as logError } from '@symbiosis-lab/moss-ui/ui/log';
import { mossApp } from "./app";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

document.addEventListener("DOMContentLoaded", async () => {
  try {
    // Initialize the complete moss application
    await mossApp.initialize();
  } catch (err) {
    logError(`❌ [Main] Failed to initialize moss app: ${err instanceof Error ? err.message : String(err)}`);

    // Show error message to user
    const body = document.body;
    if (body) {
      body.innerHTML = `
        <div style="
          display: flex;
          align-items: center;
          justify-content: center;
          height: 100vh;
          font-family: -apple-system, BlinkMacSystemFont, sans-serif;
          background: var(--moss-color-bg);
          color: var(--moss-color-danger);
          text-align: center;
          padding: 2rem;
        ">
          <div>
            <div style="font-size: 48px; margin-bottom: 1rem;">⚠️</div>
            <h2>${t('app.init_failed_title')}</h2>
            <p>${t('app.init_failed_body')}</p>
            <button onclick="window.location.reload()" style="
              padding: 8px 16px;
              background: var(--moss-color-accent);
              color: var(--moss-pill-filled-text);
              border: none;
              border-radius: 6px;
              cursor: pointer;
              margin-top: 1rem;
            ">
              ${t('app.reload')}
            </button>
          </div>
        </div>
      `;
    }
  }
});
