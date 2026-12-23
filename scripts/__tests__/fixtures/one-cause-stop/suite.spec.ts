// one: every test fails the same way from one helper (a broken setup). mixed: each fails its own way.
// matcher: each fails the same matcher at its own line, as one regression breaking several checks does.
// flaky: every test fails its first attempt the same way and passes its retry.
import { expect, test } from '@playwright/test';
import { appendFileSync } from 'node:fs';

function signIn(port: number) {
  throw new Error(`sign-in refused on port ${port}`);
}

// Twelve checks, each its own line, all failing with expect's same first line.
const CHECKS = [
  () => expect(1).toBe(0),
  () => expect(2).toBe(0),
  () => expect(3).toBe(0),
  () => expect(4).toBe(0),
  () => expect(5).toBe(0),
  () => expect(6).toBe(0),
  () => expect(7).toBe(0),
  () => expect(8).toBe(0),
  () => expect(9).toBe(0),
  () => expect(10).toBe(0),
  () => expect(11).toBe(0),
  () => expect(12).toBe(0),
];

for (let i = 0; i < 12; i++) {
  test(`case ${i}`, async ({}, testInfo) => {
    appendFileSync(process.env.FIXTURE_LOG!, `${i}\n`);
    await new Promise((done) => setTimeout(done, 200));
    const mode = process.env.FIXTURE_MODE;
    if (mode === 'one') signIn(4000 + i);
    if (mode === 'matcher') CHECKS[i]();
    if (mode === 'mixed') throw new Error(`case ${String.fromCharCode(97 + i)} broke`);
    if (mode === 'flaky' && testInfo.retry === 0) throw new Error('timing slipped');
  });
}
