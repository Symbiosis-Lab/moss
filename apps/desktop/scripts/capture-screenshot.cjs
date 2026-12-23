#!/usr/bin/env node

/**
 * Capture screenshot of moss preview using Playwright
 * Usage: node scripts/capture-screenshot.cjs <output-path.jpg> [url]
 */

const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

async function captureScreenshot() {
  const outputPath = process.argv[2];
  const url = process.argv[3] || 'http://localhost:8080';

  if (!outputPath) {
    console.error('Usage: node scripts/capture-screenshot.cjs <output-path.jpg> [url]');
    process.exit(1);
  }

  // Ensure output directory exists
  const dir = path.dirname(outputPath);
  if (!fs.existsSync(dir)) {
    fs.mkdirSync(dir, { recursive: true });
  }

  console.log(`Capturing screenshot from ${url}...`);

  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({
      viewport: { width: 1280, height: 800 }
    });

    await page.goto(url, { waitUntil: 'networkidle' });

    // Wait a bit for any animations/rendering
    await page.waitForTimeout(500);

    await page.screenshot({
      path: outputPath,
      type: 'jpeg',
      quality: 90,
      fullPage: false
    });

    const stats = fs.statSync(outputPath);
    console.log(`✓ Screenshot saved: ${outputPath} (${Math.round(stats.size / 1024)}KB)`);
  } finally {
    await browser.close();
  }
}

captureScreenshot().catch(err => {
  console.error('Failed to capture screenshot:', err);
  process.exit(1);
});
