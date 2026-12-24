"use strict";

const assert = require("node:assert/strict");
const { execFileSync, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

const ROOT = path.join(__dirname, "..");

const FAKE_GH = `#!/usr/bin/env node
const fs = require("node:fs");
const { execFileSync } = require("node:child_process");
const args = process.argv.slice(2);
const after = (flag) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : undefined);
const method = after("-X") || "GET";
const route = args.find((arg) => arg.startsWith("repos/"));
const input = after("--input");
const form = after("-F");
const sent = input ? fs.readFileSync(input, "utf8") : form ? fs.readFileSync(form.slice("body=@".length), "utf8") : "";
fs.appendFileSync(process.env.FAKE_LOG, JSON.stringify({ method, route, sent, args }) + "\\n");
const answers = JSON.parse(fs.readFileSync(process.env.FAKE_ANSWERS, "utf8"));
const answer = answers[method + " " + route.split("?")[0]] || { status: 404 };
if (answer.status >= 400) {
  process.stdout.write(JSON.stringify({ message: "no" }));
  process.stderr.write("gh: no (HTTP " + answer.status + ")\\n");
  process.exit(1);
}
const json = JSON.stringify(answer.body);
const filter = after("--jq");
process.stdout.write(filter ? execFileSync("jq", ["-r", filter], { input: json }) : json);
`;

function sandbox(t, answers) {
  const directory = fs.mkdtempSync(
    path.join(os.tmpdir(), "rasp release scripts "),
  );
  t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
  fs.writeFileSync(path.join(directory, "gh"), FAKE_GH, { mode: 0o755 });
  fs.writeFileSync(
    path.join(directory, "answers.json"),
    JSON.stringify(answers),
  );
  fs.writeFileSync(path.join(directory, "log"), "");
  const env = {
    ...process.env,
    PATH: `${directory}${path.delimiter}${process.env.PATH}`,
    FAKE_ANSWERS: path.join(directory, "answers.json"),
    FAKE_LOG: path.join(directory, "log"),
    GITHUB_REPOSITORY: "owner/rasp",
    GITHUB_STEP_SUMMARY: path.join(directory, "summary"),
  };
  const calls = () =>
    fs
      .readFileSync(env.FAKE_LOG, "utf8")
      .split("\n")
      .filter(Boolean)
      .map((line) => JSON.parse(line));
  env.GITHUB_RUN_ID = "11";
  env.GITHUB_RUN_ATTEMPT = "2";
  const run = (script, args, extra = {}) =>
    spawnSync("bash", [path.join(ROOT, "scripts", script), ...args], {
      env: { ...env, ...extra },
      encoding: "utf8",
    });
  const summary = () => fs.readFileSync(env.GITHUB_STEP_SUMMARY, "utf8");
  return { directory, calls, run, summary };
}

const routes = (calls) => calls.map((call) => `${call.method} ${call.route}`);

const COMMIT = {
  "PUT repos/owner/tap/contents/Formula/rasp.rb": {
    body: { commit: { sha: "c0" } },
  },
  "GET repos/owner/tap/commits/c0": {
    body: {
      html_url: "https://example.test/c0",
      author: { login: "rasp-cli[bot]" },
      commit: { verification: { verified: true } },
    },
  },
};

function commit(t, current, extra = []) {
  const content = "première ligne\r\nno final newline";
  const sandboxed = sandbox(t, { ...COMMIT });
  const file = path.join(sandboxed.directory, "rasp.rb");
  fs.writeFileSync(file, content);
  const answers = { ...COMMIT };
  if (current) {
    const sha =
      current === "same"
        ? execFileSync("git", ["hash-object", "--no-filters", file], {
            encoding: "utf8",
          }).trim()
        : current;
    answers["GET repos/owner/tap/contents/Formula/rasp.rb"] =
      typeof sha === "number" ? { status: sha } : { body: { sha } };
  }
  fs.writeFileSync(
    path.join(sandboxed.directory, "answers.json"),
    JSON.stringify(answers),
  );
  const result = sandboxed.run("commit-file.sh", [
    "owner/tap",
    "main",
    "Formula/rasp.rb",
    file,
    'rasp: update to "1.2.3"',
    ...extra,
  ]);
  const calls = sandboxed.calls();
  const put = calls.find((call) => call.method === "PUT");
  return {
    result,
    content,
    calls,
    summary: sandboxed.summary,
    request: put && JSON.parse(put.sent),
  };
}

test("a changed file is committed byte for byte over the version it replaces", (t) => {
  const { result, content, request, calls, summary } = commit(t, "0123abc");
  assert.equal(result.status, 0, result.stderr);
  assert.equal(
    calls[0].route,
    "repos/owner/tap/contents/Formula/rasp.rb?ref=main",
  );
  assert.ok(summary().includes("by rasp-cli[bot]"), summary());
  assert.equal(Buffer.from(request.content, "base64").toString(), content);
  assert.equal(request.sha, "0123abc");
  assert.equal(request.branch, "main");
  assert.equal(request.message, 'rasp: update to "1.2.3"');
  assert.ok(
    result.stdout.includes("by rasp-cli[bot], verified: true"),
    result.stdout,
  );
});

test("a new file is committed without a version to replace", (t) => {
  const { result, request } = commit(t, undefined);
  assert.equal(result.status, 0, result.stderr);
  assert.ok(!("sha" in request));
});

test("a current file is left alone, unless the caller asks for a commit anyway", (t) => {
  const left = commit(t, "same");
  assert.equal(left.result.status, 0, left.result.stderr);
  assert.ok(
    left.result.stdout.includes("is already current"),
    left.result.stdout,
  );
  assert.equal(left.request, undefined);
  const forced = commit(t, "same", ["--even-if-unchanged"]);
  assert.ok(forced.request, forced.result.stderr);
});

test("an error other than a missing file stops before writing", (t) => {
  const { result, request } = commit(t, 500);
  assert.equal(result.status, 1);
  assert.ok(result.stderr.includes("HTTP 500"), result.stderr);
  assert.equal(request, undefined);
});

const comment = (id, type, body) => ({ id, user: { type }, body });

function post(t, comments, text = "## diff\n", { edits = {}, env = {} } = {}) {
  const sandboxed = sandbox(t, {
    "GET repos/owner/rasp/issues/7/comments": { body: comments },
    "POST repos/owner/rasp/issues/7/comments": {
      body: { html_url: "https://example.test/new" },
    },
    "PATCH repos/owner/rasp/issues/comments/2": {
      body: { html_url: "https://example.test/2" },
    },
    ...edits,
  });
  const file = path.join(sandboxed.directory, "body.md");
  fs.writeFileSync(file, text);
  const result = sandboxed.run(
    "pr-comment.sh",
    ["7", "<!-- m -->", file, "the footer"],
    env,
  );
  const [lookup, ...writes] = sandboxed.calls();
  assert.ok(lookup.args.includes("--paginate"), lookup.args.join(" "));
  return { result, writes };
}

test("the comment with the marker is edited, whichever app wrote it", (t) => {
  for (const env of [{}, { COMMENT_ONLY_UPDATE: "true" }]) {
    const { result, writes } = post(
      t,
      [
        comment(1, "Bot", "unrelated"),
        comment(2, "Bot", "<!-- m -->\nold"),
        comment(3, "Bot", "<!-- m -->\nolder"),
      ],
      "## diff\n",
      { env },
    );
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(routes(writes), [
      "PATCH repos/owner/rasp/issues/comments/2",
    ]);
    assert.equal(writes[0].sent, "<!-- m -->\n## diff\n\nthe footer\n");
  }
});

test("a marker in the comment of a person is not touched", (t) => {
  const { result, writes } = post(t, [
    comment(2, "User", "<!-- m -->\nquoted"),
  ]);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(routes(writes), ["POST repos/owner/rasp/issues/7/comments"]);
});

test("a comment that may not be edited is followed by a new one", (t) => {
  const { result, writes } = post(
    t,
    [comment(2, "Bot", "<!-- m -->\nold"), comment(3, "Bot", "<!-- m -->\n")],
    "## diff\n",
    {
      edits: {
        "PATCH repos/owner/rasp/issues/comments/2": { status: 403 },
        "PATCH repos/owner/rasp/issues/comments/3": { status: 404 },
      },
      env: { COMMENT_ONLY_UPDATE: "true" },
    },
  );
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(routes(writes), [
    "PATCH repos/owner/rasp/issues/comments/2",
    "PATCH repos/owner/rasp/issues/comments/3",
    "POST repos/owner/rasp/issues/7/comments",
  ]);
});

test("an edit that fails for now does not add a second comment", (t) => {
  const { result, writes } = post(
    t,
    [comment(2, "Bot", "<!-- m -->\nold")],
    "## diff\n",
    { edits: { "PATCH repos/owner/rasp/issues/comments/2": { status: 502 } } },
  );
  assert.equal(result.status, 1);
  assert.ok(result.stderr.includes("HTTP 502"), result.stderr);
  assert.deepEqual(routes(writes), [
    "PATCH repos/owner/rasp/issues/comments/2",
  ]);
});

test("a caller that only updates adds no first comment", (t) => {
  const { result, writes } = post(
    t,
    [comment(1, "Bot", "unrelated")],
    "All 3 screenshots match main.\n",
    { env: { COMMENT_ONLY_UPDATE: "true" } },
  );
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(writes, []);
});

test("the site workflow adds a comment only when a screenshot differs", () => {
  const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
  const differs = "screenshots differ from";
  assert.ok(
    read("site/tooling/visual-diff.mjs").includes(
      `of \${compared} ${differs} \${baseLabel}`,
    ),
  );
  assert.ok(
    read(".github/workflows/site.yml").includes(
      `if ! grep -q "${differs}" "$RUNNER_TEMP/visual-diff/summary.md"; then export COMMENT_ONLY_UPDATE=true; fi\n          scripts/pr-comment.sh `,
    ),
  );
});

test("a long body is cut at a line and says so", (t) => {
  const { result, writes } = post(t, [], `${"é".repeat(99)}\n`.repeat(320));
  assert.equal(result.status, 0, result.stderr);
  const { sent } = writes[0];
  assert.ok(Buffer.byteLength(sent) < 61_000);
  assert.ok(!sent.includes("\uFFFD"));
  assert.ok(
    sent.endsWith(
      "Shortened here; the job summary has all of it.\n\nthe footer\n",
    ),
  );
});

function pinned(t, edit = (text) => text) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "rasp pin "));
  t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
  fs.mkdirSync(path.join(directory, ".github/workflows"), { recursive: true });
  const before = {};
  for (const name of ["ci.yml", "rasp.yml"]) {
    const file = `.github/workflows/${name}`;
    before[name] = edit(fs.readFileSync(path.join(ROOT, file), "utf8"));
    fs.writeFileSync(path.join(directory, file), before[name]);
  }
  const result = spawnSync(
    "bash",
    [path.join(ROOT, "scripts/pin-release.sh"), "v9.8.7", directory],
    {
      encoding: "utf8",
    },
  );
  const changed = Object.entries(before).flatMap(([name, text]) => {
    const now = fs
      .readFileSync(path.join(directory, ".github/workflows", name), "utf8")
      .split("\n");
    return text
      .split("\n")
      .flatMap((line, index) =>
        line === now[index] ? [] : [now[index].trim()],
      );
  });
  return { result, changed };
}

