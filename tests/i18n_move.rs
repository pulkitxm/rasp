#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Stdio};

const APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/next-intl-app");
const REQUEST: &str = "src/i18n/request.ts";
const ROUTING: &str = "src/i18n/routing.ts";

fn rasp(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("CI", "1")
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            _ = std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

struct App(tempfile::TempDir);

impl App {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        copy(Path::new(APP), dir.path());
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        Self(dir)
    }

    fn without_routes() -> Self {
        let app = Self::new();
        for gone in ["src/app/[locale]", "src/proxy.ts", "src/components"] {
            let path = app.0.path().join(gone);
            if path.is_dir() {
                std::fs::remove_dir_all(path).unwrap();
            } else {
                std::fs::remove_file(path).unwrap();
            }
        }
        for gone in [ROUTING, "src/i18n/navigation.ts", "global.d.ts"] {
            std::fs::remove_file(app.0.path().join(gone)).unwrap();
        }
        app.write(
            "src/app/page.tsx",
            "import { useTranslations } from \"next-intl\";\n\nexport default function Home() {\n  const t = useTranslations(\"Nav\");\n  return <p>{t(\"home\")}</p>;\n}\n",
        );
        app
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.path().join(path))
            .unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    fn has(&self, path: &str) -> bool {
        self.0.path().join(path).exists()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn replace(&self, path: &str, old: &str, new: &str) {
        let text = self.read(path);
        assert!(text.contains(old), "{path} has no {old}:\n{text}");
        self.write(path, &text.replace(old, new));
    }

    fn everything(&self) -> Vec<(String, Vec<u8>)> {
        let mut open = vec![self.0.path().to_path_buf()];
        let mut found = Vec::new();
        while let Some(folder) = open.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.push((path.to_string_lossy().into_owned(), bytes));
                }
            }
        }
        found.sort();
        found
    }

    fn refuses(&self, expected: &str) -> String {
        let before = self.everything();
        let (code, out) = rasp(self.0.path(), &["i18n", "migrate", "--write"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(expected), "{expected} is not in {out}");
        assert!(out.contains("Wrote nothing"), "{out}");
        assert!(before == self.everything(), "files changed: {out}");
        out
    }

    fn moves(&self) -> String {
        let (code, out) = rasp(self.0.path(), &["i18n", "migrate", "--write"]);
        assert_eq!(code, 0, "{out}");
        assert!(!out.contains("to do by hand"), "{out}");
        out
    }

    fn forces(&self) -> String {
        let (code, out) = rasp(self.0.path(), &["i18n", "migrate", "--write", "--force"]);
        assert_eq!(code, 0, "{out}");
        out
    }
}

#[test]
fn an_import_without_counterpart_stops_the_move_and_survives_force() {
    let app = App::new();
    app.write(
        "src/format.ts",
        "import { IntlErrorCode, useTranslations } from \"next-intl\";\nimport type { NamespaceKeys } from \"next-intl\";\n\nexport const names: NamespaceKeys<any, any>[] = [];\nexport const make = [IntlErrorCode, useTranslations];\n",
    );
    let out = app.refuses("src/format.ts:1 `IntlErrorCode` of next-intl has no counterpart");
    assert!(
        out.contains("src/format.ts:2 `NamespaceKeys` of next-intl has no counterpart"),
        "{out}"
    );
    drop(app.forces());
    let text = app.read("src/format.ts");
    for line in [
        "import { useTranslations } from \"#i18n\";",
        "import { IntlErrorCode } from \"next-intl\";",
        "import type { NamespaceKeys } from \"next-intl\";",
    ] {
        assert!(text.contains(line), "{line} is not in {text}");
    }
    assert!(
        app.read("package.json")
            .contains("\"next-intl\": \"4.17.5\"")
    );
}

#[test]
fn a_forced_move_can_run_again_without_changes() {
    let app = App::new();
    app.write(
        "src/format.ts",
        "import { IntlErrorCode } from \"next-intl\";\n\nexport const make = IntlErrorCode;\n",
    );
    drop(app.forces());
    let before = app.everything();
    drop(app.forces());
    assert!(before == app.everything(), "the second run changed files");
}

#[test]
fn a_language_from_cookie_and_header_keeps_both() {
    let app = App::without_routes();
    app.write(
        "src/lib/locale.ts",
        "import { match } from \"@formatjs/intl-localematcher\";\nimport Negotiator from \"negotiator\";\nimport { cookies, headers } from \"next/headers\";\n\nconst NAME = \"SHOP_LANG\";\nexport const locales = [\"en\", \"de\"];\nconst usual = \"en\";\n\nfunction accepted(sent: Headers) {\n  const languages = new Negotiator({\n    headers: { \"accept-language\": sent.get(\"accept-language\") ?? undefined },\n  }).languages();\n  try {\n    return match(languages, locales, usual);\n  } catch {\n    return usual;\n  }\n}\n\nexport async function userLocale() {\n  let locale;\n  locale = (await cookies()).get(NAME)?.value;\n  if (!locale) {\n    locale = accepted(await headers());\n  }\n  return locale;\n}\n",
    );
    app.write(
        REQUEST,
        "import { getRequestConfig } from \"next-intl/server\";\nimport { userLocale } from \"@/lib/locale\";\n\nexport default getRequestConfig(async () => {\n  const locale = await userLocale();\n  return { locale, messages: (await import(`../../messages/${locale}.json`)).default };\n});\n",
    );
    let out = app.moves();
    assert!(out.contains("Accept-Language"), "{out}");
    let config = app.read("rasp.toml");
    assert!(config.contains("cookie = \"SHOP_LANG\""), "{config}");
    assert!(config.contains("source = \"en\""), "{config}");
    assert!(!config.contains("detect-locale"), "{config}");
}

#[test]
fn a_language_from_a_cookie_alone_ignores_the_header() {
    let app = App::without_routes();
    app.write(
        REQUEST,
        "import { cookies } from \"next/headers\";\nimport { getRequestConfig } from \"next-intl/server\";\n\nexport default getRequestConfig(async () => {\n  const store = await cookies();\n  const locale = store.get(\"lang\")?.value || \"de\";\n  return { locale, messages: (await import(`../../messages/${locale}.json`)).default };\n});\n",
    );
    drop(app.moves());
    let config = app.read("rasp.toml");
    for line in [
        "cookie = \"lang\"",
        "detect-locale = \"cookie\"",
        "source = \"de\"",
    ] {
        assert!(config.contains(line), "{line} is not in {config}");
    }
}

