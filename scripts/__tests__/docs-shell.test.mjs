import assert from 'node:assert/strict';
import test from 'node:test';
import { docsMarkup, extractBalanced, indexHtml } from '../../apps/desktop/scripts/docs-app/shell-parts.mjs';

test('the docs preview keeps the live frame and drops the entire launch screen', () => {
  const preview = docsMarkup(extractBalanced(indexHtml, '<div class="moss-preview-container"'));
  assert.ok(preview.includes('id="moss-preview-iframe"'));
  assert.ok(preview.includes('id="moss-ambient-band"'));
  assert.ok(!preview.includes('moss-preview-overlay'));
  assert.ok(!preview.includes('blueprint-canvas'));
  assert.ok(!preview.includes('<script'));
  assert.ok(!preview.includes('<!--'));
});

test('only parsed nodes are omitted, preserving literal markup and attribute spelling', () => {
  const keep = `<div aria-hidden data-hint='<!--example-->'><textarea><script>text</script></textarea></div>`;
  const launch = '<div id="moss-preview-overlay"><!--hidden--><script>title()</script></div>';
  const scripts = '<ScRiPt type="module">title()</sCrIpT ><script defer src="./title.js"></script>';
  assert.equal(docsMarkup(`${launch}\n${keep}<!--note-->${scripts}<template>${scripts}</template>`), `\n${keep}<template></template>`);
});
