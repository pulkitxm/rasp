"use client";

import NextLink from "next/link";
import {
  usePathname as useNextPathname,
  useRouter as useNextRouter,
} from "next/navigation";
import {
  type ComponentProps,
  createContext,
  type ForwardedRef,
  forwardRef,
  type MouseEvent,
  type ReactNode,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";
import {
  type Formatter,
  formatter,
  type Messages,
  type Translate,
  translator,
} from "./format";
import { type Handlers, handlers } from "./handlers";
import {
  asLocale,
  cookieText,
  type Href,
  type HrefWith,
  hrefIn,
  pathIn,
  type Route,
  routeAt,
} from "./routing";
import { isRouted, type Locale } from "./settings";
import type { GivenLocale, Namespace } from "./keys";

export {
  createFormatter,
  createTranslator,
  type Formats,
  type Formatter,
  type Messages,
  type Rich,
  type Translate,
} from "./format";
export { permanentRedirect, redirect } from "./redirect";
export {
  defaultLocale,
  getPathname,
  type Href,
  hasLocale,
  locales,
  type Route,
  routing,
} from "./routing";
export type { Locale } from "./settings";
export type { Key, Namespace } from "./keys";
export type { Texts } from "./texts";

type Language = Handlers & {
  locale: Locale;
  timeZone: string | undefined;
  now: Date | undefined;
  messages: Messages;
};
type ProviderProps = Handlers & {
  locale: GivenLocale;
  timeZone?: string | undefined;
  now?: Date | undefined;
  messages: Messages;
  children?: ReactNode;
};

const Current = createContext<Language | undefined>(undefined);

function useLanguage(): Language {
  const language = useContext(Current);
  if (!language)
    throw new Error(
      "There is no <I18nProvider> above this component. Put it in the root layout.",
    );
  return language;
}

export function I18nProvider({
  locale: given,
  timeZone,
  now,
  messages,
  onError,
  getMessageFallback,
  children,
}: ProviderProps): ReactNode {
  const above = useContext(Current);
  const locale = asLocale(given);
  const value = useMemo(() => {
    const inherited = above?.locale === locale ? above : undefined;
    return {
      locale,
      timeZone: timeZone ?? above?.timeZone,
      now: now ?? above?.now,
      onError: onError ?? above?.onError ?? handlers.onError,
      getMessageFallback:
        getMessageFallback ??
        above?.getMessageFallback ??
        handlers.getMessageFallback,
      messages: { ...inherited?.messages, ...messages },
    };
  }, [above, locale, timeZone, now, messages, onError, getMessageFallback]);
  return <Current.Provider value={value}>{children}</Current.Provider>;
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

export function useTranslations<
  const N extends Namespace | undefined = undefined,
>(namespace?: N): Translate<N> {
  const language = useLanguage();
  return useMemo(
    () => translator(language.messages, language, namespace),
    [language, namespace],
  );
}

export function useFormatter(): Formatter {
  const language = useLanguage();
  return useMemo(() => formatter(language), [language]);
}

export function useNow({
  updateInterval,
}: { updateInterval?: number } = {}): Date {
  const shared = useContext(Current)?.now;
  const [now, setNow] = useState(() => shared ?? new Date());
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

type NextHref = Exclude<ComponentProps<typeof NextLink>["href"], string>;
type AnyHref =
  string | (NextHref & { params?: Parameters<typeof pathIn>[1]["params"] });

export type LinkProps = Omit<
  ComponentProps<typeof NextLink>,
  "href" | "locale" | "ref"
> & { href: HrefWith<Omit<NextHref, "pathname">>; locale?: GivenLocale };

function linkHref(
  locale: Locale,
  href: AnyHref,
  isForced: boolean,
): string | NextHref {
  if (typeof href === "string")
    return pathIn(locale, { pathname: href }, isForced);
  const { params, ...rest } = href;
  const isElsewhere =
    typeof rest.pathname !== "string" || Boolean(rest.host ?? rest.hostname);
  return isElsewhere
    ? rest
    : {
        ...rest,
        pathname: pathIn(
          locale,
          { pathname: rest.pathname as string, params },
          isForced,
        ),
      };
}

type NextProps = Omit<ComponentProps<typeof NextLink>, "ref">;

const RefreshingLink = forwardRef(function RefreshingLink(
  { onClick, ...rest }: NextProps,
  ref: ForwardedRef<HTMLAnchorElement>,
) {
  const router = useNextRouter();
  const click = (event: MouseEvent<HTMLAnchorElement>) => {
    onClick?.(event);
    setTimeout(() => router.refresh());
  };
  return <NextLink {...rest} ref={ref} onClick={click} />;
});

export const LinkFrom = forwardRef(function LinkFrom(
  {
    from,
    href,
    locale: given,
    onClick,
    prefetch,
    ...rest
  }: LinkProps & { from: Locale },
  ref: ForwardedRef<HTMLAnchorElement>,
) {
  const locale = asLocale(given ?? from);
  const isSwitch = locale !== from;
  const Shown = isSwitch && !isRouted ? RefreshingLink : NextLink;
  const click = (event: MouseEvent<HTMLAnchorElement>) => {
    onClick?.(event);
    if (isSwitch) remember(locale);
  };
  return (
    <Shown
      {...rest}
      ref={ref}
      href={linkHref(locale, href, Boolean(given))}
      hrefLang={isSwitch ? locale : undefined}
      prefetch={isSwitch ? false : (prefetch ?? null)}
      onClick={click}
    />
  );
});

export const Link = forwardRef(function Link(
  props: LinkProps,
  ref: ForwardedRef<HTMLAnchorElement>,
) {
  return <LinkFrom from={useLocale()} {...props} ref={ref} />;
});

export function usePathname(): Route {
  return routeAt(useNextPathname() ?? "/", useLocale());
}

type Router = ReturnType<typeof useNextRouter>;
type Go<Move extends "push" | "replace" | "prefetch"> = (
  href: Href,
  options?: NonNullable<Parameters<Router[Move]>[1]> & { locale?: GivenLocale },
) => void;

export function useRouter(): Omit<Router, "push" | "replace" | "prefetch"> & {
  push: Go<"push">;
  replace: Go<"replace">;
  prefetch: Go<"prefetch">;
} {
  const router = useNextRouter();
  const from = useLocale();
  return useMemo(() => {
    const go =
      <Move extends "push" | "replace" | "prefetch">(move: Move): Go<Move> =>
      (href, given) => {
        const { locale: wanted, ...options } = given ?? {};
        const locale = asLocale(wanted ?? from);
        const isSwitch = locale !== from;
        const isMove = isSwitch && move !== "prefetch";
        if (isMove) remember(locale);
        router[move](hrefIn(locale, href, Boolean(wanted)), options as never);
        if (isMove && !isRouted) router.refresh();
      };
    return {
      ...router,
      push: go("push"),
      replace: go("replace"),
      prefetch: go("prefetch"),
    };
  }, [router, from]);
}
