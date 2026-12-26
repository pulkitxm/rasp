use std::process::Command;

fn written(files: &[(&str, &str)], reply: &str, read: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".git")).unwrap();
    for (path, content) in files.iter().chain([&("reply.json", reply)]) {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["i18n", "translate", "--apply", "reply.json"])
        .current_dir(folder.path())
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CI")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let error = String::from_utf8_lossy(&output.stderr);
    let text = std::fs::read_to_string(folder.path().join(read));
    text.unwrap_or_else(|_| panic!("{said}{error}"))
}

#[test]
fn a_json_catalog_keeps_its_form() {
    let en = "{\n  \"a\": {\"x\": \"X x\", \"y\": \"Y y\"},\n  \"list\": [\"One\", \"Two\"],\n  \"b\": {\"c\": \"C c\"},\n  \"end\": \"End\"\n}\n";
    let de = "{\r\n    \"a\": {\"x\": \"\\u00dcber\"},\r\n    \"list\": [ \"Eins\" ],\r\n    \"end\" : \"Ende\"\r\n}";
    let reply = "{\"de\": {\"a.y\": \"Y ü\", \"list.1\": \"Zwei\", \"b.c\": \"C ß\"}}";
    let found = written(
        &[("locales/en.json", en), ("locales/de.json", de)],
        reply,
        "locales/de.json",
    );
    assert_eq!(
        found,
        "{\r\n    \"a\": {\"x\": \"\\u00dcber\", \"y\": \"Y ü\"},\r\n    \"list\": [ \"Eins\", \"Zwei\" ],\r\n    \"end\" : \"Ende\",\r\n    \"b\": {\r\n        \"c\": \"C ß\"\r\n    }\r\n}"
    );
}

#[test]
fn a_key_is_written_in_the_place_that_the_source_gives_it() {
    let en = "{\n  \"Save it. Now\": \"\",\n  \"menu.home\": \"Home page\",\n  \"tips\": [\"First tip\", {\"text\": \"Second tip\"}],\n  \"deep\": {\"a.b\": \"Deep one\"}\n}\n";
    let reply = "{\"de\": {\"menu.home\": \"Start\", \"tips.0\": \"Eins\", \"tips.1.text\": \"Zwei\", \"deep.a.b\": \"Tief\"}}";
    let found = written(
        &[
            ("locales/en.json", en),
            ("locales/fr.json", "{\"menu.home\": \"Accueil\"}\n"),
            ("locales/de.json", "{}\n"),
        ],
        reply,
        "locales/de.json",
    );
    let read: serde_json::Value = serde_json::from_str(&found).unwrap();
    assert_eq!(
        read,
        serde_json::json!({
            "menu.home": "Start",
            "tips": ["Eins", {"text": "Zwei"}],
            "deep": {"a.b": "Tief"},
        }),
        "{found}"
    );
}

#[test]
fn a_yaml_catalog_keeps_its_comments_and_its_quotes() {
    let en = "en:\n  save: Save it\n  yes_or_no:\n    no: \"No\"\n    time: at noon\n  long: Long text\n  days:\n  - Monday\n  - Tuesday\n  posts:\n    one: One post\n    other: \"%{count} posts\"\n";
    let pl = "# Translated by hand\n---\npl:\n  # The button\n  save: 'Zapisz' # short\n  long: |\n    Tekst:\n      dalej: tak\n  days:\n  - Poniedziałek\n...\n";
    let reply = "{\"pl\": {\"yes_or_no.no\": \"no\", \"yes_or_no.time\": \"12:30\", \"days.1\": \"Wtorek\", \"posts.one\": \"Wpis\", \"posts.few\": \"%{count} wpisy\", \"posts.many\": \"%{count} wpisów\", \"posts.other\": \"%{count} wpisu\"}}";
    let found = written(
        &[
            ("Gemfile", "gem \"rails\"\n"),
            ("config/locales/en.yml", en),
            ("config/locales/pl.yml", pl),
        ],
        reply,
        "config/locales/pl.yml",
    );
    assert_eq!(
        found,
        "# Translated by hand\n---\npl:\n  # The button\n  save: 'Zapisz' # short\n  long: |\n    Tekst:\n      dalej: tak\n  days:\n  - Poniedziałek\n  - Wtorek\n  yes_or_no:\n    \"no\": \"no\"\n    time: \"12:30\"\n  posts:\n    one: Wpis\n    few: \"%{count} wpisy\"\n    many: \"%{count} wpisów\"\n    other: \"%{count} wpisu\"\n...\n"
    );
}

