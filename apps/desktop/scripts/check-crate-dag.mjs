#!/usr/bin/env node
// check-crate-dag.mjs — the ONE crate-DAG gate for the moss workspace.
//
// Rules ACTIVATE ON EXISTENCE — a rule whose subject crate is not yet
// present in the resolved dependency graph prints a visible `-- not-yet-armed: <crate>
// absent` line, NEVER a silent pass.
//
// What it checks (over the RESOLVED graph — `cargo metadata --format-version 1 --locked`,
// walking `resolve.nodes[].deps[].dep_kinds`, asserting on NORMAL edges only, i.e.
// kind === null — dev and build edges are exempt):
//   1. moss-core  must not reach tauri or wry, directly or transitively;
//   2. moss-build must not reach tauri or wry, directly or transitively (future crate);
//   3. DAG direction: moss-core <- moss-build <- moss (the app crate) — so moss-core
//      reaches neither moss-build nor moss, and moss-build never reaches moss.
//
// A target-gated normal dep (e.g. `[target.'cfg(target_os = "macos")'.dependencies]`)
// COUNTS: cargo metadata without --filter-platform resolves the union over all targets,
// which is exactly what a linux CI runner needs to see macOS-only edges.
//
// Red output names the offending edge path, shortest first:
//   FAIL moss-core: forbidden path: moss-core -> tauri-plugin-opener -> tauri
//
// Exit 0 green / 1 red. Runs at pre-commit; stdlib only, ~1s warm
// (cargo metadata does not build). Landing criterion (the falsifier):
// an injected direct AND an injected transitive tauri dependency both go red —
// else re-adopt cargo-deny.
//
// Arming reads presence in the resolved package graph (`meta.packages` names,
// restricted to ids that appear in `resolve.nodes`), never `meta.workspace_members`:
// a crate that arrives as a dependency is a package without being a member, and
// keying on membership left its rules silently checking nothing. Asserting over
// package names, not paths, is what lets this script survive any layout. A crate
// absent from the graph (e.g. moss-cli, when nothing here depends on it) still
// reports not-yet-armed rather than arming on a name that resolves to nothing.

import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

// ---------------------------------------------------------------------------
// Rules table. `subject` must be present in the RESOLVED package graph for the
// rule to arm (see the header) — workspace membership is not
// required. `forbidden` entries are package NAMES; reachability over normal
// edges only.
// ---------------------------------------------------------------------------
export const RULES = [
  {
    subject: "moss-core",
    forbidden: ["tauri", "wry"],
    why: "moss-core is pure Rust — no tauri/wry, direct or transitive",
  },
  {
    subject: "moss-build",
    forbidden: ["tauri", "wry"],
    why: "moss-build is the UI-free build pipeline — no tauri/wry, direct or transitive",
  },
  {
    subject: "moss-core",
    forbidden: ["moss-build", "moss-desktop"],
    why: "DAG direction: moss-core <- moss-build <- the app; the bottom layer depends on neither",
  },
  {
    subject: "moss-build",
    forbidden: ["moss-desktop"],
    why: "DAG direction: moss-build must not depend on the app crate",
  },
  // These rules arm automatically when the crates join the graph.
  // No `moss-engine` rule: the engine is a module inside moss-build, not a crate —
  // moss-build's own no-tauri rule covers it.
  {
    subject: "moss-cli",
    forbidden: ["tauri", "wry", "moss-desktop"],
    why: "moss-cli is the command-line bin — no tauri/wry, and never the app crate",
  },
  {
    subject: "moss-desktop",
    forbidden: ["moss-cli"],
    why: "the app and moss-cli are sibling front ends over moss-build/moss-core, not consumer/consumed",
  },
];

// ---------------------------------------------------------------------------
// Graph: normal-edge adjacency over resolved package ids. Pure function of
// `cargo metadata`'s parsed JSON — no I/O — so a test can hand it a small
// synthetic `meta` object instead of shelling out to cargo.
// ---------------------------------------------------------------------------
export function buildGraph(meta) {
  if (!meta.resolve || !Array.isArray(meta.resolve.nodes)) {
    throw new Error("check-crate-dag: metadata has no `resolve` section (was --no-deps passed?)");
  }

  const pkgById = new Map(meta.packages.map((p) => [p.id, p]));
  const nameOf = (id) => pkgById.get(id)?.name ?? id;

  // Arming source of truth: package NAME -> resolved package id, restricted to
  // ids that actually appear as a resolve node (so a name absent from the
  // graph entirely — e.g. moss-cli today — still reports not-yet-armed rather
  // than arming on a dangling id). First occurrence wins; the crates this
  // script names each resolve to exactly one package id in practice.
  const idByName = new Map();
  for (const node of meta.resolve.nodes) {
    const name = nameOf(node.id);
    if (!idByName.has(name)) idByName.set(name, node.id);
  }

  /** @type {Map<string, string[]>} package id -> normal-dep package ids */
  const normalDeps = new Map();
  for (const node of meta.resolve.nodes) {
    const out = [];
    for (const dep of node.deps) {
      if (!Array.isArray(dep.dep_kinds) || dep.dep_kinds.length === 0) {
        // Without dep_kinds we cannot distinguish normal from dev/build edges;
        // failing closed beats silently asserting on the wrong edge set.
        throw new Error(
          `check-crate-dag: resolve node ${nameOf(node.id)} lacks dep_kinds for ` +
            `${nameOf(dep.pkg)} — cargo too old? (need dep_kinds to isolate NORMAL edges)`,
        );
      }
      // NORMAL edges only: kind === null. "dev" and "build" edges never ship in
      // the subject crate's compiled artifact, so they are exempt by design.
      if (dep.dep_kinds.some((k) => k.kind === null)) out.push(dep.pkg);
    }
    normalDeps.set(node.id, out);
  }

  return { nameOf, idByName, normalDeps };
}

