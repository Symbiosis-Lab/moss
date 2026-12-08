/**
 * Registry-client journey: catalog → install → runs → update → revoke.
 *
 * Every step drives the real app through the settings modal the user sees;
 * the only thing standing in for the world is the registry itself
 * (`helpers/registry-fixture.ts`), on the port the binary was built to look
 * at. What the plugin does is observed on disk: the installed manifest's
 * version, and the marker its process hook writes.
 */

import { After, Before, Given, Then, When } from "@wdio/cucumber-framework";
import { expect } from "@wdio/globals";
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";
import { showInPreview } from "../helpers/preview-switch";
import { PLUGIN_ID, RegistryFixture } from "../helpers/registry-fixture";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BASIC_SITE = path.resolve(__dirname, "../../fixtures/basic-site/input");
// A copy under target/ like every other test artifact: an install writes into
// the site's `.moss/plugins`, which must never land in the checked-in
// fixture. Wiped at the start of a run, never at its end — the app is still
// previewing and watching it when the scenario ends, and deleting a folder a
// live app has open manufactures failures in whichever spec runs next.
const SITE = path.resolve(__dirname, "../../../../../target/test-tmp/registry-e2e/site");
const SITE_TITLE = "Registry E2E Site";

let fixture: RegistryFixture | null = null;

const pluginDir = (id: string = PLUGIN_ID) => path.join(SITE, ".moss", "plugins", id);

function installedVersion(id: string = PLUGIN_ID): string | null {
  try {
    return JSON.parse(fs.readFileSync(path.join(pluginDir(id), "manifest.json"), "utf8")).version ?? null;
  } catch {
    return null;
  }
}

function markerVersion(): string | null {
  try {
    return fs.readFileSync(path.join(pluginDir(), "hook-executed.marker"), "utf8").match(/VERSION (\S+)/)?.[1] ?? null;
  } catch {
    return null;
  }
}

/**
 * Open the modal on `section` and wait for `ready` to be in the DOM. open()
 * is a no-op while the modal is already up, and most steps leave it up, so
 * every open here is a close-then-open.
 */
async function openSettings(section: string, ready: string, timeoutMsg: string): Promise<void> {
  await browser.execute((s) => {
    (window as any).mossSettingsModal.close();
    return (window as any).mossSettingsModal.open(s);
  }, section);
  await browser.waitUntil(
    () => browser.execute((sel) => !!document.querySelector(sel), ready),
    { timeout: 15000, timeoutMsg },
  );
}

async function openCatalog(): Promise<void> {
  await openSettings("channels", ".moss-plugin-catalog-list", "the channels catalog never rendered");
}

const tile = (id: string) => $(`.moss-plugin-catalog-item[data-plugin-id="${id}"]`);

Before({ tags: "@registry" }, async () => {
  fixture = new RegistryFixture();
  await fixture.start();
});

After({ tags: "@registry" }, async () => {
  await fixture?.stop();
  fixture = null;
});

// One definition serves both the `And` and the `When` in the feature: cucumber
// keeps a single registry for every keyword, and a second copy under `When`
// makes the step ambiguous, which wdio reports as pending and skips the rest.
Given("the registry fixture publishes {string} {word}", (id: string, version: string) => {
  fixture!.publish(version, id);
});

When("the registry fixture withdraws {string} {word} because {string}", (id: string, version: string, reason: string) => {
  if (id !== PLUGIN_ID) throw new Error(`the fixture only knows ${PLUGIN_ID}`);
  fixture!.revoke(version, reason);
});

Given("the registry scratch site is open in the preview", async () => {
  fs.rmSync(SITE, { recursive: true, force: true });
  fs.cpSync(BASIC_SITE, SITE, { recursive: true });
  fs.writeFileSync(path.join(SITE, "index.md"), `---\ntitle: ${SITE_TITLE}\n---\n\n# ${SITE_TITLE}\n`);
  await showInPreview(SITE, SITE_TITLE);
});

// Process hooks run on a folder's first build, not on an edit's rebuild, and
// an update deliberately runs none (plugin_install::update_plugin). So the
// updated code is first seen running when the site is next opened — which is
// what a person does — and the way to open it again is to leave and return.
When("the scratch site is opened again", async () => {
  await browser.execute(() => (window as any).mossSettingsModal.close());
  await showInPreview(BASIC_SITE, "Basic Site Homepage");
  await showInPreview(SITE, SITE_TITLE);
});

