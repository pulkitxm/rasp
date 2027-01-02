import type { GivenLocale } from "./keys";
import {
  cookie,
  defaultLocale,
  type Domain,
  domains,
  isRouted,
  type Locale,
  locales,
  pathnames,
  prefix,
  prefixes,
} from "./settings";

export { defaultLocale, type Locale, locales };

type Value = string | number | boolean;
type Named<Path extends string> = Path extends `${string}[${infer Rest}`
  ? Rest extends `[...${infer Name}]]${infer More}`
    ? { [name in Name]?: readonly Value[] | undefined } & Named<More>
    : Rest extends `...${infer Name}]${infer More}`
      ? { [name in Name]: readonly Value[] } & Named<More>
      : Rest extends `${infer Name}]${infer More}`
        ? { [name in Name]: Value } & Named<More>
        : unknown
  : unknown;
type Pathnames = typeof pathnames;
type To<Path extends string, Extra> = Path extends `${string}[${string}`
  ? {} extends Named<Path>
    ? Path | ({ pathname: Path; params?: Named<Path> | undefined } & Extra)
    : { pathname: Path; params: Named<Path> } & Extra
  : Path | ({ pathname: Path } & Extra);

export type Route = [Pathnames] extends [undefined]
  ? string
  : Extract<keyof Pathnames, string>;
export type HrefWith<Extra> = [Pathnames] extends [undefined]
  ? string | ({ pathname: string } & Extra)
  : To<Route, Extra>;
export type Query = {
  readonly [name: string]: Value | readonly Value[] | null | undefined;
};
export type Href = HrefWith<{ query?: Query | string; hash?: string }>;

type Params = { readonly [name: string]: Value | readonly Value[] | undefined };
type AnyHref =
  | string
  | {
      readonly pathname: string;
      readonly params?: Params | undefined;
      readonly query?: Query | string;
      readonly hash?: string;
    };
type Template = string | { readonly [locale: string]: string | undefined };

export const routing = { locales, defaultLocale, pathnames, domains } as const;

const named: { readonly [locale: string]: string | undefined } = prefixes;
const templates: { readonly [route: string]: Template } = pathnames ?? {};
const routes = Object.keys(templates).sort((a, b) => {
  const [one, other] = [segments(a), segments(b)];
  for (let at = 0; at < Math.max(one.length, other.length); at += 1) {
    const difference = openness(one[at]) - openness(other[at]);
    if (difference !== 0) return difference;
  }
  return 0;
});

declare global {
  namespace NodeJS {
    interface ProcessEnv {
      readonly __NEXT_TRAILING_SLASH?: string;
      readonly __NEXT_ROUTER_BASEPATH?: string;
    }
  }
}

export function hasLocale<const L extends string>(
  known: readonly L[],
  locale: unknown,
): locale is L {
  return known.some((each) => each === locale);
}

export function asLocale(given: GivenLocale): Locale {
  return locales.find((each) => each === given) ?? defaultLocale;
}

export function prefixOf(locale: Locale): string {
  return (prefix !== "never" && named[locale]) || `/${locale}`;
}

function openness(segment: string | undefined): number {
  if (segment === undefined) return 0;
  if (segment.includes("[[...")) return 4;
  if (segment.includes("[...")) return 3;
  return segment.includes("[") ? 2 : 1;
}

function segments(path: string): string[] {
  const inner = path.replace(/^\/|\/$/g, "");
  return inner === "" ? [] : inner.split("/");
}

