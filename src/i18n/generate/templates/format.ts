import { cloneElement, isValidElement, type ReactNode } from "react";
import { formats, type Locale } from "./settings";
import type { Args, Joined, Key, Known, Namespace, RawKey, RawOf, Rich } from "./keys";

type Branches = { readonly [branch: string]: Message };
type Part =
  | string
  | 0
  | readonly [name: string, kind?: undefined]
  | readonly [name: string, kind: "plural" | "ordinal", branches: Branches, offset?: number]
  | readonly [name: string, kind: "select", branches: Branches]
  | readonly [name: string, kind: "number", style?: string | NumberStyle]
  | readonly [name: string, kind: "date" | "time", style?: string | Intl.DateTimeFormatOptions]
  | readonly [name: string, kind: "tag", inside: Message];

export type Message = string | readonly Part[];
export type Raw = string | number | boolean | null | readonly Raw[] | { readonly [key: string]: Raw };
export type Messages = { readonly [key: string]: Message | Raw };
export type NumberStyle = Intl.NumberFormatOptions & { scale?: number };
export type Formats = {
  readonly number?: { readonly [name: string]: NumberStyle };
  readonly dateTime?: { readonly [name: string]: Intl.DateTimeFormatOptions };
  readonly list?: { readonly [name: string]: Intl.ListFormatOptions };
};

type Values = { readonly [name: string]: unknown };
type Language = { readonly locale: string; readonly timeZone: string | undefined };
type When = Date | number;
type NumberFormat = keyof typeof formats.number | NumberStyle;
type DateFormat = keyof typeof formats.dateTime | Intl.DateTimeFormatOptions;
type ListFormat = keyof typeof formats.list | Intl.ListFormatOptions;
type RelativeOptions = {
  now?: When;
  unit?: Intl.RelativeTimeFormatUnit;
  style?: Intl.RelativeTimeFormatStyle;
  numberingSystem?: string;
};

const usual: Required<Formats> & { time: { readonly [name: string]: Intl.DateTimeFormatOptions } } = {
  number: { integer: { maximumFractionDigits: 0 }, percent: { style: "percent" } },
  dateTime: {
    short: { month: "numeric", day: "numeric", year: "2-digit" },
    medium: { month: "short", day: "numeric", year: "numeric" },
    long: { month: "long", day: "numeric", year: "numeric" },
    full: { weekday: "long", month: "long", day: "numeric", year: "numeric" },
  },
  time: {
    short: { hour: "numeric", minute: "numeric" },
    medium: { hour: "numeric", minute: "numeric", second: "numeric" },
    long: { hour: "numeric", minute: "numeric", second: "numeric", timeZoneName: "short" },
    full: { hour: "numeric", minute: "numeric", second: "numeric", timeZoneName: "short" },
  },
  list: {},
};

const units = [
  ["year", 31536000],
  ["month", 2628000],
  ["week", 604800],
  ["day", 86400],
  ["hour", 3600],
  ["minute", 60],
  ["second", 1],
] as const;

const made = new Map<string, unknown>();

function once<Options, Made>(Kind: new (locale: string, options: Options) => Made, locale: string, options: Options): Made {
  const id = `${Kind.name} ${locale} ${JSON.stringify(options)}`;
  const known = made.get(id) as Made | undefined;
  if (known) return known;
  const fresh = new Kind(locale, options);
  made.set(id, fresh);
  return fresh;
}

function formatNumber(value: number | bigint, { scale, ...options }: NumberStyle, locale: string): string {
  const scaled = scale === undefined ? value : Number(value) * scale;
  return once(Intl.NumberFormat, locale, options).format(scaled);
}

function dates(options: Intl.DateTimeFormatOptions, { locale, timeZone }: Language): Intl.DateTimeFormat {
  return once(Intl.DateTimeFormat, locale, timeZone ? { timeZone, ...options } : options);
}

function named<Options>(style: string | Options | undefined, ...known: ({ readonly [name: string]: Options } | undefined)[]): Options | undefined {
  if (typeof style !== "string") return style;
  for (const styles of known) if (styles && Object.hasOwn(styles, style)) return styles[style];
  return undefined;
}

function keyed(nodes: readonly ReactNode[]): ReactNode[] {
  const joined: ReactNode[] = [];
  for (const node of nodes) {
    const last = joined.length - 1;
    if (typeof node === "string" && typeof joined[last] === "string") joined[last] += node;
    else joined.push(node);
  }
  return joined.map((node, at) => (isValidElement(node) && node.key === null ? cloneElement(node, { key: at }) : node));
}

function branch(branches: Branches, name: string): Message {
  return (Object.hasOwn(branches, name) ? branches[name] : branches["other"]) ?? "";
}

function fill(message: Message, values: Values, extra: Formats | undefined, language: Language, wrap: (nodes: ReactNode[]) => ReactNode, count?: number): ReactNode[] {
  if (typeof message === "string") return [message];
  const { locale } = language;
  const inside = (inner: Message, of = count) => fill(inner, values, extra, language, wrap, of);
  return message.flatMap((part): ReactNode | ReactNode[] => {
    if (typeof part === "string") return part;
    if (part === 0) return count === undefined ? "#" : formatNumber(count, {}, locale);
    const name = part[0];
    const value = values[name];
    if (part[1] === "tag") {
      const content = inside(part[2]);
      return typeof value === "function" ? (value(wrap(content)) as ReactNode) : [`<${name}>`, ...content, `</${name}>`];
    }
    if (!Object.hasOwn(values, name)) {
      console.error(`The text needs a value for {${name}}, and none was given.`);
      return `{${name}}`;
    }
    switch (part[1]) {
      case undefined:
        if (value === null || value === undefined || value === false) return "";
        return typeof value === "object" ? (value as ReactNode) : String(value);
      case "select":
        return inside(branch(part[2], String(value)));
      case "plural":
      case "ordinal": {
        const exact = part[2][`=${value}`];
        const amount = Number(value) - (part[3] ?? 0);
        const type = part[1] === "plural" ? "cardinal" : "ordinal";
        return inside(exact ?? branch(part[2], once(Intl.PluralRules, locale, { type }).select(amount)), amount);
      }
      case "number":
        return formatNumber(value as number, named(part[2], extra?.number, formats.number, usual.number) ?? {}, locale);
      case "date":
        return dates(named(part[2], extra?.dateTime, formats.dateTime, usual.dateTime) ?? {}, language).format(value as When);
      case "time":
        return dates(named(part[2] ?? "medium", extra?.dateTime, formats.dateTime, usual.time) ?? usual.time["medium"] ?? {}, language).format(value as When);
    }
  });
}