test("pinning changes the three pinned lines of this repository and nothing else", (t) => {
  const { result, changed } = pinned(t);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(changed, [
    "version: v9.8.7",
    'test "$INSTALLED" = 9.8.7',
    "- uses: pulkitxm/rasp@v9.8.7",
  ]);
});

test("pinning fails when a line to pin is gone", (t) => {
  const { result } = pinned(t, (text) =>
    text.replace(/pulkitxm\/rasp@v/u, "pulkitxm/rasp@main-"),
  );
  assert.equal(result.status, 1);
  assert.ok(
    result.stderr.includes("rasp.yml has no line to pin"),
    result.stderr,
  );
});

test("a missing file, an empty file or a folder stops before anything is asked", (t) => {
  const sandboxed = sandbox(t, {});
  fs.writeFileSync(path.join(sandboxed.directory, "empty"), "");
  for (const name of ["gone", "empty", "."]) {
    const result = sandboxed.run("commit-file.sh", [
      "owner/tap",
      "main",
      "a",
      path.join(sandboxed.directory, name),
      "m",
    ]);
    assert.equal(result.status, 1, name);
  }
  assert.deepEqual(sandboxed.calls(), []);
});

test("a write GitHub refuses fails the script", (t) => {
  const sandboxed = sandbox(t, {
    "PUT repos/owner/tap/contents/a": { status: 422 },
  });
  const file = path.join(sandboxed.directory, "a");
  fs.writeFileSync(file, "x");
  const result = sandboxed.run("commit-file.sh", [
    "owner/tap",
    "main",
    "a",
    file,
    "m",
  ]);
  assert.equal(result.status, 1, result.stdout);
  assert.ok(result.stderr.includes("HTTP 422"), result.stderr);
});