#[test]
fn a_language_that_cannot_be_read_stops_the_move() {
    let app = App::without_routes();
    app.write(
        REQUEST,
        "import { getRequestConfig } from \"next-intl/server\";\nimport { auth } from \"some-login\";\n\nexport default getRequestConfig(async () => {\n  const session = await auth();\n  const locale = session?.user.locale ?? \"en\";\n  return { locale, messages: (await import(`../../messages/${locale}.json`)).default };\n});\n",
    );
    let out = app.refuses("the language is chosen by `auth`, which rasp cannot read");
    assert!(out.contains("src/i18n/request.ts:5"), "{out}");
}

#[test]
fn settings_that_cannot_be_read_stop_the_move() {
    for (old, new, expected) in [
        (
            "locales: [\"en\", \"de\"]",
            "locales: process.env.LOCALES.split(\",\")",
            "src/i18n/routing.ts:4 `locales` is not a plain value",
        ),
        (
            "localePrefix: \"as-needed\"",
            "localePrefix: \"as-needed\",\n  localeDetection: process.env.DETECT === \"true\"",
            "src/i18n/routing.ts:7 `localeDetection` is not a plain value",
        ),
        (
            "localePrefix: \"as-needed\"",
            "localePrefix: \"as-needed\",\n  domains: [{ domain: \"example.de\", defaultLocale: \"de\", locales: [\"de\"], localePrefix: { mode: \"always\", prefixes: { de: \"/d\" } } }]",
            "src/i18n/routing.ts:7 a domain with own `prefixes` has no counterpart",
        ),
    ] {
        let app = App::new();
        app.replace(ROUTING, old, new);
        drop(app.refuses(expected));
    }
}

#[test]
fn locales_made_from_a_list_or_an_object_are_read() {
    for (made, extra) in [
        (
            "languages.map((each) => each.id)",
            "const languages = [{ id: \"en\", name: \"English\" }, { id: \"de\", name: \"Deutsch\" }];",
        ),
        (
            "languages.map(({ id }) => id)",
            "const languages = [{ id: \"en\" }, { id: \"de\" }] as const;",
        ),
        (
            "Object.keys(labels)",
            "const labels = { en: \"English\", de: \"Deutsch\" };",
        ),
        (
            "Object.values(Language)",
            "enum Language { English = \"en\", German = \"de\" }",
        ),
    ] {
        let app = App::new();
        app.write(ROUTING, &format!("import {{ defineRouting }} from \"next-intl/routing\";\n\n{extra}\n\nexport const routing = defineRouting({{\n  locales: {made},\n  defaultLocale: \"en\",\n}});\n"));
        drop(app.moves());
        let config = app.read("rasp.toml");
        assert!(
            config.contains("locales = [\"en\", \"de\"]"),
            "{made}: {config}"
        );
    }
}

#[test]
fn only_the_name_of_the_package_changes_in_an_import() {
    let app = App::new();
    let text = "'use client'\n\nimport {\n  useLocale,\n  useTranslations, // the texts\n} from 'next-intl'\nimport { useState } from 'react'\n\nexport function Odd() {\n    const t   = useTranslations('Nav')\n    return <i title={useLocale()}>{t('home')}</i>\n}\n";
    app.write("src/components/odd.tsx", text);
    drop(app.moves());
    assert_eq!(
        app.read("src/components/odd.tsx"),
        text.replace("'next-intl'", "'#i18n'")
    );
}

#[test]
fn windows_line_ends_stay() {
    let app = App::new();
    let menu = app.read("src/components/menu.tsx").replace('\n', "\r\n");
    app.write("src/components/menu.tsx", &menu);
    drop(app.moves());
    assert_eq!(
        app.read("src/components/menu.tsx"),
        menu.replace("\"next-intl\"", "\"#i18n\"")
    );
}

#[test]
fn names_passed_on_and_mocks_follow() {
    let app = App::new();
    app.write(
        "src/i18n/index.ts",
        "export { useLocale, useTranslations } from \"next-intl\";\n",
    );
    app.write(
        "src/components/counter.test.tsx",
        "import { vi } from \"vitest\";\n\nvi.mock(\"next-intl\", () => ({\n  useTranslations: () => (key: string) => key,\n  NextIntlClientProvider: ({ children }: any) => children,\n}));\n",
    );
    drop(app.moves());
    assert_eq!(
        app.read("src/i18n/index.ts"),
        "export { useLocale, useTranslations } from \"#i18n\";\n"
    );
    let test = app.read("src/components/counter.test.tsx");
    assert!(test.contains("vi.mock(\"#i18n\", () => ({"), "{test}");
    assert!(
        test.contains("I18nProvider: ({ children }: any) => children"),
        "{test}"
    );
}

#[test]
fn a_provider_in_a_test_gets_the_written_texts() {
    let app = App::new();
    app.write(
        "src/components/counter.test.tsx",
        "import { render } from \"@testing-library/react\";\nimport { NextIntlClientProvider } from \"next-intl\";\nimport messages from \"../../messages/en.json\";\nimport { Counter } from \"./counter\";\n\nrender(\n  <NextIntlClientProvider locale=\"en\" messages={messages}>\n    <Counter />\n  </NextIntlClientProvider>,\n);\n",
    );
    drop(app.moves());
    let test = app.read("src/components/counter.test.tsx");
    for line in [
        "import { I18nProvider } from \"#i18n\";",
        "import messages from \"#i18n/messages/en\";",
        "<I18nProvider locale=\"en\" messages={messages}>",
        "</I18nProvider>",
    ] {
        assert!(test.contains(line), "{line} is not in {test}");
    }
}

#[test]
fn a_provider_below_a_client_file_is_a_client_provider() {
    let app = App::new();
    app.write(
        "src/components/texts.tsx",
        "import { NextIntlClientProvider } from \"next-intl\";\n\nexport function Texts({ locale, messages, children }: any) {\n  return (\n    <NextIntlClientProvider locale={locale} messages={messages}>\n      {children}\n    </NextIntlClientProvider>\n  );\n}\n",
    );
    app.write(
        "src/components/providers.tsx",
        "\"use client\";\n\nimport { Texts } from \"./texts\";\n\nexport function Providers(props: any) {\n  return <Texts {...props} />;\n}\n",
    );
    drop(app.moves());
    let text = app.read("src/components/texts.tsx");
    assert!(
        text.contains("import { I18nProvider } from \"#i18n\";"),
        "{text}"
    );
    assert!(text.contains("messages={messages}"), "{text}");
}

