#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

fn rasp(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_NO_DAEMON", "1")
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

fn extracted(dependency: &str, name: &str, source: &str) -> (String, Value, String) {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    std::fs::create_dir(dir.join("src")).unwrap();
    std::fs::create_dir(dir.join("messages")).unwrap();
    let package = json!({ "dependencies": { dependency: "1.0.0" } });
    std::fs::write(dir.join("package.json"), package.to_string()).unwrap();
    std::fs::write(dir.join("rasp.toml"), "[i18n]\nsource = \"en\"\n").unwrap();
    std::fs::write(dir.join("messages/en.json"), "{\"ok\":\"OK\"}\n").unwrap();
    let path = dir.join("src").join(name);
    std::fs::write(&path, source).unwrap();
    let (code, said) = rasp(dir, &["i18n", "extract", "--write"]);
    assert_eq!(code, Some(0), "{said}");
    let (_, found) = rasp(dir, &["i18n", "check", "--format", "compact"]);
    assert!(!found.contains("invalid-message"), "{found}");
    let catalog = std::fs::read_to_string(dir.join("messages/en.json")).unwrap();
    (
        std::fs::read_to_string(&path).unwrap(),
        serde_json::from_str(&catalog).unwrap(),
        said,
    )
}

fn message(dependency: &str, name: &str, source: &str) -> String {
    let (_, catalog, said) = extracted(dependency, name, source);
    let found = catalog["x"].as_object().unwrap_or_else(|| panic!("{said}"));
    assert_eq!(found.len(), 1, "{catalog}");
    found.values().next().unwrap().as_str().unwrap().to_owned()
}

fn jsx(inside: &str) -> String {
    format!("export const X = ({{ t, user, name }}) => <p>{inside}</p>;\n")
}

#[test]
fn a_placeholder_has_the_form_of_the_framework() {
    for (dependency, file, source, expected) in [
        ("next-intl", "X.tsx", jsx("Hi {user.name}!"), "Hi {name}!"),
        ("react-intl", "X.tsx", jsx("Hi {user.name}!"), "Hi {name}!"),
        ("i18next", "X.tsx", jsx("Hi {user.name}!"), "Hi {{name}}!"),
        (
            "react-i18next",
            "X.tsx",
            jsx("Hi {user.name}!"),
            "Hi {{name}}!",
        ),
        (
            "vue-i18n",
            "X.vue",
            "<template><p>Hi {{ user.name }}!</p></template>".to_owned(),
            "Hi {name}!",
        ),
    ] {
        assert_eq!(message(dependency, file, &source), expected, "{dependency}");
    }
}

#[test]
fn a_message_says_what_the_page_said() {
    for (dependency, inside, expected) in [
        (
            "next-intl",
            "Tom &amp; Jerry&nbsp;&copy; 2024 &#39;x&#x27;",
            "Tom & Jerry\u{a0}\u{a9} 2024 'x'",
        ),
        ("next-intl", "Prix\u{a0}: 5", "Prix\u{a0}: 5"),
        ("next-intl", "Hello '{name}'", "Hello ''{name}'"),
        ("next-intl", "It's {name}", "It's {name}"),
        (
            "next-intl",
            "Use {\"{\"} and {\"}\"} here",
            "Use '{' and '}' here",
        ),
        ("next-intl", "Use {\"{'\"}", "Use '{'''"),
        ("next-intl", "Write &lt;b&gt; now", "Write '<'b> now"),
        ("next-intl", "Hello\n    {name}", "Hello{name}"),
        ("next-intl", "Hello{\" \"}\n    {name}", "Hello {name}"),
        ("next-intl", "{\" \"}Hello{\" \"}", "Hello"),
        ("i18next", "Use {\"{\"} here", "Use { here"),
        (
            "vue-i18n",
            "Mail me@x.org | now",
            "Mail me{'@'}x.org {'|'} now",
        ),
    ] {
        let found = message(dependency, "X.tsx", &jsx(inside));
        assert_eq!(found, expected, "{dependency}: {inside}");
    }
    let attribute = "export const X = ({ t }) => <img alt=\"Fish &amp; {chips}\" />;\n";
    assert_eq!(
        message("next-intl", "X.tsx", attribute),
        "Fish & '{'chips'}'"
    );
    let page = "<template><p title=\"Fish &amp; chips\">{{ n }}</p></template>";
    assert_eq!(message("vue-i18n", "X.vue", page), "Fish & chips");
}

#[test]
fn what_cannot_be_moved_whole_stays_and_is_named() {
    for (dependency, name, source, why) in [
        ("i18next", "X.tsx", jsx("Write {\"{{\"} here"), "by hand"),
        (
            "next-intl",
            "X.tsx",
            "export const X = ({ tabs }) => tabs.map((t) => <b>Tab {t.id}</b>);\n".to_owned(),
            "t is something else there",
        ),
        (
            "vue-i18n",
            "X.vue",
            "<template lang=\"pug\">\np Hello there\n</template>\n".to_owned(),
            "its template is written in pug",
        ),
        (
            "vue-i18n",
            "X.vue",
            "<template><p>Hello &nosuchname; there</p></template>\n".to_owned(),
            "character references",
        ),
    ] {
        let (now, catalog, said) = extracted(dependency, name, &source);
        assert_eq!(now, source, "{said}");
        assert_eq!(catalog, json!({ "ok": "OK" }), "{said}");
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn only_text_is_replaced() {
    let (now, _, _) = extracted(
        "next-intl",
        "X.tsx",
        &jsx("Hello {/* keep me */} {name} {children} there"),
    );
    assert_eq!(
        now,
        jsx("{t(\"x.hello\")} {/* keep me */} {name} {children} {t(\"x.there\")}")
    );
    let svelte = "<p>Hi {f({ a: \"}\" })} there</p>\n<button onclick={() => { label = \"Press it\"; }} title=\"Go on\">{n}</button>\n";
    let (now, _, _) = extracted("svelte-i18n", "X.svelte", svelte);
    assert_eq!(
        now,
        "<p>{$_(\"x.hi\")} {f({ a: \"}\" })} {$_(\"x.there\")}</p>\n<button onclick={() => { label = \"Press it\"; }} title={$_(\"x.goOn\")}>{n}</button>\n"
    );
}
