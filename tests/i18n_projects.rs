#![cfg(feature = "js")]
use std::path::Path;
use std::process::{Command, Output};

type Found = Vec<(String, String, usize, String)>;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".git")).unwrap();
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

#[test]
fn a_vue_message_with_several_forms_is_compared_by_form() {
    let folder = project(&[
        ("package.json", VUE),
        (
            "locales/en.json",
            "{\"a\": \"no posts|{n} post|{n} posts\", \"b\": \"mail to me{'@'}home.org {name}\", \"c\": \"{name} is here\"}",
        ),
        (
            "locales/ar.json",
            "{\"a\": \"لا|{n} و|{n} ز|{n} ح|{n} ط|{n} ي\", \"b\": \"l'{name} me{'@'}home.org\", \"c\": \"{nom} هنا\"}",
        ),
        (
            "locales/fr.json",
            "{\"a\": \"rien|{n}\", \"b\": \"{name\", \"c\": \"{name} ici\"}",
        ),
    ]);
    let found = check(folder.path());
    let mismatches = of(&found, "placeholder-mismatch");
    assert_eq!(mismatches.len(), 1, "{found:?}");
    assert!(mismatches[0].contains("`c`"), "{found:?}");
    assert_eq!(of(&found, "invalid-message").len(), 1, "{found:?}");
}

#[test]
fn a_rails_file_belongs_to_the_locale_it_names() {
    let folder = project(&[
        ("Gemfile", RAILS),
        (
            "config/application.rb",
            "# config.i18n.default_locale = :hu\nconfig.i18n.default_locale = 'en'\n",
        ),
        ("config/locales/en/a.yml", "en:\n  hello: Hello there\n"),
        ("config/locales/hu-HU/a.yml", "hu:\n  hello: Szia uram\n"),
        ("config/locales/tl/a.yml", "---\n"),
        ("config/locales/sk-SK/a.yml", "sk:\n"),
    ]);
    let found = check(folder.path());
    assert_eq!(of(&found, "extra-key"), Vec::<String>::new(), "{found:?}");
    assert_eq!(of(&found, "parse-error"), Vec::<String>::new(), "{found:?}");
    let missing = of(&found, "missing-key");
    assert_eq!(missing.len(), 2, "{found:?}");
    assert!(missing[0].contains("sk is missing `hello`"), "{found:?}");
    assert!(missing[1].contains("tl is missing `hello`"), "{found:?}");
}

#[test]
fn a_value_that_the_source_leaves_empty_may_be_empty() {
    let en = "en:\n  date:\n    order:\n    - ~\n    - Day\n  number:\n    delimiter: \"\"\n  title: Title\n";
    let folder = project(&[
        ("Gemfile", RAILS),
        ("config/locales/en.yml", en),
        (
            "config/locales/de.yml",
            "de:\n  date:\n    order:\n    - ~\n    - Tag\n  number:\n    delimiter: \"\"\n  title: \"\"\n",
        ),
    ]);
    let found = check(folder.path());
    assert_eq!(
        of(&found, "empty-value"),
        [
            "config/locales/de.yml:8 `title`: translation is empty",
            "config/locales/en.yml:7 `number.delimiter` has an empty source message"
        ],
        "{found:?}"
    );
}

#[test]
fn a_key_that_is_joined_from_parts_is_a_prefix() {
    let folder = project(&[
        ("package.json", I18NEXT),
        ("Gemfile", RAILS),
        (
            "locales/en.json",
            "{\"tab\": {\"one\": \"One\"}, \"kind\": {\"two\": \"Two\"}, \"menu\": {\"a\": \"A\"}, \"here\": \"Here\", \"off\": \"Off\"}",
        ),
        (
            "src/a.ts",
            "t('here'); t('tab.' + name); t('gone.' + name);\n",
        ),
        ("src/B.svelte", "<p>{$t('kind.' + name)}</p>\n"),
        (
            "app/views/a.html.erb",
            "<%= t('menu.' + name) %><%= t('menu.%s' % name) %>\n",
        ),
    ]);
    let found = check(folder.path());
    assert_eq!(
        of(&found, "undefined-key"),
        Vec::<String>::new(),
        "{found:?}"
    );
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 1, "{found:?}");
    assert!(unused[0].contains("`off`"), "{found:?}");
}

#[test]
fn the_children_of_trans_use_their_key() {
    let folder = project(&[
        ("package.json", I18NEXT),
        (
            "locales/en.json",
            "{\"Save all the files\": \"\", \"Read the <2>manual</2> first\": \"\", \"Not in the code\": \"\", \"Ok\": \"\"}",
        ),
        (
            "src/a.tsx",
            "export const A = () => <p title={t('Ok')}>\n  <Trans>\n    Save all\n    the files\n  </Trans>\n  <Trans>Read the <a href=\"/m\">manual</a> first</Trans>\n</p>;\n",
        ),
    ]);
    let found = check(folder.path());
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 1, "{found:?}");
    assert!(unused[0].contains("`Not in the code`"), "{found:?}");
}

#[test]
fn a_key_that_rails_itself_defines_is_not_undefined() {
    let folder = project(&[
        ("Gemfile", RAILS),
        ("config/locales/en.yml", "en:\n  title: Title\n"),
        (
            "app/views/a.html.erb",
            "<%= t('title') %><%= t('errors.messages.blank') %><%= t('date.order') %><%= t('errors.gone') %>\n",
        ),
    ]);
    let found = check(folder.path());
    let undefined = of(&found, "undefined-key");
    assert_eq!(undefined.len(), 1, "{found:?}");
    assert!(undefined[0].contains("`errors.gone`"), "{found:?}");
}

