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

const EXAMPLES: [(&str, &str, &str); 30] = [
    (
        "css-baseline",
        "a { backdrop-filter: blur(4px); }\n",
        "a { color: red; }\n",
    ),
    (
        "css-deprecated-media-type",
        "@media tv {\n  a { color: red; }\n}\n",
        "@media screen {\n  a { color: red; }\n}\n",
    ),
    (
        "css-descending-specificity",
        "nav a { color: red; }\na { color: blue; }\n",
        "a { color: blue; }\nnav a { color: red; }\n",
    ),
    (
        "css-duplicate-at-import-rules",
        "@import \"a.css\";\n@import \"a.css\";\n",
        "@import \"a.css\";\n@import \"b.css\";\n",
    ),
    (
        "css-duplicate-custom-properties",
        "a { --gap: 1px; --gap: 2px; }\n",
        "a { --gap: 1px; --space: 2px; }\n",
    ),
    (
        "css-duplicate-font-names",
        "a { font-family: \"Inter\", Arial, \"Inter\", sans-serif; }\n",
        "a { font-family: \"Inter\", Arial, sans-serif; }\n",
    ),
    (
        "css-duplicate-properties",
        "a { color: red; margin: 0; color: blue; }\n",
        "a { margin: 0; color: blue; }\n",
    ),
    (
        "css-duplicate-selectors",
        "a { color: red; }\nb { color: red; }\na { margin: 0; }\n",
        "a { color: red; }\nb { color: red; }\n",
    ),
    (
        "css-duplicate-selectors-keyframe-block",
        "@keyframes fade {\n  from { opacity: 0; }\n  from { opacity: 1; }\n}\n",
        "@keyframes fade {\n  from { opacity: 0; }\n  to { opacity: 1; }\n}\n",
    ),
    ("css-empty-block", "a {}\n", "a { color: red; }\n"),
    ("css-empty-source", "\n", "a { color: red; }\n"),
    (
        "css-generic-font-names",
        "a { font-family: Arial; }\n",
        "a { font-family: Arial, sans-serif; }\n",
    ),
    (
        "css-important-in-keyframe",
        "@keyframes fade {\n  from { opacity: 0 !important; }\n}\n",
        "@keyframes fade {\n  from { opacity: 0; }\n}\n",
    ),
    (
        "css-important-styles",
        "a { color: red !important; }\n",
        "a { color: red; }\n",
    ),
    (
        "css-invalid-direction-in-linear-gradient",
        "a { background: linear-gradient(top, #fff, #000); }\n",
        "a { background: linear-gradient(to top, #fff, #000); }\n",
    ),
    (
        "css-invalid-grid-areas",
        "a { grid-template-areas: \"a a\" \"b b b\"; }\n",
        "a { grid-template-areas: \"a a\" \"b b\"; }\n",
    ),
    (
        "css-invalid-position-at-import-rule",
        "a { color: red; }\n@import \"a.css\";\n",
        "@import \"a.css\";\na { color: red; }\n",
    ),
    (
        "css-irregular-whitespace",
        "a\u{b}b { color: red; }\n",
        "a b { color: red; }\n",
    ),
    (
        "css-missing-var-function",
        "a { --gap: 1px; margin: --gap; }\n",
        "a { --gap: 1px; margin: var(--gap); }\n",
    ),
    (
        "css-shorthand-property-overrides",
        "a { margin-top: 1px; margin: 0; }\n",
        "a { margin: 0; margin-top: 1px; }\n",
    ),
    (
        "css-unknown-at-rules",
        "@medya print {\n  a { color: red; }\n}\n",
        "@media print {\n  a { color: red; }\n}\n",
    ),
    (
        "css-unknown-function",
        "a { color: rbg(0, 0, 0); }\n",
        "a { color: rgb(0, 0, 0); }\n",
    ),
    (
        "css-unknown-media-feature-name",
        "@media (min-tea: 600px) {\n  a { color: red; }\n}\n",
        "@media (min-width: 600px) {\n  a { color: red; }\n}\n",
    ),
    (
        "css-unknown-property",
        "a { colr: red; }\n",
        "a { color: red; }\n",
    ),
    (
        "css-unknown-pseudo-class",
        "a:hoverr { color: red; }\n",
        "a:hover { color: red; }\n",
    ),
    (
        "css-unknown-pseudo-element",
        "a::pseudo { color: red; }\n",
        "a::before { color: red; }\n",
    ),
    (
        "css-unknown-type-selector",
        "unknown { color: red; }\n",
        "button { color: red; }\n",
    ),
    (
        "css-unknown-unit",
        "a { width: 10pixels; }\n",
        "a { width: 10px; }\n",
    ),
    (
        "css-unmatchable-anb-selector",
        "a:nth-child(0) { color: red; }\n",
        "a:nth-child(1) { color: red; }\n",
    ),
    (
        "css-useless-escape-in-string",
        "a { content: \"\\z\"; }\n",
        "a { content: \"z\"; }\n",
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
    for (id, bad, good) in EXAMPLES {
        let config = rules(&[id]);
        let dir = project(&[("rasp.toml", &config), ("bad.css", bad), ("good.css", good)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(1), "{id}: {}", run.both());
        assert_eq!(ids(&run), [id], "{}", run.both());
        assert!(!run.stdout.contains("good.css"), "{}", run.both());
    }
}

const OFF_IN_STRICT: [&str; 4] = [
    "css-baseline",
    "css-duplicate-selectors",
    "css-empty-source",
    "css-excessive-selector-classes",
];

fn all_examples(config: &str) -> Run {
    let mut files = vec![("rasp.toml".to_owned(), config.to_owned())];
    for (id, bad, _) in EXAMPLES {
        files.push((format!("{id}.css"), bad.to_owned()));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    compact(project(&files).path(), &[])
}

#[test]
fn the_rules_are_off_until_they_are_named_or_the_preset_is_strict() {
    let run = all_examples("preset = \"recommended\"\n");
    assert!(!run.stdout.contains("[css-"), "{}", run.both());

    let run = all_examples("preset = \"strict\"\n");
    for (id, _, _) in EXAMPLES {
        let is_found = run.stdout.lines().any(|line| {
            line.starts_with(&format!("{id}.css:")) && line.contains(&format!("[{id}]"))
        });
        assert_eq!(
            is_found,
            !OFF_IN_STRICT.contains(&id),
            "{id}: {}",
            run.both()
        );
        let is_named = run.stdout.contains(&format!("[{id}]"));
        assert_eq!(is_named, is_found, "{id}: {}", run.both());
    }
}

#[test]
fn a_named_media_condition_may_be_newer_than_the_baseline() {
    let page = "@media (inverted-colors: inverted) {\n  a { color: red; }\n}\n";
    for (option, code) in [
        ("", 1),
        ("allow_media_conditions = [\"inverted-colors\"]\n", 0),
    ] {
        let config =
            format!("preset = \"none\"\n\n[rules.css-baseline]\nlevel = \"error\"\n{option}");
        let dir = project(&[("rasp.toml", &config), ("a.css", page)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(code), "{}", run.both());
    }
}

#[test]
fn one_rule_can_be_run_alone_and_explained() {
    let dir = project(&[("a.css", "a { width: 10pixels; colr: red; }\n")]);
    let run = compact(dir.path(), &["--rule", "css-unknown-unit"]);
    assert_eq!(ids(&run), ["css-unknown-unit"], "{}", run.both());
    assert!(run.stdout.contains("a.css:1:14: error"), "{}", run.both());
    let run = rasp(dir.path(), &["explain", "css-unknown-unit"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn a_list_of_names_makes_them_known() {
    for (id, option, text) in [
        ("css-unknown-at-rules", "ignore = [\"shop\"]", "@shop a;\n"),
        (
            "css-unknown-function",
            "ignore = [\"shop\"]",
            "a { width: shop(1); }\n",
        ),
        (
            "css-unknown-property",
            "ignore = [\"shop\"]",
            "a { shop: red; }\n",
        ),
        (
            "css-unknown-pseudo-class",
            "ignore = [\"shop\"]",
            "a:shop { color: red; }\n",
        ),
        (
            "css-unknown-pseudo-element",
            "ignore = [\"shop\"]",
            "a::shop { color: red; }\n",
        ),
        (
            "css-deprecated-media-type",
            "allow = [\"tv\"]",
            "@media tv { a { color: red; } }\n",
        ),
        (
            "css-baseline",
            "allow_properties = [\"backdrop-filter\"]",
            "a { backdrop-filter: blur(4px); }\n",
        ),
        (
            "css-empty-source",
            "allow_comments = true",
            "/* Nothing yet. */\n",
        ),
    ] {
        let level = |more: &str| {
            format!("preset = \"none\"\n\n[rules]\n{id} = {{ level = \"error\"{more} }}\n")
        };
        let without = level("");
        let dir = project(&[("rasp.toml", &without), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(ids(&run), [id], "{}", run.both());
        let with = level(&format!(", {option}"));
        let dir = project(&[("rasp.toml", &with), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(0), "{id}: {}", run.both());
        let wrong = level(", ignored = []");
        let dir = project(&[("rasp.toml", &wrong), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(2), "{id}: {}", run.both());
        let name = option.split(' ').next().unwrap();
        assert!(run.stderr.contains(&format!("`{name}`")), "{}", run.both());
    }
}

#[test]
fn a_folder_can_turn_a_rule_off() {
    let config = format!(
        "{}\n[[overrides]]\nfiles = [\"old/**\"]\nrules = {{ css-unknown-unit = \"off\" }}\n",
        rules(&["css-unknown-unit", "css-unknown-property"])
    );
    let text = "a { width: 10pixels; colr: red; }\n";
    let dir = project(&[
        ("rasp.toml", &config),
        ("new.css", text),
        ("old/a.css", text),
    ]);
    let run = compact(dir.path(), &[]);
    let of = |path: &str| {
        let lines = run.stdout.lines().filter(|line| line.starts_with(path));
        lines.count()
    };
    assert_eq!((of("new.css"), of("old/a.css")), (2, 1), "{}", run.both());
}

#[test]
fn a_comment_silences_one_place() {
    let config = rules(&["css-unknown-unit"]);
    for comment in [
        "/* rasp-ignore-next-line css-unknown-unit */",
        "/* biome-ignore lint/correctness/noUnknownUnit: a test */",
    ] {
        let text =
            format!("a {{\n  {comment}\n  width: 10pixels;\n}}\nb {{\n  width: 10pixels;\n}}\n");
        let dir = project(&[("rasp.toml", &config), ("a.css", &text)]);
        let run = compact(dir.path(), &[]);
        assert!(run.stdout.contains("a.css:6:"), "{}", run.both());
        assert!(
            !run.stdout.contains("a.css:3:"),
            "{comment}: {}",
            run.both()
        );
    }
}

#[test]
fn css_that_cannot_be_read_is_an_error_at_its_place() {
    let config = rules(&["css-unknown-unit", "css-unknown-property"]);
    let dir = project(&[("rasp.toml", &config), ("a.css", "a { color: red; }\n}\n")]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert_eq!(
        run.stdout.matches("invalid CSS: ").count(),
        1,
        "{}",
        run.both()
    );
    assert!(run.stdout.contains("a.css:2:1: error"), "{}", run.both());
}

#[test]
fn the_words_of_tailwind_and_css_modules_are_known() {
    let all: Vec<&str> = EXAMPLES.iter().map(|(id, ..)| *id).collect();
    let config = rules(&all);
    let tailwind = "@import \"tailwindcss\";\n\n@plugin \"@tailwindcss/typography\";\n\n@source \"../shop\";\n\n@custom-variant dark (&:where(.dark, .dark *));\n\n@theme {\n  --color-shop: #123456;\n}\n\n@utility tab-4 {\n  tab-size: 4;\n}\n\n.button {\n  @apply rounded px-4;\n  color: var(--color-shop);\n  margin: --spacing(4);\n\n  @variant dark {\n    color: white;\n  }\n}\n";
    let module = ".button {\n  composes: base from \"./base.module.css\";\n  color: red;\n}\n\n:global(.shop) {\n  color: red;\n}\n";
    let (plain, _) = module.split_once("\n:global").unwrap();
    let dir = project(&[
        ("rasp.toml", &config),
        ("app.css", tailwind),
        ("a.module.css", module),
        ("b.css", plain),
    ]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn a_byte_order_mark_and_wide_letters_do_not_move_the_place() {
    let config = rules(&["css-unknown-unit"]);
    let text = "\u{feff}a::after { content: \"\u{65e5}\"; width: 1pixels; }\n";
    let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
    let run = compact(dir.path(), &[]);
    assert!(run.stdout.contains("a.css:1:35: error"), "{}", run.both());
}

#[test]
fn a_useless_escape_is_removed_by_fix() {
    let config = rules(&["css-useless-escape-in-string"]);
    let text = "a { content: \"\\z\\\"\\q\"; }\n";
    let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
    let run = rasp(dir.path(), &["check", "--fix", "--format", "compact"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let fixed = std::fs::read_to_string(dir.path().join("a.css")).unwrap();
    assert_eq!(fixed, "a { content: \"z\\\"q\"; }\n");
}

#[test]
fn a_selector_may_have_as_many_classes_as_the_setting_says() {
    let text = ".shop .tea.cup { color: red; }\n.shop .tea { color: red; }\n";
    for (setting, expected) in [("", 0), (", max_classes = 2", 1), (", max_classes = 1", 2)] {
        let config = format!(
            "preset = \"none\"\n\n[rules]\ncss-excessive-selector-classes = {{ level = \"error\"{setting} }}\n"
        );
        let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(
            run.stdout.matches("error [").count(),
            expected,
            "{}",
            run.both()
        );
    }
}

#[test]
fn a_year_or_a_name_says_which_css_counts_as_supported() {
    let text = "a { backdrop-filter: blur(4px); accent-color: red; }\n";
    let count = |setting: &str| {
        let config = format!(
            "preset = \"none\"\n\n[rules]\ncss-baseline = {{ level = \"error\", {setting} }}\n"
        );
        let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        (run.code, run.stdout.matches("error [").count())
    };
    assert_eq!(count("available = \"widely\""), (Some(1), 2));
    assert_eq!(count("available = \"newly\""), (Some(1), 1));
    assert_eq!(count("available = 2023"), (Some(1), 2));
    assert_eq!(count("available = 2024"), (Some(1), 1));
    assert_eq!(count("available = \"soon\"").0, Some(2));
    assert_eq!(count("available = 24").0, Some(2));
}

#[test]
fn the_page_of_the_rule_for_empty_files_shows_what_rasp_prints() {
    let dir = tempfile::tempdir().unwrap();
    let config = "preset = \"none\"\n\n[rules]\ncss-empty-source = \"error\"\n";
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    std::fs::write(dir.path().join("app.css"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "compact"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let told = String::from_utf8(out.stdout).unwrap();
    let line = told.lines().next().unwrap();
    assert!(line.contains("[css-empty-source]"), "{told}");
    assert!(
        include_str!("../site/src/data/rules.ts").contains(line),
        "{line}"
    );
}

#[test]
fn nested_lists_of_selectors_do_not_end_the_run() {
    let config = rules(&["css-duplicate-properties", "css-unknown-unit"]);
    for selector in ["a, b", "& &"] {
        let deep = format!(
            "i {{ {}color: red;{} }}\n",
            format!("{selector} {{ ").repeat(40),
            " }".repeat(40)
        );
        let dir = project(&[
            ("rasp.toml", &config),
            ("deep.css", &deep),
            ("other.css", "a { width: 1pixels; }\n"),
        ]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.stdout.contains("deep.css:1:"), "{}", run.both());
        assert!(run.stdout.contains("other.css:1:"), "{}", run.both());
    }
}

#[test]
fn css_that_cannot_be_read_has_the_level_of_the_strictest_rule() {
    let config =
        "preset = \"none\"\n\n[rules]\ncss-baseline = \"warn\"\ncss-unknown-unit = \"error\"\n";
    let text = "a { width: 1pixels; }\n}\n";
    let dir = project(&[("rasp.toml", config), ("a.css", text)]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(run.stdout.contains("a.css:2:1: error"), "{}", run.both());
}

#[test]
fn a_space_behind_a_code_point_keeps_its_backslash() {
    let config = rules(&["css-useless-escape-in-string"]);
    let text = "a { content: \"\\201C\\ x\"; }\n";
    let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
    let run = rasp(dir.path(), &["check", "--fix", "--format", "compact"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let after = std::fs::read_to_string(dir.path().join("a.css")).unwrap();
    assert_eq!(after, text);
}

#[test]
fn a_string_with_many_useless_escapes_is_fixed_at_once() {
    let config = rules(&["css-useless-escape-in-string"]);
    let text = |part: &str| format!("a {{ content: \"{}\"; }}\n", part.repeat(40));
    let dir = project(&[("rasp.toml", &config), ("a.css", &text("\\z"))]);
    let run = rasp(dir.path(), &["check", "--fix", "--format", "compact"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let after = std::fs::read_to_string(dir.path().join("a.css")).unwrap();
    assert_eq!(after, text("z"));
}

#[test]
fn the_same_selector_in_another_layer_is_no_duplicate() {
    let config = rules(&["css-duplicate-selectors"]);
    let text = "@layer base {\n  a { color: red; }\n}\n@layer theme {\n  a { color: blue; }\n  a { margin: 0; }\n}\n";
    let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.stdout.matches("error [").count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.css:6:3: error"), "{}", run.both());
}

#[test]
fn a_wrong_value_of_an_option_is_told_once_and_not_for_every_file() {
    for (id, option) in [
        ("css-excessive-selector-classes", "max_classes = 70000"),
        (
            "css-baseline",
            "allow_property_values = { color = \"red\" }",
        ),
    ] {
        let config =
            format!("preset = \"none\"\n\n[rules]\n{id} = {{ level = \"error\", {option} }}\n");
        let dir = project(&[("rasp.toml", &config), ("a.css", "a { color: red; }\n")]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(2), "{id}: {}", run.both());
    }
}

#[test]
fn the_marks_of_an_html_comment_around_css_are_no_error() {
    let config = rules(&["css-unknown-unit"]);
    let text = "<!--\na { width: 1pixels; }\n-->\n";
    let page = format!("<style>{text}</style>\n");
    let dir = project(&[("rasp.toml", &config), ("a.css", text), ("a.html", &page)]);
    let run = compact(dir.path(), &[]);
    assert!(!run.stdout.contains("invalid CSS"), "{}", run.both());
    assert!(run.stdout.contains("a.css:2:13: error"), "{}", run.both());
    assert!(run.stdout.contains("a.html:2:13: error"), "{}", run.both());
}

#[test]
fn code_that_only_looks_like_a_mistake_is_left_alone() {
    for (id, text) in [
        (
            "css-descending-specificity",
            ".a p { color: red; }\n.b p { color: blue; }\n",
        ),
        (
            "css-shorthand-property-overrides",
            "a { & b { margin-top: 1px; } margin: 0; }\n",
        ),
    ] {
        let dir = project(&[("rasp.toml", &rules(&[id])), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        assert_eq!(run.code, Some(0), "{}", run.both());
    }
}

#[test]
fn a_comment_for_another_rule_does_not_hide_css_that_cannot_be_read() {
    let config = rules(&["css-baseline", "css-unknown-unit"]);
    for comment in [
        "/* rasp-ignore css-baseline */",
        "/* rasp-ignore: css-baseline, css-unknown-unit */",
        "/* rasp-ignore */",
        "/* rasp-ignore -- a reason */",
    ] {
        let here = format!("b {{ color: red; }}\n}} {comment}\n");
        let before = format!(
            "b {{ color: red; }}\n{}\n}}\n",
            comment.replace("rasp-ignore", "rasp-ignore-next-line")
        );
        let page = format!("<style>\n{here}</style>\n");
        let files = [
            ("rasp.toml", &*config),
            ("here.css", &here),
            ("before.css", &before),
            ("page.html", &page),
        ];
        let run = compact(project(&files).path(), &[]);
        assert_eq!(run.code, Some(1), "{comment}: {}", run.both());
        for name in ["here.css:2:1", "before.css:3:1", "page.html:3:1"] {
            let told = format!("{name}: error [css-syntax] invalid CSS: ");
            assert!(run.stdout.contains(&told), "{comment}: {}", run.both());
        }
    }
}

#[test]
fn css_that_is_left_unread_on_purpose_is_named() {
    let unread = "a { width: 1pixels; }\n}\n";
    let silenced = unread.replace("\n}", "\n} /* rasp-ignore css-syntax */");
    let off = format!("{}css-syntax = \"off\"\n", rules(&["css-unknown-unit"]));
    let on = rules(&["css-unknown-unit"]);
    for (config, text) in [(&*off, unread), (&*on, &*silenced)] {
        let dir = project(&[("rasp.toml", config), ("a.css", text)]);
        let cache = tempfile::tempdir().unwrap();
        for more in [&[][..], &[], &["--strict"]] {
            let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .arg("check")
                .args(more)
                .current_dir(dir.path())
                .env("NO_COLOR", "1")
                .env("RASP_CACHE_DIR", cache.path())
                .env_remove("GITHUB_ACTIONS")
                .env_remove("GITHUB_STEP_SUMMARY")
                .env_remove("RASP_NO_CACHE")
                .output()
                .unwrap();
            let told = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let code = if more.is_empty() { 0 } else { 2 };
            assert_eq!(out.status.code(), Some(code), "{told}");
            assert!(told.contains("not checked in full"), "{told}");
            assert!(!told.contains("[css-syntax]"), "{told}");
        }
    }
}

#[test]
fn the_rule_for_the_syntax_has_a_level_of_its_own() {
    let unread = "a { color: red; }\n}\n";
    let alone = rules(&["css-syntax"]);
    let warns = format!("{}css-syntax = \"warn\"\n", rules(&["css-unknown-unit"]));
    let above = format!(
        "{}\n[[overrides]]\nfiles = [\"a.css\"]\nrules.css-syntax = \"error\"\n",
        rules(&[])
    );
    let page = "<style>a { color: red; } }</style>\n";
    for (config, code, level) in [
        (alone, 1, "error"),
        (warns, 0, "warning"),
        (above, 1, "error"),
    ] {
        let files = [("rasp.toml", &*config), ("a.css", unread), ("b.html", page)];
        let run = compact(project(&files).path(), &[]);
        assert_eq!(run.code, Some(code), "{config}: {}", run.both());
        let told = format!("a.css:2:1: {level} [css-syntax] invalid CSS: ");
        assert!(run.stdout.contains(&told), "{config}: {}", run.both());
        let is_told = run.stdout.contains("b.html:1:");
        assert_eq!(is_told, !config.contains("overrides"), "{}", run.both());
    }
    let dir = project(&[("a.css", unread)]);
    assert_eq!(compact(dir.path(), &[]).code, Some(0));
    let run = compact(dir.path(), &["--rule", "css-syntax"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
}

#[test]
fn a_shorthand_names_each_property_that_it_overwrites_once() {
    let config = rules(&["css-shorthand-property-overrides"]);
    let found = |text: &str| {
        let dir = project(&[("rasp.toml", &config), ("a.css", text)]);
        let run = compact(dir.path(), &[]);
        let lines = run.stdout.lines().filter_map(|line| {
            let place = line.strip_prefix("a.css:")?.split(':').next()?;
            Some(format!(
                "{place} {}",
                line.split(" overrides the earlier ").nth(1)?
            ))
        });
        lines.collect::<Vec<_>>()
    };
    let pairs = format!(
        "a {{\n{}}}\n",
        "margin-left: 1px;\nmargin: 1px;\n".repeat(300)
    );
    let told = found(&pairs);
    assert_eq!(told.len(), 300, "{told:?}");
    assert_eq!(told[299], "601 margin-left declaration.");
    let text = "a {\nmargin-left: 1px;\nMargin-Left: 2px;\nmargin-top: 1px;\nmargin: 1px;\nborder-top-color: red;\nborder-top: 0;\nborder: 0;\n-webkit-transition-delay: 1s;\ntransition: none;\n-webkit-transition: none;\n}\n";
    let told = found(text);
    assert_eq!(
        told,
        [
            "5 Margin-Left declaration.",
            "5 margin-top declaration.",
            "7 border-top-color declaration.",
            "8 border-top-color declaration.",
            "11 -webkit-transition-delay declaration.",
        ]
    );
}
