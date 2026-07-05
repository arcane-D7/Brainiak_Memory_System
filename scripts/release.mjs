#!/usr/bin/env node
/**
 * Brainiak local release script.
 *
 * Replaces the old release.ps1 with a cross-platform Node.js script that:
 *   1. Reads the current version from build-meta.json
 *   2. Bumps the version (major | minor | patch)
 *   3. Updates version in ALL files:
 *        - build-meta.json
 *        - Cargo.toml (workspace)
 *        - apps/desktop/src-tauri/Cargo.toml
 *        - apps/desktop/src-tauri/tauri.conf.json
 *        - apps/desktop/package.json
 *        - apps/dashboard/package.json
 *   4. Generates/updates CHANGELOG.md from conventional commits
 *   5. Commits the version bump + changelog
 *   6. Creates a git tag (vX.Y.Z)
 *   7. Prints next-step instructions (push to trigger GitHub Actions release)
 *
 * Usage:
 *   node scripts/release.mjs --type patch
 *   node scripts/release.mjs --type minor
 *   node scripts/release.mjs --type major
 *   pnpm release -- --type patch
 */

import { readFileSync, writeFileSync } from 'node:fs';
import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT = join(__dirname, '..');

// ── Helpers ──────────────────────────────────────────────────────────────────
function read(path) {
  return readFileSync(join(ROOT, path), 'utf8');
}

function write(path, content) {
  writeFileSync(join(ROOT, path), content, 'utf8');
}

function bumpVersion(version, type) {
  const parts = version.split('.').map(Number);
  if (parts.length !== 3 || parts.some(isNaN)) {
    throw new Error(`Invalid version: ${version}`);
  }
  let [major, minor, patch] = parts;
  switch (type) {
    case 'major': major++; minor = 0; patch = 0; break;
    case 'minor': minor++; patch = 0; break;
    case 'patch': patch++; break;
    default: throw new Error(`Invalid bump type: ${type}`);
  }
  return `${major}.${minor}.${patch}`;
}

function run(cmd, opts = {}) {
  return execSync(cmd, { cwd: ROOT, encoding: 'utf8', stdio: opts.silent ? 'pipe' : 'inherit', ...opts });
}

function runQuiet(cmd) {
  return execSync(cmd, { cwd: ROOT, encoding: 'utf8', stdio: 'pipe' }).trim();
}

// ── Parse args ───────────────────────────────────────────────────────────────
const args = process.argv.slice(2);
let bumpType = 'patch';
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--type' && args[i + 1]) {
    bumpType = args[i + 1];
  } else if (['major', 'minor', 'patch'].includes(args[i])) {
    bumpType = args[i];
  }
}

if (!['major', 'minor', 'patch'].includes(bumpType)) {
  console.error(`✗ Invalid bump type: ${bumpType}. Use: major | minor | patch`);
  process.exit(1);
}

// ── Pre-flight checks ────────────────────────────────────────────────────────
console.log('\n🧠 Brainiak Release\n');

// Check git is clean
const gitStatus = runQuiet('git status --porcelain');
if (gitStatus) {
  console.error('✗ Working tree is not clean. Commit or stash changes first.');
  console.error(gitStatus);
  process.exit(1);
}
console.log('✓ Working tree is clean');

// Check we're on main
const branch = runQuiet('git rev-parse --abbrev-ref HEAD');
if (branch !== 'main') {
  console.error(`✗ Not on main branch (current: ${branch}). Switch to main first.`);
  process.exit(1);
}
console.log(`✓ On branch: ${branch}`);

// ── 1. Read current version ──────────────────────────────────────────────────
const buildMeta = JSON.parse(read('build-meta.json'));
const currentVersion = buildMeta.release;
console.log(`✓ Current version: ${currentVersion}`);

const newVersion = bumpVersion(currentVersion, bumpType);
console.log(`✓ New version: ${newVersion} (${bumpType} bump)\n`);

// ── 2. Confirm ───────────────────────────────────────────────────────────────
const confirm = await new Promise((resolve) => {
  process.stdout.write(`  Bump to ${newVersion} and create tag? [y/N] `);
  process.stdin.resume();
  process.stdin.setEncoding('utf8');
  process.stdin.once('data', (data) => {
    process.stdin.pause();
    resolve(data.trim().toLowerCase());
  });
});

if (confirm !== 'y' && confirm !== 'yes') {
  console.log('Aborted.');
  process.exit(0);
}

// ── 3. Update build-meta.json ────────────────────────────────────────────────
console.log('\n>>> Updating build-meta.json…');
buildMeta.release = newVersion;
buildMeta.build = 0;
buildMeta.last_built = new Date().toISOString().split('T')[0];
write('build-meta.json', JSON.stringify(buildMeta, null, 2) + '\n');
console.log(`  ✓ build-meta.json → ${newVersion}`);

// ── 4. Update Cargo.toml (workspace) ─────────────────────────────────────────
console.log('>>> Updating Cargo.toml…');
let cargoContent = read('Cargo.toml');
cargoContent = cargoContent.replace(
  /version = "[\d.]+"/,
  `version = "${newVersion}"`
);
write('Cargo.toml', cargoContent);
console.log(`  ✓ Cargo.toml → ${newVersion}`);

// ── 5. Update apps/desktop/src-tauri/Cargo.toml ──────────────────────────────
console.log('>>> Updating apps/desktop/src-tauri/Cargo.toml…');
const tauriCargoPath = 'apps/desktop/src-tauri/Cargo.toml';
let tauriCargoContent = read(tauriCargoPath);
tauriCargoContent = tauriCargoContent.replace(
  /version = "[\d.]+"/,
  `version = "${newVersion}"`
);
write(tauriCargoPath, tauriCargoContent);
console.log(`  ✓ src-tauri/Cargo.toml → ${newVersion}`);

