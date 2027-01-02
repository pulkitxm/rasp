use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("CI", "1")
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn code(dir: &Path, args: &[&str], expected: i32) -> String {
    let out = rasp(dir, args);
    assert_eq!(
        out.status.code(),
        Some(expected),
        "rasp {args:?}: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    text(&out.stdout)
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    dir
}

fn diagnostics(dir: &Path, extra: &[&str], expected: i32) -> Vec<(String, String, usize, String)> {
    let mut args = vec!["i18n", "check", "--format", "json"];
    args.extend_from_slice(extra);
    let out = code(dir, &args, expected);
    let value: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["rule"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches("i18n/")
                    .to_owned(),
                d["path"].as_str().unwrap().to_owned(),
                usize::try_from(d["line"].as_u64().unwrap()).unwrap(),
                d["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn has(found: &[(String, String, usize, String)], rule: &str, path: &str, needle: &str) -> bool {
    found
        .iter()
        .any(|(r, p, _, m)| r == rule && p == path && m.contains(needle))
}

fn next_intl(dir: &Path) {
    write(
        dir,
        "package.json",
        r#"{"dependencies":{"next-intl":"4.0.0"}}"#,
    );
    write(
        dir,
        "messages/en.json",
        r#"{
  "Home": {
    "title": "Welcome {name}",
    "items": "{count, plural, one {# item} other {# items}}",
    "gender": "{g, select, male {He} female {She} other {They}}",
    "rich": "Read the <link>docs</link>",
    "ok": "OK",
    "unused": "Never used"
  },
  "Nav": { "home": "Home" }
}
"#,
    );
    write(
        dir,
        "messages/fr.json",
        r#"{
  "Home": {
    "title": "Bienvenue {nom}",
    "items": "{count, plural, one {# article} other {# articles}}",
    "gender": "{g, select, male {Il} other {Iels}}",
    "rich": "Lire la <link>doc",
    "ok": "OK",
    "unused": "",
    "stale": "Old"
  },
  "Nav": { "home": "Accueil" }
}
"#,
    );
    write(
        dir,
        "messages/ru.json",
        r#"{
  "Home": {
    "title": "Добро пожаловать {name}",
    "items": "{count, plural, one {# товар} other {# товаров}}",
    "gender": "{g, select, male {Он} female {Она} other {Они}}",
    "rich": "Читать <link>доки</link>",
    "ok": "OK",
    "unused": "Никогда"
  },
  "Nav": { "home": "Home", "home": "Главная" }
}
"#,
    );
    write(
        dir,
        "src/app/page.tsx",
        "import { useTranslations } from 'next-intl';\nexport default function Page() {\n  const t = useTranslations('Home');\n  return <div>{t('title', { name: 'x' })}{t('items', { count: 1 })}{t('gender', { g: 'male' })}{t.rich('rich')}{t('ok')}{t('missing.key')}</div>;\n}\n",
    );
    write(
        dir,
        "src/components/Nav.tsx",
        "export function Nav() { const t = useTranslations('Nav'); return <a>{t('home')}</a>; }\n",
    );
}

#[test]
fn next_intl_layout_reports_every_kind_of_problem() {
    let dir = project();
    next_intl(dir.path());
    let found = diagnostics(dir.path(), &[], 1);
    let fr = "messages/fr.json";
    let ru = "messages/ru.json";
    assert!(
        has(&found, "placeholder-mismatch", fr, "missing `{name}`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "placeholder-mismatch", fr, "unexpected `{nom}`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "select-mismatch", fr, "missing `female`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "markup-mismatch", fr, "missing `</link>`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "plural-forms", fr, "`many` required by fr"),
        "{found:#?}"
    );
    assert!(has(&found, "empty-value", fr, "Home.unused"), "{found:#?}");
    assert!(has(&found, "extra-key", fr, "Home.stale"), "{found:#?}");
    assert!(
        has(&found, "plural-forms", ru, "`few`, `many` required by ru"),
        "{found:#?}"
    );
    assert!(has(&found, "duplicate-key", ru, "Nav.home"), "{found:#?}");
    assert!(
        !found
            .iter()
            .any(|(r, _, _, m)| r == "untranslated" && m.contains("Home.ok")),
        "OK is allowed: {found:#?}"
    );
    assert!(
        has(
            &found,
            "undefined-key",
            "src/app/page.tsx",
            "Home.missing.key"
        ),
        "{found:#?}"
    );
    assert!(
        has(&found, "unused-key", "messages/en.json", "Home.unused"),
        "{found:#?}"
    );
    assert!(
        !found
            .iter()
            .any(|(r, _, _, m)| r == "unused-key" && m.contains("Nav.home")),
        "{found:#?}"
    );
    let line = found
        .iter()
        .find(|(r, p, _, _)| r == "extra-key" && p == fr)
        .unwrap()
        .2;
    assert_eq!(line, 9, "extra key line");
}

#[test]
fn pretty_output_has_completion_and_config_tunes_rules() {
    let dir = project();
    next_intl(dir.path());
    let out = code(dir.path(), &["i18n", "check"], 1);
    assert!(
        out.contains("messages/{locale}.json (next-intl)  source en"),
        "{out}"
    );
    assert!(out.contains("fr"), "{out}");
    write(
        dir.path(),
        "rasp.toml",
        "[i18n]\nallow-untranslated = [\"Home\"]\nkey-style = \"camelCase\"\n[i18n.rules]\nplaceholder-mismatch = \"off\"\nunused-key = \"error\"\n[i18n.usage]\nignore-unused = [\"Home.unused\"]\n",
    );
    let found = diagnostics(dir.path(), &[], 1);
    assert!(
        !found.iter().any(|(r, _, _, _)| r == "placeholder-mismatch"),
        "{found:#?}"
    );
    assert!(
        has(&found, "key-naming", "messages/en.json", "`Home`"),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|(r, _, _, _)| r == "unused-key"),
        "{found:#?}"
    );
    let sarif = code(dir.path(), &["i18n", "check", "--format", "sarif"], 1);
    assert!(
        sarif.contains("A translation's HTML or rich-text tags differ"),
        "{sarif}"
    );
    let github = code(
        dir.path(),
        &["i18n", "check", "--format", "github", "--locale", "ru"],
        1,
    );
    assert!(github.contains("::error file=messages/ru.json"), "{github}");
    assert!(!github.contains("messages/fr.json"), "{github}");
}

#[test]
fn check_writes_junit_and_gitlab_reports() {
    let dir = project();
    let d = dir.path();
    next_intl(d);
    let junit = code(d, &["i18n", "check", "--format", "junit"], 1);
    assert!(junit.starts_with("<?xml"), "{junit}");
    assert!(junit.contains("<failure"), "{junit}");
    assert!(junit.contains("file=\"messages/ru.json\""), "{junit}");
    let gitlab: Value =
        serde_json::from_str(&code(d, &["i18n", "check", "--format", "gitlab"], 1)).unwrap();
    let issues = gitlab.as_array().unwrap();
    assert!(!issues.is_empty(), "{gitlab}");
    for issue in issues {
        assert!(issue["check_name"].is_string(), "{issue}");
        assert!(issue["fingerprint"].is_string(), "{issue}");
        assert!(issue["location"]["path"].is_string(), "{issue}");
        assert!(issue["location"]["lines"]["begin"].is_u64(), "{issue}");
    }
    assert!(
        issues
            .iter()
            .any(|issue| issue["location"]["path"] == "messages/ru.json"),
        "{gitlab}"
    );
}

