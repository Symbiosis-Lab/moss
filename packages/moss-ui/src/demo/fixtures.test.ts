import { expect, test } from 'vitest';
import { openProject } from './fixtures';

test.each(['en', 'zh-hant', 'zh-hans'])('%s opens a page with two older versions, each with its own text', (lang) => {
  const { vault, defaultOpenRel } = openProject(lang);
  const page = vault.parseFrontmatter(`${vault.root}/${defaultOpenRel}`);
  const list = vault.listVersions({ kind: 'site' }, null);
  if (page.status === 'error' || list.status === 'error') throw new Error('the project has no page to open');
  const texts = list.data.rows.map(({ id }) => {
    const version = vault.readVersion(id, defaultOpenRel);
    return version.status === 'ok' ? version.data.text : null;
  });
  expect(texts[0]).toBe(page.data.body);
  expect(new Set(texts).size).toBe(3);
});
