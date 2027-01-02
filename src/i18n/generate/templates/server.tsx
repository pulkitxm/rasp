import { cookies, headers } from "next/headers";
import { notFound } from "next/navigation";
import { cache, type ReactNode, use } from "react";
import {
  I18nProvider as ClientProvider,
  LinkFrom,
  type LinkProps,
} from "./client";
import { clientTexts, type Scope } from "./client-texts";
import {
  type Formatter,
  formatter,
  type Messages,
  type Translate,
  translator,
} from "./format";
import { load } from "./messages";
import { handlers } from "./handlers";
import { rootLocale } from "./root-locale";
import { preferredLocale } from "./detect";
import {
  cookie,
  defaultLocale,
  isRouted,
  type Locale,
  localeHeader,
  locales,
  refusesUnknown,
  timeZone,
} from "./settings";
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

const request = cache((): { locale: string | undefined } => ({
  locale: undefined,
}));

function known(locale: unknown): Locale | undefined {
  return locales.find((each) => each === locale);
}

function asked(locale: unknown): Locale | undefined {
  const found = known(locale);
  if (refusesUnknown && !found && locale) notFound();
  return found;
}

export function setRequestLocale(locale: string): void {
  request().locale = locale;
}

const requestedLocale = cache(async (): Promise<Locale> => {
  const named = await rootLocale();
  if (named !== undefined) return asked(named) ?? defaultLocale;
  if (!refusesUnknown && (locales as readonly Locale[]).length === 1)
    return defaultLocale;
  const sent = await headers();
  const passed = known(sent.get(localeHeader));
  if (refusesUnknown && !passed) notFound();
  if (passed || isRouted) return passed ?? defaultLocale;
  const stored = cookie ? (await cookies()).get(cookie.name)?.value : undefined;
  return preferredLocale(stored, sent.get("accept-language")) ?? defaultLocale;
});

export async function getLocale(): Promise<Locale> {
  const { locale } = request();
  return locale ? (asked(locale) ?? defaultLocale) : requestedLocale();
}

export async function getTimeZone(): Promise<string> {
  return timeZone ?? Intl.DateTimeFormat().resolvedOptions().timeZone;
}

const now = cache(() => new Date());

export async function getNow(): Promise<Date> {
  return now();
}

const language = cache(async (named: GivenLocale | undefined) => {
  const locale =
    asked(named) ?? (named && isRouted ? defaultLocale : await getLocale());
  const { default: messages } = await load[locale]();
  return { ...handlers, locale, messages, timeZone: await getTimeZone() };
});

export async function getMessages({
  locale,
  scope = "",
}: { locale?: GivenLocale; scope?: Scope } = {}): Promise<Messages> {
  const { messages } = await language(locale);
  return Object.fromEntries(
    clientTexts[scope].flatMap((key) =>
      Object.hasOwn(messages, key) ? [[key, messages[key] ?? null]] : [],
    ),
  );
}

const translate = cache(
  async (locale: GivenLocale | undefined, namespace: Namespace | undefined) => {
    const found = await language(locale);
    return translator(found.messages, found, namespace);
  },
);

export async function getTranslations<
  const N extends Namespace | undefined = undefined,
>(given?: N | { locale?: GivenLocale; namespace?: N }): Promise<Translate<N>> {
  const { locale, namespace } =
    typeof given === "object" ? given : { namespace: given };
  return (await translate(locale, namespace)) as unknown as Translate<N>;
}

const format = cache(async (locale: GivenLocale | undefined) =>
  formatter(await language(locale)),
);

export async function getFormatter({
  locale,
}: { locale?: GivenLocale } = {}): Promise<Formatter> {
  return format(locale);
}

const currentLocale = cache(getLocale);
const currentTimeZone = cache(getTimeZone);
const currentMessages = cache(getMessages);

export function useLocale(): Locale {
  return asked(request().locale) ?? use(currentLocale());
}

export function useTimeZone(): string {
  return use(currentTimeZone());
}

export function useMessages(): Messages {
  return use(currentMessages());
}

export function useTranslations<
  const N extends Namespace | undefined = undefined,
>(namespace?: N): Translate<N> {
  return use(translate(undefined, namespace)) as unknown as Translate<N>;
}

export function useFormatter(): Formatter {
  return use(format(undefined));
}

export function useNow(): Date {
  return now();
}

type ProviderProps = {
  locale?: GivenLocale;
  scope?: Scope;
  messages?: Messages;
  timeZone?: string;
  now?: Date;
  children?: ReactNode;
};

export async function I18nProvider({
  locale,
  scope = "",
  messages,
  timeZone: zone,
  now: time,
  children,
}: ProviderProps): Promise<ReactNode> {
  const current = asked(locale) ?? (await getLocale());
  return (
    <ClientProvider
      locale={current}
      timeZone={zone ?? (await getTimeZone())}
      now={time}
      messages={messages ?? (await getMessages({ locale: current, scope }))}
    >
      {children}
    </ClientProvider>
  );
}

export function Link(props: LinkProps): ReactNode {
  return <LinkFrom from={useLocale()} {...props} />;
}

export function usePathname(): never {
  throw new Error(
    'usePathname works in client components only. Add "use client" to the file.',
  );
}

export function useRouter(): never {
  throw new Error(
    'useRouter works in client components only. Add "use client" to the file.',
  );
}
