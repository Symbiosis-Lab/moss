# A cloud drive's conflict copy is held back, and you are asked

**Status:** Proposed

When two people edit the same page in a site folder kept on a cloud drive, the drive keeps both versions: the original, and a second file beside it. Today moss builds that second file as a page with its own address and card. When the page carries a `uid`, the copy can take the original's id: with `About.md` and `About (1).md` both declaring the same `uid` and the same `date`, `pick_uid_keeper` falls through to the smaller path, and `About (1).md` sorts before `About.md` (a space is byte 0x20, a dot 0x2E), so the copy kept the id and the original got a new one.

This proposal holds such a copy back from the site, keeps the original's id in every case, and asks the person what to do. A page honestly named `Chapter 2` is published as before.

## The names each drive gives a copy

| Drive | Copy of `About.md` | Kind |
|---|---|---|
| iCloud Drive | `About 2.md` | numbered |
| Google Drive | `About (1).md` | numbered |
| Dropbox | `About (conflicted copy 2026-12-03).md`, `About (Ana's conflicted copy 2026-12-03).md`; `About (1).md` for a name clash | marked; numbered |
| Nextcloud | `About (conflicted copy 2026-12-03 101010).md` | marked |
| Syncthing | `About.sync-conflict-20261203-101010-ABCDEFG.md` | marked |

OneDrive's `About-Laptop.md` stays out, as it does today: it can't be told from a real name.

These are the names `is_sync_copy_of` in `nested_roots.rs` already knows for moss's own files (`base N`, `base (…)`, `base.sync-conflict-…`). Today they are parsed in two places, and this change folds them into one parser, `sync_copy_base(name) -> Option<(&str, CopyKind)>`, beside `is_sync_copy_of`:

- `is_sync_copy_of(name, base)` becomes `sync_copy_base(name)` compared with `base`.
- `is_sync_copy` (which splits at the first space and misreads `My Book 2`) becomes `sync_copy_base(name).is_some()`.
- `canonical_of` in `vault/synced_siblings.rs`, a second parser that knows only `name N`, is deleted and calls `sync_copy_base`. That module's doc, which says the rule never applies to a person's pages, is rewritten to point here.

For a file, the stem is parsed: the name is split at its last `.`, and the mark is read from the end of the stem, so `About 2.md` gives `About` + `.md` and `About.sync-conflict-20261203-101010-ABCDEFG.md` gives `About`. `CopyKind::Marked` means the stem says conflict: `.sync-conflict-`, or a final parenthesis containing `conflict`. Everything else it recognises is `CopyKind::Numbered`.

## Telling a copy from an honest title

A page file is a copy only when **its original is beside it**: same folder, same extension, and a stem equal to the base `sync_copy_base` reads. `Chapter 2.md` with no `Chapter.md` is never a copy, which covers nearly every honest numbered title.

When the original is there:

1. **Marked:** a copy. The drive wrote "conflict" into the name.
2. **Numbered:** the two files' identity decides. A field is compared only when **both** files declare it:
   - `uid` declared in both: the same uid means a copy, and different uids mean an honest page. The uid decides, and the title isn't looked at.
   - Otherwise the declared title (front matter `title`, else the first `#` heading), declared in both: the same title means a copy, and different titles mean an honest page.
   - A conflict copy is the other person's version of the same page, so its body differs, but its uid and title come over with it.
3. **Numbered, and no field is declared by both:** moss can't tell. It holds the file back like a copy, and the question says it *may* be one. It never publishes a possible copy without asking, and the answer is one click (below).

`Chapter.md` titled "Prologue" beside `Chapter 2.md` titled "The road" is an honest page under rule 2, published with no question.

Only page files are judged. A copy of a picture or of a folder is out of scope: a picture copy has no address of its own unless a page links it, and folder copies are rare enough to wait for a report.

## Where the pass runs

