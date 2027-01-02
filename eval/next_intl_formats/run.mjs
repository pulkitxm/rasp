import { execFileSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  writeFileSync,
} from "node:fs";
import { registerHooks } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: {
    rasp: { type: "string" },
    work: { type: "string" },
    seed: { type: "string", default: "1" },
    messages: { type: "string", default: "200" },
    calls: { type: "string", default: "2" },
  },
});
if (!options.rasp || !options.work) {
  console.error(
    "usage: node eval/next_intl_formats/run.mjs --rasp <program> --work <empty folder> [--seed 1] [--messages 200] [--calls 2]",
  );
  process.exit(2);
}
const work = resolve(options.work);
const rasp = resolve(options.rasp);
const [seed, count, calls] = [
  options.seed,
  options.messages,
  options.calls,
].map(Number);
mkdirSync(work, { recursive: true });
if (readdirSync(work).some((name) => name !== "node_modules")) {
  console.error(`${work} is not empty`);
  process.exit(2);
}

const write = (name, text) => {
  const path = join(work, name);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
const packages = {
  next: "16.5.3",
  react: "19.3.1",
  "react-dom": "19.3.1",
  "next-intl": "4.17.5",
  "use-intl": "4.16.2",
  "intl-messageformat": "12.2.2",
};
write(
  "package.json",
  JSON.stringify({
    name: "formats",
    version: "1.0.0",
    private: true,
    dependencies: packages,
  }),
);
if (!existsSync(join(work, "node_modules/use-intl"))) {
  execFileSync(
    "npm",
    ["install", "--ignore-scripts", "--no-audit", "--no-fund"],
    { cwd: work, stdio: "inherit", shell: process.platform === "win32" },
  );
}
cpSync(dirname(fileURLToPath(import.meta.url)), join(work, "compare"), {
  recursive: true,
});
registerHooks({
  resolve: (name, context, next) =>
    next(
      name.startsWith("./") && context.parentURL?.includes("/i18n/generated/")
        ? `${name}${name === "./messages" ? "/index" : ""}.ts`
        : name,
      context,
    ),
});
const load = (name) => import(pathToFileURL(join(work, name)).href);
const { formats, locales, message, random } = await load("compare/cases.mjs");
const { compareAll, compareOutside, comparison, pluralMessages } = await load(
  "compare/compare.mjs",
);

const plain = locales.map((locale, at) => {
  const source = random(seed * 7919 + at);
  const texts = Object.fromEntries(
    Array.from({ length: count }, (_, each) => [`m${each}`, message(source)]),
  );
  const inner = {
    first: message(source),
    second: message(source),
    third: message(source),
  };
  return {
    locale,
    plain: texts,
    messages: { ...texts, ...pluralMessages, group: { inner } },
  };
});
for (const each of plain)
  write(`messages/${each.locale}.json`, JSON.stringify(each.messages));
const toml = (value) =>
  value && typeof value === "object"
    ? `{ ${Object.entries(value)
        .map(([name, inner]) => `${name} = ${toml(inner)}`)
        .join(", ")} }`
    : JSON.stringify(value);
write(
  "rasp.toml",
  `[i18n]\nsource = "en"\nlocales = ${JSON.stringify(locales)}\npaths = ["messages/{locale}.json"]\n\n[i18n.generate]\nstrict = false\n\n[i18n.generate.formats]\nnumber = ${toml(formats.number)}\ndate-time = ${toml(formats.dateTime)}\nlist = ${toml(formats.list)}\n`,
);
write(
  "src/app/layout.tsx",
  "export default function Layout({ children }) {\n  return children;\n}\n",
);
mkdirSync(join(work, ".git"), { recursive: true });
execFileSync(rasp, ["i18n", "generate"], {
  cwd: work,
  stdio: ["ignore", "ignore", "inherit"],
  maxBuffer: 1 << 30,
});

const ours = await load("src/i18n/generated/format.ts");
const sets = [];
for (const { locale, plain: texts } of plain) {
  const { default: compiled } = await load(
    `src/i18n/generated/messages/${locale}.ts`,
  );
  sets.push({ locale, plain: texts, compiled });
}
const outside = comparison();
for (const [at, each] of plain.entries())
  await compareOutside(outside, ours, each, {
    seed: seed * 3000 + at,
    calls: count,
  });
const { different, ...report } = compareAll(
  ours,
  { plurals: sets[0].compiled, locales: sets },
  { seed, calls, formatterCalls: count },
);
different.push(...outside.report.different);
const step = Math.max(1, Math.ceil(different.length / 50));
for (let at = 0; at < different.length; at += step)
  print(JSON.stringify(different[at]));
print(
  `node ${process.version}, CLDR ${process.versions.cldr}, seed ${seed}: ${report.compared} texts in ${locales.length} languages compared`,
);
print(`${report.same} the same`);
print(
  `${report.fallbacks} shown as the key by next-intl, because it refuses the text or its values`,
);
print(
  `${report.withoutValues} called without any values though the text needs some: known to differ`,
);
print(
  `${outside.report.compared} calls of createTranslator and createFormatter compared, ${outside.report.same} the same, ${outside.report.withoutValues} without any values`,
);
print(`${different.length} different`);
process.exit(different.length ? 1 : 0);
