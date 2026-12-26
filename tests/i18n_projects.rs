#![cfg(feature = "js")]
use std::path::Path;
use std::process::{Command, Output};

type Found = Vec<(String, String, usize, String)>;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join(".git")).unwrap();
    for (path, content) in files {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    folder
}

fn rasp(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["i18n"])
        .args(arguments)
        .current_dir(folder)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CI")
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn check(folder: &Path) -> Found {
    let output = rasp(folder, &["check", "--format", "json"]);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(matches!(output.status.code(), Some(0 | 1)), "{error}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings = report["diagnostics"].as_array().unwrap();
    findings
        .iter()
        .map(|finding| {
            let text = |name: &str| finding[name].as_str().unwrap().to_owned();
            let line = usize::try_from(finding["line"].as_u64().unwrap()).unwrap();
            let rule = text("rule").replace("i18n/", "");
            (rule, text("path"), line, text("message"))
        })
        .collect()
}

fn of(found: &Found, rule: &str) -> Vec<String> {
    let named = found.iter().filter(|(name, ..)| name == rule);
    named
        .map(|(_, path, line, message)| format!("{path}:{line} {message}"))
        .collect()
}

const VUE: &str = "{\"dependencies\": {\"vue-i18n\": \"11.0.0\"}}";
const NEXT: &str = "{\"dependencies\": {\"next-intl\": \"4.0.0\"}}";
const I18NEXT: &str = "{\"dependencies\": {\"i18next\": \"25.0.0\"}}";
const RAILS: &str = "gem \"rails\"\n";

#[test]
fn a_component_with_other_letters_in_two_scripts_is_read() {
    let words = "漢字".repeat(40);
    let vue = format!(
        "<script>\nconst a = '{words}';\n</script>\n<script setup>\nconst b = '{words}';\n</script>\n<template>{{{{ $t('gone.key') }}}}{{{{ $t('home.title') }}}}</template>\n"
    );
    let folder = project(&[
        ("package.json", VUE),
        (
            "locales/en.json",
            "{\"home\": {\"title\": \"Welcome home\"}}",
        ),
        ("src/App.vue", &vue),
    ]);
    let found = check(folder.path());
    assert_eq!(
        of(&found, "undefined-key"),
        ["src/App.vue:7 `gone.key` is used here but not defined in any source locale"],
        "{found:?}"
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_yaml_catalog_with_tags_is_read() {
    let folder = project(&[
        ("Gemfile", RAILS),
        (
            "config/locales/en.yml",
            "en:\n  bye: Goodbye\n  hello: Hello there\n",
        ),
        (
            "config/locales/fr.yml",
            "fr:\n  bye: ! 'Au revoir'\n  hello: !!str Bonjour\n",
        ),
    ]);
    let found = check(folder.path());
    assert_eq!(of(&found, "parse-error"), Vec::<String>::new(), "{found:?}");
    assert_eq!(of(&found, "missing-key"), Vec::<String>::new(), "{found:?}");
}

#[test]
fn a_yaml_merge_key_gives_its_keys() {
    let en =
        "en:\n  base: &base\n    ok: Good\n    no: Bad\n  page:\n    <<: *base\n    ok: Fine\n";
    let de = "de:\n  base: &base\n    ok: Gut\n    no: Schlecht\n  page:\n    ok: Prima\n";
    let folder = project(&[
        ("Gemfile", RAILS),
        ("config/locales/en.yml", en),
        ("config/locales/de.yml", de),
    ]);
    let found = check(folder.path());
    let missing = of(&found, "missing-key");
    assert_eq!(missing.len(), 1, "{found:?}");
    assert!(missing[0].contains("de is missing `page.no`"), "{found:?}");
}

#[test]
fn a_locale_without_messages_has_no_key_with_its_name() {
    let folder = project(&[
        ("Gemfile", RAILS),
        ("config/locales/en.yml", "en:\n  hello: Hello there\n"),
        ("config/locales/bs.yml", "bs:\n"),
    ]);
    let found = check(folder.path());
    assert_eq!(of(&found, "extra-key"), Vec::<String>::new(), "{found:?}");
    assert_eq!(of(&found, "missing-key").len(), 1, "{found:?}");
}

#[test]
fn rails_plural_forms_follow_the_language() {
    let folder = project(&[
        ("Gemfile", RAILS),
        (
            "config/locales/en.yml",
            "en:\n  posts:\n    zero: No posts\n    one: One post\n    other: \"%{count} posts\"\n",
        ),
        (
            "config/locales/ja.yml",
            "ja:\n  posts:\n    other: \"%{count} 件\"\n",
        ),
        (
            "config/locales/ru.yml",
            "ru:\n  posts:\n    one: \"%{count} пост\"\n    few: \"%{count} поста\"\n    many: \"%{count} постов\"\n    other: \"%{count} поста\"\n",
        ),
        (
            "config/locales/pl.yml",
            "pl:\n  posts:\n    one: Wpis\n    few: \"%{count} wpisy\"\n    other: \"%{count} wpisu\"\n",
        ),
    ]);
    let found = check(folder.path());
    assert_eq!(
        of(&found, "missing-key"),
        ["config/locales/pl.yml:1 pl is missing plural key `posts.many` required by pl"],
        "{found:?}"
    );
    assert_eq!(of(&found, "extra-key"), Vec::<String>::new(), "{found:?}");
}

#[test]
fn a_form_for_one_number_may_leave_the_count_out() {
    let folder = project(&[
        ("package.json", I18NEXT),
        (
            "locales/en.json",
            "{\"file_one\": \"{{count}} file\", \"file_other\": \"{{count}} files\"}",
        ),
        (
            "locales/de.json",
            "{\"file_zero\": \"keine Datei\", \"file_one\": \"eine Datei\", \"file_other\": \"{{count}} Dateien\"}",
        ),
        (
            "locales/ru.json",
            "{\"file_one\": \"один файл\", \"file_few\": \"{{count}} файла\", \"file_many\": \"{{count}} файлов\", \"file_other\": \"файла\"}",
        ),
    ]);
    let found = check(folder.path());
    let mismatches = of(&found, "placeholder-mismatch");
    assert_eq!(mismatches.len(), 2, "{found:?}");
    assert!(mismatches[0].contains("`file_one`"), "{found:?}");
    assert!(mismatches[1].contains("`file_other`"), "{found:?}");
    assert_eq!(
        of(&found, "plural-forms"),
        Vec::<String>::new(),
        "{found:?}"
    );
}

#[test]
fn each_framework_reads_its_own_syntax() {
    let i18next = project(&[
        ("package.json", "{}"),
        ("web/package.json", I18NEXT),
        (
            "web/locales/en.json",
            "{\"a\": \"Set { a: 1 } or {b\", \"b\": \"100% done by {{name}}\", \"c\": \"at %d %B\"}",
        ),
        (
            "web/locales/fr.json",
            "{\"a\": \"Mettre { a: 1 } ou {b\", \"b\": \"fini à 100% de {{ nom }}\", \"c\": \"le %-d/%m\"}",
        ),
    ]);
    let found = check(i18next.path());
    assert_eq!(
        of(&found, "invalid-message"),
        Vec::<String>::new(),
        "{found:?}"
    );
    let mismatches = of(&found, "placeholder-mismatch");
    assert_eq!(mismatches.len(), 1, "{found:?}");
    assert!(mismatches[0].contains("`b`"), "{found:?}");
    let next = project(&[
        ("package.json", NEXT),
        ("messages/en.json", "{\"a\": \"Hi {name\"}"),
        ("messages/fr.json", "{\"a\": \"Bonjour {name}\"}"),
    ]);
    let found = check(next.path());
    assert_eq!(of(&found, "invalid-message").len(), 1, "{found:?}");
}

#[test]
fn a_sentence_as_key_has_no_empty_segment() {
    let folder = project(&[
        ("package.json", I18NEXT),
        (
            "locales/en.json",
            "{\"Loading...\": \"\", \"Really? Yes. No.\": \"\", \"menu..title\": \"Title\"}",
        ),
    ]);
    let found = check(folder.path());
    let naming = of(&found, "key-naming");
    assert_eq!(naming.len(), 1, "{found:?}");
    assert!(naming[0].contains("`menu..title`"), "{found:?}");
}

#[test]
fn a_file_that_cannot_read_the_catalog_uses_no_undefined_key() {
    let folder = project(&[
        ("package.json", I18NEXT),
        ("locales/en.json", "{\"menu\": {\"title\": \"Title\"}}"),
        ("src/menu.ts", "t('menu.title'); t('menu.gone');\n"),
        ("src/menu.test.ts", "t('menu.only.in.test');\n"),
        ("tools/menu.py", "_('menu.python')\n"),
        ("android/Menu.kt", "getString(R.string.menu_kotlin)\n"),
        ("ios/Menu.swift", "Text(\"menu.swift\")\n"),
        ("public/menu.min.js", "t('menu.minified');\n"),
        (".yarn/releases/yarn.cjs", "t('menu.yarn');\n"),
    ]);
    let found = check(folder.path());
    let undefined = of(&found, "undefined-key");
    assert_eq!(undefined.len(), 1, "{found:?}");
    assert!(undefined[0].contains("`menu.gone`"), "{found:?}");
}

#[test]
fn ruby_calls_are_read_in_every_form() {
    let folder = project(&[
        ("Gemfile", RAILS),
        (
            "config/locales/en.yml",
            "en:\n  title: Title\n  menu:\n    home: Home\n    about: About\n  state:\n    open: Open\n    shut: Shut\n  posts:\n    show:\n      head: Head\n      tail: Tail\n  label_old: Old\n  nobody: Nobody\n",
        ),
        (
            "app/views/posts/show.html.erb",
            "<%= t '.head' %> <%= t(:title) %> <%= t :\"menu.home\" %> <%= t \"state.#{state}\" %> <%= t '.gone' %>\n",
        ),
        (
            "app/helpers/a.rb",
            "def a\n  I18n.t 'menu.about'\n  [label: :label_old]\nend\n",
        ),
        (
            "app/components/b.rb",
            "class B\n  def b = t('.unknown_here')\nend\n",
        ),
    ]);
    let found = check(folder.path());
    assert_eq!(
        of(&found, "undefined-key"),
        [
            "app/views/posts/show.html.erb:1 `posts.show.gone` is used here but not defined in any source locale"
        ],
        "{found:?}"
    );
    assert_eq!(
        of(&found, "unused-key"),
        [
            "config/locales/en.yml:12 `posts.show.tail` is not used in code",
            "config/locales/en.yml:14 `nobody` is not used in code"
        ],
        "{found:?}"
    );
}

#[test]
fn keys_that_rails_reads_are_used() {
    let folder = project(&[
        ("Gemfile", RAILS),
        (
            "config/locales/en.yml",
            "en:\n  activerecord:\n    attributes:\n      post:\n        title: Title\n  helpers:\n    submit:\n      create: Create\n  menu: Menu\n  gone: Gone\n",
        ),
        ("app/views/a.html.erb", "<%= t('menu') %>\n"),
    ]);
    let found = check(folder.path());
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 1, "{found:?}");
    assert!(unused[0].contains("`gone`"), "{found:?}");
}

#[test]
fn a_call_with_a_context_or_a_count_uses_the_forms_of_the_key() {
    let folder = project(&[
        ("package.json", I18NEXT),
        (
            "locales/en.json",
            "{\"friend_male\": \"He\", \"friend_female\": \"She\", \"item\": \"Item\", \"item_plural\": \"Items\", \"place_ordinal_one\": \"{{count}}st\", \"place_ordinal_other\": \"{{count}}th\", \"left\": \"Left\"}",
        ),
        (
            "src/a.ts",
            "t('friend', { context: who }); t('item', { count: 2 }); t('place', { count: 2, ordinal: true }); t('enemy', { context: who });\n",
        ),
    ]);
    let found = check(folder.path());
    let undefined = of(&found, "undefined-key");
    assert_eq!(undefined.len(), 1, "{found:?}");
    assert!(undefined[0].contains("`enemy`"), "{found:?}");
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 1, "{found:?}");
    assert!(unused[0].contains("`left`"), "{found:?}");
}

#[test]
fn vue_attributes_with_an_expression_are_read() {
    let folder = project(&[
        ("package.json", VUE),
        (
            "locales/en.json",
            "{\"a\": {\"text\": \"Text\", \"path\": \"Path\", \"yes\": \"Yes\", \"none\": \"None\"}}",
        ),
        (
            "src/App.vue",
            "<template><p v-t=\"'a.text'\" translate=\"no\" /><i18n-t :keypath=\"'a.path'\" /><i18n-t :keypath=\"name.of\" /><b :label=\"ok ? 'a.yes' : ''\" /><p v-t=\"'a.gone'\" /></template>\n",
        ),
    ]);
    let found = check(folder.path());
    let undefined = of(&found, "undefined-key");
    assert_eq!(undefined.len(), 1, "{found:?}");
    assert!(undefined[0].contains("`a.gone`"), "{found:?}");
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 1, "{found:?}");
    assert!(unused[0].contains("`a.none`"), "{found:?}");
}

