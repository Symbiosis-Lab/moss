---
title: Forms
url: forms
uid: "e3ecbb2f"
weight: 18
description: "Sign-ups, enquiries, entries."
builds_on:
  - "[[Hosting]]"
  - "[[Page blocks]]"
goes_on_to:
  - "[[Your records]]"
---

A form is a list in your page: each item is a field, and readers' answers come back to your folder.

```markdown
:::form {#enquiry next=/thanks/ button="Ask"}
- Your name * {autocomplete=name}
- Email * {type=email}
- Session * {type=radio}
  - Portrait
  - Family
- Anything we should know {type=textarea}
:::
```

A `*` makes a field required. `{type=…}` sets what it takes: `text` (the default), `email`, `tel`, `textarea`, `select`, `radio`, `checkbox` or `date`, and a nested list gives the choices. `#enquiry` names the form, `next=` is the page readers land on after sending, and `button=` is the button's words. The guide for agents lists every option: run `moss guide`.

## With moss

On a site published with moss[^host], a form needs no setting. Entries arrive at moss and show in your site's **Forms** settings, and each publish copies them into your folder, one spreadsheet row per entry in `.moss/data/forms/enquiry.csv` (see [[Your records]]).

## Other providers

| Provider | Status | What it takes |
|---|---|---|
| moss | Built in | Nothing to set |
| Any form service | Any service | The address it takes entries at |

To send entries to another service, give its address. Each form posts to that address followed by `/` and the form's name:

```toml
[services.forms]
endpoint = "https://forms.example/f"
```

On a site on another host, a form shows only once an endpoint is set. `enabled = false` under `[services.forms]` turns every form off.

## Switching

Entries stay where they were sent. Those already in your folder stay there when you change the endpoint, and entries sent to another service stay with that service.

[^host]: From moss 0.15.30. Before that, every form needs an `endpoint`.