// BFS over normal edges. Returns visitation order (non-decreasing distance) and
// parent links, so the FIRST visited id matching a name yields a shortest path.
export function bfs(graph, startId) {
  const parent = new Map([[startId, null]]);
  const order = [startId];
  for (let i = 0; i < order.length; i++) {
    for (const dep of graph.normalDeps.get(order[i]) ?? []) {
      if (!parent.has(dep)) {
        parent.set(dep, order[i]);
        order.push(dep);
      }
    }
  }
  return { parent, order };
}

function pathNames(graph, parent, id) {
  const names = [];
  for (let cur = id; cur !== null; cur = parent.get(cur)) names.unshift(graph.nameOf(cur));
  return names;
}

// ---------------------------------------------------------------------------
// Evaluate rules against a graph. Pure — returns data, prints nothing — so a
// test can assert on which rules armed and which found a violation without
// shelling out to cargo or capturing console output.
// ---------------------------------------------------------------------------
export function evaluateRules(graph, rules = RULES) {
  const bfsCache = new Map(); // subject id -> {parent, order}
  return rules.map((rule) => {
    const subjectId = graph.idByName.get(rule.subject);
    if (subjectId === undefined) {
      return { rule, armed: false, violations: [] };
    }

    let walk = bfsCache.get(subjectId);
    if (!walk) {
      walk = bfs(graph, subjectId);
      bfsCache.set(subjectId, walk);
    }

    const violations = [];
    for (const target of rule.forbidden) {
      // First visit in BFS order = shortest path. Skip index 0 (the subject itself).
      const hit = walk.order.find((id, i) => i > 0 && graph.nameOf(id) === target);
      if (hit) violations.push(pathNames(graph, walk.parent, hit).join(" -> "));
    }

    return { rule, armed: true, violations };
  });
}

// ---------------------------------------------------------------------------
// CLI entry point — shells out to cargo, prints the report, sets exit code.
// Guarded so importing this module (tests) never runs it.
// ---------------------------------------------------------------------------
/** The resolved graph as `cargo metadata` prints it; exits red when cargo cannot answer. */
export function loadCargoMetadata(tag = "check-crate-dag") {
  const res = spawnSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked"],
    { cwd: REPO_ROOT, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  if (res.error || res.status !== 0) {
    console.error(`${tag}: \`cargo metadata --format-version 1 --locked\` failed`);
    if (res.error) console.error(String(res.error));
    if (res.stderr) console.error(res.stderr.trim());
    console.error(`${tag}: RED (cannot read the resolved graph)`);
    process.exit(1);
  }
  try {
    return JSON.parse(res.stdout);
  } catch (e) {
    console.error(`${tag}: cargo metadata emitted unparseable JSON: ${e}`);
    process.exit(1);
  }
}

function main() {
  const tStart = performance.now();
  const meta = loadCargoMetadata();
  const tMetadata = performance.now() - tStart;

  let graph;
  try {
    graph = buildGraph(meta);
  } catch (e) {
    console.error(e.message ?? String(e));
    process.exit(1);
  }

  const results = evaluateRules(graph, RULES);

  let armed = 0;
  let notYetArmed = 0;
  let failed = false;

  for (const { rule, armed: isArmed, violations } of results) {
    if (!isArmed) {
      notYetArmed++;
      console.log(`-- not-yet-armed: ${rule.subject} absent (would enforce: ${rule.why})`);
      continue;
    }
    armed++;

    if (violations.length > 0) {
      failed = true;
      for (const v of violations) {
        console.error(`FAIL ${rule.subject}: forbidden path: ${v}`);
      }
      console.error(`     rule: ${rule.why}`);
    } else {
      console.log(`ok ${rule.subject}: no path to ${rule.forbidden.join("/")} (direct or transitive)`);
    }
  }

  const tTotal = performance.now() - tStart;
  console.log(
    `check-crate-dag: ${failed ? "RED" : "GREEN"} — ${armed} armed, ${notYetArmed} not-yet-armed ` +
      `(${meta.resolve.nodes.length} resolved packages; cargo metadata ${tMetadata.toFixed(0)}ms, ` +
      `total ${tTotal.toFixed(0)}ms)`,
  );
  process.exit(failed ? 1 : 0);
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url))) {
  main();
}
