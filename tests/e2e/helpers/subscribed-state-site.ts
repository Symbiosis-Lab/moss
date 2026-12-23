/**
 * The scratch site the subscribed-state render gate builds: one page with a
 * `:::subscribe` block, and a site id, so the form is wired rather than
 * pending; and a page for a list, whose public version asks a person to sign in. All content is invented. Served by
 * tests/render-gates/site/subscribed-state.spec.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";

/** Only the members-only version of the list page says this. */
export const SIGNED_IN_WORDS = "The form for this year is below.";

export const SUBSCRIBED_STATE_GATE: ScratchSiteSpec = {
  name: "subscribed-state-gate",
  files: {
    ".moss/state.toml": `[deployment]
site_id = "field-notes"
deploy_method = "moss"
`,
    ".moss/lists/applicants.csv": "email\nreader@example.org\n",
    "apply.md": `---
title: Apply
access: applicants
---

Applications open in spring.

<!--members-only-->

${SIGNED_IN_WORDS}
`,
    "index.md": `---
title: Field Notes
---

Notes from the field, every other week.

Get the next one by email.

:::subscribe
:::
`,
  },
};
