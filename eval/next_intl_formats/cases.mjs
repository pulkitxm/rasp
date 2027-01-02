import { createElement } from "react";

export const locales = [
  "en",
  "en-GB",
  "en-IN",
  "de",
  "de-AT",
  "de-CH",
  "fr",
  "fr-CA",
  "es",
  "es-MX",
  "pt-BR",
  "pt-PT",
  "it",
  "nl",
  "ca",
  "eu",
  "gl",
  "ro",
  "da",
  "sv",
  "nb",
  "is",
  "fi",
  "et",
  "lv",
  "lt",
  "pl",
  "cs",
  "sk",
  "sl",
  "hr",
  "sr",
  "bs",
  "mk",
  "bg",
  "ru",
  "uk",
  "be",
  "el",
  "sq",
  "hu",
  "tr",
  "az",
  "ka",
  "hy",
  "kk",
  "uz",
  "mn",
  "ar",
  "ar-EG",
  "ar-MA",
  "he",
  "fa",
  "ur",
  "ps",
  "hi",
  "bn",
  "mr",
  "ne",
  "pa",
  "gu",
  "ta",
  "te",
  "kn",
  "ml",
  "si",
  "my",
  "th",
  "lo",
  "km",
  "vi",
  "id",
  "ms",
  "ja",
  "ko",
  "zh-Hans",
  "zh-Hant-TW",
  "am",
  "sw",
  "zu",
  "af",
  "mt",
  "ga",
  "gd",
  "cy",
  "br",
];

export const pluralLanguages =
  "af ak am an ar ars as asa ast az bal be bem bez bg bho blo bm bn bo br brx bs ca ce ceb cgg chr ckb cs csw cy da de doi dsb dv dz ee el en eo es et eu fa ff fi fil fo fr fur fy ga gd gl gsw gu guw gv ha haw he hi hnj hr hsb hu hy ia id ig ii io is it iu ja jbo jgo jmc jv ka kab kaj kcg kde kea kk kkj kl km kn ko ks ksb ksh ku kw ky lag lb lg lij lkt lld ln lo lt lv mas mg mgo mk ml mn mo mr ms mt my nah naq nb nd ne nl nn nnh no nqo nr nso ny nyn om or os osa pa pap pcm pl prg ps pt pt-PT qu rm ro rof ru rwk sah saq sat sc scn sd sdh se seh ses sg sh shi si sk sl sma smi smj smn sms sn so sq sr ss ssy st su sv sw syr ta te teo th ti tig tk tl tn to tpi tr ts tzm ug uk und ur uz ve vec vi vo vun wa wae wo xh xog yi yo yue zh zu".split(
    " ",
  );

export const formats = {
  number: {
    price: { style: "currency", currency: "EUR" },
    exact: { minimumFractionDigits: 2, maximumFractionDigits: 6 },
    percent: { minimumFractionDigits: 1 },
    share: { style: "percent", signDisplay: "always" },
  },
  dateTime: {
    stamp: { dateStyle: "medium", timeStyle: "short" },
    short: { hour: "2-digit", minute: "2-digit" },
    medium: { weekday: "short" },
    tokyo: { hour: "numeric", timeZone: "Asia/Tokyo", timeZoneName: "short" },
  },
  list: {
    either: { type: "disjunction" },
    tight: { type: "unit", style: "narrow" },
  },
};

const zones = [
  "UTC",
  "Europe/Vienna",
  "America/New_York",
  "America/St_Johns",
  "Asia/Kathmandu",
  "Asia/Tehran",
  "Australia/Lord_Howe",
  "Pacific/Apia",
  "Pacific/Chatham",
  "Africa/Casablanca",
  "America/Sao_Paulo",
  "+05:30",
];