const committed = {
  body: {
    html_url: "https://example.test/c0",
    author: { login: "rasp-cli[bot]" },
    commit: { verification: { verified: true } },
  },
};

function manifest(t, tag, dryRun, extra = {}) {
  const sandboxed = sandbox(t, {
    "GET repos/owner/tap": { body: { default_branch: "main" } },
    "GET repos/owner/rasp/releases/latest": { body: { tag_name: "v0.10.0" } },
    "GET repos/owner/tap/git/ref/heads/main": {
      body: { object: { sha: "b0" } },
    },
    "POST repos/owner/tap/git/refs": { body: {} },
    "DELETE repos/owner/tap/git/refs/heads/dry-run/11-2": { body: {} },
    "PUT repos/owner/tap/contents/a": { body: { commit: { sha: "c0" } } },
    "GET repos/owner/tap/commits/c0": committed,
    ...extra,
  });
  const file = path.join(sandboxed.directory, "a");
  fs.writeFileSync(file, "x");
  const result = sandboxed.run("publish-manifest.sh", [
    "owner/tap",
    "a",
    file,
    "update to",
    tag,
    dryRun,
  ]);
  const writes = sandboxed.calls().filter((call) => call.method !== "GET");
  return { result, writes };
}

test("the latest release is committed to the default branch", (t) => {
  const { result, writes } = manifest(t, "v0.10.0", "false");
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(routes(writes), ["PUT repos/owner/tap/contents/a"]);
  const request = JSON.parse(writes[0].sent);
  assert.equal(request.branch, "main");
  assert.equal(request.message, "update to 0.10.0");
});

