import type { ReactNode } from "react";
import type { Locale } from "./settings";
import type { KnownNamespace, Texts, Tree } from "./texts";

export type Text = string | number | bigint;
export type Count = number | bigint;
export type When = Date | number;
export type Choice<Known extends string> =
  Known | number | boolean | (string & {});
export type Tag = { readonly tag: never };

export type GivenLocale = Locale | (string & {});
export type FormatName<Known> = Known;
export type Namespace = KnownNamespace;
export type Joined<N, K extends string> = N extends string ? `${N}.${K}` : K;
type Below<N extends string, Full> = Full extends `${N}.${infer K}` ? K : never;
export type Key<N extends Namespace | undefined = undefined> = N extends string
  ? Below<N, keyof Texts>
  : keyof Texts;
export type Known<N extends Namespace | undefined, K extends string> =
  K extends Key<N> ? K : Key<N>;

type Every<T> = (T extends unknown ? (each: T) => void : never) extends (
  every: infer All,
) => void
  ? All
  : never;
type Given<Values, Out> = {
  [Name in keyof Values]: Values[Name] extends Tag | undefined
    ? (inside: Out) => Out
    : Text extends Values[Name]
      ? Values[Name] | Out
      : Values[Name];
};
type NamedFormats = {
  number?: Record<string, Intl.NumberFormatOptions>;
  dateTime?: Record<string, Intl.DateTimeFormatOptions>;
};
export type Args<K extends string, Out> = [K] extends [keyof Texts]
  ? {} extends Every<Texts[K]>
    ? [values?: Given<Every<Texts[K]>, Out>, formats?: NamedFormats]
    : [values: Given<Every<Texts[K]>, Out>, formats?: NamedFormats]
  : unknown[];

type At<Node, Path extends string> = Path extends `${infer Head}.${infer Rest}`
  ? At<Step<Node, Head>, Rest>
  : Step<Node, Path>;
type Step<Node, Name extends string> = Name extends keyof Node
  ? Node[Name]
  : Node extends readonly (infer Item)[]
    ? Name extends `${number}`
      ? Item
      : never
    : never;
export type RawOf<N, K extends string> = At<Tree, Joined<N, K>>;
export type RawKey<N, K extends string> = K &
  ([RawOf<N, K>] extends [never] ? never : unknown);

export type Rich = (inside: ReactNode) => ReactNode;
