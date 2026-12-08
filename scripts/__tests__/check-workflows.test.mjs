import { test } from 'node:test';
import assert from 'node:assert/strict';
import { problems } from '../check-workflows.mjs';

const SHA = '11bd71901bbe5b1630ceea73d27597364c9af683';
const ok = `on:
  pull_request:
jobs:
  a:
    steps:
      - uses: actions/checkout@${SHA} # v4
      - uses: ./.github/workflows/release-notes-guard.yml
`;

test('a pinned workflow with ordinary triggers passes', () => {
  assert.deepEqual(problems(ok), []);
});

test('pull_request_target is refused, in block or inline form', () => {
  assert.equal(problems('on:\n  pull_request_target:\n    types: [opened]\n').length, 1);
  assert.equal(problems('on: [push, pull_request_target]\n').length, 1);
});

test('workflow_run is refused', () => {
  assert.equal(problems('on:\n  workflow_run:\n    workflows: [CI]\n').length, 1);
});

test('a trigger named only in a comment is not a trigger', () => {
  assert.deepEqual(problems('on:\n  push: # never pull_request_target\n'), []);
});

test('a tag or branch ref is refused; a SHA is not', () => {
  const found = problems('steps:\n  - uses: actions/checkout@v4\n  - uses: "dtolnay/rust-toolchain@stable"\n');
  assert.equal(found.length, 2);
  assert.match(found[0], /actions\/checkout@v4 is not pinned/);
  assert.deepEqual(problems(`  - uses: release-plz/action@${SHA}\n`), []);
});

test('a job-level reusable workflow from another repo must be pinned too', () => {
  assert.equal(problems('jobs:\n  x:\n    uses: org/repo/.github/workflows/a.yml@main\n').length, 1);
});