export function withSlash(path: string): string {
  const end = path.search(/[?#]|$/);
  const before = path.slice(0, end);
  if (before === "/") return path;
  return `${before.replace(/\/$/, "")}${process.env.__NEXT_TRAILING_SLASH ? "/" : ""}${path.slice(end)}`;
}

function inSegment(template: string, segment: string): string[] | undefined {
  const [first = "", ...fixed] = template.split(/\[[^\]]+\]/);
  const last = fixed.pop();
  if (last === undefined) return template === segment ? [] : undefined;
  if (!segment.startsWith(first) || !segment.endsWith(last)) return undefined;
  let end = segment.length - last.length;
  const values: string[] = [];
  for (const each of fixed.reverse()) {
    const start = segment.lastIndexOf(each, end - each.length - 1);
    if (start <= first.length) return undefined;
    values.unshift(segment.slice(start + each.length, end));
    end = start;
  }
  return end > first.length
    ? [segment.slice(first.length, end), ...values]
    : undefined;
}

function namesIn(template: string): string[] {
  return Array.from(
    template.matchAll(/\[\[?(?:\.\.\.)?([^\]]+)\]/g),
    ([, name = ""]) => name,
  );
}

export function paramsOf(
  template: string,
  path: string,
): { [name: string]: string } | undefined {
  const [wanted, given] = [segments(template), segments(path)];
  const values: string[] = [];
  for (const [at, each] of wanted.entries()) {
    if (each.includes("[...")) {
      const after = wanted.length - at - 1;
      const inside = given.splice(at, given.length - at - after, "").join("/");
      if (
        given.length !== wanted.length ||
        (inside === "" && !each.includes("[[..."))
      )
        return undefined;
      values.push(inside);
    } else {
      const found = inSegment(each, given[at] ?? "");
      if (!found) return undefined;
      values.push(...found);
    }
  }
  if (given.length !== wanted.length) return undefined;
  return Object.fromEntries(
    namesIn(template).map((name, at) => [name, values[at] ?? ""]),
  );
}

function filled(template: string, params: Params): string {
  return template.replace(
    /\[\[?(?:\.\.\.)?([^\]]+)\]\]?/g,
    (whole, name: string) => {
      const value = Object.hasOwn(params, name) ? params[name] : undefined;
      return value === undefined && !whole.startsWith("[[")
        ? whole
        : [value ?? ""].flat().join("/");
    },
  );
}

export function templateOf(route: string, locale: Locale): string {
  const template = templates[route];
  return (
    (typeof template === "string" ? template : template?.[locale]) || route
  );
}

export function routeIn(path: string): string | undefined {
  return routes.find((route) => paramsOf(route, path));
}

export function routeOf(
  path: string,
  locale: Locale,
): { route: string; from: string } | undefined {
  for (const route of routes) {
    const template = templates[route] ?? route;
    const languages =
      typeof template === "string"
        ? [locale]
        : locales
            .filter((each) => Object.hasOwn(template, each))
            .sort((a, b) => Number(b === locale) - Number(a === locale));
    const from = languages
      .map((each) => templateOf(route, each))
      .find((each) => paramsOf(each, path));
    if (from !== undefined) return { route, from };
  }
  const route = routeIn(path);
  return route === undefined ? undefined : { route, from: route };
}

export function moved(
  path: string,
  from: string,
  to: string,
): string | undefined {
  const params = paramsOf(from, path);
  if (!params || namesIn(to).some((name) => !Object.hasOwn(params, name)))
    return undefined;
  const target = withSlash(filled(to, params));
  return segments(target).some((each) => /^(?:\.|%2e){0,2}$/i.test(each))
    ? undefined
    : target;
}

export function readable(path: string): string | undefined {
  try {
    decodeURI(path);
  } catch {
    return undefined;
  }
  return path.replace(
    /%[C-F][\dA-F](?:%[89AB][\dA-F])+(?!%[89ab])/g,
    decodeURIComponent,
  );
}

export function splitPath(
  path: string,
  domain?: Domain,
): { locale: Locale | undefined; start: string; rest: string } {
  const nearness = (locale: Locale) =>
    locale === domain?.defaultLocale
      ? 0
      : domain?.locales.includes(locale)
        ? 1
        : 2;
  const starts = locales.map((locale) => ({ locale, start: prefixOf(locale) }));
  if (domain)
    starts.sort(
      (a, b) =>
        nearness(a.locale) - nearness(b.locale) ||
        b.start.length - a.start.length,
    );
  else starts.sort((a, b) => b.start.length - a.start.length);
  const lower = path.toLowerCase();
  const found = starts.find(
    ({ start }) =>
      lower === start.toLowerCase() ||
      lower.startsWith(`${start.toLowerCase()}/`),
  );
  const start = path.slice(0, found?.start.length ?? 0);
  return {
    locale: found?.locale,
    start,
    rest: withSlash(path.slice(start.length) || "/"),
  };
}

