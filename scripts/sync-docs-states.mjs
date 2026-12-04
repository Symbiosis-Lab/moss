// Keep the provider rows in the page's source so they are readable without scripting.
// Run node scripts/sync-docs-states.mjs after changing site/.moss/docs-states.json.
// <!-- providers:hosting --> … <!-- /providers -->   everything on one page's list
// <!-- row:obsidian --> … <!-- /row -->               one thing alone, under the text it belongs to
// <!-- coming --> … <!-- /coming -->                  everything that isn't ready, under a heading a page
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
const SITE = new URL('../site/', import.meta.url);
const check = process.argv.includes('--check');
let stale = 0;
const { states, pages, things } = JSON.parse(readFileSync(new URL('.moss/docs-states.json', SITE), 'utf8'));
function byLanguage(lang) {
  const plugins = `${lang === 'en' ? '' : `/${lang}`}/docs/make-it-yours/plugins/`;
  const said = (text) => text?.[lang] ?? text;

  const img = (file, cls) => `<img${cls ? ` class="${cls}"` : ''} src="/assets/providers/${file}.svg" alt="" width="20" height="20">`;
  const mark = (t) => !t.logo ? `<span class="mark" aria-hidden="true">${t.letter ?? said(t.name)[0]}</span>` : t.dark ? img(t.logo, 'on-light') + img(`${t.logo}-dark`, 'on-dark') : img(t.logo);
  const row = (t, withUse = false) => {
    const to = t.docs ? `${plugins}${t.docs}/` : said(t.link);
    const name = to ? `<a href="${to}">${said(t.name)}</a>` : `<span>${said(t.name)}</span>`;
    const what = withUse && t.use ? `<span class="what">${name} <small>${said(t.use)}</small></span>` : name;
    return `<li data-state="${t.state}">${mark(t)}${what}<span class="state">${said(states[t.state])}</span>${t.check ? `<span class="check">${said(t.check)}</span>` : ''}</li>`;
  };
  const list = (rows) => `<ul class="providers">\n${rows.join('\n')}\n</ul>`;

  const on = (page) => things.filter((t) => t.page === page);
  const one = (id) => things.find((t) => t.id === id) ?? fail(`no "${id}" in states.json`);
  const coming = () => Object.keys(pages).map((p) => [p, on(p).filter((t) => !["ready", "tested"].includes(t.state))]).filter(([, rows]) => rows.length)
    .map(([p, rows]) => `## ${said(pages[p])}\n\n${list(rows.map((t) => row(t, true)))}`).join('\n\n');
  function fail(why) { console.error(why); process.exit(1); }

  for (const t of things) if (!states[t.state] || !pages[t.page]) fail(`${t.id}: unknown state or page`);
  for (const file of markdown(new URL(lang === 'en' ? 'docs/' : `${lang}/docs/`, SITE))) {
    const text = readFileSync(file, 'utf8');
    const wrap = (opening, content, closing) => [opening, content, closing].join('\n');
    const next = text
      .replace(/(<!-- providers:(\w+) -->)[\s\S]*?(<!-- \/providers -->)/g, (_, a, page, z) => {
        const items = on(page).filter(t => page !== 'drives' || t.state === 'tested');
        return wrap(a, list(items.map(t => row(t))), z);
      })
      .replace(/(<!-- row:([\w-]+) -->)[\s\S]*?(<!-- \/row -->)/g, (_, a, id, z) => wrap(a, list([row(one(id))]), z))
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
