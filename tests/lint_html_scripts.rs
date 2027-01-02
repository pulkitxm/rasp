use std::path::PathBuf;
use std::process::{Command, Output};

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(git.success());
        Self { _dir: dir, root }
    }

    fn output(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("OXLINT_TSGOLINT_PATH")
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let output = self.output(args);
        let text = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        (output.status.code().unwrap(), text.replace('\\', "/"))
    }

    fn places(&self) -> Vec<String> {
        let output = self.output(&["lint", "--format", "json"]);
        let out = String::from_utf8(output.stdout).unwrap();
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let found = report["diagnostics"].as_array().unwrap();
        let mut places: Vec<String> = found
            .iter()
            .map(|item| {
                let rule = item["rule"].as_str().unwrap();
                let rule = rule.rsplit('/').next().unwrap();
                format!("{rule} {}:{}", item["line"], item["column"])
            })
            .collect();
        places.sort();
        places
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }
}

fn config(html: &str, rules: &str) -> String {
    format!(
        "[lint.javascript]\nplugins = []\n{html}\n[lint.javascript.categories]\ncorrectness = \"off\"\n\n[lint.javascript.rules]\n{rules}"
    )
}

const ON: &str = "html = true\n";
const PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <title>Shop</title>\n    <script>\n      let till = 3;\n      for (; till > 0; ) till -= 1;\n    </script>\n    <SCRIPT type=\"module\">debugger;</SCRIPT>\n  </head>\n  <body onclick=\"debugger\"></body>\n</html>\n";

#[test]
fn the_scripts_of_a_page_are_read_only_when_the_setting_asks_for_it() {
    let rules = "no-debugger = \"error\"\n\"biome/use-while\" = \"error\"\n";
    for (html, expected) in [
        ("", vec![]),
        ("html = false\n", vec![]),
        (ON, vec!["no-debugger 9:27", "use-while 7:7"]),
    ] {
        let config = config(html, rules);
        let repo = Repo::new(&[("rasp.toml", &config), ("a.js", ""), ("page.html", PAGE)]);
        assert_eq!(repo.places(), expected, "{html}");
    }
}

#[test]
fn a_fix_lands_inside_of_the_script() {
    let config = config(ON, "\"biome/use-while\" = \"error\"\n");
    let repo = Repo::new(&[("rasp.toml", &config), ("page.html", PAGE)]);
    let (code, out) = repo.run(&["lint", "--fix"]);
    assert_eq!(code, 0, "{out}");
    let expected = PAGE.replace("for (; till > 0; )", "while (till > 0)");
    assert_eq!(repo.read("page.html"), expected);
}

#[test]
fn data_and_templates_are_not_scripts() {
    let config = config(ON, "no-debugger = \"error\"\n");
    let page = "<script type=\"application/ld+json\">{ \"name\": 1 }</script>\n<script type=\"importmap\">{ \"imports\": {} }</script>\n<script type=\"text/x-template\"><p>debugger;</p></script>\n<!-- <script>debugger;</script> -->\n";
    let repo = Repo::new(&[("rasp.toml", &config), ("page.html", page)]);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("page.html"), "{out}");
}

#[test]
fn a_script_with_template_tags_is_named_and_makes_no_error() {
    let config = config(ON, "no-debugger = \"error\"\n");
    let page = "<script>\n  const title = {{ .Title | jsonify }};\n</script>\n<script>\n  debugger;\n</script>\n";
    let repo = Repo::new(&[("rasp.toml", &config), ("head.html", page)]);
    assert_eq!(repo.places(), ["no-debugger 5:3"]);
    let (_, out) = repo.run(&["lint"]);
    assert!(
        out.contains("head.html: 1 script with template tags such as `{{ }}` not checked"),
        "{out}"
    );
}

#[test]
fn importing_a_page_as_text_is_no_problem() {
    let config = format!(
        "{}\"import/default\" = \"error\"\n",
        config(ON, "").replace("plugins = []", "plugins = [\"import\"]")
    );
    let script = "import page from \"./page.html\";\n\nexport const text = page;\n";
    let repo = Repo::new(&[
        ("rasp.toml", &config),
        ("a.js", script),
        ("page.html", PAGE),
    ]);
    assert_eq!(repo.places(), Vec::<String>::new());
}