const words = [
  "Hello",
  " ",
  "  ",
  "\u00a0",
  "\n",
  "Größe",
  "Привет",
  "你好",
  "مرحبا",
  "שלום",
  "नमस्ते",
  "👩‍👩‍👧",
  "é",
  "\u200f",
  "\u2067x\u2069",
  ".",
  ", ",
  "!",
  "100%",
  "$",
  "It's",
  "l'été",
  "''",
  " ' ",
  "'{'",
  "'{x}'",
  "'}'",
  "'<b>'",
  "'#'",
  "'{it''s}'",
  "#",
  "# ",
  "< ",
  "<3",
  ">",
  "&amp;",
  "\\",
  "\\n",
  "`",
  "${x}",
  '"',
  "/",
  "|",
  "=",
  "<br/>",
  "<br />",
  "<ä>",
];
const catching = ["'", "l'", "<", "a<b"];
const broken = [
  "{",
  "}",
  "{}",
  "{ }",
  "</b>",
  "<b>",
  "{x",
  "{x y}",
  "{x.y}",
  "{x-y}",
  "{x, spellout}",
  "{n, plural}",
  "{n, plural, one {a}}",
  "{n, plural, other {a} other {b}}",
  "{n, plural, =0.5 {a} other {b}}",
  "{g, select,}",
  "{n, number, }",
  "{n, plural, offset 1 other {a}}",
  "{d, date, ::}",
  "{x,}",
  "<b>a</i>",
  "{n, number, ::}",
  "<b",
  "{n, number, 'a}",
];
const spaces = ["", "", "", " ", "  ", "\n"];
const rareSpaces = ["\u200e", "\u0085", "\u00a0"];
const numberStyles = [
  "percent",
  "integer",
  "currency",
  "price",
  "exact",
  "share",
  "unknown",
  "constructor",
  "::.00",
  "::.0#",
  "::.##",
  "::.00*",
  "::.",
  "::.00/@@",
  "::.00/@@@r",
  "::.00/@@s",
  "::.00/w",
  "::@@@",
  "::@@#",
  "::@@+",
  "::@@@r",
  "::0000",
  "::000 .0",
  "::percent",
  "::% .0",
  "::percent scale/100",
  "::%x100",
  "::scale/0.01",
  "::scale/1000",
  "::scale/.5",
  "::scale/x",
  "::scale/1000>",
  "::scale/1.5e",
  "::scale/-2",
  "::currency/EUR",
  "::currency/JPY",
  "::currency/USD unit-width-narrow",
  "::currency/USD unit-width-iso-code",
  "::currency/CAD unit-width-short",
  "::currency/GBP unit-width-full-name",
  "::compact-short",
  "::compact-long",
  "::K",
  "::KK currency/EUR",
  "::scientific",
  "::scientific/sign-always",
  "::engineering",
  "::engineering/+?",
  "::E0",
  "::EE00",
  "::E+!0",
  "::EE+?000",
  "::notation-simple",
  "::unit/kilometer",
  "::measure-unit/length-meter",
  "::measure-unit/volume-liter unit-width-narrow",
  "::unit/celsius unit-width-full-name",
  "::per-measure-unit/duration-hour",
  "::group-off",
  "::,_",
  "::group-min2",
  "::group-auto",
  "::group-on-aligned",
  "::integer-width/*000",
  "::integer-width/*",
  "::sign-always",
  "::+!",
  "::sign-except-zero",
  "::+?",
  "::sign-never",
  "::+_",
  "::sign-auto",
  "::currency/EUR ()",
  "::currency/USD sign-accounting-always",
  "::currency/USD ()?",
  "::()!",
  "::sign-negative",
  "::+-",
  "::rounding-mode-floor .0",
  "::rounding-mode-ceiling .0",
  "::rounding-mode-down .0",
  "::rounding-mode-up .0",
  "::rounding-mode-half-even .0",
  "::rounding-mode-half-down .0",
  "::rounding-mode-half-up .0",
  "::rounding-mode-half-ceiling .0",
  "::latin",
  "::numbering-system/arab",
  "::precision-integer",
  "::precision-unlimited",
  "::precision-increment/0.05",
  "::nonsense",
  "::  .00",
  "{x}",
  "a'}'b",
];
const dateStyles = [
  "short",
  "medium",
  "long",
  "full",
  "stamp",
  "tokyo",
  "unknown",
  "yyyy-MM-dd",
  "constructor",
  "::yyyyMMMd",
  "::yMd",
  "::yyMMdd",
  "::GyMMMd",
  "::GGGGy",
  "::GGGGGy",
  "::EEEEMMMMd",
  "::EEEEE",
  "::EEEEEE",
  "::eeee",
  "::cccc",
  "::LLL",
  "::MMMMM",
  "::jmm",
  "::jjmm",
  "::jjjmm",
  "::jjjjmm",
  "::jms",
  "::Jmm",
  "::Hm",
  "::HHmm",
  "::hm",
  "::hhmma",
  "::Kmm",
  "::kmm",
  "::Hms",
  "::Hmsz",
  "::hmszzzz",
  "::j",
  "::ha",
  "::Hma",
  "::yMMMdjm",
  "::EEEdMMMyyyyjmm",
  "::y'jj'M",
  "::yMd'at'Hm",
  "::S",
  "::sSSS",
  "::A",
  "::C",
  "::nothing",
];
const refusedNumberStyles = [
  "::currency",
  "::E",
  "::measure-unit",
  "::integer-width/+000",
  "::integer-width/##00",
  "::integer-width",
  "::.0//x",
  "::/x",
  "::+",
  "::##",
];
const refusedDateStyles = [
  "::eee",
  "::Y",
  "::Q",
  "::w",
  "::D",
  "::B",
  "::Z",
  "::O",
  "::v",
  "::VVVV",
  "::x",
];
const skewed = [
  "constructor",
  "toString",
  "1",
  "true",
  "false",
  "null",
  "undefined",
  "ä",
  "日本",
  "other",
];

