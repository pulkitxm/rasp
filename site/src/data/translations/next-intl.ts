import type { Block, Section } from "../markup";
import { runs } from "./recorded";
import { app, type Formats, formats, type Project, projects } from "./results";

const count = (value: number) => value.toLocaleString("en-US");
const measured = formats as Formats | undefined;

const refused = projects.filter((each) => each.result === "refused");
const moved = projects.filter((each) => each.result !== "refused");
const link = ({ project, folder, commit }: Project) =>
  `[${folder ? `${project}/${folder}` : project}](https://github.com/${project}/tree/${commit}/${folder})`;

const results: Block[] = [
  ...(projects.length > 0
    ? [
        { h3: "Public projects" },
        `The tool [eval/next_intl.py](https://github.com/pulkitxm/rasp/blob/main/eval/next_intl.py) builds a project, fetches its pages in every language, moves the project with rasp, builds it again and compares text, status, language, links and headers, and what a browser shows. It did so for ${projects.length} public projects. Of these, ${moved.length} were moved. The others were refused with the reason, and no file of them was changed:`,
        {
          table: {
            head: [
              "Project",
              "Languages",
              "Equal pages",
              "Unknown addresses",
              "JavaScript of a page",
            ],
            rows: moved.map((each) => [
              link(each),
              count(each.languages),
              `${count(each.equal)} of ${count(each.pages)}`,
              each.addresses
                ? `${count(each.equalAddresses)} of ${count(each.addresses)}`
                : "",
              each.scripts
                ? `${count(each.scripts.before)} kB, then ${count(each.scripts.after)} kB`
                : "",
            ]),
          },
        },
        "An unknown address names a language or a page that the site does not have. An app without the language in the address has none to ask for.",
        ...moved
          .filter((each) => each.why)
          .map((each) => `${link(each)}: ${each.why}.`),
        {
          table: {
            head: ["Project", "Why rasp refused the move"],
            rows: refused.map((each) => [link(each), each.why]),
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

export const sections = (recorded: string): Section[] => {
  const [preview, written, checked, current] = runs(recorded);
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
  const end = lines.slice(start("different after the move")).join("\n");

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
        "Without an option, the command changes nothing. It prints every change as a diff, and at the end what is left for you. This is the site of a small bakery, with the diff cut to two files:",
        { code: `$ rasp i18n migrate\n${layout}\n${end}` },
        "The settings of `defineRouting` and `getRequestConfig` become this:",
        { code: settings, title: "rasp.toml" },
        { h3: "3. Read the list" },
        "The end of the output has up to two lists, and each line names a file, a line and the reason:",
        {
          list: [
            "`to do by hand, because it cannot be moved` is work for you. [What you may have to do by hand](#what-you-may-have-to-do-by-hand) says what to do for each line. Change the code while it still uses next-intl, then run the command again.",
            "`different after the move` is moved, but behaves differently. Read it, and decide whether that suits you.",
          ],
        },
        { h3: "4. Write it" },
        "`--write` changes the files when the first list is empty. Otherwise it writes nothing, prints the list and ends with exit code `1`, so you never get an app that is half moved.",
        { code: written },
        "To move the rest and finish the list afterwards, add `--force`:",
        { code: "$ rasp i18n migrate --write --force" },
        "What cannot be moved then stays as it is, and next-intl stays in `package.json` as long as code imports it. The app may not build until the list is done. Without locale files that rasp can read, `--force` writes nothing either.",
        "You can run the command again at any time. What is moved already does not change.",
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
                "a name has no counterpart",
                "`#i18n` has nothing with this name. Rewrite the place without it",
              ],
              [
                "a setting is not a plain value",
                "rasp reads your settings without running your code. Write the value itself in that place, or set it in `rasp.toml`",
              ],
              [
                "the language is chosen by a function that rasp cannot read",
                "rasp knows the address, a cookie, the browser and the default language, and nothing else. Save the choice in a cookie, for example when somebody signs in",
              ],
              [
                "the texts are not in JSON or YAML files",
                "Put them into one JSON or YAML file for each language, or into a folder for each language",
              ],
              [
                "a language has no translation of some texts",
                "next-intl shows visitors the names of these texts, and rasp would show the source language. Add the texts, for example with `rasp i18n translate`, or add `--force` if the source language is what you want",
              ],
              [
                "a format is defined nowhere",
                "The value was always shown without it. Define the format under `[i18n.generate.formats]`, or take its name out of the call",
              ],
              [
                "when an unknown language is answered with 404",
                'Write `unknown-locale = "not-found"` under `[i18n.generate]` for a 404, or `"default"` to show the default language',
              ],
              [
                "`timeZone` is worked out for each request",
                "Give it to `<I18nProvider timeZone={zone}>`, or set one `time-zone` under `[i18n.generate]`",
              ],
              [
                "`messages` of a provider have to come from `getMessages()`",
                'In a test, use `import messages from "#i18n/messages/en"`. Elsewhere, leave `messages` out and use the provider in a server component',
              ],
              [
                "the texts of `getMessages()` are no longer nested",
                "Read this text with `t()` or `t.raw()`",
              ],
              [
                "`createTranslator` loads its texts and has to be awaited",
                "Make the function around it `async`, for example the function of the test, and run the command again",
              ],
              [
                "rasp cannot see that `messages` are the same",
                "`createTranslator` of `#i18n` loads the texts of its `locale` itself. Give it `locale` without `messages`, or keep next-intl where a test needs texts of its own",
              ],
              [
                "another package imports next-intl",
                "`#i18n` belongs to the app. Pass the texts into the shared package, or move those files to the app",
              ],
              [
                "`next-intl` is still loaded here",
                "Mostly a test that replaces a part of next-intl. Change it to the new name",
              ],
              [
                "next-intl 3 sends each visitor a language cookie",
                "Update to next-intl 4 first, which sends it only when a visitor uses another language than the one of the browser. Or add `--force` when this cookie and the `link` header of a redirect do not matter to you",
              ],
              [
                "the Pages Router is not supported",
                "Stay with next-intl, or move the page to the `app` folder first",
              ],
            ],
          },
        },
        "Lines under `different after the move` need no work to build the app. Look at these:",
        {
          table: {
            head: ["The list says", "What to do"],
            rows: [
              [
                "the first visit now picks the language from Accept-Language",
                "Your own code chose the language before. rasp compares in its own way, so try the languages that matter to you",
              ],
              [
                "this file is new",
                "Your app had no proxy. The new one sends visitors to the address of their language",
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
                "`next-intl` is named here in a text",
                "A list of packages or a rule of a tool still names it. Take it out",
              ],
            ],
          },
        },
        "The move is for the App Router. Stay with next-intl if a part of your app is in the `pages` folder or uses `useExtracted`.",
      ],
    },
    {
      title: "What is different on purpose",
      blocks: [
        {
          list: [
            "A text that a language lacks is shown in the source language. next-intl shows the key. So that no page changes unseen, the move stops and names the language, the number of missing texts and the first one.",
            "The browser gets only the texts that its components use, without a list that you keep.",
            "An address such as `/xx.html/cart`, whose unknown language looks like the name of a file, is answered with 404. With next-intl the page then fails with 500.",
          ],
        },
      ],
    },
    {
      title: "How it is tested",
      blocks: [
        `rasp has an [example app](https://github.com/pulkitxm/rasp/tree/main/tests/fixtures/next-intl-app) that uses next-intl. It was built with Next.js 16.5.3, moved with one command, and built again without next-intl. All ${app.pages} pages, in ${app.languages} languages with ${app.texts} texts, had the same text, status, language and links.`,
        "The tests of rasp move that app on Linux, macOS and Windows, and check the changed files, the settings, the list of what is left, and the texts that go to the browser. The bakery on this page is moved in the same tests, so the output above is what rasp prints today.",
        "An app can refuse an unknown language in many places: in the layout, in a page, or in `request.ts`. Twelve small apps do it in different ways, with and without pages of their own for an address that is not found. Each was built and asked for the same twelve addresses before and after the move. What was not found before is not found after it.",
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
