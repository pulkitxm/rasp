import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { pathToFileURL } from "node:url";

registerHooks({
  resolve: (name, context, next) => next(name.startsWith("./") && context.parentURL?.includes("/i18n/generated/") ? `${name}${name === "./messages" ? "/index" : ""}.ts` : name, context),
});
console.error = () => undefined;
const load = (name) => import(pathToFileURL(`${process.cwd()}/src/i18n/generated/${name}.ts`).href);
const { createFormatter, createTranslator, translator, formatter } = await load("format");
const read = (value) => {
  if (Array.isArray(value)) return value.map(read);
  if (!value || typeof value !== "object") return value;
  if ("date" in value) return new Date(value.date);
  if ("bigint" in value) return BigInt(value.bigint);
  if ("tag" in value) return (inside) => `<${value.tag}>${inside}</${value.tag}>`;
  return Object.fromEntries(Object.entries(value).map(([name, inner]) => [name, read(inner)]));
};
const { texts, calls } = JSON.parse(readFileSync("cases.json", "utf8"));
let different = 0;
const compare = (found, each) => {
  if (JSON.stringify(found) === JSON.stringify(each.shown)) return;
  different += 1;
  console.log(`${JSON.stringify(each)} gave ${JSON.stringify(found)}`);
};
for (const [at, each] of texts.entries()) {
  const { default: messages } = await load(`messages/${each.locale}`);
  const translate = translator(messages, { locale: each.locale, timeZone: each.zone ?? "Europe/Vienna" }, "texts");
  compare(translate[each.way ?? "markup"](`t${at}`, read(each.values), read(each.formats)), each);
}
for (const each of calls) compare(formatter({ locale: each.locale, timeZone: each.zone ?? "Europe/Vienna" })[each.way](...read(each.values)), each);
const messages = { "a.b": "x", "a.list.0": ["p", ["n"]], "a.late": [["d", "date"]], "raw:a.tree": { deep: [1, null, "{x}"] } };
const reports = [];
const language = { locale: "en", timeZone: "UTC", now: new Date(1605897365516), onError: ({ code }) => reports.push(code), getMessageFallback: ({ key, namespace, error }) => `${namespace}/${key}/${error.code}` };
const own = translator(messages, language, "a");
const outside = await createTranslator({ ...language, locale: "de", namespace: "texts", onError: () => undefined });
const unknown = await createTranslator({ locale: "xx", namespace: "texts" });
const handled = [
  [own("list.0", { n: 1 }), "p1"],
  [own("list.0", {}), "a/list.0/FORMATTING_ERROR"],
  [own("nothing"), "a/nothing/MISSING_MESSAGE"],
  [own("list"), "a/list/INSUFFICIENT_PATH"],
  [own("late", { d: "soon" }), "a/late/FORMATTING_ERROR"],
  [own.raw("tree.deep.2"), "{x}"],
  [own.raw("tree.deep"), [1, null, "{x}"]],
  [own.raw("tree.deep.1"), "a/tree.deep.1/MISSING_MESSAGE"],
  [["b", "list", "list.0", "lis", "nothing"].map((key) => own.has(key)), [true, true, true, false, false]],
  [formatter(language).relativeTime(1605897305516), "1 minute ago"],
  [formatter(language).number(5, "nothing"), "5"],
  [[outside.has("t0"), unknown.has("t0"), unknown("nothing")], [true, true, "texts.nothing"]],
  [outside("nothing"), "texts/nothing/MISSING_MESSAGE"],
  [createFormatter({ locale: "de" }).number(1234.5), "1.234,5"],
  [createFormatter({ ...language, locale: "de" }).relativeTime(1605897305516), "vor 1 Minute"],
  [reports, ["FORMATTING_ERROR", "MISSING_MESSAGE", "INSUFFICIENT_PATH", "FORMATTING_ERROR", "MISSING_MESSAGE", "MISSING_FORMAT"]],
];
for (const [found, shown] of handled) compare(found, { shown });
console.log(`${texts.length + calls.length + handled.length} compared, ${different} different`);
process.exitCode = different ? 1 : 0;
