"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const test = require("node:test");
const { run, serve } = require("./mock-github.cjs");

const SCRIPT = path.join(__dirname, "identity.cjs");

function github(login, { issues = [], keep = false } = {}) {
  const state = { comment: undefined, issues: [...issues] };
  return ({ method, url, body }) => {
    if (method === "GET" && url.startsWith("/repos/owner/rasp/issues?")) {
      const label = new URL(url, "http://mock").searchParams.get("labels");
      const labelled = (issue) => (issue.labels || []).includes(label);
      return [200, label ? state.issues.filter(labelled) : state.issues];
    }
    if (method === "POST" && url === "/repos/owner/rasp/issues") {
      state.issues.push({ number: 5, title: body.title, labels: body.labels });
      return [201, { number: 5 }];
    }
    if (method === "PATCH") {
      return [200, {}];
    }
    if (method === "POST" && url.endsWith("/comments")) {
      state.comment = { id: 9, user: { login } };
      return [201, state.comment];
    }
    if (url === "/repos/owner/rasp/issues/comments/9") {
      if (method === "DELETE") {
        state.comment = keep ? state.comment : undefined;
        return [204];
      }
      return state.comment ? [200, state.comment] : undefined;
    }
    return undefined;
  };
}

function env(url, extra = {}) {
  return {
    GH_TOKEN: "token-that-must-not-show",
    GITHUB_API_URL: url,
    GITHUB_REPOSITORY: "owner/rasp",
    GITHUB_SERVER_URL: "https://github.com",
    GITHUB_RUN_ID: "1",
    EXPECTED_IDENTITY: "rasp-cli[bot]",
    USES_APP: "true",
    ...extra,
  };
}

const calls = (server) =>
  server.seen.map(({ method, url }) => `${method} ${url.split("?")[0]}`);

test("creates and closes the test issue once, then posts and deletes on it", async (t) => {
  const server = await serve(t, github("rasp-cli[bot]"));
  const result = await run(t, SCRIPT, env(server.url));
  assert.equal(result.status, 0, result.out);
  assert.ok(
    result.out.includes("as rasp-cli[bot], with the token of the GitHub App"),
    result.out,
  );
  assert.ok(result.summary.includes("as `rasp-cli[bot]`"), result.summary);
  assert.ok(!`${result.out}${result.summary}`.includes("must-not-show"));
  assert.deepEqual(calls(server), [
    "GET /repos/owner/rasp/issues",
    "POST /repos/owner/rasp/issues",
    "PATCH /repos/owner/rasp/issues/5",
    "POST /repos/owner/rasp/issues/5/comments",
    "DELETE /repos/owner/rasp/issues/comments/9",
    "GET /repos/owner/rasp/issues/comments/9",
  ]);
  const again = await run(t, SCRIPT, env(server.url));
  assert.equal(again.status, 0, again.out);
  assert.equal(
    calls(server).filter((call) => call === "POST /repos/owner/rasp/issues")
      .length,
    1,
  );
});

test("passes and names the fallback before the app is installed", async (t) => {
  const server = await serve(t, github("github-actions[bot]"));
  const result = await run(
    t,
    SCRIPT,
    env(server.url, {
      EXPECTED_IDENTITY: "github-actions[bot]",
      USES_APP: "false",
      ISSUE: "3",
    }),
  );
  assert.equal(result.status, 0, result.out);
  assert.ok(result.out.includes("issue #3 as github-actions[bot]"), result.out);
  assert.ok(
    result.out.includes("because the GitHub App was not used"),
    result.out,
  );
});

test("fails when GitHub names another author, after deleting the comment", async (t) => {
  const server = await serve(
    t,
    github("someone", { issues: [{ number: 2, title: "x" }] }),
  );
  const result = await run(t, SCRIPT, env(server.url, { ISSUE: "2" }));
  assert.equal(result.status, 1, result.out);
  assert.ok(
    result.out.includes("written by someone, not by rasp-cli[bot]"),
    result.out,
  );
  assert.ok(
    calls(server).includes("DELETE /repos/owner/rasp/issues/comments/9"),
  );
});

test("fails when the comment stays", async (t) => {
  const server = await serve(t, github("rasp-cli[bot]", { keep: true }));
  const result = await run(t, SCRIPT, env(server.url, { ISSUE: "2" }));
  assert.equal(result.status, 1, result.out);
  assert.ok(result.out.includes("was not deleted"), result.out);
});

test("refuses an issue that is not a number without calling GitHub", async (t) => {
  const server = await serve(t, github("rasp-cli[bot]"));
  const result = await run(t, SCRIPT, env(server.url, { ISSUE: "1/../.." }));
  assert.equal(result.status, 1, result.out);
  assert.deepEqual(server.seen, []);
});
