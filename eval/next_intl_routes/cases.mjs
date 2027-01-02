export function randomFrom(seed) {
  let state = seed >>> 0;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
  const pick = (list) => list[Math.floor(next() * list.length)];
  return { next, pick, isChosen: (chance) => next() < chance };
}

const languages = [
  {
    locales: ["en", "de", "pt-BR"],
    defaultLocale: "en",
    prefixes: { de: "/ger", "pt-BR": "/br/pt" },
  },
  {
    locales: ["en-US", "en-GB", "fr-CA", "fr-FR", "zh-Hant", "zh"],
    defaultLocale: "en-US",
    prefixes: {
      "en-US": "/us",
      "en-GB": "/uk",
      "fr-CA": "/ca/fr",
      "fr-FR": "/fr",
    },
  },
  {
    locales: ["de", "en", "sr-Latn", "sr", "ar", "es-419", "es"],
    defaultLocale: "de",
    prefixes: { "sr-Latn": "/sr/latn" },
  },
  { locales: ["ja"], defaultLocale: "ja", prefixes: {} },
];

const pathnamesOf = ([first, second = first, third = second]) => ({
  "/": "/",
  "/about": { [second]: "/über-uns", [third]: "/sobre" },
  "/shop": "/store",
  "/news": { [second]: "/neuigkeiten" },
  "/news/[slug]": {
    [second]: "/neuigkeiten/[slug]",
    [third]: "/noticias/[slug]",
  },
  "/news/just-in": { [second]: "/neuigkeiten/aktuell" },
  "/news/[year]-[month]": { [second]: "/neuigkeiten/im/[month]/[year]" },
  "/docs/[...path]": {
    [first]: "/docs/[...path]",
    [second]: "/hilfe/[...path]",
  },
  "/find/[[...filters]]": { [second]: "/finden/[[...filters]]" },
  "/user/[id]/posts/[post]": { [second]: "/nutzer/[id]/[post]" },
  "/team": { [second]: "/about" },
});

const domainsOf = ([first, second = first, ...rest], mode) => [
  { domain: "one.example", defaultLocale: first, locales: [first] },
  {
    domain: "two.example:8080",
    defaultLocale: second,
    locales: [second, ...rest],
    ...(mode && { localePrefix: mode }),
  },
];

const partly = ([first, second = first]) => [
  { domain: "one.example", defaultLocale: first, locales: [first] },
  { domain: "two.example", defaultLocale: second, locales: [second] },
];

export function randomConfig({ pick, isChosen }) {
  const { locales, defaultLocale, prefixes } = pick(languages);
  const mode = pick(["always", "as-needed", "never"]);
  const domains = pick([
    undefined,
    undefined,
    undefined,
    domainsOf(locales),
    domainsOf(locales, "always"),
    domainsOf(locales, "as-needed"),
    domainsOf(locales, "never"),
    partly(locales),
  ]);
  const distinct = domains?.filter(
    ({ locales: spoken }, at) => at === 0 || spoken[0] !== locales[0],
  );
  return {
    routing: {
      locales,
      defaultLocale,
      localePrefix: {
        mode,
        ...(mode !== "never" && isChosen(0.4) && { prefixes }),
      },
      ...(isChosen(0.5) && { pathnames: pathnamesOf(locales) }),
      ...(distinct && { domains: distinct }),
      localeDetection: isChosen(0.8),
      localeCookie: pick([
        true,
        true,
        true,
        false,
        {
          name: "LANGUAGE",
          maxAge: 31536000,
          sameSite: "strict",
          secure: true,
        },
        { path: "/shop", domain: "example" },
      ]),
      alternateLinks: isChosen(0.85),
    },
    basePath: pick(["", "", "", "/base"]),
    trailingSlash: isChosen(0.25),
  };
}

