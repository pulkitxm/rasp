import type { Section } from "../markup";

const messages = `{
  "Shop": {
    "greeting": "Good morning, {name}!",
    "basket": "{count, plural, =0 {Your basket is empty} one {# loaf in your basket} other {# loaves in your basket}}",
    "guest": "You are the {place, selectordinal, one {#st} two {#nd} few {#rd} other {#th}} guest today",
    "role": "{role, select, owner {You can change the prices} other {You can place orders}}",
    "total": "Total: {total, number, price}",
    "opens": "We open on {day, date, day}",
    "ready": "Ready at {time, time, short}",
    "share": "{part, number, percent} of our flour is organic",
    "braces": "Write '{name}' to insert a name",
    "story": "Read <link>our story</link> or <b>come by</b>.",
    "bread": ["Rye bread", "Sourdough", "Baguette"]
  }
}`;

export const sections: Section[] = [
  {
    title: "The texts of the examples",
    blocks: [
      "The form of the texts is ICU MessageFormat, the one that most translation tools and services know. The examples below use this file and its German counterpart:",
      { code: messages, title: "messages/en.json" },
      'In a component, `t` comes from `useTranslations("Shop")`. The results in the tables are what the written code returned, with the time zone of Vienna.',
    ],
  },
  {
    title: "Values",
    blocks: [
      "A name in braces is filled in by the call. To show braces, put them in single quotes.",
      {
        table: {
          head: ["Call", "English", "German"],
          rows: [
            [
              '`t("greeting", { name: "Ada" })`',
              "Good morning, Ada!",
              "Guten Morgen, Ada!",
            ],
            [
              '`t("braces")`',
              "Write {name} to insert a name",
              "Schreibe {name}, um einen Namen einzusetzen",
            ],
          ],
        },
      },
    ],
  },
  {
    title: "Plurals and choices",
    blocks: [
      "`plural` picks a text by an amount, and `#` shows the amount. English has two forms, `one` and `other`. Polish has four and Japanese one: write the forms that each language needs, and `rasp i18n check` names one that is missing. `=0` is for exactly that number.",
      {
        table: {
          head: ["Call", "English", "German"],
          rows: [
            [
              '`t("basket", { count: 0 })`',
              "Your basket is empty",
              "Noch kein Brot im Korb",
            ],
            [
              '`t("basket", { count: 1 })`',
              "1 loaf in your basket",
              "1 Brot im Korb",
            ],
            [
              '`t("basket", { count: 3 })`',
              "3 loaves in your basket",
              "3 Brote im Korb",
            ],
          ],
        },
      },
      "`selectordinal` does the same for places, and `select` picks by a word. `other` is the text for every other word:",
      {
        table: {
          head: ["Call", "English", "German"],
          rows: [
            [
              '`t("guest", { place: 22 })`',
              "You are the 22nd guest today",
              "Du bist heute der 22. Gast",
            ],
            [
              '`t("role", { role: "owner" })`',
              "You can change the prices",
              "Du kannst die Preise ändern",
            ],
            [
              '`t("role", { role: "guest" })`',
              "You can place orders",
              "Du kannst bestellen",
            ],
          ],
        },
      },
      "These forms can be inside each other. `offset:1` subtracts from an amount before it is shown, for texts such as `Ada and 4 guests come`.",
    ],
  },
  {
    title: "Numbers and dates",
    blocks: [
      "Numbers, prices and dates look different in each language. Inside a text, name the kind and a style:",
      {
        table: {
          head: ["Call", "English", "German"],
          rows: [
            [
              '`t("total", { total: 1234.5 })`',
              "Total: €1,234.50",
              "Summe: 1.234,50 €",
            ],
            [
              '`t("share", { part: 0.85 })`',
              "85% of our flour is organic",
              "Bio-Anteil im Mehl: 85 %",
            ],
            [
              '`t("opens", { day })`',
              "We open on Monday, March 1",
              "Wir öffnen am Montag, 1. März",
            ],
            [
              '`t("ready", { time: day })`',
              "Ready at 7:30 AM",
              "Fertig um 07:30",
            ],
          ],
        },
      },
      "`percent`, and `short`, `medium`, `long` and `full` for dates and times, are always there. `price` and `day` are names of our own. They are set once for the whole app, next to the time zone:",
      {
        code: '[i18n.generate]\ntime-zone = "Europe/Vienna"\n\n[i18n.generate.formats]\nnumber.price = { style = "currency", currency = "EUR" }\ndate-time.day = { weekday = "long", day = "numeric", month = "long" }',
        title: "rasp.toml",
      },
      "The options are those of `Intl.NumberFormat`, `Intl.DateTimeFormat` and `Intl.ListFormat`, which every browser has. Set the time zone: without it, dates use the zone of the server.",
      "A number or a date that stands alone needs no text. `useFormatter` formats it, and takes a name from `rasp.toml` or options in place:",
      {
        code: 'import { useFormatter } from "#i18n";\n\nexport function Bill({ total, paid }: { total: number; paid: Date }) {\n  const format = useFormatter();\n  return (\n    <p>\n      {format.number(total, "price")}, {format.dateTime(paid, "day")}\n    </p>\n  );\n}',
        title: "src/components/bill.tsx",
      },
      {
        table: {
          head: ["Call", "English", "German"],
          rows: [
            ['`format.number(1234.5, "price")`', "€1,234.50", "1.234,50 €"],
            [
              '`format.dateTime(day, { dateStyle: "medium" })`',
              "Mar 1, 2027",
              "01.03.2027",
            ],
            [
              '`format.dateTimeRange(day, friday, { dateStyle: "medium" })`',
              "Mar 1 – 5, 2027",
              "01.–05.03.2027",
            ],
            ["`format.relativeTime(friday, day)`", "in 4 days", "in 4 Tagen"],
            [
              '`format.list(names, { type: "conjunction" })`',
              "Ada, Ben, and Cleo",
              "Ada, Ben und Cleo",
            ],
            [
              '`format.displayName("AT", { type: "region" })`',
              "Austria",
              "Österreich",
            ],
          ],
        },
      },
    ],
  },
  {
    title: "Links and other markup in a text",
    blocks: [
      "A translator should see a whole sentence, also when a part of it is a link. Put a tag around that part, with any name. `t.rich` calls your function with what is inside:",
      {
        code: 'import { Link, useTranslations } from "#i18n";\n\nexport function Story() {\n  const t = useTranslations("Shop");\n  return (\n    <p>\n      {t.rich("story", {\n        link: (inside) => <Link href="/story">{inside}</Link>,\n        b: (inside) => <b>{inside}</b>,\n      })}\n    </p>\n  );\n}',
        title: "src/components/story.tsx",
      },
      "Each language puts the link where its grammar wants it. `t.markup` is the same for plain strings, for example in a mail: its functions take and return text.",
    ],
  },
  {
    title: "Lists and whole groups",
    blocks: [
      "`t.raw` returns a value of the file as it is, with its type. Use it for lists that differ in length:",
      {
        code: 'import { useTranslations } from "#i18n";\n\nexport function Bread() {\n  const t = useTranslations("Shop");\n  return (\n    <ul>\n      {t.raw("bread").map((name) => (\n        <li key={name}>{name}</li>\n      ))}\n    </ul>\n  );\n}',
        title: "src/components/bread.tsx",
      },
      "rasp keeps the raw form only of keys that your code reads this way. `t.has(key)` says whether a text exists.",
    ],
  },
  {
    title: "What the editor shows",
    blocks: [
      'The written module holds a type for each text. Your editor needs no plugin for it. While you type `t("`, it lists the keys of the group, and inside the braces it lists the values that the text needs.',
      "A mistake is an error of TypeScript, before the page runs. This component has five:",
      {
        code: 'import { useTranslations } from "#i18n";\n\nexport function Wrong() {\n  const t = useTranslations("Home");\n  const basket = useTranslations("Basket");\n  useTranslations("House");\n  return (\n    <>\n      {t("headline")}\n      {t("greeting")}\n      {t("greeting", { person: "Ada" })}\n      {basket("count", { count: "three" })}\n    </>\n  );\n}',
        title: "src/wrong.tsx",
      },
      {
        code: "$ npx tsc --noEmit\nsrc/wrong.tsx(6,19): error TS2345: Argument of type '\"House\"' is not assignable to parameter of type 'KnownNamespace | undefined'.\nsrc/wrong.tsx(9,10): error TS2345: Argument of type '\"headline\"' is not assignable to parameter of type '\"greeting\" | \"title\"'.\nsrc/wrong.tsx(10,8): error TS2554: Expected 2-3 arguments, but got 1.\nsrc/wrong.tsx(11,24): error TS2353: Object literal may only specify known properties, and 'person' does not exist in type 'Given<{ name: Text; }, string>'.\nsrc/wrong.tsx(12,26): error TS2322: Type 'string' is not assignable to type 'Count'.",
      },
      {
        table: {
          head: ["In the text", "What the call has to give"],
          rows: [
            [
              "`{name}`",
              "Text or a number. In `t.rich` also an element of React",
            ],
            ["`{count, plural, ...}`, `{total, number}`", "A number"],
            [
              "`{day, date}`, `{time, time}`",
              "A `Date`, or a number of milliseconds",
            ],
            [
              "`{role, select, owner {...} other {...}}`",
              "`owner`, which the editor suggests, or any other word",
            ],
            ["`<link>...</link>`", "A function"],
          ],
        },
      },
      "An app with many keys that are put together while it runs can set `strict = false` under `[i18n.generate]`. Then every key is allowed, the editor still suggests the known ones, and `rasp i18n generate` names each call that lacks a value.",
    ],
  },
  {
    title: "When a text is missing",
    blocks: [
      "A text that a language lacks is shown in the source language, and rasp says so each time it runs:",
      {
        code: "$ rasp i18n generate\n! de has no translation of 1 text, so the text in en is shown\n    2 <I18nProvider>\n+ 4 texts in 2 languages, 2 sent to the browser\nWrote 1 file in 67ms",
      },
      "`rasp i18n check` names the key and the file, and fails in CI. When a key exists in no language, or a call leaves out a value, the page shows the key and writes a line to the console.",
      "To send these errors to your own service, or to show something else, write a module and name it:",
      {
        code: "export function onError(error: Error) {\n  console.warn(error.message);\n}\n\nexport function getMessageFallback({ key }: { key: string }) {\n  return `(${key})`;\n}",
        title: "src/i18n/errors.ts",
      },
      {
        code: '[i18n.generate]\nhandlers = "src/i18n/errors.ts"',
        title: "rasp.toml",
      },
    ],
  },
];
