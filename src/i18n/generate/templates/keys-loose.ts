import type { ReactNode } from "react";
import type { Locale } from "./settings";
import type { KnownNamespace, Texts } from "./texts";

export type Text = string | number | bigint;
export type Count = number | bigint;
export type When = Date | number;
export type Choice<Known extends string> =
  Known | number | boolean | (string & {});
export type Tag = { readonly tag: never };

export type GivenLocale = Locale | (string & {});
export type FormatName<Known> = Known | (string & {});
export type Namespace = KnownNamespace | (string & {});
export type Joined<N, K extends string> = N extends string ? `${N}.${K}` : K;
type Below<N extends string, Full> = Full extends `${N}.${infer K}` ? K : never;
export type Key<N extends Namespace | undefined = undefined> =
  (N extends string ? Below<N, keyof Texts> : keyof Texts) | (string & {});
export type Known<N extends Namespace | undefined, K extends string> =
  K | Key<N>;

type NamedFormats = {
  number?: Record<string, Intl.NumberFormatOptions>;
  dateTime?: Record<string, Intl.DateTimeFormatOptions>;
};
// biome-ignore lint/suspicious/noExplicitAny: raw values can have any type
type Anything = any;
export type Args<K extends string, Out> = [
  values?: Record<
    K extends string ? string : never,
    Text | boolean | Date | null | undefined | Out | ((inside: Out) => Out)
  >,
  formats?: NamedFormats,
];
export type RawOf<N, K extends string> =
  Joined<N, K> extends string ? Anything : never;
export type RawKey<N, K extends string> = N extends undefined ? K : K;

export type Rich = (inside: ReactNode) => ReactNode;