#[test]
fn moving_from_biome_keeps_the_scripts_and_styles_of_pages_checked() {
    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"suspicious\": { \"noDebugger\": \"error\" }, \"correctness\": { \"noUnknownUnit\": \"error\" } } } }\n";
    let page = PAGE.replace(
        "<title>",
        "<style>a { width: 1pixels; }</style>\n    <title>",
    );
    let repo = Repo::new(&[("biome.json", biome), ("page.html", &page)]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    assert_eq!(
        moved["lint"]["javascript"]["html"].as_bool(),
        Some(true),
        "{out}"
    );
    assert_eq!(
        moved["rules"]["css-unknown-unit"].as_str(),
        Some("error"),
        "{out}"
    );
    let off = biome.replacen(
        "{ ",
        "{ \"html\": { \"linter\": { \"enabled\": false } }, ",
        1,
    );
    let repo = Repo::new(&[("biome.json", &off), ("page.html", &page)]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    assert!(moved["lint"]["javascript"].get("html").is_none(), "{out}");
}

#[test]
fn the_scripts_of_a_page_know_the_names_of_each_other() {
    let rules = "no-undef = \"error\"\nno-unused-vars = \"error\"\n";
    let across = "<script>\n  function pay() {}\n  const price = 1;\n  const tip = 2;\n</script>\n<script>\n  pay();\n  price;\n</script>\n";
    let modules = "<script type=\"module\">\n  import { tea } from \"./tea.js\";\n  const price = 1;\n  function pay() {}\n</script>\n<script type=\"module\">\n  price;\n  cup;\n</script>\n";
    let repo = Repo::new(&[
        ("rasp.toml", &config(ON, rules)),
        ("tea.js", "export const tea = 1;\n"),
        ("across.html", across),
        ("modules.html", modules),
    ]);
    let expected = [
        "no-undef 7:3",
        "no-undef 8:3",
        "no-unused-vars 2:12",
        "no-unused-vars 3:9",
        "no-unused-vars 4:12",
        "no-unused-vars 4:9",
    ];
    assert_eq!(repo.places(), expected);
}

#[test]
fn moving_from_biome_names_the_json_of_pages_and_rules_that_read_types() {
    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"complexity\": { \"useArrayFind\": \"error\" }, \"suspicious\": { \"noDoubleEquals\": \"error\" } } } }\n";
    let page = "<script type=\"application/ld+json\">{}</script>\n";
    let repo = Repo::new(&[("biome.json", biome), ("page.html", page), ("a.ts", "")]);
    let (_, out) = repo.run(&["config", "migrate"]);
    assert!(
        out.contains("the JSON inside of `<script>` elements"),
        "{out}"
    );
    let needed = "its equal typescript/prefer-find reads types: add `oxlint-tsgolint` to the devDependencies, install it and run `rasp config migrate` again";
    assert!(
        out.contains("complexity/useArrayFind") && out.contains(needed),
        "{out}"
    );
    let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let javascript = moved["lint"]["javascript"].as_table().unwrap();
    assert!(!javascript.contains_key("type_aware"), "{out}");
    let equal: toml::Value =
        toml::from_str("options = [\"always\", { null = \"ignore\" }]\nlevel = \"error\"\n")
            .unwrap();
    assert_eq!(javascript["rules"]["eqeqeq"], equal, "{out}");
}

#[cfg(unix)]
#[test]
fn moving_from_biome_reads_types_when_the_package_for_it_is_there() {
    use std::os::unix::fs::PermissionsExt as _;
    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"complexity\": { \"useArrayFind\": \"error\" } } } }\n";
    let tool = "node_modules/.bin/tsgolint";
    let repo = Repo::new(&[
        ("biome.json", biome),
        (".gitignore", "node_modules\n"),
        ("a.ts", "export const a = 1;\n"),
        (tool, "#!/bin/sh\ncat > /dev/null\n"),
    ]);
    let rights = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(repo.root.join(tool), rights).unwrap();
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("useArrayFind with `type_aware = true`"),
        "{out}"
    );
    assert!(out.contains("every `rasp lint` takes longer"), "{out}");
    let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let javascript = moved["lint"]["javascript"].as_table().unwrap();
    assert_eq!(javascript["type_aware"].as_bool(), Some(true), "{out}");
    assert_eq!(
        javascript["rules"]["typescript/prefer-find"].as_str(),
        Some("error"),
        "{out}"
    );
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn every_type_that_a_browser_runs_is_read() {
    let config = config(ON, "no-debugger = \"error\"\n");
    for (kind, is_read) in [
        ("type", true),
        ("type=\"\"", true),
        ("TYPE=Module", true),
        ("type=\" text/javascript \"", true),
        ("type=\"text/ecmascript\"", true),
        ("type=\"application/x-javascript\"", true),
        ("type=\"text/javascript1.5\"", true),
        ("type=\" \"", false),
        ("type=\"text/javascript; charset=utf-8\"", false),
        ("type=\"text/babel\"", false),
    ] {
        let page = format!("<!doctype html>\n<script {kind}>\ndebugger;\n</script>\n");
        let repo = Repo::new(&[("rasp.toml", &config), ("a.js", ""), ("page.html", &page)]);
        let expected = if is_read {
            vec!["no-debugger 3:1"]
        } else {
            vec![]
        };
        assert_eq!(repo.places(), expected, "{kind}");
    }
}

#[test]
fn the_escape_that_keeps_a_script_open_is_not_useless() {
    let config = config(ON, "no-useless-escape = \"error\"\n");
    let page = "<script>\n  document.write(\"<script src='a.js'><\\/script>\");\n</script>\n";
    let repo = Repo::new(&[("rasp.toml", &config), ("page.html", page)]);
    let (code, out) = repo.run(&["lint", "--fix-suggestions"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.read("page.html"), page);
}

#[test]
fn a_script_of_data_hides_no_script_after_it() {
    let page = "<script type=\"application/json\">{}</script>\n<script>\n  debugger;\n</script>\n";
    let config = config(ON, "no-debugger = \"error\"\n");
    let repo = Repo::new(&[("rasp.toml", &config), ("page.html", page)]);
    assert_eq!(repo.places(), ["no-debugger 3:3"]);
}

#[test]
fn a_page_uses_its_names_in_handlers_and_in_scripts_that_are_not_checked() {
    let rules = "no-undef = \"error\"\nno-unused-vars = \"error\"\n";
    let page = "<script>\n  function pay() {}\n  function leave() {}\n  function shut() {}\n  function left() {}\n  const price = 1;\n</script>\n<button onclick=\"pay(price)\" title=\"left\" “=left>Pay</button>\n<a HREF='javascript:leave()'>Leave</a>\n<body onload = shut()>\n";
    let template = "<script>\n  var shop = {{ shop }};\n  size = 1;\n  shop.cup = till;\n</script>\n<script>\n  shop.name = size;\n  cup;\n  function till() {}\n  function tea() {}\n</script>\n";
    let repo = Repo::new(&[
        ("rasp.toml", &config(ON, rules)),
        ("page.html", page),
        ("template.html", template),
    ]);
    let expected = [
        "no-undef 8:3",
        "no-unused-vars 10:12",
        "no-unused-vars 5:12",
    ];
    assert_eq!(repo.places(), expected);
}

#[test]
fn a_page_uses_its_names_in_modules_and_attributes_that_are_not_checked() {
    let rules = "no-unused-vars = \"error\"\n";
    let script = "<script>\n  function pay() {}\n</script>\n";
    for (user, is_used) in [
        (
            "<script type=\"module\">const k = {{ key }}; pay(k);</script>",
            true,
        ),
        ("<script type=\"text/babel\">pay(<b />);</script>", true),
        (
            "<script type=\"application/json\">{ \"a\": \"pay\" }</script>",
            false,
        ),
        ("<div x-data=\"pay()\"></div>", true),
        ("<button @click=\"pay()\">Pay</button>", true),
        ("<button x-on:click=\"pay()\">Pay</button>", true),
        ("<button hx-on:click=\"pay()\">Pay</button>", true),
        ("<button title=\"pay\">Pay</button>", false),
    ] {
        let page = format!("{script}{user}\n");
        let repo = Repo::new(&[("rasp.toml", &config(ON, rules)), ("a.html", &page)]);
        let expected: &[&str] = if is_used {
            &[]
        } else {
            &["no-unused-vars 2:12"]
        };
        assert_eq!(repo.places(), expected, "{user}");
    }
}

fn places_behind(name: &str, before: &str) -> Vec<String> {
    let text = format!("{before}\n<script>\n  debugger;\n</script>\n");
    let config = config(ON, "no-debugger = \"error\"\n");
    Repo::new(&[("rasp.toml", &config), (name, &text)]).places()
}

fn only_place_behind(before: &str) -> [String; 1] {
    [format!("no-debugger {}:3", before.lines().count() + 2)]
}

#[test]
fn a_comment_or_an_end_in_another_form_hides_no_script() {
    for before in [
        "<script>tea = \"<!--\";</script>",
        "<!-- tea --!>",
        "<!-->",
        "<!--->",
        "<script src=tea.js></script >",
        "<script src=tea.js></script\n>",
    ] {
        let places = places_behind("a.html", before);
        assert_eq!(places, only_place_behind(before), "{before}");
    }
}

#[test]
fn text_that_is_no_markup_hides_no_script_and_holds_none() {
    for before in [
        "<title><!--</title>",
        "<textarea><script>debugger;</script></textarea>",
        "<TEXTAREA><!-- </TextArea >",
        "<style>a { content: \"<!--\"; }</style>",
        "<noscript><!-- <script>debugger;</script></noscript>",
        "<iframe srcdoc='<script>debugger;</script>'></iframe>",
        "<a title=\"<!--\">",
        "<a title = '<script>debugger;</script>'>",
        "<a href=it's title=\">\">",
        "<a href=?b=\" title=b>",
        "<script type=\"text/template\"><!-- <script>debugger;</script> --></script>",
        "<script><!-- tea(\"<script src=tea.js></script>\"); // --></script>",
        "<script>tea = \"<!--<script>\";</script>",
        "1 <2 <- <",
    ] {
        let places = places_behind("a.html", before);
        assert_eq!(places, only_place_behind(before), "{before}");
    }
}

#[test]
fn a_mark_of_a_comment_in_a_component_hides_no_script() {
    for before in [
        "<div title=\"<!--\">Tea</div>",
        "<div on:click={() => tea(\"<!--\")}>Tea</div>",
        "<script>\n  tea = \"<!--\";\n</script>",
        "<!-- tea --!>",
        "<style>\n  a { content: \"<!--\"; }\n</style>",
        "<!-- <script>debugger;</script> -->",
        "<p title=\"<script>debugger;</script>\">Tea</p>",
        "1 <!-- 2",
        "<a {",
    ] {
        for name in ["a.vue", "a.svelte", "a.astro"] {
            let places = places_behind(name, before);
            assert_eq!(places, only_place_behind(before), "{name}: {before}");
        }
    }
}

#[test]
fn a_name_of_an_element_in_running_text_hides_no_script() {
    for element in ["style", "title", "textarea"] {
        for before in [
            format!("{{/* the <{element}> below is global */}}"),
            format!("<code>{{\"<{element}>\"}}</code>"),
        ] {
            let text = format!(
                "---\n---\n{before}\n<script>\ndebugger;\n</script>\n<{element}>h1 {{}}</{element}>\n"
            );
            for name in ["a.vue", "a.svelte", "a.astro"] {
                let text = if name == "a.astro" {
                    text.clone()
                } else {
                    text.replace("---", "")
                };
                let config = config("", "no-debugger = \"error\"\n");
                let repo = Repo::new(&[("rasp.toml", &config), (name, &text)]);
                assert_eq!(repo.places(), ["no-debugger 5:1"], "{name}: {before}");
            }
        }
    }
}

#[test]
fn the_block_at_the_top_of_an_astro_file_may_end_beside_other_text() {
    let config = config("", "no-debugger = \"error\"\n");
    for (text, place) in [
        ("---\ndebugger;\n---<p>a</p>\n", "2:1"),
        ("---\ndebugger;\n--- <p>a</p>\n", "2:1"),
        ("---\ndebugger;\n---{a}\n", "2:1"),
        ("---\ndebugger; ---\n<p>a</p>\n", "2:1"),
        ("--- debugger; ---\n<p>a</p>\n", "1:5"),
        ("---\n// a --- b\ndebugger;\n---\n<p>a</p>\n", "3:1"),
        ("---\na = `\n--- b\n`;\ndebugger;\n---\n<p>a</p>\n", "5:1"),
    ] {
        let repo = Repo::new(&[("rasp.toml", &config), ("a.astro", text)]);
        assert_eq!(repo.places(), [format!("no-debugger {place}")], "{text}");
    }
}

#[test]
fn a_script_tag_that_closes_itself_hides_no_script_below_it() {
    let config = config("", "no-debugger = \"error\"\n");
    let text = "<script src=\"./a.js\" />\n<script>\ndebugger;\n</script>\n";
    for file in ["a.vue", "a.svelte", "a.astro"] {
        let repo = Repo::new(&[("rasp.toml", &config), (file, text)]);
        assert_eq!(repo.places(), ["no-debugger 3:1"], "{file}");
    }
}

#[test]
fn the_language_of_a_vue_script_is_read_from_its_own_attribute() {
    let config = config("", "no-debugger = \"error\"\n");
    for before in [
        "<script name=\"language-menu\" lang=\"ts\">\nlet tea: string;\n</script>",
        "<script data-lang=\"x\" lang=\"ts\">\nlet tea: string;\n</script>",
        "<script lang=\"coffee\">\ntea = -> 1\n</script>",
    ] {
        let text = format!("{before}\n<script setup lang=\"ts\">\ndebugger;\n</script>\n");
        let repo = Repo::new(&[("rasp.toml", &config), ("a.vue", &text)]);
        assert_eq!(repo.places(), ["no-debugger 5:1"], "{before}");
    }
}

#[test]
fn the_tag_of_a_script_in_a_component_may_span_several_lines() {
    let config = config("", "no-debugger = \"error\"\n");
    for name in ["a.vue", "a.svelte", "a.astro"] {
        for end in ["\n", "\r\n"] {
            let text = [
                "<script",
                "  lang=\"ts\"",
                ">",
                "debugger;",
                "</script>",
                "",
            ]
            .join(end);
            let repo = Repo::new(&[("rasp.toml", &config), (name, &text)]);
            assert_eq!(repo.places(), ["no-debugger 4:1"], "{name}: {end:?}");
        }
    }
}

#[test]
fn a_fix_may_leave_a_script_empty() {
    let config = config(ON, "no-debugger = \"error\"\n");
    let page = "<script>debugger;</script>\n<script>\n  shop();\n</script>\n";
    let repo = Repo::new(&[("rasp.toml", &config), ("page.html", page)]);
    let (code, out) = repo.run(&["lint", "--fix-suggestions"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.read("page.html"), page.replace("debugger;", ""));
}

#[test]
fn a_fix_may_leave_a_script_without_code() {
    for name in ["a.html", "a.vue"] {
        let repo = Repo::new(&[
            (
                "rasp.toml",
                &config("html = true\n", "no-debugger = \"error\"\n"),
            ),
            (name, "<script>debugger;</script>\n"),
        ]);
        let (code, out) = repo.run(&["lint", "--fix-suggestions"]);
        assert_eq!(code, 0, "{out}");
        let fixed = std::fs::read_to_string(repo.root.join(name)).unwrap();
        assert_eq!(fixed, "<script></script>\n", "{out}");
    }
}

#[test]
fn an_element_whose_name_only_starts_like_a_script_is_no_script() {
    let text = "<script-loader src=\"x\"></script-loader>\n<p>a</p>\n<script>debugger;</script>\n";
    for name in ["a.astro", "a.vue", "a.svelte", "a.html"] {
        let repo = Repo::new(&[
            (
                "rasp.toml",
                &config("html = true\n", "no-debugger = \"error\"\n"),
            ),
            (name, text),
        ]);
        assert_eq!(repo.places(), ["no-debugger 3:9"], "{name}");
    }
}

#[test]
fn a_name_that_is_set_beside_its_script_gets_no_const() {
    let rules = "prefer-const = \"error\"\nno-var = \"error\"\n";
    let config = config(ON, rules);
    let stays = [
        (
            "a.html",
            "<script>let tea = 2;</script>\n<p onclick=\"tea++\">Tea</p>\n",
        ),
        (
            "a.html",
            "<script>let tea = 2;</script>\n<script>[tea] = [3];</script>\n",
        ),
        (
            "a.html",
            "<script>let tea = 2;</script>\n<script type=\"text/babel\">tea = 3;</script>\n",
        ),
        (
            "a.astro",
            "---\nlet tea = 2;\n---\n<p>{[1].map(() => tea++)}</p>\n",
        ),
        (
            "a.astro",
            "---\nlet tea = 2;\n---\n<p>{tea += 1}</p>\n<script>let cup = 1; cup = 2;</script>\n",
        ),
    ];
    for (name, text) in stays {
        let repo = Repo::new(&[("rasp.toml", &config), (name, text)]);
        let (code, out) = repo.run(&["lint", "--fix"]);
        assert_eq!(code, 0, "{text}{out}");
        assert_eq!(repo.read(name), text);
    }
    let vue = |template: &str| {
        format!("<script setup>\nvar tea = 2;\n</script>\n<template>{template}</template>\n")
    };
    let svelte = |script: &str, markup: &str| format!("<script>\n{script}\n</script>\n{markup}\n");
    for (name, text, fixed) in [
        (
            "a.html",
            "<script>let tea = 2;</script>\n<p onclick=\"go(tea >= 1)\">Tea</p>\n".to_owned(),
            "const",
        ),
        (
            "a.astro",
            "---\nlet tea = 2;\n---\n<Cup tea={tea} />\n<script>let tea = 1; tea = 2;</script>\n"
                .to_owned(),
            "const",
        ),
        ("a.vue", vue("<p @click=\"tea++\" />"), "let"),
        ("a.vue", vue("<Cup v-model:size=\"tea\" />"), "let"),
        ("a.vue", vue("<p ref=\"tea\" />"), "let"),
        ("a.vue", vue("<p>green teas</p>"), "const"),
        (
            "a.svelte",
            svelte("var tea = 2;", "<p on:click={() => tea++} />"),
            "let",
        ),
        (
            "a.svelte",
            svelte("var tea = 2;", "<input bind:value={tea} />"),
            "let",
        ),
        (
            "a.svelte",
            svelte("var tea = 2;\nexport { tea };", ""),
            "let",
        ),
        (
            "a.svelte",
            svelte("var tea = 2;", "<p>green teas</p>"),
            "const",
        ),
    ] {
        let repo = Repo::new(&[("rasp.toml", &config), (name, &text)]);
        drop(repo.run(&["lint", "--fix"]));
        let old = if text.contains("var tea") {
            "var"
        } else {
            "let"
        };
        let wanted = text.replacen(&format!("{old} tea"), &format!("{fixed} tea"), 1);
        assert_eq!(repo.read(name), wanted);
    }
}

#[test]
fn a_script_in_another_language_is_not_read_as_javascript() {
    let page = "<script language=\"VBScript\">\n  Dim till\n</script>\n<script LANGUAGE=\"JavaScript1.2\">debugger;</script>\n";
    let settings = config(ON, "no-debugger = \"error\"\n");
    let repo = Repo::new(&[("rasp.toml", &settings), ("a.html", page)]);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(repo.places(), ["no-debugger 4:34"], "{out}");
}

#[test]
fn an_ending_in_capitals_is_linted_like_the_same_ending() {
    let settings = config(
        ON,
        "no-debugger = \"error\"\n\"biome/use-while\" = \"error\"\n",
    );
    let script = "debugger;\nfor (; 1 > 2; ) {}\n";
    let page = format!("<script>\n{script}</script>\n");
    let typed = format!("export type Shop = 1;\n{script}");
    let files = [
        ("rasp.toml", &*settings),
        ("small.js", "export {};\n"),
        ("A.JS", script),
        ("web/B.Mjs", script),
        ("C.TS", &typed),
        ("INDEX.HTML", &page),
        ("D.Vue", &page),
    ];
    let (code, out) = Repo::new(&files).run(&["lint", "--format", "concise"]);
    assert_eq!(code, 1, "{out}");
    for place in [
        "A.JS:1",
        "web/B.Mjs:1",
        "C.TS:2",
        "INDEX.HTML:2",
        "D.Vue:2",
        "A.JS:2",
        "C.TS:3",
        "INDEX.HTML:3",
    ] {
        assert!(out.contains(place), "{place}: {out}");
    }
}

#[test]
fn an_ending_in_capitals_that_no_linter_reads_is_named() {
    let files = [
        ("rasp.toml", ""),
        ("a.js", "export {};\n"),
        ("RUN.SH", "echo $1\n"),
        ("old/TILL.PY", "import os\n"),
        ("README.TXT", "Tea\n"),
    ];
    let repo = Repo::new(&files);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 0, "{out}");
    for name in ["RUN.SH", "old/TILL.PY"] {
        assert!(out.contains(name), "{out}");
    }
    assert!(out.contains("ending in capitals"), "{out}");
    assert!(!out.contains("README.TXT"), "{out}");
    assert_eq!(repo.run(&["lint", "--strict"]).0, 2);
}
