import { samplePages } from './sample.js';
import { pageCount } from './build-result.js';
import { memfs, createOnMessage } from './fs.js';
import { zip } from './zip.js';
import { asOwnPages } from './copies.js';
import { PreviewHairline } from '../../src/ui/preview/preview-hairline.ts';

const $ = (id) => document.getElementById(id);
// moss's own window, which this page is (moss: apps/desktop/scripts/docs-app/live-window.ts).
const { editorFrame, previewFrame: frame, wait, notice: say, confirm, bus } = window.__docsWindow;
const metrics = (window.__playground = { builds: [], events: [] });
const DEBOUNCE_MS = 600;
const params = new URLSearchParams(location.search);
const lang = ['zh-hans', 'zh-hant'].includes(params.get('lang')) ? params.get('lang') : 'en';
const embedded = parent !== window && params.has('sample');
const folderSample = embedded && params.get('sample') === 'folder';
if (folderSample) window.__docsWindow.setLayout('closed');
const FOLDER = embedded ? (lang === 'en' ? 'William Blake' : '八大山人') : 'Garden Journal';
// The editor names each file by its path under this root.
const ROOT = `/vault/${FOLDER}/`;
const WORDS = {
  en: { download: 'Download folder', startOver: 'Start over…', sure: 'Start over? Your edits will be deleted.', startOverDo: 'Start over', notOver: 'Could not start over. Your edits are still here.', otherTab: 'The playground is open in another tab. Close it to continue here.', lost: 'This browser can’t save your edits. They are lost when you close this tab.', failed: 'The site could not be built.', stopped: 'The playground could not start.' },
  'zh-hans': { download: '下载文件夹', startOver: '重新开始…', sure: '重新开始？你的修改会被删除。', startOverDo: '重新开始', notOver: '没能重新开始，你的修改还在。', otherTab: '试用页已在另一个标签页打开。关闭它就能在这里继续。', lost: '这个浏览器无法保存你的修改，关闭标签页后就会丢失。', failed: '网站没有生成成功。', stopped: '试用页没能启动。' },
  'zh-hant': { download: '下載資料夾', startOver: '重新開始…', sure: '重新開始？你的修改會被刪除。', startOverDo: '重新開始', notOver: '沒能重新開始，你的修改還在。', otherTab: '試用頁已在另一個分頁開啟。關閉它就能在這裡繼續。', lost: '這個瀏覽器無法儲存你的修改，關閉分頁後就會遺失。', failed: '網站沒有建置成功。', stopped: '試用頁沒能啟動。' },
};
const words = WORDS[lang];
// Where the last build put each file's page, as moss's own map of it says: a name alone does not tell.
let previewRoot = './site/';
const urls = new Map(), hrefOf = (url) => previewRoot + url;
const pathOf = (url) => new URL(url, location.href).pathname.replace(/index\.html$/, '');
let target = 'index.md'; // the file whose page the preview is for, or null on a page no file is behind; a page followed in the preview is here before the editor has opened it
const showing = () => { try { return pathOf(frame.contentWindow.location.href); } catch { return null; } };

// The host sends no headers: a service worker re-serves everything with them, and the page reloads once to be served that way.
async function isolate() {
  if (!('serviceWorker' in navigator)) throw new Error('This browser has no service workers, so the page cannot become cross-origin isolated.');
  const sw = navigator.serviceWorker;
  const changed = new Promise((r) => sw.addEventListener('controllerchange', r, { once: true }));
  const reg = await sw.register('./sw.js', { scope: './', updateViaCache: 'none' });
  // A reader still served by an older worker takes the new one (it claims the page) before the engine is fetched through it.
  await reg.update().catch(() => {});
  if (sw.controller && (reg.installing || reg.waiting || sw.controller !== reg.active)) await Promise.race([changed, new Promise((r) => setTimeout(r, 10000))]);
  await sw.ready; // a host that sends the headers itself still needs it for ./site/
  if (self.crossOriginIsolated) return true;
  if (sessionStorage.getItem('moss-reloaded')) throw new Error('Still not cross-origin isolated after one reload (crossOriginIsolated=' + self.crossOriginIsolated + ').');
  sessionStorage.setItem('moss-reloaded', '1');
  location.reload();
  return false;
}