#[test]
fn messages_read_by_hand_for_a_client_provider_stop_the_move() {
    let app = App::new();
    app.write(
        "src/components/providers.tsx",
        "\"use client\";\n\nimport { NextIntlClientProvider } from \"next-intl\";\n\nexport function Providers({ locale, messages, children }: any) {\n  return (\n    <NextIntlClientProvider locale={locale} messages={messages}>\n      {children}\n    </NextIntlClientProvider>\n  );\n}\n",
    );
    app.write(
        "src/app/[locale]/cart/layout.tsx",
        "import { Providers } from \"@/components/providers\";\n\nexport default async function Layout({ children }: any) {\n  const messages = (await import(\"../../../../messages/en.json\")).default;\n  return (\n    <Providers locale=\"en\" messages={messages}>\n      {children}\n    </Providers>\n  );\n}\n",
    );
    drop(app.refuses("src/app/[locale]/cart/layout.tsx:6 the `messages` of a provider"));
}

#[test]
fn callers_of_the_moved_files_are_checked() {
    let app = App::new();
    app.write(
        "src/app/[locale]/old/page.tsx",
        "import { redirect } from \"@/i18n/navigation\";\nimport { routing } from \"@/i18n/routing\";\n\nexport default function Old() {\n  if (routing.localePrefix) redirect(\"/cart\");\n  return null;\n}\n",
    );
    let out = app.refuses("src/app/[locale]/old/page.tsx:5 `redirect` needs { href, locale }");
    assert!(
        out.contains("src/app/[locale]/old/page.tsx:5 `routing.localePrefix` is not there"),
        "{out}"
    );
}

const PARTS: &str = "import { getRequestConfig } from \"next-intl/server\";\n\nexport default getRequestConfig(async ({ requestLocale }) => {\n  const locale = (await requestLocale) ?? \"en\";\n  return { locale, messages: MESSAGES };\n});\n";

fn in_parts(messages: &str) -> App {
    let app = App::new();
    for locale in ["en", "de"] {
        let whole: serde_json::Value =
            serde_json::from_str(&app.read(&format!("messages/{locale}.json"))).unwrap();
        for name in ["Home", "Cart", "Nav", "About"] {
            app.write(
                &format!("messages/{locale}/{name}.json"),
                &whole[name].to_string(),
            );
        }
        std::fs::remove_file(app.0.path().join(format!("messages/{locale}.json"))).unwrap();
    }
    app.write("global.d.ts", "export {};\n");
    app.write(REQUEST, &PARTS.replace("MESSAGES", messages));
    app
}

fn part(name: &str, file: &str) -> String {
    format!("{name}: (await import(`../../messages/${{locale}}/{file}.json`)).default")
}

#[test]
fn texts_in_a_file_for_each_namespace_keep_their_names() {
    let names = ["Home", "Cart", "Nav", "About"].map(|name| part(name, name));
    let app = in_parts(&format!("{{ {} }}", names.join(", ")));
    drop(app.moves());
    let config = app.read("rasp.toml");
    assert!(
        config.contains("paths = [\"messages/{locale}/{namespace}.json\"]"),
        "{config}"
    );
    assert!(!config.contains("file-namespaces"), "{config}");
    let texts = app.read("src/i18n/generated/messages/en.ts");
    assert!(texts.contains("\"Cart.add\""), "{texts}");
}

#[test]
fn a_namespace_with_another_name_than_its_file_stops_the_move() {
    let app = in_parts(&format!(
        "{{ {}, {} }}",
        part("Home", "Home"),
        part("Basket", "Cart")
    ));
    drop(app.refuses("the texts of Cart are put under `Basket`"));
}

#[test]
fn texts_from_elsewhere_stop_the_move() {
    let app = App::new();
    app.write(
        REQUEST,
        &PARTS.replace(
            "MESSAGES",
            "await (await fetch(`https://texts.example/${locale}`)).json()",
        ),
    );
    drop(app.refuses("the texts come from `fetch`, which rasp cannot read"));
}