test("an older release changes nothing", (t) => {
  const { result, writes } = manifest(t, "v0.9.9", "false");
  assert.equal(result.status, 0, result.stderr);
  assert.ok(result.stdout.includes("older than the latest"), result.stdout);
  assert.deepEqual(writes, []);
});

test("a tag that is newer than the latest release fails and changes nothing", (t) => {
  const { result, writes } = manifest(t, "v0.11.0", "false");
  assert.equal(result.status, 1);
  assert.ok(result.stderr.includes("not the latest release"), result.stderr);
  assert.deepEqual(writes, []);
});

test("not knowing the latest release fails instead of skipping", (t) => {
  const { result, writes } = manifest(t, "v0.10.0", "false", {
    "GET repos/owner/rasp/releases/latest": { status: 502 },
  });
  assert.notEqual(result.status, 0);
  assert.deepEqual(writes, []);
});

test("a dry run writes only to a branch it deletes, also when it fails", (t) => {
  for (const status of [200, 422]) {
    const { result, writes } = manifest(t, "v0.1.0", "true", {
      "PUT repos/owner/tap/contents/a": {
        status,
        body: { commit: { sha: "c0" } },
      },
    });
    assert.equal(result.status === 0, status === 200, result.stderr);
    assert.deepEqual(routes(writes), [
      "POST repos/owner/tap/git/refs",
      "PUT repos/owner/tap/contents/a",
      "DELETE repos/owner/tap/git/refs/heads/dry-run/11-2",
    ]);
    assert.equal(JSON.parse(writes[1].sent).branch, "dry-run/11-2");
  }
});

function pinPull(t, { dryRun = "false", answers = {}, change = true } = {}) {
  const sandboxed = sandbox(t, {
    "GET repos/owner/rasp/releases/latest": { body: { tag_name: "v0.2.0" } },
    "POST repos/owner/rasp/git/refs": { body: {} },
    "DELETE repos/owner/rasp/git/refs/heads/dry-run/pin-11-2": { body: {} },
    "PUT repos/owner/rasp/contents/.github/workflows/ci.yml": {
      body: { commit: { sha: "c0" } },
    },
    "PUT repos/owner/rasp/contents/.github/workflows/rasp.yml": {
      body: { commit: { sha: "c0" } },
    },
    "GET repos/owner/rasp/commits/c0": committed,
    "GET repos/owner/rasp/pulls": { body: [] },
    "POST repos/owner/rasp/pulls": {
      body: { html_url: "https://example.test/pull/1" },
    },
    ...answers,
  });
  const checkout = path.join(sandboxed.directory, "main");
  fs.mkdirSync(path.join(checkout, ".github/workflows"), { recursive: true });
  for (const name of ["ci.yml", "rasp.yml"]) {
    fs.writeFileSync(path.join(checkout, ".github/workflows", name), "old\n");
  }
  const git = (...args) =>
    execFileSync(
      "git",
      ["-C", checkout, "-c", "user.name=t", "-c", "user.email=t@t", ...args],
      { encoding: "utf8" },
    );
  git("init", "-q");
  git("add", ".");
  git("commit", "-qm", "base", "--no-gpg-sign");
  const head = git("rev-parse", "HEAD").trim();
  if (change) {
    fs.writeFileSync(path.join(checkout, ".github/workflows/ci.yml"), "new\n");
  }
  const result = sandboxed.run("open-pin-pr.sh", ["v0.2.0", checkout, dryRun]);
  const writes = sandboxed.calls().filter((call) => call.method !== "GET");
  return { result, writes, head };
}

