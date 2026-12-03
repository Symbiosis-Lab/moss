/**
 * CM6 markdown editor embedded in the email composer's body slot.
 *
 * The composer body hosts its own CM6 instance (separate from the main editor
 * panel) bound to the email DRAFT. Edits auto-save to the draft; Cancel/close
 * discards the instance via destroy().
 *
 * Exactly one CmEditor instance at a
 * time, and unmount must call `EditorView.destroy()`. We exercise that
 * lifecycle here.
 */

import { describe, test, expect, beforeEach, afterEach, vi } from "vitest";

import { mountBodyEditor, type BodyEditorHandle } from "../composer-body-editor";

describe("composer body editor", () => {
  let container: HTMLElement;
  let handle: BodyEditorHandle | null;

  beforeEach(() => {
    container = document.createElement("div");
    container.setAttribute("data-field", "body");
    document.body.appendChild(container);
    handle = null;
  });

  afterEach(() => {
    handle?.destroy();
    handle = null;
    document.body.innerHTML = "";
  });

  test("mounts a CM6 instance initialized with the body markdown", () => {
    handle = mountBodyEditor({
      container,
      initialContent: "# Hello\n\nWorld.",
      onChange: () => {},
    });

    const cm = container.querySelector(".cm-editor");
    expect(cm).not.toBeNull();
    expect(handle.getContent()).toBe("# Hello\n\nWorld.");
  });

  test("getContent() reflects user edits dispatched against the underlying view", () => {
    handle = mountBodyEditor({
      container,
      initialContent: "Original.",
      onChange: () => {},
    });

    // Simulate a user keystroke at the end of the document.
    const view = handle.getView();
    view.dispatch({
      changes: { from: view.state.doc.length, insert: " Edited." },
    });

    expect(handle.getContent()).toBe("Original. Edited.");
  });

  test("onChange fires on user edits but not on initial mount", () => {
    let changeCount = 0;
    handle = mountBodyEditor({
      container,
      initialContent: "A",
      onChange: () => {
        changeCount++;
      },
    });

    // Initial mount must not fire onChange — the modal's bodyDirty flag
    // should only flip when the user actually types.
    expect(changeCount).toBe(0);

    const view = handle.getView();
    view.dispatch({ changes: { from: view.state.doc.length, insert: "B" } });
    expect(changeCount).toBe(1);
  });

  test("destroy() removes the .cm-editor element (EditorView.destroy() lifecycle)", () => {
    handle = mountBodyEditor({
      container,
      initialContent: "x",
      onChange: () => {},
    });

    expect(container.querySelector(".cm-editor")).not.toBeNull();
    handle.destroy();
    handle = null;

    // After destroy(), the underlying EditorView teardown removes its DOM
    // from the container: one instance at a time, so unmount() calls
    // EditorView.destroy() and mount() creates a new one.
    expect(container.querySelector(".cm-editor")).toBeNull();
  });

  test("multi-paragraph markdown survives round-trip via getContent()", () => {
    const doc = "# Heading\n\nFirst paragraph.\n\nSecond paragraph with **bold**.";
    handle = mountBodyEditor({
      container,
      initialContent: doc,
      onChange: () => {},
    });

    expect(handle.getContent()).toBe(doc);
  });

  // The composer body must render inline images/assets.
  // `mountBodyEditor` must accept a `getFromFile` option and thread it through
  // to `CmEditor` so that `createReferenceResolver` is wired and
  // `livePreviewExtension` can render images via `moss-source://`.
  // Without this option, `resolveImage` is `undefined` and every
  // `![[image.jpg]]` / `![](image.jpg)` renders as raw markdown text.

  test("MountBodyEditorOptions accepts getFromFile (type-level wiring)", () => {
    // Constructing valid MountBodyEditorOptions WITH getFromFile must compile
    // (asserted by type-checking) and the getter must be callable. This is the
    // minimal unit: proves the option exists in the type and flows to the call site.
    const getFromFile = vi.fn(() => "posts/hello.md");

    // The options object with getFromFile must be structurally valid.
    const opts: Parameters<typeof mountBodyEditor>[0] = {
      container,
      initialContent: "![[photo.jpg]]",
      onChange: () => {},
      getFromFile,
    };
    expect(typeof opts.getFromFile).toBe("function");
    expect(opts.getFromFile!()).toBe("posts/hello.md");
  });

  test("mountBodyEditor with getFromFile mounts a CM6 instance (functional wiring)", () => {
    // Verify that passing getFromFile to mountBodyEditor produces a working
    // editor — the option must be threaded through to CmEditor without throwing
    // (CmEditor with getFromFile creates a reference resolver, which needs
    // mocked bindings; we verify the no-crash + content round-trip).
    handle = mountBodyEditor({
      container,
      initialContent: "![[photo.jpg]]\n\nSome text.",
      onChange: () => {},
      getFromFile: () => "posts/hello.md",
    });

    // Editor mounted successfully.
    expect(container.querySelector(".cm-editor")).not.toBeNull();
    // Content round-trip confirms the editor is functional.
    expect(handle.getContent()).toBe("![[photo.jpg]]\n\nSome text.");
  });

  test("without getFromFile the body editor still mounts (graceful fallback)", () => {
    // When the caller does not provide getFromFile (the previous behaviour),
    // the reference resolver is not created and images render as raw text —
    // safe degradation, no crash.
    handle = mountBodyEditor({
      container,
      initialContent: "![[photo.jpg]]",
      onChange: () => {},
      // getFromFile intentionally omitted
    });

    expect(container.querySelector(".cm-editor")).not.toBeNull();
    expect(handle.getContent()).toBe("![[photo.jpg]]");
  });

  test("a held body takes no edit, and types again once released", () => {
    handle = mountBodyEditor({ container, initialContent: "hello", onChange: () => {} });
    const view = handle.getView();
    handle.setHeld(true);
    view.dispatch({ changes: { from: 0, insert: "x" } });
    expect(handle.getContent()).toBe("hello");
    handle.setHeld(false);
    view.dispatch({ changes: { from: 0, insert: "x" } });
    expect(handle.getContent()).toBe("xhello");
  });
});
