import type { Block, Section } from "../markup";
import { runs } from "./recorded";
import { app, type Formats, formats, projects } from "./results";

const count = (value: number) => value.toLocaleString("en-US");
const measured = formats as Formats | undefined;

const results: Block[] = [
  ...(projects.length > 0
    ? [
        { h3: "Public projects" },
        "A job on GitHub builds each project, fetches its pages in every language, moves the project with rasp, builds it again and compares. The sizes are the JavaScript of all compared pages:",
        {
          table: {
            head: ["Project", "Pages", "Equal", "Different", "JavaScript"],
            rows: projects.map((each) => [
              `[${each.project}](https://github.com/${each.project}/tree/${each.commit})`,
              `${count(each.pages)} in ${each.languages} languages`,
              count(each.equal),
              each.why || "none",
              `${count(each.scripts.before)} kB, then ${count(each.scripts.after)} kB`,
            ]),
          },
        },
      ]
    : []),
  ...(measured
    ? [
        { h3: "Single texts" },
        `A program writes texts and values by chance and has both next-intl and the written code format them, in ${measured.languages} languages. ${count(measured.equal)} of ${count(measured.compared)} results are equal. ${measured.why}`,
      ]
    : []),
];

export const sections = (moved: string): Section[] => {
  const [preview, written, checked, current] = runs(moved);
  const lines = preview.split("\n");
  const start = (text: string) =>
    lines.findIndex((line) => line.startsWith(text));
  const settings = lines
    .slice(start("--- a/rasp.toml"), start("--- a/src/app/[locale]/layout.tsx"))
    .filter((line) => line.startsWith("+") && !line.startsWith("+++"))
    .map((line) => line.slice(1))
    .join("\n");
  const layout = lines
    .slice(
      start("--- a/src/app/[locale]/layout.tsx"),
      start("--- a/src/components/basket.tsx"),
    )
    .join("\n");
  const end = lines.slice(start("not moved")).join("\n");

  return [
    {
      title: "What the command does",
      blocks: [
        "`rasp i18n migrate` reads the app and rewrites the code that uses next-intl. Your locale files stay as they are, and so do your keys, your components and the names of the functions. Most files change in one line, the import.",
        {
          table: {
            head: ["With next-intl", "With rasp"],
            rows: [
              ["`next-intl`, for hooks such as `useTranslations`", "`#i18n`"],
              ["`next-intl/server`", "`#i18n/server`"],
              [
                "`defineRouting`",
                "`[i18n.generate]` in `rasp.toml`, and `routing` of `#i18n/routing`",
              ],
              [
                "`createNavigation(routing)`",
                "`Link`, `useRouter`, `usePathname`, `redirect` and `getPathname` of `#i18n`",
              ],
              ["`createMiddleware(routing)`", "`proxy` of `#i18n/proxy`"],
              [
                "`getRequestConfig`, in `src/i18n/request.ts`",
                "`rasp.toml`. The file is removed",
              ],
              ["`createNextIntlPlugin` in the Next.js config", "Nothing"],
              ["`NextIntlClientProvider`", "`I18nProvider`"],
              [
                "`AppConfig` types in `global.d.ts`",
                "Types that rasp writes for each text",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "Step by step",
      blocks: [
        { h3: "1. Start from a clean state" },
        "Commit your work and make a branch. Then the move is one change that you can read and take back.",
        { h3: "2. Look at the change" },
        "Without an option, the command changes nothing. It prints every change as a diff, and at the end what it could not move. This is the site of a small bakery, with the diff cut to two files:",
        { code: `$ rasp i18n migrate\n${layout}\n${end}` },
        "The settings of `defineRouting` and `getRequestConfig` become this:",
        { code: settings, title: "rasp.toml" },
        { h3: "3. Read the list" },
        "Each line under `not moved, or different after the move` names a file, a line and the reason. [What you may have to do by hand](#what-you-may-have-to-do-by-hand) says what to do for each. When a setting there decides how your site behaves, solve it before you go on.",
        { h3: "4. Write it" },
        { code: written },
        { h3: "5. Check the result" },
        { code: `${checked}\n${current}` },
        "Then remove the package from your lock file and `node_modules` with your package manager, for example `npm install`. rasp took it out of `package.json`. Run `npx tsc --noEmit`, your tests and a build, and open a few pages in each language.",
        { h3: "6. Turn on strict keys" },
        "If your app had no types for its texts, the move writes `strict = false`, so nothing that worked becomes an error. Remove that line when you are ready, run `rasp i18n generate`, and let TypeScript show you each wrong key and each missing value.",
        "`rasp i18n generate` now has to run after each change of a text. [Keep it up to date](/docs/i18n/nextjs/#keep-it-up-to-date) shows how npm and CI do that.",
      ],
    },
    {
      title: "What you may have to do by hand",
      blocks: [
        {
          table: {
            head: ["The list says", "What to do"],
            rows: [
              [
                "`pathnames` has no counterpart",
                "Write them into `rasp.toml`, as in [Translated paths](/docs/i18n/routing/#translated-paths). Otherwise your addresses change",
              ],
              [
                "`domains` has no counterpart",
                "Write them into `rasp.toml`, as in [A domain for each language](/docs/i18n/routing/#a-domain-for-each-language)",
              ],
              [
                "`now` is dropped",
                "Pages use the current time. For a fixed time, write `<I18nProvider now={date}>`",
              ],
              [
                "`onError` or `getMessageFallback` is dropped",
                "Put both functions into a module and name it in `handlers`, as in [When a text is missing](/docs/i18n/texts/#when-a-text-is-missing)",
              ],
              [
                "a setting is not a plain value",
                "rasp reads your settings without running your code. Write the value into `rasp.toml` yourself",
              ],
              [
                "`formats` or `timeZone` of the provider",
                "Set them once in `rasp.toml`, under `[i18n.generate]`",
              ],
              [
                "a name has no counterpart",
                "The code still uses next-intl there. Rewrite that place, then run the command again",
              ],
              [
                "`next-intl` is still named here",
                "Often a comment, a test or a tool. Look at the line",
              ],
            ],
          },
        },
        "The list does not know everything. Look at these places yourself:",
        {
          list: [
            "Your own code picks the language in `getRequestConfig`, for example from the account of the user. rasp uses the address, a cookie, the browser and the default language, and nothing else.",
            "`getRequestConfig` calls `notFound()` for an unknown language. After the move, such an address shows the default language, unless your layout calls `notFound()` itself.",
          ],
        },
        "The move is for the App Router. Stay with next-intl if a part of your app is in the `pages` folder or uses `useExtracted`.",
      ],
    },
    {
      title: "What is different on purpose",
      blocks: [
        {
          list: [
            "A text that a language lacks is shown in the source language. next-intl shows the key.",
            "The browser gets only the texts that its components use, without a list that you keep.",
            "With `as-needed`, a link to the default language leads straight to `/about`, not to `/en/about` and from there on.",
          ],
        },
      ],
    },
    {
      title: "How it is tested",
      blocks: [
        `rasp has an [example app](https://github.com/pulkitxm/rasp/tree/main/tests/fixtures/next-intl-app) that uses next-intl. It was built with Next.js 16.5.3, moved with one command, and built again without next-intl. All ${app.pages} pages, in ${app.languages} languages with ${app.texts} texts, had the same text, status and language. ${app.links} pages differ in the address of one link, the third point above.`,
        "The tests of rasp move that app on Linux, macOS and Windows, and check the changed files, the settings, the list of what is left, and the texts that go to the browser. The bakery on this page is moved in the same tests, so the output above is what rasp prints today.",
        ...results,
      ],
    },
    {
      title: "Go back",
      blocks: [
        "The move changes only files of your project. Drop the branch, or revert the commit and install your packages again.",
      ],
    },
    {
      title: "License",
      blocks: [
        "next-intl is the work of Jan Amann and others, under the MIT license. rasp keeps its names, so that you do not have to learn new ones, and follows its behavior. It contains none of its code.",
      ],
    },
  ];
};