#[test]
fn unknown_rules_and_locales_fail_and_counts_match() {
    let dir = project();
    let d = dir.path();
    next_intl(d);
    let out = code(d, &["i18n", "check"], 1);
    let summary = out.lines().find(|l| l.starts_with('✗')).unwrap();
    let in_files: usize = summary
        .rsplit(" in ")
        .next()
        .and_then(|tail| tail.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap();
    let checked: usize = out
        .lines()
        .find_map(|l| l.strip_prefix("Checked "))
        .and_then(|tail| tail.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap();
    assert!(in_files <= checked, "{out}");

    let out = rasp(d, &["i18n", "check", "--locale", "xx"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("unknown locale xx; found "), "{stderr}");
    assert!(stderr.contains("fr"), "{stderr}");

    write(d, "rasp.toml", "[i18n.rules]\nundefined-keys = \"error\"\n");
    let out = rasp(d, &["i18n", "check"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains(
            "unknown rule `undefined-keys` in [i18n.rules] (did you mean `undefined-key`?)"
        ),
        "{stderr}"
    );
}

#[test]
fn i18next_namespaces_plural_suffixes_and_missing_files() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "package.json",
        r#"{"dependencies":{"react-i18next":"15.0.0","i18next":"24.0.0"}}"#,
    );
    write(
        d,
        "public/locales/en/common.json",
        r#"{"cart":{"items_one":"{{count}} item","items_other":"{{count}} items"},"hi":"Hello {{name}}","nested":"$t(hi)"}"#,
    );
    write(d, "public/locales/en/admin.json", r#"{"title":"Admin"}"#);
    write(
        d,
        "public/locales/ru/common.json",
        r#"{"cart":{"items_one":"{{count}} товар","items_other":"{{count}} товаров"},"hi":"Привет {{ name }}","nested":"$t(hi)"}"#,
    );
    write(d, "public/locales/ru/admin.json", r#"{"title":"Админ"}"#);
    write(
        d,
        "public/locales/ja/common.json",
        r#"{"cart":{"items_one":"x","items_other":"{{count}} 個"},"hi":"こんにちは {{name}}","nested":"$t(hi)"}"#,
    );
    let found = diagnostics(d, &["--no-usage"], 1);
    assert!(
        has(
            &found,
            "missing-key",
            "public/locales/ru/common.json",
            "cart.items_few"
        ),
        "{found:#?}"
    );
    assert!(
        has(
            &found,
            "missing-key",
            "public/locales/ru/common.json",
            "cart.items_many"
        ),
        "{found:#?}"
    );
    assert!(
        has(
            &found,
            "plural-forms",
            "public/locales/ja/common.json",
            "`cart.items_one` is not a plural category of ja"
        ),
        "{found:#?}"
    );
    assert!(
        has(
            &found,
            "missing-file",
            "public/locales/ja/admin.json",
            "namespace `admin`"
        ),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|(r, _, _, _)| r == "placeholder-mismatch"),
        "{found:#?}"
    );
}

#[test]
fn gettext_po_with_template_and_lingui() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "package.json",
        r#"{"dependencies":{"@lingui/core":"5.0.0"}}"#,
    );
    write(
        d,
        "src/locales/en/messages.po",
        "msgid \"\"\nmsgstr \"\"\n\"Language: en\\n\"\n\nmsgid \"Hello {name}\"\nmsgstr \"Hello {name}\"\n\nmsgid \"Bye\"\nmsgstr \"Bye\"\n",
    );
    write(
        d,
        "src/locales/pl/messages.po",
        "msgid \"\"\nmsgstr \"\"\n\"Language: pl\\n\"\n\"Plural-Forms: nplurals=3; plural=(n==1 ? 0 : 1);\\n\"\n\n#, fuzzy\nmsgid \"Hello {name}\"\nmsgstr \"Cześć {imie}\"\n",
    );
    let found = diagnostics(d, &["--no-usage"], 1);
    assert!(
        has(
            &found,
            "placeholder-mismatch",
            "src/locales/pl/messages.po",
            "missing `{name}`"
        ),
        "{found:#?}"
    );
    assert!(
        has(
            &found,
            "fuzzy",
            "src/locales/pl/messages.po",
            "Hello {name}"
        ),
        "{found:#?}"
    );
    assert!(
        has(&found, "missing-key", "src/locales/pl/messages.po", "`Bye`"),
        "{found:#?}"
    );
    let gettext = project();
    let g = gettext.path();
    write(
        g,
        "po/app.pot",
        "msgid \"\"\nmsgstr \"\"\n\nmsgid \"%d file\"\nmsgid_plural \"%d files\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n\nmsgid \"Open\"\nmsgstr \"\"\n",
    );
    write(
        g,
        "po/de.po",
        "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n\nmsgid \"%d file\"\nmsgid_plural \"%d files\"\nmsgstr[0] \"%d Datei\"\nmsgstr[1] \"%d Dateien\"\n\nmsgid \"Open\"\nmsgstr \"\"\n",
    );
    write(
        g,
        "po/ru.po",
        "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=3;\\n\"\n\nmsgid \"%d file\"\nmsgid_plural \"%d files\"\nmsgstr[0] \"%d файл\"\nmsgstr[1] \"%d файла\"\n\nmsgid \"Open\"\nmsgstr \"Открыть\"\n",
    );
    let found = diagnostics(g, &["--no-usage"], 1);
    assert!(
        has(&found, "empty-value", "po/de.po", "`Open`"),
        "{found:#?}"
    );
    assert!(
        has(
            &found,
            "plural-forms",
            "po/ru.po",
            "has 2 plural forms, ru needs 3"
        ),
        "{found:#?}"
    );
    assert!(
        !found
            .iter()
            .any(|(r, p, _, _)| r == "plural-forms" && p == "po/de.po"),
        "{found:#?}"
    );
}

#[test]
fn flutter_arb_android_and_rails_layouts() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "pubspec.yaml",
        "dependencies:\n  flutter_localizations:\n    sdk: flutter\n",
    );
    write(
        d,
        "l10n.yaml",
        "arb-dir: lib/l10n\ntemplate-arb-file: app_en.arb\n",
    );
    write(
        d,
        "lib/l10n/app_en.arb",
        r#"{"@@locale":"en","hello":"Hello {name}","@hello":{"placeholders":{"name":{}}},"count":"{n, plural, =0{none} one{one} other{{n} many}}"}"#,
    );
    write(
        d,
        "lib/l10n/app_es.arb",
        r#"{"@@locale":"es","hello":"Hola","count":"{n, plural, =0{nada} one{uno} many{{n} muchos} other{{n} cosas}}"}"#,
    );
    write(
        d,
        "lib/main.dart",
        "Text(AppLocalizations.of(context)!.hello); Text(AppLocalizations.of(context)!.count(1)); l10n.nope;",
    );
    let found = diagnostics(d, &[], 1);
    assert!(
        has(
            &found,
            "placeholder-mismatch",
            "lib/l10n/app_es.arb",
            "missing `{name}`"
        ),
        "{found:#?}"
    );
    assert!(
        !found
            .iter()
            .any(|(r, p, _, _)| r == "plural-forms" && p.ends_with("app_es.arb")),
        "{found:#?}"
    );
    assert!(
        has(&found, "undefined-key", "lib/main.dart", "`nope`"),
        "{found:#?}"
    );

    let android = project();
    let a = android.path();
    write(
        a,
        "app/src/main/res/values/strings.xml",
        "<resources>\n    <string name=\"app_name\">Notes</string>\n    <string name=\"greet\">Hi %1$s, you have %2$d notes</string>\n    <plurals name=\"notes\"><item quantity=\"one\">%d note</item><item quantity=\"other\">%d notes</item></plurals>\n</resources>\n",
    );
    write(
        a,
        "app/src/main/res/values-pl/strings.xml",
        "<resources>\n    <string name=\"app_name\">Notatki</string>\n    <string name=\"greet\">Cześć %1$s, masz notatki</string>\n    <plurals name=\"notes\"><item quantity=\"one\">%d notatka</item><item quantity=\"other\">%d notatek</item></plurals>\n</resources>\n",
    );
    write(
        a,
        "app/src/main/res/values/colors.xml",
        "<resources><color name=\"x\">#fff</color></resources>",
    );
    let found = diagnostics(a, &["--no-usage"], 1);
    let pl = "app/src/main/res/values-pl/strings.xml";
    assert!(
        has(&found, "placeholder-mismatch", pl, "missing `%2$d`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "plural-forms", pl, "`few`, `many` required by pl"),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|(_, p, _, _)| p.contains("colors")),
        "{found:#?}"
    );

    let rails = project();
    let r = rails.path();
    write(r, "Gemfile", "gem \"rails\"\n");
    write(
        r,
        "config/locales/en.yml",
        "en:\n  users:\n    index:\n      title: \"Users\"\n  hello: \"Hello %{name}\"\n",
    );
    write(
        r,
        "config/locales/de.yml",
        "de:\n  users:\n    index:\n      title: \"Benutzer\"\n  hello: \"Hallo\"\n",
    );
    write(
        r,
        "app/views/users/index.html.erb",
        "<h1><%= t('.title') %></h1><%= t('hello', name: 'x') %>",
    );
    let found = diagnostics(r, &[], 1);
    assert!(
        has(
            &found,
            "placeholder-mismatch",
            "config/locales/de.yml",
            "missing `{name}`"
        ),
        "{found:#?}"
    );
    assert!(
        !found
            .iter()
            .any(|(r, _, _, _)| r == "unused-key" || r == "undefined-key"),
        "{found:#?}"
    );
    let line = found
        .iter()
        .find(|(r, _, _, _)| r == "placeholder-mismatch")
        .unwrap()
        .2;
    assert_eq!(line, 5, "yaml line");
}

#[test]
fn apple_and_xliff_formats() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "App/en.lproj/Localizable.strings",
        "\"welcome\" = \"Welcome, %@!\";\n\"bye\" = \"Bye\";\n",
    );
    write(
        d,
        "App/fr.lproj/Localizable.strings",
        "/* greeting */\n\"welcome\" = \"Bienvenue !\";\n",
    );
    write(
        d,
        "App/Strings.xcstrings",
        r#"{"sourceLanguage":"en","strings":{"Hello %@":{"localizations":{"de":{"stringUnit":{"state":"translated","value":"Hallo"}}}},"Done":{"localizations":{"de":{"stringUnit":{"state":"needs_review","value":"Fertig"}}}},"skip":{"shouldTranslate":false}},"version":"1.0"}"#,
    );
    write(
        d,
        "locale/messages.xlf",
        "<xliff version=\"1.2\"><file source-language=\"en\"><body><trans-unit id=\"a\"><source>Save <b>now</b></source></trans-unit><trans-unit id=\"b\"><source>Cancel</source></trans-unit></body></file></xliff>",
    );
    write(
        d,
        "locale/messages.de.xlf",
        "<xliff version=\"1.2\"><file source-language=\"en\" target-language=\"de\"><body><trans-unit id=\"a\"><source>Save <b>now</b></source><target>Jetzt speichern</target></trans-unit><trans-unit id=\"b\"><source>Cancel</source><target state=\"new\">Abbrechen</target></trans-unit></body></file></xliff>",
    );
    let found = diagnostics(d, &["--no-usage"], 1);
    let fr = "App/fr.lproj/Localizable.strings";
    assert!(
        has(&found, "placeholder-mismatch", fr, "missing `%1$@`"),
        "{found:#?}"
    );
    assert!(has(&found, "missing-key", fr, "`bye`"), "{found:#?}");
    assert!(
        has(
            &found,
            "placeholder-mismatch",
            "App/Strings.xcstrings",
            "`Hello %@`"
        ),
        "{found:#?}"
    );
    assert!(
        has(&found, "fuzzy", "App/Strings.xcstrings", "`Done`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "markup-mismatch", "locale/messages.de.xlf", "`<b>`"),
        "{found:#?}"
    );
    assert!(
        has(&found, "fuzzy", "locale/messages.de.xlf", "`b`"),
        "{found:#?}"
    );
}

#[test]
fn clean_project_passes_and_parse_errors_fail() {
    let dir = project();
    let d = dir.path();
    write(d, "locales/en.json", "{\"a\": \"Hello\"}");
    write(d, "locales/de.json", "{\"a\": \"Hallo\"}");
    let out = code(d, &["i18n", "check"], 0);
    assert!(out.contains("no problems"), "{out}");
    assert!(out.contains("100.0%"), "{out}");
    write(d, "locales/de.json", "{\"a\": \"Hallo\",}");
    let found = diagnostics(d, &[], 1);
    assert!(
        has(&found, "parse-error", "locales/de.json", ""),
        "{found:#?}"
    );
    let empty = project();
    let out = code(empty.path(), &["i18n", "check"], 0);
    assert!(out.contains("no locale files found"), "{out}");
}

