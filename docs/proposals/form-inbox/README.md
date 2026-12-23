# Form entries arrive as pages in an inbox folder

- **Status** — The inbox and first-pull filing are implemented. The field selection below requires a reader and service that support typed records. The decision log and review actions are proposals.

## The problem

A request form's complete entries live in `.moss/data/forms/entries.jsonl`. People reviewing suggestions for a directory or a guide need a movable page that contains only what they intend to share. Keep the archive private even when the site source is shared.

Every system that collects contributions from strangers and publishes them after a check keeps the unchecked material unpublished, keeps the rejected material with a reason, and can say who accepted what. A folder of files does the first by itself and none of the others.

## The design

An eligible entry creates one page in the form's **inbox**. The build excludes this folder. A reviewer moves the page into a published collection after checking its contents. Two subfolders keep held and rejected entries separate.

```
Melder/                       the collection
  kreis-nord-jugendhaus.md
Eingang/                      inbox: never published
  2026-12-11-stadt-sued-beratung.md
  Zurückgestellt/             on hold
  Abgelehnt/                  rejected
```

### 1. Where the inbox is, and what declares it

The inbox is declared per form in `.moss/config.toml`:

```toml
[forms.melden]
inbox = "Eingang"
publish_fields = ["organisation", "description"]
key = ["organisation", "quelle"]  # optional: refuse a second entry with the same values
title = "organisation"            # optional: the field a page's file name comes from
```

The form itself stays in markdown (`:::form {#melden …}`); config carries only what the scanner must know before it reads any page. The scanner reads only what is declared: there is no implicit default, because a default would silently unpublish any existing folder that happens to carry the name, and a change of site language would republish the inbox. Instead, the first pull that files a page for a form with no `inbox` writes `[forms.<name>] inbox = "<Inbox in the site's language>"` (`Inbox`, `Eingang`, `收件箱`, …; `-2` if a folder of that name already exists, and the form name appended when the site has several request forms) and creates the folder in the same step, so the declaration and the folder appear together. The on-hold and rejected folders inside it get localized names the same way (`held = "…"`, `rejected = "…"`, written beside `inbox`).

