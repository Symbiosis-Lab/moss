/**
 * Change-set tooltip text — the hover string for the publish button.
 *
 * MUST stay one line: components/tooltip.ts writes it via `textContent`, so a
 * `\n` renders as a plain space rather than a line break — a multi-line
 * string would be silently mangled, not rejected.
 *
 * ## Why one key per term instead of one template
 *
 * A term is dropped whenever its count is zero, so the four verbs appear in
 * 15 different combinations; a single template with four slots would have to
 * encode all of them. Per-term keys also let each locale choose its own word
 * order and measure word — English puts the number first ("3 added"), Chinese
 * puts the verb first and needs a classifier ("新增 3 项"). A "number + word"
 * concatenation could express neither.
 *
 * No plural engine is needed for the verbs: they are bare past participles
 * with no noun, so "1 added" and "3 added" share one form. The two file-count
 * strings DO inflect, so they branch at the call site over an explicit
 * `_one` / `_many` pair — the same convention the rest of the app uses.
 */
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import type { CompositionCounts } from "./composition-ring";

type VerbKey = "added" | "edited" | "deleted" | "restyled";

/** Verb order mirrors the ring's proportional split in composition-ring.ts. */
const VERB_KEYS: ReadonlyArray<VerbKey> = ["added", "edited", "deleted", "restyled"];

/** Separator is punctuation, not language — deliberately not a translated key. */
const SEPARATOR = " · ";

const filesToUpload = (count: number): string =>
  count === 1 ? t("changeset.upload_one") : t("changeset.upload_many", { count: String(count) });

/**
 * `hasPriorGeneration` distinguishes "never published from this machine"
 * from "published before, but nothing local to classify against" (degraded mode covers both first
 * publish AND publish-from-another-machine).
 * `CompositionCounts` (composition-ring.ts) carries no such flag today — it
 * only has the flat count — so callers that can tell the two apart pass it
 * explicitly; everyone else gets the honest "first publish" phrasing, which
 * is never wrong, only occasionally under-specific.
 */
export function formatChangeSetTooltip(
  c: CompositionCounts,
  hasPriorGeneration = false,
  targetName = "",
): string {
  // Public addresses that stop being served are named in every shape. An
  // address is a promise to links and subscriptions kept elsewhere, so a
  // count of them wins over the shape's older count of files (`flatRemove`,
  // `removedAssets`), which includes things no visitor ever stored.
  const remove = c.removedAddresses > 0
    ? t("changeset.remove_suffix", { count: String(c.removedAddresses) })
    : "";
  const withRemove = (head: string) => (remove ? `${head}${SEPARATOR}${remove}` : head);

  if (!c.classified) {
    // Third degraded shape: the server has never been
    // asked, so flatUpload is 0 rather than a real need-count. This covers
    // both "never published" and "published from another machine" — this
    // machine has no local record either way.
    //
    // There is nothing to count, so the tooltip says what the button will do
    // instead: publish, and where to. `hasPriorGeneration` picks the wording,
    // because only one of the two causes is a NEW site — calling a site that
    // has been live for a year "new" because this laptop has not seen it
    // would be false in the one direction the author cannot correct here.
    if (c.flatUpload === 0) {
      // ...unless the server did answer and the answer was removal-only.
      // `deploy.rs` reaches `change_set::flat` only when need OR remove is
      // non-empty, so `upload 0 / remove N` is a real shape: there IS a
      // record, and claiming there isn't would be false in the one direction
      // the author cannot correct from a tooltip.
      if (remove) return remove;
      if (c.flatRemove > 0) {
        return t("changeset.remove_suffix", { count: String(c.flatRemove) });
      }
      // The host's display name arrives from an async command, so it can be
      // absent for a moment. Drop the clause rather than guessing: naming the
      // wrong host would be a false claim about where the site is going.
      if (!targetName) {
        return hasPriorGeneration
          ? t("changeset.no_machine_record_published_bare")
          : t("changeset.no_machine_record_bare");
      }
      return hasPriorGeneration
        ? t("changeset.no_machine_record_published", { target: targetName })
        : t("changeset.no_machine_record", { target: targetName });
    }
    // Never fabricate a verb here. `flatUpload` is the server's own
    // need-count, not a guess about what changed and how.
    if (hasPriorGeneration) {
      const upload = filesToUpload(c.flatUpload);
      // Removals must be named. Reporting only the uploads under-reports what
      // publishing will do, and "fewer changes than there really are" is the
      // direction the author cannot correct from this surface.
      if (remove) return withRemove(upload);
      return c.flatRemove > 0
        ? `${upload}${SEPARATOR}${t("changeset.remove_suffix", { count: String(c.flatRemove) })}`
        : upload;
    }
    // A genuine first publish to this host has no files to remove, but the
    // address baseline can still be another target's record (a new host for a
    // site that was served elsewhere), so the clause shows when it has a count.
    return withRemove(c.flatUpload === 1
      ? t("changeset.first_one")
      : t("changeset.first_many", { count: String(c.flatUpload) }));
  }

  const terms = VERB_KEYS.filter((key) => c[key] > 0).map((key) =>
    t(`changeset.${key}`, { count: String(c[key]) }),
  );

  if (remove) return [...terms, remove].join(SEPARATOR);

  if (isNothingToPublish(c)) return t("changeset.nothing");

  // No page changed, but files did: a setting the site publishes, a replaced
  // picture, a dropped image variant.
  if (terms.length === 0) {
    if (c.assets > 0) terms.push(filesToUpload(c.assets));
    if (c.removedAssets > 0) terms.push(t("changeset.remove_suffix", { count: String(c.removedAssets) }));
  }

  return terms.join(SEPARATOR);
}