#[test]
fn an_app_with_the_pages_router_alone_is_refused() {
    let app = App::new();
    std::fs::rename(
        app.0.path().join("src/app"),
        app.0.path().join("src/screens"),
    )
    .unwrap();
    app.write(
        "src/pages/_app.tsx",
        "import { NextIntlClientProvider } from \"next-intl\";\nexport default function App({ Component, pageProps }: any) {\n  return <NextIntlClientProvider locale=\"en\" messages={pageProps.messages}><Component {...pageProps} /></NextIntlClientProvider>;\n}\n",
    );
    let before = app.everything();
    let (code, out) = rasp(app.0.path(), &["i18n", "migrate", "--write", "--force"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("found no `app` folder"), "{out}");
    assert!(before == app.everything(), "files changed: {out}");
}

#[test]
fn the_top_of_a_monorepo_names_the_app() {
    let dir = tempfile::tempdir().unwrap();
    copy(Path::new(APP), &dir.path().join("apps/web"));
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join("package.json"),
        "{ \"name\": \"top\", \"private\": true }\n",
    )
    .unwrap();
    let (code, out) = rasp(dir.path(), &["i18n", "migrate"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("next-intl is used in apps/web"), "{out}");
}

#[test]
fn a_shared_package_with_next_intl_stops_the_move() {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("apps/web");
    copy(Path::new(APP), &web);
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let package = std::fs::read_to_string(web.join("package.json")).unwrap();
    let package = package.replace(
        "\"next-intl\": \"4.17.5\",",
        "\"@shop/ui\": \"workspace:*\",\n    \"next-intl\": \"4.17.5\",",
    );
    std::fs::write(web.join("package.json"), package).unwrap();
    let ui = dir.path().join("packages/ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(ui.join("package.json"), "{ \"name\": \"@shop/ui\" }\n").unwrap();
    std::fs::write(
        ui.join("total.tsx"),
        "import { useTranslations } from \"next-intl\";\nexport const useTotal = () => useTranslations(\"Cart\");\n",
    )
    .unwrap();
    let (code, out) = rasp(&web, &["i18n", "migrate", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("packages/ui is used by this app and imports next-intl in 1 file"),
        "{out}"
    );
}

#[test]
fn the_install_command_follows_the_lockfile() {
    for (lock, command) in [
        ("pnpm-lock.yaml", "pnpm install"),
        ("yarn.lock", "yarn install"),
        ("bun.lock", "bun install"),
        ("package-lock.json", "npm install"),
    ] {
        let app = App::new();
        app.write(lock, "");
        let out = app.moves();
        assert!(
            out.contains(&format!("run `{command}` afterwards")),
            "{out}"
        );
        assert!(!app.read("package.json").contains("next-intl"));
        assert!(app.has("src/i18n/generated/client.tsx"));
    }
}

#[test]
fn texts_read_out_of_the_messages_stop_the_move() {
    let app = App::new();
    app.write(
        "src/app/[locale]/legal/page.tsx",
        "import { getMessages } from \"next-intl/server\";\n\nexport default async function Legal() {\n  const messages = await getMessages();\n  return <p>{messages.About.title}</p>;\n}\n",
    );
    drop(app.refuses(
        "src/app/[locale]/legal/page.tsx:5 the texts of getMessages() are no longer nested",
    ));
}

#[test]
fn a_function_of_the_project_named_get_messages_stays() {
    let app = App::new();
    app.replace(
        "src/app/[locale]/layout.tsx",
        "import { getMessages, getTranslations, setRequestLocale } from \"next-intl/server\";",
        "import { getTranslations, setRequestLocale } from \"next-intl/server\";\nimport { getMessages } from \"@/lib/messages\";",
    );
    app.write(
        "src/lib/messages.ts",
        "import { notFound } from \"next/navigation\";\n\nexport async function getMessages() {\n  notFound();\n}\n",
    );
    drop(app.moves());
    let layout = app.read("src/app/[locale]/layout.tsx");
    assert!(layout.contains("await getMessages();"), "{layout}");
    assert!(layout.contains("<I18nProvider>"), "{layout}");
}

#[test]
fn a_new_proxy_file_is_announced_and_a_static_export_gets_none() {
    let app = App::new();
    std::fs::remove_file(app.0.path().join("src/proxy.ts")).unwrap();
    let out = app.moves();
    assert!(out.contains("src/proxy.ts:1 this file is new"), "{out}");
    let app = App::new();
    std::fs::remove_file(app.0.path().join("src/proxy.ts")).unwrap();
    app.replace(
        "next.config.ts",
        "NextConfig = {}",
        "NextConfig = { output: \"export\" }",
    );
    let out = app.moves();
    assert!(!out.contains("this file is new"), "{out}");
    assert!(!app.has("src/proxy.ts"));
}

#[test]
fn a_javascript_project_moves_too() {
    let app = App::without_routes();
    std::fs::remove_file(app.0.path().join("tsconfig.json")).unwrap();
    std::fs::remove_file(app.0.path().join("next.config.ts")).unwrap();
    std::fs::remove_file(app.0.path().join("src/app/page.tsx")).unwrap();
    std::fs::remove_file(app.0.path().join(REQUEST)).unwrap();
    app.write(
        "next.config.js",
        "const withNextIntl = require('next-intl/plugin')('./src/i18n/request.js')\n\nmodule.exports = withNextIntl({\n  reactStrictMode: true,\n})\n",
    );
    app.write(
        "src/i18n/request.js",
        "import { getRequestConfig } from 'next-intl/server'\n\nexport default getRequestConfig(async () => {\n  const locale = 'de'\n  return { locale, messages: (await import(`../../messages/${locale}.json`)).default }\n})\n",
    );
    app.write(
        "src/app/page.js",
        "import { useTranslations } from 'next-intl'\n\nexport default function Home() {\n  const t = useTranslations('Nav')\n  return <p>{t('home')}</p>\n}\n",
    );
    drop(app.moves());
    assert_eq!(
        app.read("next.config.js"),
        "module.exports = {\n  reactStrictMode: true,\n}\n"
    );
    assert!(!app.has("src/i18n/request.js"));
    assert!(app.read("src/app/page.js").contains("from '#i18n'\n"));
    let config = app.read("rasp.toml");
    for line in ["source = \"de\"", "strict = false", "detect-locale = false"] {
        assert!(config.contains(line), "{line} is not in {config}");
    }
}

#[test]
fn helpers_of_the_request_configuration_go_with_it() {
    let app = without_named_formats();
    app.write(
        REQUEST,
        "import { getRequestConfig } from \"next-intl/server\";\nimport { routing } from \"./routing\";\n\ntype Texts = { [key: string]: string | Texts };\n\nfunction merged(base: Texts, over: Texts): Texts {\n  const out = { ...base };\n  for (const [key, value] of Object.entries(over)) {\n    out[key] = typeof value === \"object\" ? merged(base[key] as Texts, value) : value;\n  }\n  return out;\n}\n\nexport default getRequestConfig(async ({ requestLocale }) => {\n  const locale = (await requestLocale) ?? routing.defaultLocale;\n  const english = (await import(`../../messages/${routing.defaultLocale}.json`)).default;\n  const own = (await import(`../../messages/${locale}.json`)).default;\n  return { locale, messages: merged(english, own) };\n});\n",
    );
    drop(app.moves());
    assert!(!app.has(REQUEST), "{}", app.read(REQUEST));
    let config = app.read("rasp.toml");
    assert!(
        config.contains("paths = [\"messages/{locale}.json\"]"),
        "{config}"
    );
}

#[test]
fn addresses_domains_and_cookie_options_are_taken_over() {
    let app = App::new();
    app.replace(
        ROUTING,
        "localePrefix: \"as-needed\"",
        "localePrefix: \"as-needed\",\n  pathnames: { \"/\": \"/\", \"/about\": { de: \"/ueber\" } },\n  domains: [{ domain: \"example.de\", defaultLocale: \"de\", locales: [\"de\"] }],\n  localeCookie: { partitioned: true, priority: \"high\" }",
    );
    drop(app.moves());
    let config: toml::Table = app.read("rasp.toml").parse().unwrap();
    let generate = config["i18n"]["generate"].as_table().unwrap();
    assert_eq!(generate["pathnames"]["/"].as_str(), Some("/"));
    assert_eq!(
        generate["pathnames"]["/about"]["de"].as_str(),
        Some("/ueber")
    );
    let domain = &generate["domains"][0];
    assert_eq!(domain["domain"].as_str(), Some("example.de"));
    assert_eq!(domain["default-locale"].as_str(), Some("de"));
    assert_eq!(generate["cookie"]["partitioned"].as_bool(), Some(true));
    assert_eq!(generate["cookie"]["priority"].as_str(), Some("high"));
}

const REFUSALS: [&str; 9] = [
    "async ({ locale }) => { if (!locale) { const asked = await rootParams.locale(); if (hasLocale(routing.locales, asked)) { locale = asked; } else { notFound(); } } return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    "async ({ locale }) => { if (!locale) { const asked = await rootParams.locale(); if (!hasLocale(routing.locales, asked)) { notFound(); } locale = asked; } return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    "async ({ locale }) => { const asked = locale ?? (await rootParams.locale()); if (!hasLocale(routing.locales, asked)) notFound(); return { locale: asked, messages: (await import(`../../messages/${asked}.json`)).default }; }",
    "async ({ requestLocale }) => { const locale = await requestLocale; if (!locale || !routing.locales.includes(locale as any)) return notFound(); return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    "async (params) => { const locale = await params.requestLocale; hasLocale(routing.locales, locale) || notFound(); return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    "async ({ requestLocale }) => { const asked = await requestLocale; const locale = routing.locales.some((each) => each === asked) ? asked : notFound(); return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    "async ({ requestLocale }) => { const locale = await requestLocale; if (!isKnown(locale)) notFound(); return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    "async ({ requestLocale }) => { const locale = await requestLocale; let messages; try { messages = (await import(`../../messages/${locale}.json`)).default; } catch { notFound(); } return { locale, messages }; }",
    "async ({ requestLocale }) => { const locale = known(await requestLocale); return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
];

fn without_named_formats() -> App {
    let app = App::new();
    let page = "src/app/[locale]/about/page.tsx";
    app.replace(
        page,
        "(opened, \"short\")",
        "(opened, { month: \"short\" })",
    );
    app.replace(page, "(1234.5, \"price\")", "(1234.5)");
    app
}

fn asks(body: &str) -> App {
    let app = without_named_formats();
    app.write(
        REQUEST,
        &format!(
            "import {{ hasLocale }} from \"next-intl\";
import {{ getRequestConfig }} from \"next-intl/server\";
import {{ notFound }} from \"next/navigation\";
import * as rootParams from \"next/root-params\";
import {{ isKnown, known }} from \"./known\";
import {{ routing }} from \"./routing\";

export default getRequestConfig({body});
"
        ),
    );
    app.write(
        "src/i18n/known.ts",
        "import { notFound } from \"next/navigation\";
import { routing } from \"./routing\";

export const isKnown = (locale: any) => routing.locales.includes(locale);

export function known(locale: any) {
  if (!isKnown(locale)) {
    notFound();
  }
  return locale;
}
",
    );
    app
}

#[test]
fn a_404_for_unknown_languages_goes_with_the_request_configuration() {
    for body in REFUSALS {
        let app = asks(body);
        drop(app.moves());
        let config = app.read("rasp.toml");
        assert!(
            config.contains("unknown-locale = \"not-found\""),
            "{body}
{config}"
        );
        let settings = app.read("src/i18n/generated/settings.ts");
        assert!(settings.contains("refusesUnknown: boolean = true"));
    }
}

#[test]
fn a_format_that_is_defined_nowhere_stops_the_move_of_a_typed_app() {
    let price = "price: { style: \"currency\", currency: \"EUR\" }";
    let app = App::new();
    app.replace(REQUEST, price, "");
    let out = app.refuses(
        "src/app/[locale]/about/page.tsx:19 the format `price` is defined nowhere, so the value is shown without one: define it in [i18n.generate.formats.number]",
    );
    assert!(!out.contains("`short`"), "{out}");
    app.write(
        "src/components/day.tsx",
        "import { useFormatter } from \"next-intl\";\n\nexport function Day({ on }: { on: Date }) {\n  const format = useFormatter();\n  return format.dateTimeRange(on, on, \"week\");\n}\n",
    );
    let out = app.refuses("src/components/day.tsx:5 the format `week` is defined nowhere");
    assert!(out.contains("[i18n.generate.formats.date-time]"), "{out}");
    std::fs::remove_file(app.0.path().join("global.d.ts")).unwrap();
    drop(app.moves());
    let keys = app.read("src/i18n/generated/keys.ts");
    assert!(
        keys.contains("FormatName<Known> = Known | (string & {})"),
        "{keys}"
    );
}

#[test]
fn a_language_shown_in_place_of_an_unknown_one_stays() {
    for body in [
        "async ({ requestLocale }) => { const asked = await requestLocale; const locale = hasLocale(routing.locales, asked) ? asked : routing.defaultLocale; return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
        "async ({ requestLocale }) => { const asked = await requestLocale; const locale = isKnown(asked) ? asked : routing.defaultLocale; if (process.env.PLAIN) { return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; } return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
        "async ({ requestLocale }) => { let locale = await requestLocale; if (!locale || !isKnown(locale)) locale = routing.defaultLocale; if (!hasLocale(routing.locales, locale)) notFound(); return { locale, messages: (await import(`../../messages/${locale}.json`)).default }; }",
    ] {
        let app = asks(body);
        drop(app.moves());
        let config = app.read("rasp.toml");
        assert!(
            !config.contains("unknown-locale"),
            "{body}
{config}"
        );
        let settings = app.read("src/i18n/generated/settings.ts");
        assert!(settings.contains("refusesUnknown: boolean = false"));
    }
}

#[test]
fn a_404_that_cannot_be_read_stops_the_move() {
    for body in [
        "async ({ requestLocale }) => {
  const locale = await requestLocale;
  if (!process.env.LANGUAGES?.includes(locale!)) notFound();
  return { locale, messages: (await import(`../../messages/${locale}.json`)).default };
}",
        "async ({ requestLocale }) => {
  const locale = (await requestLocale) ?? routing.defaultLocale;
  if (!hasLocale(routing.locales, locale)) notFound();
  return { locale, messages: (await import(`../../messages/${locale}.json`)).default };
}",
    ] {
        let app = asks(body);
        drop(app.refuses(
            "src/i18n/request.ts:10 rasp cannot read when an unknown language is answered with 404",
        ));
        app.write(
            "rasp.toml",
            "[i18n.generate]
unknown-locale = \"not-found\"
",
        );
        drop(app.moves());
    }
}

#[test]
fn the_404_of_next_intl_3_without_a_language_stays() {
    let body = "async ({ locale }) => ({ messages: (await import(`../../messages/${locale}.json`)).default })";
    let app = asks(body);
    app.replace(
        "package.json",
        "\"next-intl\": \"4.17.5\"",
        "\"next-intl\": \"^3.4.0\"",
    );
    drop(app.forces());
    let config = app.read("rasp.toml");
    assert!(
        config.contains("unknown-locale = \"not-found\""),
        "{config}"
    );
}

#[test]
fn the_check_of_a_layout_or_page_stays_where_it_is() {
    let check = "if (!routing.locales.includes(locale as any)) notFound();";
    let app = App::new();
    app.replace(
        "src/app/[locale]/layout.tsx",
        "if (!hasLocale(routing.locales, locale)) notFound();",
        check,
    );
    app.write(
        "src/app/[locale]/old/page.tsx",
        "import { hasLocale } from \"next-intl\";
import { notFound } from \"next/navigation\";
import { routing } from \"@/i18n/routing\";

export default async function Old({ params }: any) {
  const { locale } = await params;
  if (!hasLocale(routing.locales, locale)) notFound();
  return null;
}
",
    );
    drop(app.moves());
    assert!(app.read("src/app/[locale]/layout.tsx").contains(check));
    let page = app.read("src/app/[locale]/old/page.tsx");
    assert!(
        page.contains("if (!hasLocale(routing.locales, locale)) notFound();"),
        "{page}"
    );
    assert!(
        page.contains("import { hasLocale } from \"#i18n\""),
        "{page}"
    );
}

fn app_with_a_missing_text(messages: &str) -> App {
    let app = App::without_routes();
    app.write("messages/de.json", "{\"home\": {\"title\": \"Laden\"}}\n");
    app.write(
        REQUEST,
        &format!(
            "import {{ getRequestConfig }} from \"next-intl/server\";\nimport {{ cookies }} from \"next/headers\";\n\nconst defaultLocale = \"en\";\n\nexport default getRequestConfig(async () => {{\n  const locale = (await cookies()).get(\"lang\")?.value ?? \"en\";\n  const own = (await import(`../../messages/${{locale}}.json`)).default;\n{messages}}});\n"
        ),
    );
    app
}

#[test]
fn a_text_that_one_language_lacks_stops_the_move() {
    let app = app_with_a_missing_text("  return { locale, messages: own };\n");
    let before = app.everything();
    let (code, out) = rasp(app.0.path(), &["i18n", "migrate", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("messages/de.json:1 de has no translation of 1 text, such as `Nav.home`"),
        "{out}"
    );
    assert!(
        out.contains("the name of the text is shown now, and rasp would show the text in en"),
        "{out}"
    );
    assert!(out.contains("Wrote nothing"), "{out}");
    assert!(before == app.everything(), "files changed:\n{out}");
}

#[test]
fn a_missing_text_that_no_code_uses_does_not_stop_the_move() {
    let app = app_with_a_missing_text("  return { locale, messages: own };\n");
    app.write(
        "src/app/page.tsx",
        "import { useTranslations } from \"next-intl\";\n\nexport default function Home() {\n  const t = useTranslations(\"home\");\n  return <p>{t(\"title\")}</p>;\n}\n",
    );
    app.write(
        "messages/en.json",
        "{\"home\": {\"title\": \"Shop\"}, \"Nav\": {\"home\": \"Home\"}}\n",
    );
    let out = app.moves();
    assert!(!out.contains("has no translation of"), "{out}");
}

#[test]
fn a_text_that_the_default_language_already_stands_in_for_does_not_stop_the_move() {
    for base in [
        "  const base = (await import(\"../../messages/en.json\")).default;\n  return { locale, messages: { ...base, ...own } };\n",
        "  const base = (await import(`../../messages/${defaultLocale}.json`)).default;\n  return { locale, messages: { ...base, ...own } };\n",
    ] {
        let app = app_with_a_missing_text(base);
        let out = app.moves();
        assert!(!out.contains("has no translation of"), "{out}");
    }
}

#[test]
fn another_language_under_all_others_stops_the_move_when_it_stands_in_for_a_text() {
    let app = App::without_routes();
    app.write(
        "messages/fr.json",
        "{\"home\": {\"title\": \"Boutique\"}}\n",
    );
    app.write(
        REQUEST,
        "import { getRequestConfig } from \"next-intl/server\";\nimport { cookies } from \"next/headers\";\n\nexport default getRequestConfig(async () => {\n  const locale = (await cookies()).get(\"lang\")?.value ?? \"en\";\n  const base = (await import(\"../../messages/de.json\")).default;\n  const own = (await import(`../../messages/${locale}.json`)).default;\n  return { locale, messages: { ...base, ...own } };\n});\n",
    );
    let (code, out) = rasp(app.0.path(), &["i18n", "migrate", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("the text in de is shown now, and rasp would show the text in en"),
        "{out}"
    );
}

#[test]
fn force_writes_nothing_when_nothing_can_be_generated() {
    let app = App::new();
    std::fs::remove_dir_all(app.0.path().join("messages")).unwrap();
    let before = app.everything();
    let (code, out) = rasp(app.0.path(), &["i18n", "migrate", "--write", "--force"]);
    assert_eq!(code, 1, "{out}");
    let start = "to do by hand, because it cannot be moved:\n  rasp.toml:1 `rasp i18n generate` cannot run yet: ";
    assert!(out.contains(start), "{out}");
    assert!(out.contains("Wrote nothing"), "{out}");
    assert!(before == app.everything(), "files changed:\n{out}");
}

#[test]
fn a_value_made_of_itself_is_no_plain_value() {
    let app = App::new();
    app.replace(ROUTING, "locales: [\"en\", \"de\"]", "locales: languages");
    app.replace(
        ROUTING,
        "export const routing",
        "const languages: string[] = [...languages];\n\nexport const routing",
    );
    drop(app.refuses("`locales` is not a plain value"));
}

#[test]
fn navigation_made_inside_of_a_component_leaves_the_component() {
    let app = App::new();
    app.write(
        "src/components/switcher.tsx",
        "\"use client\";\n\nimport { useLocale } from \"next-intl\";\nimport { createSharedPathnamesNavigation } from \"next-intl/navigation\";\n\nexport const Switcher = () => {\n  const locale = useLocale();\n  const { Link, usePathname } = createSharedPathnamesNavigation({ locales: [\"en\", \"de\"] });\n  const path = usePathname();\n  return <Link href={path}>{locale}</Link>;\n};\n",
    );
    drop(app.moves());
    assert_eq!(
        app.read("src/components/switcher.tsx"),
        "\"use client\";\n\nimport { Link, useLocale, usePathname } from \"#i18n\";\n\nexport const Switcher = () => {\n  const locale = useLocale();\n  const path = usePathname();\n  return <Link href={path}>{locale}</Link>;\n};\n"
    );
}

#[test]
fn a_name_in_a_list_or_a_text_does_not_keep_the_package() {
    let app = App::new();
    app.replace(
        "next.config.ts",
        "NextConfig = {}",
        "NextConfig = { experimental: { optimizePackageImports: [\"next-intl\"] } }",
    );
    app.write(
        "src/posts/choice.mdx",
        "# Languages\n\nWe use \"next-intl\" for them.\n",
    );
    let out = app.moves();
    assert!(
        out.contains("next.config.ts:4 `next-intl` is named here in a text"),
        "{out}"
    );
    assert!(!out.contains("choice.mdx"), "{out}");
    assert!(!app.read("package.json").contains("next-intl"));
}

#[test]
fn a_package_loaded_on_demand_moves_too() {
    let app = App::new();
    app.write(
        "src/app/[locale]/late/page.tsx",
        "export async function generateMetadata() {\n  const t = await (await import(\"next-intl/server\")).getTranslations(\"Nav\");\n  return { title: t(\"home\") };\n}\n\nexport default function Late() {\n  return null;\n}\n",
    );
    drop(app.moves());
    let page = app.read("src/app/[locale]/late/page.tsx");
    assert!(
        page.contains("(await import(\"#i18n/server\")).getTranslations(\"Nav\")"),
        "{page}"
    );
}

#[test]
fn the_type_of_a_prefix_is_written_out() {
    let app = App::new();
    app.write(
        "src/lib/settings.ts",
        "import type { LocalePrefixMode } from \"next-intl/routing\";\n\nconst prefix: LocalePrefixMode = \"as-needed\";\n\nexport const settings = { prefix };\n",
    );
    drop(app.moves());
    assert_eq!(
        app.read("src/lib/settings.ts"),
        "const prefix: \"always\" | \"as-needed\" | \"never\" = \"as-needed\";\n\nexport const settings = { prefix };\n"
    );
}

#[test]
fn a_file_that_goes_but_is_still_loaded_stops_the_move() {
    let app = App::new();
    app.write(
        "src/i18n/request.test.ts",
        "import request from \"./request\";\n\nexport const made = request;\n",
    );
    drop(app.refuses(
        "src/i18n/request.test.ts:1 ./request held only settings of next-intl, and is removed by the move",
    ));
}

#[test]
fn a_language_that_was_any_text_stays_any_text() {
    let page = "import { type Locale, useTranslations } from \"next-intl\";\n\nexport default function Late({ params }: { params: Promise<{ locale: Locale }> }) {\n  const t = useTranslations(\"Nav\");\n  return <p title={String(params)}>{t(\"home\")}</p>;\n}\n";
    let late = "src/app/[locale]/late/page.tsx";
    let app = App::new();
    app.write(late, page);
    app.write(
        "src/lib/names.ts",
        "export type { Locale, Formats } from \"next-intl\";\n",
    );
    app.write(
        "src/lib/only.ts",
        "import type { Locale } from \"next-intl\";\n\ndeclare global {\n  type Language = Locale;\n}\n",
    );
    drop(app.moves());
    assert!(
        app.read(late)
            .starts_with("import { type Locale, useTranslations } from \"#i18n\";\n")
    );

    let app = App::new();
    app.write("global.d.ts", "export {};\n");
    app.write(late, page);
    app.write(
        "src/lib/names.ts",
        "export type { Locale, Formats } from \"next-intl\";\n",
    );
    app.write(
        "src/lib/only.ts",
        "import type { Locale } from \"next-intl\";\n\ndeclare global {\n  type Language = Locale;\n}\n",
    );
    app.write(
        "src/lib/last.ts",
        "import type { Locale as Language } from \"next-intl\";\nimport { useId } from \"react\";\n\nexport const id = (language: Language) => language + useId();\n",
    );
    app.write(
        "src/lib/first.ts",
        "import { useId } from \"react\";\nimport type { Locale } from \"next-intl\";\n\nexport const id = (language: Locale) => language + useId();\n",
    );
    drop(app.moves());
    let text = app.read(late);
    assert!(
        text.starts_with("import { useTranslations } from \"#i18n\";\n\ntype Locale = string;\n\nexport default function Late("),
        "{text}"
    );
    assert_eq!(
        app.read("src/lib/names.ts"),
        "export type { Formats } from \"#i18n\";\nexport type Locale = string;\n"
    );
    assert_eq!(
        app.read("src/lib/only.ts"),
        "export type Locale = string;\n\ndeclare global {\n  type Language = Locale;\n}\n"
    );
    assert_eq!(
        app.read("src/lib/last.ts"),
        "import { useId } from \"react\";\n\ntype Language = string;\n\nexport const id = (language: Language) => language + useId();\n"
    );
    assert_eq!(
        app.read("src/lib/first.ts"),
        "import { useId } from \"react\";\n\ntype Locale = string;\n\nexport const id = (language: Locale) => language + useId();\n"
    );
}

#[test]
fn texts_and_formats_outside_of_react_move() {
    let app = App::new();
    app.write(
        "src/lib/mail.ts",
        "import { createFormatter, createTranslator } from \"next-intl\";\n\ntype Catalog = typeof import(\"../../messages/en.json\");\n\nexport async function mail(locale: \"en\" | \"de\") {\n  const messages = (await import(`../../messages/${locale}.json`)).default as Catalog;\n  const format = createFormatter({ locale, timeZone: \"UTC\" });\n  return {\n    title: createTranslator({ locale, messages, namespace: \"Nav\" })(\"home\"),\n    t: createTranslator({ locale, messages }),\n    price: format.number(3),\n  };\n}\n",
    );
    app.write(
        "src/lib/log.ts",
        "import { createTranslator } from \"next-intl\";\nimport messages from \"../../messages/en.json\";\n\nconst t = createTranslator({ locale: \"en\", messages, onError: () => {} });\n\nexport type Log = ReturnType<typeof createTranslator>;\nexport const title = t(\"Nav.home\");\n",
    );
    app.write(
        "src/lib/both.ts",
        "import { createTranslator } from \"next-intl\";\nimport de from \"../../messages/de.json\";\nimport en from \"../../messages/en.json\";\n\nconst all = { en, de };\n\nexport const make = async (locale: \"en\" | \"de\") =>\n  createTranslator({ locale, messages: all[locale], namespace: \"Nav\" });\n",
    );
    drop(app.moves());
    assert_eq!(
        app.read("src/lib/mail.ts"),
        "import { createFormatter, createTranslator } from \"#i18n/format\";\n\nexport async function mail(locale: \"en\" | \"de\") {\n  const format = createFormatter({ locale, timeZone: \"UTC\" });\n  return {\n    title: (await createTranslator({ locale, namespace: \"Nav\" }))(\"home\"),\n    t: await createTranslator({ locale }),\n    price: format.number(3),\n  };\n}\n"
    );
    assert_eq!(
        app.read("src/lib/log.ts"),
        "import { createTranslator } from \"#i18n/format\";\n\nconst t = await createTranslator({ locale: \"en\", onError: () => {} });\n\nexport type Log = Awaited<ReturnType<typeof createTranslator>>;\nexport const title = t(\"Nav.home\");\n"
    );
    assert_eq!(
        app.read("src/lib/both.ts"),
        "import { createTranslator } from \"#i18n/format\";\n\nexport const make = async (locale: \"en\" | \"de\") =>\n  await createTranslator({ locale, namespace: \"Nav\" });\n"
    );
}

#[test]
fn texts_outside_of_react_that_rasp_cannot_load_stop_the_move() {
    let start = "import { createTranslator } from \"next-intl\";\nimport messages from \"../../messages/en.json\";\n\n";
    for (code, expected) in [
        (
            "export const make = () => createTranslator({ locale: \"en\", messages });\n",
            "src/lib/log.ts:4 `createTranslator` loads its texts and has to be awaited: make the function around it async",
        ),
        (
            "export const t = createTranslator({ locale: \"de\", messages });\n",
            "src/lib/log.ts:4 `createTranslator` loads the texts of its `locale` itself, and rasp cannot see that `messages` are the same",
        ),
        (
            "export const t = createTranslator({ locale: \"en\", messages: { ...messages, more: \"\" } });\n",
            "src/lib/log.ts:4 `createTranslator` loads the texts of its `locale` itself",
        ),
        (
            "export const t = createTranslator({ locale: \"en\", messages, formats: {} });\n",
            "src/lib/log.ts:4 `formats` of `createTranslator`: set them in [i18n.generate.formats]",
        ),
    ] {
        let app = App::new();
        app.write("src/lib/log.ts", &format!("{start}{code}"));
        let out = app.refuses(expected);
        assert!(!out.contains("has no counterpart"), "{out}");
    }
}

#[test]
fn code_in_folders_with_the_name_of_an_output_moves_too() {
    let app = App::new();
    let card = "import { useTranslations } from \"next-intl\";\n\nexport function Card() {\n  return <p>{useTranslations(\"Nav\")(\"home\")}</p>;\n}\n";
    let places = [
        "src/components/build/card.tsx",
        "src/lib/out/card.tsx",
        "src/__tests__/card.tsx",
        "src/lib/__mocks__/card.tsx",
    ];
    for place in places {
        app.write(place, card);
    }
    app.write("build/card.tsx", card);
    app.write("node_modules/cards/card.tsx", card);
    drop(app.moves());
    for place in places {
        let text = app.read(place);
        assert!(text.contains("from \"#i18n\""), "{place}: {text}");
    }
    assert_eq!(app.read("build/card.tsx"), card);
    assert_eq!(app.read("node_modules/cards/card.tsx"), card);
}

#[test]
fn the_other_headers_of_version_3_stop_the_move() {
    let line = "package.json:11 next-intl 3 sends each visitor a language cookie";
    let app = App::new();
    assert!(!app.moves().contains(line));
    let app = App::new();
    app.replace(
        "package.json",
        "\"next-intl\": \"4.17.5\"",
        "\"next-intl\": \"^3.26.3\"",
    );
    drop(app.refuses(line));
    let out = app.forces();
    assert!(out.contains(line), "{out}");
}

#[test]
fn a_file_in_place_of_the_written_folder_leaves_the_app_as_it_was() {
    let app = App::new();
    app.write("src/i18n/generated", "a file where the folder should be\n");
    let before = app.everything();
    let (code, out) = rasp(app.0.path(), &["i18n", "migrate", "--write", "--force"]);
    assert_ne!(code, 0, "{out}");
    let says_so = ["nothing was changed", "Wrote nothing"];
    assert!(says_so.iter().any(|part| out.contains(part)), "{out}");
    assert!(before == app.everything(), "files changed: {out}");
}

#[cfg(unix)]
mod closed {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn set(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn is_kept(path: &Path) -> bool {
        let is_closed = std::fs::File::open(path).is_err() && std::fs::read_dir(path).is_err();
        if !is_closed {
            drop(writeln!(
                std::io::stderr(),
                "skipped: this user can read {}",
                path.display()
            ));
        }
        is_closed
    }

    fn refuses_without(app: &App, closed: &str, args: &[&str]) {
        let before = app.everything();
        let path = app.0.path().join(closed);
        let mode = if path.is_dir() { 0o755 } else { 0o644 };
        set(&path, 0o000);
        let is_closed = is_kept(&path);
        let (code, out) = rasp(app.0.path(), args);
        set(&path, mode);
        if is_closed {
            assert_ne!(code, 0, "{closed}: {out}");
            let why = format!("cannot read {closed}: permission denied");
            assert!(out.contains(&why), "{closed}: {out}");
            assert!(out.contains("nothing was written"), "{closed}: {out}");
            assert!(before == app.everything(), "{closed} changed files: {out}");
        }
    }

    const CLOSED: [&str; 4] = [
        "src/components/menu.tsx",
        "src/components",
        "messages/de.json",
        "next.config.ts",
    ];

    #[test]
    fn a_path_that_cannot_be_read_stops_the_move_even_with_force() {
        for closed in CLOSED {
            let app = App::new();
            refuses_without(&app, closed, &["i18n", "migrate", "--write"]);
            refuses_without(&app, closed, &["i18n", "migrate", "--write", "--force"]);
        }
    }

    #[test]
    fn a_path_that_cannot_be_read_keeps_the_written_texts() {
        let app = App::new();
        drop(app.moves());
        for closed in CLOSED {
            refuses_without(&app, closed, &["i18n", "generate"]);
            refuses_without(&app, closed, &["i18n", "generate", "--check"]);
        }
    }

    #[test]
    fn a_folder_that_takes_no_files_leaves_the_app_as_it_was() {
        for closed in ["src/i18n", "src/components", "."] {
            let app = App::new();
            let before = app.everything();
            let path = app.0.path().join(closed);
            set(&path, 0o555);
            let is_closed = std::fs::write(path.join("probe"), "").is_err();
            let (code, out) = rasp(app.0.path(), &["i18n", "migrate", "--write"]);
            set(&path, 0o755);
            if is_closed {
                assert_ne!(code, 0, "{closed}: {out}");
                assert!(out.contains("nothing was changed"), "{closed}: {out}");
                assert!(before == app.everything(), "{closed} changed files: {out}");
            } else {
                drop(writeln!(
                    std::io::stderr(),
                    "skipped: this user can write everywhere"
                ));
            }
        }
    }
}