// Two tabs share one folder and one built site, so only one may run. The lock lasts as long as the tab:
// a second tab waits here and goes on by itself once the first is closed.
function onlyTab() {
  return new Promise((resolve) => {
    // A reload asks before its old page has let go, so the message waits a moment.
    const slow = setTimeout(() => say('other-tab', words.otherTab), 500);
    navigator.locks.request('moss-playground', () => { clearTimeout(slow); say('other-tab', null); resolve(); return new Promise(() => {}); });
  });
}

const UNSAVED = 'moss-playground-unsaved';
/** The folder in the browser's storage. `texts` is what the reader has now; `save` brings the storage level with it. */
async function openFolder(starter) {
  const worker = new Worker('./store.js', { type: 'module' });
  const waiting = new Map(); let id = 0, saving = false, kept = true, opened = true, dead = null;
  worker.onmessage = ({ data }) => { const p = waiting.get(data.id); waiting.delete(data.id); data.error ? p.reject(new Error(data.error)) : p.resolve(data.value); };
  worker.onerror = (e) => { dead = new Error(e.message); for (const p of waiting.values()) p.reject(dead); waiting.clear(); };
  const call = (name, arg) => new Promise((resolve, reject) => { if (dead) return reject(dead); waiting.set(++id, { resolve, reject }); worker.postMessage({ id, call: name, arg }); });
  // A private window, a full disk: the playground still runs, and the reader knows what that costs.
  const lost = (e) => { kept = false; metrics.storeError = String(e); say('not-kept', words.lost); };

  const texts = await call('open', starter).catch((e) => { lost(e); opened = false; return { ...starter }; });
  let stored = { ...texts };
  const unsaved = () => {
    const written = Object.fromEntries(Object.entries(texts).filter(([f, t]) => stored[f] !== t));
    const removed = Object.keys(stored).filter((f) => !(f in texts));
    return Object.keys(written).length || removed.length ? { written, removed } : null;
  };
  // The folder is written in a worker, which a closing tab takes with it. What it has not finished is noted here first, at once, and put back on the next visit.
  const note = () => { const u = unsaved(); try { u ? localStorage.setItem(UNSAVED, JSON.stringify(u)) : localStorage.removeItem(UNSAVED); } catch {} };
  if (kept) try {
    const { written, removed } = JSON.parse(localStorage.getItem(UNSAVED)) ?? { written: {}, removed: [] };
    Object.assign(texts, written);
    for (const f of removed) delete texts[f];
  } catch {}
  const save = async () => {
    if (!kept) return;
    note();
    if (saving) return; // the loop below takes this change too
    saving = true;
    try {
      for (let changes; kept && (changes = unsaved());) {
        const now = { ...texts };
        await call('save', changes);
        stored = now;
        if (kept) note();
      }
    } catch (e) { lost(e); } finally { saving = false; }
  };
  const startOver = async () => {
    if (!(await confirm(words.sure, { confirmLabel: words.startOverDo, destructive: true }))) return;
    const keeping = kept;
    kept = false; // nothing more is saved on the way out
    // A seed takes the finished mark away first, so one that fails after that still starts over on the next visit.
    const over = !opened || await call('seed', starter).then(() => true, () => call('seeded').then((still) => !still, () => false));
    if (over) { try { localStorage.removeItem(UNSAVED); } catch {} return location.reload(); }
    kept = keeping;
    save();
    say('start-over', words.notOver);
  };
  save();
  return { texts, save, startOver };
}

// total is the uncompressed size the manifest names: the body arrives decoded and sw.js drops Content-Length.
async function download(url, total) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  const parts = []; let got = 0;
  const reader = res.body.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    parts.push(value); got += value.length;
    wait({ kind: 'starting' }, { done: got / total });
  }
  const out = new Uint8Array(got); let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return { bytes: out, got };
}

