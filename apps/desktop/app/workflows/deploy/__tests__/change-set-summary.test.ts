/**
 * formatChangeSetTooltip — the publish button's hover string. Must stay one
 * line (components/tooltip.ts writes it via textContent).
 */
import { describe, test, expect, afterEach } from "vitest";
import { formatChangeSetTooltip, formatUploadingTooltip, isNothingToPublish, uncountedRemovals } from "../change-set-summary";
import { setLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import type { CompositionCounts } from "../composition-ring";

afterEach(() => setLocale("en"));

function counts(overrides: Partial<CompositionCounts> = {}): CompositionCounts {
  return {
    classified: true,
    added: 0,
    edited: 0,
    deleted: 0,
    restyled: 0,
    flatUpload: 0,
    flatRemove: 0,
    assets: 0,
    removedAssets: 0,
    removedAddresses: 0,
    ...overrides,
  };
}

describe("formatChangeSetTooltip", () => {
  test("formats one line with the middot separator, omitting zeros", () => {
    const text = formatChangeSetTooltip(
      counts({ added: 3, edited: 1, deleted: 2, restyled: 412 }),
    );

    expect(text).toBe("3 added · 1 edited · 2 deleted · 412 restyled");
    expect(text.includes("\n")).toBe(false);

    // Omitting a zero term (deleted here) must not leave a stray separator.
    const partial = formatChangeSetTooltip(counts({ added: 3, edited: 1 }));
    expect(partial).toBe("3 added · 1 edited");
  });

  test('empty state reads "Nothing to publish"', () => {
    expect(formatChangeSetTooltip(counts())).toBe("Nothing to publish");
  });

  test("unclassified never emits a verb word", () => {
    const verbs = ["added", "edited", "deleted", "restyled"];

    const firstPublish = formatChangeSetTooltip(counts({ classified: false, flatUpload: 47 }));
    expect(firstPublish).toBe("First publish · 47 files");
    verbs.forEach((verb) => expect(firstPublish).not.toContain(verb));

    // Prior-generation phrasing must be equally verb-free.
    const priorGen = formatChangeSetTooltip(counts({ classified: false, flatUpload: 47 }), true);
    expect(priorGen).toBe("47 files to upload");
    verbs.forEach((verb) => expect(priorGen).not.toContain(verb));

    // Even the presence of nonzero verb counts alongside classified:false
    // must not leak a verb word — degraded mode ignores them entirely.
    const stalePartial = formatChangeSetTooltip(
      counts({ classified: false, flatUpload: 5, added: 9, edited: 9 }),
    );
    verbs.forEach((verb) => expect(stalePartial).not.toContain(verb));
  });

  test('"nothing is known" is not the same claim as "nothing will change"', () => {
    // Unclassified with no file count is an ABSENCE of data — no seal has
    // happened yet, from either "never published" or "published from another
    // machine" (this machine has no record either way). Rendering it as
    // "Nothing to publish" would state a fact we do not have.
    // With no counts to report, the tooltip says what the button will do
    // and where it will send the site.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 0 }), false, "moss hosting"),
    ).toBe("Publish new site to moss hosting");

    // The two causes are NOT the same sentence. Only one of them is a new
    // site; calling a year-old site "new" because this laptop has not seen it
    // would be false in the one direction the author cannot correct here.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 0 }), true, "moss hosting"),
    ).toBe("Publish to moss hosting");

    // A nonzero flatUpload means the server DID answer, so it takes the
    // ordinary degraded phrasing rather than the no-record sentence.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 3 }), false, "moss hosting"),
    ).not.toContain("Publish new site to");

    // A classified all-zero set genuinely IS the "nothing will change" claim
    // and keeps the words.
    expect(formatChangeSetTooltip(counts())).toBe("Nothing to publish");
  });

  test("the host is named from the chosen target, not hard-coded", () => {
    // The whole point of threading the name through: a site pointed at a
    // plugin host must not be told it is publishing to seta.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 0 }), false, "onionpress"),
    ).toBe("Publish new site to onionpress");

    // The name arrives from an async command, so it is briefly unknown. Drop
    // the clause instead of emitting a dangling "to " — or, worse, defaulting
    // to a host this site does not publish to.
    const bare = counts({ classified: false, flatUpload: 0 });
    expect(formatChangeSetTooltip(bare)).toBe("Publish new site");
    expect(formatChangeSetTooltip(bare, true)).toBe("Publish site");
  });

  test("degraded mode names removals instead of hiding them", () => {
    // Reporting only the uploads under-reports the publish. A prior-generation
    // publish that deletes pages must say so.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 47, flatRemove: 3 }), true),
    ).toBe("47 files to upload · 3 to remove");

    // No removals → no stray separator.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 47 }), true),
    ).toBe("47 files to upload");

    // A genuine first publish has nothing to remove, so that branch stays bare
    // even if the server somehow reported one.
    expect(
      formatChangeSetTooltip(counts({ classified: false, flatUpload: 47, flatRemove: 3 })),
    ).toBe("First publish · 47 files");
  });

  test("a degraded removal-only diff is not called an absent record", () => {
    // deploy.rs only builds a flat change set when need OR remove is
    // non-empty, so `upload 0 / remove N` means the server answered and the
    // answer was "delete these". The no-record sentence would be a false
    // claim, and it would be the only thing on the tooltip.
    const removalOnly = counts({ classified: false, flatUpload: 0, flatRemove: 3 });
    expect(formatChangeSetTooltip(removalOnly)).toBe("3 to remove");
    // Same answer with a prior generation — the removals are the whole change
    // either way, so the flag does not move it.
    expect(formatChangeSetTooltip(removalOnly, true)).toBe("3 to remove");
  });

  test("a change no page shows is named by its files", () => {
    expect(formatChangeSetTooltip(counts({ assets: 1 }))).toBe("1 file to upload");
    expect(formatChangeSetTooltip(counts({ assets: 2, removedAssets: 1 }))).toBe("2 files to upload · 1 to remove");
    // A page edit already says what publishing is for; the files it drags along stay out.
    expect(formatChangeSetTooltip(counts({ edited: 1, assets: 1847 }))).toBe("1 edited");
  });

  test("a removal-only publish is not reported as nothing to publish", () => {
    // No page changed, but orphaned outputs (a dropped image variant, a stale
    // OG card) still leave the site. Saying "Nothing to publish" here would be
    // wrong in the direction that makes the author skip the publish.
    expect(formatChangeSetTooltip(counts({ removedAssets: 3 }))).toBe("3 to remove");
    // Once a real verb is present, the assets stay out of the line — the ring
    // and the tooltip both refuse to let 1,847 variants bury one edit.
    expect(formatChangeSetTooltip(counts({ edited: 1, removedAssets: 1847 }))).toBe("1 edited");
  });

  test("a repeat publisher is never told this is their first publish", () => {
    // The bug this pins: hasPriorGeneration defaulted to false at the only
    // call site, so publishing from a second machine — where no local record
    // exists but the site has been live for months — claimed "First publish".
    const degraded = counts({ classified: false, flatUpload: 47 });
    expect(formatChangeSetTooltip(degraded, true)).not.toContain("First publish");
    expect(formatChangeSetTooltip(degraded, false)).toContain("First publish");
  });

  test("the file-count strings inflect, and the verbs deliberately do not", () => {
    // English "1 file" vs "3 files" is the one place a count changes the word,
    // which is why those two keys come in an _one / _many pair.
    expect(formatChangeSetTooltip(counts({ classified: false, flatUpload: 1 }))).toBe(
      "First publish · 1 file",
    );
    expect(formatChangeSetTooltip(counts({ classified: false, flatUpload: 1 }), true)).toBe(
      "1 file to upload",
    );

    // The verbs are bare past participles, so one form serves every count —
    // this is what lets the terms skip a plural engine entirely.
    expect(formatChangeSetTooltip(counts({ added: 1 }))).toBe("1 added");
    expect(formatChangeSetTooltip(counts({ added: 2 }))).toBe("2 added");
  });

  test("a locale may reorder the number and the verb", () => {
    // The reason each term is its own key rather than a "count + word" join:
    // Chinese puts the verb first and needs a measure word. A concatenation
    // could not produce this, and a single four-slot template could not drop
    // the zero terms.
    setLocale("zh-hans");
    expect(formatChangeSetTooltip(counts({ added: 3, deleted: 2 }))).toBe("新增 3 项 · 删除 2 项");
    expect(formatChangeSetTooltip(counts())).toBe("没有需要发布的内容");

    setLocale("zh-hant");
    expect(formatChangeSetTooltip(counts({ edited: 1 }))).toBe("修改 1 項");
  });
});