export interface Translate<N extends Namespace | undefined = undefined> {
  <K extends string>(key: Known<N, K>, ...rest: Args<Joined<N, K>, string>): string;
  rich<K extends string>(key: Known<N, K>, ...rest: Args<Joined<N, K>, ReactNode>): ReactNode;
  markup<K extends string>(key: Known<N, K>, ...rest: Args<Joined<N, K>, string>): string;
  raw<const K extends string>(key: RawKey<N, K>): RawOf<N, K>;
  has(key: string): key is Key<N>;
}

export type { Rich };

export function translator<N extends Namespace | undefined = undefined>(messages: Messages, language: Language, namespace?: N): Translate<N> {
  const full = (key: string) => (namespace ? `${namespace}.${key}` : key);
  const missing = (key: string) => {
    console.error(`There is no text for "${key}" in ${language.locale}. If the key is right, run "rasp i18n generate".`);
    return key;
  };
  const nodes = (key: string, values: Values, extra: Formats | undefined, wrap: (nodes: ReactNode[]) => ReactNode) => {
    const id = full(key);
    return Object.hasOwn(messages, id) ? fill(messages[id] as Message, values, extra, language, wrap) : [missing(id)];
  };
  const text = (key: string, values: Values = {}, extra?: Formats) => nodes(key, values, extra, (inner) => inner.join("")).join("");
  const raw = (key: string) => {
    const id = full(key);
    const steps = id.split(".");
    for (let end = steps.length; end > 0; end -= 1) {
      const stored = `raw:${steps.slice(0, end).join(".")}`;
      if (!Object.hasOwn(messages, stored)) continue;
      let value: unknown = messages[stored];
      for (const step of steps.slice(end)) value = (value as Values | null | undefined)?.[step];
      if (value !== undefined) return value;
    }
    return missing(id);
  };
  const rich = (key: string, values: Values = {}, extra?: Formats) => {
    const content = keyed(nodes(key, values, extra, (inner) => keyed(inner)));
    return content.length === 1 ? content[0] : content;
  };
  const has = (key: string) => Object.hasOwn(messages, full(key));
  return Object.assign(text, { rich, markup: text, raw, has }) as unknown as Translate<N>;
}

export interface Formatter {
  number(value: number | bigint, format?: NumberFormat, more?: NumberStyle): string;
  dateTime(value: When, format?: DateFormat, more?: Intl.DateTimeFormatOptions): string;
  dateTimeRange(from: When, to: When, format?: DateFormat, more?: Intl.DateTimeFormatOptions): string;
  relativeTime(value: When, options?: When | RelativeOptions): string;
  list(values: Iterable<string>, format?: ListFormat, more?: Intl.ListFormatOptions): string;
  list(values: Iterable<ReactNode>, format?: ListFormat, more?: Intl.ListFormatOptions): ReactNode;
  displayName(value: string, options: Intl.DisplayNamesOptions): string;
}

export function formatter(language: Language): Formatter {
  const { locale } = language;
  const span = (format: DateFormat | undefined, more: Intl.DateTimeFormatOptions | undefined) =>
    dates({ ...named<Intl.DateTimeFormatOptions>(format, formats.dateTime), ...more }, language);
  const list = (values: Iterable<ReactNode>, format?: ListFormat, more?: Intl.ListFormatOptions) => {
    const items = [...values];
    const options = { ...named<Intl.ListFormatOptions>(format, formats.list), ...more };
    const parts = once(Intl.ListFormat, locale, options).formatToParts(items.map((_, at) => `${at}`));
    const joined = keyed(parts.map(({ type, value }) => (type === "element" ? items[Number(value)] : value)));
    return joined.length < 2 ? (joined[0] ?? "") : joined;
  };
  return {
    number: (value, format, more) => formatNumber(value, { ...named<NumberStyle>(format, formats.number), ...more }, locale),
    dateTime: (value, format, more) => span(format, more).format(value),
    dateTimeRange: (from, to, format, more) => span(format, more).formatRange(from, to),
    relativeTime: (value, given) => {
      const { now = Date.now(), unit, ...options } = typeof given === "object" && !(given instanceof Date) ? given : { now: given };
      const seconds = (Number(value) - Number(now)) / 1000;
      const size = (name: string) => units.find(([known]) => name === known || name === `${known}s`)?.[1];
      const [best, length] = unit ? [unit, size(unit) ?? 7884000] : (units.find(([, least]) => Math.abs(seconds) >= least) ?? (["second", 1] as const));
      const numeric = best === "second" ? "auto" : "always";
      return once(Intl.RelativeTimeFormat, locale, { numeric, ...options }).format(Math.round(seconds / length), best);
    },
    list: list as Formatter["list"],
    displayName: (value, options) => once(Intl.DisplayNames, locale, options).of(value) ?? value,
  };
}

export type { Locale };
