"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const test = require("node:test");
const { keys, run, serve, signedBy } = require("./mock-github.cjs");

const SCRIPT = path.join(__dirname, "preflight.cjs");
const GRANTED = {
  checks: "write",
  contents: "write",
  pull_requests: "read",
  metadata: "read",
};

function github(installations) {
  return ({ url, token }) => {
    if (!signedBy(token, "Iv1.client")) {
      return [401, { message: "Bad credentials" }];
    }
    if (url === "/app") {
      return [200, { slug: "rasp-cli" }];
    }
    const name = /^\/repos\/owner\/([^/]+)\/installation$/u.exec(url)?.[1];
    const found = installations[name];
    return found
      ? [200, { html_url: "https://example.test/installations/7", ...found }]
      : undefined;
  };
}

function env(url, extra = {}) {
  return {
    APP_CLIENT_ID: "Iv1.client",
    APP_PRIVATE_KEY: keys.privateKey,
    APP_NAME: "rasp-cli",
    APP_CONFIGURE: "Set the variable and the secret.",
    APP_PERMISSION_CHECKS: "write",
    APP_RETRY_DELAY_MS: "1",
    GITHUB_API_URL: url,
    GITHUB_REPOSITORY: "owner/rasp",
    ...extra,
  };
}

function withoutSecrets(result, server) {
  const shown = `${result.out}\n${result.summary}\n${JSON.stringify(result.outputs)}`;
  for (const line of keys.privateKey
    .split("\n")
    .filter((text) => text.length > 20)) {
    assert.ok(!shown.includes(line), "the private key was printed");
  }
  for (const { token } of server.seen) {
    assert.ok(
      !token || !shown.includes(token.split(".")[2] || token),
      "a token was printed",
    );
  }
}

test("an installed app with the permissions asked for is ready and says nothing", async (t) => {
  const server = await serve(t, github({ rasp: { permissions: GRANTED } }));
  const result = await run(t, SCRIPT, env(server.url));
  assert.equal(result.status, 0, result.out);
  assert.deepEqual(result.outputs, { ready: "true", slug: "rasp-cli" });
  assert.equal(result.out, "");
  assert.equal(result.summary, "");
  withoutSecrets(result, server);
});

test("a missing installation warns, names the repository and links to install", async (t) => {
  const server = await serve(t, github({}));
  const result = await run(t, SCRIPT, env(server.url));
  assert.equal(result.status, 0, result.out);
  assert.equal(result.outputs.ready, "false");
  const expected =
    "Not acting as the GitHub App: the GitHub App rasp-cli is not installed on owner/rasp. This job writes with its GITHUB_TOKEN, as github-actions[bot], instead.";
  assert.match(result.out, /^::warning title=GitHub App not used::/u);
  assert.ok(result.out.includes(expected), result.out);
  assert.ok(
    result.out.includes("https://github.com/apps/rasp-cli/installations/new"),
    result.out,
  );
  assert.ok(!result.out.includes("Set the variable"), result.out);
  assert.ok(result.summary.includes(expected), result.summary);
  withoutSecrets(result, server);
});

test("every repository asked for needs an installation", async (t) => {
  const server = await serve(
    t,
    github({ "homebrew-tap": { permissions: GRANTED } }),
  );
  const result = await run(
    t,
    SCRIPT,
    env(server.url, {
      APP_REPOSITORIES: "homebrew-tap, scoop-bucket",
      APP_PERMISSION_CHECKS: "",
    }),
  );
  assert.ok(
    result.out.includes("is not installed on owner/scoop-bucket"),
    result.out,
  );
  assert.equal(result.outputs.ready, "false");
});

test("a permission the installation lacks is named", async (t) => {
  const server = await serve(t, github({ rasp: { permissions: GRANTED } }));
  const result = await run(
    t,
    SCRIPT,
    env(server.url, {
      APP_PERMISSION_CONTENTS: "read",
      APP_PERMISSION_PULL_REQUESTS: "write",
      APP_PERMISSION_WORKFLOWS: "write",
    }),
  );
  assert.equal(result.outputs.ready, "false");
  assert.ok(
    result.out.includes("lacks pull requests: write, workflows: write."),
    result.out,
  );
  assert.ok(
    result.out.includes("https://example.test/installations/7"),
    result.out,
  );
});

test("a suspended installation is not used", async (t) => {
  const server = await serve(
    t,
    github({
      rasp: { permissions: GRANTED, suspended_at: "2026-01-01T00:00:00Z" },
    }),
  );
  const result = await run(t, SCRIPT, env(server.url));
  assert.ok(result.out.includes("on owner/rasp is suspended"), result.out);
  assert.equal(result.outputs.ready, "false");
});

test("without a client id or key nothing is asked of GitHub", async (t) => {
  const server = await serve(t, github({}));
  const result = await run(t, SCRIPT, env(server.url, { APP_PRIVATE_KEY: "" }));
  assert.ok(
    result.out.includes("no private key of rasp-cli reached this run."),
    result.out,
  );
  assert.match(result.out, /^::warning /u);
  assert.equal(result.outputs.ready, "false");
  assert.deepEqual(server.seen, []);
});