const numbers = [
  0,
  1,
  2,
  3,
  4,
  5,
  6,
  7,
  8,
  10,
  11,
  12,
  20,
  21,
  22,
  42,
  80,
  100,
  101,
  111,
  1000,
  1234.5,
  12345.678,
  1e6,
  2e6,
  1e9,
  1e15,
  1e21,
  1.5e300,
  Number.MAX_SAFE_INTEGER,
  Number.MIN_VALUE,
  -0,
  -1,
  -2,
  -5,
  -1234.56,
  -1e6,
  -1e21,
  0.1,
  0.5,
  0.256,
  1.5,
  2.5,
  1.005,
  0.0000001,
  0.1 + 0.2,
  Number.NaN,
  Infinity,
  -Infinity,
];
const bigs = [0n, 1n, 2n, 12n, -7n, 123456789012345678901234567890n];
const moments = [
  0, 1, -1, 86399999, 1605897365516, 1585443599000, 1585443600000,
  1603587600000, 1603591200000, 1583650800000, 1604210400000, 1325239200000,
  951782400000, 1709164800000, 4102444800000, 32503680000000, -2208988800000,
  -62135596800000, -62198755200000, -8640000000000000, 8640000000000000,
  1766966400000, 1767139199999, 1614556799000, 1286029800000,
];

export function random(seed) {
  let state = seed >>> 0;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
  const below = (limit) => Math.floor(next() * limit);
  return {
    below,
    chance: (share) => next() < share,
    pick: (items) => items[below(items.length)],
  };
}