async function main() {
  if (!(await isolate())) return;
  metrics.crossOriginIsolated = self.crossOriginIsolated;
  // The worker can stop between clicks. Keep each disposable build with the window that owns it.
  let pages;
  if (embedded) {
    const sw = navigator.serviceWorker;
    const id = await new Promise((resolve, reject) => {
      const channel = new MessageChannel();
      const timeout = setTimeout(() => { channel.port1.close(); reject(new Error('No preview worker')); }, 10000);
      channel.port1.onmessage = ({ data }) => { clearTimeout(timeout); channel.port1.close(); resolve(data); };
      sw.controller.postMessage({ previewId: true }, [channel.port2]);
    });
    previewRoot = (folderSample ? './folder/' : './demo/') + encodeURIComponent(id) + '/';
    sw.addEventListener('message', ({ data, ports }) => {
      if (!Array.isArray(data?.previewFiles) || !ports[0]) return;
      const file = data.previewFiles.find(url => pages?.has(url));
      ports[0].postMessage(file ? [file, pages.get(file)] : null);
    });
  } else await onlyTab();
  const sample = embedded && (await (await fetch(folderSample ? './folder.json' : './samples.json')).json())[lang];
  const manifest = await (await fetch('./manifest.json', { cache: 'no-cache' })).json();
  // The starter's texts ride inside the manifest: a site that copies this folder must not read them as pages.
  const { texts, save, startOver } = embedded
    ? { texts: samplePages(sample, folderSample), save() {} }
    : await openFolder(manifest.files);
  const menu = embedded ? [] : [
    { id: 'download-folder', label: words.download, run: () => downloadFolder(texts) },
    { id: 'start-over', label: words.startOver, run: startOver },
  ];
  const schedule = () => { clearTimeout(timer); timer = setTimeout(build, DEBOUNCE_MS); };
  let timer, build = () => {};
  // Preview follows the file opened in the editor, once there is a build to show. A page no build has seen yet waits on the app's own screen.
  let shown = false, written = [];
  const addressOf = (f) => urls.has(f) ? hrefOf(urls.get(f)) : null;
  const waitForPage = () => wait({ kind: 'page-pending', stageText: '' }, { again: () => build() });
  const opened = (f) => {
    target = f;
    if (!shown) return;
    const at = addressOf(f);
    if (!at) waitForPage();
    else if (showing() !== pathOf(at)) frame.src = at;
    else wait(null);
  };
  frame.addEventListener('load', () => { if (shown && (!target || (addressOf(target) && showing() === pathOf(addressOf(target))))) wait(null); });
  // The editor knows which file moved. Only the next successful build knows its new URL.
  const moves = new Map();
  editorFrame.addEventListener('load', () => {
    editorFrame.contentDocument.addEventListener('editor:file-renamed', ({ detail: { oldPath, newPath } }) => {
      const before = moves.get(oldPath) ?? addressOf(oldPath);
      moves.delete(oldPath);
      if (before) moves.set(newPath, before);
    });
  });
  mountEditor(texts, menu, () => { save(); schedule(); }, opened);

  const { vol, fs } = memfs();
  for (const d of ['/home', '/tmp', '/site', '/packs']) fs.mkdirSync(d, { recursive: true });
  const fsHandler = createOnMessage(fs);
  const writeSource = () => {
    const own = asOwnPages(texts);
    for (const f of written) if (!(f in texts)) fs.rmSync('/site/' + f, { force: true });
    for (const [f, t] of Object.entries(texts)) {
      const p = '/site/' + f; fs.mkdirSync(p.slice(0, p.lastIndexOf('/')), { recursive: true }); fs.writeFileSync(p, own(f, t));
    }
    written = Object.keys(texts);
  };

  const t0 = performance.now();
  const { bytes, got } = await download('./' + manifest.wasm, manifest.wasmBytes);
  metrics.downloadBytes = got; metrics.downloadMs = Math.round(performance.now() - t0);
  wait({ kind: 'building', stageText: '' }, { done: 1 });
  const t1 = performance.now();
  const mod = await WebAssembly.compile(bytes);
  metrics.compileMs = Math.round(performance.now() - t1);

  // one engine run: a fresh instance and memory over the compiled module, with workers as threads
  const runOnce = () => new Promise((resolve) => {
    const memory = new WebAssembly.Memory({ initial: 1024, maximum: 16384, shared: true });
    const counter = new Int32Array(new SharedArrayBuffer(12)); counter[0] = 1;
    const workers = []; const log = [];
    const finish = (r) => { workers.forEach((w) => w.terminate()); resolve({ ...r, log: log.join('') }); };
    const mk = (data) => {
      const w = new Worker('./thread.js', { type: 'module' });
      workers.push(w);
      w.onerror = (e) => log.push('worker error: ' + e.message + '\n');
      w.onmessage = (e) => {
        const d = e.data;
        if (d.__fs__) return fsHandler(e);
        if (d.spawn) return mk({ role: 'thread', ...d.spawn });
        if (d.out) return log.push(d.out[1] + '\n'); // wasm-util prints one line at a time, without its newline
        if (d.err) log.push('thread error: ' + d.err + '\n');
        if (d.done) finish({ code: d.done.code, ms: d.done.ms, trap: d.done.trap });
      };
      w.postMessage({ mod, memory, counter, args: ['build', '/site'], threads: 4, ...data });
    };
    mk({ role: 'main' });
  });

  const walk = (dir, rel = '') => fs.readdirSync(dir).flatMap((n) => {
    const p = dir + '/' + n;
    return fs.statSync(p).isDirectory() ? walk(p, rel + n + '/') : [rel + n];
  });
  // the engine keeps its output under HOME; current.generation names the finished one
  const outputDir = () => {
    const caches_ = '/home/moss-folder-stores/caches';
    const [hash] = fs.readdirSync(caches_);
    const build = `${caches_}/${hash}/build`;
    return `${build}/generations/${fs.readFileSync(build + '/current.generation', 'utf8').trim()}`;
  };
  const publish = async (outDir) => {
    if (embedded) {
      const files = walk(outDir);
      pages = new Map(files.map(f => [new URL(hrefOf(f), location.href).href, new Uint8Array(fs.readFileSync(outDir + '/' + f))]));
      return files;
    }
    const cache = await caches.open('moss-site');
    const root = new URL('./site/', location.href);
    const files = walk(outDir);
    for (const f of files) await cache.put(new URL(f, root).href, new Response(new Uint8Array(fs.readFileSync(outDir + '/' + f))));
    // Last, so a page asked for meanwhile is still there.
    const now = new Set(files.map((f) => new URL(f, root).href));
    for (const k of await cache.keys()) if (!now.has(k.url)) await cache.delete(k);
    return files;
  };

  // Data packs the engine asked for are fetched once and stay in the volume, so a rebuild reads them without asking again.
  const fetched = new Set();
  const missingPacks = (log) => [...log.matchAll(/^moss: pack-missing (\S+)\s*$/gm)].map((m) => m[1]);
  const fetchPack = async (file) => {
    if (!/^[\w-]+\.bin$/.test(file)) throw new Error('Unexpected data file name: ' + file);
    const res = await fetch('./packs/' + file);
    if (!res.ok) throw new Error(`packs/${file}: ${res.status}`);
    fs.writeFileSync('/packs/' + file, new Uint8Array(await res.arrayBuffer()));
    fetched.add(file);
  };
  // The build's map names the file behind each address: `articles` for pages, `pages` for the home page and the folders' own.
  const readUrls = () => {
    const { articles, pages = {} } = JSON.parse(fs.readFileSync(outputDir() + '/../../article-map.json', 'utf8'));
    urls.clear();
    for (const [url, { source_path }] of Object.entries(articles)) urls.set(source_path, url);
    for (const [url, source] of Object.entries(pages)) if (source) urls.set(source, url);
  };
  // swap in a new build and keep the preview where the reader was
  const showFrame = () => new Promise((resolve) => {
    readUrls();
    for (const [file, before] of moves) {
      const after = addressOf(file);
      if (!after) continue;
      if (before !== after) window.__docsWindow.renamePage(new URL(before, location.href).href, new URL(after, location.href).href);
      moves.delete(file);
    }
    editorFrame.contentWindow.__mossDemoFolder?.sitePromoted(outputDir().split('/').pop());
    if (!shown) { shown = true; metrics.firstFrameMs = Math.round(performance.now()); }
    if (target && !(target in texts)) target = 'index.md'; // a deleted page: the app goes home
    const at = target && addressOf(target);
    if (target && !at) { waitForPage(); return resolve(); } // made while this build ran, or not a page of the site
    if (at && showing() !== pathOf(at)) { frame.addEventListener('load', () => resolve(), { once: true }); frame.src = at; return; }
    let x = 0, y = 0;
    try { x = frame.contentWindow.scrollX; y = frame.contentWindow.scrollY; } catch {}
    frame.addEventListener('load', () => { try {
      frame.contentWindow.scrollTo(x, y);
    } catch {} resolve(); }, { once: true });
    try { frame.contentWindow.location.reload(); } catch { frame.src = frame.src; }
  });

  let running = false, queued = false, failing = false;
  const hairline = new PreviewHairline();
  // With no page to keep on show, the app's screen for a failed build; over a page, a note.
  const buildFailed = (detail) => {
    hairline.cancel();
    if (!shown || (target && !addressOf(target))) return wait({ kind: 'failed', folderName: FOLDER, detail }, { again: () => build() });
    failing = true; say('build', words.failed);
  };
  let publishedPages;
  build = async () => {
    if (running) { queued = true; return; }
    running = metrics.building = true;
    try { do {
      queued = false;
      // First load has its own screen. Rebuilds reserve the last stretch for the new page to load.
      const progress = shown ? hairline : null;
      progress?.start();
      writeSource();
      const t = performance.now();
      let r = await runOnce();
      while (r.code === 4) {
        const missing = missingPacks(r.log);
        if (!missing.length) break;
        const again = missing.filter((f) => fetched.has(f));
        if (again.length) throw new Error('Still missing after fetching: ' + again.join(', '));
        // the output is valid without the feature: show it now, then replace it
        if (/Built \d+ pages?/.test(r.log)) { await publish(outputDir()); await showFrame(); }
        await Promise.all(missing.map(fetchPack));
        r = await runOnce();
      }
      const wall = Math.round(performance.now() - t);
      const built = pageCount(r, publishedPages);
      if (built !== undefined) {
        const files = await publish(outputDir());
        publishedPages = built;
        if (failing) { failing = false; say('build', null); }
        if (!queued) {
          progress?.setBuildProgress(1);
          await showFrame();
          if (!queued) progress?.complete();
        }
        metrics.builds.push({ wall, engineMs: r.ms, pages: built, files: files.length, packs: [...fetched] });
      } else {
        const err = (r.trap || r.log || 'no output').trim().split('\n').slice(-6).join(' | ');
        metrics.builds.push({ wall, error: err, log: (r.trap || r.log || "").slice(-3000) });
        buildFailed(err);
      }
    } while (queued); } catch (e) { buildFailed(String(e)); metrics.builds.push({ error: String(e) }); } finally { running = metrics.building = false; }
  };
  window.__playground.treeOf = () => ({ site: walk('/site'), home: walk('/home'), tmp: walk('/tmp') });

  metrics.ready = true;
  build();
}

