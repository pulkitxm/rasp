import type { Section } from "../markup";

export const sections: Section[] = [
  {
    title: "Three kinds of addresses",
    blocks: [
      "`prefix` says when the address starts with the language. The default is `always`. English is the source language of the example, so it is also the default language:",
      {
        code: '[i18n.generate]\nprefix = "as-needed"',
        title: "rasp.toml",
      },
      {
        table: {
          head: ["`prefix`", "English page", "German page", "Good for"],
          rows: [
            [
              "`always`",
              "`/en/prices`",
              "`/de/prices`",
              "A site where all languages are equal",
            ],
            [
              "`as-needed`",
              "`/prices`",
              "`/de/prices`",
              "A site that had one language before, and keeps its addresses",
            ],
            [
              "`never`",
              "`/prices`",
              "`/prices`",
              "An app behind a login, where search engines do not matter",
            ],
          ],
        },
      },
      "The start of an address can be another word than the code of the language. With `prefixes`, German pages live below `/deutsch`:",
      {
        code: '[i18n.generate]\nprefix = "as-needed"\nprefixes = { de = "/deutsch" }',
        title: "rasp.toml",
      },
    ],
  },
  {
    title: "How the language is chosen",
    blocks: [
      "The proxy looks at each request in this order and takes the first language that the site has:",
      {
        numbered: [
          "The start of the address, such as `/de`.",
          "The cookie `NEXT_LOCALE`, which holds the last choice of the visitor.",
          "The languages of the browser, from the header `Accept-Language`, best one first. `de-AT` finds German.",
          "The default language.",
        ],
      },
      "These are answers of the written proxy for the bakery with `prefix` set to `always`:",
      {
        table: {
          head: ["Address", "Cookie", "Browser asks for", "Answer"],
          rows: [
            ["`/`", "none", "`de-AT, de, en`", "Redirect to `/de`"],
            ["`/`", "none", "`fr`", "Redirect to `/en`"],
            ["`/`", "`en`", "`de`", "Redirect to `/en`"],
            [
              "`/prices?from=mail`",
              "none",
              "`de`",
              "Redirect to `/de/prices?from=mail`",
            ],
            ["`/de/prices`", "none", "`en`", "The German page"],
            ["`/DE/prices`", "none", "`en`", "Redirect to `/de/prices`"],
          ],
        },
      },
      'Redirects have the status `307`, because the next visitor may get another language. `detect-locale = false` leaves out the cookie and the browser. `detect-locale = "cookie"` leaves out only the browser.',
    ],
  },
  {
    title: "Links that keep the language",
    blocks: [
      "Write links without a language. `Link` of `#i18n` adds what the current page needs, and otherwise is the `Link` of Next.js:",
      {
        code: 'import { Link } from "#i18n";\n\nexport function Footer() {\n  return (\n    <footer>\n      <Link href="/prices">Prices</Link>\n      <Link href={{ pathname: "/prices", query: { sort: "name" }, hash: "rye" }}>\n        Prices by name\n      </Link>\n    </footer>\n  );\n}',
        title: "src/components/footer.tsx",
      },
      "On a German page, the second link leads to `/de/prices?sort=name#rye`. Links to other sites stay as they are.",
      {
        table: {
          head: ["Name", "What it does"],
          rows: [
            [
              "`useRouter()`",
              "`push`, `replace` and `prefetch` take a path without a language",
            ],
            [
              "`usePathname()`",
              "The path of the page without the language, such as `/prices`. For client components",
            ],
            [
              '`redirect({ href: "/prices", locale })`',
              "Sends the visitor on, in the language you name. `permanentRedirect` works the same way",
            ],
            [
              '`getPathname({ href: "/prices", locale: "de" })`',
              "Returns the path, here `/de/prices`, for example for a site map",
            ],
          ],
        },
      },
    ],
  },
  {
    title: "Switch the language",
    blocks: [
      "A link with `locale` leads to the same page in another language:",
      {
        code: '"use client";\n\nimport { Link, locales, usePathname } from "#i18n";\n\nexport function Languages() {\n  const path = usePathname();\n  return (\n    <nav>\n      {locales.map((locale) => (\n        <Link key={locale} href={path} locale={locale}>\n          {locale}\n        </Link>\n      ))}\n    </nav>\n  );\n}',
        title: "src/components/languages.tsx",
      },
      "A click also stores the choice in the cookie, so the next visit to `/` starts in that language. In a list or a menu, use the router: `router.replace(path, { locale })`.",
    ],
  },
  {
    title: "The cookie",
    blocks: [
      "The cookie holds the code of a language and nothing about the visitor. The proxy sets it only when the page has another language than the one the browser asks for. It lasts until the browser is closed. Give it another name or a longer life, or turn it off with `cookie = false`:",
      {
        code: '[i18n.generate]\ncookie = { name = "language", max-age = 31536000, secure = true }',
        title: "rasp.toml",
      },
    ],
  },
  {
    title: "Search engines",
    blocks: [
      "Each answer names the same page in the other languages, in the header `Link`. For the German prices with `as-needed`:",
      {
        code: '<https://bakery.example/prices>; rel="alternate"; hreflang="en",\n<https://bakery.example/de/prices>; rel="alternate"; hreflang="de",\n<https://bakery.example/prices>; rel="alternate"; hreflang="x-default"',
        lang: "text",
      },
      "`alternate-links = false` turns this off, for example when you write these links into the pages yourself.",
    ],
  },
  {
    title: "Your own proxy",
    blocks: [
      "`src/proxy.ts` is yours after rasp has written it. Change its `matcher`, or do more in it. The function takes a request and returns an answer of Next.js:",
      {
        code: 'import type { NextRequest } from "next/server";\nimport { proxy as chooseLanguage } from "#i18n/proxy";\n\nexport default function proxy(request: NextRequest) {\n  const response = chooseLanguage(request);\n  response.headers.set("X-Frame-Options", "DENY");\n  return response;\n}\n\nexport const config = {\n  matcher: "/((?!api|trpc|_next|_vercel|.*\\\\..*).*)",\n};',
        title: "src/proxy.ts",
      },
      "When the app had a proxy before, rasp does not touch it. It tells you as long as the call is missing:",
      {
        code: "$ rasp i18n generate\n! src/proxy.ts does not choose the language: return `proxy(request)` of `#i18n/proxy` from it\n    2 <I18nProvider>\n+ 4 texts in 2 languages, 2 sent to the browser\nsrc/i18n/generated was up to date in 43ms",
      },
    ],
  },
  {
    title: "Without the language in the address",
    blocks: [
      "Leave out the folder `[locale]` and keep your pages in `src/app`. rasp then writes no proxy. The cookie decides, then the browser, then the default language. Each page is built for each visit, because the language is part of the request.",
      "To switch, store the choice in the cookie with a server action. Next.js then shows the page again:",
      {
        code: '"use server";\n\nimport { cookies } from "next/headers";\nimport type { Locale } from "#i18n";\n\nexport async function chooseLanguage(locale: Locale) {\n  (await cookies()).set("NEXT_LOCALE", locale, { maxAge: 31536000 });\n}',
        title: "src/app/choose-language.ts",
      },
      {
        code: '"use client";\n\nimport { locales, useLocale } from "#i18n";\nimport { chooseLanguage } from "@/app/choose-language";\n\nexport function Languages() {\n  const current = useLocale();\n  return locales.map((locale) => (\n    <button\n      key={locale}\n      type="button"\n      disabled={locale === current}\n      onClick={() => chooseLanguage(locale)}\n    >\n      {locale}\n    </button>\n  ));\n}',
        title: "src/components/languages.tsx",
      },
      "Do not use `locale` on `Link` or the router in such an app: it adds a language to the path, and no page is there.",
    ],
  },
];
