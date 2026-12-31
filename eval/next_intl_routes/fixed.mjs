import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { randomConfig, randomFrom, randomRequest } from "./cases.mjs";
import { resolveFrom } from "./hooks.mjs";
import { writeProject } from "./project.mjs";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: { record: { type: "string" } },
});
const list = new URL("./fixed.json", import.meta.url);
const stub = new URL("./server-stub.mjs", import.meta.url).href;
const work = mkdtempSync(join(tmpdir(), "fixed-"));

function setEnvironment({ basePath, trailingSlash }) {
  const flag = trailingSlash ? "true" : "";
  Object.assign(process.env, {
    __NEXT_TRAILING_SLASH: flag,
    _next_intl_trailing_slash: flag,
    __NEXT_ROUTER_BASEPATH: basePath,
    _next_intl_base_path: basePath,
  });
}

function answer(response) {
  const get = (name) => response.headers.get(name);
  const cookie = response.headers
    .getSetCookie()[0]
    ?.split("; ")
    .filter((part) => !part.startsWith("Expires="));
  return {
    status: response.status,
    location: get("location"),
    rewrite: get("x-middleware-rewrite")?.replace(/\/(?=$|\?)/, "") ?? null,
    language:
      get("x-middleware-request-x-next-intl-locale") ??
      get("x-middleware-request-x-i18n-locale"),
    cookie:
      cookie
        ?.map((part) => part.toLowerCase())
        .sort()
        .join("; ") ?? null,
    link: get("link"),
  };
}

async function ownProject(at, routing) {
  const folder = join(work, String(at));
  writeProject(folder, routing);
  const load = (name) => import(pathToFileURL(join(folder, name)).href);
  return { ...(await load("proxy.ts")), ...(await load("routing.ts")) };
}

async function record(packages) {
  await resolveFrom(resolve(packages));
  const { NextRequest } = await import("next/server");
  const { default: createMiddleware } = await import("next-intl/middleware");
  const random = randomFrom(7);
  const groups = [];
  for (let at = 0; at < 24; at += 1) {
    const config = randomConfig(random);
    setEnvironment(config);
    const { proxy } = await ownProject(at, config.routing);
    const middleware = createMiddleware(config.routing);
    const requests = [];
    while (requests.length < 8) {
      const { url, headers } = randomRequest(random, config);
      const run = (handle) =>
        answer(handle(new NextRequest(url, { headers, nextConfig: config })));
      const expected = run(middleware);
      if (
        new URL(url).pathname.includes("//") ||
        JSON.stringify(run(proxy)) !== JSON.stringify(expected)
      )
        continue;
      requests.push({ url, headers, expected });
    }
    groups.push({ config, requests });
  }
  writeFileSync(list, `${JSON.stringify(groups)}\n`);
}

const outside = [
  "//evil.example",
  "/\\evil.example",
  "///evil.example/x",
  "/.//evil.example",
  "/%5Cevil.example",
  "/%2F%2Fevil.example",
  "/en//evil.example",
  "/EN//evil.example",
  "/en/\\evil.example",
  "/de//evil.example/about",
];
const hrefs = [
  "//evil.example",
  "/\\evil.example",
  "\\\\evil.example",
  "/\t/evil.example",
  "/\n\\evil.example",
  "///evil.example",
];

async function check() {
  await resolveFrom(work, { "next/server": stub });
  const { NextRequest } = await import(stub);
  let count = 0;
  for (const [at, { config, requests }] of JSON.parse(
    readFileSync(list, "utf8"),
  ).entries()) {
    setEnvironment(config);
    const { proxy, getPathname, routeAt } = await ownProject(
      at,
      config.routing,
    );
    const { basePath, routing } = config;
    for (const { url, headers, expected } of requests) {
      assert.deepEqual(
        answer(proxy(new NextRequest(url, { headers, basePath }))),
        expected,
        JSON.stringify({ config, url, headers }),
      );
      count += 1;
    }
    const hosts = [
      "one.example",
      ...(routing.domains ?? []).map(({ domain }) => domain),
    ];
    for (const path of outside) {
      for (const cookie of [undefined, ...routing.locales]) {
        const headers = {
          host: "one.example",
          "x-forwarded-host": "evil.example",
          ...(cookie && { cookie: `NEXT_LOCALE=${cookie}` }),
        };
        const { location, rewrite } = answer(
          proxy(
            new NextRequest(`http://one.example${basePath}${path}`, {
              headers,
              basePath,
            }),
          ),
        );
        for (const shown of [location, rewrite])
          assert(
            shown === null ||
              (hosts.includes(new URL(shown).host) &&
                !new URL(shown).pathname.includes("//")),
            `${path} leads to ${shown}`,
          );
        count += 1;
      }
    }
    for (const locale of routing.locales) {
      for (const href of hrefs) {
        for (const forcePrefix of [false, true])
          assert.equal(
            new URL(
              getPathname({ href, locale, forcePrefix }),
              "http://one.example",
            ).host,
            "one.example",
          );
        count += 1;
      }
      assert.equal(
        new URL(
          routeAt(`/${locale}//evil.example`, locale),
          "http://one.example",
        ).host,
        "one.example",
      );
    }
  }
  print(`${count} requests and links are right`);
}

try {
  await (options.record === undefined ? check() : record(options.record));
} finally {
  rmSync(work, { recursive: true, force: true });
}
