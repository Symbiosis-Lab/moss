#!/usr/bin/env node

// Build a moss plugin and install it into a folder's .moss/plugins/<plugin>/
// for dev/test use (NOT bundled — this is a local dev install).
//
// Usage: node scripts/install-dev-plugin.cjs <plugin> <folder>
//
//   <plugin>  a directory name under plugins/ (e.g. terrarium)
//   <folder>  the moss folder to install into; gets .moss/plugins/<plugin>/
//
// Runs `npm run build` in plugins/<plugin>, then copies plugins/<plugin>/dist/*
// into <folder>/.moss/plugins/<plugin>/. Fails loudly if the plugin dir or its
// dist/ output is missing.

const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

function fail(message) {
  console.error(`[install-dev-plugin] error: ${message}`);
  process.exit(1);
}

const [plugin, folder] = process.argv.slice(2);

if (!plugin || !folder) {
  fail('usage: node scripts/install-dev-plugin.cjs <plugin> <folder>');
}

// Resolve the repo root from this script's location, so the command works from
// any cwd (matters since agent threads reset cwd between calls).
const repoRoot = path.resolve(__dirname, '../../..');
const pluginDir = path.join(repoRoot, 'plugins', plugin);

if (!fs.existsSync(pluginDir) || !fs.statSync(pluginDir).isDirectory()) {
  fail(`plugin directory not found: ${pluginDir}`);
}

console.log(`[install-dev-plugin] building ${plugin} (npm run build in ${pluginDir})`);
try {
  execFileSync('npm', ['run', 'build'], { cwd: pluginDir, stdio: 'inherit' });
} catch (err) {
  fail(`build failed for ${plugin}: ${err.message}`);
}

const distDir = path.join(pluginDir, 'dist');
if (!fs.existsSync(distDir) || !fs.statSync(distDir).isDirectory()) {
  fail(`dist/ not found after build: ${distDir}`);
}

const distEntries = fs.readdirSync(distDir);
if (distEntries.length === 0) {
  fail(`dist/ is empty after build: ${distDir}`);
}

const targetDir = path.resolve(folder, '.moss', 'plugins', plugin);
fs.mkdirSync(targetDir, { recursive: true });

let copied = 0;
function copyRecursive(srcPath, dstPath) {
  const stat = fs.statSync(srcPath);
  if (stat.isDirectory()) {
    fs.mkdirSync(dstPath, { recursive: true });
    for (const entry of fs.readdirSync(srcPath)) {
      copyRecursive(path.join(srcPath, entry), path.join(dstPath, entry));
    }
  } else {
    fs.copyFileSync(srcPath, dstPath);
    copied += 1;
  }
}

for (const entry of distEntries) {
  copyRecursive(path.join(distDir, entry), path.join(targetDir, entry));
}

console.log(`[install-dev-plugin] copied ${copied} file(s) into ${targetDir}`);
console.log(`[install-dev-plugin] installed: ${targetDir}`);
console.log(
  `[install-dev-plugin] reminder: open ${path.resolve(folder)} in a dev build of moss to load the ${plugin} plugin.`
);