When("I open the channels catalog", async () => {
  // Opening the catalog re-fetches the registry off-thread and shows what was
  // cached; the fetch's result is on the NEXT open. So: open, wait until the
  // fixture has answered both documents since this step began, open again.
  const before = { ...fixture!.served };
  await openCatalog();
  await browser.waitUntil(
    async () => fixture!.served.index > before.index && fixture!.served.revoked > before.revoked,
    { timeout: 15000, timeoutMsg: "the app never re-read the fixture registry" },
  );
  await openCatalog();
});

const segment = (view: string) => `.moss-plugin-catalog-view[data-view="${view}"]`;
const TOOLS = segment("tools");

When("I show its {word}", async (view: string) => {
  await $(segment(view)).click();
  await $(`${segment(view)}[aria-selected="true"]`).waitForExist({ timeout: 10000, timeoutMsg: `the ${view} segment never opened` });
});

Then("the Tools segment offers an update", async () => {
  await $(`${TOOLS}[data-mark="offer"]`).waitForExist({ timeout: 10000, timeoutMsg: "the Tools segment shows no update offer" });
});

Then("the Tools segment says one was withdrawn because {string}", async (reason: string) => {
  await $(`${TOOLS}[data-mark="attention"]`).waitForExist({ timeout: 10000, timeoutMsg: "the Tools segment shows no withdrawal" });
  // The words are the segment's description, a hidden element beside it.
  const words = await $(TOOLS).getAttribute("aria-describedby");
  const said = words ? String(await $(`#${words}`).getProperty("textContent")) : "";
  if (!said.includes(reason)) throw new Error(`the Tools segment says: ${said}`);
});

Then("the catalog offers {string} from the registry", async (id: string) => {
  await tile(id).waitForExist({ timeout: 10000, timeoutMsg: `no tile for ${id}` });
  if (installedVersion(id) !== null) throw new Error("the plugin is already on disk before any install");
});

When("I click the {string} tile", async (id: string) => {
  await tile(id).click();
});

Then("{string} {word} is installed in the scratch site", async (id: string, version: string) => {
  await browser
    .waitUntil(() => installedVersion(id) === version, { timeout: 30000 })
    .catch(() => { throw new Error(`${id} ${version} is not on disk (found ${installedVersion(id)})`); });
});

// The marker is written by whichever version's code ran the hook last, so the
// same step pins that the install ran it, that the update did not, and that
// the reopened site ran the new one.
Then("the last process hook to run was {string} {word}", async (id: string, version: string) => {
  await browser
    .waitUntil(() => markerVersion() === version, { timeout: 30000 })
    .catch(() => { throw new Error(`the last process hook of ${id} was ${markerVersion()}, not ${version}`); });
});

Then("the {string} tile offers an update", async (id: string) => {
  await tile(id).waitForExist({ timeout: 10000 });
  // The offer is the amber lamp UNFILLED (shape "circle"); a refusal is the
  // same lamp filled ("dot"). Outline-versus-filled is the whole distinction.
  const offer = $(`.moss-plugin-catalog-item[data-plugin-id="${id}"] .channel-icon-badge--attention[data-shape="circle"]`);
  await offer.waitForExist({ timeout: 10000, timeoutMsg: "the tile shows no update offer" });
});

When("I take the update on the {string} settings page", async (id: string) => {
  const button = ".moss-settings-version-status ~ button.moss-link";
  await openSettings(id, button, "no update button on the plugin's settings page");
  await $(button).click();
});

Then(
  "the {string} tile says it was withdrawn because {string}",
  async (id: string, reason: string) => {
    await tile(id).waitForExist({ timeout: 10000 });
    await browser
      .waitUntil(async () => ((await tile(id).getAttribute("aria-label")) ?? "").includes(reason), { timeout: 10000 })
      .catch(async () => { throw new Error(`the tile says: ${await tile(id).getAttribute("aria-label")}`); });
  },
);

// ---- a plugin's site settings ------------------------------------------------

const SETTINGS_PLUGIN = "e2e-settings-plugin";
const CONFIG = () => path.join(SITE, ".moss", "config.toml");
const HAND_COMMENT = "# The offer, edited by hand or in the plugin's tab.";