#[test]
fn a_placeholder_in_a_plural_branch_is_counted_once() {
    let folder = project(&[
        ("package.json", NEXT),
        (
            "messages/en.json",
            "{\"a\": \"{n, plural, one {<b>1</b> in {place}} other {<i>#</i> in {town}}} for {who}\", \"c\": \"\"}",
        ),
        (
            "messages/ja.json",
            "{\"a\": \"{who} {n, plural, other {{town} <i>#</i>}}\", \"c\": \"{x}\"}",
        ),
        (
            "messages/pl.json",
            "{\"a\": \"{n, plural, one {<b>1</b> {place}} few {<i>#</i> {town}} many {<i>#</i> {town}} other {<i>#</i> {town}}} {who}\", \"c\": \"\"}",
        ),
        (
            "messages/ko.json",
            "{\"a\": \"{n, plural, other {{city} <i>#</i>}}\", \"c\": \"\"}",
        ),
    ]);
    let found = check(folder.path());
    let mismatches = of(&found, "placeholder-mismatch");
    assert_eq!(mismatches.len(), 1, "{found:?}");
    assert!(
        mismatches[0].contains("ko.json")
            && mismatches[0].contains("missing `{town}`, `{who}`; unexpected `{city}`"),
        "{found:?}"
    );
    assert_eq!(
        of(&found, "markup-mismatch"),
        Vec::<String>::new(),
        "{found:?}"
    );
}

#[test]
fn the_last_of_two_equal_keys_counts() {
    let folder = project(&[
        ("package.json", I18NEXT),
        (
            "locales/en.json",
            "{\n  \"menu\": {\"a\": \"First\"},\n  \"menu\": {\n    \"b\": \"Second one\"\n  }\n}\n",
        ),
        ("locales/de.json", "{\"menu\": {\"a\": \"Erstes\"}}\n"),
    ]);
    let found = check(folder.path());
    assert_eq!(
        of(&found, "missing-key"),
        ["locales/de.json:1 de is missing `menu.b` (en: \"Second one\")"],
        "{found:?}"
    );
    assert_eq!(of(&found, "extra-key").len(), 1, "{found:?}");
    assert_eq!(
        of(&found, "duplicate-key"),
        ["locales/en.json:3 duplicate key `menu`"],
        "{found:?}"
    );
}

#[test]
fn a_quoted_text_over_several_lines_has_no_keys() {
    let en = "en:\n  a: 'One\n    b: two'\n  b: Three\n  c: Four and five\n";
    let folder = project(&[
        ("Gemfile", RAILS),
        ("config/locales/en.yml", en),
        (
            "config/locales/de.yml",
            "de:\n  a: Eins\n  c: Four and five\n",
        ),
        ("app/a.rb", "I18n.t('a')\n"),
    ]);
    let found = check(folder.path());
    let unused = of(&found, "unused-key");
    assert_eq!(unused.len(), 2, "{found:?}");
    assert!(
        unused[0].starts_with("config/locales/en.yml:4 "),
        "{found:?}"
    );
}

#[test]
fn a_pot_template_is_the_source_of_the_catalogs_beside_it() {
    let pot = "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Hello there\"\nmsgstr \"\"\n\nmsgid \"Good bye\"\nmsgstr \"\"\n";
    let german = "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Hello there\"\nmsgstr \"Hallo\"\n";
    let english = "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Hello there\"\nmsgstr \"\"\n\nmsgid \"Good bye\"\nmsgstr \"\"\n";
    for (template, de, en) in [
        ("po/app.pot", "po/de.po", "po/en.po"),
        (
            "languages/shop.pot",
            "languages/shop-de_DE.po",
            "languages/shop-en_GB.po",
        ),
        (
            "locale/messages.pot",
            "locale/de/LC_MESSAGES/messages.po",
            "locale/en/LC_MESSAGES/messages.po",
        ),
    ] {
        let folder = project(&[(template, pot), (de, german), (en, english)]);
        let found = check(folder.path());
        assert_eq!(found.len(), 1, "{template} {found:?}");
        assert!(
            found[0].0 == "missing-key" && found[0].1 == de && found[0].3.contains("`Good bye`"),
            "{template} {found:?}"
        );
    }
}

#[test]
fn keys_used_in_a_source_folder_named_build_are_used() {
    let card = "import { useTranslations } from 'next-intl';\nexport const Card = () => { const t = useTranslations('Card'); return t('KEY'); };\n";
    let of_key = |key: &str| card.replace("KEY", key);
    let folder = project(&[
        ("package.json", NEXT),
        (
            "messages/en.json",
            "{\n  \"Card\": {\n    \"title\": \"Title\",\n    \"text\": \"Text\",\n    \"old\": \"Old\"\n  }\n}\n",
        ),
        ("components/build/card.tsx", &of_key("title")),
        ("src/ui/dist/card.tsx", &of_key("text")),
        ("src/ui/dist/wrong.tsx", &of_key("wrong")),
        (
            "dist/messages/en.json",
            "{ \"Card\": { \"copy\": \"Copy\" } }\n",
        ),
        ("dist/card.js", &of_key("old")),
    ]);
    std::fs::remove_dir(folder.path().join(".git")).unwrap();
    for arguments in [&["init", "-q"][..], &["add", "components", "src"]] {
        let git = Command::new("git")
            .args(arguments)
            .current_dir(folder.path())
            .status();
        assert!(git.unwrap().success());
    }
    let found = check(folder.path());
    assert_eq!(
        of(&found, "unused-key"),
        ["messages/en.json:5 `Card.old` is not used in code"],
        "{found:?}"
    );
    assert_eq!(
        of(&found, "undefined-key"),
        ["src/ui/dist/wrong.tsx:2 `Card.wrong` is used here but not defined in any source locale"],
        "{found:?}"
    );
}