`build/scan` reads no front matter, so the pass runs in `render/blocking.rs`, after the documents are parsed and before `assign_note_ids`. It is its own module beside `uid_dedup` and returns `Vec<HeldCopy>` (the copy's path, its original's path, and the kind). The parsed set is filtered by that list. There is no `None` in the parse closure and no new flag on `ParsedDocument`. The pass runs on every build, so editing the original's title so that it differs from the copy's brings the copy back as a page of its own. A test pins that.

## What held back means

The copy is out of the page set: no address, no card, no place in a list or feed, and no `uid` claimed. It stays on disk untouched, and moss never deletes or rewrites it on its own.

The original keeps its id in two independent ways:

- A held copy isn't in the page set, so it can't compete.
- `pick_uid_keeper` gains one rule **ahead of every other**, the publish record included: of two files declaring one `uid`, the one whose stem is a sync copy of the other's loses. Placed after the record, it would still keep the copy in the reported case, where the last publish recorded the copy as the uid's owner.

## What the copy's address and the moved uid anchor

When an earlier publish served the copy, holding it back now changes things that live outside the folder:

- **The copy's address** is no longer served. Today the publish gate would class that as `RemovalReason::Unexplained` and refuse the publish. A new `RemovalReason::HeldCopy` is classed as the person's own act, like `Withheld`, and the gate lets it pass. `removed_addresses` lists it with that reason.
- **The uid moves** from the copy's address back to the original's. `detect_renames` sees the same uid at a new address and writes a redirect from the copy's old address to the original's, so stored links reach the page they were pointing at.
- **Comment threads and syndicated copies** are keyed by the uid, so they follow it to the original. A syndicated post that links to the copy's address reaches the original through that redirect.

## What the person sees and can answer

One advisory per copy, `NeedsAction`, through the existing advisory channel (`advisory.rs`, strings in `infra/app_advisory.rs`):

> **About 2** is a second copy of **About**, left by your cloud drive after both were edited. It isn't on your site.
>
> [Publish it as its own page]

In case 3 the first sentence reads: "**About 2** may be a second copy of **About**, left by your cloud drive."

- **Clicking the item** opens the two files, the click every advisory item already has. The person can take what they want from the copy into the original and delete the copy themselves. With the copy gone, the advisory goes too.
- **Publish it as its own page** is the advisory's one action, an in-app operation. It writes a fresh `uid` into the copy's front matter with `edit_fields`, the way `deploy/landed.rs` stamps uids on publish. When the original declares no uid, it stamps the original's current one into it in the same step. Both files now declare different uids, so by rule 2 the copy is an honest page on the next build, on every computer the folder syncs to. No new front matter key is needed, and the same answer settles case 3.
- `AppOp::MoveFile` has no producer (only its enum entry, the generated type, and a no-op case in the app's dispatch). It is deleted, and the new operation takes its place.

The CLI prints the same words as a warning, and `moss build` stays green: a held copy is not an error.

## Tests

- One folder per drive's naming (iCloud Drive, Google Drive, Dropbox, Nextcloud), built from the reported case: `About.md` with `About 2.md`, `About (1).md` and two `(conflicted copy …)` files beside it, all with the original's `uid` and `date`. Each copy is held back, `About` keeps its `uid`, and one advisory names each copy. The test is red on the current code.
- Honest titles: `Chapter 2.md` alone, `Chapter 1.md` with `Chapter 2.md`, and `Chapter.md` with `Chapter 2.md` under different titles. All are published.
- Publishing a copy as its own page: after the answer, the copy is published under a new `uid`, and the original's is unchanged.
- Editing the original's title brings a title-matched copy back as a page.
- The reported case with a publish record that names the copy: the original gets the uid back, the copy's old address redirects to it, and the publish gate passes with `HeldCopy`.
- `sync_copy_base` on `About 2.md`, `My Book 2.md` and `About.sync-conflict-….md`, and the moss-file cases `is_sync_copy_of` covers today.
