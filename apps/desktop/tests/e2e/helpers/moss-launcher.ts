/**
 * Moss process launcher fixture for Playwright e2e.
 *
 * # What this provides
 *
 * A `MossLauncher` class that spawns a real moss binary in MCP-enabled dev
 * mode against a repo-local empty folder, returning the allocated ports
 * (Vite + MCP + preview) so downstream specs can connect to the running
 * instance. Tear-down kills the moss + Vite process tree by PID — never
 * `pkill -f`.
 *
 * # Why this isn't a fully integrated Playwright fixture
 *
 * **Playwright cannot drive Tauri webviews directly.** Playwright's `page`
 * fixture only attaches to Chromium / Firefox / WebKit instances it
 * launches itself — it cannot attach to a webview hosted by a native
 * Tauri window. The proper test runner for that is
 * `tauri-driver` + WebdriverIO, which is what `tests/e2e/wdio.conf.ts`
 * is already configured for (Linux-only per package.json:
 * `"test:e2e": "echo 'E2E tests only run on GitHub CI (Linux)…'"`).
 *
 * So this launcher is the **dev/CI prerequisite half** of an e2e setup:
 * boot moss with the right env vars + temp folder so a *future* tauri-driver
 * session (or a manual run + `mcp-server-tauri` interaction) can attach.
 * The matters spec body and the three new onboarding specs run against
 * a Vite-served TS harness (see `tests/e2e/helpers/onboarding-harness.ts`)
 * that exercises the same card-handler entry points the real Tauri app
 * uses — verifying behavior at the contract layer that Playwright can
 * actually reach.
 *
 * Set `MOSS_E2E_LAUNCHER=1` to opt the matters spec into the launcher; otherwise it
 * verifies the harness env wiring + records timing samples from a synthetic event stream.
 *
 * # Usage
 *
 *   const launcher = await MossLauncher.start({
 *     folder: makeEmptyFolder("smoke"),
 *     env: { MOSS_MATTERS_TEST_PROFILE: "@sample" },
 *   });
 *   try {
 *     // …drive moss via mcp-server-tauri / tauri-driver / WDIO…
 *     console.log("Vite:", launcher.vitePort, "MCP:", launcher.mcpPort);
 *   } finally {
 *     await launcher.stop();
 *   }
 *
 * # Test-artifact policy
 *
 * Empty folders live under `target/test-tmp/onboarding-launcher/<slug>/`;
 * launcher logs go to `target/test-tmp/onboarding-launcher/logs/`. No
 * `/tmp` writes (the moss-claude.sh state file lives in `/tmp` by its own
 * convention but the launcher itself doesn't add to that surface).
 */

