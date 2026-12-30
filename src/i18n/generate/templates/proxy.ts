import { type NextRequest, NextResponse } from "next/server";
import { cookieText, pathIn, preferredLocale, splitPath } from "./routing";
import { alternateLinks, cookie, defaultLocale, detectLocale, localeHeader, locales, prefix } from "./settings";

function at(request: NextRequest, pathname: string): URL {
  const url = request.nextUrl.clone();
  const host = request.headers.get("x-forwarded-host");
  const protocol = request.headers.get("x-forwarded-proto");
  if (host) {
    url.port = "";
    url.host = host;
  }
  if (protocol) url.protocol = protocol;
  url.pathname = pathname;
  return new URL(url.toString());
}

function alternates(request: NextRequest, rest: string): string {
  const links = locales.map((locale) => [locale, pathIn(locale, rest)] as const);
  return [...links, ["x-default", rest] as const]
    .map(([language, path]) => {
      const url = at(request, path);
      url.search = "";
      return `<${url}>; rel="alternate"; hreflang="${language}"`;
    })
    .join(", ");
}

export function proxy(request: NextRequest): NextResponse {
  const path = request.nextUrl.pathname.replace(/\/{2,}/g, "/");
  const { locale: named, rest } = splitPath(path);
  const stored = cookie ? request.cookies.get(cookie.name)?.value : undefined;
  const accepted = request.headers.get("accept-language");
  const locale = named ?? (detectLocale ? preferredLocale(stored, accepted) : undefined) ?? defaultLocale;
  const shown = pathIn(locale, rest);
  const file = `/${locale}${rest === "/" ? "" : rest}`;
  let response: NextResponse;
  if (path !== shown) {
    response = NextResponse.redirect(at(request, shown));
  } else {
    const headers = new Headers(request.headers);
    headers.set(localeHeader, locale);
    const inner = request.nextUrl.clone();
    inner.pathname = file;
    response = path === file ? NextResponse.next({ request: { headers } }) : NextResponse.rewrite(inner, { request: { headers } });
    if (alternateLinks && prefix !== "never" && locales.length > 1) response.headers.set("Link", alternates(request, rest));
  }
  const text = cookieText(locale);
  if (text && locale !== (stored ?? preferredLocale(undefined, accepted))) response.headers.append("Set-Cookie", text);
  return response;
}
