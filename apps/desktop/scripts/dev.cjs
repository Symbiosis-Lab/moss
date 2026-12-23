#!/usr/bin/env node
/**
 * dev.cjs
 *
 * Development server wrapper that automatically finds an available port.
 * Solves the issue of port 1420 being in use when running multiple worktrees.
 *
 * Usage, from the repository root: node apps/desktop/scripts/dev.cjs
 */

const { spawn, execSync } = require("child_process");
const os = require("os");
const path = require("path");

function getCargoHome() {
  return process.env.CARGO_HOME || path.join(os.homedir(), ".cargo");
}

function getCargoBinPath() {
  return path.join(getCargoHome(), "bin");
}

function detectPortHolders(port) {
  if (process.platform === "win32") return [];
  let pidsRaw;
  try {
    pidsRaw = execSync(`lsof -ti:${port} -sTCP:LISTEN`, {
      stdio: ["ignore", "pipe", "ignore"],
      encoding: "utf8",
    }).trim();
  } catch {
    return [];
  }
  if (!pidsRaw) return [];
  // lsof can emit the same PID twice when a process binds both v4 and v6.
  const uniquePids = [...new Set(pidsRaw.split("\n").filter(Boolean))];
  return uniquePids
    .map((pid) => {
      const psField = (fmt) => {
        try {
          return execSync(`ps -o ${fmt}= -p ${pid}`, {
            stdio: ["ignore", "pipe", "ignore"],
            encoding: "utf8",
          }).trim();
        } catch {
          return "";
        }
      };
      return { pid: Number(pid), command: psField("command"), started: psField("lstart") };
    })
    .filter((h) => h.command); // holder died between lsof and ps
}

function warnPortConflict(port, holders) {
  console.warn("");
  console.warn(`[dev] Port ${port} is already held (orphan Vite or another moss dev session):`);
  for (const h of holders) {
    const cmd = h.command.length > 100 ? h.command.slice(0, 97) + "..." : h.command;
    const when = h.started ? ` (since ${h.started})` : "";
    console.warn(`[dev]   PID ${h.pid}${when}: ${cmd}`);
  }
  const pidList = holders.map((h) => h.pid).join(" ");
  console.warn(`[dev] Clean up with: scripts/moss-cleanup.sh   (or: kill ${pidList}).`);
  console.warn(`[dev] Continuing. moss will try an alternate port via port-authority.`);
  console.warn(`[dev] If startup fails with a Vite port collision, kill the holder first.`);
  console.warn("");
}

async function main() {
  // VITE_PORT env var seeds the search. Default 1420 (the canonical port
  // for a solo human session). Set VITE_PORT higher (e.g., 1430)
  // to keep clear of another dev instance on 1420.
  const seed = parseInt(process.env.VITE_PORT || "1420", 10);

  const holders = detectPortHolders(seed);
  if (holders.length > 0) warnPortConflict(seed, holders);

  // Dynamic import for ESM module
  const { find } = await import("port-authority");

  const port = await find(seed);
  console.log(`[dev] Using port ${port} (seeded from ${seed})`);

  // Override Tauri's devUrl using --config CLI flag
  const configOverride = JSON.stringify({
    build: { devUrl: `http://localhost:${port}` },
  });

  const cargoBin = getCargoBinPath();
  const currentPath = process.env.PATH || "";
  const newPath = `${cargoBin}${path.delimiter}${currentPath}`;

  // Use npx to run tauri without shell (avoids JSON argument escaping issues).
  // dev-tools is always on for `tauri dev`: it carries the bindings exporter
  // (specta-typescript is an optional dependency of that feature), so a
  // debug GUI launch keeps regenerating app/bindings.ts.
  const featureList = ["dev-tools", process.env.TAURI_DEV_FEATURES].filter(Boolean).join(",");
  const features = ["--features", featureList];
  const child = spawn("npx", ["tauri", "dev", ...features, "--config", configOverride], {
    env: {
      ...process.env,
      PATH: newPath,
      VITE_PORT: String(port),
    },
    stdio: "inherit",
  });

  // Forward termination signals to child process
  // This ensures Ctrl+C properly terminates all spawned processes
  const forwardSignal = (signal) => {
    if (child.pid && !child.killed) {
      // On Unix, send signal to the process group by using negative PID
      // This kills npx and all its children (tauri, vite, cargo)
      if (process.platform !== "win32") {
        try {
          process.kill(-child.pid, signal);
          return;
        } catch (e) {
          // Process group kill failed, fall through to direct kill
        }
      }
      child.kill(signal);
    }
  };

  process.on("SIGINT", () => forwardSignal("SIGINT"));
  process.on("SIGTERM", () => forwardSignal("SIGTERM"));

  child.on("error", (error) => {
    console.error(`[dev] Failed to execute command: ${error.message}`);
    process.exit(1);
  });

  child.on("close", (code) => {
    process.exit(code || 0);
  });
}

main().catch((err) => {
  console.error("[dev] Error:", err);
  process.exit(1);
});