#[test]
fn extract_rewrites_components_and_adds_keys() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "messages/en.json",
        "{\n  \"common\": {\n    \"save\": \"Save\"\n  }\n}\n",
    );
    write(
        d,
        "messages/de.json",
        "{\n  \"common\": {\n    \"save\": \"Speichern\"\n  }\n}\n",
    );
    write(
        d,
        "src/components/LoginForm.tsx",
        "export function LoginForm({ user }) {\n  return (\n    <form>\n      <h1>Welcome back, {user.name}!</h1>\n      <input placeholder=\"Email address\" />\n      <button>Save</button>\n      <code>npm i</code>\n    </form>\n  );\n}\n",
    );
    write(
        d,
        "src/components/Card.vue",
        "<template>\n  <div>\n    <p>Hello there</p>\n    <img alt=\"Company logo\" src=\"x.png\">\n  </div>\n</template>\n",
    );
    let out = code(d, &["i18n", "extract", "--check"], 1);
    assert!(
        out.contains("\"Welcome back, {name}!\"  -> loginForm.welcomeBack"),
        "{out}"
    );
    assert!(out.contains("-> common.save (existing key)"), "{out}");
    let report: Value = serde_json::from_str(&code(d, &["i18n", "extract", "--json"], 0)).unwrap();
    assert_eq!(report["findings"].as_array().unwrap().len(), 5, "{report}");
    drop(code(d, &["i18n", "extract", "--write"], 0));
    let tsx = read(d, "src/components/LoginForm.tsx");
    assert!(
        tsx.contains("<h1>{t(\"loginForm.welcomeBack\", { name: user.name })}</h1>"),
        "{tsx}"
    );
    assert!(
        tsx.contains("placeholder={t(\"loginForm.emailAddress\")}"),
        "{tsx}"
    );
    assert!(
        tsx.contains("<button>{t(\"common.save\")}</button>"),
        "{tsx}"
    );
    assert!(tsx.contains("<code>npm i</code>"), "{tsx}");
    let vue = read(d, "src/components/Card.vue");
    assert!(vue.contains("<p>{{ $t('card.helloThere') }}</p>"), "{vue}");
    assert!(vue.contains(":alt=\"$t('card.companyLogo')\""), "{vue}");
    let en: Value = serde_json::from_str(&read(d, "messages/en.json")).unwrap();
    assert_eq!(
        en["loginForm"]["welcomeBack"], "Welcome back, {name}!",
        "{en}"
    );
    assert_eq!(en["card"]["helloThere"], "Hello there", "{en}");
    let out = code(d, &["i18n", "extract", "--check"], 0);
    assert!(out.contains("no hardcoded strings"), "{out}");
    let found = diagnostics(d, &[], 1);
    assert!(
        has(
            &found,
            "missing-key",
            "messages/de.json",
            "loginForm.welcomeBack"
        ),
        "{found:#?}"
    );
}

#[test]
fn extract_writes_keys_relative_to_the_bound_namespace() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "messages/en.json",
        "{\n  \"common\": {\n    \"save\": \"Save\"\n  }\n}\n",
    );
    write(d, "messages/de.json", "{}\n");
    write(
        d,
        "src/components/Checkout.tsx",
        "export function CartButton() {\n  const t = useTranslations(\"cart\");\n  return <button title=\"Pay now\">Save</button>;\n}\n\nexport async function Summary() {\n  const t = await getTranslations({ namespace: \"checkout.summary\" });\n  return <p>Order total</p>;\n}\n\nexport function Footer() {\n  return <span>Save</span>;\n}\n\nexport function Plans({ id }) {\n  const t = useTranslations(`plans.${id}`);\n  return <h2>Choose a plan</h2>;\n}\n",
    );
    write(
        d,
        "src/components/Profile.jsx",
        "export function Profile() {\n  const { t } = useTranslation(\"profile\");\n  return <h1>Edit profile</h1>;\n}\n\nexport function CartTotal() {\n  const t = useTranslations(\"cart\");\n  return <button>Save</button>;\n}\n",
    );
    let out = code(d, &["i18n", "extract", "--write"], 0);
    assert!(
        out.contains("Checkout.tsx:17: t is bound to a namespace built at runtime"),
        "{out}"
    );
    let tsx = read(d, "src/components/Checkout.tsx");
    for expected in [
        "<button title={t(\"payNow\")}>{t(\"save\")}</button>",
        "<p>{t(\"orderTotal\")}</p>",
        "<span>{t(\"common.save\")}</span>",
        "<h2>Choose a plan</h2>",
    ] {
        assert!(tsx.contains(expected), "{expected}\n{tsx}");
    }
    let jsx = read(d, "src/components/Profile.jsx");
    assert!(jsx.contains("<h1>{t(\"editProfile\")}</h1>"), "{jsx}");
    assert!(jsx.contains("<button>{t(\"save\")}</button>"), "{jsx}");
    let en: Value = serde_json::from_str(&read(d, "messages/en.json")).unwrap();
    assert_eq!(en["cart"]["payNow"], "Pay now", "{en}");
    assert_eq!(en["cart"]["save"], "Save", "{en}");
    assert_eq!(
        en["checkout"]["summary"]["orderTotal"], "Order total",
        "{en}"
    );
    assert_eq!(en["profile"]["editProfile"], "Edit profile", "{en}");
    assert_eq!(en["common"]["save"], "Save", "{en}");
    let found = diagnostics(d, &["--locale", "en"], 0);
    assert!(
        found.iter().all(|(rule, ..)| rule != "undefined-key"),
        "{found:#?}"
    );
}

#[test]
fn split_all_locales_only_touches_the_same_namespace() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "locales/en/app.json",
        "{\"nav\":{\"home\":\"Home\"},\"footer\":{\"about\":\"About\"}}",
    );
    write(
        d,
        "locales/en/auth.json",
        "{\"login\":{\"title\":\"Log in\"}}",
    );
    write(
        d,
        "locales/fr/app.json",
        "{\"nav\":{\"home\":\"Accueil\"},\"footer\":{\"about\":\"A propos\"}}",
    );
    write(
        d,
        "locales/fr/auth.json",
        "{\"login\":{\"title\":\"Connexion\"}}",
    );
    let out = code(
        d,
        &["i18n", "split", "locales/en/app.json", "--all-locales"],
        0,
    );
    assert!(out.contains("locales/fr/app/nav.json"), "{out}");
    assert!(!out.contains("auth/"), "{out}");
    assert!(
        !d.join("locales/en/auth").exists() && !d.join("locales/fr/auth").exists(),
        "{out}"
    );
    let nav: Value = serde_json::from_str(&read(d, "locales/fr/app/nav.json")).unwrap();
    assert_eq!(nav, serde_json::json!({ "home": "Accueil" }), "{nav}");
}

#[test]
fn split_by_prefix_and_route_then_merge_back() {
    let dir = project();
    let d = dir.path();
    let original = "{\n  \"home\": {\n    \"title\": \"Home\",\n    \"hero\": { \"cta\": \"Start\" }\n  },\n  \"auth\": { \"login\": \"Log in\" },\n  \"ok\": \"OK\"\n}\n";
    write(d, "messages/en.json", original);
    write(
        d,
        "messages/de.json",
        "{\"home\":{\"title\":\"Start\",\"hero\":{\"cta\":\"Los\"}},\"auth\":{\"login\":\"Anmelden\"},\"ok\":\"OK\"}",
    );
    let out = code(
        d,
        &["i18n", "split", "messages/en.json", "--all-locales"],
        0,
    );
    assert!(out.contains("messages/en/home.json"), "{out}");
    let home: Value = serde_json::from_str(&read(d, "messages/en/home.json")).unwrap();
    assert_eq!(
        home,
        serde_json::json!({ "title": "Home", "hero": { "cta": "Start" } }),
        "{home}"
    );
    let auth: Value = serde_json::from_str(&read(d, "messages/de/auth.json")).unwrap();
    assert_eq!(auth, serde_json::json!({ "login": "Anmelden" }), "{auth}");
    drop(code(
        d,
        &["i18n", "merge", "messages/en", "--out", "merged.json"],
        0,
    ));
    let merged: Value = serde_json::from_str(&read(d, "merged.json")).unwrap();
    let before: Value = serde_json::from_str(original).unwrap();
    assert_eq!(merged, before, "round trip");

    write(
        d,
        "src/app/(shop)/cart/page.tsx",
        "const t = useTranslations(); t('home.title'); t('auth.login');",
    );
    write(d, "src/app/login/page.tsx", "t('auth.login')");
    write(d, "src/app/page.tsx", "t('home.hero.cta')");
    drop(code(
        d,
        &[
            "i18n",
            "split",
            "messages/en.json",
            "--by",
            "route",
            "--out",
            "routes",
        ],
        0,
    ));
    let cart: Value = serde_json::from_str(&read(d, "routes/cart.json")).unwrap();
    assert_eq!(
        cart,
        serde_json::json!({ "home": { "title": "Home" } }),
        "{cart}"
    );
    let index: Value = serde_json::from_str(&read(d, "routes/index.json")).unwrap();
    assert_eq!(
        index,
        serde_json::json!({ "home": { "hero": { "cta": "Start" } } }),
        "{index}"
    );
    let common: Value = serde_json::from_str(&read(d, "routes/common.json")).unwrap();
    assert_eq!(
        common,
        serde_json::json!({ "auth": { "login": "Log in" }, "ok": "OK" }),
        "{common}"
    );
    drop(code(
        d,
        &[
            "i18n",
            "merge",
            "routes",
            "--keep-prefix",
            "--out",
            "back.json",
        ],
        0,
    ));
    let back: Value = serde_json::from_str(&read(d, "back.json")).unwrap();
    assert_eq!(back, before, "route round trip");
}

fn translate_project(d: &Path) {
    write(
        d,
        "messages/en.json",
        "{\n  \"greet\": \"Hello {name}\",\n  \"items\": \"{n, plural, one {# item} other {# items}}\",\n  \"save\": \"Save <b>now</b>\"\n}\n",
    );
    write(
        d,
        "messages/fr.json",
        "{\n  \"greet\": \"Bonjour {name}\"\n}\n",
    );
    write(
        d,
        "rasp.toml",
        "[i18n.translate]\nglossary = { \"Save\" = \"Enregistrer\" }\ninstructions = \"Use informal tone.\"\n",
    );
}

