import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { writeProject } from "./project.mjs";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: { packages: { type: "string", default: "." } },
});
const packages = resolve(options.packages);
const work = mkdtempSync(join(packages, "types-"));
const base = {
  locales: ["en", "de"],
  defaultLocale: "en",
  localePrefix: { mode: "as-needed" },
  localeDetection: true,
  localeCookie: true,
  alternateLinks: true,
};
const pathnames = {
  "/": "/",
  "/about": { de: "/ueber-uns" },
  "/news/[slug]": { de: "/neuigkeiten/[slug]" },
  "/docs/[...path]": "/docs/[...path]",
  "/find/[[...filters]]": "/find/[[...filters]]",
};

const free = `import { getPathname, Link, redirect, useRouter, usePathname } from "../plain/client";

export function Page() {
  const router = useRouter();
  const path: string = usePathname();
  router.push("/anything", { locale: "de" });
  router.replace({ pathname: path, query: { a: 1, b: ["x", "y"], c: undefined }, hash: "top" });
  router.push({ pathname: "/users", query: "sort=name" });
  if (path === "/old") redirect({ href: "/new", locale: "en", forcePrefix: true });
  getPathname({ href: "/x", locale: "de" });
  const locale: string = "fr";
  getPathname({ href: "/x", locale });
  return <Link href={{ pathname: "/x", search: "?a=1" }} locale="de" className="a" />;
}
`;
const loose = `import { useFormatter, useTranslations } from "../loose/client";

export function Page({ style }: { style: string }) {
  const format = useFormatter();
  const t = useTranslations("any.place");
  format.number(1, "any");
  format.dateTime(new Date(), style);
  format.dateTimeRange(new Date(), new Date(), "any", { timeZone: "UTC" });
  format.list(["a"], style);
  return <p>{t("any.key", { a: 1 })}</p>;
}
`;
const strict = `import { useParams } from "next/navigation";
import { getPathname, Link, type Route, usePathname, useRouter } from "../routes/client";

export function Page() {
  const router = useRouter();
  const pathname: Route = usePathname();
  const params = useParams();
  router.push("/about");
  router.push({ pathname: "/news/[slug]", params: { slug: "x" }, query: { a: 1 } });
  router.push({ pathname: "/docs/[...path]", params: { path: ["a", "b"] } });
  router.push("/find/[[...filters]]");
  router.push({ pathname: "/find/[[...filters]]", params: { filters: ["a"] } });
  // @ts-expect-error
  router.push("/unknown");
  // @ts-expect-error
  router.push("/news/[slug]");
  // @ts-expect-error
  router.push({ pathname: "/news/[slug]" });
  // @ts-expect-error
  router.push({ pathname: "/news/[slug]", params: { id: "x" } });
  // @ts-expect-error
  router.push({ pathname: "/docs/[...path]", params: { path: "a" } });
  // @ts-expect-error
  router.replace({ pathname, params }, { locale: "de" });
  getPathname({ href: { pathname: "/news/[slug]", params: { slug: 7 } }, locale: "de" });
  return <Link href={{ pathname: "/news/[slug]", params: { slug: "x" }, hash: "top" }} locale="de" />;
}
`;
const domains = [
  { domain: "one.example", defaultLocale: "en", locales: ["en"] },
  {
    domain: "two.example",
    defaultLocale: "de",
    locales: ["de"],
    localePrefix: "always",
  },
];
writeProject(join(work, "plain"), base);
writeProject(join(work, "routes"), { ...base, pathnames, domains });
writeProject(join(work, "loose"), base, "loose");
writeProject(join(work, "use"), base);
writeFileSync(join(work, "use", "loose.tsx"), loose);
writeFileSync(join(work, "use", "free.tsx"), free);
writeFileSync(join(work, "use", "strict.tsx"), strict);
const flags = [
  "strict",
  "noEmit",
  "skipLibCheck",
  "exactOptionalPropertyTypes",
  "noUncheckedIndexedAccess",
  "noPropertyAccessFromIndexSignature",
  "noImplicitReturns",
  "noImplicitOverride",
  "noUnusedLocals",
  "noUnusedParameters",
  "verbatimModuleSyntax",
  "isolatedModules",
];
const compilerOptions = {
  ...Object.fromEntries(flags.map((name) => [name, true])),
  target: "ES2022",
  lib: ["dom", "dom.iterable", "esnext"],
  module: "esnext",
  moduleResolution: "bundler",
  jsx: "react-jsx",
  types: ["node"],
};
writeFileSync(
  join(work, "tsconfig.json"),
  JSON.stringify({ compilerOptions, include: ["**/*.ts", "**/*.tsx"] }),
);
const { status, stdout } = spawnSync(
  process.execPath,
  [join(packages, "node_modules/typescript/bin/tsc"), "-p", work],
  { encoding: "utf8" },
);
rmSync(work, { recursive: true, force: true });
print(stdout || "the written files and every typed path are right");
process.exitCode = status ?? 1;
