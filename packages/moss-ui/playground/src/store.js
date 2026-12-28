// The reader's folder in the browser's own storage. One worker owns it: sync access handles exist only in workers,
// and they work where Safari has no createWritable.
const FOLDER = 'folder', MARK = 'seeded'; // the mark sits beside the folder, so it is never one of its files
const root = navigator.storage.getDirectory();

async function dirOf(path, create) {
  const parts = path.split('/'), name = parts.pop();
  let dir = await (await root).getDirectoryHandle(FOLDER, { create });
  for (const p of parts) dir = await dir.getDirectoryHandle(p, { create });
  return [dir, name];
}

async function put(handle, text) {
  const h = await handle.createSyncAccessHandle();
  const bytes = new TextEncoder().encode(text);
  try {
    // Grown before any old byte is touched, so a full disk refuses with the old text whole; cut only once written, so never empty on the way.
    if (bytes.length > h.getSize()) h.truncate(bytes.length);
    if (h.write(bytes, { at: 0 }) !== bytes.length) throw new Error('the file was not written whole');
    h.truncate(bytes.length); h.flush();
  } finally { h.close(); }
}

async function write(path, text) {
  const [dir, name] = await dirOf(path, true);
  await put(await dir.getFileHandle(name, { create: true }), text);
}

async function remove(path) {
  const [dir, name] = await dirOf(path, false);
  await dir.removeEntry(name);
}

async function readAll(dir, rel = '', out = {}) {
  for await (const [name, h] of dir.entries()) {
    if (h.kind === 'directory') await readAll(h, rel + name + '/', out);
    else out[rel + name] = await (await h.getFile()).text();
  }
  return out;
}

const exists = (get) => get.then(() => true, (e) => { if (e.name === 'NotFoundError') return false; throw e; });

// The mark goes first and comes back last: a tab closed halfway leaves no mark, and the next visit seeds again.
async function seed(files) {
  const r = await root;
  if (await exists(r.getFileHandle(MARK))) await r.removeEntry(MARK);
  if (await exists(r.getDirectoryHandle(FOLDER))) await r.removeEntry(FOLDER, { recursive: true });
  for (const [f, t] of Object.entries(files)) await write(f, t);
  await put(await r.getFileHandle(MARK, { create: true }), '1');
  return files;
}

const answer = {
  async open(starter) {
    const r = await root;
    if (!(await exists(r.getFileHandle(MARK)))) return seed(starter);
    return readAll(await r.getDirectoryHandle(FOLDER));
  },
  seed,
  seeded: async () => exists((await root).getFileHandle(MARK)),
  async save({ written, removed }) {
    for (const [f, t] of Object.entries(written)) await write(f, t);
    for (const f of removed) await remove(f);
  },
};

// One call at a time, in the order sent: two saves never hold the same file.
let last = Promise.resolve();
onmessage = ({ data: { id, call, arg } }) => {
  last = last.then(() => answer[call](arg)).then((value) => postMessage({ id, value }), (e) => postMessage({ id, error: String(e) }));
};
