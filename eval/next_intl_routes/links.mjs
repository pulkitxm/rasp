import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { randomConfig, randomFrom } from "./cases.mjs";
import { resolveFrom } from "./hooks.mjs";
import { writeProject } from "./project.mjs";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: {
    packages: { type: "string", default: "." },
    configs: { type: "string", default: "200" },
    links: { type: "string", default: "100" },
    seed: { type: "string", default: "1" },
    show: { type: "string", default: "2" },
  },
});
const packages = resolve(options.packages);
const stub = new URL("./next-stubs.mjs", import.meta.url).href;
await resolveFrom(packages, { "next/navigation": stub, "next/link": stub });
const { formatUrl } = createRequire(`${packages}/package.json`)(
  "next/dist/shared/lib/router/utils/format-url.js",
);
const { calls, place } = await import(stub);
const { createElement } = await import("react");
const { renderToStaticMarkup } = await import("react-dom/server");
const { NextIntlClientProvider } = await import("next-intl");
const { createNavigation } = await import("next-intl/navigation");
const work = mkdtempSync(join(tmpdir(), "links-"));
const cookies = [];
globalThis.document = {
  set cookie(text) {
    cookies.push(text);
  },
};

const plain = [
  "/",
  "/about",
  "/über-uns",
  "/news/a",
  "/shop",
  "/unknown",
  "/a%20b",
  "about",
  "?a=1",
  "#top",
  "/?a=1",
  "/about?a=1&b=2",
  "/about#top",
  "mailto:a@b.example",
  "https://other.example/x",
  "HTTPS://other.example",
  "",
  "/en",
  "/de/about",
];
const crafted = [
  "//evil.example",
  "/\\evil.example",
  "/\t/evil.example",
  "\\\\evil.example",
  "///evil.example/x",
  "/\n//evil.example",
];
const queries = [
  undefined,
  undefined,
  { a: 1, b: "x y", c: true },
  { a: ["1", "2"] },
  {},
  "a=1",
  "?a=1",
  "",
];
const words = ["a", "7", 7, "ü ber", "%C3%BC", "x.y", "it's", "a+b"];

function randomHref({ pick, isChosen }, routing) {
  if (!routing.pathnames)
    return isChosen(0.6)
      ? pick(isChosen(0.2) ? crafted : plain)
      : { pathname: pick(plain.slice(0, 7)), query: pick(queries) };
  const route = pick([
    ...Object.keys(routing.pathnames),
    "/unknown",
    "/unknown/x",
  ]);
  const params = Object.fromEntries(
    Array.from(
      route.matchAll(/\[(\[?\.\.\.)?([^\]]+)\]/g),
      ([, dots, name]) => [
        name,
        dots ? [pick(words), pick(words)] : pick(words),
      ],
    ),
  );
  if (route.includes("[[") && isChosen(0.5))
    return { pathname: route, query: pick(queries) };
  if (Object.keys(params).length === 0 && isChosen(0.5)) return route;
  return { pathname: route, params, query: pick(queries) };
}

function randomPath(
  { pick, isChosen },
  { locales, localePrefix: { prefixes = {} } },
) {
  const start = isChosen(0.6)
    ? pick([
        ...locales.map((locale) => `/${locale}`),
        ...Object.values(prefixes),
      ])
    : "";
  const rest = pick([
    "",
    "/about",
    "/%C3%BCber-uns",
    "/sobre",
    "/store",
    "/news/a",
    "/neuigkeiten/a",
    "/neuigkeiten/im/05/2024",
    "/hilfe/a/b",
    "/finden",
    "/finden/x",
    "/nutzer/1/2",
    "/nowhere",
    "/news/%20x",
  ]);
  return `${start}${rest}` || "/";
}

const text = (href) => (typeof href === "string" ? href : formatUrl(href));
const tidyCookie = (cookie) =>
  cookie
    .split(";")
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) =>
      /^NEXT_LOCALE|^LANGUAGE/.test(part) ? part : part.toLowerCase(),
    )
    .sort()
    .join("; ");

function outcome(run) {
  calls.length = 0;
  cookies.length = 0;
  try {
    const value = run();
    const shown = calls.map(([name, first, second]) =>
      name === "link"
        ? [
            name,
            text(first.href),
            first.hrefLang ?? null,
            first.prefetch ?? null,
          ]
        : [name, text(first), JSON.stringify(second ?? {})],
    );
    return { value: value ?? null, shown, cookies: cookies.map(tidyCookie) };
  } catch (error) {
    return {
      error: /needs a value|Insufficient params/.test(String(error))
        ? "missing param"
        : String(error),
    };
  }
}

function inside(Provider, props, use) {
  let result;
  const Inner = () => {
    result = use();
    return null;
  };
  renderToStaticMarkup(createElement(Provider, props, createElement(Inner)));
  return result;
}