**Not published, by folder.** The scanner already leaves out one kind of folder named in config: a map layer's `source` folder is read but never published (`LeftOut::LayerSource`, `source_edit/policy.rs`). The inbox gets the same treatment (`LeftOut::FormInbox`), but not by joining the layers' `declared_sources`: that list also feeds the published source copy, which adds every file of each declared folder (`emit/source_copy.rs`), so an inbox there would ship unchecked and rejected entries. A config-owned `unpublished_folders(root) -> Vec<(String, LeftOut)>` returns both kinds and replaces `declared_sources` at its three exclusion callers (the classifier, the scanner, the editor's page-source lookup); at the editor's lookup it only stops an inbox page answering a URL, and the editor still opens it by path; the source copy keeps the layers-only list. The first test written is that a source copy leaves out an inbox entry. No ignore file, no new rule kind. The scanner has no other folder-level exclusion: only dot-folders, `node_modules` and per-page `draft: true`, which does not cascade. A per-file `draft: true` is rejected as the gate because the curator would have to delete it after moving the file, and forgetting to is invisible.

The editor opens inbox pages like any other page, so a curator can correct a typo before publishing. A build warns, never fails, when a page outside the inbox links to a page inside it.

### 2. The page a form entry becomes

Only compatible clients enforce `publish_fields`. Older clients can still write unselected answers to pages during a pull or publish. Upgrade every client that pulls responses before relying on this setting, and review previously filed pages before moving them.

A form opts in with exact field IDs. The complete list must resolve uniquely against one valid form and the stored field names and types. An absent, empty or invalid selection and older records without types stay archive-only. Their sequence is consumed. An unreadable source or a failed write is retried. Editors can change a question label while keeping its ID. Reusing an ID for a different question of the same type cannot be detected and must be avoided.

- **Name** — Use the received date and a slug from the selected title ID, or selected key IDs when no title setting exists. Otherwise use `entry-<seq>`. Append a number on collision. Private keys still participate in duplicate detection.
- **Frontmatter** — Selected fields in selection order, quoted as YAML strings or a list of checkbox picks. The `entry` number links the file to the archived response.
- **Body** — Use the one selected long answer as the body. When several are selected they remain in frontmatter.
- **Private fields** — Never select email, telephone or generated Other text boxes. Newly added fields stay private until selected.
- **Visitor text** — Escape HTML and Markdown control characters before a visitor’s long answer enters the page.
- **Held entries:** an entry the form service held goes to the on-hold folder with `reason: "held by the spam check"`. The service marks an entry held without saying why, so every held entry carries the same reason; a person reads it and moves it on.
- **Filing and retries** — A pull validates the archive and reads the last processed sequence from `.moss/data/forms/filed`. Before creating a page it records the previous sequence, next sequence, staging ID and a fingerprint of the site and entry in `pending`. It writes the selected content privately, links the complete file into the inbox without replacing an existing page, removes the temporary name, writes `filed` and clears `pending`. A confirmed failure before linking permits retry. If a pull stops after linking and before recording the sequence, recovery requires checking the entry against file history. The lock protects local pulls only. This protocol covers process interruption and assumes one writer on a fully synced folder.

When a form later names a page template, the fields fill that template through the same code `moss new` uses; until then the rule above is the whole mapping.

### 3. The key: a second entry with the same values is refused

`key` names the fields that identify what an entry is about (a subject and a source link). On pull, an entry whose normalized key (trimmed, case-folded, a URL without its scheme, `www.` and trailing slash) equals any earlier entry's key of the same form gets no page. The comparison runs against the form's log, not the folder, so it holds wherever the earlier file was moved, renamed or deleted, and against rejected entries too: a rejected report sent again stays rejected until a person looks. The refused entry stays in the log unchanged (the log holds the service's records and moss never rewrites them); "same as" is derived by the same key rule whenever it is needed, and the Forms tab shows it as "Same as …" with a link to the earlier page.

### 4. Required fields

Already there: a trailing `*` on a field's label makes it required, and the form service refuses an entry that leaves it empty. A tracker's form writes `Quelle (Link) *`. Nothing to build; the guide's example gains a required source field.

### 5. Reasons and the decision log

- **Reason.** A page in the on-hold or rejected folder may carry `reason: "…"` in its frontmatter. The app's Hold and Reject actions ask for it in one line and move the file; a person moving files by hand may leave it out.
- **Log.** `.moss/data/forms/decisions.jsonl`, append-only: `{"entry": 12, "form": "melden", "to": "published" | "held" | "rejected" | "inbox", "path": "Reports/…md", "at": "<time>", "by": "<account>"}`. The app's Publish, Hold and Reject actions append it with `by` the signed-in account, at the moment of the press. A move made by hand in a file manager is appended by the app's folder watcher with `by: null` and `seen_at` instead of `at`; readers deduplicate on `(entry, to, path)`, since two machines on one synced folder may both see it. Builds and pulls write nothing to it: a build would name whoever's machine happened to notice the move, and every machine would append to one synced file.
- **Where an entry is now** is never read from the log: the Forms tab derives it from the pages that carry `entry:`. The log answers "who published this claim and when" and "did you ever see our report on X"; the folders answer "where is it".

The log is in `.moss/data/` beside the entries, because it names people and is a record, not content. It works without git, which most site folders do not have.

### 6. Visibility defaults

| Route | Default |
|---|---|
| A request form's entries | Private archive. Only selected answers can enter an unpublished inbox page. |
| A shared folder visitors write into directly | Out of scope here; it keeps its own rule (a folder that publishes itself when quiet). |

### 7. The Forms tab

The tab keeps its list of entries. Each entry shows where its page is (In inbox, Published, On hold, Rejected, Same as …, No page) with **Show in folder**, and **Publish**, **Hold** and **Reject** actions that move the file (Publish asks which folder the first time and writes it as `publish_to` in `[forms.<name>]`). These are moves of a file the curator can also do by hand; the tab holds no state of its own.

## What this deletes

- The per-form CSV view (`write_request_views`, `write_view`, `forms_view_path` in `vault/read_back.rs`, their tests, and the "one spreadsheet per form" line in the docs). The pages are the readable form of the entries; the log stays the record. A spreadsheet, when someone wants one, comes from an export in the Forms tab, written on request from the log.
- The planned "Add as a page" button and its seen/done state file (`<form>.state.json`) exist only in an earlier plan and a prototype that never landed; nothing to remove from the code. The inbox makes both unnecessary, since the page is written on arrival and its place is its state.

## Not in this proposal

- Telling the submitter on accept or reject.
- Corrections to an accepted entry (today a second entry; the key refuses it when the subject and source are the same).
- Two curators moving the same file at once on a synced folder: the log records both moves; the sync tool's conflict copy is the existing duplicate-file case.
