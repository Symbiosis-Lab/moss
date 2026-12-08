#!/usr/bin/env node
/**
 * with-cargo.cjs
 *
 * Wrapper script that ensures cargo is in PATH before running a command.
 * Usage: node apps/desktop/scripts/with-cargo.cjs <command> [args...]
 *
 * This eliminates the need for `source $HOME/.cargo/env` in npm scripts.
 */

const { spawn } = require("child_process");
const os = require("os");
const path = require("path");

function getCargoHome() {
  return process.env.CARGO_HOME || path.join(os.homedir(), ".cargo");
}

function getCargoBinPath() {
  return path.join(getCargoHome(), "bin");
}

function main() {
  const args = process.argv.slice(2);

  if (args.length === 0) {
    console.error("Usage: with-cargo <command> [args...]");
    process.exit(1);
  }

  const [command, ...commandArgs] = args;

  const cargoBin = getCargoBinPath();
  const currentPath = process.env.PATH || "";
  const newPath = `${cargoBin}${path.delimiter}${currentPath}`;

  const env = {
    ...process.env,
    PATH: newPath,
  };

  // Disable incremental compilation for test runs. Incremental only speeds up
  // the tight single-crate edit loop; a full `cargo test` (heavy test binaries)
  // gets no benefit and its cache piles up tens of GB in ../../target/debug/incremental.
  // Interactive `tauri dev` (cargo build) is unaffected — it keeps incremental.
  if (command === "cargo" && commandArgs.includes("test")) {
    env.CARGO_INCREMENTAL = "0";
  }

  // A shell re-joins the arguments into one unquoted string, so JSON or a
  // space inside an argument (`tauri build --config '{"bundle":…}'`) arrives
  // mangled. Windows still needs one to run the `.cmd` shims in
  // node_modules/.bin.
  const child = spawn(command, commandArgs, {
    env,
    stdio: "inherit",
    shell: process.platform === "win32",
  });

  // Forward termination signals to child process
  // This ensures Ctrl+C properly terminates all spawned processes
  const forwardSignal = (signal) => {
    if (child.pid && !child.killed) {
      // On Unix, send signal to the process group by using negative PID
      // This kills the shell and all its children (including Vite)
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
    console.error(`Failed to execute command: ${error.message}`);
    process.exit(1);
  });

  child.on("close", (code) => {
    process.exit(code || 0);
  });
}

main();