const plain = [
  "/",
  "/about",
  "/%C3%BCber-uns",
  "/über-uns",
  "/%c3%bcber-uns",
  "/sobre",
  "/shop",
  "/store",
  "/news",
  "/neuigkeiten",
  "/news/a-story",
  "/neuigkeiten/a-story",
  "/noticias/%E4%BD%A0",
  "/news/just-in",
  "/neuigkeiten/just-in",
  "/neuigkeiten/aktuell",
  "/news/2024-05",
  "/news/20-24-05",
  "/neuigkeiten/im/05/2024",
  "/docs",
  "/docs/a",
  "/docs/a/b/c",
  "/hilfe/a/b",
  "/find",
  "/finden",
  "/finden/red/xl",
  "/find/red",
  "/user/7/posts/9",
  "/nutzer/7/9",
  "/team",
  "/unknown",
  "/deep/er/path",
  "/english",
  "/de-at",
  "/a%20b",
  "/a%2Fb",
  "/100%25",
  "/a+b;c=d",
  "/a%2520b",
  "/file.txt",
  "/e%CC%81",
];
const crafted = [
  "//evil.example",
  "//evil.example/about",
  "///evil.example",
  "/\\evil.example",
  "/%5Cevil.example",
  "/%2Fevil.example",
  "/%2F%2Fevil.example",
  "/.//evil.example",
  "/..//evil.example",
  "/%2e%2e//evil.example",
  "/%09/evil.example",
  "/;@evil.example",
  "/@evil.example",
  "/http://evil.example",
  "/https:%2F%2Fevil.example",
  "/%",
  "/%zz",
  "/%C3",
  "/%E4%BD%a0",
  "/%00",
  "/%0d%0aSet-Cookie:x=1",
  "/docs/%2e%2e/x",
  "/docs/..%2Fx",
  "/docs/a/%2E",
  "/news/%2e%2e",
  "/%EF%BC%8Fevil.example",
  "/<b>",
  "/{x}",
  "/[slug]",
  "/news/[slug]",
  "/find/[[...filters]]",
];
const searches = [
  "",
  "",
  "",
  "?a=1",
  "?a=1&b=%20x&b=2",
  "?next=//evil.example",
  "?",
  "?q=%C3%BC",
];
const accepted = [
  undefined,
  undefined,
  "",
  "*",
  "en",
  "de",
  "de-AT,de;q=0.9,en;q=0.8",
  "en-GB,en-US;q=0.9,en;q=0.8",
  "en-AU",
  "pt-PT,pt;q=0.9",
  "pt",
  "fr-CH, fr;q=0.9, en;q=0.8, de;q=0.7, *;q=0.5",
  "fr",
  "zh-TW",
  "zh-HK,zh;q=0.8",
  "zh-CN",
  "es-MX",
  "es-ES,es;q=0.9",
  "es-US",
  "sr-Latn-RS",
  "hr",
  "bs,sr;q=0.5",
  "ar-MA",
  "nl,fy;q=0.8",
  "gsw",
  "lb",
  "ca",
  "cy",
  "xx",
  "xx,de;q=0.1",
  "de;q=0",
  "de;q=0.2,en;q=0.8",
  "de;q=abc,en",
  "DE-de",
  "en_US",
  "a,b",
  "not a language",
  ",,",
  "de;level=1;q=0.3,en;q=0.4",
  "ja-JP",
  "uk,ru;q=0.9,ar;q=0.2",
];

export function randomRequest({ pick, isChosen }, { routing, basePath }) {
  const prefixes = Object.values(routing.localePrefix.prefixes ?? {});
  const starts = [
    ...routing.locales.map((locale) => `/${locale}`),
    ...prefixes,
  ];
  const cased = (start) =>
    pick([
      start,
      start,
      start,
      start,
      start.toUpperCase(),
      start.toLowerCase(),
    ]);
  const start = isChosen(0.55) ? cased(pick(starts)) : "";
  const path = isChosen(0.2) ? pick(crafted) : pick(plain);
  const shown =
    path === "/" && start
      ? pick([start, start, `${start}/`])
      : `${start}${path}${isChosen(0.1) && path !== "/" ? "/" : ""}`;
  const headers = {};
  const language = pick(accepted);
  if (language !== undefined) headers["accept-language"] = language;
  const name =
    typeof routing.localeCookie === "object"
      ? (routing.localeCookie.name ?? "NEXT_LOCALE")
      : "NEXT_LOCALE";
  if (isChosen(0.4))
    headers.cookie = `${pick([name, name, name, "OTHER"])}=${pick([...routing.locales, "xx", "", "DE", "<script>"])}`;
  const host = pick([
    "one.example",
    "two.example:8080",
    "two.example",
    "ONE.example",
    "evil.example",
    "localhost:3000",
  ]);
  headers.host = host;
  if (isChosen(0.3))
    headers["x-forwarded-host"] = pick([
      "one.example",
      "two.example:8080",
      "two.example",
      "evil.example",
      "evil.example/x",
      "one.example, evil.example",
      "",
    ]);
  if (isChosen(0.25))
    headers["x-forwarded-proto"] = pick([
      "https",
      "http",
      "https,http",
      "javascript",
    ]);
  if (isChosen(0.1)) headers["x-forwarded-port"] = pick(["443", "8443", "abc"]);
  if (isChosen(0.3))
    headers["sec-fetch-dest"] = pick(["document", "empty", "image"]);
  const server = pick([
    `http://${host}`,
    "http://localhost:3000",
    "https://localhost:3000",
  ]);
  return {
    url: `${server}${basePath}${basePath && shown === "/" ? "" : shown}${pick(searches)}`,
    headers,
  };
}
