import type { GivenLocale } from "./keys";
import { cookie, defaultLocale, detectLocale, type Locale, locales, prefix, prefixes } from "./settings";

export { defaultLocale, type Locale, locales };

export type Href = string | { pathname: string; query?: Record<string, string | number | boolean | readonly string[] | null | undefined>; hash?: string };

export const routing = { locales, defaultLocale } as const;

const named: Partial<Record<string, string>> = prefixes;

export function hasLocale<const L extends string>(known: readonly L[], locale: unknown): locale is L {
  return known.some((each) => each === locale);
}

export function asLocale(given: GivenLocale): Locale {
  return locales.find((each) => each === given) ?? defaultLocale;
}

export function prefixOf(locale: Locale): string {
  return named[locale] ?? `/${locale}`;
}

export function splitPath(path: string): { locale: Locale | undefined; rest: string } {
  const lower = path.toLowerCase();
  const starts = (start: string) => lower === start.toLowerCase() || lower.startsWith(`${start.toLowerCase()}/`);
  for (const locale of locales) {
    if (starts(prefixOf(locale))) return { locale, rest: path.slice(prefixOf(locale).length) || "/" };
  }
  return { locale: undefined, rest: path };
}

export function pathIn(locale: Locale, path: string, isForced = false): string {
  const hidden = prefix === "never" || (prefix === "as-needed" && locale === defaultLocale);
  if (hidden && !isForced) return path;
  return `${prefixOf(locale)}${path.replace(/^\/(?=$|[?#])/, "")}`;
}

export function hrefText(href: Href): string {
  if (typeof href === "string") return href;
  const query = new URLSearchParams();
  for (const [name, value] of Object.entries(href.query ?? {})) {
    for (const each of Array.isArray(value) ? value : [value]) if (each !== null && each !== undefined) query.append(name, String(each));
  }
  const hash = href.hash ? `#${href.hash.replace(/^#/, "")}` : "";
  return `${href.pathname}${query.size > 0 ? `?${query}` : ""}${hash}`;
}

export function hrefIn(locale: Locale, href: Href, from: Locale = locale): string {
  const text = hrefText(href);
  return /^\/(?!\/)/.test(text) ? pathIn(locale, text, locale !== from) : text;
}

export function getPathname({ href, locale }: { href: Href; locale: GivenLocale }): string {
  return hrefIn(asLocale(locale), href);
}

export function cookieText(locale: Locale): string | undefined {
  if (!cookie) return undefined;
  const { name, maxAge, domain, path = "/", sameSite = "lax", secure } = cookie;
  return [
    `${name}=${locale}`,
    `Path=${path}`,
    `SameSite=${sameSite}`,
    ...(maxAge === undefined ? [] : [`Max-Age=${maxAge}`]),
    ...(domain === undefined ? [] : [`Domain=${domain}`]),
    ...(secure ? ["Secure"] : []),
  ].join("; ");
}

export function preferredLocale(stored: string | undefined, accepted: string | null | undefined): Locale | undefined {
  if (hasLocale(locales, stored)) return stored;
  if (detectLocale === "cookie") return undefined;
  const wanted = (accepted ?? "")
    .split(",")
    .map((entry) => {
      const [tag = "", ...rest] = entry.trim().split(/\s*;\s*/);
      const quality = rest.find((each) => each.startsWith("q="));
      return { tag, quality: quality ? Number(quality.slice(2)) || 0 : 1 };
    })
    .filter(({ tag, quality }) => /^[a-z]{2,3}(-[a-z0-9]{1,8})*$/i.test(tag) && quality > 0)
    .sort((a, b) => b.quality - a.quality);
  const spoken = locales.map((locale) => ({ locale, full: new Intl.Locale(locale).maximize() }));
  for (const { tag } of wanted) {
    const exact = locales.find((locale) => locale.toLowerCase() === tag.toLowerCase());
    if (exact) return exact;
    const full = new Intl.Locale(tag).maximize();
    const near = spoken.filter((each) => each.full.language === full.language && each.full.script === full.script);
    const best = near.find((each) => each.full.region === full.region) ?? near.find((each) => each.locale === defaultLocale) ?? near[0];
    if (best) return best.locale;
  }
  return undefined;
}