test("the pin pull request starts at the commit that was pinned", (t) => {
  const { result, writes, head } = pinPull(t);
  assert.equal(result.status, 0, result.stderr);
  assert.ok(writes[0].args.includes(`sha=${head}`), writes[0].args.join(" "));
  assert.ok(writes[0].args.includes("ref=refs/heads/pin-v0.2.0"));
  const last = writes.at(-1);
  assert.equal(last.route, "repos/owner/rasp/pulls");
  assert.ok(result.stdout.includes("https://example.test/pull/1"));
});

test("an older release or an unknown latest one opens no pin pull request", (t) => {
  const latest = "GET repos/owner/rasp/releases/latest";
  const older = pinPull(t, {
    answers: { [latest]: { body: { tag_name: "v0.10.0" } } },
  });
  assert.equal(older.result.status, 0, older.result.stderr);
  assert.ok(older.result.stdout.includes("older than the latest"));
  assert.deepEqual(older.writes, []);
  const unknown = pinPull(t, { answers: { [latest]: { status: 502 } } });
  assert.notEqual(unknown.result.status, 0);
  assert.deepEqual(unknown.writes, []);
});

test("a refused pin pull request fails the script", (t) => {
  const { result } = pinPull(t, {
    answers: { "POST repos/owner/rasp/pulls": { status: 422 } },
  });
  assert.notEqual(result.status, 0, result.stdout);
});

test("a second run leaves an open pin pull request and its branch alone", (t) => {
  const { result, writes } = pinPull(t, {
    answers: {
      "GET repos/owner/rasp/pulls": {
        body: [{ html_url: "https://example.test/pull/1" }],
      },
    },
  });
  assert.equal(result.status, 0, result.stderr);
  assert.ok(result.stdout.includes("is already open"), result.stdout);
  assert.deepEqual(writes, []);
});

test("nothing to pin means no branch", (t) => {
  const { result, writes } = pinPull(t, { change: false });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(writes, []);
});

test("a pin dry run opens nothing and deletes its branch", (t) => {
  const { result, writes } = pinPull(t, { dryRun: "true" });
  assert.equal(result.status, 0, result.stderr);
  assert.ok(!routes(writes).includes("POST repos/owner/rasp/pulls"));
  assert.equal(writes.at(-1).method, "DELETE");
  for (const call of writes.filter((each) => each.method === "PUT")) {
    assert.equal(JSON.parse(call.sent).branch, "dry-run/pin-11-2");
  }
});

test("pinning refuses a tag that is not a version and a ci.yml without its lines", (t) => {
  const bad = spawnSync(
    "bash",
    [path.join(ROOT, "scripts/pin-release.sh"), "v1.2", ROOT],
    {
      encoding: "utf8",
    },
  );
  assert.equal(bad.status, 2, bad.stderr);
  for (const line of [/version: v\d/u, /test "\$INSTALLED" = \d/u]) {
    const { result } = pinned(t, (text) =>
      text.replace(line, (found) => `# ${found}`),
    );
    assert.equal(result.status, 1, String(line));
  }
});

test("the follow-up runs its steps with pipefail", () => {
  const workflow = fs.readFileSync(
    path.join(ROOT, ".github/workflows/release-follow-up.yml"),
    "utf8",
  );
  assert.ok(workflow.includes("defaults:\n  run:\n    shell: bash\n"));
});

test("the follow-up writes only as the app, and only a dry run on a pull request", () => {
  const workflow = fs.readFileSync(
    path.join(ROOT, ".github/workflows/release-follow-up.yml"),
    "utf8",
  );
  const steps = workflow.split(/^ {6}- /mu);
  const writing = steps.filter((step) =>
    /run: scripts\/(?:publish-manifest|open-pin-pr)\.sh /u.test(step),
  );
  assert.equal(writing.length, 2);
  for (const step of writing) {
    assert.ok(step.includes("if: steps.app.outputs.app == 'true'\n"), step);
    assert.ok(
      step.includes(
        "DRY_RUN: ${{ github.event_name == 'pull_request' || inputs.dry-run }}\n",
      ),
      step,
    );
    assert.match(step, /run: scripts\/.* "\$DRY_RUN"\n/u);
  }
  const download = steps.find((step) => step.includes("gh release download"));
  assert.ok(
    download.includes(
      'grep " $ASSET\\$" SHA256SUMS | sha256sum --check --strict',
    ),
    download,
  );
});
