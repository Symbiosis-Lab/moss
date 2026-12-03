/**
 * The scratch site the refused-submit render gate builds: one page for each kind
 * of form moss draws (a request form, a subscribe form with questions, the
 * one-line subscribe form, the comment form), wired to services that are never
 * reached. All content is invented. Served by tests/render-gates/site/refused-submit.spec.ts.
 */
import type { ScratchSiteSpec } from "./scratch-site";

export const REFUSED_SUBMIT_GATE: ScratchSiteSpec = {
  name: "refused-submit-gate",
  files: {
    ".moss/config.toml": `schema_version = 5

[site]
lang = "en"

[services.forms]
endpoint = "http://127.0.0.1:9/f"

[services.comments]
enabled = true
`,
    ".moss/state.toml": `[deployment]
site_id = "field-notes"
domain = "example.com"
deploy_method = "moss"
`,
    "index.md": `---
title: Ask
uid: "rsub0001"
---

:::form {#ask next=/received/ button="Ask for a date"}
- Your name * {autocomplete=name}
- Phone * {type=tel}
- Session * {type=radio}
  - Portrait
  - Family
- Anything we should know {type=textarea}
:::
`,
    "received.md": `---
title: Received
uid: "rsub0002"
---

Thanks.
`,
    "questions.md": `---
title: Letter
uid: "rsub0003"
---

:::subscribe {button="Subscribe"}
- Your name *
- Where did you hear about us *
  - [ ] A friend
  - [ ] A talk
:::
`,
    "one-line.md": `---
title: One line
uid: "rsub0004"
---

:::subscribe
:::
`,
    "notes/hello.md": `---
title: Hello
uid: "rsub0005"
date: 2026-01-01
---

Hello world.
`,
  },
};
