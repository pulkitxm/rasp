"use strict";

const fs = require("node:fs");

const LABEL = "identity-check";
const TITLE = "GitHub identity check";

async function call(env, method, route, body) {
  const response = await fetch(
    `${env.GITHUB_API_URL || "https://api.github.com"}${route}`,
    {
      method,
      headers: {
        accept: "application/vnd.github+json",
        authorization: `Bearer ${env.GH_TOKEN}`,
        "content-type": "application/json",
        "user-agent": "rasp-app-token",
        "x-github-api-version": "2022-11-28",
      },
      body: body && JSON.stringify(body),
      signal: AbortSignal.timeout(20_000),
    },
  );
  const text = await response.text();
  if (!response.ok && !(method === "GET" && response.status === 404)) {
    throw new Error(
      `${method} ${route} answered HTTP ${response.status}: ${text.slice(0, 300)}`,
    );
  }
  return { status: response.status, body: text ? JSON.parse(text) : undefined };
}

async function testIssue(env, repository) {
  const asked = (env.ISSUE || "").trim();
  if (asked) {
    if (!/^[0-9]+$/u.test(asked)) {
      throw new Error("the issue to comment on is a number");
    }
    return Number(asked);
  }
  const listed = await call(
    env,
    "GET",
    `/repos/${repository}/issues?state=all&labels=${LABEL}&per_page=100`,
  );
  const found = listed.body.find(
    (issue) => !issue.pull_request && issue.title === TITLE,
  );
  if (found) {
    return found.number;
  }
  const created = await call(env, "POST", `/repos/${repository}/issues`, {
    title: TITLE,
    labels: [LABEL],
    body: "The GitHub identity workflow posts a comment here and deletes it again, to see who GitHub says wrote it.",
  });
  const { number } = created.body;
  await call(env, "PATCH", `/repos/${repository}/issues/${number}`, {
    state: "closed",
  });
  return number;
}

async function main(env) {
  const repository = env.GITHUB_REPOSITORY;
  const expected = env.EXPECTED_IDENTITY;
  const issue = await testIssue(env, repository);
  const run = `${env.GITHUB_SERVER_URL}/${repository}/actions/runs/${env.GITHUB_RUN_ID}`;
  const posted = await call(
    env,
    "POST",
    `/repos/${repository}/issues/${issue}/comments`,
    {
      body: `Identity check of ${run}. This comment is deleted right away.`,
    },
  );
  const comment = `/repos/${repository}/issues/comments/${posted.body.id}`;
  let author;
  try {
    author = (await call(env, "GET", comment)).body.user.login;
  } finally {
    await call(env, "DELETE", comment);
  }
  const gone = (await call(env, "GET", comment)).status === 404;
  const how =
    env.USES_APP === "true"
      ? "the token of the GitHub App"
      : "the workflow's GITHUB_TOKEN, because the GitHub App was not used";
  const line = `Posted and deleted a comment on issue #${issue} as \`${author}\`, with ${how}.`;
  process.stdout.write(`${line.replaceAll("`", "")}\n`);
  if (env.GITHUB_STEP_SUMMARY) {
    fs.appendFileSync(
      env.GITHUB_STEP_SUMMARY,
      `### GitHub identity\n\n${line}\n`,
    );
  }
  if (!gone) {
    throw new Error(`the comment on issue #${issue} was not deleted`);
  }
  if (author !== expected) {
    throw new Error(`the comment was written by ${author}, not by ${expected}`);
  }
}

main(process.env).catch((error) => {
  process.stdout.write(
    `::error title=GitHub identity::${error.message.replace(/[\r\n]+/gu, " ")}\n`,
  );
  process.exitCode = 1;
});