test("a run for a fork gets a notice that says why", async (t) => {
  const server = await serve(t, github({}));
  const result = await run(
    t,
    SCRIPT,
    env(server.url, {
      APP_CLIENT_ID: "",
      APP_PRIVATE_KEY: "",
      APP_WITHOUT_SECRETS: "true",
    }),
  );
  assert.match(result.out, /^::notice /u);
  assert.ok(result.out.includes("no client id and private key"), result.out);
  assert.ok(
    result.out.includes("from forks and from Dependabot get no secrets"),
    result.out,
  );
});

test("a fork is told its token may be read-only, whatever the caller does instead", async (t) => {
  const server = await serve(t, github({}));
  const result = await run(
    t,
    SCRIPT,
    env(server.url, {
      APP_PRIVATE_KEY: "",
      APP_WITHOUT_SECRETS: "true",
      APP_INSTEAD: "Doctor posts with the github-token input instead.",
    }),
  );
  assert.ok(result.out.includes("read-only"), result.out);
  assert.ok(!result.out.includes("instead."), result.out);
});

test("a key that is not a key is refused without showing it", async (t) => {
  const server = await serve(t, github({}));
  const result = await run(
    t,
    SCRIPT,
    env(server.url, { APP_PRIVATE_KEY: "not-a-key-s3cret" }),
  );
  assert.equal(result.status, 0, result.out);
  assert.ok(result.out.includes("is not a usable RSA private key"), result.out);
  assert.ok(!result.out.includes("s3cret"), result.out);
  assert.equal(result.outputs.ready, "false");
});

test("a key with escaped newlines signs", async (t) => {
  const server = await serve(t, github({ rasp: { permissions: GRANTED } }));
  const key = keys.privateKey.replace(/\n/gu, "\\n");
  const result = await run(
    t,
    SCRIPT,
    env(server.url, { APP_PRIVATE_KEY: key }),
  );
  assert.equal(result.outputs.ready, "true", result.out);
});

test("a client id of another app is refused", async (t) => {
  const server = await serve(t, github({}));
  const result = await run(
    t,
    SCRIPT,
    env(server.url, { APP_CLIENT_ID: "Iv1.other" }),
  );
  assert.ok(
    result.out.includes("refused the client id and private key"),
    result.out,
  );
  assert.ok(result.out.includes("(HTTP 401)"), result.out);
});

test("a server error is retried and then reported", async (t) => {
  const server = await serve(t, () => [502, { message: "Bad Gateway" }]);
  const result = await run(t, SCRIPT, env(server.url));
  assert.equal(server.seen.length, 3);
  assert.ok(result.out.includes("GitHub answered HTTP 502"), result.out);
  assert.equal(result.outputs.ready, "false");
  withoutSecrets(result, server);
});

test("an unreachable GitHub is reported", async (t) => {
  const result = await run(t, SCRIPT, env("http://127.0.0.1:1"));
  assert.equal(result.status, 0, result.out);
  assert.ok(result.out.includes("GitHub could not be reached"), result.out);
});

test("a refused token is reported with what happens instead", async (t) => {
  const result = await run(
    t,
    SCRIPT,
    { APP_SLUG: "rasp-cli", APP_INSTEAD: "The tap is not updated." },
    ["refused"],
  );
  assert.equal(result.status, 0, result.out);
  assert.ok(result.out.includes("created no token for rasp-cli"), result.out);
  assert.ok(result.out.includes("The tap is not updated."), result.out);
});

test("no install link where installing would not help", async (t) => {
  const server = await serve(t, github({}));
  const unset = await run(t, SCRIPT, env(server.url, { APP_CLIENT_ID: "" }));
  assert.ok(unset.out.includes("Set the variable and the secret."), unset.out);
  const wrong = await run(
    t,
    SCRIPT,
    env(server.url, { APP_CLIENT_ID: "Iv1.other" }),
  );
  assert.ok(wrong.out.includes("Set the variable and the secret."), wrong.out);
  const fork = await run(
    t,
    SCRIPT,
    env(server.url, { APP_PRIVATE_KEY: "", APP_WITHOUT_SECRETS: "true" }),
  );
  assert.ok(fork.out.includes("read-only"), fork.out);
  assert.ok(!fork.out.includes("github-actions[bot]"), fork.out);
  for (const result of [unset, wrong, fork]) {
    assert.ok(!result.out.includes("installations"), result.out);
    assert.ok(!result.out.includes("Set the variable") || result !== fork);
  }
});

test("repositories may carry the owner, as the token action allows", async (t) => {
  const server = await serve(
    t,
    github({ tap: { permissions: GRANTED }, bucket: { permissions: GRANTED } }),
  );
  const result = await run(
    t,
    SCRIPT,
    env(server.url, { APP_REPOSITORIES: "owner/tap,\nbucket" }),
  );
  assert.equal(result.outputs.ready, "true", result.out);
});

test("a rate limit is retried", async (t) => {
  let limited = 2;
  const answer = github({ rasp: { permissions: GRANTED } });
  const server = await serve(t, (asked) => {
    limited -= 1;
    return limited >= 0 ? [429, { message: "slow down" }] : answer(asked);
  });
  const result = await run(t, SCRIPT, env(server.url));
  assert.equal(result.outputs.ready, "true", result.out);
});