#[test]
fn translate_prompt_and_validated_apply() {
    let dir = project();
    let d = dir.path();
    translate_project(d);
    let prompt = code(d, &["i18n", "translate", "--print-prompt"], 0);
    assert!(prompt.contains("\"items\""), "{prompt}");
    assert!(prompt.contains("- fr: one, many, other"), "{prompt}");
    assert!(prompt.contains("- Save: Enregistrer"), "{prompt}");
    assert!(prompt.contains("Use informal tone."), "{prompt}");
    assert!(!prompt.contains("\"greet\""), "{prompt}");
    let out = code(d, &["i18n", "translate", "--yes"], 2);
    assert!(out.is_empty(), "{out}");
    write(
        d,
        "reply.txt",
        "Sure!\n```json\n{\"fr\": {\"items\": \"{n, plural, one {# article} other {# articles}}\", \"save\": \"Enregistrer <b>vite</b>\"}}\n```\n",
    );
    let out = code(d, &["i18n", "translate", "--apply", "reply.txt"], 1);
    assert!(out.contains("rejected fr items"), "{out}");
    assert!(out.contains("✗ wrote 1 translation in 1 file"), "{out}");
    let fr: Value = serde_json::from_str(&read(d, "messages/fr.json")).unwrap();
    assert_eq!(fr["save"], "Enregistrer <b>vite</b>", "{fr}");
    assert!(fr.get("items").is_none(), "{fr}");
    write(
        d,
        "reply.json",
        "{\"fr\": {\"items\": \"{n, plural, one {# article} many {# d'articles} other {# articles}}\"}}",
    );
    let out = code(
        d,
        &["i18n", "translate", "--apply", "reply.json", "--json"],
        0,
    );
    let applied: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(applied["written"], 1, "{applied}");
    drop(code(d, &["i18n", "check"], 0));
    let out = code(d, &["i18n", "translate", "--yes"], 0);
    assert!(out.contains("nothing to translate"), "{out}");
    let broken = read(d, "messages/fr.json").replace("Enregistrer <b>vite</b>", "Enregistrer vite");
    write(d, "messages/fr.json", &broken);
    let prompt = code(d, &["i18n", "translate", "--print-prompt"], 0);
    assert!(prompt.contains("\"reason\": \"invalid\""), "{prompt}");
    assert!(
        prompt.contains("\"current\": \"Enregistrer vite\""),
        "{prompt}"
    );
    assert!(prompt.contains("missing `</b>`, `<b>`"), "{prompt}");
    write(
        d,
        "fix.json",
        "{\"fr\": {\"save\": \"Enregistrer <b>vite</b>\"}}",
    );
    drop(code(d, &["i18n", "translate", "--apply", "fix.json"], 0));
    drop(code(d, &["i18n", "check"], 0));
}

#[cfg(unix)]
#[test]
fn translate_runs_a_configured_agent() {
    let dir = project();
    let d = dir.path();
    translate_project(d);
    write(
        d,
        "agent.sh",
        "cat > prompt.txt\nprintf '%s\\n' 'Here you go:' '```json' '{\"fr\": {\"items\": \"{n, plural, one {# article} many {# articles} other {# articles}}\", \"save\": \"Enregistrer <b>vite</b>\"}}' '```'\n",
    );
    let config = read(d, "rasp.toml");
    write(
        d,
        "rasp.toml",
        &format!(
            "{config}agent = \"fake\"\n[i18n.translate.agents.fake]\ncommand = [\"sh\", \"agent.sh\"]\nstdin = true\n"
        ),
    );
    let out = code(d, &["i18n", "translate", "--yes"], 0);
    assert!(out.contains("asking fake for 2 keys"), "{out}");
    assert!(out.contains("wrote 2 translations in 1 file"), "{out}");
    assert!(
        read(d, "prompt.txt").contains("\"save\""),
        "prompt went to stdin"
    );
    drop(code(d, &["i18n", "check"], 0));
}

#[test]
fn mcp_exposes_i18n_tools() {
    let dir = project();
    let d = dir.path();
    translate_project(d);
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(d)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"i18n_check","arguments":{"usage":false}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"i18n_missing","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"i18n_apply","arguments":{"translations":{"fr":{"save":"Enregistrer <b>vite</b>","items":"{n, plural, one {#} many {#} other {#}}"}}}}}"#,
    ];
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let replies = requests.map(|request| -> Value {
        writeln!(stdin, "{request}").unwrap();
        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
    });
    drop(stdin);
    assert!(child.wait().unwrap().success(), "clean exit");
    let check = &replies[0]["result"]["structuredContent"];
    assert_eq!(check["errors"], 2, "{check}");
    let missing = &replies[1]["result"]["structuredContent"];
    assert_eq!(missing["total"], 2, "{missing}");
    assert_eq!(
        missing["plural_categories"]["fr"],
        serde_json::json!(["one", "many", "other"]),
        "{missing}"
    );
    let applied = &replies[2]["result"]["structuredContent"];
    assert_eq!(applied["written"], 2, "{applied}");
    drop(code(d, &["i18n", "check"], 0));
}

fn call_tool(dir: &Path, name: &str, arguments: &Value) -> Value {
    let request = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": arguments }
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    let mut reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    reply["result"].take()
}

#[test]
fn mcp_i18n_tools_refuse_what_they_cannot_use() {
    let dir = project();
    let d = dir.path();
    translate_project(d);
    let before = read(d, "messages/fr.json");
    for (name, arguments, word) in [
        ("i18n_missing", serde_json::json!({ "limit": 0 }), "limit"),
        ("i18n_missing", serde_json::json!({ "limit": -3 }), "limit"),
        ("i18n_missing", serde_json::json!({ "limit": "5" }), "limit"),
        (
            "i18n_missing",
            serde_json::json!({ "locales": ["xx"] }),
            "xx",
        ),
    ] {
        let result = call_tool(d, name, &arguments);
        assert_eq!(result["isError"], true, "{name} {arguments}: {result}");
        let told = result["content"][0]["text"].as_str().unwrap();
        assert!(told.contains(word), "{name} {arguments}: {told}");
    }
    let one = call_tool(d, "i18n_missing", &serde_json::json!({ "limit": 1 }));
    let items = one["structuredContent"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{one}");
    let translations = serde_json::json!({
        "fr": { "save": "Enregistrer <b>vite</b>", "nope": "Rien" },
        "xx": { "save": "x" }
    });
    let result = call_tool(
        d,
        "i18n_apply",
        &serde_json::json!({ "translations": translations, "dry_run": true }),
    );
    let applied = &result["structuredContent"];
    assert_eq!(applied["dry_run"], true, "{applied}");
    assert_eq!(applied["written"], 1, "{applied}");
    let mut rejected: Vec<_> = applied["rejected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["locale"].as_str().unwrap(),
                item["key"].as_str().unwrap(),
            )
        })
        .collect();
    rejected.sort_unstable();
    assert_eq!(rejected, [("fr", "nope"), ("xx", "save")], "{applied}");
    assert_eq!(read(d, "messages/fr.json"), before, "dry_run wrote");
}

fn positions(dir: &Path, rule: &str) -> Vec<(String, usize, usize, String)> {
    let out = code(dir, &["i18n", "check", "--format", "json"], 1);
    let value: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["rule"].as_str() == Some(&format!("i18n/{rule}")))
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                usize::try_from(d["line"].as_u64().unwrap()).unwrap(),
                usize::try_from(d["column"].as_u64().unwrap()).unwrap(),
                d["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn usage_scan_follows_the_syntax_tree() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "messages/en.json",
        r#"{
  "Home": { "title": "T", "sub": "S", "menu": { "a": "A", "b": "B" } },
  "Shop": { "cart": "C" },
  "auth": { "login": "L", "logout": "O" },
  "cart": { "empty": "E" },
  "app": { "hello": "H", "bye": "B" },
  "nav": { "vue": "V", "svelte": "S", "template": "T" },
  "rows": { "one": "R" },
  "stale": { "never": "N" },
  "plans": { "free": "F", "pro": "P" }
}
"#,
    );
    write(
        d,
        "src/app/page.tsx",
        "import { useTranslations } from 'next-intl';\nimport { getTranslations } from 'next-intl/server';\n// t('stale.never')\nexport default async function Page({ id }: { id: string }) {\n  const t = useTranslations('Home');\n  const s = await getTranslations({ locale: 'en', namespace: 'Shop' });\n  const labels = (t: Translator) => t('rows.one');\n  return <div>{t('title')}{t.rich('sub')}{t(`menu.${id}`)}{s('cart')}{s('gone')}{i18n.t('auth.login')}\n  <Trans i18nKey=\"cart.empty\" /><FormattedMessage id=\"app.hello\" /></div>;\n}\nconst messages = defineMessages({ bye: { id: 'app.bye', defaultMessage: 'Bye' } });\nconst ghost = 'nope';\nfunction Plans({ plan }) { const p = useTranslations('plans'); return p(plan); }\n",
    );
    write(
        d,
        "src/components/Nav.vue",
        "<template>\n  <p>{{ $t('nav.template') }}</p>\n</template>\n<script setup lang=\"ts\">\nconst { t } = useI18n();\nconst label = t('nav.vue');\nconst bad = t('nav.missing');\n</script>\n",
    );
    write(
        d,
        "src/components/Nav.svelte",
        "<script>\n  import { _ } from 'svelte-i18n';\n  const x = $t('nav.svelte');\n</script>\n<p>{x}</p>\n",
    );
    let unused = positions(d, "unused-key");
    let unused_keys: Vec<&str> = unused.iter().map(|u| u.3.as_str()).collect();
    assert_eq!(
        unused_keys,
        [
            "`auth.logout` is not used in code",
            "`stale.never` is not used in code"
        ],
        "{unused:#?}"
    );
    let logout = unused.iter().find(|u| u.3.contains("logout")).unwrap();
    assert_eq!((logout.1, logout.2), (4, 28), "{logout:?}");
    let undefined = positions(d, "undefined-key");
    let found: Vec<(&str, usize, usize, &str)> = undefined
        .iter()
        .map(|(p, l, c, m)| (p.as_str(), *l, *c, m.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (
                "src/app/page.tsx",
                8,
                74,
                "`Shop.gone` is used here but not defined in any source locale"
            ),
            (
                "src/components/Nav.vue",
                7,
                16,
                "`nav.missing` is used here but not defined in any source locale"
            ),
        ],
        "{undefined:#?}"
    );
}