// ── 6. Update apps/desktop/src-tauri/tauri.conf.json ──────────────────────────
console.log('>>> Updating apps/desktop/src-tauri/tauri.conf.json…');
const tauriConf = JSON.parse(read('apps/desktop/src-tauri/tauri.conf.json'));
tauriConf.version = newVersion;
write('apps/desktop/src-tauri/tauri.conf.json', JSON.stringify(tauriConf, null, 2) + '\n');
console.log(`  ✓ tauri.conf.json → ${newVersion}`);

// ── 7. Update apps/desktop/package.json ──────────────────────────────────────
console.log('>>> Updating apps/desktop/package.json…');
const desktopPkg = JSON.parse(read('apps/desktop/package.json'));
desktopPkg.version = newVersion;
write('apps/desktop/package.json', JSON.stringify(desktopPkg, null, 2) + '\n');
console.log(`  ✓ apps/desktop/package.json → ${newVersion}`);

// ── 8. Update apps/dashboard/package.json ────────────────────────────────────
console.log('>>> Updating apps/dashboard/package.json…');
const dashboardPkg = JSON.parse(read('apps/dashboard/package.json'));
dashboardPkg.version = newVersion;
write('apps/dashboard/package.json', JSON.stringify(dashboardPkg, null, 2) + '\n');
console.log(`  ✓ apps/dashboard/package.json → ${newVersion}`);

// ── 9. Generate CHANGELOG.md ─────────────────────────────────────────────────
console.log('>>> Generating CHANGELOG.md…');
const tagPrefix = 'v';
const lastTag = (() => {
  try {
    return runQuiet(`git describe --tags --abbrev=0`);
  } catch {
    return null;
  }
})();

const logRange = lastTag ? `${lastTag}..HEAD` : 'HEAD';
let commits;
try {
  commits = runQuiet(`git log ${logRange} --pretty=format:"%h|%s" --no-merges`);
} catch {
  commits = '';
}

const commitLines = commits ? commits.split('\n').filter(Boolean) : [];

const grouped = {
  feat: [],
  fix: [],
  perf: [],
  refactor: [],
  docs: [],
  test: [],
  build: [],
  ci: [],
  chore: [],
  revert: [],
};

const typeLabels = {
  feat: '✨ Features',
  fix: '🐛 Bug Fixes',
  perf: '⚡ Performance',
  refactor: '♻️ Refactoring',
  docs: '📚 Documentation',
  test: '🧪 Tests',
  build: '📦 Build',
  ci: '🔧 CI',
  chore: '🔨 Chore',
  revert: '⏪ Reverts',
};

for (const line of commitLines) {
  const [hash, subject] = line.split('|');
  const match = subject.match(/^(\w+)(?:\(([^)]+)\))?:\s*(.+)$/);
  if (match) {
    const [, type, scope, desc] = match;
    if (grouped[type]) {
      grouped[type].push({ hash, scope, desc });
    }
  }
}

const today = new Date().toISOString().split('T')[0];
let newSection = `## [${newVersion}] - ${today}\n\n`;

let hasChanges = false;
for (const [type, label] of Object.entries(typeLabels)) {
  if (grouped[type].length > 0) {
    hasChanges = true;
    newSection += `### ${label}\n\n`;
    for (const c of grouped[type]) {
      const scopeStr = c.scope ? `**${c.scope}**: ` : '';
      newSection += `- ${scopeStr}${c.desc} (${c.hash})\n`;
    }
    newSection += '\n';
  }
}

if (!hasChanges) {
  newSection += `### 🔨 Chore\n\n- Release ${newVersion}\n\n`;
}

// Read existing changelog and prepend
let existingChangelog = '';
try {
  existingChangelog = read('CHANGELOG.md');
} catch {
  existingChangelog = '# Changelog\n\nAll notable changes to Brainiak are documented here.\n\n';
}

// Insert new version after the header
const headerMatch = existingChangelog.match(/^(# Changelog[\s\S]*?\n\n)/);
if (headerMatch) {
  const header = headerMatch[1];
  const rest = existingChangelog.slice(header.length);
  write('CHANGELOG.md', header + newSection + rest);
} else {
  write('CHANGELOG.md', '# Changelog\n\n' + newSection + existingChangelog);
}
console.log('  ✓ CHANGELOG.md updated');

// ── 10. Git commit + tag ──────────────────────────────────────────────────────
console.log('\n>>> Committing release…');
run('git add -A');
run(`git commit -m "chore(release): ${newVersion}"`);
console.log('  ✓ Committed');

console.log('>>> Creating tag…');
run(`git tag ${tagPrefix}${newVersion}`);
console.log(`  ✓ Tag created: ${tagPrefix}${newVersion}`);

// ── 11. Summary ─────────────────────────────────────────────────────────────
console.log(`
  ┌────────────────────────────────────────────────────────────┐
  │  🎉 Release ${newVersion} prepared!                          │
  │                                                            │
  │  Version: ${currentVersion} → ${newVersion}                       │
  │  Tag: ${tagPrefix}${newVersion}                                      │
  │                                                            │
  │  Next steps:                                               │
  │    git push origin main                                    │
  │    git push origin ${tagPrefix}${newVersion}                          │
  │                                                            │
  │  Pushing the tag triggers the GitHub Actions release       │
  │  workflow, which builds installers for all OSes.          │
  └────────────────────────────────────────────────────────────┘
`);