Given("the scratch site's config offers a fixed-price service {string}", (id: string) => {
  fs.appendFileSync(
    CONFIG(),
    `\n${HAND_COMMENT}\n[services.${SETTINGS_PLUGIN}]\ncurrency = "usd"\n\n[services.${SETTINGS_PLUGIN}.services.${id}]\nname = "Intro call"\nminutes = 30\nprice = 0\n`,
  );
});

/**
 * The value written for `dotted` (relative to the plugin's table), however the
 * writer laid it out: `key = v` under the nearest table header, or one level
 * down inside an inline table (`hours = { min = 1, max = 4 }`).
 */
function written(dotted: string): string | null {
  const text = fs.readFileSync(CONFIG(), "utf8");
  const parts = dotted.split(".");
  const sections = new Map<string, string[]>();
  let current = "";
  for (const line of text.split("\n")) {
    const header = line.match(/^\[([^\]]+)\]\s*$/);
    if (header) current = header[1]!;
    else sections.set(current, [...(sections.get(current) ?? []), line.trim()]);
  }
  for (let k = parts.length - 1; k >= 0; k--) {
    const lines = sections.get([`services.${SETTINGS_PLUGIN}`, ...parts.slice(0, k)].join(".")) ?? [];
    const rest = parts.slice(k);
    if (rest.length === 1) {
      const hit = lines.find((l) => l.startsWith(`${rest[0]} = `));
      if (hit) return hit.slice(rest[0]!.length + 3).replace(/\s+#.*$/, "");
    } else if (rest.length === 2) {
      const inline = lines.find((l) => l.startsWith(`${rest[0]} = {`));
      const hit = inline?.match(new RegExp(`[{,]\\s*${rest[1]} = ([^,}]+)`));
      if (hit) return hit[1]!.trim();
    }
  }
  return null;
}

const entry = (id: string) => `[data-slot="site-settings"] [data-entry="services:${id}"]`;

When("I open the {string} settings page", async (id: string) => {
  // The files land before the app has taken the plugin in; a person opens the page from its rail row.
  await $(`.moss-settings-tabs-item[data-section-id="${id}"]:not(.hidden)`).waitForExist({
    timeout: 15000,
    timeoutMsg: `the ${id} page never got a row in the settings rail`,
  });
  await openSettings(id, `[data-slot="site-settings"]`, `the ${id} tab drew no site settings`);
});

When("I open the {string} service", async (id: string) => {
  await $(`${entry(id)} > .moss-disclosure__head`).click();
});

Then("the {string} service shows a price of {string}", async (id: string, shown: string) => {
  await expect($(`${entry(id)} [data-field="price"] input`)).toHaveValue(shown);
});

When("I set the {string} service's {string} to {string}", async (id: string, key: string, value: string) => {
  await browser.execute(
    (sel, v) => {
      const input = document.querySelector<HTMLInputElement>(sel)!;
      input.value = v;
      input.dispatchEvent(new Event("blur"));
    },
    `${entry(id)} [data-field="${key}"] input`,
    value,
  );
});

When("I switch the {string} service to {string}", async (id: string, kind: string) => {
  await browser.execute(
    (sel, v) => {
      const select = document.querySelector<HTMLSelectElement>(sel)!;
      select.value = v;
      select.dispatchEvent(new Event("change"));
    },
    `${entry(id)} [data-field="charge"] select`,
    kind,
  );
});

When("I add the service {string}", async (id: string) => {
  await browser.execute((newId) => {
    const add = document.querySelector('[data-slot="site-settings"] .moss-site-settings-add')!;
    add.querySelector<HTMLInputElement>("input")!.value = newId;
    add.querySelector<HTMLButtonElement>("button")!.click();
  }, id);
});

Then("the plugin's config reads {string} as {string}", async (dotted: string, value: string) => {
  await browser
    .waitUntil(() => written(dotted) === value, { timeout: 15000 })
    .catch(() => { throw new Error(`${dotted} is ${written(dotted)}, not ${value}`); });
});

Then("the plugin's config has no {string}", async (dotted: string) => {
  await browser
    .waitUntil(() => written(dotted) === null, { timeout: 15000 })
    .catch(() => { throw new Error(`${dotted} is still ${written(dotted)}`); });
});

Then("the scratch site's config keeps the comment written by hand", () => {
  if (!fs.readFileSync(CONFIG(), "utf8").includes(HAND_COMMENT)) throw new Error("the hand-written comment is gone");
});
