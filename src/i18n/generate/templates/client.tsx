"use client";

import NextLink from "next/link";
import { usePathname as useNextPathname, useRouter as useNextRouter } from "next/navigation";
import { type ComponentProps, createContext, type MouseEvent, type ReactNode, useContext, useEffect, useMemo, useState } from "react";
import { type Formatter, formatter, type Messages, type Translate, translator } from "./format";
import { asLocale, cookieText, type Href, hrefIn, splitPath } from "./routing";
import type { Locale } from "./settings";
import type { GivenLocale, Namespace } from "./keys";

export type { Formatter, Messages, Rich, Translate } from "./format";
export { permanentRedirect, redirect } from "./redirect";
export { defaultLocale, getPathname, type Href, hasLocale, locales, routing } from "./routing";
export type { Locale } from "./settings";
export type { Key, Namespace } from "./keys";
export type { Texts } from "./texts";

type Language = { locale: Locale; timeZone: string | undefined; messages: Messages };

const Current = createContext<Language | undefined>(undefined);

function useLanguage(): Language {
  const language = useContext(Current);
  if (!language) throw new Error("There is no <I18nProvider> above this component. Put it in the root layout.");
  return language;
}

export function I18nProvider({ locale: given, timeZone, messages, children }: { locale: GivenLocale; timeZone?: string | undefined; messages: Messages; children?: ReactNode }): ReactNode {
  const above = useContext(Current);
  const locale = asLocale(given);
  const value = useMemo(() => {
    const inherited = above?.locale === locale ? above : undefined;
    return { locale, timeZone: timeZone ?? inherited?.timeZone, messages: { ...inherited?.messages, ...messages } };
  }, [above, locale, timeZone, messages]);
  return <Current value={value}>{children}</Current>;
}

export function useLocale(): Locale {
  return useLanguage().locale;
}

export function useTimeZone(): string | undefined {
  return useLanguage().timeZone;
}

export function useMessages(): Messages {
  return useLanguage().messages;
}

export function useTranslations<const N extends Namespace | undefined = undefined>(namespace?: N): Translate<N> {
  const language = useLanguage();
  return useMemo(() => translator(language.messages, language, namespace), [language, namespace]);
}

export function useFormatter(): Formatter {
  const language = useLanguage();
  return useMemo(() => formatter(language), [language]);
}

export function useNow({ updateInterval }: { updateInterval?: number } = {}): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    if (!updateInterval) return undefined;
    const timer = setInterval(() => setNow(new Date()), updateInterval);
    return () => clearInterval(timer);
  }, [updateInterval]);
  return now;
}

function remember(locale: Locale): void {
  const text = cookieText(locale);
  if (text) document.cookie = text;
}

export type LinkProps = Omit<ComponentProps<typeof NextLink>, "href" | "locale"> & { href: Href; locale?: GivenLocale };

export function LinkFrom({ from, href, locale: given = from, onClick, prefetch, ...rest }: LinkProps & { from: Locale }): ReactNode {
  const locale = asLocale(given);
  const isSwitch = locale !== from;
  const click = (event: MouseEvent<HTMLAnchorElement>) => {
    onClick?.(event);
    if (isSwitch) remember(locale);
  };
  return <NextLink {...rest} href={hrefIn(locale, href, from)} hrefLang={isSwitch ? locale : undefined} prefetch={isSwitch ? false : (prefetch ?? null)} onClick={click} />;
}

export function Link(props: LinkProps): ReactNode {
  return <LinkFrom from={useLocale()} {...props} />;
}

export function usePathname(): string {
  return splitPath(useNextPathname()).rest;
}

type Router = ReturnType<typeof useNextRouter>;
type Go<Move extends "push" | "replace" | "prefetch"> = (href: Href, options?: NonNullable<Parameters<Router[Move]>[1]> & { locale?: GivenLocale }) => void;

export function useRouter(): Omit<Router, "push" | "replace" | "prefetch"> & { push: Go<"push">; replace: Go<"replace">; prefetch: Go<"prefetch"> } {
  const router = useNextRouter();
  const from = useLocale();
  return useMemo(() => {
    const go =
      <Move extends "push" | "replace" | "prefetch">(move: Move): Go<Move> =>
      (href, given) => {
        const { locale: wanted = from, ...options } = given ?? {};
        const locale = asLocale(wanted);
        if (locale !== from && move !== "prefetch") remember(locale);
        router[move](hrefIn(locale, href, from), options as never);
      };
    return { ...router, push: go("push"), replace: go("replace"), prefetch: go("prefetch") };
  }, [router, from]);
}
