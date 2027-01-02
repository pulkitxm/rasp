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

#[test]
fn the_rules_are_off_until_they_are_named() {
    for preset in ["recommended", "strict"] {
        let config = format!("preset = \"{preset}\"\n");
        let mut files = vec![("rasp.toml".to_owned(), config)];
        for (id, bad, _) in EXAMPLES {
            files.push((format!("{id}.html"), bad.to_owned()));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
        let run = compact(project(&files).path(), &[]);
        assert!(!run.stdout.contains("[html-"), "{}", run.both());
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
    assert_eq!(run.code, Some(0), "{}", run.both());
    for name in ["tsconfig.json:2:18", "a.jsonc:2:18"] {
        let told = format!("{name}: warning [json-duplicate-keys] not checked");
        assert!(run.stdout.contains(&told), "{}", run.both());
    }
    assert_eq!(
        run.stdout.matches("not checked").count(),
        2,
        "{}",
        run.both()
    );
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

fn places(id: &str, page: &str) -> Vec<String> {
    let config = rules(&[id]);
    let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
    let run = compact(dir.path(), &[]);
    let lines = run.stdout.lines();
    let found: Vec<String> = lines
        .filter_map(|line| line.strip_prefix("a.html:"))
        .filter(|line| !line.ends_with("is not checked"))
        .filter_map(|line| Some(line.split_once(": ")?.0.to_owned()))
        .collect();
    let code = i32::from(!found.is_empty());
    assert_eq!(run.code, Some(code), "{}", run.both());
    found
}

fn nothing_found(id: &str, pages: &[&str]) {
    for page in pages {
        assert_eq!(places(id, page), [""; 0], "{page}");
    }
}

fn each_found(id: &str, pages: &[(&str, &str)]) {
    for (page, place) in pages {
        assert_eq!(places(id, page), [*place], "{page}");
    }
}

#[test]
fn a_page_without_an_end_tag_is_checked() {
    nothing_found(
        "html-button-type",
        &["</div>\n", "<ul>\n  <li>Tea\n  <li>Cup\n</ul>\n"],
    );
    each_found(
        "html-button-type",
        &[
            (
                "<ul>\n  <li>Tea\n  <li><button>Cup</button>\n</ul>\n",
                "3:7",
            ),
            ("<div>\n  <p>Tea\n</div>\n<button>Cup</button>\n", "4:1"),
            ("<button>Cup</button>\n</div>\n", "1:1"),
        ],
    );
}

#[test]
fn a_page_with_template_tags_is_named_and_makes_no_error() {
    let config = rules(&["html-button-type"]);
    let page = "<p {% if tea %}{{ cup|join:\" }}>Tea</p>\n<a {{ =\"{% %}>\n";
    let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert!(run.stdout.contains("is not checked"), "{}", run.both());
}

#[test]
fn an_attribute_that_a_template_fills_is_not_judged() {
    nothing_found(
        "html-valid-aria-values",
        &[
            "<p aria-busy=\"{{ busy }}\">Tea</p>\n",
            "<p aria-busy=\"{% if a %}true{% endif %}\">Tea</p>\n",
        ],
    );
    each_found(
        "html-valid-aria-values",
        &[("<p aria-busy=\"tea\">Tea</p>\n", "1:4")],
    );
}

#[test]
fn an_attribute_that_a_template_adds_is_not_missing() {
    nothing_found(
        "html-button-type",
        &[
            "<button {{ attributes }}>Tea</button>\n",
            "<button <?php echo $a; ?>>Tea</button>\n",
            "<button :type=\"kind\">Tea</button>\n",
            "<button v-bind=\"all\">Tea</button>\n",
        ],
    );
    each_found(
        "html-button-type",
        &[("<button class=\"{{ a }}\">Tea</button>\n", "1:1")],
    );
}

#[test]
fn an_attribute_in_two_branches_of_a_template_is_no_duplicate() {
    nothing_found(
        "html-duplicate-attributes",
        &["<p {% if a %}class=\"a\"{% else %}class=\"b\"{% endif %}>Tea</p>\n"],
    );
    each_found(
        "html-duplicate-attributes",
        &[("<p class=\"{{ a }}\" class=\"b\">Tea</p>\n", "1:20")],
    );
}

#[test]
fn a_bound_alternative_text_counts() {
    nothing_found(
        "html-alt-text",
        &[
            "<img [alt]=\"tea\" src=\"a.png\">\n",
            "<img ng-attr-alt=\"tea\" src=\"a.png\">\n",
            "<img th:alt=\"tea\" src=\"a.png\">\n",
        ],
    );
    each_found(
        "html-alt-text",
        &[("<img src=\"a.png\" data-alt=\"tea\">\n", "1:1")],
    );
}

#[test]
fn a_fix_never_changes_what_a_page_does() {
    let ids = [
        "html-access-key",
        "html-aria-hidden-on-focusable",
        "html-autofocus",
        "html-distracting-elements",
        "html-noninteractive-tabindex",
        "html-positive-tabindex",
        "html-redundant-roles",
        "css-important-styles",
    ];
    let config = rules(&ids);
    let page = "<marquee>Tea</marquee>\n<p tabindex=\"0\">Tea</p>\n\
        <button accesskey=\"s\" autofocus tabindex=\"2\" role=\"button\" aria-hidden=\"true\">Tea</button>\n\
        <style>\nb { top: 0 !important; }\n</style>\n";
    let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
    let run = compact(dir.path(), &["--fix"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    let left = std::fs::read_to_string(dir.path().join("a.html")).unwrap();
    assert_eq!(left, page);
    for id in ids {
        assert!(run.stdout.contains(id), "{id}: {}", run.both());
    }
}

#[test]
fn loading_is_no_interaction() {
    nothing_found(
        "html-noninteractive-element-interactions",
        &[
            "<body onload=\"tea()\"></body>\n",
            "<img alt=\"\" src=\"a.png\" onerror=\"tea()\" onload=\"tea()\">\n",
            "<label onclick=\"tea()\"><input>Tea</label>\n",
        ],
    );
    each_found(
        "html-noninteractive-element-interactions",
        &[("<li onclick=\"tea()\">Tea</li>\n", "1:1")],
    );
}

#[test]
fn a_label_answers_the_keyboard() {
    nothing_found(
        "html-key-with-click-events",
        &["<label onclick=\"tea()\"><input>Tea</label>\n"],
    );
    each_found(
        "html-key-with-click-events",
        &[("<li onclick=\"tea()\">Tea</li>\n", "1:1")],
    );
}

#[test]
fn a_summary_answers_the_keyboard() {
    nothing_found(
        "html-static-element-interactions",
        &["<summary onclick=\"tea()\">Tea</summary>\n"],
    );
    each_found(
        "html-static-element-interactions",
        &[("<span onclick=\"tea()\">Tea</span>\n", "1:1")],
    );
}

#[test]
fn only_a_control_loses_its_role() {
    nothing_found(
        "html-interactive-element-to-noninteractive-role",
        &[
            "<header role=\"banner\">Tea</header>\n",
            "<object role=\"img\" title=\"Tea\"></object>\n",
            "<table><tr role=\"group\"><td>1</td></tr></table>\n",
        ],
    );
    each_found(
        "html-interactive-element-to-noninteractive-role",
        &[
            ("<button role=\"img\">Tea</button>\n", "1:1"),
            ("<a href=\"/\" role=\"heading\">Tea</a>\n", "1:1"),
        ],
    );
}

#[test]
fn a_list_may_be_a_menu() {
    nothing_found(
        "html-noninteractive-element-to-interactive-role",
        &[
            "<ul role=\"tablist\"><li role=\"tab\">Tea</li></ul>\n",
            "<ul role=\"menu\"><li role=\"menuitem\">Tea</li></ul>\n",
            "<ol role=\"listbox\"><li role=\"option\">Tea</li></ol>\n",
            "<fieldset role=\"radiogroup\"></fieldset>\n",
            "<nav role=\"menubar\">Tea</nav>\n",
        ],
    );
    each_found(
        "html-noninteractive-element-to-interactive-role",
        &[
            ("<p role=\"option\">Tea</p>\n", "1:4"),
            ("<li role=\"slider\">Tea</li>\n", "1:5"),
        ],
    );
}

#[test]
fn a_panel_takes_the_focus() {
    nothing_found(
        "html-noninteractive-tabindex",
        &[
            "<div role=\"tabpanel\" tabindex=\"0\">Tea</div>\n",
            "<div role=\"dialog\" tabindex=\"0\">Tea</div>\n",
            "<div role=\"region\" aria-label=\"Tea\" tabindex=\"0\">Tea</div>\n",
            "<pre tabindex=\"0\">Tea</pre>\n",
            "<div contenteditable=\"true\" tabindex=\"0\">Tea</div>\n",
        ],
    );
    each_found(
        "html-noninteractive-tabindex",
        &[
            ("<div tabindex=\"0\">Tea</div>\n", "1:6"),
            (
                "<div contenteditable=\"false\" tabindex=\"0\">Tea</div>\n",
                "1:30",
            ),
        ],
    );
}

#[test]
fn a_label_with_a_control_is_right() {
    nothing_found(
        "html-label-without-control",
        &[
            "<label><input type=\"file\" title=\"Tea\"></label>\n",
            "<label>Tea <tea-input></tea-input></label>\n",
            "<label>Tea <button type=\"button\">Cup</button></label>\n",
            "<label>{{ field }}</label>\n",
            "<label for=\"a\" aria-hidden=\"true\"></label>\n",
        ],
    );
    each_found(
        "html-label-without-control",
        &[("<label>Tea</label>\n", "1:1")],
    );
}

#[test]
fn a_label_is_told_what_it_lacks() {
    let config = rules(&["html-label-without-control"]);
    let page = "<label for=\"a\"></label>\n<label>Tea</label>\n";
    let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
    let run = compact(dir.path(), &[]);
    let id = "error [html-label-without-control]";
    let text = format!("a.html:1:1: {id} A form label must have a text.");
    assert!(run.stdout.contains(&text), "{}", run.both());
    let input = format!("a.html:2:1: {id} A form label must be associated with an input.");
    assert!(run.stdout.contains(&input), "{}", run.both());
}

#[test]
fn a_hidden_control_takes_no_focus() {
    nothing_found(
        "html-aria-hidden-on-focusable",
        &[
            "<button hidden aria-hidden=\"true\">Tea</button>\n",
            "<input disabled aria-hidden=\"true\">\n",
        ],
    );
    each_found(
        "html-aria-hidden-on-focusable",
        &[("<button aria-hidden=\"true\">Tea</button>\n", "1:1")],
    );
}

#[test]
fn an_attribute_in_capitals_is_the_same() {
    nothing_found(
        "html-duplicate-attributes",
        &["<p class=\"a\" id=\"a\">Tea</p>\n"],
    );
    each_found(
        "html-duplicate-attributes",
        &[("<p class=\"a\" CLASS=\"b\">Tea</p>\n", "1:14")],
    );
}

#[test]
fn an_area_without_a_link_needs_no_text() {
    nothing_found("html-alt-text", &["<map><area shape=\"default\"></map>\n"]);
    each_found(
        "html-alt-text",
        &[("<map><area shape=\"default\" href=\"/\"></map>\n", "1:6")],
    );
}

#[test]
fn the_type_of_a_button_has_no_case() {
    nothing_found(
        "html-button-type",
        &["<button type=\"Submit\">Tea</button>\n"],
    );
    each_found(
        "html-button-type",
        &[("<button type=\"tea\">Tea</button>\n", "1:1")],
    );
}

#[test]
fn only_a_script_that_runs_at_once_holds_up_the_page() {
    nothing_found(
        "html-sync-scripts",
        &[
            "<script type=\"text/template\" src=\"a.js\"></script>\n",
            "<script type=\"Module\" src=\"a.js\"></script>\n",
            "<script nomodule src=\"a.js\"></script>\n",
        ],
    );
    each_found(
        "html-sync-scripts",
        &[
            (
                "<script type=\"text/javascript\" src=\"a.js\"></script>\n",
                "1:1",
            ),
            ("<script src=\"a.js\"></script>\n", "1:1"),
        ],
    );
}

#[test]
fn the_role_of_a_list_has_a_use() {
    nothing_found(
        "html-redundant-roles",
        &["<ul role=\"list\"><li>Tea</li></ul>\n"],
    );
    each_found(
        "html-redundant-roles",
        &[("<nav role=\"navigation\">Tea</nav>\n", "1:6")],
    );
}

#[test]
fn a_list_item_has_no_other_element() {
    nothing_found(
        "html-semantic-elements",
        &[
            "<ul><li role=\"separator\"></li></ul>\n",
            "<table><tr role=\"group\"><td>1</td></tr></table>\n",
        ],
    );
    each_found(
        "html-semantic-elements",
        &[("<div role=\"main\">Tea</div>\n", "1:6")],
    );
}

#[test]
fn the_element_for_a_role_is_named() {
    let config = rules(&["html-semantic-elements"]);
    let page = "<div role=\"navigation\">Tea</div>\n";
    let dir = project(&[("rasp.toml", &config), ("a.html", page)]);
    let run = compact(dir.path(), &[]);
    let told = "Use <nav> in place of the role \"navigation\".";
    assert!(run.stdout.contains(told), "{}", run.both());
}

#[test]
fn a_target_of_a_link_needs_no_address() {
    nothing_found(
        "html-valid-anchor",
        &["<a name=\"top\"></a>\n", "<a id=\"top\"></a>\n"],
    );
    each_found(
        "html-valid-anchor",
        &[
            ("<a id=\"top\">Tea</a>\n", "1:1"),
            ("<a href=\"#\">Tea</a>\n", "1:4"),
        ],
    );
}

#[test]
fn a_link_has_more_than_one_way_to_its_name() {
    nothing_found(
        "html-anchor-content",
        &[
            "<a href=\"/\" aria-label=\"Tea\"><i></i></a>\n",
            "<a href=\"/\" title=\"Tea\"><i></i></a>\n",
            "<a href=\"/\"><i title=\"Tea\"></i></a>\n",
            "<a href=\"/\"><slot></slot></a>\n",
            "<a href=\"/\"><tea-icon></tea-icon></a>\n",
            "<a name=\"top\"></a>\n",
        ],
    );
    each_found(
        "html-anchor-content",
        &[
            ("<a href=\"/\"><i></i></a>\n", "1:1"),
            ("<a href=\"/\"><img src=\"a.png\"></a>\n", "1:1"),
        ],
    );
}

#[test]
fn a_heading_has_more_than_one_way_to_its_name() {
    nothing_found(
        "html-heading-content",
        &[
            "<h1><span ng-bind=\"tea\"></span></h1>\n",
            "<h1><slot></slot></h1>\n",
        ],
    );
    each_found("html-heading-content", &[("<h1><i></i></h1>\n", "1:1")]);
}

#[test]
fn a_drawing_with_a_name_needs_no_title() {
    nothing_found(
        "html-svg-without-title",
        &[
            "<svg><defs></defs><title>Tea</title></svg>\n",
            "<svg role=\"img\" aria-labelledby=\"a\"><g><title id=\"a\">Tea</title></g></svg>\n",
            "<svg style=\"display: none\"><path d=\"M0\"/></svg>\n",
            "<svg><symbol id=\"a\"></symbol></svg>\n",
            "<span aria-hidden=\"true\"><svg><path d=\"M0\"/></svg></span>\n",
            "<button aria-label=\"Close\"><svg><path d=\"M0\"/></svg></button>\n",
        ],
    );
    each_found(
        "html-svg-without-title",
        &[
            ("<svg><path d=\"M0\"/></svg>\n", "1:1"),
            ("<svg><title></title></svg>\n", "1:1"),
            ("<button><svg><path d=\"M0\"/></svg></button>\n", "1:9"),
        ],
    );
}

#[test]
fn a_language_tag_has_many_forms() {
    nothing_found(
        "html-valid-lang",
        &[
            "<html lang=\"en\"></html>\n",
            "<html lang=\"en-us\"></html>\n",
            "<html lang=\"es-419\"></html>\n",
            "<html lang=\"de-DE-1996\"></html>\n",
            "<html lang=\"haw\"></html>\n",
            "<html lang=\"zh-cmn-Hans\"></html>\n",
            "<html lang=\"sr-Latn-RS\"></html>\n",
            "<html lang=\"en-US-x-tea\"></html>\n",
            "<html lang=\"\"></html>\n",
        ],
    );
    each_found(
        "html-valid-lang",
        &[
            ("<html lang=\"us\"></html>\n", "1:12"),
            ("<html lang=\"tea-cup-pot-milk\"></html>\n", "1:12"),
            ("<html lang=\"en-XX\"></html>\n", "1:12"),
            ("<html lang=\"en-Teaa\"></html>\n", "1:12"),
            ("<html lang=\"en_US\"></html>\n", "1:12"),
            ("<html lang=\"en-tea1\"></html>\n", "1:12"),
        ],
    );
}

#[test]
fn a_page_with_directives_of_vue_is_checked() {
    each_found(
        "html-button-type",
        &[(
            "<p v-if=\"a\" @click=\"b\">Tea</p>\n<button>Tea</button>\n",
            "2:1",
        )],
    );
}

#[test]
fn an_element_of_your_own_may_have_a_scope() {
    nothing_found(
        "html-header-scope",
        &[
            "<my-cell scope=\"x\">Tea</my-cell>\n",
            "<th scope=\"col\">Tea</th>\n",
        ],
    );
    each_found(
        "html-header-scope",
        &[("<td scope=\"row\">Tea</td>\n", "1:5")],
    );
}

#[test]
fn an_editable_element_needs_no_tabindex() {
    nothing_found(
        "html-aria-activedescendant-with-tabindex",
        &["<div contenteditable=\"true\" role=\"textbox\" aria-activedescendant=\"a\">Tea</div>\n"],
    );
    each_found(
        "html-aria-activedescendant-with-tabindex",
        &[(
            "<div role=\"listbox\" aria-activedescendant=\"a\">Tea</div>\n",
            "1:1",
        )],
    );
}

#[test]
fn an_element_that_vue_fills_is_not_empty() {
    nothing_found(
        "html-anchor-content",
        &[
            "<a href=\"a\" v-text=\"b\"></a>\n",
            "<a href=\"a\"><b v-html=\"b\"></b></a>\n",
        ],
    );
    nothing_found("html-heading-content", &["<h1 v-text=\"b\"></h1>\n"]);
    nothing_found(
        "html-label-without-control",
        &["<label for=\"a\" v-html=\"b\"></label>\n"],
    );
    nothing_found("html-svg-without-title", &["<svg v-html=\"b\"></svg>\n"]);
    each_found(
        "html-anchor-content",
        &[("<a href=\"a\" v-if=\"b\"></a>\n", "1:1")],
    );
}

#[test]
fn every_language_country_and_script_is_known() {
    nothing_found(
        "html-valid-lang",
        &[
            "<html lang=\"bs\"></html>\n",
            "<html lang=\"lb\"></html>\n",
            "<html lang=\"ar-PS\"></html>\n",
            "<html lang=\"ka-Geor\"></html>\n",
            "<html lang=\"haw\"></html>\n",
            "<html lang=\"sq-XK\"></html>\n",
        ],
    );
    each_found(
        "html-valid-lang",
        &[
            ("<html lang=\"eng\"></html>\n", "1:12"),
            ("<html lang=\"deu\"></html>\n", "1:12"),
            ("<html lang=\"en-UK\"></html>\n", "1:12"),
            ("<html lang=\"xx\"></html>\n", "1:12"),
        ],
    );
}
