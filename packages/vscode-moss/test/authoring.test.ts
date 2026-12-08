import fs from 'node:fs';
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  blockFolds, blockItems, channelIds, FENCE, frontmatterItems, frontmatterRange,
  hoverFor, listValues, parseDescribe, parseFrontmatter, setField,
} from '../src/authoring-core.js';

// The shape of `moss describe --json` (`crates/moss-core/src/contract/describe.rs`), cut to what the plugin reads.
const described = parseDescribe(JSON.stringify({ frontmatter: [
  { name: 'title', type: 'string', widget: 'text-input', description: 'Title.', group: 'This Page' },
  { name: 'status', type: 'string', widget: 'select', description: 'Event status.', group: 'Event', enum_values: ['cancelled', 'postponed'] },
  { name: 'draft', type: 'boolean', widget: 'checkbox', description: 'Not published.', group: 'This Page' },
  { name: 'tags', type: 'array', widget: 'tag-input', description: 'Tags.' },
  { name: 'syndicate', type: 'array', widget: 'tag-input', description: 'Channels.', group: 'This Page' },
  { name: '_internal', type: 'string', widget: 'text-input', description: 'x' },
], shortcodes: [
  { name: 'buttons', summary: 'Row of link buttons', template: 'buttons\n[${1:Get started}](${2:/})\n:::', attrs: [{ name: 'wide', flag: true, asset_kinds: [] }] },
  { name: 'hero', summary: 'Full-width banner with image and text', template: 'hero {image=${1:photo.jpg}}\n# ${2:Title}\n${3:Subtitle}\n:::', attrs: [{ name: 'image', flag: false, asset_kinds: ['image'] }] },
  { name: 'broken', template: 3 },
] }));
const schema = described.fields;
const ctx = { channels: ['bluesky', 'mastodon'], tags: ['birds', 'lake'] };
const labels = (before: string) => frontmatterItems(before, schema, ctx).map((i) => i.label);

test('describe gives the page settings minus internal ones, and the blocks; an engine that says nothing gives neither', () => {
  assert.deepEqual(schema.map((f) => f.name), ['title', 'status', 'draft', 'tags', 'syndicate']);
  assert.deepEqual(described.blocks.map((b) => b.name), ['buttons', 'hero']);
  assert.deepEqual(parseDescribe('not json'), { fields: [], blocks: [] });
  assert.deepEqual(parseDescribe(undefined), { fields: [], blocks: [] });
  assert.deepEqual(parseDescribe('{"frontmatter":[]}'), { fields: [], blocks: [] });
});

test('typing ::: offers moss\'s blocks, each inserting its template after the fence', () => {
  assert.deepEqual(blockItems(described.blocks).map((i) => [i.label, i.detail, i.insert, i.kind]), [
    ['buttons', 'Row of link buttons', ':::buttons\n[${1:Get started}](${2:/})\n:::', 'block'],
    ['hero', 'Full-width banner with image and text', ':::hero {image=${1:photo.jpg}}\n# ${2:Title}\n${3:Subtitle}\n:::', 'block'],
  ]);
});

test('a new frontmatter line offers field names with group and description; after a colon, the field values', () => {
  const [title] = frontmatterItems('', schema, ctx);
  assert.deepEqual([title.label, title.detail, title.documentation, title.insert], ['title', 'This Page', 'Title.', 'title: ']);
  assert.deepEqual(labels('status: '), ['cancelled', 'postponed']);
  assert.deepEqual(labels('draft: '), ['true', 'false']);
  assert.deepEqual(labels('syndicate: '), ['bluesky', 'mastodon']);
  assert.deepEqual(labels('tags: '), ['birds', 'lake']);
  assert.deepEqual(labels('title: '), []);
  assert.deepEqual(labels('nope: '), []);
});

test('hover names the field, its group and its values', () => {
  assert.equal(hoverFor('status', schema), '**status** · Event\n\nEvent status.\n\n`cancelled` · `postponed`');
  assert.equal(hoverFor('nope', schema), undefined);
});

test('frontmatter range, flat parsing and list values', () => {
  const lines = ['---', 'title: "Heron"', 'tags:', '  - birds', '  - lake', 'syndicate: [bluesky, mastodon]', '---', 'body'];
  assert.deepEqual(frontmatterRange(lines), { open: 0, close: 6 });
  assert.equal(frontmatterRange(['no', '---']), undefined);
  const fm = parseFrontmatter(lines.slice(1, 6));
  assert.equal(fm.keys.get('title'), 'Heron');
  assert.deepEqual(listValues(fm, 'tags'), ['birds', 'lake']);
  assert.deepEqual(listValues(fm, 'syndicate'), ['bluesky', 'mastodon']);
});

test('blocks fold from the fence to its close, nesting included; an unclosed block runs to the end', () => {
  assert.deepEqual(blockFolds([':::grid', 'a', ':::hero', 'b', ':::', ':::', 'text']), [{ start: 2, end: 4 }, { start: 0, end: 5 }]);
  assert.deepEqual(blockFolds(['x', ':::band', 'y']), [{ start: 1, end: 2 }]);
});

test('channels come from [channels.<id>] tables', () => {
  assert.deepEqual(channelIds('version = 6\n[channels.bluesky]\nx=1\n[channels.mastodon]\n[other.x]'), ['bluesky', 'mastodon']);
});

test('Use as Cover replaces the cover line or adds one above the closing fence', () => {
  assert.deepEqual(setField(['---', 'title: T', 'cover: old.jpg', '---'], 'cover', 'new.jpg'), { startLine: 2, endLine: 3, text: 'cover: new.jpg\n' });
  assert.deepEqual(setField(['---', 'title: T', '---'], 'cover', 'new.jpg'), { startLine: 2, endLine: 2, text: 'cover: new.jpg\n' });
  assert.equal(setField(['no frontmatter'], 'cover', 'x'), undefined);
});

test('setField matches its key literally and quotes a value YAML would read differently', () => {
  assert.deepEqual(setField(['---', 'axb: 1', 'a.b: old', '---'], 'a.b', 'new'), { startLine: 2, endLine: 3, text: 'a.b: new\n' });
  assert.deepEqual(setField(['---', 'a+b: old', '---'], 'a+b', 'new'), { startLine: 1, endLine: 2, text: 'a+b: new\n' });
  assert.equal(setField(['---', 'ab: 1', '---'], 'a.b', 'x')!.startLine, 2);
  assert.equal(setField(['---', '---'], 'cover', 'photos/a: b.jpg')!.text, 'cover: "photos/a: b.jpg"\n');
  assert.equal(setField(['---', '---'], 'cover', '#1 pick.jpg')!.text, 'cover: "#1 pick.jpg"\n');
  assert.equal(setField(['---', '---'], 'cover', '../my photos/a.jpg')!.text, 'cover: ../my photos/a.jpg\n');
});

test('the TextMate grammar matches the same fence line as FENCE', () => {
  const grammar = JSON.parse(fs.readFileSync(new URL('../syntaxes/moss-fence.json', import.meta.url), 'utf8'));
  assert.equal(grammar.patterns[0].match, FENCE.source.replace('^:::', '^(:::)'));
});
