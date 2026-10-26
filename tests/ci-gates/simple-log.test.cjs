#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { execFileSync, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const repoRoot = path.resolve(__dirname, "..", "..");
const gate = path.join(repoRoot, "scripts", "brainiak-ci-log.sh");
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "brainiak-ci-log-"));
const repo = path.join(scratch, "repo");
fs.mkdirSync(path.join(repo, "scripts"), { recursive: true });

// Resolve a bash binary: PATH first, then the Git-for-Windows install
// (bash.exe is not on PATH for plain Node spawns on Windows).
function findBash() {
  const candidates = [
    process.env.BASH,
    "bash",
    "C:\\Program Files\\Git\\bin\\bash.exe",
    "C:\\Program Files\\Git\\usr\\bin\\bash.exe",
    "C:\\Program Files (x86)\\Git\\bin\\bash.exe",
  ].filter(Boolean);
  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ["-c", "echo ok"], { encoding: "utf8" });
    if (probe.status === 0) return candidate;
  }
  return null;
}
const bash = findBash();
if (!bash) {
  console.error("SKIP: no bash binary found (PATH or Git for Windows)");
  process.exit(0);
}

function git(...args) {
  return execFileSync("git", args, { cwd: repo, encoding: "utf8" }).trim();
}
function runGate(action) {
  return spawnSync(bash, [gate, action], {
    cwd: repo,
    encoding: "utf8",
  });
}

try {
  git("init", "-q");
  git("config", "user.name", "ci-log-test");
  git("config", "user.email", "ci-log-test@example.invalid");
  fs.writeFileSync(path.join(repo, "scripts", "health-check.ps1"), "exit 0\n");
  fs.writeFileSync(
    path.join(repo, "scripts", "health-check-bash.sh"),
    "#!/usr/bin/env bash\nexit 0\n",
  );
  fs.writeFileSync(path.join(repo, "base.txt"), "base");
  git("add", "base.txt");
  git("commit", "-m", "test: base");

  fs.writeFileSync(path.join(repo, "change.txt"), "gated change");
  git("add", "change.txt");
  const pre = runGate("precommit");
  assert.equal(pre.status, 0, pre.stderr || pre.stdout);
  git("commit", "-m", "test: gated change");
  const sha = git("rev-parse", "HEAD");
  const post = runGate("postcommit");
  assert.equal(post.status, 0, post.stderr || post.stdout);

  const logPath = path.join(repo, ".ci-logs", `${sha}.json`);
  assert.ok(fs.existsSync(logPath), `missing per-commit log ${logPath}`);
  const log = JSON.parse(fs.readFileSync(logPath, "utf8"));
  assert.equal(log.id, sha);
  assert.equal(log.ci_pass, true);
  assert.match(log.timestamp, /^\d{4}-\d\d-\d\dT.*Z$/);
  console.log("PASS: CI-PASS log is accumulated under the commit SHA");

  fs.writeFileSync(path.join(repo, "second.txt"), "second passing commit");
  git("add", "second.txt");
  const preSecond = runGate("precommit");
  assert.equal(preSecond.status, 0, preSecond.stderr || preSecond.stdout);
  git("commit", "-m", "test: second gated change");
  const secondSha = git("rev-parse", "HEAD");
  const postSecond = runGate("postcommit");
  assert.equal(postSecond.status, 0, postSecond.stderr || postSecond.stdout);
  assert.ok(fs.existsSync(logPath), "first commit log must remain accumulated");
  assert.ok(
    fs.existsSync(path.join(repo, ".ci-logs", `${secondSha}.json`)),
    "second commit must get its own log",
  );
  console.log("PASS: logs accumulate without replacing earlier commit logs");

  fs.writeFileSync(path.join(repo, "scripts", "health-check.ps1"), "exit 1\n");
  fs.writeFileSync(
    path.join(repo, "scripts", "health-check-bash.sh"),
    "#!/usr/bin/env bash\nexit 1\n",
  );
  fs.writeFileSync(path.join(repo, "failed.txt"), "failed gate");
  git("add", "failed.txt");
  const failed = runGate("precommit");
  assert.notEqual(failed.status, 0, "failed health gate must block commit");
  git("commit", "-m", "test: ungated failed health check");
  const failedSha = git("rev-parse", "HEAD");
  const failedPost = runGate("postcommit");
  assert.equal(failedPost.status, 0, failedPost.stderr || failedPost.stdout);
  assert.ok(
    !fs.existsSync(path.join(repo, ".ci-logs", `${failedSha}.json`)),
    "failed health check must not get a CI-PASS log",
  );
  console.log("PASS: failed health gate blocks a pass marker and log");
} finally {
  fs.rmSync(scratch, { recursive: true, force: true });
}