#[test]
fn icu_source_plurals_are_valid_and_targets_follow_cldr() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "package.json",
        r#"{"dependencies":{"next-intl":"4.0.0"}}"#,
    );
    write(
        d,
        "messages/en.json",
        "{\n  \"items\": \"{n, plural, =0 {No items} other {# items}}\"\n}\n",
    );
    write(
        d,
        "messages/fr.json",
        "{\n  \"items\": \"{n, plural, =0 {Aucun} other {# articles}}\"\n}\n",
    );
    write(
        d,
        "messages/ja.json",
        "{\n  \"items\": \"{n, plural, other {# 個}}\"\n}\n",
    );
    let found = diagnostics(d, &["--no-usage"], 1);
    assert_eq!(
        found.iter().filter(|f| f.0 == "plural-forms").count(),
        1,
        "{found:#?}"
    );
    assert!(
        has(
            &found,
            "plural-forms",
            "messages/fr.json",
            "`one`, `many` required by fr"
        ),
        "{found:#?}"
    );
}

#[test]
fn merge_restores_the_original_key_order() {
    let dir = project();
    let d = dir.path();
    let original = "{\n  \"zeta\": {\n    \"b\": \"B\",\n    \"a\": \"A\"\n  },\n  \"ok\": \"OK\",\n  \"alpha\": {\n    \"y\": \"Y\",\n    \"x\": \"X\"\n  },\n  \"mid\": \"M\",\n  \"zeta2\": {\n    \"q\": \"Q\"\n  }\n}\n";
    write(d, "messages/en.json", original);
    drop(code(d, &["i18n", "split", "messages/en.json"], 0));
    drop(code(
        d,
        &["i18n", "merge", "messages/en", "--out", "merged.json"],
        0,
    ));
    assert_eq!(read(d, "merged.json"), original);
}

fn warning_only(dir: &Path) {
    write(
        dir,
        "package.json",
        r#"{"dependencies":{"next-intl":"4.0.0"}}"#,
    );
    write(dir, "messages/en.json", "{\"Home\":{\"title\":\"Hi\"}}\n");
    write(
        dir,
        "messages/fr.json",
        "{\"Home\":{\"title\":\"Salut\",\"stale\":\"Old\"}}\n",
    );
    write(
        dir,
        "src/p.tsx",
        "import { useTranslations } from 'next-intl';\nexport function P() { const t = useTranslations('Home'); return t('title'); }\n",
    );
}

#[test]
fn check_deny_warnings_turns_a_warning_into_exit_one() {
    let dir = project();
    warning_only(dir.path());
    let out = code(dir.path(), &["i18n", "check", "--format", "compact"], 0);
    assert!(
        out.contains("messages/fr.json:1:27: warning [i18n/extra-key] `Home.stale` is not in the source locale en"),
        "{out}"
    );
    assert!(out.contains("0 errors, 1 warning"), "{out}");
    let out = code(
        dir.path(),
        &["i18n", "check", "--format", "compact", "--deny-warnings"],
        1,
    );
    assert!(out.contains("0 errors, 1 warning"), "{out}");
}

#[test]
fn split_depth_names_namespaces_by_two_segments_and_merges_back() {
    let dir = project();
    let original = "{\"shop\":{\"cart\":{\"empty\":\"Empty\",\"total\":\"Total\"},\"home\":{\"title\":\"Home\"}},\"nav\":{\"home\":\"Home\"}}\n";
    write(dir.path(), "messages/de.json", original);
    let json = |path: &str| -> Value { serde_json::from_str(&read(dir.path(), path)).unwrap() };
    let out = code(
        dir.path(),
        &[
            "i18n",
            "split",
            "messages/de.json",
            "--depth",
            "2",
            "--remove",
        ],
        0,
    );
    assert!(out.contains("messages/de/shop/cart.json  2 keys"), "{out}");
    assert!(!dir.path().join("messages/de.json").exists(), "{out}");
    assert_eq!(
        json("messages/de/shop/cart.json"),
        serde_json::json!({"empty": "Empty", "total": "Total"})
    );
    assert_eq!(
        json("messages/de/shop/home.json"),
        serde_json::json!({"title": "Home"})
    );
    assert_eq!(
        json("messages/de/_root.json"),
        serde_json::json!({"nav": {"home": "Home"}})
    );
    let out = code(dir.path(), &["i18n", "merge", "messages/de"], 0);
    assert!(out.contains("merged into messages/de.json"), "{out}");
    assert_eq!(
        json("messages/de.json"),
        serde_json::from_str::<Value>(original).unwrap()
    );
}

#[test]
fn translate_key_limits_the_prompt_to_matching_keys() {
    let dir = project();
    write(
        dir.path(),
        "package.json",
        r#"{"dependencies":{"next-intl":"4.0.0"}}"#,
    );
    write(
        dir.path(),
        "messages/en.json",
        "{\"Home\":{\"title\":\"Welcome\",\"body\":\"Hello\"},\"Nav\":{\"home\":\"Home\"}}\n",
    );
    write(dir.path(), "messages/fr.json", "{}\n");
    let all = code(dir.path(), &["i18n", "translate", "--print-prompt"], 0);
    assert!(all.contains("\"Nav.home\""), "{all}");
    let some = code(
        dir.path(),
        &["i18n", "translate", "--print-prompt", "--key", "Home.*"],
        0,
    );
    assert!(some.contains("\"Home.title\""), "{some}");
    assert!(some.contains("\"Home.body\""), "{some}");
    assert!(!some.contains("Nav.home"), "{some}");
}

type ApplyCase = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
    &'static str,
    &'static [&'static str],
);

const APPLY_CASES: [ApplyCase; 5] = [
    (
        "po",
        &[
            (
                "po/en.po",
                "msgid \"\"\nmsgstr \"\"\n\"Language: en\\n\"\n\nmsgid \"Open\"\nmsgstr \"Open\"\n\nmsgid \"Say \\\"hi\\\"\"\nmsgstr \"Say \\\"hi\\\"\"\n",
            ),
            (
                "po/fr.po",
                "msgid \"\"\nmsgstr \"\"\n\"Language: fr\\n\"\n\"Plural-Forms: nplurals=2; plural=(n > 1);\\n\"\n\nmsgid \"Open\"\nmsgstr \"Ouvrir\"\n",
            ),
        ],
        r#"{"fr":{"Say \"hi\"":"Dis \"salut\""}}"#,
        "po/fr.po",
        &["msgid \"Say \\\"hi\\\"\"\nmsgstr \"Dis \\\"salut\\\"\"\n"],
    ),
    (
        "android",
        &[
            (
                "app/src/main/res/values/strings.xml",
                "<resources>\n    <string name=\"open\">Open</string>\n    <string name=\"quote\">It's here</string>\n</resources>\n",
            ),
            (
                "app/src/main/res/values-fr/strings.xml",
                "<resources>\n    <string name=\"open\">Ouvrir</string>\n</resources>\n",
            ),
        ],
        r#"{"fr":{"strings:quote":"C'est ici & là"}}"#,
        "app/src/main/res/values-fr/strings.xml",
        &["<string name=\"quote\">C\\'est ici &amp; là</string>\n</resources>"],
    ),
    (
        "strings",
        &[
            (
                "App/en.lproj/Localizable.strings",
                "\"open\" = \"Open\";\n\"quote\" = \"Say \\\"hi\\\"\";\n",
            ),
            (
                "App/fr.lproj/Localizable.strings",
                "\"open\" = \"Ouvrir\";\n",
            ),
        ],
        r#"{"fr":{"Localizable:quote":"Dis \"salut\""}}"#,
        "App/fr.lproj/Localizable.strings",
        &["\"open\" = \"Ouvrir\";\n\"quote\" = \"Dis \\\"salut\\\"\";\n"],
    ),
    (
        "yaml",
        &[
            ("Gemfile", "gem \"rails\"\n"),
            (
                "config/locales/en.yml",
                "en:\n  open: \"Open\"\n  users:\n    title: \"Users\"\n",
            ),
            ("config/locales/fr.yml", "fr:\n  open: \"Ouvrir\"\n"),
        ],
        r#"{"fr":{"users.title":"Utilisateurs"}}"#,
        "config/locales/fr.yml",
        &["users:\n    title: Utilisateurs\n"],
    ),
    (
        "xliff",
        &[(
            "locale/messages.fr.xlf",
            "<xliff version=\"1.2\"><file source-language=\"en\" target-language=\"fr\"><body><trans-unit id=\"a\"><source>Open</source><target>Ouvrir</target></trans-unit><trans-unit id=\"b\"><source>Save &amp; close</source></trans-unit></body></file></xliff>",
        )],
        r#"{"fr":{"messages:b":"Enregistrer & fermer"}}"#,
        "locale/messages.fr.xlf",
        &[
            "<source>Save &amp; close</source><target state=\"translated\">Enregistrer &amp; fermer</target></trans-unit>",
        ],
    ),
];

#[test]
fn translate_apply_writes_every_catalog_format() {
    for (name, files, reply, target, expected) in APPLY_CASES {
        let dir = project();
        let d = dir.path();
        for (path, content) in files {
            write(d, path, content);
        }
        drop(code(d, &["i18n", "check", "--no-usage"], 1));
        write(d, "reply.json", reply);
        let out = code(d, &["i18n", "translate", "--apply", "reply.json"], 0);
        assert!(
            out.contains("wrote 1 translation in 1 file"),
            "{name}: {out}"
        );
        let written = read(d, target);
        for part in expected {
            assert!(written.contains(part), "{name}: {part}\n{written}");
        }
        drop(code(d, &["i18n", "check", "--no-usage"], 0));
    }
}

