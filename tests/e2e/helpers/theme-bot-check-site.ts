/**
 * The scratch sites the theme-bot-check gate builds: a theme whose only script
 * is `script.mjs`, with its own form inside a modal `<dialog>`, sending a post
 * that the host refuses with its bot check. One is served at a site's root and
 * one under a path. All content is invented. Served by
 * tests/render-gates/site/theme-bot-check.spec.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";

const SCRIPT = `
const dialog = document.createElement("dialog");
dialog.id = "sign-in";
dialog.innerHTML = \`<form data-state="idle"><input type="email" name="email" required aria-label="Email">
  <span class="moss-btn-slot"><button type="submit" class="moss-btn"><span class="moss-btn__label">Send</span><span class="moss-btn__spinner" aria-hidden="true"></span></button></span></form>\`;
document.body.append(dialog);
const form = dialog.querySelector("form");
const post = () => fetch("/api/start", { method: "POST", body: "{}" });
form.addEventListener("submit", async (e) => {
  e.preventDefault();
  form.dataset.state = "loading";
  let res = await post();
  if (res.status === 403) {
    const refused = await res.json();
    if (!(await mossTheme.botCheck(refused.captcha_url))) return (form.dataset.state = "idle");
    res = await post();
  }
  form.dataset.state = res.ok ? "success" : "error";
});
dialog.showModal();
`;

const site = (name: string, siteUrl: string): ScratchSiteSpec => ({
  name,
  siteUrl,
  files: { "index.md": "---\ntitle: Field Notes\n---\n\nNotes from the field.\n", ".moss/theme/script.mjs": SCRIPT },
});

export const THEME_BOT_CHECK_GATE = site("theme-bot-check-gate", "https://notes.test");
export const THEME_BOT_CHECK_MOUNTED_GATE = site("theme-bot-check-mounted-gate", "https://notes.test/field");