#[test]
fn a_sentence_in_a_constant_uses_its_key() {
    let folder = project(&[
        ("package.json", I18NEXT),
        (
            "locales/en.json",
            "{\"Save all\": \"\", \"Loading the page...\": \"\", \"Never shown here\": \"\", \"tab.one\": \"One\"}",
        ),
        (
            "src/a.ts",
            "const names = ['Save all', `Loading the page...`]; const id = `tab.${name}`;\nt(names[0]); t('Save all');\n",
        ),
    ]);
    let found = check(folder.path());
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 1, "{found:?}");
    assert!(unused[0].contains("`Never shown here`"), "{found:?}");
}

#[test]
fn a_regional_overlay_is_not_the_source() {
    let folder = project(&[
        ("package.json", VUE),
        (
            "nuxt.config.ts",
            "export default { defaultLocale: 'en-US' }\n",
        ),
        (
            "locales/en.json",
            "{\"color\": \"Colour\", \"home\": \"Home page\"}",
        ),
        ("locales/en-US.json", "{\"color\": \"Color\"}"),
        ("locales/fr.json", "{\"color\": \"Couleur\"}"),
    ]);
    let found = check(folder.path());
    let missing = of(&found, "missing-key");
    assert!(
        missing
            .iter()
            .any(|line| line.contains("fr is missing `home`")),
        "{found:?}"
    );
    assert_eq!(of(&found, "extra-key"), Vec::<String>::new(), "{found:?}");
}

#[test]
fn a_lingui_catalog_reads_its_msgid_as_the_source() {
    let folder = project(&[
        (
            "package.json",
            "{\"dependencies\": {\"@lingui/core\": \"5.0.0\"}}",
        ),
        (
            "src/locales/en/messages.po",
            "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Hello {name}\"\nmsgstr \"\"\n",
        ),
        (
            "src/locales/fr/messages.po",
            "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Hello {name}\"\nmsgstr \"Bonjour {nom}\"\n",
        ),
    ]);
    let found = check(folder.path());
    assert_eq!(of(&found, "empty-value"), Vec::<String>::new(), "{found:?}");
    let mismatches = of(&found, "placeholder-mismatch");
    assert_eq!(mismatches.len(), 1, "{found:?}");
    assert!(mismatches[0].contains("`{name}`"), "{found:?}");
}
