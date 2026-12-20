#!/usr/bin/env node
// A throwaway local Ghost 6 with seeded content, for trying and testing moss's
// Ghost import. It listens on 127.0.0.1 only, opens no window, and deletes its
// content when it stops.
//
//   node scripts/dev/ghost-test-site.mjs           run until Ctrl-C
//   node scripts/dev/ghost-test-site.mjs --check   start, verify the Admin API, stop
//   --admin-elsewhere   serve the admin from a second origin (http://localhost:<port>/),
//                       as Ghost(Pro) does for a custom domain; --check then also
//                       proves that the site's /ghost/ redirects there
//   --theme <zip|folder>   activate this theme after seeding (default: Ghost's Source)
//   --routes <file>        routes.yaml to upload (default: the theme's own, else Ghost's defaults)
//   --setting key=value    a theme setting, repeatable
//   --switch <zip|folder> [--url <site>]
//                       change the theme of a running instance (default http://127.0.0.1:2368/),
//                       then load the sample pages; exits non-zero if any fails
//
// Seeded, the same for every theme: site title, description, logo, icon, cover and
// accent colour; both menus; twelve posts (one featured, some without a picture,
// long and short titles) plus a draft; five tags (News stays unused); two authors;
// a page; a subscribers post and a paid post, each with a preview; one post holding
// every card Ghost's editor can write offline (the table card does not exist in the
// lexical editor); and two members, one with every newsletter off. Pictures are
// generated here, nothing is downloaded. Seeding again on a running instance
// replaces posts and pages and updates the rest; uploaded files are not reused.
// Ghost itself is installed once into a cache under the system temp folder
// (GHOST_TEST_CACHE overrides) and reused.
//
// Ghost 6 needs Node 22 or 24. The Node running this script is used when it
// fits; otherwise set GHOST_NODE to a Node binary that does, or install one
// with nvm. GHOST_TEST_PORT picks the port (default 2368, else any free one).
// The second author needs node:sqlite (Node 22.13 or later) to read the invite token.
//
// moss refuses loopback addresses; a debug build whose import engine reads
// MOSS_IMPORT_ALLOW_LOOPBACK accepts this one when that is set to 1.