#[test]
fn an_empty_android_catalog_is_checked_and_filled() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "app/src/main/res/values/strings.xml",
        "<resources>\n    <string name=\"open\">Open</string>\n</resources>\n",
    );
    write(
        d,
        "app/src/main/res/values-fr/strings.xml",
        "<resources>\n</resources>\n",
    );
    write(
        d,
        "app/src/main/res/values-fr/colors.xml",
        "<resources><color name=\"x\">#fff</color></resources>",
    );
    let found = diagnostics(d, &["--no-usage"], 1);
    assert!(
        has(
            &found,
            "missing-key",
            "app/src/main/res/values-fr/strings.xml",
            "`open`"
        ),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|(_, p, _, _)| p.contains("colors")),
        "{found:#?}"
    );
    write(d, "reply.json", r#"{"fr":{"open":"Ouvrir"}}"#);
    let out = code(d, &["i18n", "translate", "--apply", "reply.json"], 0);
    assert!(
        out.contains("skipped  fr strings:open  no translation in the reply"),
        "{out}"
    );
    assert!(out.contains("wrote 0 translations in 0 files"), "{out}");
    write(d, "reply.json", r#"{"fr":{"strings:open":"Ouvrir"}}"#);
    let out = code(d, &["i18n", "translate", "--apply", "reply.json"], 0);
    assert!(out.contains("wrote 1 translation in 1 file"), "{out}");
    assert!(
        read(d, "app/src/main/res/values-fr/strings.xml")
            .contains("<string name=\"open\">Ouvrir</string>"),
        "{}",
        read(d, "app/src/main/res/values-fr/strings.xml")
    );
    drop(code(d, &["i18n", "check", "--no-usage"], 0));
}

fn angular(version: &str) -> tempfile::TempDir {
    let dir = project();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/i18n/angular")
        .join(version)
        .join("src/locale");
    for entry in std::fs::read_dir(&from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        write(
            dir.path(),
            &format!("src/locale/{name}"),
            &std::fs::read_to_string(entry.path()).unwrap(),
        );
    }
    dir
}

#[test]
fn angular_source_xliff_reports_units_missing_from_each_locale() {
    for (version, de_line, greeting) in [
        (
            "xliff1",
            9,
            r#"Hello, <x id="INTERPOLATION" equiv-text="{{ name }}"/>!"#,
        ),
        (
            "xliff2",
            10,
            r#"Hello, <ph id="0" equiv="INTERPOLATION" disp="{{ name }}"/>!"#,
        ),
    ] {
        let dir = angular(version);
        let d = dir.path();
        let found = diagnostics(d, &["--no-usage"], 1);
        let fr = "src/locale/messages.fr.xlf";
        let de = "src/locale/messages.de.xlf";
        let missing: Vec<_> = found
            .iter()
            .map(|(rule, path, line, message)| {
                (rule.as_str(), path.as_str(), *line, message.as_str())
            })
            .collect();
        assert_eq!(
            missing,
            [
                (
                    "missing-key",
                    de,
                    de_line,
                    "de is missing `inboxEmpty` (en-US: \"No messages\")"
                ),
                (
                    "missing-key",
                    fr,
                    1,
                    "fr is missing `inboxEmpty` (en-US: \"No messages\")"
                ),
                (
                    "missing-key",
                    fr,
                    1,
                    &format!("fr is missing `inboxGreeting` (en-US: \"{greeting}\")")
                ),
            ],
            "{version}: {found:#?}"
        );
        let summary = code(d, &["i18n", "check", "--no-usage"], 1);
        assert!(
            summary.contains("src/locale/messages.{locale}.xlf  source en-US"),
            "{version}: {summary}"
        );
        assert!(
            !summary.contains("src/locale/messages.xlf  source"),
            "{version}: {summary}"
        );
    }
}

#[test]
fn angular_translate_adds_missing_units_from_the_source_xliff() {
    for (version, placeholder) in [
        (
            "xliff1",
            r#"<x id=\"INTERPOLATION\" equiv-text=\"{{ name }}\"/>"#,
        ),
        (
            "xliff2",
            r#"<ph id=\"0\" equiv=\"INTERPOLATION\" disp=\"{{ name }}\"/>"#,
        ),
    ] {
        let dir = angular(version);
        let d = dir.path();
        let prompt = code(d, &["i18n", "translate", "--print-prompt"], 0);
        for key in ["messages:inboxEmpty", "messages:inboxGreeting"] {
            assert!(prompt.contains(key), "{version}: {prompt}");
        }
        write(
            d,
            "reply.json",
            &format!(
                r#"{{"fr":{{"messages:inboxEmpty":"Aucun message","messages:inboxGreeting":"Bonjour, {placeholder} !"}},"de":{{"messages:inboxEmpty":"Keine Nachrichten"}}}}"#
            ),
        );
        let out = code(d, &["i18n", "translate", "--apply", "reply.json"], 0);
        assert!(
            out.contains("wrote 3 translations in 2 files"),
            "{version}: {out}"
        );
        drop(code(d, &["i18n", "check", "--no-usage"], 0));
        let fr = read(d, "src/locale/messages.fr.xlf");
        let raw = placeholder.replace("\\\"", "\"");
        assert!(
            fr.contains(&format!("Bonjour, {raw} !</target>")),
            "{version}: {fr}"
        );
        assert!(fr.contains("inbox.component.html"), "{version}: {fr}");
        assert_eq!(
            fr.matches("id=\"inboxEmpty\"").count(),
            1,
            "{version}: {fr}"
        );
        let de = read(d, "src/locale/messages.de.xlf");
        assert!(de.contains("Keine Nachrichten</target>"), "{version}: {de}");
        assert!(!de.contains("inbox.component.html"), "{version}: {de}");
        if version == "xliff2" {
            assert!(!fr.contains("<target state="), "{version}: {fr}");
            assert_eq!(
                fr.matches("<segment state=\"translated\">").count(),
                3,
                "{version}: {fr}"
            );
        }
    }
}

#[test]
fn a_configured_locale_without_a_file_is_named() {
    let named = |files: &[&str], settings: &str| {
        let dir = project();
        for file in files {
            let text = if Path::new(file).extension().is_some_and(|ext| ext == "xml") {
                "<resources>\n    <string name=\"title\">Shop</string>\n</resources>\n"
            } else {
                "{ \"title\": \"Shop\" }\n"
            };
            write(dir.path(), file, text);
        }
        write(dir.path(), "rasp.toml", &format!("[i18n]\n{settings}\n"));
        let out = rasp(dir.path(), &["i18n", "check", "--no-usage", "--quiet"]);
        assert_ne!(out.status.code(), Some(2), "{}", text(&out.stderr));
        let told = text(&out.stderr);
        if told.contains("found no file") {
            let hint = "; set source when";
            assert_ne!(told.contains(hint), settings.contains("source"), "{told}");
        }
        told.contains("warning: found no file for fr of [i18n] locales")
    };
    let web = ["locales/en.json", "locales/de.json"];
    assert!(named(&web, "locales = [\"de\", \"fr\"]"));
    assert!(!named(&web, "locales = [\"de\"]"));
    assert!(!named(&web, "locales = [\"en\", \"de\"]"));
    let app = ["res/values/strings.xml", "res/values-de/strings.xml"];
    assert!(!named(&app, "locales = [\"fr\", \"de\"]"));
    assert!(!named(&app, "source = \"fr\"\nlocales = [\"fr\", \"de\"]"));
    assert!(named(&app, "source = \"en\"\nlocales = [\"fr\", \"de\"]"));
}

#[test]
fn a_key_that_leads_out_of_the_folder_is_not_split() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    let outside = dir.path().canonicalize().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let full = format!("{}/new", outside.to_str().unwrap().replace('\\', "/"));
    write(
        &project,
        "rasp.toml",
        "[i18n]\nsource = \"en\"\nkey-separator = \"|\"\n",
    );
    for key in [
        full.as_str(),
        "../../../outside/new",
        "a/../../../../outside/new",
    ] {
        let catalog = serde_json::json!({ "home": { "x": "1" }, key: { "y": "2" } });
        write(&project, "messages/en.json", &catalog.to_string());
        for args in [
            &["i18n", "split", "messages/en.json"][..],
            &["i18n", "split", "messages/en.json", "--dry-run"],
        ] {
            let out = rasp(&project, args);
            let said = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{key} {said}");
            assert!(said.contains("cannot be a file in"), "{key} {said}");
            assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "{key}");
            assert!(!project.join("messages/en/home.json").exists(), "{key}");
        }
    }
}

#[test]
fn a_split_counts_the_keys_of_each_file() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(d, "rasp.toml", "[i18n]\nsource = \"en\"\n");
    let catalog = r#"{ "a/c": { "x": "1" }, "b/c": { "x": "1", "y": "2", "z": "3" } }"#;
    write(d, "messages/en.json", catalog);
    let out = code(d, &["i18n", "split", "messages/en.json"], 0);
    assert!(out.contains("a/c.json  1 key\n"), "{out}");
    assert!(out.contains("b/c.json  3 keys\n"), "{out}");
}

#[test]
fn a_string_that_extract_leaves_is_not_called_clean() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(d, "rasp.toml", "[i18n]\nsource = \"en\"\n");
    write(d, "locales/en.json", r#"{ "a": "x" }"#);
    write(d, "src/a.tsx", "export const A = () => <p>Hello</p>;\n");
    for (args, expected) in [
        (&["i18n", "extract"][..], 0),
        (&["i18n", "extract", "--write"], 0),
        (&["i18n", "extract", "--check"], 1),
    ] {
        let out = code(d, args, expected);
        assert!(out.contains("extract `Hello` by hand"), "{out}");
        assert!(!out.contains("no hardcoded strings"), "{out}");
    }
    let out = code(d, &["i18n", "extract", "--json", "--check"], 1);
    let found: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(found["skipped"].as_array().unwrap().len(), 1, "{found}");
}

