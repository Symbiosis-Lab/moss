---
title: Page properties reference
url: page-properties
uid: 83bb3585
order: 1
description: "Common page fields and event dates."
translationKey: docs-reference-page-settings
builds_on: ["[[The editor]]"]
---

Page properties let you choose a title, address and cover, or keep a page unpublished. This draft stays off the live site until you remove `draft: true` or set it to `false`.

Put the properties at the top of the Markdown file, between two lines of `---`.

```yaml
---
title: Studio visit
url: /visit/
date: 2026-10-20
cover: studio.jpg
draft: true
---
```

| Property | Use |
|---|---|
| `title` | Display a title different from the file name. |
| `url` | Choose the [[Folders and addresses|page address]]. |
| `date` | Set the publication date. |
| `cover` | Choose a picture for listings. |
| `draft` | Set to `true` to keep the page unpublished. |
| `translationKey` | Link translations of the same page. |

## Dates

### Events

A page with `start:` is an event. `date:` stays the day you posted it.

| Field | What it does |
|---|---|
| `start` | When it begins: `2026-11-01` for all day, or `2026-11-01 14:00` |
| `end` | When it ends. For all-day events, include the last day. |
| `timezone` | Where the times are, such as `Asia/Taipei` |
| `status` | `cancelled`, `postponed`, `moved-online` or `rescheduled` |
| `tickets` | The address for tickets or sign-up |
| `online` | The address to attend online |

Write the time as the clock reads where it happens (`14:00`, no offset), and name the zone in `timezone:`. moss warns when `end` comes before `start`.

See [[The editor#Title and settings|Page properties]] for the editor controls. Run `moss describe --json` for all fields.
