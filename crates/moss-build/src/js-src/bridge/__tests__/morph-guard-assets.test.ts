import { describe, it, expect } from "vitest";
import { isInertScript, activeAuthorScriptKeys, carryCacheBusts, swapStylesheet } from "../morph-guard";

const parse = (html: string) => new DOMParser().parseFromString(html, "text/html");

describe("isInertScript", () => {
  it.each([
    ["nothing", ""],
    ["whitespace", " \n\t "],
    ["a line comment", "// no map\n"],
    ["a block comment", "/* 此站目前不需要額外的首頁地圖互動。 */\n"],
    ["a comment cut off at the end", "/* never closed"],
  ])("%s runs nothing", (_, source) => expect(isInertScript(source)).toBe(true));

  it.each([
    ["a statement", "run();"],
    ["code after a comment", "/* c */ run();"],
    ["a string that looks like a comment, then code", 'var a = "/*"; run(); /* x */'],
    ["a division", "a / b"],
    ["code after a comment ended by a carriage return", "// c\rrun();"],
    ["code after a comment ended by a line separator", "// c\u2028run();"],
  ])("%s runs something", (_, source) => expect(isInertScript(source)).toBe(false));
});

describe("activeAuthorScriptKeys", () => {
  const page = parse('<head><script src="/_moss/theme/script.1.js"></script><script src="/site.js"></script><script src="/_moss/js/theme.2.js"></script></head>');

  it("leaves out a script that is only a comment, and moss's own", async () => {
    const read = async (src: string) => (src === "/site.js" ? "draw();" : "/* nothing */");
    expect(await activeAuthorScriptKeys(page, read)).toEqual(["src:/site.js"]);
  });

  it("counts a script it cannot read", async () => {
    expect(await activeAuthorScriptKeys(page, async () => { throw new Error("offline"); })).toEqual(["src:/_moss/theme/script.1.js", "src:/site.js"]);
  });
});

describe("carryCacheBusts", () => {
  it("keeps the stamp of a picture that did not change, and takes the new address of one that did", () => {
    const live = parse('<body><img src="/a.png?_t=5" srcset="/a.w8.webp?_t=5 8w"><img src="/b.png"></body>');
    const next = parse('<body><img src="/a.png" srcset="/a.w8.webp 8w"><img src="/c.png"></body>');
    carryCacheBusts(live, next);
    const imgs = next.querySelectorAll("img");
    expect(imgs[0].getAttribute("src")).toBe("/a.png?_t=5");
    expect(imgs[0].getAttribute("srcset")).toBe("/a.w8.webp?_t=5 8w");
    expect(imgs[1].getAttribute("src")).toBe("/c.png");
  });

  it("keeps a swapped stylesheet's stamp", () => {
    const live = parse('<head><link rel="stylesheet" href="/s.css?_t=9"></head>');
    const next = parse('<head><link rel="stylesheet" href="/s.css"></head>');
    carryCacheBusts(live, next);
    expect(next.querySelector("link")!.getAttribute("href")).toBe("/s.css?_t=9");
  });
});

describe("swapStylesheet", () => {
  it("preserves literal import names", () => {
    const root = document.createElement("div");
    const local = document.createElement("style");
    local.textContent = '@import "/theme/$$.css";';
    root.append(local);
    expect(swapStylesheet("/theme/$$.css", 7, root)).toBe(1);
    expect(root.lastElementChild?.textContent).toBe('@import "/theme/$$.css?_t=7";');
  });

  it("adds the stamped sheet beside the old one and drops the old once the new has loaded", () => {
    document.head.innerHTML = '<link rel="stylesheet" href="/theme/s.css"><link rel="stylesheet" href="/other.css">';
    expect(swapStylesheet("/theme/s.css", 7)).toBe(1);
    const links = Array.from(document.head.querySelectorAll("link"));
    expect(links.map((l) => l.getAttribute("href"))).toEqual(["/theme/s.css", "/theme/s.css?_t=7", "/other.css"]);
    links[1].dispatchEvent(new Event("load"));
    expect(Array.from(document.head.querySelectorAll("link")).map((l) => l.getAttribute("href"))).toEqual(["/theme/s.css?_t=7", "/other.css"]);
  });

  it("swaps a sheet linked in the body, which the page's own link list also names", () => {
    document.head.innerHTML = "";
    document.body.innerHTML = '<link rel="stylesheet" href="/theme/s.css">';
    expect(swapStylesheet("/theme/s.css", 7)).toBe(1);
    expect(Array.from(document.body.querySelectorAll("link")).map((l) => l.getAttribute("href"))).toEqual(["/theme/s.css", "/theme/s.css?_t=7"]);
    document.body.innerHTML = "";
  });

  it("only refreshes the preview's own stylesheet when paths coincide", () => {
    document.head.innerHTML = '<link rel="stylesheet" href="https://cdn.example/theme/s.css"><link rel="stylesheet" href="/theme/s.css?v=1#top">';
    expect(swapStylesheet("/theme/s.css", 7)).toBe(1);
    expect(Array.from(document.head.querySelectorAll("link"), (link) => link.getAttribute("href"))).toEqual([
      "https://cdn.example/theme/s.css", "/theme/s.css?v=1#top", "/theme/s.css?v=1&_t=7#top",
    ]);
  });

  it("resolves the sheet against the page base without replacing its relative address", () => {
    document.head.innerHTML = '<base href="/theme/"><link rel="stylesheet" href="s.css">';
    expect(swapStylesheet("/theme/s.css", 7)).toBe(1);
    expect(document.head.lastElementChild?.getAttribute("href")).toBe("s.css?_t=7");
  });

  it("does not refresh a stylesheet with URL credentials", () => {
    const root = document.createElement("div");
    const link = document.createElement("link");
    link.rel = "stylesheet";
    const url = new URL("/theme/s.css", location.href);
    url.username = "reader";
    link.href = url.href;
    root.append(link);
    expect(swapStylesheet("/theme/s.css", 7, root)).toBe(0);
  });

  it("leaves a sheet at another address alone", () => {
    document.head.innerHTML = '<link rel="stylesheet" href="/other.css">';
    expect(swapStylesheet("/theme/s.css", 7)).toBe(0);
  });
});