describe("formatUploadingTooltip — the same numbers, in the present tense", () => {
  test("a publish in flight says what is happening, not what is pending", () => {
    // The whole point: the button is DISABLED for the length of the ship, so
    // "54 files to upload" is inviting a click the user cannot make.
    expect(formatUploadingTooltip(counts({ classified: false, flatUpload: 54 }))).toBe(
      "54 files uploading",
    );
    expect(formatUploadingTooltip(counts({ classified: false, flatUpload: 1 }))).toBe(
      "1 file uploading",
    );
  });

  test("removals are named here too — reporting only uploads under-reports", () => {
    expect(
      formatUploadingTooltip(counts({ classified: false, flatUpload: 54, flatRemove: 3 })),
    ).toBe("54 files uploading · 3 removing");
  });

  test("a classified set has no file total, so the verb sum stands in", () => {
    // Classified counts are PAGES, not files. The sum is the right order of
    // magnitude and is the only number available; fabricating a file count
    // would be worse.
    expect(formatUploadingTooltip(counts({ added: 3, edited: 1, restyled: 412 }))).toBe(
      "416 files uploading",
    );
  });

  test("a deleted page is a removal, never an upload", () => {
    // Counting it as an upload would be wrong twice over: it inflates what is
    // going up AND hides the removal entirely.
    expect(formatUploadingTooltip(counts({ added: 2, deleted: 3 }))).toBe(
      "2 files uploading · 3 removing",
    );
    // Deletions alone: nothing is uploading, so the line is removal-only
    // rather than a fabricated "3 files uploading".
    expect(formatUploadingTooltip(counts({ deleted: 3 }))).toBe("3 removing");
  });

  test("with no number at all, say only that a publish is running", () => {
    // "0 files uploading" would be a claim, and a false one.
    expect(formatUploadingTooltip(counts())).toBe("Publishing…");
    expect(formatUploadingTooltip(counts({ removedAssets: 2 }))).toBe("2 removing");
    expect(formatUploadingTooltip(counts({ assets: 1 }))).toBe("1 file uploading");
  });

  test("the running publish's own numbers outrank the forecast", () => {
    // The change set is what we knew BEFORE the publish started — a forecast.
    // `deploy-progress` is the process reporting on itself, after the server
    // has diffed. When both are present the live one is simply truer.
    //
    // This is also what let the backend stop emitting a change set mid-publish
    // purely to carry these numbers: a read model about "what is left to
    // publish" was being used as a progress channel, and the counts it carried
    // were the pre-publish ones.
    expect(
      formatUploadingTooltip(counts({ classified: false, flatUpload: 54 }), {
        uploading: 12,
        removing: 3,
      }),
    ).toBe("12 files uploading · 3 removing");
  });

  test("a live stream with no forecast behind it still has a sentence", () => {
    // The no-local-record case: nothing was ever classified, so the only
    // numbers in the world are the ones coming off the wire.
    expect(formatUploadingTooltip(counts(), { uploading: 7, removing: 0 })).toBe(
      "7 files uploading",
    );
  });

  test("the in-flight line translates like every other one", () => {
    setLocale("zh-hans");
    expect(formatUploadingTooltip(counts({ classified: false, flatUpload: 54 }))).toBe(
      "正在上传 54 个文件",
    );
  });
});

