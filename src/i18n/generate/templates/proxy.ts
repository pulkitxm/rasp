import { type NextRequest, NextResponse } from "next/server";
import { acceptedLocale, preferredLocale } from "./detect";
import {
  isBare,
  join,
  moved,
  paramsOf,
  prefixOf,
  readable,
  routeIn,
  routeOf,
  splitPath,
  templateOf,
  withSlash,
} from "./routing";
import {
  alternateLinks,
  cookie,
  defaultLocale,
  type Domain,
  domains,
  type Locale,
  localeHeader,
  locales,
  prefix,
} from "./settings";

type Place = { inside: string; route?: string; shown?: string | undefined };

function hostOf(request: NextRequest): string | null {
  return request.headers.get("x-forwarded-host") ?? request.headers.get("host");
}

function address(request: NextRequest, path: string): URL {
  const url = new URL(request.url);
  url.pathname = withSlash(`${request.nextUrl.basePath}${path}`);
  url.search = request.nextUrl.search;
  url.hash = "";
  return url;
}

function addressOn(domain: Domain, request: NextRequest, path: string): URL {
  const url = address(request, path);
  url.host = domain.domain;
  if (request.headers.get("x-forwarded-host")) {
    url.protocol =
      request.headers.get("x-forwarded-proto") ?? request.nextUrl.protocol;
    url.port =
      domain.domain.split(":")[1] ??
      request.headers.get("x-forwarded-port") ??
      "";
  }
  return url;
}

function speaks(domain: Domain, locale: Locale): boolean {
  return domain.defaultLocale === locale || domain.locales.includes(locale);
}

function domainFor(locale: Locale, current: Domain): Domain | undefined {
  if (speaks(current, locale)) return current;
  return (
    domains?.find((each) => each.defaultLocale === locale) ??
    domains?.find((each) => each.locales.includes(locale))
  );
}

function placeOf(path: string, locale: Locale): Place {
  const found = routeOf(path, locale);
  if (!found) return { inside: path };
  const { route, from } = found;
  const own = templateOf(route, locale);
  if (!paramsOf(own, path))
    return { inside: path, route, shown: moved(path, from, own) };
  const inside = moved(path, own, route);
  const served = inside && routeIn(inside);
  if (!served || served === route) return { inside: inside ?? path, route };
  const shown = moved(inside, served, templateOf(served, locale));
  return { inside, route: served, shown: shown === path ? undefined : shown };
}

function alternates(
  request: NextRequest,
  path: string,
  locale: Locale,
  route: string | undefined,
): string {
  const base = new URL(request.url);
  const host = hostOf(request);
  if (host) {
    base.port = "";
    base.host = host;
  }
  base.protocol = request.headers.get("x-forwarded-proto") ?? base.protocol;
  const pathOf = (each: Locale) =>
    (route &&
      moved(path, templateOf(route, locale), templateOf(route, each))) ||
    path;
  const link = (language: string, shown: string, domain?: Domain) => {
    const url = new URL(base);
    if (domain) {
      url.port = "";
      url.host = domain.domain;
    }
    url.pathname = withSlash(`${request.nextUrl.basePath}${withSlash(shown)}`);
    url.search = "";
    return `<${url}>; rel="alternate"; hreflang="${language}"`;
  };
  const shownOn = (each: Locale, domain?: Domain) => {
    const isPlain =
      each === (domain ? domain.defaultLocale : defaultLocale) &&
      (domain?.prefix ?? prefix) !== "always";
    return link(
      each,
      join(isPlain ? "" : prefixOf(each), pathOf(each)),
      domain,
    );
  };
  const places = domains;
  if (places)
    return locales
      .flatMap((each) =>
        places
          .filter((domain) => speaks(domain, each))
          .map((domain) => shownOn(each, domain)),
      )
      .join(", ");
  return [
    ...locales.map((each) => shownOn(each)),
    link("x-default", pathOf(defaultLocale)),
  ].join(", ");
}

function remember(
  request: NextRequest,
  response: NextResponse,
  locale: Locale,
  domain: Domain | undefined,
): void {
  const target = request.headers.get("sec-fetch-dest");
  if (!cookie || (target !== null && target !== "document")) return;
  const { name, ...options } = cookie;
  const known = request.cookies.has(name)
    ? request.cookies.get(name)?.value
    : acceptedLocale(request.headers.get("accept-language"), domain?.locales);
  if (known !== locale)
    response.cookies.set(name, locale, {
      path: request.nextUrl.basePath || "/",
      sameSite: "lax",
      ...options,
    });
}

export function proxy(request: NextRequest): NextResponse {
  const path = readable(request.nextUrl.pathname)?.replace(/\/{2,}/g, "/");
  if (path === undefined) return NextResponse.next();
  const host = hostOf(request);
  const domain = domains?.find((each) => each.domain === host);
  const { locale: named, start: given, rest } = splitPath(path, domain);
  const stored = cookie ? request.cookies.get(cookie.name)?.value : undefined;
  const locale =
    named ??
    preferredLocale(stored, request.headers.get("accept-language"), domain) ??
    domain?.defaultLocale ??
    defaultLocale;
  const { inside, route, shown } = placeOf(rest, locale);
  const home = domain && domainFor(locale, domain);
  const mode = domain?.prefix ?? prefix;
  const isExact = given === prefixOf(locale);
  const isElsewhere =
    isExact &&
    shown === undefined &&
    mode !== "never" &&
    home !== undefined &&
    home !== domain;
  const isPlain =
    isBare(locale, domain) ||
    (home?.defaultLocale === locale && (home.prefix ?? prefix) === "as-needed");
  const start = isElsewhere || !isPlain ? prefixOf(locale) : "";
  let response: NextResponse;
  if (isElsewhere || shown !== undefined || start !== given) {
    const target = join(start, shown ?? rest);
    response = NextResponse.redirect(
      home ? addressOn(home, request, target) : address(request, target),
    );
  } else {
    const headers = new Headers(request.headers);
    headers.set(localeHeader, locale);
    const url = address(request, join(`/${locale}`, inside));
    const isSame =
      url.pathname === address(request, request.nextUrl.pathname).pathname;
    response = isSame
      ? NextResponse.next({ request: { headers } })
      : NextResponse.rewrite(url, { request: { headers } });
    if (alternateLinks && mode !== "never" && locales.length > 1)
      response.headers.set("Link", alternates(request, rest, locale, route));
  }
  remember(request, response, locale, domain);
  return response;
}
