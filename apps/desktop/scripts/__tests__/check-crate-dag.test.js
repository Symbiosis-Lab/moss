// Guards on scripts/check-crate-dag.mjs's arming logic.
//
// A rule must not arm on `meta.workspace_members`: a crate resolved as a
// dependency is a package in the graph without being a workspace member, and
// keying on membership left every rule naming such a crate as `subject`
// silently enforcing nothing ("1 armed, 5 not-yet-armed", never red).
//
// This test builds a synthetic `cargo metadata` graph that reproduces exactly
// that shape — moss-core/moss-build are resolved packages but not workspace
// members — with a real forbidden edge (moss-build -> tauri) planted in it,
// and checks the arming logic both catches it (arms on graph presence) and
// still reports not-yet-armed for a crate that has no resolved package at all.

import { describe, expect, test } from 'vitest';
import { buildGraph, evaluateRules, RULES } from '../check-crate-dag.mjs';

function pkg(name) {
  return { id: `id:${name}`, name };
}

function node(name, deps) {
  return {
    id: `id:${name}`,
    deps: deps.map((dep) => ({ pkg: `id:${dep}`, dep_kinds: [{ kind: null }] })),
  };
}

// Only the app is a workspace member here; moss-core and moss-build are
// resolved packages with no membership.
// moss-cli has no dependency edge into this graph at all, so it must stay
// not-yet-armed rather than arm on nothing.
function syntheticMeta() {
  return {
    workspace_members: ['id:moss'],
    packages: ['moss', 'moss-build', 'moss-core', 'tauri', 'wry'].map(pkg),
    resolve: {
      nodes: [
        node('moss', ['moss-build']),
        // The planted violation: moss-build reaches tauri over a normal edge.
        node('moss-build', ['moss-core', 'tauri']),
        node('moss-core', []),
        node('tauri', []),
        node('wry', []),
      ],
    },
  };
}

describe('arming', () => {
  test('arms a rule whose subject is a resolved package but never a workspace member, and catches the violation', () => {
    const graph = buildGraph(syntheticMeta());
    const results = evaluateRules(graph, RULES);

    const buildNoTauri = results.find(
      (r) => r.rule.subject === 'moss-build' && r.rule.forbidden.includes('tauri'),
    );
    expect(buildNoTauri.armed).toBe(true);
    expect(buildNoTauri.violations).toEqual(['moss-build -> tauri']);

    const coreNoTauri = results.find(
      (r) => r.rule.subject === 'moss-core' && r.rule.forbidden.includes('tauri'),
    );
    expect(coreNoTauri.armed).toBe(true);
    expect(coreNoTauri.violations).toEqual([]);
  });

  test('still reports not-yet-armed for a crate genuinely absent from the resolved graph', () => {
    const graph = buildGraph(syntheticMeta());
    const results = evaluateRules(graph, RULES);

    const cliRule = results.find((r) => r.rule.subject === 'moss-cli');
    expect(cliRule.armed).toBe(false);
  });
});