/**
 * The website chip's whole rule rests on this predicate: the one correct
 * implementation of "hollow ring vs filled dot" in the tree.
 */
describe("isNothingToPublish", () => {
  test("an all-zero classified set is the only 'nothing to publish'", () => {
    expect(isNothingToPublish(counts())).toBe(true);
  });

  test("any pending verb keeps the ring", () => {
    for (const key of ["added", "edited", "deleted", "restyled"] as const) {
      expect(isNothingToPublish(counts({ [key]: 1 }))).toBe(false);
    }
  });

  test("a changed file with no page behind it counts", () => {
    expect(isNothingToPublish(counts({ assets: 1 }))).toBe(false);
  });

  test("assets leaving the site count, even when no page changed", () => {
    // A dropped image variant or an orphaned OG card is still a publish the
    // author needs — "nothing to publish" here would be false in the direction
    // that makes them skip it.
    expect(isNothingToPublish(counts({ removedAssets: 2 }))).toBe(false);
  });

  test("an unclassified set is never 'up to date'", () => {
    // With no local record there is nothing to compare against, so a filled
    // "already published" dot is a claim we have not earned. Not-knowing must
    // render as the ring.
    expect(isNothingToPublish(counts({ classified: false }))).toBe(false);
    expect(isNothingToPublish(counts({ classified: false, added: 3 }))).toBe(false);
  });

  test("it agrees with the tooltip beside it", () => {
    // Shared deliberately: a solid "up to date" dot next to a tooltip listing
    // edits is a worse lie than either alone.
    expect(formatChangeSetTooltip(counts(), true)).toContain("Nothing to publish");
    expect(isNothingToPublish(counts())).toBe(true);
  });
});

