#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Stdio};

const APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/next-intl-app");
const FOLDER: &str = "src/i18n/generated";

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

fn passes(dir: &Path, args: &[&str]) -> String {
    let (code, out) = rasp(dir, args);
    assert_eq!(code, 0, "rasp {args:?}: {out}");
    out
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

fn app() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(Path::new(APP), dir.path());
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    dir
}

fn moved() -> tempfile::TempDir {
    let dir = app();
    drop(passes(dir.path(), &["i18n", "migrate", "--write"]));
    dir
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn replace(dir: &Path, path: &str, old: &str, new: &str) {
    let text = read(dir, path);
    assert!(text.contains(old), "{path} has no {old}:\n{text}");
    write(dir, path, &text.replace(old, new));
}

#[test]
fn migrate_shows_the_move_and_changes_nothing_without_write() {
    let dir = app();
    let out = passes(dir.path(), &["i18n", "migrate"]);
    assert!(out.contains("-import { useTranslations } from \"next-intl\";"));
    assert!(out.contains("+import { useTranslations } from \"#i18n\";"));
    assert!(
        out.contains("Would move 11 files, 0 things to look at"),
        "{out}"
    );
    assert!(!dir.path().join("rasp.toml").exists());
    assert!(!dir.path().join(FOLDER).exists());
    assert!(read(dir.path(), "package.json").contains("next-intl"));
}

#[test]
fn migrate_moves_every_part_of_the_app() {
    let dir = moved();
    let root = dir.path();
    for gone in ["global.d.ts", "src/i18n/request.ts"] {
        assert!(!root.join(gone).exists(), "{gone} is still there");
    }
    for file in [
        "package.json",
        "next.config.ts",
        "src/proxy.ts",
        "src/i18n/routing.ts",
        "src/i18n/navigation.ts",
        "src/app/[locale]/layout.tsx",
        "src/app/[locale]/page.tsx",
        "src/app/[locale]/about/page.tsx",
        "src/components/menu.tsx",
        "src/components/counter.tsx",
    ] {
        let text = read(root, file).to_lowercase();
        assert!(
            !text.contains("next-intl") && !text.contains("nextintl"),
            "{file}: {text}"
        );
    }
    let config = read(root, "rasp.toml");
    for line in [
        "locales = [\"en\", \"de\"]",
        "prefix = \"as-needed\"",
        "time-zone = \"Europe/Vienna\"",
        "price = { style = \"currency\", currency = \"EUR\" }",
    ] {
        assert!(config.contains(line), "{line} is not in {config}");
    }
    let proxy = read(root, "src/proxy.ts");
    assert!(proxy.contains("import { proxy } from \"#i18n/proxy\";"));
    assert!(proxy.contains("matcher: "), "{proxy}");
    let again = passes(root, &["i18n", "migrate"]);
    assert!(again.contains("Found no next-intl in package.json"));
}

#[test]
fn migrate_names_what_it_cannot_move() {
    let dir = app();
    let root = dir.path();
    write(
        root,
        "src/format.ts",
        "import { createTranslator } from \"next-intl\";\n\nexport const make = createTranslator;\n",
    );
    replace(
        root,
        "src/i18n/routing.ts",
        "  localePrefix: \"as-needed\",\n",
        "  localePrefix: \"as-needed\",\n  localeDetection: process.env.DETECT === \"true\",\n",
    );
    let before = read(root, "src/i18n/routing.ts");
    let (code, out) = rasp(root, &["i18n", "migrate", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(read(root, "src/i18n/routing.ts"), before);
    let out = passes(root, &["i18n", "migrate", "--write", "--force"]);
    assert!(
        out.contains(
            "src/format.ts:3 `createTranslator` is passed on here: call it with an object"
        )
    );
    assert!(out.contains("src/i18n/routing.ts:7 `localeDetection` is not a plain value"));
    assert!(out.contains("kept next-intl in package.json"), "{out}");
    assert!(read(root, "package.json").contains("\"next-intl\": \"4.17.5\""));
    assert!(read(root, "src/format.ts").contains("from \"next-intl\""));
}

#[test]
fn check_fails_when_the_written_files_are_out_of_date() {
    let dir = moved();
    let root = dir.path();
    let out = passes(root, &["i18n", "generate", "--check"]);
    assert!(out.contains("src/i18n/generated is up to date"), "{out}");
    replace(
        root,
        "messages/en.json",
        "Hello {name}",
        "Welcome back, {name}",
    );
    let (code, out) = rasp(root, &["i18n", "generate", "--check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("src/i18n/generated/messages/en.ts is out of date"),
        "{out}"
    );
    assert!(!read(root, "src/i18n/generated/messages/en.ts").contains("Welcome"));
    drop(passes(root, &["i18n", "generate"]));
    assert!(read(root, "src/i18n/generated/messages/en.ts").contains("Welcome back"));
    drop(passes(root, &["i18n", "generate", "--check"]));
}

#[test]
fn the_written_files_are_formatted_and_typed() {
    let dir = moved();
    let root = dir.path();
    let types = read(root, "src/i18n/generated/texts.ts");
    assert!(types.contains("\"Cart.items\": { count: Count; price: Count };"));
    assert!(types.contains("\"Cart.owner\": { role: Choice<\"admin\"> };"));
    assert!(types.contains("\"Home.intro\": { b: Tag; guide: Tag; when: When };"));
    for entry in std::fs::read_dir(root.join(FOLDER)).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let text = std::fs::read_to_string(&path).unwrap();
            let body = text
                .strip_prefix("// @generated by rasp i18n generate\n/* eslint-disable */\n")
                .unwrap_or_else(|| panic!("{} has no header", path.display()));
            let name = path.file_name().unwrap().to_str().unwrap();
            write(root, &format!("copy/{name}"), body);
        }
    }
    drop(passes(root, &["fmt", "--check", "copy"]));
}

#[test]
fn the_browser_gets_only_the_texts_of_client_components() {
    let dir = moved();
    let root = dir.path();
    let sent = read(root, "src/i18n/generated/client-texts.ts");
    for key in ["Nav.home", "Nav.cart", "Cart.items", "Cart.add"] {
        assert!(sent.contains(key), "{key} is not in {sent}");
    }
    for key in ["Home.", "About."] {
        assert!(!sent.contains(key), "{key} is in {sent}");
    }
    replace(
        root,
        "src/app/[locale]/cart/page.tsx",
        "import { Counter } from \"@/components/counter\";",
        "import { I18nProvider } from \"#i18n/server\";\nimport { Counter } from \"@/components/counter\";",
    );
    replace(
        root,
        "src/app/[locale]/cart/page.tsx",
        "<Counter />",
        "<I18nProvider scope=\"cart\">\n        <Counter />\n      </I18nProvider>",
    );
    drop(passes(root, &["i18n", "generate"]));
    let sent = read(root, "src/i18n/generated/client-texts.ts");
    assert!(sent.contains("type Scope = \"\" | \"cart\""), "{sent}");
    let (main, cart) = sent.split_once("cart: [").unwrap();
    assert!(!main.contains("Cart.items") && cart.contains("Cart.items"));
}

#[test]
fn the_entry_file_follows_the_version_of_next() {
    let entry = |version: &str| {
        let dir = moved();
        let root = dir.path();
        std::fs::remove_file(root.join("src/proxy.ts")).unwrap();
        replace(root, "package.json", "\"next\": \"16.5.3\"", version);
        drop(passes(root, &["i18n", "generate"]));
        ["src/proxy.ts", "src/middleware.ts"].map(|name| root.join(name).exists())
    };
    assert_eq!(entry("\"next\": \"^16.0.0\""), [true, false]);
    assert_eq!(entry("\"next\": \"15.5.2\""), [false, true]);
}

#[test]
fn check_and_extract_read_the_generated_calls() {
    let dir = moved();
    let root = dir.path();
    write(
        root,
        "src/components/note.tsx",
        "\"use client\";\n\nimport { useTranslations } from \"#i18n\";\n\nexport function Note() {\n  const t = useTranslations(\"Cart\");\n  return <p title={t(\"nothing\")}>Free delivery today</p>;\n}\n",
    );
    let (code, out) = rasp(root, &["i18n", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("`Cart.nothing` is used here but not defined"),
        "{out}"
    );
    assert!(!out.contains(FOLDER), "{out}");
    drop(passes(root, &["i18n", "extract", "--write"]));
    let note = read(root, "src/components/note.tsx");
    assert!(note.contains("{t(\"freeDeliveryToday\")}"), "{note}");
    assert!(
        read(root, "messages/en.json").contains("\"freeDeliveryToday\": \"Free delivery today\"")
    );
    drop(passes(root, &["i18n", "generate"]));
    assert!(read(root, "src/i18n/generated/texts.ts").contains("Cart.freeDeliveryToday"));
}

#[test]
fn a_text_missing_in_a_language_is_named() {
    let dir = moved();
    let root = dir.path();
    replace(
        root,
        "messages/de.json",
        "    \"add\": \"Hinzufügen\",\n",
        "",
    );
    let out = passes(root, &["i18n", "generate"]);
    assert!(
        out.contains("de has no translation of 1 text, so the text in en is shown"),
        "{out}"
    );
    assert!(
        read(root, "src/i18n/generated/messages/de.ts").contains("\"Cart.add\": \"Add\""),
        "the text of the source language is missing"
    );
}

#[test]
fn a_scope_that_is_not_a_plain_string_is_refused() {
    let dir = moved();
    let root = dir.path();
    replace(
        root,
        "src/app/[locale]/layout.tsx",
        "<I18nProvider>",
        "<I18nProvider scope={locale}>",
    );
    let (code, out) = rasp(root, &["i18n", "generate"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("src/app/[locale]/layout.tsx:")
            && out.contains("the `scope` of <I18nProvider> has to be a plain string"),
        "{out}"
    );
}

#[test]
fn a_prefix_for_an_unknown_language_is_refused() {
    let dir = moved();
    let root = dir.path();
    replace(
        root,
        "rasp.toml",
        "prefix = \"as-needed\"\n",
        "prefix = \"as-needed\"\nprefixes = { fr = \"/fr\" }\n",
    );
    let (code, out) = rasp(root, &["i18n", "generate"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("`prefixes` in [i18n.generate] names fr"),
        "{out}"
    );
}

#[test]
fn files_of_a_removed_language_go_and_others_stay() {
    let dir = moved();
    let root = dir.path();
    let old = "src/i18n/generated/messages/de.ts";
    let own = "src/i18n/generated/messages/notes.ts";
    write(root, own, "export const note = 1;\n");
    std::fs::remove_file(root.join("messages/de.json")).unwrap();
    replace(root, "rasp.toml", "[\"en\", \"de\"]", "[\"en\"]");
    drop(passes(root, &["i18n", "generate"]));
    assert!(!root.join(old).exists());
    assert!(root.join(own).exists());
    assert!(read(root, "src/i18n/generated/settings.ts").contains("locales = [\"en\"]"));
}

#[test]
fn a_message_that_does_not_parse_is_named_and_shows_its_key() {
    let dir = moved();
    let root = dir.path();
    replace(root, "messages/en.json", "\"Add\"", "\"Add {broken\"");
    let out = passes(root, &["i18n", "generate"]);
    assert!(
        out.contains("messages/en.json:10 `Cart.add` cannot be read, so its key is shown"),
        "{out}"
    );
    assert!(read(root, "src/i18n/generated/messages/en.ts").contains("Add {broken"));
}

#[test]
fn translated_addresses_and_domains_reach_the_written_settings() {
    let dir = moved();
    let root = dir.path();
    let config = read(root, "rasp.toml");
    write(
        root,
        "rasp.toml",
        &format!(
            "{config}\n[i18n.generate.pathnames]\n\"/about\" = {{ de = \"/ueber\" }}\n\n[[i18n.generate.domains]]\ndomain = \"example.de\"\ndefault-locale = \"de\"\nlocales = [\"de\"]\nprefix = \"never\"\n"
        ),
    );
    drop(passes(root, &["i18n", "generate"]));
    let settings = read(root, "src/i18n/generated/settings.ts");
    for part in [
        "export const pathnames = { \"/about\": { de: \"/ueber\" } } as const;",
        "domain: \"example.de\"",
        "defaultLocale: \"de\"",
        "prefix: \"never\"",
        "export const isRouted: boolean = true;",
    ] {
        assert!(settings.contains(part), "{part} is not in {settings}");
    }
    replace(root, "rasp.toml", "\"/ueber\"", "\"ueber\"");
    let (code, out) = rasp(root, &["i18n", "generate"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("has ueber, and a path starts with /"), "{out}");
}

#[test]
fn own_handlers_are_read_from_the_named_module() {
    let app = moved();
    let root = app.path();
    assert!(read(root, "src/i18n/generated/handlers.ts").contains("handlers: Handlers = {};"));
    replace(
        root,
        "rasp.toml",
        "[i18n.generate]\n",
        "[i18n.generate]\nhandlers = \"src/i18n/errors.ts\"\n",
    );
    let (code, out) = rasp(root, &["i18n", "generate"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("names src/i18n/errors.ts, which does not exist"),
        "{out}"
    );
    write(
        root,
        "src/i18n/errors.ts",
        "export const onError = () => {};\n",
    );
    drop(passes(root, &["i18n", "generate"]));
    let handlers = read(root, "src/i18n/generated/handlers.ts");
    assert!(
        handlers.contains("import * as own from \"../errors\";"),
        "{handlers}"
    );
    assert!(
        handlers.contains("export const handlers: Handlers = own;"),
        "{handlers}"
    );
}

#[test]
fn plain_javascript_files_with_jsx_are_read() {
    let app = moved();
    let root = app.path();
    let folder = root.join("src/components");
    std::fs::rename(folder.join("menu.tsx"), folder.join("menu.js")).unwrap();
    write(
        root,
        "src/components/menu.js",
        "\"use client\";\n\nimport { useTranslations } from \"#i18n\";\n\nexport function Menu() {\n  const t = useTranslations(\"Nav\");\n  return <p title={t(\"home\")}>{t(\"nothing\")}</p>;\n}\n",
    );
    drop(passes(root, &["i18n", "generate"]));
    let sent = read(root, "src/i18n/generated/client-texts.ts");
    assert!(
        sent.contains("Nav.home") && !sent.contains("Nav.cart"),
        "{sent}"
    );
    let (code, out) = rasp(root, &["i18n", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("`Nav.nothing` is used here but not defined"),
        "{out}"
    );
}

#[test]
fn only_the_types_that_the_texts_need_are_imported() {
    let app = moved();
    let root = app.path();
    for locale in ["en", "de"] {
        let path = format!("messages/{locale}.json");
        write(
            root,
            &path,
            "{ \"Nav\": { \"home\": \"Home of {name}\" } }\n",
        );
    }
    let (_, out) = rasp(root, &["i18n", "generate"]);
    let types = read(root, "src/i18n/generated/texts.ts");
    assert!(
        types.contains("import type { Text } from \"./keys\";"),
        "{out}{types}"
    );
}

#[test]
fn a_static_export_gets_no_proxy() {
    let app = moved();
    let root = app.path();
    std::fs::remove_file(root.join("src/proxy.ts")).unwrap();
    replace(
        root,
        "next.config.ts",
        "NextConfig = {}",
        "NextConfig = { output: \"export\" as const }",
    );
    drop(passes(root, &["i18n", "generate"]));
    assert!(!root.join("src/proxy.ts").exists());
    replace(root, "next.config.ts", "\"export\"", "\"standalone\"");
    drop(passes(root, &["i18n", "generate"]));
    assert!(root.join("src/proxy.ts").exists());
}

#[test]
fn a_number_in_place_of_a_text_is_named_and_shows_its_key() {
    let app = moved();
    let root = app.path();
    replace(root, "messages/en.json", "\"Add\"", "5");
    let out = passes(root, &["i18n", "generate"]);
    assert!(
        out.contains("`Cart.add` cannot be read, so its key is shown: 5 is not a text in quotes"),
        "{out}"
    );
    let sent = read(root, "src/i18n/generated/messages/en.ts");
    assert!(
        sent.contains("\"Cart.add\": [[\"\", \"source\"]]"),
        "{sent}"
    );
}

#[test]
fn components_in_a_folder_named_build_send_their_texts() {
    let dir = moved();
    let root = dir.path();
    let before = read(root, "src/i18n/generated/client-texts.ts");
    let folder = root.join("src/components/build");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::rename(
        root.join("src/components/counter.tsx"),
        folder.join("counter.tsx"),
    )
    .unwrap();
    replace(
        root,
        "src/app/[locale]/cart/page.tsx",
        "@/components/counter",
        "@/components/build/counter",
    );
    drop(passes(root, &["i18n", "generate"]));
    assert_eq!(read(root, "src/i18n/generated/client-texts.ts"), before);
}

#[test]
fn an_unknown_language_is_a_404_only_when_the_settings_say_so() {
    let app = moved();
    let settings = "src/i18n/generated/settings.ts";
    let before = read(app.path(), settings);
    assert!(before.contains("refusesUnknown: boolean = false"));
    replace(
        app.path(),
        "rasp.toml",
        "[i18n.generate]\n",
        "[i18n.generate]\nunknown-locale = \"not-found\"\n",
    );
    drop(passes(app.path(), &["i18n", "generate"]));
    let line = "refusesUnknown: boolean = ";
    let on = before.replace(&format!("{line}false"), &format!("{line}true"));
    assert_eq!(read(app.path(), settings), on);
    write(
        app.path(),
        "rasp.toml",
        "[i18n]\nsource = \"en\"\n\n[i18n.generate]\nunknown-locale = \"other\"\n",
    );
    let (code, out) = rasp(app.path(), &["i18n", "generate"]);
    assert_ne!(code, 0, "{out}");
}
