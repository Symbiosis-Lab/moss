import { importBundled } from '../../scripts/node-bundle.mjs';

const { MOCK_TREE, MOCK_FILES } = await importBundled<
  typeof import('@symbiosis-lab/moss-ui/ui/editor/__tests__/mock-data')
>(`export { MOCK_TREE, MOCK_FILES } from '@symbiosis-lab/moss-ui/ui/editor/__tests__/mock-data'`);

/**
 * The editor harness's site, read from moss-ui's own mock. A path the mock does
 * not hold opens an empty editor, so no spec spells a name of its own.
 */
export const [ARTICLE, PICTURES] = Object.keys(MOCK_FILES);
export const ARTICLE_URL = `/test-harness.html?source=${ARTICLE}`;
export const PICTURES_URL = `/test-harness.html?source=${PICTURES}`;

const { frontmatter, body } = MOCK_FILES[ARTICLE];
export const ARTICLE_TAGS = frontmatter.tags as string[];
export const ARTICLE_TEXT = body.split('\n\n')[1];

export const inSite = (path: string) => path.slice(MOCK_TREE.path.length + 1);
export const pageName = (path: string) => path.split('/').at(-1)!.replace(/\.md$/, '');
