import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { randomConfig, randomFrom, randomRequest } from "./cases.mjs";
import { resolveFrom } from "./hooks.mjs";
import { writeProject } from "./project.mjs";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: {
    packages: { type: "string", default: "." },
    configs: { type: "string", default: "200" },
    requests: { type: "string", default: "100" },
    seed: { type: "string", default: "1" },
    show: { type: "string", default: "2" },
  },
});
await resolveFrom(resolve(options.packages));
const { NextRequest } = await import("next/server");
const { default: createMiddleware } = await import("next-intl/middleware");
const work = mkdtempSync(join(tmpdir(), "routes-"));

const now = Date.now();
Date.now = () => now;

function answer(handle, { url, headers }, { basePath, trailingSlash }) {
  let request;
  try {
    request = new NextRequest(url, {
      headers,
      nextConfig: { basePath, trailingSlash },
    });
  } catch {
    return undefined;
  }
  let response;
  try {
    response = handle(request);
  } catch (error) {
    return { error: String(error) };
  }
  const get = (name) => response.headers.get(name);
  const rewrite = get("x-middleware-rewrite");
  const isSame = rewrite !== null && plain(rewrite) === plain(url);
  return {
    status: response.status,
    location: get("location"),
    rewrite: isSame || rewrite === null ? null : plain(rewrite),
    language:
      get("x-middleware-request-x-next-intl-locale") ??
      get("x-middleware-request-x-i18n-locale"),
    cookie: response.headers.getSetCookie().join("\n") || null,
    link: get("link"),
  };
}

function plain(url) {
  const { origin, pathname, search } = new URL(url);
  return `${origin}${pathname.replace(/(.)\/$/, "$1")}${search}`;
}

function reasonFor(theirs, ours, { url, headers }, setting, theirHandle) {
  const { origin, pathname, search } = new URL(url);
  const tidy = `${origin}${pathname.replace(/\/{2,}/g, "/")}${search}`;
  const isTheirsWithoutLink =
    JSON.stringify({ ...theirs, link: null }) ===
    JSON.stringify({ ...ours, link: null });
  if (
    tidy !== url &&
    isTheirsWithoutLink &&
    answer(theirHandle, { url: tidy, headers }, setting).link === ours.link
  )
    return "no doubled slashes in the Link header";
  if (theirs.location === null) return undefined;
  if (plain(theirs.location) === plain(tidy))
    return "next-intl redirects to the same address for ever";
  if (ours.location === null || theirs.cookie !== ours.cookie) return undefined;
  const second = answer(
    theirHandle,
    { url: theirs.location, headers },
    setting,
  );
  const isRecased =
    plain(theirs.location).toLowerCase() === plain(tidy).toLowerCase();
  return isRecased && second?.location === ours.location
    ? "one redirect instead of two when the language is written in other letters"
    : undefined;
}

const random = randomFrom(Number(options.seed));
const known = {};
const kinds = {};
const shown = {};
let compared = 0;
let equal = 0;
let different = 0;
for (let at = 0; at < Number(options.configs); at += 1) {
  const config = randomConfig(random);
  const folder = join(work, String(at));
  writeProject(folder, config.routing);
  const flag = config.trailingSlash ? "true" : "";
  Object.assign(process.env, {
    __NEXT_TRAILING_SLASH: flag,
    _next_intl_trailing_slash: flag,
    __NEXT_ROUTER_BASEPATH: config.basePath,
    _next_intl_base_path: config.basePath,
  });
  const { proxy } = await import(pathToFileURL(join(folder, "proxy.ts")).href);
  const middleware = createMiddleware(config.routing);
  for (let count = 0; count < Number(options.requests); count += 1) {
    const request = randomRequest(random, config);
    const theirs = answer(middleware, request, config);
    if (theirs === undefined) continue;
    const ours = answer(proxy, request, config);
    compared += 1;
    const kind = theirs.location
      ? "redirect"
      : theirs.rewrite
        ? "rewrite"
        : "next";
    kinds[kind] = (kinds[kind] ?? 0) + 1;
    if (JSON.stringify(theirs) === JSON.stringify(ours)) {
      equal += 1;
      continue;
    }
    const reason = reasonFor(theirs, ours, request, config, middleware);
    if (reason) {
      known[reason] = (known[reason] ?? 0) + 1;
      continue;
    }
    different += 1;
    const names = Object.keys({ ...theirs, ...ours }).filter(
      (name) => theirs[name] !== ours[name],
    );
    const kindOf = names.join(" ");
    shown[kindOf] = (shown[kindOf] ?? 0) + 1;
    if (shown[kindOf] > Number(options.show)) continue;
    const changed = Object.fromEntries(
      names.map((name) => [name, { nextIntl: theirs[name], rasp: ours[name] }]),
    );
    print(JSON.stringify({ config, request, changed }));
  }
}
rmSync(work, { recursive: true, force: true });
print(
  JSON.stringify({
    seed: Number(options.seed),
    configs: Number(options.configs),
    compared,
    kinds,
    equal,
    known,
    different,
    shown,
  }),
);
process.exitCode = different > 0 ? 1 : 0;