export function message(source) {
  const { below, chance, pick } = source;
  const names = {
    x: ["x", "y", "name", "0", "größe"],
    n: ["n", "count"],
    d: ["d", "when"],
    g: ["g", "role"],
    b: ["b", "a", "strong-1", "Link.x"],
  };
  const space = () => pick(chance(0.01) ? rareSpaces : spaces);
  const many = (depth, most) =>
    Array.from({ length: below(most + 1) }, () => part(depth)).join("");
  const style = (styles, refused) => {
    if (chance(0.02)) return pick(refused);
    const found = pick(styles);
    const at = below(found.length + 1);
    return chance(0.05)
      ? found.slice(0, at) + pick([..."0#@*+-.x>EaMy1 "]) + found.slice(at)
      : found;
  };
  const number = () =>
    `{${space()}${pick(names.n)}${space()},${space()}number${space()}${chance(0.8) ? `,${space()}${style(numberStyles, refusedNumberStyles)}${space()}` : ""}}`;
  const date = () =>
    `{${space()}${pick(names.d)},${space()}${pick(["date", "time"])}${chance(0.85) ? `,${space()}${style(dateStyles, refusedDateStyles)}${space()}` : ""}}`;
  const branches = (selectors, depth) =>
    [...selectors.filter(() => chance(0.25)), "other"]
      .map(
        (name) =>
          `${name}${space()}{${chance(0.5) ? pick(["#", "# x", "one #"]) : ""}${many(depth + 1, 3)}}`,
      )
      .join(pick([" ", "", "\n"]));
  const plural = (depth) => {
    const offset = chance(0.2)
      ? `offset:${space()}${pick([0, 1, 2, -1, "+1", 10])} `
      : "";
    return `{${pick(names.n)},${space()}${pick(["plural", "plural", "selectordinal"])},${space()}${offset}${branches(["=0", "=1", "=2", "=-1", "=+1", "=01", "zero", "one", "two", "few", "many"], depth)}}`;
  };
  const select = (depth) =>
    `{${pick(names.g)}, select, ${branches(["admin", "guest", ...skewed.slice(0, -1)], depth)}}`;
  const tag = (depth) => {
    const name = pick(names.b);
    return `<${name}${pick(["", "", " "])}>${many(depth + 1, 3)}</${name}${pick(["", "", " "])}>`;
  };
  const word = () => pick(chance(0.02) ? catching : words);
  const part = (depth) => {
    const kind = below(depth > 1 ? 10 : 20);
    if (kind < 6) return word();
    if (kind < 8) return `{${space()}${pick(names.x)}${space()}}`;
    if (kind === 8) return number();
    if (kind === 9) return date();
    if (kind < 12) return tag(depth);
    if (kind < 14) return plural(depth);
    if (kind < 16) return select(depth);
    if (kind === 16) return number();
    if (kind === 17) return date();
    return word();
  };
  const text = many(0, 4) + (chance(0.02) ? "" : part(0));
  if (chance(0.04)) return text + pick(broken);
  if (!text || !chance(0.06)) return text;
  const letters = [...text];
  letters[below(letters.length)] = pick([
    "",
    "'",
    "{",
    "}",
    "<",
    ">",
    "#",
    ",",
    " ",
  ]);
  return letters.join("");
}

export function valueOf(source, name, isRich) {
  const { chance, pick } = source;
  const any = () =>
    pick([
      ...numbers,
      ...bigs,
      "text",
      "",
      "1",
      "12.5",
      "a'b",
      "{x}",
      "<i>",
      true,
      false,
      null,
      undefined,
      new Date(0),
      new Date(Number.NaN),
      [1, "a"],
      [],
      { a: 1 },
      "2020-11-20T18:36:05.516Z",
    ]);
  if (chance(0.06)) return any();
  if (["n", "count"].includes(name))
    return chance(0.12)
      ? pick(bigs)
      : chance(0.08)
        ? pick(["1", "12.5", "abc", ""])
        : pick(numbers);
  if (["d", "when"].includes(name))
    return chance(0.4) ? pick(moments) : new Date(pick(moments));
  if (["g", "role"].includes(name))
    return pick(["admin", "guest", ...skewed, 1, true, null]);
  if (["b", "a", "strong-1", "Link.x"].includes(name)) {
    if (isRich)
      return pick([
        (inside) => createElement(name, null, inside),
        (inside) => [inside, "+"],
        () => createElement("hr"),
        () => null,
        () => "text",
        (inside) => inside,
      ]);
    return pick([
      (inside) => `[${inside}]`,
      (inside) => `<${name}>${inside}</${name}>`,
      () => "",
      (inside) => `${inside}`,
    ]);
  }
  if (isRich && chance(0.3)) return createElement("u", null, "el");
  return pick(["Ada", "", "العربية", "a & b", "#", "{y}", 5, 1234567, 1.5, 7n]);
}

export function values(source, isRich) {
  const { chance } = source;
  if (chance(0.06)) return undefined;
  const given = {};
  for (const name of [
    "x",
    "y",
    "name",
    "0",
    "größe",
    "n",
    "count",
    "d",
    "when",
    "g",
    "role",
    "b",
    "a",
    "strong-1",
    "Link.x",
  ]) {
    if (!chance(0.02)) given[name] = valueOf(source, name, isRich);
  }
  return given;
}

export function extraFormats({ chance }) {
  if (!chance(0.1)) return undefined;
  return {
    number: {
      exact: { maximumFractionDigits: 0 },
      unknown: { style: "unit", unit: "liter" },
    },
    dateTime: {
      long: { era: "long" },
      unknown: { month: "long", timeZone: "America/New_York" },
    },
  };
}

