use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Run {
    fn both(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

fn rasp(dir: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    Run {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn compact(dir: &Path, args: &[&str]) -> Run {
    let mut all = vec!["check", "--format", "compact"];
    all.extend_from_slice(args);
    rasp(dir, &all)
}

const EXAMPLES: [(&str, &str, &str); 41] = [
    (
        "html-access-key",
        "<button type=\"button\" accesskey=\"s\">Save</button>",
        "<button type=\"button\">Save</button>",
    ),
    (
        "html-alt-text",
        "<img src=\"tea.png\">",
        "<img src=\"tea.png\" alt=\"green tea\">",
    ),
    (
        "html-ambiguous-anchor-text",
        "<a href=\"/prices\">click here</a>",
        "<a href=\"/prices\">See the prices</a>",
    ),
    (
        "html-anchor-content",
        "<a href=\"/prices\"></a>",
        "<a href=\"/prices\">Prices</a>",
    ),
    (
        "html-aria-activedescendant-with-tabindex",
        "<div aria-activedescendant=\"first\"></div>",
        "<div aria-activedescendant=\"first\" tabindex=\"0\"></div>",
    ),
    (
        "html-aria-hidden-on-focusable",
        "<button type=\"button\" aria-hidden=\"true\">Save</button>",
        "<button type=\"button\">Save</button>",
    ),
    (
        "html-aria-props-for-role",
        "<span role=\"checkbox\">Tea</span>",
        "<span role=\"checkbox\" aria-checked=\"false\">Tea</span>",
    ),
    (
        "html-aria-props-supported-by-role",
        "<a href=\"/prices\" aria-checked=\"true\">Prices</a>",
        "<a href=\"/prices\">Prices</a>",
    ),
    (
        "html-aria-unsupported-elements",
        "<meta charset=\"utf-8\" role=\"meta\">",
        "<meta charset=\"utf-8\">",
    ),
    (
        "html-autofocus",
        "<input type=\"text\" autofocus>",
        "<input type=\"text\">",
    ),
    (
        "html-button-type",
        "<button>Save</button>",
        "<button type=\"button\">Save</button>",
    ),
    (
        "html-distracting-elements",
        "<marquee>Sale</marquee>",
        "<p>Sale</p>",
    ),
    (
        "html-duplicate-attributes",
        "<p class=\"a\" class=\"b\">Tea</p>",
        "<p class=\"a b\">Tea</p>",
    ),
    (
        "html-focusable-interactive",
        "<div role=\"button\">Save</div>",
        "<div role=\"button\" tabindex=\"0\">Save</div>",
    ),
    (
        "html-header-scope",
        "<div scope=\"col\">Price</div>",
        "<table><tr><th scope=\"col\">Price</th></tr></table>",
    ),
    ("html-heading-content", "<h1></h1>", "<h1>Prices</h1>"),
    (
        "html-html-lang",
        "<html><body>Tea</body></html>",
        "<html lang=\"en\"><body>Tea</body></html>",
    ),
    (
        "html-iframe-sandbox",
        "<iframe src=\"/map\" title=\"Map\"></iframe>",
        "<iframe src=\"/map\" title=\"Map\" sandbox></iframe>",
    ),
    (
        "html-iframe-title",
        "<iframe src=\"/map\"></iframe>",
        "<iframe src=\"/map\" title=\"Map\"></iframe>",
    ),
    (
        "html-interactive-element-to-noninteractive-role",
        "<button type=\"button\" role=\"img\">Save</button>",
        "<button type=\"button\">Save</button>",
    ),
    (
        "html-key-with-click-events",
        "<div onclick=\"open()\">Prices</div>",
        "<div onclick=\"open()\" onkeydown=\"open()\">Prices</div>",
    ),
    (
        "html-key-with-mouse-events",
        "<div onmouseover=\"open()\">Prices</div>",
        "<div onmouseover=\"open()\" onfocus=\"open()\">Prices</div>",
    ),
    (
        "html-label-without-control",
        "<label>Name</label>",
        "<label>Name <input type=\"text\"></label>",
    ),
    (
        "html-media-caption",
        "<video src=\"tea.mp4\"></video>",
        "<video src=\"tea.mp4\"><track kind=\"captions\" src=\"tea.vtt\"></video>",
    ),
    (
        "html-noninteractive-element-interactions",
        "<h2 onclick=\"open()\">Prices</h2>",
        "<h2>Prices</h2>",
    ),
    (
        "html-noninteractive-element-to-interactive-role",
        "<h2 role=\"button\">Prices</h2>",
        "<h2>Prices</h2>",
    ),
    (
        "html-noninteractive-tabindex",
        "<p tabindex=\"0\">Prices</p>",
        "<p>Prices</p>",
    ),
    (
        "html-positive-tabindex",
        "<button type=\"button\" tabindex=\"3\">Save</button>",
        "<button type=\"button\" tabindex=\"0\">Save</button>",
    ),
    (
        "html-redundant-alt",
        "<img src=\"tea.png\" alt=\"photo of tea\">",
        "<img src=\"tea.png\" alt=\"green tea\">",
    ),
    (
        "html-redundant-roles",
        "<button type=\"button\" role=\"button\">Save</button>",
        "<button type=\"button\">Save</button>",
    ),
    (
        "html-script-url",
        "<a href=\"javascript:open()\">Prices</a>",
        "<a href=\"/prices\">Prices</a>",
    ),
    (
        "html-semantic-elements",
        "<div role=\"navigation\">Prices</div>",
        "<nav>Prices</nav>",
    ),
    (
        "html-static-element-interactions",
        "<div onclick=\"open()\">Prices</div>",
        "<button type=\"button\" onclick=\"open()\">Prices</button>",
    ),
    (
        "html-svg-without-title",
        "<svg><path d=\"M0 0\"></path></svg>",
        "<svg><title>Tea</title><path d=\"M0 0\"></path></svg>",
    ),
    (
        "html-sync-scripts",
        "<script src=\"/shop.js\"></script>",
        "<script src=\"/shop.js\" defer></script>",
    ),
    (
        "html-valid-anchor",
        "<a href=\"#\">Prices</a>",
        "<a href=\"/prices\">Prices</a>",
    ),
    (
        "html-valid-aria-props",
        "<input type=\"text\" aria-labell=\"Name\">",
        "<input type=\"text\" aria-label=\"Name\">",
    ),
    (
        "html-valid-aria-role",
        "<div role=\"range\">Tea</div>",
        "<div role=\"status\">Tea</div>",
    ),
    (
        "html-valid-aria-values",
        "<span role=\"checkbox\" aria-checked=\"maybe\">Tea</span>",
        "<span role=\"checkbox\" aria-checked=\"true\">Tea</span>",
    ),
    (
        "html-valid-autocomplete",
        "<input type=\"text\" autocomplete=\"nme\">",
        "<input type=\"text\" autocomplete=\"name\">",
    ),
    (
        "html-valid-lang",
        "<html lang=\"lorem\"><body>Tea</body></html>",
        "<html lang=\"en\"><body>Tea</body></html>",
    ),
];

fn rules(ids: &[&str]) -> String {
    let lines = ids.iter().map(|id| format!("{id} = \"error\"\n"));
    format!(
        "preset = \"none\"\n\n[rules]\n{}",
        lines.collect::<String>()
    )
}

fn ids(run: &Run) -> Vec<String> {
    let found = run.stdout.lines().filter_map(|line| {
        let (_, rest) = line.split_once("error [")?;
        Some(rest.split_once(']')?.0.to_owned())
    });
    let mut found: Vec<String> = found.collect();
    found.dedup();
    found
}

#[test]
fn every_rule_finds_its_example_and_nothing_in_the_repaired_one() {
    let mut wrong = Vec::new();
    for (id, bad, good) in EXAMPLES {
        let config = rules(&[id]);
        let files = [
            ("rasp.toml", &*config),
            ("bad.html", bad),
            ("good.html", good),
        ];
        let run = compact(project(&files).path(), &[]);
        if run.code != Some(1) || ids(&run) != [id] || run.stdout.contains("good.html") {
            wrong.push(format!("{id}: {}", run.both()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const OFF_IN_STRICT: [&str; 3] = [
    "html-iframe-sandbox",
    "html-noninteractive-element-interactions",
    "html-sync-scripts",
];

fn all_examples(config: &str) -> Run {
    let mut files = vec![("rasp.toml".to_owned(), config.to_owned())];
    for (id, bad, _) in EXAMPLES {
        files.push((format!("{id}.html"), bad.to_owned()));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    compact(project(&files).path(), &[])
}

#[test]
fn the_rules_are_off_until_they_are_named_or_the_preset_is_strict() {
    let run = all_examples("preset = \"recommended\"\n");
    assert!(!run.stdout.contains("[html-"), "{}", run.both());

    let run = all_examples("preset = \"strict\"\n");
    for (id, _, _) in EXAMPLES {
        let is_found = run.stdout.lines().any(|line| {
            line.starts_with(&format!("{id}.html:")) && line.contains(&format!("[{id}]"))
        });
        assert_eq!(
            is_found,
            !OFF_IN_STRICT.contains(&id),
            "{id}: {}",
            run.both()
        );
    }
    for id in OFF_IN_STRICT {
        let is_named = run.stdout.contains(&format!("[{id}]"));
        assert!(!is_named, "{id}: {}", run.both());
    }
}

#[test]
fn a_named_element_is_forbidden() {
    let config = "preset = \"none\"\n\n[rules.html-restricted-elements]\nlevel = \"error\"\nelements = { center = \"Use CSS.\" }\n";
    let files = [
        ("rasp.toml", config),
        ("a.html", "<center>Tea</center>\n"),
        ("b.html", "<p>Tea</p>\n"),
    ];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(ids(&run), ["html-restricted-elements"], "{}", run.both());
    assert!(run.stdout.starts_with("a.html:1:"), "{}", run.both());
}

#[test]
fn the_options_keep_their_names_in_snake_case() {
    let config = "preset = \"none\"\n\n[rules.html-valid-aria-role]\nlevel = \"error\"\nallow_invalid_roles = [\"shelf\"]\n";
    let text = "<div role=\"shelf\">Tea</div>\n<div role=\"range\">Tea</div>\n";
    let run = compact(
        project(&[("rasp.toml", config), ("a.html", text)]).path(),
        &[],
    );
    assert_eq!(run.stdout.matches("error [").count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.html:2:"), "{}", run.both());
}

#[test]
fn an_element_on_the_list_may_repeat_its_role() {
    let config = "preset = \"none\"\n\n[rules.html-redundant-roles]\nlevel = \"error\"\nignore_elements = [\"button\"]\n";
    let text = "<button type=\"button\" role=\"button\">Save</button>\n<nav role=\"navigation\">Shop</nav>\n";
    let run = compact(
        project(&[("rasp.toml", config), ("a.html", text)]).path(),
        &[],
    );
    assert_eq!(run.stdout.matches("error [").count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.html:2:"), "{}", run.both());
}

#[test]
fn a_comment_silences_one_place() {
    let config = rules(&["html-alt-text"]);
    for comment in [
        "<!-- rasp-ignore-next-line html-alt-text -->",
        "<!-- biome-ignore lint/a11y/useAltText: a test -->",
    ] {
        let text = format!("{comment}\n<img src=\"a.png\">\n\n<img src=\"b.png\">\n");
        let run = compact(
            project(&[("rasp.toml", &config), ("a.html", &text)]).path(),
            &[],
        );
        assert!(run.stdout.contains("a.html:4:"), "{}", run.both());
        assert!(
            !run.stdout.contains("a.html:2:"),
            "{comment}: {}",
            run.both()
        );
    }
}

#[test]
fn other_markup_is_left_alone() {
    let all: Vec<&str> = EXAMPLES.iter().map(|(id, ..)| *id).collect();
    let config = rules(&all);
    let files = [
        ("rasp.toml", &*config),
        ("a.vue", "<template>\n  <img src=\"a.png\">\n</template>\n"),
        ("a.xml", "<shop><img src=\"a.png\"/></shop>\n"),
    ];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

const JSON: &str = "preset = \"none\"\n\n[rules]\njson-duplicate-dependencies = \"error\"\njson-empty-object-keys = \"error\"\njson-required-scripts = { level = \"error\", required_scripts = [\"test\"] }\njson-untrusted-licenses = { level = \"error\", allow = [\"MIT\"] }\n";

#[test]
fn a_package_file_is_read_by_four_rules() {
    let bad = "{\n  \"scripts\": { \"\": \"tea\" },\n  \"dependencies\": { \"cups\": \"1.0.0\" },\n  \"devDependencies\": { \"cups\": \"1.0.0\", \"pots\": \"1.0.0\" }\n}\n";
    let good = "{\n  \"scripts\": { \"test\": \"tea\" },\n  \"dependencies\": { \"cups\": \"1.0.0\" }\n}\n";
    let cups = "{ \"name\": \"cups\", \"version\": \"1.0.0\", \"license\": \"MIT\" }\n";
    let pots = "{ \"name\": \"pots\", \"version\": \"1.0.0\", \"license\": \"Nobody-1.0\" }\n";
    let files = [
        ("rasp.toml", JSON),
        ("package.json", bad),
        ("shop/package.json", good),
        ("node_modules/cups/package.json", cups),
        ("node_modules/pots/package.json", pots),
    ];
    let run = compact(project(&files).path(), &[]);
    let mut found = ids(&run);
    found.sort();
    found.dedup();
    assert_eq!(
        found,
        [
            "json-duplicate-dependencies",
            "json-empty-object-keys",
            "json-required-scripts",
            "json-untrusted-licenses",
        ],
        "{}",
        run.both()
    );
    assert!(!run.stdout.contains("shop/"), "{}", run.both());
}

#[test]
fn a_license_that_is_not_free_is_refused_when_asked() {
    for (option, code) in [("", 0), ("require_fsf_libre = true\n", 1)] {
        let config = format!(
            "preset = \"none\"\n\n[rules.json-untrusted-licenses]\nlevel = \"error\"\n{option}"
        );
        let dir = project(&[
            ("rasp.toml", &config),
            (
                "package.json",
                "{ \"dependencies\": { \"cups\": \"1\" } }\n",
            ),
            (
                "node_modules/cups/package.json",
                "{ \"name\": \"cups\", \"license\": \"JSON\" }\n",
            ),
        ]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(code), "{}", run.both());
    }
}

#[cfg(unix)]
#[test]
fn the_license_of_a_linked_package_is_not_read() {
    let config = "preset = \"none\"\n\n[rules]\njson-untrusted-licenses = \"error\"\n";
    let shop = "{\n  \"dependencies\": {\n    \"cups\": \"1.0.0\",\n    \"@tea/pots\": \"1.0.0\",\n    \"till\": \"1.0.0\"\n  }\n}\n";
    let dir = project(&[
        ("rasp.toml", config),
        ("package.json", shop),
        ("node_modules/cups/package.json", "{ \"name\": \"cups\" }\n"),
        (
            "packages/pots/package.json",
            "{ \"name\": \"@tea/pots\" }\n",
        ),
        (
            "node_modules/.store/till/package.json",
            "{ \"name\": \"till\" }\n",
        ),
        ("node_modules/@tea/.keep", ""),
    ]);
    let modules = dir.path().join("node_modules");
    std::os::unix::fs::symlink("../../packages/pots", modules.join("@tea/pots")).unwrap();
    std::os::unix::fs::symlink(".store/till", modules.join("till")).unwrap();
    let run = compact(dir.path(), &[]);
    assert_eq!(ids(&run), ["json-untrusted-licenses"], "{}", run.both());
    assert!(run.stdout.contains("package.json:3:5"), "{}", run.both());
}

#[test]
fn json_with_comments_and_lists_of_lines_can_be_read() {
    let files = [
        ("rasp.toml", JSON),
        (
            "tsconfig.json",
            "{\n  // Tea\n  \"include\": [\"src\",],\n}\n",
        ),
        ("a.jsonc", "{\n  // Tea\n  \"cups\": 1\n}\n"),
        ("a.jsonl", "{}\n{}\n"),
    ];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn the_styles_of_a_page_are_read_with_the_css_rules() {
    let config = rules(&["css-unknown-unit"]);
    let page = "<html>\n  <style>\n    a { width: 1pixels; }\n  </style>\n  <STYLE media=\"print\">a { width: 2pixels; }</STYLE>\n  <style lang=\"scss\">a { width: 3pixels; }</style>\n  <p style=\"width: 4pixels\">Tea</p>\n</html>\n";
    let run = compact(
        project(&[("rasp.toml", &config), ("a.html", page)]).path(),
        &[],
    );
    assert_eq!(run.stdout.matches("error [").count(), 3, "{}", run.both());
    assert!(run.stdout.contains("a.html:7:21: error"), "{}", run.both());
    assert!(run.stdout.contains("a.html:3:17: error"), "{}", run.both());
    assert!(run.stdout.contains("a.html:5:36: error"), "{}", run.both());
}

#[test]
fn a_style_with_template_tags_is_named_and_makes_no_error() {
    let config = rules(&["css-unknown-unit"]);
    let page = "<style>\n  a { color: {{ .Color }}; }\n</style>\n";
    let run = compact(
        project(&[("rasp.toml", &config), ("a.html", page)]).path(),
        &[],
    );
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert!(run.stdout.contains("is not checked"), "{}", run.both());
}

#[test]
fn white_space_before_the_equals_sign_does_not_hide_a_style() {
    let config = rules(&["css-unknown-unit"]);
    for space in ["", " ", "  ", "\t", "\n"] {
        let page = format!("<p STYLE{space}=\"width: 4pixels\">Tea</p>\n");
        let run = compact(
            project(&[("rasp.toml", &config), ("a.html", &page)]).path(),
            &[],
        );
        assert_eq!(ids(&run), ["css-unknown-unit"], "{space:?}{}", run.both());
    }
}

#[test]
fn fix_changes_nothing_that_a_rule_of_biome_only_suggests() {
    let page = "<marquee>Sale: <a href=\"/sale\">30% off</a></marquee>\n<button type=\"button\" accesskey=\"s\" aria-labell=\"Save\">S</button>\n<h2 role=\"button\" tabindex=\"3\">Prices</h2>\n";
    let style = "a {\n  color: red !important;\n}\n";
    let rules = [
        "html-distracting-elements",
        "html-access-key",
        "html-valid-aria-props",
        "html-noninteractive-element-to-interactive-role",
        "html-positive-tabindex",
        "css-important-styles",
    ];
    let config: String = rules.map(|rule| format!("{rule} = \"error\"\n")).concat();
    let dir = project(&[
        (
            "rasp.toml",
            &format!("preset = \"none\"\n\n[rules]\n{config}"),
        ),
        ("page.html", page),
        ("app.css", style),
    ]);
    let run = compact(dir.path(), &["--fix"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    for rule in rules {
        assert!(run.stdout.contains(&format!("[{rule}]")), "{}", run.both());
    }
    for (name, text) in [("page.html", page), ("app.css", style)] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            text
        );
    }
}

#[test]
fn another_license_of_an_installed_package_is_seen_in_the_next_run() {
    let config = "preset = \"none\"\n\n[rules]\njson-untrusted-licenses = \"error\"\n";
    let manifest = |license: &str| {
        format!("{{ \"name\": \"cups\", \"version\": \"1.0.0\", \"license\": \"{license}\" }}\n")
    };
    let dir = project(&[
        ("rasp.toml", config),
        (
            "package.json",
            "{\n  \"dependencies\": { \"cups\": \"1.0.0\" }\n}\n",
        ),
        ("node_modules/cups/package.json", &manifest("MIT")),
    ]);
    let cache = tempfile::tempdir().unwrap();
    let check = || {
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["check", "--format", "compact"])
            .current_dir(dir.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    for _ in 0..2 {
        assert!(!check().contains("json-untrusted-licenses"));
    }
    let installed = dir.path().join("node_modules/cups/package.json");
    std::fs::write(installed, manifest("Nobody-1.0")).unwrap();
    let after = check();
    assert!(after.contains("json-untrusted-licenses"), "{after}");
}

#[test]
fn the_licenses_of_a_project_are_read_from_any_folder() {
    let config = "preset = \"none\"\n\n[rules]\njson-untrusted-licenses = \"error\"\n";
    let dir = project(&[
        ("rasp.toml", config),
        (
            "package.json",
            "{\n  \"dependencies\": { \"cups\": \"1.0.0\" }\n}\n",
        ),
        ("node_modules/cups/package.json", "{ \"name\": \"cups\" }\n"),
    ]);
    let elsewhere = tempfile::tempdir().unwrap();
    let shop = dir.path().to_string_lossy();
    let run = compact(elsewhere.path(), &[&*shop]);
    assert_eq!(ids(&run), ["json-untrusted-licenses"], "{}", run.both());
}

#[test]
fn comments_in_json_are_left_to_the_rule_for_the_syntax() {
    let config = "preset = \"none\"\n\n[rules]\njson-empty-object-keys = \"error\"\njson-syntax = \"error\"\n";
    let text = "{\n  // Tea\n  \"cups\": 1,\n}\n";
    let files = [
        ("rasp.toml", config),
        ("appsettings.json", text),
        ("cspell.json", text),
        (".swcrc", text),
        (".mocharc.json", text),
    ];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn json_that_cannot_be_searched_for_repeated_keys_is_named() {
    let config =
        "preset = \"none\"\n\n[rules]\njson-duplicate-keys = \"error\"\njson-syntax = \"error\"\n";
    let deep = format!(
        "{}{{\"a\": 1, \"a\": 2}}{}\n",
        "{\"b\": ".repeat(600),
        "}".repeat(600)
    );
    let files = [
        ("rasp.toml", config),
        ("deep.json", &*deep),
        ("half.json", "{\"b\": \"\\ud800\", \"a\": 1, \"a\": 2}\n"),
    ];
    let run = compact(project(&files).path(), &[]);
    for name in ["deep.json", "half.json"] {
        assert!(run.stdout.contains(name), "{name}: {}", run.both());
    }
}

#[test]
fn valid_json_that_cannot_be_searched_for_repeated_keys_makes_no_error() {
    let nested = format!("{}{}\n", "[".repeat(600), "]".repeat(600));
    let files = [
        ("half.json", "{ \"b\": \"\\ud800\" }\n"),
        ("deep.json", &*nested),
    ];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let told = "warning [json-duplicate-keys] not checked for repeated keys: ";
    assert_eq!(run.stdout.matches(told).count(), 2, "{}", run.both());
}

#[test]
fn a_settings_file_with_comments_that_cannot_be_read_is_named() {
    let broken = "{ // tea\n  \"strict\": true,, \"strict\": false\n}\n";
    let files = [
        ("tsconfig.json", broken),
        ("a.jsonc", broken),
        ("b.json5", "{ a: +.5 }\n"),
        ("good.jsonc", "{ // tea\n  \"strict\": true,\n}\n"),
    ];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    for name in ["tsconfig.json:2:18", "a.jsonc:2:18"] {
        let told = format!("{name}: error [json-syntax] invalid JSON: ");
        assert!(run.stdout.contains(&told), "{}", run.both());
    }
    assert_eq!(run.stdout.lines().count(), 3, "{}", run.both());
    let off = ("rasp.toml", "[rules]\njson-syntax = \"off\"\n");
    let run = compact(project(&[&files[..], &[off]].concat()).path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    for name in ["tsconfig.json:2:18", "a.jsonc:2:18"] {
        let told = format!("{name}: warning [json-duplicate-keys] not checked");
        assert!(run.stdout.contains(&told), "{}", run.both());
    }
}

#[test]
fn a_settings_file_that_does_not_parse_beside_its_comments_is_an_error() {
    for (name, text) in [
        ("tsconfig.json", "{ \"a\": }\n"),
        ("tsconfig.build.json", "{ \"a\": 1 \"b\": 2 }\n"),
        ("a.jsonc", "{ \"a\": [1, 2 }\n"),
        ("shop.code-workspace", "{ 'folders': [] }\n"),
        (".devcontainer/devcontainer.json", "{ \"a\": 1 } }\n"),
        (".eslintrc.json", "{ \"rules\": { \"semi\": .5 } }\n"),
        ("TSCONFIG.JSON", "{ a: 1 }\n"),
        ("a.json5", "{ a: 1 b: 2 }\n"),
        (".babelrc", "{ presets: [ }\n"),
    ] {
        let run = compact(project(&[(name, text)]).path(), &[]);
        assert_eq!(run.code, Some(1), "{name}: {}", run.both());
        let found = run.stdout.matches("error [json-syntax] invalid JSON: ");
        assert_eq!(found.count(), 1, "{name}: {}", run.both());
    }
}

#[test]
fn a_settings_file_that_its_program_reads_is_no_error() {
    let text = "\u{feff}// Tea\r\n{\r\n  /* cups */ \"a\": [1, 2,], // last\r\n  \"\\ud83d\": \"\\ud83c\\udf75 \\\\ud83c\", \"url\": \"http://tea\",\r\n}\r\n";
    let json5 =
        "// Tea\n{ a: 'x\\\ny', b: +.5, c: 0xF, d: [Infinity, -5.,], \u{e9}: \"\\x41\", }\n";
    let deep = format!("{}{}\n", "[".repeat(600), "]".repeat(600));
    let mut files = vec![
        ("a.json5", json5),
        ("empty.json5", ""),
        (".babelrc", "{ 'presets': ['env'] }\n"),
        ("deep.jsonc", &deep),
        ("blank.jsonc", "\n"),
        ("note.jsonc", "// Tea\n"),
        ("empty.code-workspace", ""),
        ("web/tsconfig.json", ""),
    ];
    for name in [
        "tsconfig.json",
        "jsconfig.json",
        "tsconfig.node.json",
        "a.jsonc",
        "shop.code-workspace",
        ".devcontainer/devcontainer.json",
        ".eslintrc.json",
        ".vscode/settings.json",
        ".swcrc",
        "turbo.json",
    ] {
        files.push((name, text));
    }
    let run = compact(project(&files).path(), &["--rule", "json-syntax"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn a_page_that_cannot_be_read_is_named_and_makes_no_error() {
    let config = rules(&["html-alt-text"]);
    for page in [
        "<ul>\n  <li>green\n  <li>black\n</ul>\n",
        "<div {% if sale %}class=\"sale\"{% endif %}>Tea</div>\n",
    ] {
        let files = [("rasp.toml", &*config), ("a.html", page)];
        let run = compact(project(&files).path(), &[]);
        assert_eq!(run.code, Some(0), "{}", run.both());
        assert!(run.stdout.contains("is not checked"), "{}", run.both());
    }
}

#[test]
fn elements_that_html_does_not_have_can_be_left_out() {
    let config = "preset = \"none\"\n\n[rules.html-valid-aria-role]\nlevel = \"error\"\nignore_non_dom = true\n";
    let text = "<tea-shelf role=\"shelf\">Tea</tea-shelf>\n<div role=\"shelf\">Tea</div>\n";
    let run = compact(
        project(&[("rasp.toml", config), ("a.html", text)]).path(),
        &[],
    );
    assert_eq!(run.stdout.matches("error [").count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.html:2:"), "{}", run.both());
}

#[test]
fn a_style_with_character_references_makes_no_error() {
    let config = rules(&["css-unknown-unit"]);
    let page = "<p style=\"font-family: &quot;Tea Sans&quot;\">Tea</p>\n";
    let run = compact(
        project(&[("rasp.toml", &config), ("a.html", page)]).path(),
        &[],
    );
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert!(run.stdout.contains("is not checked"), "{}", run.both());
}

#[test]
fn an_ending_in_capitals_is_the_same_ending() {
    let config = rules(&[
        "html-button-type",
        "css-unknown-unit",
        "json-empty-object-keys",
    ]);
    let page = "<style>a { width: 1pixels; }</style>\n<button>Tea</button>\n";
    let dir = project(&[
        ("rasp.toml", &config),
        ("INDEX.HTML", page),
        ("old.Htm", page),
        ("LOG.JSONL", "{}\n{}\n"),
    ]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.stdout.matches("error [").count(), 4, "{}", run.both());
    assert!(!run.stdout.contains("LOG.JSONL"), "{}", run.both());
}

#[test]
fn a_fix_does_not_end_the_style_element_it_is_in() {
    let config = rules(&["css-useless-escape-in-string"]);
    let page = |letter: &str| {
        format!(
            "<style>a {{ content: \"<\\/style>\"; }} b {{ content: \"{letter}\"; }}</style>\n<svg><style>a {{ content: \"]\\]>\"; }}</style></svg>\n"
        )
    };
    let dir = project(&[("rasp.toml", &config), ("a.html", &page("\\g"))]);
    drop(compact(dir.path(), &["--fix"]));
    let fixed = std::fs::read_to_string(dir.path().join("a.html")).unwrap();
    assert_eq!(fixed, page("g"));
}

#[test]
fn a_style_element_of_another_type_is_no_css() {
    let config = rules(&["css-unknown-unit"]);
    let page = "<style type=\"text/less\">\n@a: 1;\n.b { .c; }\n</style>\n<style type=\"TEXT/CSS\">a { width: 1pixels; }</style>\n";
    let run = compact(
        project(&[("rasp.toml", &config), ("a.html", page)]).path(),
        &[],
    );
    assert_eq!(run.stdout.matches("error [").count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.html:5:"), "{}", run.both());
}

#[test]
fn a_byte_mark_moves_no_finding_in_a_page() {
    let config = rules(&["css-unknown-unit"]);
    let page = "<p>Tea</p>\n<p style=\"width: 1pixels\">Tea</p>\n<style>\na { width: 1pixels; }\n</style>\n";
    let found = |page: &str| {
        let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
        let lines = compact(dir.path(), &[]).stdout;
        let of_page = lines.lines().filter(|line| line.starts_with("a.html:"));
        of_page.map(str::to_owned).collect::<Vec<_>>()
    };
    let plain = found(page);
    assert_eq!(plain.len(), 2, "{plain:?}");
    assert!(plain[0].starts_with("a.html:2:19: error"), "{plain:?}");
    assert!(plain[1].starts_with("a.html:4:13: error"), "{plain:?}");
    assert_eq!(found(&format!("\u{feff}{page}")), plain);
}

#[test]
fn a_style_in_a_drawing_is_read_as_xml_and_a_type_without_a_value_is_css() {
    let config = rules(&["css-unknown-unit"]);
    let css = "a { width: 1pixels; }";
    let page = format!(
        "<svg><style><![CDATA[ {css} ]]></style></svg>\n<svg><g><style>.b {{ font-family: &quot;Tea Sans&quot; }}</style></g></svg>\n<style type>{css}</style>\n"
    );
    let dir = project(&[("rasp.toml", &config), ("a.html", &page)]);
    let run = compact(dir.path(), &[]);
    assert!(!run.stdout.contains("invalid CSS"), "{}", run.both());
    assert!(run.stdout.contains("a.html:1:35: error"), "{}", run.both());
    assert!(
        run.stdout.contains("a.html:2:16: warning"),
        "{}",
        run.both()
    );
    assert!(run.stdout.contains("a.html:3:25: error"), "{}", run.both());
    assert_eq!(run.stdout.matches("error [").count(), 2, "{}", run.both());
}

#[test]
fn a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml() {
    let config = rules(&["css-unknown-unit"]);
    let page = "<svg><style><!-- .a { width: 1pixels } -->\n.b { width: 2pixels; }</style></svg>\n<svg><style>.a &gt; .b { fill: red }</style></svg>\n";
    let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
    let run = compact(dir.path(), &[]);
    assert!(!run.stdout.contains("invalid CSS"), "{}", run.both());
    assert!(run.stdout.contains("a.html:2:14: error"), "{}", run.both());
    assert_eq!(run.stdout.matches("error [").count(), 1, "{}", run.both());
    assert!(
        run.stdout.contains("a.html:3:13: warning"),
        "{}",
        run.both()
    );
}

#[test]
fn another_license_of_an_installed_package_is_seen_by_the_next_task() {
    let config = "preset = \"none\"\n\n[rules]\njson-untrusted-licenses = \"error\"\n\n[tasks.check]\nstep = \"check\"\n";
    let manifest = |license: &str| {
        format!("{{ \"name\": \"cups\", \"version\": \"1.0.0\", \"license\": \"{license}\" }}\n")
    };
    let dir = project(&[
        ("rasp.toml", config),
        (".gitignore", "node_modules\n"),
        (
            "package.json",
            "{\n  \"dependencies\": { \"cups\": \"1.0.0\" }\n}\n",
        ),
        ("node_modules/cups/package.json", &manifest("MIT")),
    ]);
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let check = || {
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "check"])
            .current_dir(dir.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    for _ in 0..2 {
        let (code, shown) = check();
        assert_eq!(code, Some(0), "{shown}");
    }
    let installed = dir.path().join("node_modules/cups/package.json");
    std::fs::write(installed, manifest("Nobody-1.0")).unwrap();
    let (code, shown) = check();
    assert_eq!(code, Some(1), "{shown}");
}

#[test]
fn a_comment_for_another_rule_does_not_hide_a_page_that_cannot_be_read() {
    let page = "<div {% if sale %}class=\"sale\"{% endif %}>Tea</div>";
    let config = rules(&["html-access-key", "html-alt-text"]);
    let told = "a.html:1:6: warning [html-syntax] a page with template tags";
    for comment in ["html-access-key", ""] {
        let text = format!("{page} <!-- rasp-ignore {comment} -->\n");
        let run = compact(
            project(&[("rasp.toml", &config), ("a.html", &text)]).path(),
            &[],
        );
        assert!(run.stdout.contains(told), "{}", run.both());
    }
    let strict = format!("{config}html-syntax = \"error\"\n");
    let run = compact(
        project(&[("rasp.toml", &strict), ("a.html", page)]).path(),
        &[],
    );
    assert_eq!(run.code, Some(1), "{}", run.both());
    let silenced = format!("{page} <!-- rasp-ignore html-syntax -->\n");
    let run = rasp(
        project(&[("rasp.toml", &config), ("a.html", &silenced)]).path(),
        &["check"],
    );
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert!(run.both().contains("not checked in full"), "{}", run.both());
}

#[test]
fn a_comment_for_another_rule_does_not_hide_json_that_cannot_be_read() {
    let config = rules(&["json-empty-object-keys"]);
    let text = "{\n  \"cups\": , // rasp-ignore json-empty-object-keys\n}\n";
    let files = [("rasp.toml", &*config), ("a.jsonc", text), ("b.json", text)];
    let run = compact(project(&files).path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    for name in ["a.jsonc", "b.json"] {
        let told = format!("{name}:2:11: error [json-syntax] invalid JSON: ");
        assert!(run.stdout.contains(&told), "{}", run.both());
    }
}

#[test]
fn a_page_with_template_tags_gives_no_false_errors() {
    let value = "<button type=\"{{ kind }}\" aria-expanded=\"{{ open }}\">Pour</button>\n<input autocomplete=\"<%= fill %>\">\n<p lang=\"{{ lang }}\" role=\"{% role %}\">Tea</p>\n<button class=\"{{ kind }}\">Pour</button>\n<img src=\"{{ cup }}\">\n";
    let files = [
        ("rasp.toml", "preset = \"strict\"\n"),
        ("a.html", value),
        ("b.html", "{% if tea %}<div>{% endif %}\n"),
        (
            "c.html",
            "<ul>{{#each teas}}<li {{this}}></li>{{/each}}</ul>\n",
        ),
        ("d.html", "<div>\n"),
    ];
    let run = compact(project(&files).path(), &[]);
    let errors: Vec<&str> = run
        .stdout
        .lines()
        .filter_map(|line| line.split_once(": error ")?.1.split(' ').next())
        .collect();
    let wanted = ["[html-button-type]", "[html-alt-text]"];
    assert_eq!(errors, wanted, "{}", run.both());
    let unread = run
        .stdout
        .matches("is not checked, because of invalid HTML");
    assert_eq!(unread.count(), 2, "{}", run.both());
    let broken = ": warning [html-syntax] this page is not checked";
    let mut lines = run.stdout.lines();
    assert!(
        lines.any(|line| line.starts_with("d.html:") && line.contains(broken)),
        "{}",
        run.both()
    );
}
