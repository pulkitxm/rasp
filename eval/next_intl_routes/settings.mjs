const json = (value) =>
  value === undefined ? "undefined" : JSON.stringify(value);

export function settingsText({
  locales,
  defaultLocale,
  localePrefix,
  pathnames,
  domains,
  localeDetection,
  localeCookie,
  alternateLinks,
}) {
  const { mode, prefixes = {} } = localePrefix;
  const cookie =
    localeCookie === false
      ? undefined
      : {
          name: "NEXT_LOCALE",
          ...(typeof localeCookie === "object" ? localeCookie : {}),
        };
  const places = domains?.map(({ localePrefix: prefix, ...domain }) => ({
    ...domain,
    ...(prefix && { prefix }),
  }));
  return `export const locales = ${json(locales)} as const;
export type Locale = (typeof locales)[number];
export type Domain = { readonly domain: string; readonly defaultLocale: Locale; readonly locales: readonly Locale[]; readonly prefix?: "always" | "as-needed" | "never" };
export const defaultLocale: Locale = ${json(defaultLocale)};
export const prefix: "always" | "as-needed" | "never" = ${json(mode)};
export const prefixes: { readonly [locale in Locale]?: string } = ${json(prefixes)};
export const pathnames = ${json(pathnames)}${pathnames ? " as const" : ""};
export const domains: readonly Domain[] | undefined = ${json(places)};
export const isRouted: boolean = true;
export const refusesUnknown: boolean = false;
export const detectLocale: boolean | "cookie" = ${json(localeDetection)};
export const alternateLinks: boolean = ${json(alternateLinks)};
export const cookie: CookieOptions | undefined = ${json(cookie)};
export const localeHeader = "x-i18n-locale";
export const timeZone: string | undefined = "UTC";
export const formats = { number: {}, dateTime: {}, list: {} } as const;

type CookieOptions = {
  name: string;
  maxAge?: number;
  domain?: string;
  path?: string;
  sameSite?: "lax" | "strict" | "none";
  secure?: boolean;
  partitioned?: boolean;
  priority?: "low" | "medium" | "high";
};
`;
}