/** The folder as a zip. The editor saves a moment after the last key, so it is asked to save first. */
async function downloadFolder(texts) {
  await editorFrame.contentWindow.__moss_debug?.flushPendingSave?.();
  const a = document.createElement('a');
  a.href = URL.createObjectURL(zip(texts, FOLDER)); a.download = FOLDER + '.zip'; a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000); // Safari reads it after the click returns
}

/**
 * The app's own editor (moss's docs editor page, copied in as editor.html) on the starter's pages, with the
 * playground's rows in the folder's menu. Its folder is read back after every command it sends; the rest of
 * the starter (.moss/) is kept as it is.
 */
function mountEditor(texts, menu, changed, opened) {
  const isPage = (f) => f.endsWith('.md');
  const pages = () => Object.keys(texts).filter(isPage).sort();
  const first = pages().includes('index.md') ? 'index.md' : pages()[0];
  window.__mossSeed = { name: FOLDER, pages: Object.fromEntries(pages().map((f) => [f, texts[f]])), open: first, menu, urlOf: (f) => urls.has(f) ? '/' + urls.get(f) : null };
  let current = first; // the file the editor has open

  // The editor drops a file sent before it listens, which is only sure once it has opened its first file: until then the request waits.
  let asked = null;
  const openFile = (f) => { asked = f; sendAsked(); };
  const sendAsked = () => {
    if (!editorFrame.contentWindow.__editor?.path) return;
    const f = asked; asked = null;
    if (!f || f === current) return;
    bus.emit('editor:load-source', { sourcePath: ROOT + f, isRoot: false, takeover: null });
  };
  // The preview follows the editor's scrolling. A plain build carries no source lines, so a line maps to the same share of the page.
  window.addEventListener('message', (e) => {
    const at = e.source === editorFrame.contentWindow && e.origin === location.origin && e.data?.mossScrollSync;
    if (!at || at.onlyIfOffscreen || at.sourceFile !== ROOT + current || !urls.has(current) || showing() !== pathOf(hrefOf(urls.get(current)))) return;
    const page = frame.contentDocument.documentElement, room = page.scrollHeight - page.clientHeight;
    const share = at.atTop ? 0 : at.atBottom ? 1 : at.line / texts[current].split('\n').length;
    frame.contentWindow.scrollTo(0, room * share);
  });
  // A page the reader went to in the preview, by a link or by back and forward, opens in the editor. Only a press says so: a load may also be a rebuild's.
  let followed = false;
  for (const id of ['btn-nav-back', 'btn-nav-forward']) $(id).addEventListener('click', () => { followed = true; });
  frame.addEventListener('load', () => {
    frame.contentDocument?.addEventListener('click', (e) => {
      const link = e.target.closest?.('a[href]');
      if (link && pathOf(link.href) !== showing()) followed = true;
    }, true);
    if (!followed) return;
    followed = false;
    target = pages().find((p) => urls.has(p) && pathOf(hrefOf(urls.get(p))) === showing()) ?? null;
    if (target) openFile(target);
  });

  // The editor holds the last words for a moment before it saves them, and drops them when its page goes (`beforeunload`). This page hears that first.
  const leaving = () => void editorFrame.contentWindow.__moss_debug?.flushPendingSave?.();
  addEventListener('beforeunload', leaving);
  document.addEventListener('visibilitychange', () => { if (document.hidden) leaving(); });
  editorFrame.addEventListener('load', () => {
    const win = editorFrame.contentWindow;
    win.addEventListener('moss-demo-change', () => {
      const folder = win.__mossDemoFolder.texts();
      let edited = false;
      for (const f of Object.keys(texts)) if (isPage(f) && !(f in folder)) { delete texts[f]; edited = true; }
      for (const [f, t] of Object.entries(folder)) if (texts[f] !== t) { texts[f] = t; edited = true; }
      const open = new URLSearchParams(win.location.search).get('source')?.replace(/^\/vault\/[^/]+\//, '');
      // Preview shows the page of the file just opened; a rebuild keeps it where the reader is.
      if (open && open !== current) { current = open; if (isPage(open)) opened(open); }
      if (edited) changed();
      if (asked) setTimeout(sendAsked); // the editor records its open file just after this event
    });
    sendAsked();
    metrics.editorReady = true;
  }, { once: true });
  const lang = new URLSearchParams(location.search).get('lang');
  editorFrame.src = './editor.html?seed=parent' + (lang ? '&lang=' + encodeURIComponent(lang) : '');
}

main().catch((e) => {
  metrics.error = String(e && e.stack || e);
  say('stopped', words.stopped);
  wait({ kind: 'failed', folderName: FOLDER, detail: String(e) }, { again: () => location.reload() });
});
