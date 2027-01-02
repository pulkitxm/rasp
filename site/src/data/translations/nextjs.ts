import en from "../../../../tests/fixtures/docs/i18n-start/files/bakery/messages/en.json?raw";
import de from "../../../../tests/fixtures/docs/i18n-start/files/bakery/messages/de.json?raw";
import layout from "../../../../tests/fixtures/docs/i18n-start/files/bakery/src/app/[locale]/layout.tsx?raw";
import home from "../../../../tests/fixtures/docs/i18n-start/files/bakery/src/app/[locale]/page.tsx?raw";
import basket from "../../../../tests/fixtures/docs/i18n-start/files/bakery/src/components/basket.tsx?raw";
import basketPage from "../../../../tests/fixtures/docs/i18n-scope/files/bakery/src/app/[locale]/basket/page.tsx?raw";
import type { Section } from "../markup";
import { runs } from "./recorded";

export const sections = (
  started: string,
  scoped: string,
  moved: string,
): Section[] => {
  const [generated, stale] = runs(started);
  const [, written, checked, current] = runs(moved);
  return [
    {
      title: "What rasp does",
      blocks: [
        "Your texts stay in JSON or YAML files that you own. rasp reads them and your code, and does the rest:",
        {
          table: {
            head: ["Command", "What it does"],
            rows: [
              [
                "`rasp i18n generate`",
                "Writes the code that shows the texts: `t()`, links, and the choice of the language, with a type for each text",
              ],
              [
                "`rasp i18n check`",
                "Finds texts that a language lacks, broken texts, and texts that no page uses",
              ],
              [
                "`rasp i18n extract`",
                "Moves text out of your components into the files",
              ],
              [
                "`rasp i18n translate`",
                "Has a coding agent translate what is missing",
              ],
              [
                "`rasp i18n migrate`",
                "Moves an app from next-intl to all of this",
              ],
            ],
          },
        },
        "There are two ways in: [an app without translations](#your-first-translated-page), and [an app that uses next-intl](#from-next-intl).",
      ],
    },
    {
      title: "Before you start",
      blocks: [
        "You need rasp ([Getting started](/docs/) shows how to install it) and a Next.js app that uses the App Router and TypeScript. The example is the site of a small bakery in English and German. Every command on this page was run on it, and the output is what rasp printed.",
      ],
    },
    {
      title: "Your first translated page",
      blocks: [
        { h3: "1. Write the texts" },
        "Each language is one JSON file. Texts are grouped by the part of the site that uses them:",
        { code: en.trimEnd(), title: "messages/en.json" },
        { code: de.trimEnd(), title: "messages/de.json" },
        "`{name}` is a value that the page fills in. `count` has one text for each amount, because languages count in different ways. [Texts, numbers and dates](/docs/i18n/texts/) explains all of these forms.",
        { h3: "2. Put the language into the address" },
        "Move your pages into a folder named `[locale]`. Next.js then hands the first part of the address, such as `/de`, to the layout:",
        { code: layout.trimEnd(), title: "src/app/[locale]/layout.tsx" },
        "`I18nProvider` brings texts to the components that run in the browser. If you do not want the language in the address, see [Without the language in the address](/docs/i18n/routing/#without-the-language-in-the-address).",
        { h3: "3. Use the texts" },
        "A page asks for a group of texts and gets a function, `t`:",
        { code: home.trimEnd(), title: "src/app/[locale]/page.tsx" },
        "A component that runs in the browser does the same, with the same import:",
        { code: basket.trimEnd(), title: "src/components/basket.tsx" },
        { h3: "4. Run rasp" },
        { code: generated },
        "rasp found both files, wrote a typed module into the app and connected it. The first line counts the texts that go to the browser: two of four, because only the basket runs there.",
        { h3: "5. Open the site" },
        "Start the app as always, with `npx next dev`. A visitor whose browser asks for German is sent from `/` to `/de`. Everybody else goes to `/en`.",
      ],
    },
    {
      title: "From next-intl",
      blocks: [
        "The same bakery, written with next-intl, moves with one command. Without an option it only shows what it would change; `--write` does it:",
        { code: written },
        "The locale files, the keys and the components stay as they are. The settings are in `rasp.toml` now, and the written module is the one of the first part of this page. Both checks pass right after the move:",
        { code: `${checked}\n${current}` },
        "When something cannot be moved without changing what visitors see, rasp names the file, the line and the reason, and writes nothing at all. [Move from next-intl](/docs/i18n/next-intl/) explains each step, every such line, and how 22 public projects behave before and after.",
      ],
    },
    {
      title: "What rasp wrote",
      blocks: [
        "Everything is in your project, as code you can read. It needs `next` and `react` and nothing else.",
        {
          table: {
            head: ["Import", "What it holds"],
            rows: [
              [
                "`#i18n`",
                "For pages and components: `useTranslations`, `useFormatter`, `useLocale`, `Link`, `useRouter`, `usePathname`, `redirect` and `I18nProvider`",
              ],
              [
                "`#i18n/server`",
                "For code on the server that waits: `getTranslations`, `getFormatter`, `getLocale`, `setRequestLocale`, and the `I18nProvider` that finds its texts itself",
              ],
              [
                "`#i18n/routing`",
                "The list `locales`, the `defaultLocale` and `getPathname`",
              ],
              [
                "`#i18n/format`",
                "For code outside of pages, such as a script or a test: `createTranslator` and `createFormatter`. It needs no Next.js",
              ],
              [
                "`#i18n/proxy`",
                "The function that chooses the language of a request",
              ],
            ],
          },
        },
        "The files are in `src/i18n/generated`, or in `i18n/generated` when the app has no `src` folder. The names with `#` are [subpath imports](https://nodejs.org/api/packages.html#subpath-imports): rasp added them to `imports` in `package.json`. It also wrote `src/proxy.ts`, which Next.js runs before each page. In an app with Next.js 15 that file is `src/middleware.ts`. When you already have such a file, rasp leaves it alone and says what to add; see [Your own proxy](/docs/i18n/routing/#your-own-proxy).",
        "Commit the files with your code. Do not edit them: the next run writes them again.",
      ],
    },
    {
      title: "Server and client components",
      blocks: [
        'The same line, `import { useTranslations } from "#i18n"`, works on both sides. On the server it reads the texts of the request. In a file with `"use client"` it reads what `I18nProvider` sent.',
        "A function that is `async`, such as a page that loads data or the title of a page, uses the names that start with `get`:",
        {
          code: 'import type { Metadata } from "next";\nimport { getTranslations } from "#i18n/server";\n\nexport async function generateMetadata(): Promise<Metadata> {\n  const t = await getTranslations("Home");\n  return { title: t("title") };\n}\n\nexport default async function Prices() {\n  const t = await getTranslations("Home");\n  return <h1>{t("title")}</h1>;\n}',
          title: "src/app/[locale]/prices/page.tsx",
        },
        {
          table: {
            head: ["In a component", "In an async function"],
            rows: [
              ['`useTranslations("Home")`', '`await getTranslations("Home")`'],
              ["`useFormatter()`", "`await getFormatter()`"],
              ["`useLocale()`", "`await getLocale()`"],
              ["`useTimeZone()`", "`await getTimeZone()`"],
            ],
          },
        },
        'To translate into a language other than the one of the page, for example for a mail, name it: `await getTranslations({ locale: "de", namespace: "Home" })`. Code that runs without Next.js does the same with `await createTranslator({ locale: "de", namespace: "Home" })` from `#i18n/format`.',
      ],
    },
    {
      title: "Only the texts a page uses",
      blocks: [
        "rasp follows the imports of each page and layout and notes which texts the browser code asks for. `I18nProvider` sends those and no others. Texts of server components never leave the server on their own.",
        "One provider in the layout serves all pages, so it holds the browser texts of all pages. On a large site, give a page its own provider with a name of your choice in `scope`:",
        {
          code: basketPage.trimEnd(),
          title: "src/app/[locale]/basket/page.tsx",
        },
        { code: scoped.trimEnd() },
        "Now the texts of the basket travel with the basket page only. Components inside it still see the texts of the provider above.",
        'A key that is put together while the site runs cannot be read from the code. When its start is known, as in `t("day." + name)`, rasp sends every text below `day`. For `t(name)` it sends the whole group.',
      ],
    },
    {
      title: "Static pages",
      blocks: [
        "`generateStaticParams` in the layout above lists the languages, so Next.js can build each page once for each language.",
        "From Next.js 16.3 on, that is all, as long as the layout in `[locale]` is the outermost one: the texts take the language from the address. In other apps, tell each layout and page its language before the first text is read. Otherwise the language comes from the headers of the request, and the page is built for each visit:",
        {
          code: 'import { useTranslations } from "#i18n";\nimport { setRequestLocale } from "#i18n/server";\nimport { use } from "react";\n\nexport default function Story({ params }: { params: Promise<{ locale: string }> }) {\n  setRequestLocale(use(params).locale);\n  const t = useTranslations("Home");\n  return <h1>{t("title")}</h1>;\n}',
          title: "src/app/[locale]/story/page.tsx",
        },
        "In a browser or with `curl -I`, the header `x-nextjs-cache: HIT` shows that a page was built before the visit. Next.js 15 marks pages with `●` in the list of `next build` also when a call is missing.",
        'With `output: "export"` in the config of Next.js, rasp writes no proxy, because an export has no server that could run it. Give `/` a page of its own then, for example one that links to each language.',
      ],
    },
    {
      title: "Keep it up to date",
      blocks: [
        "Run `rasp i18n generate` after you change a text or use a new one. npm can do it for you before each start and each build:",
        {
          code: '{\n  "scripts": {\n    "predev": "rasp i18n generate",\n    "dev": "next dev",\n    "prebuild": "rasp i18n generate",\n    "build": "next build"\n  }\n}',
          title: "package.json",
        },
        "In CI, `--check` writes nothing and ends with exit code `1` when a file is out of date. Here somebody changed an English text and did not run rasp:",
        { code: stale },
        "The other parts of `rasp i18n` read the same files. `rasp i18n check` finds texts that a language lacks, `rasp i18n extract` moves text out of your components into the catalog, and `rasp i18n translate` has a coding agent fill the gaps. See [Check and translate](/docs/i18n/).",
      ],
    },
    {
      title: "Limits",
      blocks: [
        {
          list: [
            "The written code is for the App Router of Next.js. rasp stops with a message when an app has no `app` folder. It is not for the Pages Router or for React without Next.js.",
            "The texts come from JSON or YAML files, one set for each app. rasp's checks read [more formats](/docs/i18n/#formats).",
            "The `scope` of `I18nProvider` has to be written as plain text, because rasp reads it without running your code.",
          ],
        },
      ],
    },
  ];
};