import { spawn, spawnSync } from "node:child_process";
import { cpSync, createWriteStream, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir, homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

const GHOST_VERSION = process.env.GHOST_VERSION || "6.75.0";
const OWNER = { name: "Test Owner", email: "owner@example.com", password: "Wren-quartz-4417-lumen" };
const CHECK = process.argv.includes("--check");
const ADMIN_ELSEWHERE = process.argv.includes("--admin-elsewhere");

const say = (line) => process.stdout.write(`${line}\n`);
const fail = (message) => { process.stderr.write(`ghost-test-site: ${message}\n`); process.exit(1); };

/** A Node binary Ghost accepts: major 22 or 24. */
function ghostNode() {
  const fits = (version) => /^v?(22|24)\./.test(version);
  if (process.env.GHOST_NODE) return process.env.GHOST_NODE;
  if (fits(process.version)) return process.execPath;
  const nvm = join(process.env.NVM_DIR || join(homedir(), ".nvm"), "versions", "node");
  const found = existsSync(nvm) ? readdirSync(nvm).filter(fits).sort(byVersion).pop() : null;
  if (found) return join(nvm, found, "bin", "node");
  fail(`Ghost ${GHOST_VERSION} needs Node 22 or 24; this is ${process.version}. Set GHOST_NODE to one.`);
}

function byVersion(a, b) {
  const parts = (v) => v.replace(/^v/, "").split(".").map(Number);
  const [x, y] = [parts(a), parts(b)];
  return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
}

/** Ghost's npm package resolves its bundled components relative to itself,
 *  so it is unpacked and installed in its own directory, as Ghost-CLI does. */
function installGhost(node) {
  const root = join(process.env.GHOST_TEST_CACHE || join(tmpdir(), "moss-ghost-test-site"), GHOST_VERSION);
  const ghost = join(root, "ghost");
  const done = join(root, "installed");
  if (existsSync(done)) return ghost;
  say(`Installing Ghost ${GHOST_VERSION} (once) into ${root}`);
  rmSync(root, { recursive: true, force: true });
  mkdirSync(ghost, { recursive: true });
  const npm = join(dirname(node), "npm");
  const env = { ...process.env, PATH: `${dirname(node)}:${process.env.PATH}` };
  const run = (cmd, args, cwd) => {
    const result = spawnSync(cmd, args, { cwd, env, stdio: ["ignore", "ignore", "inherit"] });
    if (result.status !== 0) fail(`${cmd} ${args.join(" ")} failed`);
  };
  run(npm, ["pack", `ghost@${GHOST_VERSION}`, "--silent"], root);
  run("tar", ["-xzf", `ghost-${GHOST_VERSION}.tgz`, "-C", ghost, "--strip-components=1"], root);
  // Ghost's own tooling ignores the stale bookshelf/knex peer range.
  run(npm, ["install", "--omit=dev", "--legacy-peer-deps", "--no-audit", "--no-fund", "--loglevel=error"], ghost);
  writeFileSync(done, "");
  return ghost;
}

async function freePort(preferred) {
  const tryPort = (port) => new Promise((resolve) => {
    const server = createServer().once("error", () => resolve(null));
    server.listen(port, "127.0.0.1", () => {
      const { port: bound } = server.address();
      server.close(() => resolve(bound));
    });
  });
  return (await tryPort(preferred)) ?? (await tryPort(0));
}

function startGhost(node, ghost, port, content, admin) {
  cpSync(join(ghost, "content"), content, { recursive: true });
  const log = createWriteStream(join(content, "ghost.log"));
  const env = {
    ...process.env,
    NODE_ENV: "development",
    url: `http://127.0.0.1:${port}/`,
    ...(admin && { admin__url: admin.href }),
    server__host: "127.0.0.1",
    server__port: String(port),
    paths__contentPath: content,
    database__client: "better-sqlite3",
    database__connection__filename: join(content, "data", "ghost-test.db"),
    // Sign-in must not wait for an emailed code; nothing here sends mail.
    security__staffDeviceVerification: "false",
    mail__transport: "stub",
    logging__transports: '["stdout"]',
  };
  // Its own process group, so stopping it reaches every child it starts.
  const child = spawn(node, [join(ghost, "index.js")], { cwd: ghost, env, detached: true, stdio: ["ignore", "pipe", "pipe"] });
  child.stdout.pipe(log);
  child.stderr.pipe(log);
  return child;
}

/** Stop the Ghost this script started (by its process group), then delete its content. */
async function stop(child, content) {
  if (child.exitCode === null && child.signalCode === null) {
    const exited = new Promise((resolve) => child.once("exit", resolve));
    const signal = (name) => { try { process.kill(-child.pid, name); } catch { /* already gone */ } };
    signal("SIGTERM");
    const timer = setTimeout(() => signal("SIGKILL"), 10_000);
    await exited;
    clearTimeout(timer);
  }
  rmSync(content, { recursive: true, force: true });
}

/** Ghost's Admin API as its admin app calls it: same Origin, session cookie. */
function admin(base) {
  let cookie = "";
  return async function call(method, path, body) {
    const response = await fetch(new URL(`ghost/api/admin/${path}`, base), {
      method,
      headers: { Origin: base.origin, ...(!(body instanceof FormData) && { "Content-Type": "application/json" }), ...(cookie && { Cookie: cookie }) },
      body: body instanceof FormData ? body : body && JSON.stringify(body),
      redirect: "manual",
    });
    const session = response.headers.getSetCookie().find((c) => c.startsWith("ghost-admin-api-session="));
    if (session) cookie = session.split(";")[0];
    const text = await response.text();
    if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${text.slice(0, 300)}`);
    return response.headers.get("content-type")?.includes("json") ? JSON.parse(text) : null;
  };
}

async function waitForGhost(base, child, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) return false;
    try {
      if ((await fetch(new URL("ghost/api/admin/site/", base))).ok) return true;
    } catch { /* not listening yet */ }
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  return false;
}

// ---- generated pictures and sounds ------------------------------------------

function hsl(h, s, l) {
  const k = (n) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  return [0, 8, 4].map((n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1)))));
}

/** A gradient with a bright disc and a darker band: distinct per hue and shape. */
function picture(w, h, hue, shape = 0) {
  const [c1, c2] = [hsl(hue, 0.65, 0.62), hsl((hue + 50) % 360, 0.6, 0.32)];
  const angle = (shape * 47 + 20) * (Math.PI / 180);
  const disc = { x: 0.25 + 0.5 * ((shape * 0.37) % 1), y: 0.35 + 0.3 * ((shape * 0.61) % 1), r: 0.18 };
  const row = w * 3 + 1;
  const raw = Buffer.alloc(row * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const u = x / w, v = y / h;
      const t = Math.min(1, Math.max(0, 0.5 + (u - 0.5) * Math.cos(angle) + (v - 0.5) * Math.sin(angle)));
      const inDisc = Math.hypot((u - disc.x) * (w / h), v - disc.y) < disc.r;
      const band = Math.abs(v - 0.8) < 0.04;
      for (let c = 0; c < 3; c++) {
        let value = c1[c] + (c2[c] - c1[c]) * t;
        if (inDisc) value = value * 0.35 + 255 * 0.65;
        if (band) value *= 0.7;
        raw[y * row + 1 + x * 3 + c] = value;
      }
    }
  }
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc32(body), body.length + 4);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(w, 0);
  header.writeUInt32BE(h, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** One second of a 440 Hz tone as 8-bit mono WAV. */
function tone() {
  const rate = 8000;
  const samples = Buffer.alloc(rate, 128);
  for (let i = 0; i < rate; i++) samples[i] = 128 + Math.round(60 * Math.sin((2 * Math.PI * 440 * i) / rate));
  const header = Buffer.alloc(44);
  header.write("RIFF", 0);
  header.writeUInt32LE(36 + samples.length, 4);
  header.write("WAVEfmt ", 8);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(rate, 24);
  header.writeUInt32LE(rate, 28);
  header.writeUInt16LE(1, 32);
  header.writeUInt16LE(8, 34);
  header.write("data", 36);
  header.writeUInt32LE(samples.length, 40);
  return Buffer.concat([header, samples]);
}

/** A two-second test video, or null where ffmpeg is not installed. */
function clip(dir) {
  const out = join(dir, "clip.mp4");
  const run = spawnSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=15:duration=2",
    "-pix_fmt", "yuv420p", "-movflags", "+faststart", out], { stdio: "ignore" });
  return run.status === 0 ? readFileSync(out) : null;
}

// ---- Admin API helpers --------------------------------------------------------

async function upload(call, path, name, type, data, fields = {}, field = "file") {
  const form = new FormData();
  form.append(field, new Blob([data], { type }), name);
  for (const [key, value] of Object.entries(fields)) form.append(key, value);
  return call("POST", path, form);
}

/** Upload each generated picture once per run; returns { url, width, height }. */
function pictureStore(call) {
  const done = new Map();
  return async (name, width, height, hue, shape = 0) => {
    if (!done.has(name)) {
      const body = await upload(call, "images/upload/", `${name}.png`, "image/png", picture(width, height, hue, shape), { purpose: "image" });
      done.set(name, { url: body.images[0].url, width, height });
    }
    return done.get(name);
  };
}

async function upsertTag(call, tag) {
  const { tags } = await call("GET", `tags/slug/${tag.slug}/`).catch(() => ({ tags: [] }));
  return tags[0]
    ? (await call("PUT", `tags/${tags[0].id}/`, { tags: [{ ...tag }] })).tags[0]
    : (await call("POST", "tags/", { tags: [tag] })).tags[0];
}

/** Invite the second author and accept the invite from the token Ghost stores,
 *  since no mail is sent. Returns null when node:sqlite is missing. */
async function ensureAuthor(call, dbFile, author) {
  const find = async () => (await call("GET", "users/?limit=all")).users.find((u) => u.email === author.email);
  const known = await find();
  if (known) return known;
  const sqlite = await import("node:sqlite").catch(() => null);
  if (!sqlite) return null;
  const { roles } = await call("GET", "roles/?limit=all");
  await call("POST", "invites/", { invites: [{ email: author.email, role_id: roles.find((r) => r.name === "Author").id }] });
  const db = new sqlite.DatabaseSync(dbFile, { readOnly: true });
  const { token } = db.prepare("SELECT token FROM invites WHERE email = ?").get(author.email);
  db.close();
  await call("POST", "authentication/invitation/", { invitation: [{ token, email: author.email, name: author.name, password: OWNER.password }] });
  return find();
}

// ---- lexical documents --------------------------------------------------------

const text = (value, format = 0) => ({ type: "extended-text", version: 1, text: value, format, detail: 0, mode: "normal", style: "" });
const block = (type, children, extra = {}) => ({ type, version: 1, children, direction: "ltr", format: "", indent: 0, ...extra });
const p = (value) => block("paragraph", [text(value)]);
const h = (tag, value) => block("heading", [text(value)], { tag });
const link = (value, url) => ({ type: "link", version: 1, url, rel: "noopener", target: null, title: null, children: [text(value)], direction: "ltr", format: "", indent: 0 });
const list = (tag, items) => block("list", items.map((item, i) => block("listitem", [text(item)], { value: i + 1 })), { listType: tag === "ol" ? "number" : "bullet", start: 1, tag });
const card = (type, props = {}) => ({ type, version: 1, ...props });
const lexical = (children) => JSON.stringify({ root: { type: "root", version: 1, children, direction: "ltr", format: "", indent: 0 } });

const PROSE = [
  "The harbour clock ran four minutes slow for as long as anyone could remember, and the town had arranged itself around the difference.",
  "Nobody wrote the rules down. The baker opened at the second bell, the ferry waited for the third, and visitors learned to stand where the shade fell at noon.",
  "A map drawn from memory by three different residents disagreed about the position of every bridge, yet all three could cross the town blindfolded.",
  "What looked like carelessness was a kind of shared fluency: a way of leaving room for each other that never needed a sign.",
  "In the evenings the lamp-lighter walked the same loop, and the loop, over the years, became a street.",
  "Ask anyone how the market began and you will hear a different story each time, and each of them will be true enough to repeat.",
  "The library lent out more umbrellas than books, which the librarian considered a fair exchange and the council considered a line item.",
  "By the end of the season the small decisions had set like concrete, and the town had a character that no single person had chosen.",
];
const paragraphs = (count, from = 0) => Array.from({ length: count }, (_, i) => p(PROSE[(from + i) % PROSE.length]));
const WORDS = "A proof that the same words can be read at any size, in any measure, under any theme.";

/** The post that holds every card the lexical editor can write without the network. */
async function everyCardDocument({ pics, call, withVideo, clipData }) {
  const wide = await pics("card-wide", 1800, 800, 200, 3);
  const full = await pics("card-full", 2200, 900, 20, 5);
  const regular = await pics("card-regular", 1200, 800, 140, 2);
  const gallery = await Promise.all([[1, 280], [2, 330], [3, 30], [4, 90]].map(([n, hue]) => pics(`gallery-${n}`, n % 2 ? 900 : 1200, n % 2 ? 1200 : 800, hue, n)));
  const thumb = await pics("bookmark-thumb", 800, 420, 320, 4);
  const product = await pics("product", 800, 800, 60, 6);
  const headerBackground = await pics("header-background", 1800, 900, 250, 7);
  const image = (picture, cardWidth, caption) => card("image", { src: picture.url, width: picture.width, height: picture.height, alt: `${cardWidth} picture`, caption, cardWidth, title: "", href: "" });
  const sound = await upload(call, "media/upload/", "tone.wav", "audio/wav", tone());
  const file = await upload(call, "files/upload/", "field-notes.txt", "text/plain", Buffer.from("Field notes\n\nNothing here but a file.\n"));
  const video = withVideo && (await upload(call, "media/upload/", "clip.mp4", "video/mp4", clipData));
  const nodes = [
    h("h2", "Text"),
    p(WORDS),
    block("paragraph", [text("A paragraph with "), text("bold", 1), text(", "), text("italic", 2), text(" and "), link("a link", "https://example.com/"), text(".")]),
    list("ul", ["A bullet", "Another bullet"]),
    list("ol", ["A first step", "A second step"]),
    block("quote", [text("A quote in the standard style.")]),
    block("aside", [text("A quote in the pulled style.")]),
    card("horizontalrule"),
    h("h2", "Images"),
    image(regular, "regular", "A regular-width image with a caption"),
    image(wide, "wide", "A wide image"),
    image(full, "full", "A full-width image"),
    card("gallery", {
      images: gallery.map((g, i) => ({ row: Math.floor(i / 3), fileName: `gallery-${i + 1}.png`, src: g.url, width: g.width, height: g.height, alt: `Gallery ${i + 1}` })),
      caption: "A gallery of four pictures",
    }),
    h("h2", "Cards"),
    card("bookmark", { url: "https://example.com/article", metadata: { title: "An invented article", description: "A bookmark card with a thumbnail, shown without a network.", author: "Ines Calder", publisher: "Example Press", icon: thumb.url, thumbnail: thumb.url }, caption: "" }),
    card("callout", { calloutText: "A callout card, blue.", calloutEmoji: "💡", backgroundColor: "blue" }),
    card("callout", { calloutText: "A callout card, green.", calloutEmoji: "🌱", backgroundColor: "green" }),
    card("toggle", { heading: "A toggle card", content: "<p>The part that opens.</p>" }),
    card("button", { buttonText: "A button card", alignment: "center", buttonUrl: "https://example.com/" }),
    card("codeblock", { code: "const answer = 42;\nconsole.log(`the answer is ${answer}`);", language: "javascript", caption: "A code card" }),
    card("html", { html: "<p><strong>An HTML card</strong> with <em>raw</em> markup.</p>" }),
    card("markdown", { markdown: "A **markdown** card with a [link](https://example.com/)." }),
    card("product", { productImageSrc: product.url, productImageWidth: product.width, productImageHeight: product.height, productImageAlt: "A product", productTitle: "An invented product", productDescription: "<p>A product card with a rating and a button.</p>", productRatingEnabled: true, productStarRating: 4, productButtonEnabled: true, productButton: "Buy now", productUrl: "https://example.com/buy" }),
    card("header", { version: 2, size: "small", style: "image", layout: "full", header: "A header card", subheader: "With a subheading and a button", buttonEnabled: true, buttonText: "Read on", buttonUrl: "https://example.com/", backgroundImageSrc: headerBackground.url, backgroundImageWidth: headerBackground.width, backgroundImageHeight: headerBackground.height, alignment: "center", textColor: "#FFFFFF", backgroundColor: "#000000", buttonColor: "#ffffff", buttonTextColor: "#000000", accentColor: "#FF1A75", backgroundSize: "cover", swapped: false }),
    card("call-to-action", { layout: "minimal", textValue: "<p>A call to action card.</p>", showButton: true, buttonText: "Learn more", buttonUrl: "https://example.com/", hasSponsorLabel: true, backgroundColor: "grey" }),
    card("audio", { src: sound.media[0].url, title: "A tone", duration: 1, mimeType: "audio/wav", thumbnailSrc: "" }),
    ...(video ? [card("video", { src: video.media[0].url, fileName: "clip.mp4", mimeType: "video/mp4", width: 640, height: 360, duration: 2, thumbnailSrc: gallery[1].url, customThumbnailSrc: "", cardWidth: "regular", caption: "A video card", loop: false })] : []),
    card("file", { src: file.files[0].url, fileTitle: "A file card", fileCaption: "A small text file", fileName: "field-notes.txt", fileSize: 38 }),
    card("signup", { header: "A signup card", subheader: "Join the newsletter", disclaimer: "No spam, ever.", buttonText: "Subscribe", layout: "wide", backgroundColor: "#F0F0F0", buttonColor: "accent", buttonTextColor: "#FFFFFF", alignment: "left", successMessage: "Email sent! Check your inbox to complete your signup.", swapped: false, backgroundImageSrc: "", backgroundSize: "cover", textColor: "" }),
  ];
  return lexical(nodes);
}

// ---- the seed -----------------------------------------------------------------

const MEMBERS_LINE = "<!--members-only-->";
const SITE = {
  title: "Ghost Test Site",
  description: "An invented journal of small decisions, local weather and slow towns.",
  accent_color: "#d9480f",
  navigation: [{ label: "Home", url: "/" }, { label: "Essays", url: "/tag/essays/" }, { label: "Notes", url: "/tag/notes/" }, { label: "About", url: "/about/" }],
  secondary_navigation: [{ label: "Field guide", url: "/tag/field-guide/" }, { label: "Subscribe", url: "#/portal/signup" }],
};
const TAGS = [
  { name: "Essays", slug: "essays", description: "Longer pieces about how places become what they are.", hue: 20 },
  { name: "Notes", slug: "notes", description: "Short observations, written the same day.", hue: 160 },
  { name: "Field Guide", slug: "field-guide", description: "Practical guides to reading a town.", hue: 100 },
  { name: "Photography", slug: "photography", description: "Pictures and the stories around them.", hue: 280 },
  { name: "News", slug: "news", description: "Announcements. Nothing is filed here.", hue: 340 },
];
const AUTHORS = [
  { key: "owner", bio: "Writes about towns, clocks and the habits that hold them together.", hue: 30 },
  { key: "second", name: "Ines Calder", email: "ines@example.com", bio: "Photographer and walker. Counts bridges for a living.", hue: 210 },
];
const LONG_TITLE = "The slow accumulation of small decisions that eventually becomes the whole character of a town";

/** [slug, title, options]; pictures are [width, height, hue], absent for none. */
const POSTS = [
  ["a-public-post", "A public post", { tags: ["essays"], pic: [1600, 900, 25], author: 0, body: 2, excerpt: "Anyone can read this post." }],
  ["for-subscribers", "For subscribers", { tags: ["essays", "notes"], pic: [1200, 1200, 200], author: 1, visibility: "members", preview: 1, body: 3, excerpt: "The opening is public; the rest is for subscribers." }],
  ["for-paying-readers", "For paying readers", { tags: ["notes"], pic: [1000, 1500, 310], author: 0, visibility: "paid", preview: 1, body: 3, excerpt: "A preview for everyone, the rest for paying readers." }],
  ["every-editor-card", "Every editor card in one post", { tags: ["field-guide"], pic: [1920, 800, 260], author: 0, cards: true, excerpt: "Each card the editor can write, in one place, for checking a theme's styles." }],
  ["slow-accumulation", LONG_TITLE, { tags: ["essays"], pic: [1800, 1200, 345], author: 1, featured: true, body: 7, withHeadings: true, excerpt: "A long title and a long read, featured on the home page." }],
  ["tea", "Tea", { tags: ["notes"], author: 0, body: 1 }],
  ["bridges-counted", "Bridges, counted twice", { tags: ["field-guide", "photography"], pic: [1400, 1400, 190], author: 1, body: 4 }],
  ["morning-ferry", "The morning ferry and what it carries", { tags: ["essays", "photography"], pic: [2000, 800, 215], author: 1, body: 5, excerpt: "A panoramic picture and a short essay." }],
  ["no-picture-here", "A post without a picture, with a title long enough to wrap onto a second line", { tags: ["notes"], author: 0, body: 3 }],
  ["reading-a-street", "How to read a street", { tags: ["field-guide"], pic: [1200, 900, 85], author: 0, body: 5, withHeadings: true, excerpt: "Four things to look at before you look at the shops." }],
  ["lamps", "Lamps", { tags: ["photography"], pic: [900, 1350, 45], author: 1, body: 2, excerpt: "Portrait orientation." }],
  ["market-days", "Market days, a short history that never quite agrees with itself", { tags: ["essays", "notes"], pic: [1600, 1067, 120], author: 0, body: 6 }],
  ["an-unfinished-draft", "An unfinished draft", { status: "draft", body: 1 }],
];
const PAGES = [["about", "About", { pic: [1600, 700, 175], body: 4, excerpt: "About this site." }]];
const SAMPLE_PATHS = ["/", "/a-public-post/", "/every-editor-card/", "/tag/essays/", "/about/", "/for-subscribers/", "/for-paying-readers/", "/author/test/", "/author/ines/", "/tag/field-guide/"];
const PUBLISHED = POSTS.filter(([, , o]) => o.status !== "draft").length;

async function seed(call, { dbFile, tmp }) {
  const { setup } = await call("GET", "authentication/setup/");
  if (!setup[0].status) await call("POST", "authentication/setup/", { setup: [{ ...OWNER, blogTitle: SITE.title }] });
  await call("POST", "session/", { username: OWNER.email, password: OWNER.password });
  // Ghost's setup adds its own sample content; the seed is exactly what follows.
  for (const kind of ["posts", "pages"]) {
    const { [kind]: existing } = await call("GET", `${kind}/?filter=status:[published,draft,scheduled]&limit=all&fields=id`);
    for (const { id } of existing) await call("DELETE", `${kind}/${id}/`);
  }
  const pics = pictureStore(call);
  const clipData = clip(tmp);

  const [logo, icon, cover] = await Promise.all([pics("logo", 480, 160, 20, 1), pics("icon", 256, 256, 20, 2), pics("cover", 2000, 1000, 205, 3)]);
  await call("PUT", "settings/", { settings: [
    { key: "title", value: SITE.title },
    { key: "description", value: SITE.description },
    { key: "logo", value: logo.url },
    { key: "icon", value: icon.url },
    { key: "cover_image", value: cover.url },
    { key: "accent_color", value: SITE.accent_color },
    { key: "navigation", value: JSON.stringify(SITE.navigation) },
    { key: "secondary_navigation", value: JSON.stringify(SITE.secondary_navigation) },
  ] });

  const tags = {};
  for (const { hue, ...tag } of TAGS) tags[tag.slug] = await upsertTag(call, { ...tag, feature_image: (await pics(`tag-${tag.slug}`, 1400, 700, hue, 2)).url });

  const me = (await call("GET", "users/me/")).users[0];
  const second = await ensureAuthor(call, dbFile, AUTHORS[1]);
  await call("POST", "session/", { username: OWNER.email, password: OWNER.password });
  const people = [me, second];
  for (const [i, person] of people.entries()) {
    if (!person) continue;
    await call("PUT", `users/${person.id}/`, { users: [{ bio: AUTHORS[i].bio, location: "Harbour Town",
      profile_image: (await pics(`author-${i}`, 400, 400, AUTHORS[i].hue, i)).url,
      cover_image: (await pics(`author-cover-${i}`, 1600, 600, AUTHORS[i].hue + 30, 4 + i)).url }] });
  }

  const bodyOf = async (options, key) => {
    if (options.cards) return everyCardDocument({ pics, call, withVideo: Boolean(clipData), clipData });
    const nodes = [];
    for (let i = 0; i < (options.body ?? 1); i++) {
      if (options.withHeadings && i % 2 === 0) nodes.push(h("h2", `Part ${i / 2 + 1}`));
      nodes.push(...paragraphs(1, i));
      if (options.preview && i + 1 === options.preview) nodes.push(card("paywall"));
    }
    if (options.preview && options.preview >= options.body) nodes.push(card("paywall"), p("The part behind the line."));
    return lexical(nodes);
  };

  const now = Date.now();
  for (const [i, [slug, title, options]] of POSTS.entries()) {
    const pic = options.pic && (await pics(`post-${slug}`, ...options.pic));
    await call("POST", "posts/", { posts: [{
      title, slug, lexical: await bodyOf(options, slug),
      status: options.status ?? "published", visibility: options.visibility ?? "public",
      featured: Boolean(options.featured), custom_excerpt: options.excerpt,
      ...(pic && { feature_image: pic.url, feature_image_alt: `Picture for ${title}`, feature_image_caption: i % 3 === 0 ? "A caption under the picture" : undefined }),
      tags: (options.tags ?? []).map((t) => ({ id: tags[t].id })),
      authors: [{ id: (people[options.author] ?? me).id }],
      published_at: new Date(now - (i + 1) * 3 * 86_400_000).toISOString(),
    }] });
  }
  for (const [slug, title, options] of PAGES) {
    const pic = await pics(`page-${slug}`, ...options.pic);
    await call("POST", "pages/", { pages: [{ title, slug, lexical: await bodyOf(options), status: "published", feature_image: pic.url, custom_excerpt: options.excerpt }] });
  }
  for (const member of [{ email: "reader@example.com", name: "Subscribed Reader" }, { email: "quiet@example.com", name: "Quiet Reader", newsletters: [] }]) {
    const { members } = await call("GET", `members/?filter=email:'${member.email}'`);
    if (!members.length) await call("POST", "members/?send_email=false", { members: [member] });
  }
  return Boolean(clipData);
}

// ---- themes --------------------------------------------------------------------

/** A theme zip from a zip file or a folder; Ghost names the theme after the zip. */
function themeZip(path, tmp) {
  if (!existsSync(path)) fail(`no such theme: ${path}`);
  if (path.endsWith(".zip")) return path;
  const zip = join(tmp, `${basename(path)}.zip`);
  const run = spawnSync("zip", ["-rq", zip, ".", "-x", "node_modules/*", ".git/*"], { cwd: path, stdio: ["ignore", "ignore", "inherit"] });
  if (run.status !== 0) fail(`could not zip ${path}`);
  return zip;
}

const DEFAULT_ROUTES = `routes:\n\ncollections:\n  /:\n    permalink: /{slug}/\n    template: index\n\ntaxonomies:\n  tag: /tag/{slug}/\n  author: /author/{slug}/\n`;

/** Upload, activate, then give the theme its routes and settings. Routes are
 *  always replaced so the last theme's never leak into the next. */
async function applyTheme(call, { theme, routes, settings }, tmp) {
  const zip = themeZip(theme, tmp);
  const uploaded = await upload(call, "themes/upload/", basename(zip), "application/zip", readFileSync(zip));
  const name = uploaded.themes[0].name;
  await call("PUT", `themes/${name}/activate/`);
  const routesFile = routes ?? (zip === theme ? null : join(theme, "routes.yaml"));
  const yaml = routesFile && existsSync(routesFile) ? readFileSync(routesFile) : DEFAULT_ROUTES;
  await upload(call, "settings/routes/yaml/", "routes.yaml", "application/x-yaml", yaml, {}, "routes");
  if (settings.length) {
    await call("PUT", "custom_theme_settings/", { custom_theme_settings: settings.map(([key, value]) => ({ key, value })) });
  }
  return name;
}

/** Load the sample pages as a reader: each must answer 200 without Ghost's error page. */
async function smoke(base) {
  const problems = [];
  for (const path of SAMPLE_PATHS) {
    const response = await fetch(new URL(path, base));
    const body = await response.text();
    const broken = response.status !== 200 || /Template error|Missing helper|theme error|class="error-/i.test(body);
    say(`  ${broken ? "FAIL" : "ok  "} ${response.status} ${path}`);
    if (broken) problems.push(path);
  }
  return problems;
}

// ---- what --check verifies -----------------------------------------------------

/** The one unauthenticated look moss takes before a sign-in: the site's
 *  /ghost/ redirects once to the admin's /ghost/, which answers itself. */
async function verifyAdminRedirect(base, adminBase, expect) {
  const site = await fetch(new URL("ghost/", base), { redirect: "manual" });
  const location = site.headers.get("location");
  const target = location && new URL(location, base);
  expect(site.status >= 300 && site.status < 400 && target?.href === new URL("ghost/", adminBase).href,
    `the site's /ghost/ redirects to ${new URL("ghost/", adminBase).href} (got ${site.status} ${location})`);
  const admin = await fetch(target, { redirect: "manual" });
  expect(admin.status === 200, `the admin's /ghost/ answers without another redirect (got ${admin.status})`);
}

const expectation = (ok, what) => { if (!ok) throw new Error(`check failed: ${what}`); say(`  ok  ${what}`); };

/** What the desktop's sign-in fetches, checked against what was seeded. */
async function verify(call, withVideo) {
  const { posts } = await call("GET", "posts/?formats=html&filter=status:[published,draft]&limit=all");
  const byTitle = Object.fromEntries(posts.map((p) => [p.title, p]));
  const expect = expectation;
  expect(posts.length === POSTS.length, `${POSTS.length} posts (found ${posts.length})`);
  expect(posts.filter((p) => p.featured).length === 1, "one post is featured");
  expect(byTitle["A public post"]?.visibility === "public", "the public post is public");
  expect(byTitle["For subscribers"]?.visibility === "members" && byTitle["For subscribers"].html.includes(MEMBERS_LINE),
    "the subscribers post keeps its members-only line");
  expect(byTitle["For paying readers"]?.visibility === "paid" && byTitle["For paying readers"].html.includes(MEMBERS_LINE),
    "the paid post is paid and has a preview");
  expect(byTitle["An unfinished draft"]?.status === "draft", "the draft is a draft");
  expect(byTitle["For subscribers"].tags.length === 2, "tags are attached");
  const cards = byTitle["Every editor card in one post"]?.html ?? "";
  expect(cards.includes("<audio") && cards.includes("tone.wav"), "the audio card has a playable source");
  if (withVideo) expect(cards.includes("<video") && cards.includes("clip.mp4"), "the video card has a playable source");
  expect(cards.includes("kg-signup-card"), "the signup form is rendered");
  expect((cards.match(/class="kg-gallery-image"/g) ?? []).length === 4, "the gallery shows all four pictures");
  expect(cards.includes("An invented article") && cards.includes("bookmark-thumb"), "the bookmark has its title and thumbnail");
  const { tags } = await call("GET", "tags/?include=count.posts&limit=all");
  expect(tags.find((t) => t.slug === "news")?.count.posts === 0, "the News tag stays unused");
  expect(tags.length === TAGS.length, `${TAGS.length} tags (found ${tags.length})`);
  const { members } = await call("GET", "members/?include=newsletters,labels&limit=all");
  expect(members.length === 2, `2 members (found ${members.length})`);
  expect(members.some((m) => m.newsletters.length === 0) && members.some((m) => m.newsletters.length > 0),
    "one member has every newsletter off");
  const exported = await call("GET", "db/");
  expect(exported.db[0].data.posts.length >= PUBLISHED + 2, "the database export carries the posts and the page");
}

// ---- main ----------------------------------------------------------------------

const flag = (name) => { const i = process.argv.indexOf(name); return i < 0 ? null : process.argv[i + 1]; };
const flagAll = (name) => process.argv.flatMap((arg, i) => (arg === name ? [process.argv[i + 1]] : []));
const THEME = { theme: flag("--theme"), routes: flag("--routes"), settings: flagAll("--setting").map((s) => s.split(/=(.*)/s).slice(0, 2)) };

async function switchTheme() {
  const base = new URL(flag("--url") ?? "http://127.0.0.1:2368/");
  const tmp = mkdtempSync(join(tmpdir(), "ghost-test-theme-"));
  const call = admin(base);
  try {
    await call("POST", "session/", { username: OWNER.email, password: OWNER.password });
    say(`Activated ${await applyTheme(call, { ...THEME, theme: flag("--switch") }, tmp)}`);
    await call("DELETE", "session/");
    if ((await smoke(base)).length) process.exitCode = 1;
  } catch (error) {
    fail(error.message);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

async function main() {
  if (flag("--switch")) return switchTheme();
  const node = ghostNode();
  const ghost = installGhost(node);
  const port = await freePort(Number(process.env.GHOST_TEST_PORT || 2368));
  const content = mkdtempSync(join(tmpdir(), "ghost-test-content-"));
  const base = new URL(`http://127.0.0.1:${port}/`);
  const adminBase = ADMIN_ELSEWHERE ? new URL(`http://localhost:${port}/`) : base;
  const child = startGhost(node, ghost, port, content, ADMIN_ELSEWHERE && adminBase);
  let stopping = null;
  const cleanup = () => (stopping ??= stop(child, content));
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => { void cleanup().then(() => process.exit(0)); });
  try {
    say("Starting Ghost…");
    if (!(await waitForGhost(adminBase, child, 240_000))) {
      const log = existsSync(join(content, "ghost.log")) ? readFileSync(join(content, "ghost.log"), "utf8") : "";
      throw new Error(`Ghost did not start.\n${log.split("\n").slice(-30).join("\n")}`);
    }
    const call = admin(adminBase);
    const withVideo = await seed(call, { dbFile: join(content, "data", "ghost-test.db"), tmp: content });
    if (THEME.theme) say(`Activated ${await applyTheme(call, THEME, content)}`);
    if (CHECK) {
      if (ADMIN_ELSEWHERE) await verifyAdminRedirect(base, adminBase, expectation);
      await verify(call, withVideo);
      if ((await smoke(base)).length) throw new Error("a sample page failed to load");
      await cleanup();
      say("Ghost test site checked, stopped and deleted.");
      return;
    }
    await call("DELETE", "session/");
  } catch (error) {
    await cleanup();
    fail(error.message);
  }
  say("");
  say(`Site      ${base.href}`);
  say(`Sign in   ${new URL("ghost/", adminBase).href}`);
  say(`Email     ${OWNER.email}`);
  say(`Password  ${OWNER.password}`);
  say(`Stop      kill ${process.pid}   (or Ctrl-C)`);
  say("");
  say("Ctrl-C stops it and deletes its content.");
  child.once("exit", () => { if (!stopping) void cleanup().then(() => fail("Ghost stopped.")); });
}

await main();