#[cfg(unix)]
#[test]
fn a_folder_that_extract_cannot_read_is_not_called_clean() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(d, "rasp.toml", "[i18n]\nsource = \"en\"\n");
    write(d, "locales/en.json", r#"{ "a": "x" }"#);
    write(d, "src/a.tsx", "export const a = 1;\n");
    write(d, "shut/b.tsx", "export const B = () => <p>Hello</p>;\n");
    let shut = d.join("shut");
    let set = |mode| {
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o000);
    if std::fs::read_dir(&shut).is_err() {
        let out = code(d, &["i18n", "extract", "--check"], 2);
        assert!(!out.contains("no hardcoded strings"), "{out}");
        drop(code(d, &["i18n", "extract", "--check", "src"], 0));
        let out = code(d, &["i18n", "extract"], 0);
        assert!(!out.contains("no hardcoded strings"), "{out}");
    }
    set(0o755);
}

fn extracted(package: &str, catalog: &str, component: (&str, &str)) -> (Value, String, String) {
    let dir = project();
    let d = dir.path();
    write(d, "package.json", package);
    write(d, "locales/en.json", catalog);
    write(d, component.0, component.1);
    drop(code(d, &["i18n", "extract", "--write"], 0));
    let found = code(d, &["i18n", "check", "--no-usage"], 0);
    let catalog = serde_json::from_str(&read(d, "locales/en.json")).unwrap();
    (catalog, read(d, component.0), found)
}

