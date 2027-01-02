import { cloneElement, isValidElement, type ReactNode } from "react";
import { handlers } from "./handlers";
import { load } from "./messages";
import {
  defaultLocale,
  formats,
  type Locale,
  locales,
  timeZone,
} from "./settings";
import type {
  Args,
  FormatName,
  GivenLocale,
  Joined,
  Known,
  Namespace,
  RawKey,
  RawOf,
  Rich,
} from "./keys";

type Branches = { readonly [branch: string]: Message };
type Part =
  | string
  | 0
  | readonly [name: string, kind?: undefined]
  | readonly [
      name: string,
      kind: "plural" | "ordinal",
      branches: Branches,
      offset?: number,
    ]
  | readonly [name: string, kind: "select", branches: Branches]
  | readonly [name: string, kind: "number", style?: string | NumberStyle]
  | readonly [
      name: string,
      kind: "date" | "time",
      style?: string | Intl.DateTimeFormatOptions,
    ]
  | readonly [name: string, kind: "tag", inside: Message]
  | readonly [bare: string, kind: "source", filled?: string];

export type Message = string | readonly Part[];
export type Raw =
  | string
  | number
  | boolean
  | null
  | readonly Raw[]
  | { readonly [key: string]: Raw };
export type Messages = { readonly [key: string]: Message | Raw };
export type NumberStyle = Intl.NumberFormatOptions & { scale?: number };
export type Formats = {
  readonly number?: { readonly [name: string]: NumberStyle };
  readonly dateTime?: { readonly [name: string]: Intl.DateTimeFormatOptions };
  readonly list?: { readonly [name: string]: Intl.ListFormatOptions };
};

type Values = { readonly [name: string]: unknown };
type Code =
  | "MISSING_MESSAGE"
  | "MISSING_FORMAT"
  | "INSUFFICIENT_PATH"
  | "INVALID_MESSAGE"
  | "FORMATTING_ERROR";
type Failure = Error & { readonly code: Code };
type Language = {
  readonly locale: string;
  readonly timeZone: string | undefined;
  readonly now?: Date | undefined;
  readonly onError?: ((error: Failure) => void) | undefined;
  readonly getMessageFallback?:
    | ((info: {
        key: string;
        namespace?: string | undefined;
        error: Failure;
      }) => string)
    | undefined;
};
type When = Date | number;
type Group = keyof Formats;
type NumberFormat = FormatName<keyof typeof formats.number> | NumberStyle;
type DateFormat =
  FormatName<keyof typeof formats.dateTime> | Intl.DateTimeFormatOptions;
type ListFormat =
  FormatName<keyof typeof formats.list> | Intl.ListFormatOptions;
type RelativeOptions = {
  now?: When;
  unit?: Intl.RelativeTimeFormatUnit;
  style?: Intl.RelativeTimeFormatStyle;
  numberingSystem?: string;
};

const usual: {
  readonly [kind in "number" | "date" | "time"]: {
    readonly [name: string]: object;
  };
} = {
  number: {
    integer: { maximumFractionDigits: 0 },
    percent: { style: "percent" },
    currency: { style: "currency" },
  },
  date: {
    short: { month: "numeric", day: "numeric", year: "2-digit" },
    medium: { month: "short", day: "numeric", year: "numeric" },
    long: { month: "long", day: "numeric", year: "numeric" },
    full: { weekday: "long", month: "long", day: "numeric", year: "numeric" },
  },
  time: {
    short: { hour: "numeric", minute: "numeric" },
    medium: { hour: "numeric", minute: "numeric", second: "numeric" },
    long: {
      hour: "numeric",
      minute: "numeric",
      second: "numeric",
      timeZoneName: "short",
    },
    full: {
      hour: "numeric",
      minute: "numeric",
      second: "numeric",
      timeZoneName: "short",
    },
  },
};

const seconds: { readonly [unit: string]: number } = {
  year: 31536000,
  quarter: 7884000,
  month: 2628000,
  week: 604800,
  day: 86400,
  hour: 3600,
  minute: 60,
  second: 1,
};

const made = new Map<string, unknown>();

function once<Options, Made>(
  Kind: new (locale: string, options: Options) => Made,
  locale: string,
  options: Options,
): Made {
  const id = `${Kind.name} ${locale} ${JSON.stringify(options)}`;
  const known = made.get(id) as Made | undefined;
  if (known) return known;
  const fresh = new Kind(locale, options);
  made.set(id, fresh);
  return fresh;
}

