// Keep the provider rows in the page's source so they are readable without scripting.
// Run node scripts/sync-docs-states.mjs after changing site/.moss/docs-states.json.
// <!-- providers:hosting --> … <!-- /providers -->   available providers and verified plans on that page
// <!-- row:obsidian --> … <!-- /row -->               one thing alone, under the text it belongs to
// <!-- coming --> … <!-- /coming -->                  verified public roadmap, grouped by use
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
const SITE = new URL('../site/', import.meta.url);
const check = process.argv.includes('--check');
let stale = 0;
const { states, pages, roadmapHeading, things } = JSON.parse(readFileSync(new URL('.moss/docs-states.json', SITE), 'utf8'));
const available = (t) => ['ready', 'preview', 'tested'].includes(t.state);
const onRoadmap = (t) => !available(t) && t.roadmap;
function fail(why) { console.error(why); process.exit(1); }

for (const t of things) {
  if (!states[t.state] || !pages[t.page]) fail(`${t.id}: unknown state or page`);
  if (t.roadmap && (available(t) || !/^https:\/\/github\.com\/[\w.-]+\/[\w.-]+(?:\/(?:issues|pull)\/\d+|\/releases\/tag\/[\w./-]+|\/(?:tree|blob)\/[\w./-]+)?\/?$/.test(t.roadmap))) {
    fail(`${t.id}: a roadmap entry needs a direct GitHub artifact for work readers cannot use yet`);
  }
}

function byLanguage(lang) {
  const plugins = `${lang === 'en' ? '' : `/${lang}`}/docs/make-it-yours/plugins/`;
  const said = (text) => text?.[lang] ?? text;

  const img = (file, cls) => `<img${cls ? ` class="${cls}"` : ''} src="/assets/providers/${file}.svg" alt="" width="20" height="20">`;
  const mark = (t) => !t.logo ? `<span class="mark" aria-hidden="true">${t.letter ?? said(t.name)[0]}</span>` : t.dark ? img(t.logo, 'on-light') + img(`${t.logo}-dark`, 'on-dark') : img(t.logo);
  const row = (t, withUse = false) => {
    const to = available(t) ? (t.docs ? `${plugins}${t.docs}/` : said(t.link)) : t.roadmap;
    const name = to ? `<a href="${to}">${said(t.name)}</a>` : `<span>${said(t.name)}</span>`;
    const what = withUse && t.use ? `<span class="what">${name} <small>${said(t.use)}</small></span>` : name;
    return `<li data-state="${t.state}">${mark(t)}${what}<span class="state">${said(states[t.state])}</span>${t.check ? `<span class="check">${said(t.check)}</span>` : ''}</li>`;
  };
  const list = (rows, withUse = false) => rows.length
    ? `<ul class="providers">\n${rows.map(t => row(t, withUse)).join('\n')}\n</ul>` : '';

  const on = (page) => things.filter((t) => t.page === page);
  const one = (id) => things.find((t) => t.id === id) ?? fail(`no "${id}" in states.json`);
  const heading = said(roadmapHeading);
  const coming = () => {
    const groups = Object.keys(pages).map(p => [p, on(p).filter(onRoadmap)]).filter(([, rows]) => rows.length);
    return groups.length ? [`## ${heading}`, ...groups.map(([p, rows]) => (
      groups.length === 1 ? list(rows, true) : `### ${said(pages[p])}\n\n${list(rows, true)}`
    ))].join('\n\n') : '';
  };

  for (const file of markdown(new URL(lang === 'en' ? 'docs/' : `${lang}/docs/`, SITE))) {
    const text = readFileSync(file, 'utf8');
    const wrap = (opening, content, closing) => [opening, content, closing].join('\n');
    const next = text
      .replace(/(<!-- providers:(\w+) -->)[\s\S]*?(<!-- \/providers -->)/g, (_, a, page, z) => {
        const items = on(page);
        const upcoming = list(items.filter(onRoadmap), true);
        return wrap(a, [list(items.filter(available)), upcoming && `### ${heading}\n\n${upcoming}`].filter(Boolean).join('\n\n'), z);
      })
      .replace(/(<!-- row:([\w-]+) -->)[\s\S]*?(<!-- \/row -->)/g, (_, a, id, z) => wrap(a, list([one(id)].filter(t => available(t) || onRoadmap(t))), z))
      .replace(/(<!-- coming -->)[\s\S]*?(<!-- \/coming -->)/g, (_, a, z) => wrap(a, coming(), z));
    if (next !== text) {
      if (check) { console.error(file.pathname); stale++; }
      else writeFileSync(file, next);
    }
  }
}

function* markdown(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) yield* markdown(new URL(encodeURIComponent(entry.name) + '/', dir));
    else if (entry.name.endsWith('.md')) yield new URL(encodeURIComponent(entry.name), dir);
  }
}

for (const lang of ['en', 'zh-hans', 'zh-hant']) byLanguage(lang);
if (stale) process.exitCode = 1;
