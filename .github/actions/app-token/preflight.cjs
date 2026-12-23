"use strict";

const crypto = require("node:crypto");
const fs = require("node:fs");

const LEVELS = { read: 1, write: 2, admin: 3 };
const PERMISSIONS = [
  "actions",
  "checks",
  "contents",
  "issues",
  "pull_requests",
  "workflows",
];
const ATTEMPTS = 3;

function words(value) {
  return (value || "").split(/[\s,]+/u).filter(Boolean);
}

function jwt(clientId, privateKey, now) {
  const part = (value) =>
    Buffer.from(JSON.stringify(value)).toString("base64url");
  const claims = { iat: now - 60, exp: now + 540, iss: clientId };
  const body = `${part({ alg: "RS256", typ: "JWT" })}.${part(claims)}`;
  const signature = crypto.sign("RSA-SHA256", Buffer.from(body), privateKey);
  return `${body}.${signature.toString("base64url")}`;
}

async function request(url, token, delay) {
  for (let attempt = 1; ; attempt += 1) {
    let status = 0;
    try {
      const response = await fetch(url, {
        headers: {
          accept: "application/vnd.github+json",
          authorization: `Bearer ${token}`,
          "user-agent": "rasp-app-token",
          "x-github-api-version": "2022-11-28",
        },
        signal: AbortSignal.timeout(20_000),
      });
      status = response.status;
      if (status === 200) {
        return { status, body: await response.json() };
      }
      if (status !== 429 && status < 500) {
        return { status };
      }
    } catch {
      status = 0;
    }
    if (attempt === ATTEMPTS) {
      return { status };
    }
    await new Promise((resolve) => {
      setTimeout(resolve, attempt * delay);
    });
  }
}

function answered(status) {
  return status === 0
    ? "GitHub could not be reached"
    : `GitHub answered HTTP ${status}`;
}

async function check(env) {
  const api = (env.GITHUB_API_URL || "https://api.github.com").replace(
    /\/+$/u,
    "",
  );
  const server = (env.GITHUB_SERVER_URL || "https://github.com").replace(
    /\/+$/u,
    "",
  );
  const [owner, current] = (env.GITHUB_REPOSITORY || "/").split("/");
  const name = env.APP_NAME || "the GitHub App";
  const clientId = (env.APP_CLIENT_ID || "").trim();
  const privateKey = (env.APP_PRIVATE_KEY || "").replace(/\\n/gu, "\n").trim();
  const install = env.APP_INSTALL_URL || "";
  const missing = [
    clientId ? "" : "client id",
    privateKey ? "" : "private key",
  ].filter(Boolean);
  if (missing.length > 0) {
    const fork = env.APP_FROM_FORK === "true";
    const why = fork
      ? " (runs for pull requests from forks and from Dependabot get no secrets)"
      : "";
    return {
      ready: false,
      level: fork ? "notice" : "warning",
      reason: `no ${missing.join(" and ")} of ${name} reached this run${why}`,
      link: install,
    };
  }
  let signed;
  try {
    signed = jwt(clientId, privateKey, Math.floor(Date.now() / 1000));
  } catch {
    return {
      ready: false,
      reason: `the private key of ${name} is not a usable RSA private key`,
    };
  }
  const delay = Number(env.APP_RETRY_DELAY_MS || 2000);
  const app = await request(`${api}/app`, signed, delay);
  if (app.status !== 200) {
    const reason =
      app.status === 401 || app.status === 404
        ? `GitHub refused the client id and private key of ${name} (HTTP ${app.status})`
        : `${answered(app.status)} when asked about ${name}`;
    return { ready: false, reason, link: install };
  }
  const slug = String(app.body.slug);
  const repositories = words(env.APP_REPOSITORIES);
  const wanted = PERMISSIONS.map((key) => [
    key,
    env[`APP_PERMISSION_${key.toUpperCase()}`] || "",
  ]).filter(([, level]) => level);
  for (const repository of repositories.length > 0 ? repositories : [current]) {
    const where = `${owner}/${repository}`;
    const found = await request(
      `${api}/repos/${where}/installation`,
      signed,
      delay,
    );
    if (found.status === 404) {
      return {
        ready: false,
        reason: `the GitHub App ${slug} is not installed on ${where}`,
        link: `${server}/apps/${slug}/installations/new`,
      };
    }
    if (found.status !== 200) {
      return {
        ready: false,
        reason: `${answered(found.status)} for the installation of ${slug} on ${where}`,
      };
    }
    const link = found.body.html_url;
    if (found.body.suspended_at) {
      return {
        ready: false,
        reason: `the installation of ${slug} on ${where} is suspended`,
        link,
      };
    }
    const lacking = wanted.filter(
      ([key, level]) =>
        (LEVELS[found.body.permissions?.[key]] || 0) < (LEVELS[level] || 3),
    );
    if (lacking.length > 0) {
      const list = lacking
        .map(([key, level]) => `${key.replace("_", " ")}: ${level}`)
        .join(", ");
      return {
        ready: false,
        reason: `the installation of ${slug} on ${where} lacks ${list}`,
        link,
      };
    }
  }
  return { ready: true, slug };
}

function oneLine(text) {
  return String(text).replace(/[\r\n]+/gu, " ");
}

function command(text) {
  return oneLine(text).replace(/%/gu, "%25");
}

function report(env, result) {
  const instead =
    env.APP_INSTEAD ||
    "This job writes with its GITHUB_TOKEN, as github-actions[bot], instead.";
  const link = result.link
    ? ` Install it or grant access at ${result.link}`
    : "";
  const message = `Not acting as the GitHub App: ${result.reason}. ${instead}${link}`;
  const level = result.level || "warning";
  process.stdout.write(
    `::${level} title=GitHub App not used::${command(message)}\n`,
  );
  if (env.GITHUB_STEP_SUMMARY) {
    fs.appendFileSync(
      env.GITHUB_STEP_SUMMARY,
      `> [!WARNING]\n> ${oneLine(message)}\n\n`,
    );
  }
}

function outputs(env, values) {
  if (!env.GITHUB_OUTPUT) {
    return;
  }
  const lines = Object.entries(values).map(
    ([key, value]) => `${key}=${oneLine(value)}\n`,
  );
  fs.appendFileSync(env.GITHUB_OUTPUT, lines.join(""));
}

async function main(env, mode) {
  if (mode === "refused") {
    report(env, {
      reason: `GitHub created no token for ${env.APP_SLUG || "the app"}, see the error of the step before`,
      link: env.APP_INSTALL_URL,
    });
    return;
  }
  const result = await check(env);
  if (!result.ready) {
    report(env, result);
  }
  outputs(env, { ready: String(result.ready), slug: result.slug || "" });
}

if (require.main === module) {
  main(process.env, process.argv[2]).catch((error) => {
    report(process.env, {
      reason: `the check of the app failed (${error.name})`,
    });
    outputs(process.env, { ready: "false", slug: "" });
  });
}

module.exports = { check };