function dates(
  options: Intl.DateTimeFormatOptions,
  { locale, timeZone }: Language,
): Intl.DateTimeFormat {
  return once(Intl.DateTimeFormat, locale, {
    ...options,
    timeZone: options.timeZone ?? timeZone,
  });
}

function failure(code: Code, text: string): Failure {
  return Object.assign(new Error(text), { code });
}

function attempt<Result>(
  { onError = console.error }: Language,
  run: () => Result,
  instead: (error: Failure) => Result,
): Result {
  try {
    return run();
  } catch (error) {
    const failed: Failure = Object.assign(error as Error, {
      code: (error as Partial<Failure>).code ?? "FORMATTING_ERROR",
    });
    onError(failed);
    return instead(failed);
  }
}

const kept = new WeakMap<object, Map<string, unknown>>();

function keep<Made>(
  part: object,
  { locale, timeZone }: Language,
  make: () => Made,
): Made {
  const id = `${locale} ${timeZone}`;
  const all = (kept.get(part) ?? new Map()) as Map<string, Made>;
  const known = all.get(id);
  if (known) return known;
  const fresh = make();
  kept.set(part, all.set(id, fresh));
  return fresh;
}

function add(nodes: unknown[], node: unknown): void {
  const last = nodes.length - 1;
  if (typeof node === "string" && typeof nodes[last] === "string")
    nodes[last] += node;
  else nodes.push(node);
}

function keyed(nodes: readonly unknown[]): unknown[] {
  return nodes.map((node, at) =>
    isValidElement(node) && node.key === null
      ? cloneElement(node, { key: at })
      : node,
  );
}

type Filling = {
  readonly values: Values | undefined;
  readonly extra: Formats | undefined;
  readonly language: Language;
  readonly isRich: boolean;
};
type Styled = Extract<
  Part,
  readonly [string, "number" | "date" | "time", ...unknown[]]
>;

const amounts = {};

function styleOf(
  [, kind, style = kind === "time" ? "medium" : undefined]: Styled,
  extra: Formats | undefined,
): object {
  if (typeof style !== "string") return { ...style };
  const group = kind === "number" ? kind : "dateTime";
  return {
    ...usual[kind][style],
    ...(extra?.[group]?.[style] ?? (formats as Formats)[group]?.[style]),
  };
}

function formatted(
  part: Styled,
  value: number | bigint,
  { extra, language }: Filling,
): string {
  const make = () => {
    const { scale, ...options }: NumberStyle = styleOf(part, extra);
    const made =
      part[1] === "number"
        ? once(Intl.NumberFormat, language.locale, options)
        : dates(options as Intl.DateTimeFormatOptions, language);
    return { made, scale };
  };
  const { made, scale } = extra ? make() : keep(part, language, make);
  const scaled = !scale
    ? value
    : typeof value === "bigint"
      ? value * BigInt(scale)
      : value * scale;
  return made.format(scaled as number);
}

function fill(
  nodes: unknown[],
  message: Message,
  filling: Filling,
  count = 0,
): unknown[] {
  if (typeof message === "string") {
    if (message) add(nodes, message);
    return nodes;
  }
  const { values, language, isRich } = filling;
  const { locale } = language;
  for (const part of message) {
    if (typeof part === "string") {
      add(nodes, part);
      continue;
    }
    if (part === 0) {
      add(
        nodes,
        keep(amounts, language, () =>
          once(Intl.NumberFormat, locale, {}),
        ).format(count),
      );
      continue;
    }
    const [name, kind] = part;
    if (kind === "source") {
      const text = values ? part[2] : name;
      if (!text)
        throw failure("INVALID_MESSAGE", "The text is not a valid message.");
      add(nodes, text);
      continue;
    }
    if (!values) {
      add(nodes, kind === "tag" ? `<${name}>` : `{${name}}`);
      if (kind === "tag")
        add(fill(nodes, part[2], filling, count), `</${name}>`);
      continue;
    }
    if (!(name in values))
      throw new Error(`The text needs a value for "${name}".`);
    const value = values[name] as number;
    switch (kind) {
      case undefined: {
        const type = typeof value as string;
        add(
          nodes,
          type === "string"
            ? value
            : type === "number" || type === "bigint"
              ? `${value}`
              : value || "",
        );
        break;
      }
      case "tag": {
        if (typeof value !== "function")
          throw new Error(`The value for <${name}> has to be a function.`);
        const inside = fill([], part[2], filling, count);
        const content = (value as (inside: unknown) => unknown)(
          isRich ? keyed(inside) : inside.join(),
        );
        for (const node of Array.isArray(content) ? content : [content])
          add(nodes, node);
        break;
      }
      case "select":
        fill(
          nodes,
          (Object.hasOwn(part[2], value) ? part[2][value] : part[2]["other"]) ??
            "",
          filling,
        );
        break;
      case "plural":
      case "ordinal": {
        const [, , branches, offset = 0] = part;
        const amount = Number(value) - offset;
        const rules = () =>
          keep(part, language, () =>
            once(Intl.PluralRules, locale, {
              type: kind === "plural" ? "cardinal" : "ordinal",
            }),
          );
        fill(
          nodes,
          branches[`=${value}`] ??
            branches[rules().select(amount)] ??
            branches["other"] ??
            "",
          filling,
          amount,
        );
        break;
      }
      default:
        add(nodes, formatted(part, value, filling));
    }
  }
  return nodes;
}