#[test]
fn a_new_yaml_catalog_has_the_root_of_the_source() {
    let files = [
        ("locales/en.yaml", "hello: Hello there\n"),
        ("locales/fr.yaml", "hello: Bonjour\n"),
        ("locales/de.yaml", "# later\n"),
    ];
    let reply = "{\"de\": {\"hello\": \"Hallo\"}}";
    let found = written(&files, reply, "locales/de.yaml");
    assert_eq!(found, "# later\nhello: Hallo\n");
    let files = [
        ("Gemfile", "gem \"rails\"\n"),
        ("config/locales/en.yml", "en:\n  hello: Hello there\n"),
        ("config/locales/de.yml", "de:\n"),
    ];
    let found = written(&files, reply, "config/locales/de.yml");
    assert_eq!(found, "de:\n  hello: Hallo\n");
}

#[test]
fn a_new_po_entry_has_the_ids_of_the_source() {
    let en = "msgid \"\"\nmsgstr \"\"\n\"Language: en\\n\"\n\nmsgid \"std::sort is fast\"\nmsgstr \"\"\n\nmsgctxt \"menu\"\nmsgid \"One file\"\nmsgid_plural \"%d files\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n";
    let de = "msgid \"\"\nmsgstr \"\"\n\"Language: de\\n\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n";
    let reply = "{\"de\": {\"std::sort is fast\": \"std::sort ist schnell\", \"menu::One file\": {\"one\": \"Eine Datei\", \"other\": \"%d Dateien\"}}}";
    let found = written(
        &[("locale/app.pot", en), ("locale/de.po", de)],
        reply,
        "locale/de.po",
    );
    assert!(
        found.contains("\nmsgid \"std::sort is fast\"\nmsgstr \"std::sort ist schnell\"\n"),
        "{found}"
    );
    assert!(
        found.contains(
            "msgctxt \"menu\"\nmsgid \"One file\"\nmsgid_plural \"%d files\"\nmsgstr[0] \"Eine Datei\"\nmsgstr[1] \"%d Dateien\"\n"
        ),
        "{found}"
    );
}

#[test]
fn an_android_catalog_stays_valid_and_has_each_name_once() {
    let en = "<resources>\n    <string name=\"a\">Less &lt; more <b>now</b></string>\n    <string name=\"at\">\\@home</string>\n    <plurals name=\"n\">\n        <item quantity=\"one\">%d song</item>\n        <item quantity=\"other\">%d songs</item>\n    </plurals>\n</resources>\n";
    let de = "<resources>\n    <string formatted=\"true\" name=\"a\"></string>\n    <plurals name=\"n\">\n        <item quantity=\"other\">%d Lieder</item>\n    </plurals>\n</resources>\n";
    let reply = "{\"de\": {\"strings:a\": \"C:\\\\ < mehr <b>jetzt</b>\", \"strings:at\": \"@heim\", \"strings:n\": {\"one\": \"%d Lied\", \"other\": \"%d Lieder\"}}}";
    let found = written(
        &[
            ("res/values/strings.xml", en),
            ("res/values-de/strings.xml", de),
        ],
        reply,
        "res/values-de/strings.xml",
    );
    assert_eq!(
        found,
        "<resources>\n    <string formatted=\"true\" name=\"a\">C:\\\\ &lt; mehr <b>jetzt</b></string>\n    <plurals name=\"n\">\n        <item quantity=\"one\">%d Lied</item>\n        <item quantity=\"other\">%d Lieder</item>\n    </plurals>\n    <string name=\"at\">\\@heim</string>\n</resources>\n"
    );
}

#[test]
fn a_strings_file_keeps_its_blank_lines() {
    let en = "\"a\" = \"Good day\";\n\"b\" = \"Bye now\";\n";
    let de = "\"b\" = \"Ade\";\n\n/* a */\n\n  \"a\" = \"\";\n";
    let found = written(
        &[
            ("en.lproj/Localizable.strings", en),
            ("de.lproj/Localizable.strings", de),
        ],
        "{\"de\": {\"Localizable:a\": \"Guten Tag\"}}",
        "de.lproj/Localizable.strings",
    );
    assert_eq!(
        found,
        "\"b\" = \"Ade\";\n\n/* a */\n\n  \"a\" = \"Guten Tag\";\n"
    );
}

