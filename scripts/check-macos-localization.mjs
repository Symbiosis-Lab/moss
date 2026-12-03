#!/usr/bin/env node
// Verify the BUILT macOS .app actually contains the Chinese localization.
//
// This is the guard the source-level test (tests/macos_localization_config_test.rs)
// cannot provide: it inspects the REAL bundle, catching a silent bundler
// regression that ships ZERO .lproj (a `bundle.macOS.files` no-op). Run in release.yml right after `tauri build`.
//
// Usage: node scripts/check-macos-localization.mjs [path-to-.app]
//        (defaults to the universal release bundle path used in release.yml)

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const appPath =
  process.argv[2] ||
  'target/universal-apple-darwin/release-optimized/bundle/macos/moss.app';

const resources = join(appPath, 'Contents', 'Resources');
const failures = [];

function read(rel) {
  const p = join(resources, rel);
  if (!existsSync(p)) {
    failures.push(`missing: Contents/Resources/${rel}`);
    return null;
  }
  return readFileSync(p, 'utf8');
}

function mustContain(rel, needle, label) {
  const body = read(rel);
  if (body != null && !body.includes(needle)) {
    failures.push(`Contents/Resources/${rel} must contain "${needle}" (${label})`);
  }
}

// App name (Dock / Finder / About) — the localized CFBundleDisplayName.
mustContain('zh-Hans.lproj/InfoPlist.strings', '青苔', 'zh-Hans app name');
mustContain('zh-Hant.lproj/InfoPlist.strings', '青苔', 'zh-Hant app name');
read('en.lproj/InfoPlist.strings');
read('de.lproj/InfoPlist.strings');
// Finder right-click "Preview Website" service item — the translated labels.
mustContain('zh-Hans.lproj/ServicesMenu.strings', '预览网站', 'zh-Hans service label');
mustContain('zh-Hant.lproj/ServicesMenu.strings', '預覽網站', 'zh-Hant service label');
mustContain('de.lproj/ServicesMenu.strings', 'Website-Vorschau', 'de service label');

/** `NSServices > NSMenuItem > default` — the label macOS looks the translations up by. */
function servicesLabel(body) {
  const m = body.match(
    /<key>NSMenuItem<\/key>\s*<dict>\s*<key>default<\/key>\s*<string>([^<]*)<\/string>/
  );
  return m ? m[1].trim() : null;
}

const plistPath = join(appPath, 'Contents', 'Info.plist');
if (!existsSync(plistPath)) {
  failures.push('missing: Contents/Info.plist');
} else {
  const plist = readFileSync(plistPath, 'utf8');

  // The flag that makes macOS apply the override despite an `en` base region.
  if (!plist.includes('CFBundleAllowMixedLocalizations')) {
    failures.push('Info.plist missing CFBundleAllowMixedLocalizations');
  }

  // ServicesMenu.strings keys off this label verbatim. The source-level test
  // checks crates/moss-desktop/Info.plist, but macOS reads the BUILT plist that Tauri
  // MERGES — a merge that dropped or altered NSMenuItem would leave the source
  // test green while Chinese users saw the raw English key. This is the only
  // guard positioned to see that, and it already has the file open.
  const label = servicesLabel(plist);
  if (label === null) {
    failures.push(
      'Info.plist has no readable NSServices > NSMenuItem > default ' +
        '(the bundler merge dropped it, or the plist is no longer XML)'
    );
  } else {
    for (const lang of ['en', 'de', 'zh-Hans', 'zh-Hant']) {
      const rel = `${lang}.lproj/ServicesMenu.strings`;
      const body = read(rel);
      if (body != null && !body.includes(`"${label}"`)) {
        failures.push(
          `Contents/Resources/${rel} must key off the built Info.plist label ` +
            `"${label}" — a stale key shows the raw key instead of the translation`
        );
      }
    }
  }
}

if (failures.length) {
  console.error(`\n❌ macOS localization missing from ${appPath}:`);
  for (const f of failures) console.error(`  - ${f}`);
  console.error('\nThe .lproj files are delivered via bundle.resources in tauri.macos.conf.json.');
  console.error('If they exist in crates/moss-desktop/macos/ but not in the .app, the bundler dropped them.\n');
  process.exit(1);
}

console.log(`✅ macOS localization present in ${appPath} (青苔 app name + 预览网站/預覽網站 service item)`);