export interface Translate<N extends Namespace | undefined = undefined> {
  <K extends string>(
    key: Known<N, K>,
    ...rest: Args<Joined<N, K>, string>
  ): string;
  rich<K extends string>(
    key: Known<N, K>,
    ...rest: Args<Joined<N, K>, ReactNode>
  ): ReactNode;
  markup<K extends string>(
    key: Known<N, K>,
    ...rest: Args<Joined<N, K>, string>
  ): string;
  raw<const K extends string>(key: RawKey<N, K>): RawOf<N, K>;
  has<K extends string>(key: RawKey<N, K>): boolean;
}

export type { Rich };

export function translator<N extends Namespace | undefined = undefined>(
  messages: Messages,
  language: Language,
  namespace?: N,
): Translate<N> {
  const full = (key: string) => (namespace ? `${namespace}.${key}` : key);
  const isAbove = (id: string) =>
    Object.keys(messages).some((known) => known.startsWith(`${id}.`));
  const checked = (key: string, run: (id: string) => unknown) =>
    attempt(
      language,
      () => run(full(key)),
      (error) =>
        language.getMessageFallback
          ? language.getMessageFallback({ key, namespace, error })
          : full(key),
    );
  const missing = (id: string) =>
    failure(
      isAbove(id) ? "INSUFFICIENT_PATH" : "MISSING_MESSAGE",
      `There is no text for "${id}" in ${language.locale}. If the key is right, run "rasp i18n generate".`,
    );
  const content = (
    key: string,
    values: Values | undefined,
    extra: Formats | undefined,
    isRich: boolean,
    isText?: boolean,
  ) =>
    checked(key, (id) => {
      if (!Object.hasOwn(messages, id)) throw missing(id);
      const message = messages[id] as Message;
      if (typeof message === "string") return message;
      const nodes = keyed(
        fill([], message, { values, extra, language, isRich }),
      );
      const node = nodes.length === 1 ? nodes[0] : nodes.length ? nodes : "";
      if (typeof node === "string") return node;
      const isNode = isValidElement(node) || Array.isArray(node);
      if (isText && isNode)
        throw failure(
          "INVALID_MESSAGE",
          `"${id}" got a value that is not text. Use t.rich for it.`,
        );
      return isNode ? node : String(node);
    });
  const text = (key: string, values?: Values, extra?: Formats) =>
    content(key, values, extra, false, true);
  const markup = (key: string, values?: Values, extra?: Formats) =>
    content(key, values, extra, false);
  const rich = (key: string, values?: Values, extra?: Formats) =>
    content(key, values, extra, true);
  const raw = (key: string) =>
    checked(key, (id) => {
      const steps = id.split(".");
      for (let end = steps.length; end > 0; end -= 1) {
        const stored = `raw:${steps.slice(0, end).join(".")}`;
        if (!Object.hasOwn(messages, stored)) continue;
        let value: unknown = messages[stored];
        for (const step of steps.slice(end))
          value = (value as Values | null | undefined)?.[step];
        if (value !== undefined && value !== null) return value;
      }
      throw missing(id);
    });
  const has = (key: string) =>
    Object.hasOwn(messages, full(key)) || isAbove(full(key));
  return Object.assign(text, {
    rich,
    markup,
    raw,
    has,
  }) as unknown as Translate<N>;
}