import { spawn, type ChildProcess } from "node:child_process";
import { execSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

// ──────────────────────────────────────────────────────────────────────
// Paths
// ──────────────────────────────────────────────────────────────────────

// ESM/CJS-compatible `__dirname` — see comment in matters-harness.ts.
function getModuleDir(): string {
  const meta = (typeof import.meta !== "undefined" ? import.meta : undefined) as
    | { url?: string }
    | undefined;
  if (meta?.url) return path.dirname(fileURLToPath(meta.url));
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return (globalThis as any).__dirname ?? process.cwd();
}

const REPO_ROOT = path.resolve(getModuleDir(), "..", "..", "..");
const MOSS_CLAUDE_SH = path.join(REPO_ROOT, "scripts", "moss-claude.sh");
const LAUNCHER_ARTIFACT_ROOT = path.join(
  REPO_ROOT,
  "target",
  "test-tmp",
  "onboarding-launcher",
);

/**
 * Returns true if the moss binary has been built. Used to gate launcher
 * use — the first spawn from a clean checkout will trigger a `cargo build`
 * which can take 5+ minutes; specs should opt in explicitly rather than
 * surprise the CI runner.
 */
export function mossBinaryExists(): boolean {
  const binary = path.join(REPO_ROOT, "..", "..", "target", "debug", "moss");
  return fs.existsSync(binary);
}

// ──────────────────────────────────────────────────────────────────────
// State file shape (matches scripts/moss-claude.sh output)
// ──────────────────────────────────────────────────────────────────────

interface MossClaudeState {
  cwd: string;
  pid: number;
  vite_pid: number;
  vite_port: number;
  mcp_port: number;
  preview_port: number;
  folder: string;
  log_file: string;
  vite_log: string;
}

// ──────────────────────────────────────────────────────────────────────
// Launcher options
// ──────────────────────────────────────────────────────────────────────

export interface MossLauncherOptions {
  /**
   * Absolute path to the folder moss should `preview`. Must exist and live
   * under the repo (e.g., `target/test-tmp/...`). The launcher does NOT
   * validate this beyond "exists" — caller owns folder lifecycle.
   */
  folder: string;
  /**
   * Extra env vars to inject into the moss process. Layered on top of
   * `process.env` so PATH + dev creds carry through. Common entries:
   *   - `MOSS_MATTERS_TEST_PROFILE=@sample` (escape hatch)
   *   - `MOSS_NO_FOCUS=1` (already set by moss-claude.sh, harmless to re-set)
   */
  env?: Record<string, string>;
  /**
   * How long to wait for the moss-claude.sh wrapper to report ready
   * (state file written). Defaults to 180s — first-time builds need
   * the cargo step + Vite + binary launch + MCP bridge listen.
   */
  readyTimeoutMs?: number;
}

// ──────────────────────────────────────────────────────────────────────
// MossLauncher
// ──────────────────────────────────────────────────────────────────────

/**
 * Starts a moss process via `scripts/moss-claude.sh` and exposes the
 * resulting state (PIDs + ports). Caller owns lifecycle via `.stop()`.
 *
 * **Why moss-claude.sh and not moss-test.sh?**
 *
 * `moss-test.sh` insists on the canonical Vite port 1420 (because devUrl
 * is baked into the binary at compile time). That means only one moss
 * dev session can run at a time — fine for an interactive human, fatal
 * for parallel Playwright workers and a problem when a human is already
 * `pnpm run dev`-ing in port 1420. `moss-claude.sh` allocates non-canonical
 * ports (Vite 1430+, MCP 9230+, preview 8090+) and recompiles with
 * `TAURI_CONFIG` to re-bake devUrl. That gives us proper isolation per
 * worktree per spec run.
 */
export class MossLauncher {
  readonly vitePort: number;
  readonly mcpPort: number;
  readonly previewPort: number;
  readonly mossPid: number;
  readonly vitePid: number;
  readonly folder: string;
  readonly logFile: string;
  readonly viteLogFile: string;
  private stopped = false;

  private constructor(state: MossClaudeState) {
    this.vitePort = state.vite_port;
    this.mcpPort = state.mcp_port;
    this.previewPort = state.preview_port;
    this.mossPid = state.pid;
    this.vitePid = state.vite_pid;
    this.folder = state.folder;
    this.logFile = state.log_file;
    this.viteLogFile = state.vite_log;
  }

  /**
   * Spawn moss. Blocks until moss-claude.sh prints the state file path
   * on stdout (its "ready" signal), then parses + returns the launcher.
   *
   * Throws if moss-claude.sh exits non-zero or doesn't report ready
   * within `readyTimeoutMs`.
   */
  static async start(options: MossLauncherOptions): Promise<MossLauncher> {
    if (!fs.existsSync(options.folder)) {
      throw new Error(`[MossLauncher] folder does not exist: ${options.folder}`);
    }
    if (!fs.existsSync(MOSS_CLAUDE_SH)) {
      throw new Error(
        `[MossLauncher] moss-claude.sh not found at ${MOSS_CLAUDE_SH}`,
      );
    }
    fs.mkdirSync(path.join(LAUNCHER_ARTIFACT_ROOT, "logs"), { recursive: true });

    const env: NodeJS.ProcessEnv = {
      ...process.env,
      ...(options.env ?? {}),
    };
    const readyTimeoutMs = options.readyTimeoutMs ?? 180_000;

    // moss-claude.sh writes "[moss-claude] ..." logs to stderr and the
    // state file path to stdout once it's healthy. We rely on stdout being
    // empty until ready as the readiness signal — cheap and exact.
    const child = spawn("bash", [MOSS_CLAUDE_SH, options.folder], {
      env,
      stdio: ["ignore", "pipe", "pipe"],
      detached: false,
    });

    const statePath = await new Promise<string>((resolve, reject) => {
      let stdoutBuf = "";
      let stderrBuf = "";
      const timer = setTimeout(() => {
        cleanup();
        reject(
          new Error(
            `[MossLauncher] timed out after ${readyTimeoutMs}ms. ` +
              `Last stderr:\n${stderrBuf.slice(-2000)}`,
          ),
        );
      }, readyTimeoutMs);

      const cleanup = (): void => {
        clearTimeout(timer);
        child.stdout?.off("data", onStdout);
        child.stderr?.off("data", onStderr);
        child.off("error", onError);
        child.off("exit", onExit);
      };

      const onStdout = (chunk: Buffer | string): void => {
        stdoutBuf += chunk.toString("utf8");
        const trimmed = stdoutBuf.trim();
        if (trimmed.length > 0 && trimmed.endsWith(".json")) {
          cleanup();
          resolve(trimmed);
        }
      };
      const onStderr = (chunk: Buffer | string): void => {
        stderrBuf += chunk.toString("utf8");
        // Don't echo to test stdout by default; specs that want it can
        // tail the log file from launcher.logFile.
      };
      const onError = (err: Error): void => {
        cleanup();
        reject(err);
      };
      const onExit = (code: number | null): void => {
        if (!stdoutBuf.trim().endsWith(".json")) {
          cleanup();
          reject(
            new Error(
              `[MossLauncher] moss-claude.sh exited with code ${code} ` +
                `before reporting ready. Stderr:\n${stderrBuf.slice(-2000)}`,
            ),
          );
        }
      };

      child.stdout?.on("data", onStdout);
      child.stderr?.on("data", onStderr);
      child.on("error", onError);
      child.on("exit", onExit);
    });

    const state = JSON.parse(fs.readFileSync(statePath, "utf8")) as MossClaudeState;
    return new MossLauncher(state);
  }

  /**
   * Kill moss + Vite by PID. **Never `pkill -f`** — broad matchers would
   * catch the IDE process. We only ever
   * touch the specific PIDs we own.
   */
  async stop(): Promise<void> {
    if (this.stopped) return;
    this.stopped = true;
    // Order matters slightly: kill moss first so its child tree (preview
    // server, plugin processes) goes down without trying to reconnect to
    // Vite mid-shutdown. Then Vite. Use SIGTERM so processes get a chance
    // to clean up their own children; SIGKILL after a 5s grace period.
    await killPidTree(this.mossPid, 5_000);
    await killPidTree(this.vitePid, 5_000);
  }
}

// ──────────────────────────────────────────────────────────────────────
// PID tree killer (specific PIDs only, never `pkill -f`)
// ──────────────────────────────────────────────────────────────────────

/**
 * Kill the process tree rooted at `pid`. Sends SIGTERM first, escalates
 * to SIGKILL after `graceMs`. Uses `pgrep -P` to walk children — only
 * PIDs that are direct descendants of our spawned moss/vite are touched.
 *
 * **Never use `pkill -f node|tauri|pnpm`.** Broad matchers catch the
 * IDE process and trash sibling sessions.
 */
async function killPidTree(rootPid: number, graceMs: number): Promise<void> {
  if (!Number.isFinite(rootPid) || rootPid <= 0) return;
  const pids = collectDescendants(rootPid);
  if (pids.length === 0) return;
  // SIGTERM
  for (const pid of pids) {
    try {
      process.kill(pid, "SIGTERM");
    } catch {
      // Already dead — fine.
    }
  }
  // Grace period then SIGKILL the survivors. `stop()` is async, so we use
  // an awaitable setTimeout rather than spawning `sleep 0.1` per iteration
  // (subprocess startup dominates a 100ms pause).
  const deadline = Date.now() + graceMs;
  while (Date.now() < deadline) {
    const survivors = pids.filter((p) => isAlive(p));
    if (survivors.length === 0) return;
    await new Promise<void>((r) => setTimeout(r, 100));
  }
  for (const pid of pids) {
    try {
      process.kill(pid, "SIGKILL");
    } catch {
      // Already gone.
    }
  }
}

function collectDescendants(root: number): number[] {
  const seen = new Set<number>();
  seen.add(root);
  const frontier = [root];
  for (let depth = 0; depth < 6 && frontier.length > 0; depth++) {
    const next: number[] = [];
    for (const pid of frontier) {
      try {
        const out = execSync(`pgrep -P ${pid}`, { encoding: "utf8" });
        for (const line of out.split("\n")) {
          const n = Number.parseInt(line.trim(), 10);
          if (Number.isFinite(n) && n > 0 && !seen.has(n)) {
            seen.add(n);
            next.push(n);
          }
        }
      } catch {
        // pgrep returns non-zero when no children; that's fine.
      }
    }
    frontier.splice(0, frontier.length, ...next);
  }
  return Array.from(seen);
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

// ──────────────────────────────────────────────────────────────────────
// Empty-folder factory (cross-cutting test-artifact policy)
// ──────────────────────────────────────────────────────────────────────

/**
 * Create an empty folder for an onboarding test at
 * `target/test-tmp/onboarding-launcher/<slug>/`. Idempotent: clears any
 * existing folder under that slug first.
 *
 * Returns the absolute path. Caller is responsible for removing it at
 * the end of the test (the spec's `test.afterEach` is the canonical
 * place). The whole `target/test-tmp/` tree is gitignored, so leaking a
 * folder is recoverable — but tidy specs clean up.
 */
export function makeOnboardingEmptyFolder(slug: string): string {
  // Strip path separators / null bytes — defense in depth even though the
  // caller is always test code.
  const safe = slug.replace(/[/\\\0]/g, "_");
  const folder = path.join(LAUNCHER_ARTIFACT_ROOT, safe);
  if (fs.existsSync(folder)) {
    fs.rmSync(folder, { recursive: true, force: true });
  }
  fs.mkdirSync(folder, { recursive: true });
  return folder;
}
