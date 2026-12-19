import { describe, expect, it, vi } from "vitest";
import { initSidenotes } from "../sidenotes";

// Scope: what jsdom can actually see, which is the DOM the script BUILDS —
// not where any of it lands, and which taps keep or close the sheet.
// Placement, the sticky sheet, the drag and the dock are engine questions,
// proven in
// tests/render-gates/site/footnote-target.spec.ts.
//
// The clone assertions cover the defects the earlier id-namespacing design
// actually shipped: a clone whose root id was never rewritten, and a
// back-link pointing at an id that existed nowhere.

/** The endnote markup `footnotes.rs` emits, for one note. */
function pageWithOneNote(): void {
  document.body.innerHTML = `
    <p>Body<sup class="moss-footnote-ref" id="fnref-1" tabindex="-1"><a href="#fn-1" role="doc-noteref">1</a></sup>.</p>
    <section class="moss-footnotes" role="doc-endnotes"><ol>
      <li id="fn-1" tabindex="-1"><a class="moss-footnote-number" href="#fnref-1" tabindex="-1" aria-hidden="true"></a><p>The note. <a class="moss-footnote-backref" href="#fnref-1">&#8617;</a></p></li>
    </ol></section>`;
}


describe("initSidenotes", () => {
  it("puts a copy of the note's text right after its marker, described from it", () => {
    pageWithOneNote();
    initSidenotes();

    const marker = document.getElementById("fnref-1")!;
    const aside = marker.nextElementSibling as HTMLElement;
    expect(aside.tagName).toBe("ASIDE");
    expect(aside.classList.contains("moss-sidenote")).toBe(true);
    expect(aside.textContent).toContain("The note.");
    expect(aside.querySelector(".moss-sidenote-number")?.textContent).toBe("1");
    // The design's marker-driven pairing: the note is the marker's
    // description, announced on focus; focus itself never moves.
    expect(marker.querySelector("a")!.getAttribute("aria-describedby")).toBe(
      aside.id,
    );
  });

  it("leaves no note id anywhere in the copy", () => {
    // A duplicate id breaks every `#fn-N` jump on the page — the navigation
    // the endnote section exists for. Asserted as "no fn ids at all" rather
    // than "no id equal to fn-1", because the failure that shipped was a
    // `querySelectorAll('[id]')` that could not match the element it was
    // called on. The aside's own generated id is fresh, so it collides with
    // nothing.
    pageWithOneNote();
    initSidenotes();

    const aside = document.querySelector<HTMLElement>(".moss-sidenote")!;
    expect(aside.querySelectorAll("[id]")).toHaveLength(0);
    expect(aside.id).toMatch(/^moss-sidenote-/);
    expect(document.querySelectorAll("#fn-1")).toHaveLength(1);
  });

  it("drops the return arrow and note number, which belong to the endnote list", () => {
    pageWithOneNote();
    initSidenotes();

    expect(
      document.querySelectorAll(".moss-sidenote .moss-footnote-backref"),
    ).toHaveLength(0);
    expect(
      document.querySelectorAll(".moss-sidenote .moss-footnote-number"),
    ).toHaveLength(0);
    expect(
      document.querySelectorAll(".moss-footnotes .moss-footnote-backref"),
    ).toHaveLength(1);
    expect(
      document.querySelectorAll(".moss-footnotes .moss-footnote-number"),
    ).toHaveLength(1);
  });

  it("ignores a marker whose note is not on the page", () => {
    document.body.innerHTML = `<p>Body<sup class="moss-footnote-ref" id="fnref-9"><a href="#fn-9">9</a></sup>.</p>`;
    initSidenotes();
    expect(document.querySelectorAll(".moss-sidenote")).toHaveLength(0);
  });

  it("carries no aria-hidden: which copy is accessible is CSS's call", () => {
    // Exactly one presentation of a note is rendered at a time — margin,
    // peek sheet, or the list — so exactly one is in the accessibility
    // tree. An aria-hidden here would leave the margin presentation with
    // no accessible note at all.
    pageWithOneNote();
    initSidenotes();
    expect(
      document.querySelector(".moss-sidenote")!.hasAttribute("aria-hidden"),
    ).toBe(false);
  });

  it("retires the endnote section only when every note was cloned", () => {
    // The class is the licence to hide the list at widths where the margin
    // shows, so it must assert what it claims: a note with no surviving
    // copy — here, one with no marker at all — keeps the section an
    // ordinary part of the page.
    pageWithOneNote();
    initSidenotes();
    expect(
      document
        .querySelector(".moss-footnotes")!
        .classList.contains("moss-footnotes-cloned"),
    ).toBe(true);

    document.body.innerHTML = `
      <p>Body<sup class="moss-footnote-ref" id="fnref-1"><a href="#fn-1">1</a></sup>.</p>
      <section class="moss-footnotes" role="doc-endnotes"><ol>
        <li id="fn-1" tabindex="-1"><p>Cited.</p></li>
        <li id="fn-2" tabindex="-1"><p>Never cited.</p></li>
      </ol></section>`;
    initSidenotes();
    expect(
      document
        .querySelector(".moss-footnotes")!
        .classList.contains("moss-footnotes-cloned"),
    ).toBe(false);
  });

  it("gives the section its sheet anatomy: heading, grabber, scroll wrapper", () => {
    // All JS-built (the pure renderer has no language for the heading), and
    // in FLOW from init — the docked list and the lifted sheet must be the
    // same pixels, so nothing may appear only on lift.
    pageWithOneNote();
    initSidenotes();
    const section = document.querySelector(".moss-footnotes")!;
    const title = section.querySelector(".moss-footnotes-title")!;
    expect(title.textContent).toBe("Notes");
    const scroller = section.querySelector(".moss-footnote-scroller")!;
    expect(scroller.contains(title)).toBe(true);
    expect(scroller.querySelector("ol")).not.toBeNull();
    const grab = section.querySelector("button.moss-footnote-grab")!;
    expect(grab.getAttribute("aria-label")).toBe("All notes");
  });

  it("gives every post's endnote section its own sheet, and lifts the one a marker cites", () => {
    // A stream listing draws several posts whole, each with its endnote
    // section and ids scoped by the post. Only the first section used to get
    // a sheet, and an arrival at a scoped id was never recognised.
    document.body.innerHTML = `
      <style>.moss-sidenote { display: none; }</style>
      <p>A<sup class="moss-footnote-ref" id="a-fnref-1"><a href="#a-fn-1">1</a></sup>.</p>
      <section class="moss-footnotes" role="doc-endnotes"><ol>
        <li id="a-fn-1" tabindex="-1"><p>First post's note.</p></li>
      </ol></section>
      <p>B<sup class="moss-footnote-ref" id="b-fnref-1"><a href="#b-fn-1">1</a></sup>.</p>
      <section class="moss-footnotes" role="doc-endnotes"><ol>
        <li id="b-fn-1" tabindex="-1"><p>Second post's note.</p></li>
      </ol></section>`;
    // Reduced motion: the sheet settles at once.
    vi.stubGlobal("matchMedia", () => ({ matches: true }));
    initSidenotes();
    const [first, second] = document.querySelectorAll(".moss-footnotes");
    for (const section of [first, second]) {
      expect(section.querySelector("button.moss-footnote-grab")).not.toBeNull();
    }

    document.querySelector<HTMLAnchorElement>('a[href="#b-fn-1"]')!.click();
    expect(second.classList.contains("moss-footnotes-lifted")).toBe(true);
    expect(first.classList.contains("moss-footnotes-lifted")).toBe(false);

    document.querySelector<HTMLAnchorElement>('a[href="#a-fn-1"]')!.click();
    expect(first.classList.contains("moss-footnotes-lifted")).toBe(true);
    expect(second.classList.contains("moss-footnotes-lifted")).toBe(false);
    vi.unstubAllGlobals();
  });

  it("does not lengthen the page when the lift's first frame started before the tap", () => {
    pageWithOneNote();
    document.body.insertAdjacentHTML("afterbegin", "<style>.moss-sidenote { display: none; }</style>");
    vi.stubGlobal("matchMedia", () => ({ matches: false }));
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    initSidenotes();
    const slot = document.querySelector<HTMLElement>(".moss-footnote-slot")!;

    document.querySelector<HTMLAnchorElement>('a[href="#fn-1"]')!.click();
    const atLift = parseFloat(slot.style.height);
    expect(frames).not.toHaveLength(0);
    frames[frames.length - 1](performance.now() - 200);
    expect(parseFloat(slot.style.height)).toBeLessThanOrEqual(atLift);
    vi.unstubAllGlobals();
  });

  it("lands an arrival at a post's scoped, percent-encoded note id on that post's sheet", () => {
    document.body.innerHTML = `
      <style>.moss-sidenote { display: none; }</style>
      <p>A<sup class="moss-footnote-ref" id="a-fnref-1"><a href="#a-fn-1">1</a></sup>.</p>
      <section class="moss-footnotes" role="doc-endnotes"><ol>
        <li id="a-fn-1" tabindex="-1"><p>First post's note.</p></li>
      </ol></section>
      <p>B<sup class="moss-footnote-ref" id="b-fnref-1"><a href="#b-fn-1">1</a></sup>.</p>
      <section class="moss-footnotes" role="doc-endnotes"><ol>
        <li id="b-fn-1" tabindex="-1"><p>Second post's note.</p></li>
      </ol></section>`;
    vi.stubGlobal("matchMedia", () => ({ matches: true }));
    location.hash = "#b-fn-%31";
    initSidenotes();
    const [first, second] = document.querySelectorAll(".moss-footnotes");
    expect(second.classList.contains("moss-footnotes-lifted")).toBe(true);
    expect(first.classList.contains("moss-footnotes-lifted")).toBe(false);
    location.hash = "";
    vi.unstubAllGlobals();
  });

  it("keeps the sheet up when a note's return arrow is tapped, and closes it on a tap outside", () => {
    document.body.innerHTML = `
      <style>.moss-sidenote { display: none; }</style>
      <p id="text">One<sup class="moss-footnote-ref" id="fnref-1" tabindex="-1"><a href="#fn-1">1</a></sup>,
        two<sup class="moss-footnote-ref" id="fnref-2" tabindex="-1"><a href="#fn-2">2</a></sup>.</p>
      <section class="moss-footnotes" role="doc-endnotes"><ol>
        <li id="fn-1" tabindex="-1"><p>First. <a class="moss-footnote-backref" href="#fnref-1">&#8617;</a></p></li>
        <li id="fn-2" tabindex="-1"><p>Second. <a class="moss-footnote-backref" href="#fnref-2">&#8617;</a></p></li>
      </ol></section>`;
    vi.stubGlobal("matchMedia", () => ({ matches: true }));
    // jsdom has no layout, so the travel is the call itself.
    const scrolledTo: Element[] = [];
    let marginAtScroll = "";
    Element.prototype.scrollIntoView = function (this: HTMLElement) {
      scrolledTo.push(this);
      marginAtScroll = this.style.scrollMarginBottom;
    };
    initSidenotes();
    const section = document.querySelector(".moss-footnotes")!;
    const lifted = () => section.classList.contains("moss-footnotes-lifted");

    document.querySelector<HTMLAnchorElement>('a[href="#fn-1"]')!.click();
    section.querySelector<HTMLAnchorElement>('a[href="#fnref-2"]')!.click();
    expect(lifted()).toBe(true);
    const mark = document.getElementById("fnref-2")!;
    expect(scrolledTo).toEqual([mark]);
    // The sheet's height (jsdom: the 16px the peek adds to an unmeasured
    // note) is held off the scroll, and only for the scroll.
    expect(marginAtScroll).toBe("16px");
    expect(mark.style.scrollMarginBottom).toBe("");

    // Closing hands focus to the marker the reader travelled to, not the one
    // that opened the sheet.
    document.getElementById("text")!.click();
    expect(lifted()).toBe(false);
    expect(document.activeElement?.id).toBe("fnref-2");

    delete (Element.prototype as Partial<Element>).scrollIntoView;
    vi.unstubAllGlobals();
  });
});
