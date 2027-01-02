import { isValidElement } from "react";
import { createFormatter, createTranslator } from "use-intl/core";
import {
  extraFormats,
  formats,
  formatterCall,
  pluralLanguages,
  random,
  values,
  zone,
} from "./cases.mjs";

const quiet = () => undefined;

function flat(node) {
  if (Array.isArray(node)) return node.map(flat).join("");
  if (isValidElement(node))
    return `<${node.type}>${flat(node.props.children)}</${node.type}>`;
  return node === null || node === undefined || typeof node === "boolean"
    ? ""
    : String(node);
}

function shown(run) {
  try {
    const found = run();
    return typeof found === "string"
      ? found
      : `${Array.isArray(found) ? "list" : typeof found} ${flat(found)}`;
  } catch (error) {
    return `thrown: ${error}`;
  }
}

function written(value) {
  return JSON.stringify(value, (_, each) => {
    if (typeof each === "bigint") return `${each}n`;
    if (typeof each === "function") return "function";
    return typeof each === "number" && !Number.isFinite(each)
      ? String(each)
      : each;
  });
}

export function comparison() {
  const report = {
    compared: 0,
    same: 0,
    withoutValues: 0,
    fallbacks: 0,
    different: [],
  };
  const check = (expected, found, where, isKnown) => {
    report.compared += 1;
    if (expected === found) report.same += 1;
    else if (isKnown) report.withoutValues += 1;
    else report.different.push({ ...where, expected, found });
  };
  return { report, check };
}

function texts(
  { report, check },
  ours,
  locale,
  source,
  plain,
  compiled,
  calls,
) {
  for (const key of Object.keys(plain)) {
    for (let call = 0; call < calls; call += 1) {
      const timeZone = zone(source);
      const way = source.pick(["t", "t", "rich", "markup"]);
      const theirs = createTranslator({
        locale,
        messages: plain,
        formats,
        timeZone,
        onError: quiet,
      });
      const own = ours.translator(compiled, { locale, timeZone });
      const given = values(source, way === "rich");
      const extra = extraFormats(source);
      const run = (translate) =>
        shown(() =>
          (way === "t" ? translate : translate[way])(key, given, extra),
        );
      const expected = run(theirs);
      report.fallbacks += Number(expected === key);
      const isKnown = given === undefined && /\{|<\//.test(plain[key]);
      check(
        expected,
        run(own),
        { locale, timeZone, way, text: plain[key], values: written(given) },
        isKnown,
      );
    }
  }
}

function formatters({ check }, ours, locale, source, count) {
  for (let each = 0; each < count; each += 1) {
    const timeZone = zone(source);
    const [name, ...given] = formatterCall(source);
    const theirs = createFormatter({
      locale,
      formats,
      timeZone,
      onError: quiet,
    });
    const own = ours.formatter({ locale, timeZone });
    check(
      shown(() => theirs[name](...given)),
      shown(() => own[name](...given)),
      { locale, timeZone, way: name, values: written(given) },
    );
  }
}

const everyPlural =
  "{n, plural, zero {zero #} one {one #} two {two #} few {few #} many {many #} other {other #}} {n, selectordinal, zero {zero} one {one} two {two} few {few} many {many} other {other}}";
export const pluralMessages = { plural: everyPlural };

function plurals({ check }, ours, compiled) {
  const counts = [
    ...Array(131).keys(),
    200,
    201,
    211,
    1000,
    1001,
    1e6,
    1e6 + 1,
    2e6,
    0.1,
    0.5,
    1.1,
    1.5,
    2.3,
    10.1,
    100.31,
    -1,
    -2,
    -1.5,
  ];
  for (const locale of pluralLanguages) {
    const theirs = createTranslator({
      locale,
      messages: pluralMessages,
      onError: quiet,
      timeZone: "UTC",
    });
    const own = ours.translator(compiled, { locale, timeZone: "UTC" });
    for (const n of counts)
      check(theirs("plural", { n }), own("plural", { n }), {
        locale,
        way: "plural",
        values: n,
      });
  }
}

export async function compareOutside(
  { report, check },
  ours,
  { locale, messages },
  { seed, calls },
) {
  const source = random(seed);
  for (let call = 0; call < calls; call += 1) {
    const timeZone = zone(source);
    const now = new Date(source.pick([0, 1605897365516, 1585443600000]));
    const namespace = source.pick([
      undefined,
      "group",
      "group.inner",
      "nowhere",
    ]);
    const inner = source.pick(["first", "second", "third"]);
    const path = {
      undefined: `group.inner.${inner}`,
      group: `inner.${inner}`,
      "group.inner": inner,
      nowhere: inner,
    }[namespace];
    const key = source.pick([
      path,
      path,
      path,
      path,
      "nothing",
      "inner",
      "group",
      `${path}.deeper`,
    ]);
    const way = source.pick(["t", "t", "rich", "markup", "has"]);
    const given = values(source, way === "rich");
    const extra = extraFormats(source);
    const [name, ...asked] = source.chance(0.2)
      ? ["relativeTime", 1605897305516]
      : formatterCall(source);
    const told = (create, more) => async () => {
      const codes = [];
      const onError = ({ code }) => codes.push(code);
      const getMessageFallback = (about) =>
        `${about.namespace}|${about.key}|${about.error.code}`;
      const translate = await create.createTranslator({
        locale,
        namespace,
        timeZone,
        now,
        onError,
        getMessageFallback,
        ...more,
      });
      const text = shown(() =>
        (way === "t" ? translate : translate[way])(key, given, extra),
      );
      const format = create.createFormatter({
        locale,
        timeZone,
        now,
        onError,
        ...(more && { formats }),
      });
      return `${text}\n${shown(() => format[name](...asked))}\n${codes}`;
    };
    const text = path === key ? messages.group.inner[inner] : "";
    const isKnown = given === undefined && /\{|<\//.test(text);
    const [expected, found] = [
      await told(
        { createTranslator, createFormatter },
        { messages, formats },
      )(),
      await told(ours)(),
    ];
    check(
      expected,
      found,
      {
        locale,
        timeZone,
        way,
        namespace,
        key,
        text,
        values: written([given, extra]),
        format: written([name, ...asked]),
      },
      isKnown,
    );
  }
  return report;
}

export function compareAll(ours, sets, { seed, calls, formatterCalls }) {
  const all = comparison();
  const { error } = console;
  console.error = quiet;
  try {
    plurals(all, ours, sets.plurals);
    for (const [at, { locale, plain, compiled }] of sets.locales.entries()) {
      const source = random(seed * 1000 + at);
      texts(all, ours, locale, source, plain, compiled, calls);
      formatters(all, ours, locale, source, formatterCalls);
    }
  } finally {
    console.error = error;
  }
  return all.report;
}
