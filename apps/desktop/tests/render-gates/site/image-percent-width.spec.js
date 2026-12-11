// @ts-check
import { test, expect } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { assetAliases } from '../../../../../scripts/asset-aliases.mjs';

const CSS = fs.readFileSync(
  path.join(assetAliases()['@moss-build-assets'], 'css/site.css'), 'utf8');

function pageHtml(figure) {
  return `<!doctype html><html><head><meta charset="utf-8"><style>${CSS}</style>
<style>:root{--moss-content-width:700px}body{margin:0}article.container{width:700px;margin:0 auto}</style>
</head><body><article class="container">${figure}</article></body></html>`;
}
// Intrinsic-sized SVG data URIs (the <img> reads width/height from the SVG root).
const small = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='200' height='120'%3E%3Crect width='200' height='120' fill='%23ccc'/%3E%3C/svg%3E";

const tall = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='400' height='1200'%3E%3Crect width='400' height='1200' fill='%23ccc'/%3E%3C/svg%3E";

test('tall portrait default renders at natural width on the build (no clamp)', async ({ page }) => {
  await page.setContent(pageHtml(
    `<figure class="moss-image"><picture><img id="img" src="${tall}"></picture></figure>`));
  const w = await page.locator('#img').evaluate(el => el.getBoundingClientRect().width);
  expect(Math.round(w)).toBe(400); // natural width < content → shown at natural, like the editor now
});

test('small image at |55% fills the percent box (upscales to match editor)', async ({ page }) => {
  await page.setContent(pageHtml(
    `<figure class="moss-image" style="width:55%"><picture><img id="img" src="${small}"></picture></figure>`));
  const w = await page.locator('#img').evaluate(el => el.getBoundingClientRect().width);
  // content column ≈ 636px after article padding; 55% ≈ 350px. Natural is 200px.
  expect(w).toBeGreaterThan(300);
});
