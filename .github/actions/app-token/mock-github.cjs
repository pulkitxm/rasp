"use strict";

const { spawn } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");

const keys = crypto.generateKeyPairSync("rsa", {
  modulusLength: 2048,
  privateKeyEncoding: { type: "pkcs1", format: "pem" },
  publicKeyEncoding: { type: "spki", format: "pem" },
});

function signedBy(token, issuer) {
  const [header, claims, signature] = String(token).split(".");
  if (!signature) {
    return false;
  }
  const body = Buffer.from(`${header}.${claims}`);
  const read = JSON.parse(Buffer.from(claims, "base64url"));
  const now = Math.floor(Date.now() / 1000);
  return (
    crypto.verify(
      "RSA-SHA256",
      body,
      keys.publicKey,
      Buffer.from(signature, "base64url"),
    ) &&
    read.iss === issuer &&
    read.iat <= now &&
    read.exp > now &&
    read.exp - read.iat <= 600
  );
}

async function serve(t, answer) {
  const seen = [];
  const server = http.createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const sent = Buffer.concat(chunks).toString();
      const asked = {
        method: request.method,
        url: request.url,
        token: (request.headers.authorization || "").replace("Bearer ", ""),
        body: sent ? JSON.parse(sent) : undefined,
      };
      seen.push(asked);
      const [status, body] = answer(asked) || [404, { message: "Not Found" }];
      response.writeHead(status, { "content-type": "application/json" });
      response.end(body === undefined ? "" : JSON.stringify(body));
    });
  });
  await new Promise((resolve) => {
    server.listen(0, "127.0.0.1", resolve);
  });
  t.after(() => server.close());
  return { url: `http://127.0.0.1:${server.address().port}`, seen };
}

async function run(t, script, env, argv = []) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "rasp-app-token-"));
  t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
  const files = {
    GITHUB_OUTPUT: path.join(directory, "output"),
    GITHUB_STEP_SUMMARY: path.join(directory, "summary"),
  };
  for (const file of Object.values(files)) {
    fs.writeFileSync(file, "");
  }
  const clean = Object.fromEntries(
    Object.entries(process.env).filter(
      ([key]) => !/^(APP_|GITHUB_|GH_)|_proxy$/iu.test(key),
    ),
  );
  const child = spawn(process.execPath, [script, ...argv], {
    env: { ...clean, ...files, ...env },
  });
  let out = "";
  child.stdout.on("data", (chunk) => {
    out += chunk;
  });
  child.stderr.on("data", (chunk) => {
    out += chunk;
  });
  const status = await new Promise((resolve) => {
    child.on("close", resolve);
  });
  const outputs = Object.fromEntries(
    fs
      .readFileSync(files.GITHUB_OUTPUT, "utf8")
      .split("\n")
      .filter(Boolean)
      .map((line) => [
        line.slice(0, line.indexOf("=")),
        line.slice(line.indexOf("=") + 1),
      ]),
  );
  return {
    status,
    out,
    outputs,
    summary: fs.readFileSync(files.GITHUB_STEP_SUMMARY, "utf8"),
  };
}

module.exports = { keys, run, serve, signedBy };