/**
 * How many pages going offline the "to remove" clause and its ring arc name:
 * those not already counted by a page verb. A page the author deleted is its
 * `deleted` verb; counting it again would show one deletion twice. Everything
 * else counts: a moved page with no redirect, a page no longer published.
 * The tooltip and the ring both read this one number.
 */
export function uncountedRemovals(cs: {
  removed: ReadonlyArray<{ source?: string | null; path: string }>;
  pages: ReadonlyArray<{ source_path: string; verb: string }>;
}): number {
  const deleted = new Set(cs.pages.filter((p) => p.verb === "deleted").map((p) => p.source_path));
  return cs.removed.filter((r) => !(r.source && deleted.has(r.source))).length;
}

/**
 * Would publishing right now do anything at all? Files no page maps to count:
 * the site's join setting, its forms and a replaced picture change nothing else.
 *
 * The exact condition under which `formatChangeSetTooltip` says "Nothing to
 * publish", pulled out so the website chip's lamp and the tooltip can never
 * disagree — a solid "already deployed" dot beside a tooltip listing edits is
 * a worse lie than either alone.
 *
 * Unclassified sets answer `false`: with no local record there is nothing to
 * compare against, so "already deployed" is a claim we have not earned.
 */
export function isNothingToPublish(c: CompositionCounts): boolean {
  if (!c.classified) return false;
  return VERB_KEYS.every((key) => c[key] === 0) && c.assets === 0 && c.removedAssets === 0 && c.removedAddresses === 0;
}

/**
 * A change set that claims nothing — the stand-in when the live stream is the
 * only thing we have to report from.
 */
export const EMPTY_COUNTS: CompositionCounts = {
  classified: false,
  added: 0,
  edited: 0,
  deleted: 0,
  restyled: 0,
  flatUpload: 0,
  flatRemove: 0,
  assets: 0,
  removedAssets: 0,
  removedAddresses: 0,
};

/** What the publish itself says it is doing, from `deploy-progress`. */
export interface UploadCounts {
  uploading: number;
  removing: number;
}

/**
 * The publish button's tooltip WHILE a publish is in flight — "54 files
 * uploading" rather than "54 files to upload".
 *
 * Same numbers, different tense, and the tense is the whole point: during the
 * ship the button is disabled and the counts describe work already underway.
 * The pending phrasing there reads as "click me to start", which is exactly
 * what the user can't do.
 *
 * The count is whichever the change set actually knows. A degraded set carries
 * the server's own need-count (`flatUpload`) — the truest number available, and
 * the one `deploy.rs` pushes mid-publish once the server has diffed. A
 * classified set has no file total at all (its verbs count PAGES), so the verb
 * sum stands in: it is the right order of magnitude and never claims a
 * precision it doesn't have. With neither, say only that a publish is running —
 * a fabricated "0 files uploading" would be worse than no number.
 *
 * `deleted` sums into the REMOVING side, not the uploading one. A deleted page
 * is a file leaving the site; counting it as an upload would overstate what is
 * going up and hide the removal entirely — wrong in both directions at once.
 */
export function formatUploadingTooltip(
  c: CompositionCounts,
  live?: UploadCounts | null,
): string {
  // The live stream wins outright when it is there. It is the publishing
  // process reporting on itself — the server has diffed, so `need`/`remove`
  // are the real numbers, and they arrive for EVERY publish rather than only
  // the ones with no local record. The change set is what we had before the
  // publish started, which is a forecast; this is the thing happening.
  const uploading = live
    ? live.uploading
    : c.flatUpload > 0
      ? c.flatUpload
      : c.added + c.edited + c.restyled + c.assets;
  const removing = live
    ? live.removing
    : c.flatRemove > 0
      ? c.flatRemove
      : c.deleted + c.removedAssets;

  if (uploading <= 0) {
    return removing > 0
      ? t("changeset.removing_suffix", { count: String(removing) })
      : t("changeset.publishing");
  }

  const head = uploading === 1
    ? t("changeset.uploading_one")
    : t("changeset.uploading_many", { count: String(uploading) });
  // Removals are named here for the same reason they are in the pending line:
  // reporting only uploads under-reports what the publish is doing.
  return removing > 0
    ? `${head}${SEPARATOR}${t("changeset.removing_suffix", { count: String(removing) })}`
    : head;
}