const isCrafted = (href) =>
  /^[\\/][\t\n\r]*[\\/]|^\\/.test(
    typeof href === "string" ? href : href.pathname,
  );
const withoutStartSlash = (value) =>
  JSON.stringify(value).replace(/\/(?=[?#])/g, "");

function reasonFor(
  kind,
  { href, locale, target, routing },
  theirs,
  ours,
  theirsWithoutTarget,
) {
  const other = JSON.stringify(ours);
  if (href !== undefined && kind !== "path" && isCrafted(href))
    return /"(?:https?:)?[\\/]{2}|"\\\\|"\/[\\\t\n]/.test(other)
      ? undefined
      : "a path that names another host stays on the site";
  if (
    typeof href === "string" &&
    kind !== "path" &&
    /^(?:[a-z]+:|[a-z])/i.test(href) &&
    other.includes(JSON.stringify(href))
  )
    return "an address that is not a path of the site gets no language in front";
  if (target === locale && JSON.stringify(theirsWithoutTarget()) === other)
    return "a link to the language of the page has no extra prefix";
  if (
    kind === "router" &&
    theirs.shown?.[0]?.[0] === "prefetch" &&
    JSON.stringify({ ...theirs, cookies: [] }) === other
  )
    return "prefetch does not set the cookie";
  if (
    kind === "path" &&
    Object.hasOwn(routing.pathnames ?? {}, ours.value) &&
    !theirs.value.includes("[")
  )
    return "the inner path of a page is recognised while it is rendered";
  if (withoutStartSlash(theirs) === withoutStartSlash(ours))
    return "no slash before the hash of a start page";
  return undefined;
}

const random = randomFrom(Number(options.seed));
const { pick } = random;
const totals = { compared: 0, equal: 0, known: {}, different: 0 };
for (let at = 0; at < Number(options.configs); at += 1) {
  const { routing, basePath, trailingSlash } = randomConfig(random);
  const folder = join(work, String(at));
  writeProject(folder, routing);
  const flag = trailingSlash ? "true" : "";
  Object.assign(process.env, {
    __NEXT_TRAILING_SLASH: flag,
    _next_intl_trailing_slash: flag,
    __NEXT_ROUTER_BASEPATH: basePath,
    _next_intl_base_path: basePath,
  });
  const own = await import(pathToFileURL(join(folder, "client.tsx")).href);
  const next = createNavigation(routing);
  const providers = (locale) => [
    [next, NextIntlClientProvider, { locale, messages: {}, timeZone: "UTC" }],
    [own, own.I18nProvider, { locale, messages: {} }],
  ];
  for (let count = 0; count < Number(options.links); count += 1) {
    const locale = pick(routing.locales);
    const target = pick([undefined, undefined, ...routing.locales]);
    const href = randomHref(random, routing);
    const path = randomPath(random, routing);
    const move = pick(["push", "replace", "prefetch"]);
    const forcePrefix = pick([undefined, true]);
    place.pathname = path;
    const runs = {
      getPathname: ([api]) => api.getPathname({ href, locale, forcePrefix }),
      redirect: ([api]) => void api.redirect({ href, locale, forcePrefix }),
      link: ([{ Link }, Provider, props], target) =>
        void renderToStaticMarkup(
          createElement(
            Provider,
            props,
            createElement(Link, { href, ...(target && { locale: target }) }),
          ),
        ),
      router: ([{ useRouter }, Provider, props], target) =>
        void inside(Provider, props, () => useRouter())[move](href, {
          ...(target && { locale: target }),
          scroll: false,
        }),
      path: ([{ usePathname }, Provider, props]) =>
        inside(Provider, props, () => usePathname()),
    };
    for (const [kind, run] of Object.entries(runs)) {
      const [theirs, ours] = providers(locale).map((each) =>
        outcome(() => run(each, target)),
      );
      totals.compared += 1;
      if (JSON.stringify(theirs) === JSON.stringify(ours)) {
        totals.equal += 1;
        continue;
      }
      const reason = reasonFor(
        kind,
        { href, locale, target, routing },
        theirs,
        ours,
        () => outcome(() => run(providers(locale)[0])),
      );
      if (reason) totals.known[reason] = (totals.known[reason] ?? 0) + 1;
      else if ((totals.different += 1) <= Number(options.show))
        print(
          JSON.stringify({
            kind,
            routing,
            basePath,
            trailingSlash,
            locale,
            target,
            href,
            path,
            forcePrefix,
            nextIntl: theirs,
            rasp: ours,
          }),
        );
    }
  }
}
rmSync(work, { recursive: true, force: true });
print(JSON.stringify({ seed: Number(options.seed), ...totals }));
process.exitCode = totals.different > 0 ? 1 : 0;
