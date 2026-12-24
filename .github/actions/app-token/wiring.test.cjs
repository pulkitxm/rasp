"use strict";

const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

function read(...parts) {
  return fs
    .readFileSync(path.join(__dirname, ...parts), "utf8")
    .replaceAll("\r\n", "\n");
}

const action = read("action.yml");
const preflight = read("preflight.cjs");

const permissions = [...action.matchAll(/^ {2}permission-([a-z-]+):$/gmu)].map(
  (found) => found[1],
);

test("every permission input reaches both the check and the token", () => {
  assert.equal(permissions.length, 6);
  for (const name of permissions) {
    const input = `\${{ inputs.permission-${name} }}`;
    const variable = `APP_PERMISSION_${name.replaceAll("-", "_").toUpperCase()}`;
    assert.ok(action.includes(`        ${variable}: ${input}\n`), variable);
    assert.ok(
      action.includes(`        permission-${name}: ${input}\n`),
      `permission-${name}`,
    );
    assert.ok(preflight.includes(`"${name.replaceAll("-", "_")}"`), name);
  }
});

test("every APP_ variable the action sets is read by the check", () => {
  const set = [...action.matchAll(/^ {8}(APP_[A-Z_]+):/gmu)].map(
    (found) => found[1],
  );
  assert.ok(set.length > 8);
  for (const name of set) {
    assert.ok(
      name.startsWith("APP_PERMISSION_") || preflight.includes(`env.${name}`),
      name,
    );
  }
});

test("the outputs name the steps that make them", () => {
  for (const id of ["preflight", "create"]) {
    assert.ok(action.includes(`      id: ${id}\n`), id);
  }
  assert.ok(
    action.includes("steps.create.outputs.token || inputs.fallback-token"),
  );
  assert.ok(action.includes("steps.preflight.outputs.slug"));
  assert.ok(action.includes("steps.preflight.outputs.ready == 'true'"));
  assert.ok(action.includes("steps.create.outcome == 'failure'"));
  assert.ok(action.includes("github.actor == 'dependabot[bot]'"));
});

const root = path.join(__dirname, "..", "..", "..");
const published = read("..", "..", "..", "action.yml");

test("the published action runs the same check and only sets what it reads", () => {
  const script = [
    ...published.matchAll(
      /\$GITHUB_ACTION_PATH\/(\.github\/actions\/app-token\/[a-z]+\.cjs)/gu,
    ),
  ];
  assert.equal(script.length, 2);
  for (const [, file] of script) {
    assert.ok(fs.existsSync(path.join(root, file)), file);
  }
  for (const [, name] of published.matchAll(/^ {8}(APP_[A-Z_]+):/gmu)) {
    assert.ok(
      name.startsWith("APP_PERMISSION_") || preflight.includes(`env.${name}`),
      name,
    );
  }
});

test("the published action names only steps it has", () => {
  const ids = new Set(
    [...published.matchAll(/^ {6}id: ([a-z-]+)$/gmu)].map((found) => found[1]),
  );
  for (const [, id] of published.matchAll(/steps\.([a-z-]+)\./gu)) {
    assert.ok(ids.has(id), id);
  }
});

test("rasp run gets a token only from the app", () => {
  const start = published.indexOf("    - name: rasp run ");
  const step = published.slice(
    start,
    published.indexOf("    - name:", start + 1),
  );
  assert.ok(
    step.includes(
      "RASP_APP_TOKEN: ${{ steps.app-token-run.outputs.token }}\n      run: |",
    ),
    step,
  );
  assert.ok(!step.includes("inputs.github-token"), step);
});

const needsUnixShell = process.platform === "win32" && "runs a bash script";

test(
  "the run step hands the token on as the one to withhold from tasks",
  { skip: needsUnixShell },
  (t) => {
    const start = published.indexOf("    - name: rasp run ");
    const step = published.slice(
      start,
      published.indexOf("    - name:", start + 1),
    );
    const script = step
      .slice(step.indexOf("      run: |\n") + "      run: |\n".length)
      .replace(/^ {8}/gmu, "");
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "rasp-run-step-"));
    t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
    const fake =
      'rasp() { echo "[${RASP_GITHUB_TOKEN-unset}][${RASP_WITHHOLD_GITHUB_TOKEN-unset}][${RASP_APP_TOKEN-unset}]"; }\n';
    for (const [token, expected] of [
      ["app-token", "[app-token][1][unset]"],
      ["", "[unset][unset][unset]"],
    ]) {
      const shown = execFileSync("bash", ["-c", fake + script], {
        cwd: directory,
        env: {
          PATH: process.env.PATH,
          RASP_APP_TOKEN: token,
          RASP_PIPELINE: "ci",
          RASP_ARGS: "",
        },
        encoding: "utf8",
      });
      assert.equal(shown.trim(), expected);
    }
  },
);

test(
  "the reusable workflow says why your app is not used",
  { skip: needsUnixShell },
  (t) => {
    const workflow = read("..", "..", "workflows", "rasp.yml");
    const step = workflow.slice(
      workflow.indexOf("      - name: Say that your GitHub App is not used"),
      workflow.indexOf("      - uses: pulkitxm/rasp@"),
    );
    const script = step
      .slice(step.indexOf("        run: |\n") + "        run: |\n".length)
      .replace(/^ {10}/gmu, "");
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "rasp-reusable-"));
    t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
    const summary = path.join(directory, "summary");
    for (const [id, key, fork, expected] of [
      ["", "false", "false", /^$/u],
      ["", "true", "false", /^::warning .*without app-client-id/u],
      ["id", "false", "false", /^::warning .*without the app-private-key/u],
      ["id", "false", "true", /^::notice .*from forks and from Dependabot/u],
      [
        "id",
        "true",
        "false",
        /^::warning .*not installed on o\/r.*\/settings/u,
      ],
    ]) {
      fs.writeFileSync(summary, "");
      const shown = execFileSync("bash", ["-ec", script], {
        env: {
          PATH: process.env.PATH,
          CLIENT_ID: id,
          HAS_APP_KEY: key,
          WITHOUT_SECRETS: fork,
          SETTINGS: "settings/apps",
          GITHUB_REPOSITORY: "o/r",
          GITHUB_SERVER_URL: "https://github.com",
          GITHUB_STEP_SUMMARY: summary,
        },
        encoding: "utf8",
      });
      assert.match(shown.trim(), expected);
      assert.equal(fs.readFileSync(summary, "utf8") !== "", shown !== "");
    }
  },
);

test("the reusable workflow passes the app's token on as the one to withhold", () => {
  const workflow = read("..", "..", "workflows", "rasp.yml");
  const step = workflow.slice(workflow.indexOf("      - uses: pulkitxm/rasp@"));
  assert.ok(
    step.includes("RASP_GITHUB_TOKEN: ${{ steps.app.outputs.token }}\n"),
    step,
  );
  assert.ok(
    step.includes(
      "RASP_WITHHOLD_GITHUB_TOKEN: ${{ steps.app.outputs.token != '' && '1' || '' }}\n",
    ),
    step,
  );
});

test("RELEASING.md names every permission the identity workflow asks for", () => {
  const workflow = read("..", "..", "workflows", "identity.yml");
  const asked = [
    ...workflow.matchAll(/^ {10}permission-([a-z-]+): write$/gmu),
  ].map((found) => found[1].replaceAll("-", " "));
  assert.ok(asked.length > 0);
  const text = read("..", "..", "..", "RELEASING.md");
  const sentence = /It asks only for ([^.]*?) write on this repository/u.exec(
    text,
  );
  assert.deepEqual(sentence[1].split(" and ").sort(), asked.sort());
});