#[test]
fn an_android_array_gets_its_items() {
    let en = "<resources>\n    <string-array name=\"days\">\n        <item>Monday</item>\n        <item>Tuesday</item>\n        <item>Friday</item>\n    </string-array>\n    <string-array name=\"sizes\">\n        <item>Small</item>\n        <item>Large</item>\n    </string-array>\n</resources>\n";
    let de = "<resources>\n    <string-array name=\"days\">\n        <item>Montag</item>\n        <item/>\n    </string-array>\n</resources>\n";
    let reply = "{\"de\": {\"strings:days.1\": \"Dienstag\", \"strings:days.2\": \"Freitag\", \"strings:sizes.0\": \"Klein\", \"strings:sizes.1\": \"Groß\"}}";
    let found = written(
        &[
            ("res/values/strings.xml", en),
            ("res/values-de/strings.xml", de),
        ],
        reply,
        "res/values-de/strings.xml",
    );
    assert_eq!(
        found,
        "<resources>\n    <string-array name=\"days\">\n        <item>Montag</item>\n        <item>Dienstag</item>\n        <item>Freitag</item>\n    </string-array>\n    <string-array name=\"sizes\">\n        <item>Klein</item>\n        <item>Groß</item>\n    </string-array>\n</resources>\n"
    );
}

#[test]
fn a_yaml_list_of_maps_keeps_its_comments() {
    let en = "en:\n  steps:\n  - key: one\n    title: Title one\n    note: Note one\n  - title: Title two\n    note: Note two\n    votes:\n      - who: First voter\n        why: First reason\n  last: Last one\n";
    let de = "# kept\nde:\n  steps:\n  - key: eins # one\n    title: \"Titel \\u00dc\"\n  - title: |\n      Titel\n      - zwei: x\n    votes:\n      - who: Er\n  last: Ende\n";
    let reply = "{\"de\": {\"steps.0.note\": \"Notiz eins\", \"steps.1.note\": \"Notiz zwei\", \"steps.1.votes.0.why\": \"Darum\"}}";
    let found = written(
        &[("config/locales/en.yml", en), ("config/locales/de.yml", de)],
        reply,
        "config/locales/de.yml",
    );
    assert_eq!(
        found,
        "# kept\nde:\n  steps:\n  - key: eins # one\n    title: \"Titel \\u00dc\"\n    note: Notiz eins\n  - title: |\n      Titel\n      - zwei: x\n    votes:\n      - who: Er\n        why: Darum\n    note: Notiz zwei\n  last: Ende\n"
    );
}

#[test]
fn a_comment_behind_a_yaml_value_stays() {
    let en = "en:\n  a: Text a\n  b: Text b\n  c:\n    d: Text d\n  e: Text e\n";
    let de = "de: # Deutsch\n  a: \"\" # the \"title\"\n  b: '#'\n  c: # a menu\n  e:\t# last\n";
    let reply = "{\"de\": {\"a\": \"A #1\", \"c.d\": \"D\", \"e\": \"E\"}}";
    let gem = ("Gemfile", "gem \"rails\"\n");
    let source = ("config/locales/en.yml", en);
    let target = "config/locales/de.yml";
    let found = written(&[gem, source, (target, de)], reply, target);
    assert_eq!(
        found,
        "de: # Deutsch\n  a: \"A #1\" # the \"title\"\n  b: '#'\n  c: # a menu\n    d: D\n  e: E\t# last\n"
    );
    let reply = "{\"de\": {\"a\": \"A\"}}";
    let found = written(&[gem, source, (target, "de: # Deutsch\n")], reply, target);
    assert_eq!(found, "de: # Deutsch\n  a: A\n");
}

#[test]
fn an_android_string_stays_valid_xml() {
    let link = "See <a href=\"https://a.b/?c=1&amp;d=2\">this</a>";
    for (source, text, wanted) in [
        (
            link,
            "Siehe <a href=\"https://a.b/?c=1&d=2\">dies</a>",
            "Siehe <a href=\"https://a.b/?c=1&amp;d=2\">dies</a>",
        ),
        ("Press &lt;5&gt;", "Taste <5>", "Taste &lt;5&gt;"),
        ("Use &lt;b&gt; here", "Hier <b>", "Hier &lt;b&gt;"),
        (
            "One<br/> <b>two <i>three</i></b>",
            "Eins<br/> <b>zwei <i>drei</i></b>",
            "Eins<br/> <b>zwei <i>drei</i></b>",
        ),
    ] {
        let en = format!("<resources>\n    <string name=\"a\">{source}</string>\n</resources>\n");
        let reply = serde_json::json!({ "de": { "strings:a": text } }).to_string();
        let found = written(
            &[
                ("res/values/strings.xml", &en),
                ("res/values-de/strings.xml", "<resources>\n</resources>\n"),
            ],
            &reply,
            "res/values-de/strings.xml",
        );
        assert!(
            found.contains(&format!("<string name=\"a\">{wanted}</string>")),
            "{found}"
        );
    }
}