export const zone = (source) => source.pick(zones);

const numberOptions = [
  undefined,
  "price",
  "exact",
  "percent",
  "unknown",
  {},
  { style: "currency", currency: "USD" },
  { style: "currency" },
  { style: "unit", unit: "kilometer-per-hour" },
  { notation: "compact" },
  { numberingSystem: "arab" },
  { numberingSystem: "deva" },
  { scale: 100 },
  { maximumSignificantDigits: 3 },
  { minimumFractionDigits: 200 },
];
const dateOptions = [
  undefined,
  "stamp",
  "short",
  "tokyo",
  "unknown",
  {},
  { dateStyle: "full", timeStyle: "long" },
  { dateStyle: "full", hour: "numeric" },
  { month: "long", day: "numeric", hour: "numeric", timeZoneName: "short" },
  { timeZone: "Asia/Tokyo", timeStyle: "medium" },
  { calendar: "buddhist", year: "numeric" },
  { numberingSystem: "arabext", dateStyle: "short" },
  { hour: "numeric", hour12: true },
  { timeZone: "Nowhere/Here" },
];
const units = [
  "second",
  "seconds",
  "minute",
  "minutes",
  "hour",
  "hours",
  "day",
  "days",
  "week",
  "weeks",
  "month",
  "months",
  "quarter",
  "quarters",
  "year",
  "years",
  "decade",
];
const distances = [
  0, 0.4, 0.5, 1, 44, 59, 59.5, 60, 89, 90, 3569, 3600, 5400, 86399, 86400,
  129600, 604799, 604800, 907200, 2627999, 2628000, 7884000, 31535999, 31536000,
  50000000, 3e9,
];

export function formatterCall(source) {
  const { below, chance, pick } = source;
  const moment = () =>
    chance(0.05)
      ? pick(["2020-11-20T18:36:05.516Z", "nonsense", new Date(Number.NaN)])
      : chance(0.5)
        ? pick(moments)
        : new Date(pick(moments));
  const more = (options) =>
    chance(0.2)
      ? pick(options.filter((each) => typeof each === "object"))
      : undefined;
  switch (below(6)) {
    case 0:
      return [
        "number",
        chance(0.15) ? pick(bigs) : pick(numbers),
        pick(numberOptions),
        more(numberOptions),
      ];
    case 1:
      return ["dateTime", moment(), pick(dateOptions), more(dateOptions)];
    case 2:
      return [
        "dateTimeRange",
        moment(),
        moment(),
        pick(dateOptions),
        more(dateOptions),
      ];
    case 3: {
      const now = pick(moments.slice(0, 13));
      const value = now + pick(distances) * pick([1000, -1000]);
      if (chance(0.05)) return ["relativeTime", moment(), now];
      if (chance(0.3))
        return [
          "relativeTime",
          chance(0.5) ? value : new Date(value),
          chance(0.5) ? now : new Date(now),
        ];
      return [
        "relativeTime",
        value,
        {
          now,
          ...(chance(0.5) && { unit: pick(units) }),
          ...(chance(0.3) && {
            style: pick(["long", "short", "narrow", "wrong"]),
          }),
          ...(chance(0.2) && { numberingSystem: pick(["arab", "thai"]) }),
        },
      ];
    }
    case 4: {
      const items = Array.from({ length: below(5) }, () =>
        pick([
          "Ada",
          "Bo",
          "Isabel",
          "Óscar",
          "hierro",
          "8",
          "ابن",
          "ישראל",
          "",
          5,
          createElement("b", null, "Cy"),
        ]),
      );
      return [
        "list",
        chance(0.1) ? new Set(items) : items,
        pick([
          undefined,
          "either",
          "tight",
          "unknown",
          {},
          { type: "unit" },
          { style: "short" },
          { type: "wrong" },
        ]),
        more([{ style: "narrow" }]),
      ];
    }
    default:
      return [
        "displayName",
        pick(["US", "de", "EUR", "Latn", "zz", "nonsense-code"]),
        {
          type: pick(["region", "language", "currency", "script", "wrong"]),
          ...(chance(0.2) && { style: "short" }),
          ...(chance(0.2) && { fallback: "none" }),
        },
      ];
  }
}
