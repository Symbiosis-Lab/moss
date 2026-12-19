/**
 * `--moss-hero-image` names the file the opening hero's picture loaded, and
 * only that picture's.
 */
import { beforeEach, describe, expect, test } from "vitest";
import { initHeroImage } from "../image-placeholder";

function hero(inner: string): HTMLImageElement | null {
  document.body.innerHTML = `<section class="moss-hero">${inner}</section><main></main>`;
  return document.querySelector("img");
}

function loaded(img: HTMLImageElement, src: string, complete: boolean) {
  Object.defineProperty(img, "currentSrc", { value: src, configurable: true });
  Object.defineProperty(img, "complete", { value: complete, configurable: true });
}

const prop = () => document.documentElement.style.getPropertyValue("--moss-hero-image");

describe("hero image property", () => {
  beforeEach(() => {
    document.documentElement.style.removeProperty("--moss-hero-image");
  });

  test("a hero already loaded sets the file it shows, quoted", () => {
    const img = hero('<img fetchpriority="high" src="/a/cover.webp">')!;
    loaded(img, 'http://x.test/a/cover.w800.webp?"q"', true);
    initHeroImage();
    expect(prop()).toBe('url("http://x.test/a/cover.w800.webp?\\"q\\"")');
  });

  test("a hero still loading sets it on load", () => {
    const img = hero('<img fetchpriority="high" src="/a/cover.webp">')!;
    loaded(img, "", false);
    initHeroImage();
    expect(prop()).toBe("");
    loaded(img, "http://x.test/a/cover.w1600.webp", true);
    img.dispatchEvent(new Event("load"));
    expect(prop()).toBe('url("http://x.test/a/cover.w1600.webp")');
  });

  test("a slideshow, a lazy picture or a hero inside the page sets nothing", () => {
    for (const html of [
      '<div class="moss-hero-slides"><div class="moss-hero-slide"><img fetchpriority="high"></div></div>',
      '<img loading="lazy">',
    ]) {
      const img = hero(html)!;
      loaded(img, "http://x.test/s.webp", true);
      initHeroImage();
      expect(prop()).toBe("");
    }
    document.body.innerHTML = '<main><section class="moss-hero"><img fetchpriority="high"></section></main>';
    loaded(document.querySelector("img")!, "http://x.test/m.webp", true);
    initHeroImage();
    expect(prop()).toBe("");
  });

  test("a preview patch that removes or swaps the hero follows it", () => {
    const img = hero('<img fetchpriority="high" src="/a/cover.webp">')!;
    loaded(img, "http://x.test/a/cover.w800.webp", true);
    initHeroImage();
    expect(prop()).toBe('url("http://x.test/a/cover.w800.webp")');

    document.body.innerHTML = "<main></main>";
    document.dispatchEvent(new Event("moss-morph-patched"));
    expect(prop()).toBe("");

    const next = hero('<img fetchpriority="high" src="/b/new.webp">')!;
    loaded(next, "http://x.test/b/new.w800.webp", true);
    document.dispatchEvent(new Event("moss-morph-patched"));
    expect(prop()).toBe('url("http://x.test/b/new.w800.webp")');
  });
});