export function join(start: string, path: string): string {
  return `${start}${start ? path.replace(/^\/(?=$|[?#])/, "") : path}`;
}

export function isBare(locale: Locale, domain: Domain | undefined): boolean {
  const mode = domain?.prefix ?? prefix;
  return (
    mode === "never" ||
    (mode === "as-needed" &&
      locale === (domain ? domain.defaultLocale : defaultLocale))
  );
}

function localPath(
  locale: Locale,
  path: string,
  params: Params,
  isForced: boolean,
): string {
  const clean = path.replace(/[\t\n\r]/g, "");
  if (!/^[\\/]/.test(clean)) return path;
  let target = clean;
  if (Object.hasOwn(templates, clean)) {
    const template = templateOf(clean, locale);
    const path = filled(template, encoded(params));
    if (path.includes("["))
      throw new Error(
        `The path ${template} needs a value for each of its params, and got ${JSON.stringify(params)}.`,
      );
    target = new URL(`http://l${path}`).pathname;
  }
  if (pathnames) target = withSlash(target);
  const domain = domains?.find((each) => each.locales.includes(locale));
  return join(
    (isForced && isRouted) || !isBare(locale, domain) ? prefixOf(locale) : "",
    target.replace(/^[\\/]+/, "/"),
  );
}

function encoded(params: Params): Params {
  const safe = (value: Value) =>
    String(value).replace(/[?#[\]\\]/g, encodeURIComponent);
  return Object.fromEntries(
    Object.entries(params).map(([name, value]) => [
      name,
      value === undefined ? value : [value].flat().map(safe),
    ]),
  );
}

export function pathIn(
  locale: Locale,
  href: { readonly pathname: string; readonly params?: Params | undefined },
  isForced = false,
): string {
  return localPath(locale, href.pathname, href.params ?? {}, isForced);
}

function queryText(query: Query | string): string {
  if (typeof query === "string") return query.replace(/^\?/, "");
  const search = new URLSearchParams();
  for (const [name, value] of Object.entries(query)) {
    for (const each of [value].flat())
      if (each !== null && each !== undefined)
        search.append(name, String(each));
  }
  return search.toString();
}

export function hrefIn(locale: Locale, href: Href, isForced = false): string {
  const given: AnyHref =
    typeof href === "string" && isForced
      ? href.replace(/^(?=$|[?#])/, "/")
      : href;
  if (typeof given === "string")
    return pathIn(locale, { pathname: given }, isForced);
  const query = queryText(given.query ?? "");
  const hash = (given.hash ?? "").replace(/^#/, "");
  const path = pathIn(locale, given, isForced);
  return `${path}${query && `?${query}`}${hash && `#${hash}`}`;
}

export type Target = {
  href: Href;
  locale: GivenLocale;
  forcePrefix?: boolean | undefined;
};

export function getPathname({ href, locale, forcePrefix }: Target): string {
  return hrefIn(asLocale(locale), href, forcePrefix);
}

export function routeAt(path: string, locale: Locale): Route {
  const start =
    [prefixOf(locale), `/${locale}`].find(
      (each) => path === each || path.startsWith(`${each}/`),
    ) ?? "";
  const rest = path.slice(start.length).replace(/^[\\/]*/, "/");
  const shown = readable(rest) ?? rest;
  return (routes.find((route) => paramsOf(templateOf(route, locale), shown)) ??
    routeIn(shown) ??
    rest) as Route;
}

export function cookieText(locale: Locale): string | undefined {
  if (!cookie) return undefined;
  const {
    name,
    maxAge,
    domain,
    path = process.env.__NEXT_ROUTER_BASEPATH || "/",
    sameSite = "lax",
    secure,
    partitioned,
    priority,
  } = cookie;
  return [
    `${name}=${locale}`,
    `Path=${path}`,
    `SameSite=${sameSite}`,
    ...(maxAge === undefined ? [] : [`Max-Age=${maxAge}`]),
    ...(domain === undefined ? [] : [`Domain=${domain}`]),
    ...(secure ? ["Secure"] : []),
    ...(partitioned ? ["Partitioned"] : []),
    ...(priority === undefined ? [] : [`Priority=${priority}`]),
  ].join("; ");
}