export interface Formatter {
  number(
    value: number | bigint,
    format?: NumberFormat,
    more?: NumberStyle,
  ): string;
  dateTime(
    value: When,
    format?: DateFormat,
    more?: Intl.DateTimeFormatOptions,
  ): string;
  dateTimeRange(
    from: When,
    to: When,
    format?: DateFormat,
    more?: Intl.DateTimeFormatOptions,
  ): string;
  relativeTime(value: When, options?: When | RelativeOptions): string;
  list(
    values: Iterable<string>,
    format?: ListFormat,
    more?: Intl.ListFormatOptions,
  ): string;
  list(
    values: Iterable<ReactNode>,
    format?: ListFormat,
    more?: Intl.ListFormatOptions,
  ): ReactNode;
  displayName(value: string, options: Intl.DisplayNamesOptions): string;
}

export function formatter(language: Language): Formatter {
  const { locale } = language;
  const styled = <Options extends object>(
    group: Group,
    format: string | Options | undefined,
    more: Options | undefined,
  ): Options => {
    const style =
      typeof format === "string"
        ? (formats as Formats)[group]?.[format]
        : format;
    if (typeof format === "string" && !style)
      throw failure(
        "MISSING_FORMAT",
        `There is no ${group} format with the name "${format}".`,
      );
    return { ...style, ...more } as Options;
  };
  const dateTime: Formatter["dateTime"] = (value, format, more) =>
    attempt(
      language,
      () =>
        dates(
          styled<Intl.DateTimeFormatOptions>("dateTime", format, more),
          language,
        ).format(value),
      () => String(value),
    );
  const list = (
    values: Iterable<ReactNode>,
    format?: ListFormat,
    more?: Intl.ListFormatOptions,
  ) => {
    const items = [...values];
    const names = items.map(
      (item, at) => `${typeof item === "object" ? at : item}`,
    );
    return attempt(
      language,
      () => {
        const parts = once(
          Intl.ListFormat,
          locale,
          styled<Intl.ListFormatOptions>("list", format, more),
        ).formatToParts(names);
        const joined: unknown[] = [];
        for (const { type, value } of parts)
          add(
            joined,
            type === "element" && typeof items[+value] === "object"
              ? items[+value]
              : value,
          );
        return joined.length === 1 && typeof joined[0] === "string"
          ? joined[0]
          : joined.length
            ? keyed(joined)
            : "";
      },
      () => names.join(),
    );
  };
  return {
    number: (value, format, more) =>
      attempt(
        language,
        () =>
          once(
            Intl.NumberFormat,
            locale,
            styled<NumberStyle>("number", format, more),
          ).format(value),
        () => String(value),
      ),
    dateTime,
    dateTimeRange: (from, to, format, more) =>
      attempt(
        language,
        () =>
          dates(
            styled<Intl.DateTimeFormatOptions>("dateTime", format, more),
            language,
          ).formatRange(from, to),
        () => `${dateTime(from)}\u2009\u2013\u2009${dateTime(to)}`,
      ),
    relativeTime: (value, given) =>
      attempt(
        language,
        () => {
          const { now, unit, style, numberingSystem }: RelativeOptions =
            typeof given === "object" && !(given instanceof Date)
              ? given
              : given === undefined
                ? {}
                : { now: given };
          const distance =
            (Number(new Date(value)) -
              Number(new Date(now ?? language.now ?? Date.now()))) /
            1000;
          const fits = (name: string) =>
            name !== "quarter" && Math.abs(distance) >= (seconds[name] ?? 0);
          const best =
            unit ??
            ((Object.keys(seconds).find(fits) ??
              "second") as Intl.RelativeTimeFormatUnit);
          const amount = Math.round(
            distance / (seconds[best.replace(/s$/, "")] ?? Number.NaN),
          );
          const options = {
            numeric: best === "second" ? "auto" : "always",
            style,
            numberingSystem,
          } as Intl.RelativeTimeFormatOptions;
          return once(Intl.RelativeTimeFormat, locale, options).format(
            amount,
            best,
          );
        },
        () => String(value),
      ),
    list: list as Formatter["list"],
    displayName: (value, options) =>
      attempt(
        language,
        () => once(Intl.DisplayNames, locale, options).of(value) as string,
        () => value,
      ),
  };
}

type Outside = Partial<Language> & { readonly locale: GivenLocale };

export async function createTranslator<
  const N extends Namespace | undefined = undefined,
>({
  locale: given,
  namespace,
  ...more
}: Outside & { readonly namespace?: N }): Promise<Translate<N>> {
  const locale = locales.find((each) => each === given) ?? defaultLocale;
  const { default: messages } = await load[locale]();
  return translator(
    messages,
    { ...handlers, timeZone, ...more, locale },
    namespace,
  );
}

export function createFormatter(given: Outside): Formatter {
  return formatter({ ...handlers, timeZone, ...given });
}

export type { Locale };
