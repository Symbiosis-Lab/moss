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
//
// Seeded: a public post, a subscribers post with a members-only line, a paid
// post, a draft, a page, two tags, and two members (one with every newsletter
// off). Ghost itself is installed once into a cache under the system temp
// folder (GHOST_TEST_CACHE overrides) and reused.
//
// Ghost 6 needs Node 22 or 24. The Node running this script is used when it
// fits; otherwise set GHOST_NODE to a Node binary that does, or install one
// with nvm. GHOST_TEST_PORT picks the port (default 2368, else any free one).
//
// moss refuses loopback addresses; a debug build whose import engine reads
// MOSS_IMPORT_ALLOW_LOOPBACK accepts this one when that is set to 1.

import { spawn, spawnSync } from "node:child_process";
import { cpSync, createWriteStream, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir, homedir } from "node:os";
import { dirname, join } from "node:path";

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
      headers: { Origin: base.origin, "Content-Type": "application/json", ...(cookie && { Cookie: cookie }) },
      body: body && JSON.stringify(body),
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

const MEMBERS_LINE = "<!--members-only-->";

async function seed(call) {
  await call("POST", "authentication/setup/", { setup: [{ ...OWNER, blogTitle: "Ghost Test Site" }] });
  await call("POST", "session/", { username: OWNER.email, password: OWNER.password });
  // Ghost's setup adds its own sample content; the seed is exactly what follows.
  for (const kind of ["posts", "pages"]) {
    const { [kind]: existing } = await call("GET", `${kind}/?filter=status:[published,draft,scheduled]&limit=all&fields=id`);
    for (const { id } of existing) await call("DELETE", `${kind}/${id}/`);
  }
  const tags = { essays: { name: "Essays" }, notes: { name: "Notes" } };
  const posts = [
    { title: "A public post", html: "<p>Anyone can read this post.</p>", visibility: "public", tags: [tags.essays] },
    {
      title: "For subscribers",
      html: `<p>Everyone reads this opening.</p>${MEMBERS_LINE}<p>Only subscribers read this part.</p>`,
      visibility: "members",
      tags: [tags.essays, tags.notes],
    },
    { title: "For paying readers", html: "<p>Only paying readers read this post.</p>", visibility: "paid", tags: [tags.notes] },
    { title: "An unfinished draft", html: "<p>Not published yet.</p>", status: "draft" },
  ];
  for (const post of posts) {
    await call("POST", "posts/?source=html", { posts: [{ status: "published", ...post }] });
  }
  await call("POST", "pages/?source=html", { pages: [{ title: "About", html: "<p>About this site.</p>", status: "published" }] });
  await call("POST", "members/?send_email=false", { members: [{ email: "reader@example.com", name: "Subscribed Reader" }] });
  await call("POST", "members/?send_email=false", { members: [{ email: "quiet@example.com", name: "Quiet Reader", newsletters: [] }] });
}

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
async function verify(call) {
  const { posts } = await call("GET", "posts/?formats=html&filter=status:[published,draft]&limit=all");
  const byTitle = Object.fromEntries(posts.map((p) => [p.title, p]));
  const expect = expectation;
  expect(posts.length === 4, `4 posts (found ${posts.length})`);
  expect(byTitle["A public post"]?.visibility === "public", "the public post is public");
  expect(byTitle["For subscribers"]?.visibility === "members" && byTitle["For subscribers"].html.includes(MEMBERS_LINE),
    "the subscribers post keeps its members-only line");
  expect(byTitle["For paying readers"]?.visibility === "paid", "the paid post is paid");
  expect(byTitle["An unfinished draft"]?.status === "draft", "the draft is a draft");
  expect(byTitle["For subscribers"].tags.length === 2, "tags are attached");
  const { members } = await call("GET", "members/?include=newsletters,labels&limit=all");
  expect(members.length === 2, `2 members (found ${members.length})`);
  expect(members.some((m) => m.newsletters.length === 0) && members.some((m) => m.newsletters.length > 0),
    "one member has every newsletter off");
  const exported = await call("GET", "db/");
  expect(exported.db[0].data.posts.length >= 5, "the database export carries the posts and the page");
  await call("DELETE", "session/");
}

async function main() {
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
    await seed(call);
    if (CHECK) {
      if (ADMIN_ELSEWHERE) await verifyAdminRedirect(base, adminBase, expectation);
      await verify(call);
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
  say("");
  say("Ctrl-C stops it and deletes its content.");
  child.once("exit", () => { if (!stopping) void cleanup().then(() => fail("Ghost stopped.")); });
}

await main();