#[test]
fn extract_writes_placeholders_as_the_library_reads_them() {
    let card = (
        "src/A.jsx",
        "export function A({ name }) {\n  return <p>Hello {name}, welcome</p>;\n}\n",
    );
    let single = "Hello {name}, welcome";
    let double = "Hello {{name}}, welcome";
    for (package, catalog, expected) in [
        (r#"{"dependencies":{"react-i18next":"15"}}"#, "{}", double),
        (
            r#"{"dependencies":{"i18next":"23"}}"#,
            r#"{"b":"{x} or {{who}}"}"#,
            double,
        ),
        (
            r#"{"dependencies":{"i18next":"23"}}"#,
            r#"{"b":"Hi {who}"}"#,
            single,
        ),
        ("{}", r#"{"b":"Hi {{who}}"}"#, double),
        ("{}", "{}", single),
        (
            r#"{"dependencies":{"i18next":"23","i18next-icu":"2"}}"#,
            "{}",
            single,
        ),
        (r#"{"dependencies":{"next-intl":"3"}}"#, "{}", single),
    ] {
        let (catalog, component, _) = extracted(package, catalog, card);
        assert_eq!(catalog["a"]["helloWelcome"], expected, "{package}");
        assert!(
            component.contains("<p>{t(\"a.helloWelcome\", { name })}</p>"),
            "{component}"
        );
    }
    let used = r#"{"old":"Hello {{name}}, welcome"}"#;
    let package = r#"{"dependencies":{"i18next":"23"}}"#;
    let (catalog, component, _) = extracted(package, used, card);
    assert_eq!(catalog.as_object().unwrap().len(), 1, "{catalog}");
    assert!(component.contains("t(\"old\", { name })"), "{component}");
}

#[test]
fn extract_writes_the_characters_that_a_page_shows() {
    let text = "Fish &amp; chips&nbsp;today &hellip;";
    let shown = "Fish & chips\u{a0}today \u{2026}";
    let vue = format!("<template>\n  <p alt='A &quot;cat&quot;'>{text}</p>\n</template>\n");
    let jsx = format!("export const A = () => <p alt=\"A &quot;cat&quot;\">{text}</p>;\n");
    for (file, component) in [("src/A.vue", vue), ("src/A.jsx", jsx)] {
        let (catalog, component, _) = extracted("{}", "{}", (file, &component));
        assert_eq!(catalog["a"]["fishChipsToday"], shown, "{file}: {catalog}");
        assert_eq!(catalog["a"]["aCat"], "A \"cat\"", "{file}: {catalog}");
        assert!(component.contains("a.fishChipsToday"), "{component}");
    }
}

#[test]
fn extract_escapes_what_a_message_would_read_as_syntax() {
    let vue = (
        "src/A.vue",
        "<template>\n  <p>Use a | b or @home {curly} {{ name }}</p>\n</template>\n",
    );
    let package = r#"{"dependencies":{"vue-i18n":"9"}}"#;
    let (catalog, component, _) = extracted(package, "{}", vue);
    let expected = "Use a {'|'} b or {'@'}home {'{'}curly{'}'} {name}";
    assert_eq!(catalog["a"]["useABOrHome"], expected, "{catalog}");
    assert!(
        component.contains("$t('a.useABOrHome', { name })"),
        "{component}"
    );

    let jsx = (
        "src/A.jsx",
        "export const A = ({ name }) => <p>Delete &#39;{name}&#39; &#123;now&#125;</p>;\n",
    );
    let package = r#"{"dependencies":{"next-intl":"3"}}"#;
    let (catalog, ..) = extracted(package, "{}", jsx);
    assert_eq!(
        catalog["a"]["delete"], "Delete ''{name}' '{now}'",
        "{catalog}"
    );
}

#[test]
fn extract_escapes_what_each_library_reads_as_syntax() {
    let text = "Press &lt;b&gt; or &#39;A&#39;&gt;&#39;B&#39; &amp; go";
    let jsx = format!("export const A = () => <p>{text}</p>;\n");
    for (package, expected) in [
        ("next-intl", "Press '<'b> or 'A''>'B' & go"),
        ("@lingui/react", "Press <b> or 'A'>'B' & go"),
        ("i18next", "Press <b> or 'A'>'B' & go"),
    ] {
        let package = format!("{{\"dependencies\":{{\"{package}\":\"5\"}}}}");
        let (catalog, ..) = extracted(&package, "{}", ("src/A.jsx", &jsx));
        let written: Vec<&Value> = catalog["a"].as_object().unwrap().values().collect();
        assert_eq!(written, [expected], "{package}");
    }
    let vue = (
        "src/A.vue",
        "<template>\n  <p title=\"One&#10;two\">Save %{{ pct }} now</p>\n</template>\n",
    );
    let package = r#"{"dependencies":{"vue-i18n":"9"}}"#;
    let (catalog, ..) = extracted(package, "{}", vue);
    assert_eq!(catalog["a"]["saveNow"], "Save {'%'}{pct} now", "{catalog}");
    assert_eq!(catalog["a"]["oneTwo"], "One\ntwo", "{catalog}");
}

#[test]
fn extract_keeps_the_text_that_code_puts_between_two_texts() {
    let package = r#"{"dependencies":{"i18next":"23"}}"#;
    for (children, key, expected, shown) in [
        (r#"Hello{" "}{name}"#, "hello", "Hello {{name}}", "@"),
        (r#"Total{": "}{name}"#, "total", "Total: {{name}}", "@"),
        (r#"Use {"{"}x{"}"} now"#, "useNow", "Use {x} now", "@"),
        (
            "Hello{\" \"}\n  {name}\n  {\", \"}\n  welcome",
            "helloWelcome",
            "Hello {{name}}, welcome",
            "@",
        ),
        (
            r#"{" "}Hello {name}{" "}"#,
            "hello",
            "Hello {{name}}",
            r#"{" "}@{" "}"#,
        ),
        (r#"Fish{" &"}{name}"#, "fish", "Fish &{{name}}", "@"),
        (r#"A{" &#38;"}{name}"#, "a38", "A &#38;{{name}}", "@"),
        (
            r#"A cat{"\u00a0"}{name}"#,
            "aCat",
            "A cat\u{a0}{{name}}",
            "@",
        ),
    ] {
        let jsx = format!("export const A = ({{ name }}) => <p>{children}</p>;\n");
        let (catalog, component, _) = extracted(package, "{}", ("src/A.jsx", &jsx));
        assert_eq!(catalog["a"][key], expected, "{children}: {catalog}");
        let arguments = if expected.contains("name") {
            ", { name }"
        } else {
            ""
        };
        let call = format!("{{t(\"a.{key}\"{arguments})}}");
        let paragraph = format!("<p>{}</p>", shown.replace('@', &call));
        assert!(component.contains(&paragraph), "{children}: {component}");
    }
    let text = (
        "src/A.jsx",
        "export const A = ({ name }) => <p>Use {\"{\"}x{\"}\"} now {name}</p>;\n",
    );
    let package = r#"{"dependencies":{"next-intl":"3"}}"#;
    let (catalog, ..) = extracted(package, "{}", text);
    assert_eq!(catalog["a"]["useNow"], "Use '{x}' now {name}", "{catalog}");
}

#[test]
fn a_bar_in_quotes_is_no_plural_form_of_vue() {
    let dir = project();
    let d = dir.path();
    write(d, "package.json", r#"{"dependencies":{"vue-i18n":"9"}}"#);
    write(d, "locales/en.json", r#"{"a":"Yes {'|'} no, {name}"}"#);
    write(d, "locales/de.json", r#"{"a":"Ja {'|'} nein, {name}"}"#);
    drop(code(d, &["i18n", "check"], 0));
}

#[test]
fn a_named_placeholder_may_occur_once_or_twice() {
    let dir = project();
    let d = dir.path();
    let en = r#"{"a":"The {name} is in. Add another {name}?","b":"{name} is here","c":"%(n)s","d":"%s of %s","e":"{x} {y}"}"#;
    let de = r#"{"a":"{name} ist drin. Noch etwas?","b":"{name} ist hier, {name}!","c":"%(n)s, %(n)s?","d":"%s davon","e":"{x} {x}"}"#;
    write(d, "locales/en.json", en);
    write(d, "locales/de.json", de);
    let found: Vec<String> = diagnostics(d, &[], 1)
        .into_iter()
        .map(|(.., message)| message)
        .collect();
    assert_eq!(
        found,
        [
            "`d`: placeholders differ from the source: missing `%2$s`",
            "`e`: placeholders differ from the source: missing `{y}`",
        ]
    );
}

#[test]
fn a_locale_may_name_a_variant_of_its_language() {
    let dir = project();
    let d = dir.path();
    write(d, "locales/en.json", r#"{"a":"Hello","b":"World"}"#);
    write(d, "locales/ca-valencia.json", r#"{"a":"Hola"}"#);
    write(d, "locales/en-messages.json", r#"{"c":"No locale"}"#);
    let missing = |args: &[&str]| {
        let found = diagnostics(d, args, 1);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            has(&found, "missing-key", "locales/ca-valencia.json", "`b`"),
            "{found:#?}"
        );
    };
    missing(&[]);
    missing(&["--locale", "ca-valencia"]);
    write(
        d,
        "rasp.toml",
        "[i18n]\npaths = [\"locales/{locale}.json\"]\n",
    );
    missing(&[]);
    write(d, "locales/de-informal.json", r#"{"a":"Hallo","b":"Welt"}"#);
    write(
        d,
        "rasp.toml",
        "[i18n]\npaths = [\"locales/{locale}.json\"]\nlocales = [\"de-informal\"]\n",
    );
    let out = code(d, &["i18n", "check"], 0);
    assert!(out.contains("de-informal"), "a name of its own: {out}");
}

#[test]
fn a_namespace_may_have_several_words() {
    for (at, other) in [('-', "shared-checkout"), ('_', "shared_checkout")] {
        let dir = project();
        let d = dir.path();
        let config = format!("[i18n]\npaths = [\"locales/{{locale}}{at}{{namespace}}.json\"]\n");
        write(d, "rasp.toml", &config);
        let file = |locale: &str, name: &str| format!("locales/{locale}{at}{name}.json");
        for locale in ["en", "de", "ca-valencia"] {
            write(
                d,
                &file(locale, "common"),
                &format!("{{\"a\":\"One {locale}\"}}"),
            );
            let both = format!("{{\"a\":\"Two {locale}\",\"b\":\"Three {locale}\"}}");
            write(d, &file(locale, other), &both);
        }
        write(d, &file("de", other), r#"{"a":"Two de"}"#);
        let found = diagnostics(d, &[], 1);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            has(&found, "missing-key", &file("de", other), "`b`"),
            "{found:#?}"
        );
    }
}

#[test]
fn explain_knows_the_rules_of_the_check() {
    let dir = project();
    let said = code(dir.path(), &["explain", "i18n/unused-key"], 0);
    for part in [
        "The source locale defines a key no code uses",
        "level: warn",
        "[i18n.rules]\nunused-key = \"error\"",
    ] {
        assert!(said.contains(part), "{said}");
    }
    drop(code(dir.path(), &["explain", "i18n/no-such-rule"], 2));
}

#[test]
fn mcp_shows_the_catalogs_that_lack_most_and_counts_the_others() {
    let dir = project();
    let d = dir.path();
    for app in 0..60 {
        write(
            d,
            &format!("a{app}/locales/en.json"),
            r#"{"a":"One","b":"Two"}"#,
        );
        let done = r#"{"a":"Un","b":"Deux"}"#;
        let fr = if app == 59 { "{}" } else { done };
        write(d, &format!("a{app}/locales/fr.json"), fr);
    }
    let answer = call_tool(d, "i18n_check", &serde_json::json!({}));
    let content = &answer["structuredContent"];
    let locales = content["locales"].as_array().unwrap();
    assert_eq!(locales.len(), 50, "{content}");
    assert_eq!(content["locales_omitted"], 10, "{content}");
    assert_eq!(locales[0]["bundle"], "a59/locales/{locale}.json");
    assert_eq!(locales[0]["missing"], 2, "{content}");
}

#[test]
fn android_strings_that_are_not_translated_are_still_defined() {
    let dir = project();
    let d = dir.path();
    let main = "app/src/main";
    write(
        d,
        &format!("{main}/res/values/strings.xml"),
        "<resources>\n    <string name=\"title\">Notes</string>\n    <string name=\"author\" translatable=\"false\">Jo</string>\n</resources>\n",
    );
    write(
        d,
        &format!("{main}/res/values/arrays.xml"),
        "<resources>\n    <string-array name=\"steps\" translatable=\"false\">\n        <item>1</item>\n    </string-array>\n</resources>\n",
    );
    write(
        d,
        "app/build.gradle",
        "android {\n    defaultConfig {\n        resValue \"string\", \"build_time\", \"now\"\n    }\n}\n",
    );
    write(
        d,
        &format!("{main}/res/layout/main.xml"),
        "<LinearLayout>\n    <!-- <TextView android:text=\"@string/old\" /> -->\n    <ListView app:layout_behavior=\"@string/appbar_scrolling_view_behavior\" android:entries=\"@array/steps\" />\n</LinearLayout>\n",
    );
    write(
        d,
        &format!("{main}/java/Main.kt"),
        "fun names() = listOf(R.string.title, R.string.author, R.string.build_time, android.R.string.ok, R.string.gone)\n",
    );
    let undefined: Vec<String> = diagnostics(d, &[], 1)
        .into_iter()
        .filter(|(rule, ..)| rule.ends_with("undefined-key"))
        .map(|(_, _, _, message)| message)
        .collect();
    assert_eq!(
        undefined,
        ["`gone` is used here but not defined in any source locale"]
    );
}

#[test]
fn notes_for_translators_in_a_browser_extension_are_no_translations() {
    let dir = project();
    let d = dir.path();
    let catalog = |text: &str| {
        format!(
            "{{\n  \"greet\": {{\n    \"message\": \"{text}\",\n    \"description\": \"Shown at the top of the page\"\n  }}\n}}\n"
        )
    };
    write(d, "manifest.json", "{ \"default_locale\": \"en\" }\n");
    write(d, "_locales/en/messages.json", &catalog("Welcome back"));
    write(d, "_locales/de/messages.json", &catalog("Willkommen"));
    write(d, "_locales/fr/messages.json", "{}\n");
    write(d, "page.js", "chrome.i18n.getMessage(\"greet\");\n");
    let found = diagnostics(d, &[], 1);
    let messages: Vec<&str> = found.iter().map(|found| found.3.as_str()).collect();
    assert_eq!(messages.len(), 1, "{found:#?}");
    assert!(messages[0].contains("greet.message"), "{found:#?}");
}

#[test]
fn swift_plurals_are_defined_and_shown_numbers_are_no_keys() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "App/en.lproj/Localizable.strings",
        "\"menu.title\" = \"Menu\";\n",
    );
    write(
        d,
        "App/en.lproj/Localizable.stringsdict",
        "<plist version=\"1.0\"><dict><key>updates.count</key><dict><key>NSStringLocalizedFormatKey</key><string>%#@n@</string></dict></dict></plist>\n",
    );
    write(
        d,
        "App/View.swift",
        "Text(\"menu.title\")\nText(\"120s\")\nText(\"\\(item.done)/\\(item.all)\")\nlet a = NSLocalizedString(\"updates.count\", comment: \"\")\nlet b = NSLocalizedString(\"gone\", comment: \"\")\n",
    );
    let undefined: Vec<String> = diagnostics(d, &[], 1)
        .into_iter()
        .filter(|(rule, ..)| rule.ends_with("undefined-key"))
        .map(|(_, _, _, message)| message)
        .collect();
    assert_eq!(
        undefined,
        ["`gone` is used here but not defined in any source locale"]
    );
}

#[test]
fn an_android_string_that_is_commented_out_or_only_looks_reserved_is_undefined() {
    let dir = project();
    let d = dir.path();
    let main = "app/src/main";
    write(
        d,
        &format!("{main}/res/values/strings.xml"),
        "<resources>\n    <string name=\"title\">Notes</string>\n    <item name=\"made\" type=\"string\" />\n</resources>\n",
    );
    write(
        d,
        &format!("{main}/res/values/other.xml"),
        "<resources>\n    <!-- <string name=\"gone\" translatable=\"false\">x</string> -->\n    <style name=\"Theme\"><item name=\"accent\">1</item></style>\n</resources>\n",
    );
    write(
        d,
        "app/build.gradle",
        "android {\n    // resValue \"string\", \"built\", \"a\"\n    /* resValue \"string\", \"made_up\", \"a\" */\n    url = \"https://a.example\"; resValue \"string\", \"real\", \"//a\"\n}\n",
    );
    write(
        d,
        &format!("{main}/java/Main.kt"),
        "fun names() = listOf(R.string.title, R.string.made, R.string.real, R.string.project_id, R.string.mtrl_chip, R.string.material_slider_value)\nfun lost() = listOf(R.string.gone, R.string.accent, R.string.built, R.string.made_up, R.string.material_title, R.string.facebook_login, R.string.project_id_label)\n",
    );
    let mut undefined: Vec<String> = diagnostics(d, &[], 1)
        .into_iter()
        .filter(|(rule, ..)| rule.ends_with("undefined-key"))
        .map(|(_, _, _, message)| message.split('`').nth(1).unwrap().to_owned())
        .collect();
    undefined.sort();
    assert_eq!(
        undefined,
        [
            "accent",
            "built",
            "facebook_login",
            "gone",
            "made_up",
            "material_title",
            "project_id_label"
        ]
    );
}

#[test]
fn plain_words_of_a_swift_view_are_keys() {
    let dir = project();
    let d = dir.path();
    write(
        d,
        "App/en.lproj/Localizable.strings",
        "\"Home\" = \"Home\";\n\"Old\" = \"Old\";\n\"7d\" = \"Week\";\n",
    );
    let rules = |code: i32| -> Vec<(String, String)> {
        diagnostics(d, &[], code)
            .into_iter()
            .map(|(rule, _, _, message)| {
                let rule = rule.rsplit('/').next().unwrap().to_owned();
                (rule, message.split('`').nth(1).unwrap().to_owned())
            })
            .collect()
    };
    let found = |rule: &str, key: &str| (rule.to_owned(), key.to_owned());
    write(d, "App/View.swift", "Text(\"Home\")\nButton(\"Cancel\")\n");
    let listed = rules(1);
    assert!(
        listed.contains(&found("undefined-key", "Cancel")),
        "{listed:?}"
    );
    assert!(listed.contains(&found("unused-key", "Old")), "{listed:?}");
    write(d, "App/View.swift", "Text(\"7d\")\nText(\"120s\")\n");
    let listed = rules(0);
    assert!(listed.contains(&found("unused-key", "Old")), "{listed:?}");
    assert!(!listed.contains(&found("unused-key", "7d")), "{listed:?}");
    assert!(
        !listed.iter().any(|(rule, _)| rule == "undefined-key"),
        "{listed:?}"
    );
}