describe("formatChangeSetTooltip: public addresses that stop being served", () => {
  test("a classified set with page verbs names the removals beside them", () => {
    expect(formatChangeSetTooltip(counts({ added: 1, edited: 2, removedAddresses: 1 })))
      .toBe("1 added · 2 edited · 1 to remove");
  });

  test("the removal count replaces the older asset count when both exist", () => {
    expect(formatChangeSetTooltip(counts({ edited: 1, removedAssets: 9, removedAddresses: 2 })))
      .toBe("1 edited · 2 to remove");
  });

  test("a classified set with no page verb names them alone", () => {
    expect(formatChangeSetTooltip(counts({ removedAddresses: 3 }))).toBe("3 to remove");
  });

  test("an unclassified set with a prior publish names them after the uploads", () => {
    expect(formatChangeSetTooltip(counts({ classified: false, flatUpload: 4, removedAddresses: 1 }), true))
      .toBe("4 files to upload · 1 to remove");
  });

  test("an unclassified first publish names them after the file count", () => {
    expect(formatChangeSetTooltip(counts({ classified: false, flatUpload: 4, removedAddresses: 2 }), false))
      .toBe(`${formatChangeSetTooltip(counts({ classified: false, flatUpload: 4 }))} · 2 to remove`);
  });

  test("an unclassified set with nothing to upload still says it", () => {
    expect(formatChangeSetTooltip(counts({ classified: false, flatRemove: 7, removedAddresses: 2 })))
      .toBe("2 to remove");
  });

  test("Chinese reads the same clause", () => {
    setLocale("zh-hans");
    expect(formatChangeSetTooltip(counts({ added: 1, removedAddresses: 2 }))).toBe("新增 1 项 · 待删除 2 个");
  });

  test("with no removed address, today's rule is untouched", () => {
    expect(formatChangeSetTooltip(counts({ edited: 2, removedAssets: 1 }))).toBe("2 edited");
    expect(formatChangeSetTooltip(counts({ removedAssets: 1 }))).toBe("1 to remove");
    expect(formatChangeSetTooltip(counts({ classified: false, flatUpload: 4, flatRemove: 2 }), true))
      .toBe("4 files to upload · 2 to remove");
  });

  test("removed addresses alone are something to publish", () => {
    expect(isNothingToPublish(counts({ removedAddresses: 1 }))).toBe(false);
    expect(isNothingToPublish(counts())).toBe(true);
  });
});

describe("uncountedRemovals: each thing that goes offline is counted once", () => {
  const gone = (path: string, reason: "author_removed" | "unexplained", extra = {}) => ({ path, reason, ...extra });
  const deleted = (source_path: string) => ({ source_path, verb: "deleted" as const });

  test("a deleted page's own address is already the deleted verb", () => {
    expect(uncountedRemovals({
      pages: [deleted("old.md")],
      removed: [gone("old/index.html", "author_removed", { source: "old.md" })],
    })).toBe(0);
  });

  test("a page going offline is counted", () => {
    expect(uncountedRemovals({ pages: [], removed: [gone("essay/index.html", "unexplained")] })).toBe(1);
  });

  test("a deleted page and a page going offline count once each", () => {
    expect(uncountedRemovals({
      pages: [deleted("old.md")],
      removed: [gone("old/index.html", "author_removed", { source: "old.md" }), gone("essay/index.html", "unexplained")],
    })).toBe(1);
  });

  test("a moved page that still exists is counted, a source that is not deleted does not hide it", () => {
    expect(uncountedRemovals({
      pages: [{ source_path: "new.md", verb: "edited" as const }],
      removed: [gone("old/index.html", "unexplained", { moved_to: "new/index.html", source: "new.md" })],
    })).toBe(1);
  });
});
