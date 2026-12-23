"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");

const action = fs.readFileSync(path.join(__dirname, "action.yml"), "utf8");
const preflight = fs.readFileSync(
  path.join(__dirname, "preflight.cjs"),
  "utf8",
);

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
