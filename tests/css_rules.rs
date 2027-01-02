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

#[test]
fn the_rules_are_off_until_they_are_named() {
    for preset in ["recommended", "strict"] {
        let config = format!("preset = \"{preset}\"\n");
        let mut files = vec![("rasp.toml".to_owned(), config)];
        for (id, bad, _) in EXAMPLES {
            files.push((format!("{id}.css"), bad.to_owned()));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
        let dir = project(&files);
        let run = compact(dir.path(), &[]);
        assert!(!run.stdout.contains("[css-"), "{}", run.both());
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

fn places(id: &str, css: &str) -> Vec<String> {
    places_in("a.css", id, css)
}

fn places_in(path: &str, id: &str, text: &str) -> Vec<String> {
    let config = rules(&[id]);
    let dir = project(&[("rasp.toml", &config), (path, text)]);
    let run = compact(dir.path(), &[]);
    let lines = run.stdout.lines();
    let found: Vec<String> = lines
        .filter_map(|line| line.strip_prefix(path)?.strip_prefix(':'))
        .filter_map(|line| Some(line.split_once(": ")?.0.to_owned()))
        .collect();
    assert_eq!(
        run.code,
        Some(i32::from(!found.is_empty())),
        "{}",
        run.both()
    );
    found
}

fn nothing_found(id: &str, texts: &[&str]) {
    for text in texts {
        assert_eq!(places(id, text), [""; 0], "{text}");
    }
}

fn each_found(id: &str, texts: &[(&str, &str)]) {
    for (text, place) in texts {
        assert_eq!(places(id, text), [*place], "{text}");
    }
}

#[test]
fn the_same_selector_in_another_place_is_no_duplicate() {
    nothing_found(
        "css-duplicate-selectors",
        &[
            "@media (min-width: 9px) { .s { top: 0; } }\n.s { top: 0; }\n",
            "@layer a { .s { top: 0; } }\n@layer b { .s { top: 0; } }\n",
            "@layer { .s { top: 0; } }\n@layer { .s { top: 0; } }\n",
            "@wide { .s { top: 0; } }\n@wide { .s { top: 0; } }\n",
            "@utility one { .s { top: 0; } }\n@utility two { .s { top: 0; } }\n",
            ".s { > li { top: 0; } li { top: 0; } ~ li { top: 0; } }\n",
            ".x:not(.a.b).c { top: 0; }\n.a:not(.x.b).c { top: 0; }\n",
            ".a::before:hover { top: 0; }\n.a:hover::before { top: 0; }\n",
        ],
    );
    each_found(
        "css-duplicate-selectors",
        &[
            (
                "@layer a { .s { top: 0; } }\n@layer a { .s { top: 0; } }\n",
                "2:12",
            ),
            (".s { &:hover { top: 0; } }\n.s:hover { top: 0; }\n", "2:1"),
            (".s { > li { top: 0; } }\n.s > li { top: 0; }\n", "2:1"),
            (".a.b { top: 0; }\n.b.a { top: 0; }\n", "2:1"),
            ("DIV, .a { top: 0; }\n.a, div { top: 0; }\n", "2:1"),
        ],
    );
}

#[test]
fn a_duplicate_selector_is_shown_as_it_is_written() {
    let config = rules(&["css-duplicate-selectors"]);
    let css = ".tea:is(.b, .a).cup > a { top: 0; }\n.tea:is(.b, .a).cup > a { top: 0; }\n";
    let dir = project(&[("rasp.toml", &config), ("a.css", css)]);
    let run = compact(dir.path(), &[]);
    let message = "Duplicate selector list \".tea:is(.b, .a).cup > a\".";
    assert!(run.stdout.contains(message), "{}", run.both());
}

#[test]
fn a_fallback_for_older_browsers_is_no_duplicate_property() {
    nothing_found(
        "css-duplicate-properties",
        &[
            "a { height: 100vh; height: 100dvh; }\n",
            "a { font-size: 14px; font-size: 1.4rem; }\n",
            "a { display: -webkit-box; display: -ms-flexbox; display: flex; }\n",
            "a { text-align: inherit; text-align: -webkit-match-parent; }\n",
            "a { border-radius: 2px; border-radius: var(--round); }\n",
            "a { overflow: hidden; overflow: clip; }\n",
            "a { color: #000; color: #0008; }\n",
            "a { text-decoration: underline; text-decoration: underline dotted; }\n",
            "a { -webkit-transition: top 1s; transition: top 1s; -webkit-transition: top var(--t); transition: top var(--t); }\n",
            "p { margin-left: 4px; Margin-left: 4px; }\n",
            "@utility tab-* { & { tab-size: --value(--tab-*); tab-size: --value(integer); } }\n",
        ],
    );
    each_found(
        "css-duplicate-properties",
        &[
            ("a { color: red; color: blue; }\n", "1:17"),
            ("a { height: 1px; top: 0; height: 2em; }\n", "1:26"),
            ("a { height: 1px; height: 2px; }\n", "1:18"),
        ],
    );
    let both = "a { top: 0; left: 0; top: 1px; left: 1px; }\n";
    assert_eq!(places("css-duplicate-properties", both), ["1:22", "1:32"]);
}

#[test]
fn the_values_of_a_tailwind_utility_can_stand_together() {
    nothing_found(
        "css-duplicate-custom-properties",
        &["@utility gap-* { & { --gap: --value(number); --gap: calc(--value(--gap-*) * 2); } }\n"],
    );
    let two = "a { --gap: 1px; --gap: 2px; --tea: 1px; --tea: 2px; }\n";
    let found = places("css-duplicate-custom-properties", two);
    assert_eq!(found, ["1:17", "1:41"]);
}

#[test]
fn an_escape_that_the_text_needs_stays() {
    nothing_found(
        "css-useless-escape-in-string",
        &[
            "a::after { content: \"\\2b1d\\ \"; }\n",
            "a::after { content: \"\\01f600\\ b\"; }\n",
            "a::after { content: \"<\\/style>\"; }\n",
        ],
    );
    each_found(
        "css-useless-escape-in-string",
        &[
            ("a::after { content: \"b\\ c\"; }\n", "1:24"),
            ("a::after { content: \"b\\/c\"; }\n", "1:24"),
        ],
    );
}

#[test]
fn an_important_longhand_is_not_overridden_by_a_shorthand() {
    nothing_found(
        "css-shorthand-property-overrides",
        &["a { padding-left: 1px !important; padding: 2px; }\n"],
    );
    each_found(
        "css-shorthand-property-overrides",
        &[
            (
                "a { padding-left: 1px !important; padding: 2px !important; }\n",
                "1:35",
            ),
            ("a { padding-left: 1px; padding: 2px; }\n", "1:24"),
        ],
    );
}

#[test]
fn a_property_that_some_browser_or_mail_program_reads_is_known() {
    nothing_found(
        "css-unknown-property",
        &[
            "a { -khtml-opacity: 0.5; }\n",
            "table { mso-table-lspace: 0pt; }\n",
            "a { _display: inline; }\n",
            "body { scrollbar-face-color: #ccc; }\n",
            "@supports (not-yet-known: 1px) { a { top: 0; } }\n",
            "a { interactivity: inert; row-rule: 1px solid; }\n",
        ],
    );
    each_found(
        "css-unknown-property",
        &[
            ("a { -mox-box-sizing: border-box; }\n", "1:5"),
            ("a { _colr: red; }\n", "1:5"),
        ],
    );
}

#[test]
fn an_unknown_media_feature_is_reported_at_its_name() {
    nothing_found(
        "css-unknown-media-feature-name",
        &[
            "@media (-webkit-min-device-pixel-ratio: 2) { a { top: 0; } }\n",
            "@media (min--moz-device-pixel-ratio: 2) { a { top: 0; } }\n",
            "@media (-ms-high-contrast: active) { a { top: 0; } }\n",
            "@media (-webkit-transform-3d) { a { top: 0; } }\n",
        ],
    );
    let two = "@media screen and (min-widht: 9px), (400px <= hight <= 700px) { a { top: 0; } }\n";
    let found = places("css-unknown-media-feature-name", two);
    assert_eq!(found, ["1:20", "1:47"]);
}

#[test]
fn a_function_that_some_browser_reads_is_known() {
    nothing_found(
        "css-unknown-function",
        &[
            "a { background: -webkit-canvas(tea); }\n",
            "a { padding: constant(safe-area-inset-top); }\n",
            "a { filter: mask(color=#fff); }\n",
            "a { width: calc(1px * progress(1px, 0px, 2px)); }\n",
            "@supports (width: not-yet-known(1px)) { a { top: 0; } }\n",
        ],
    );
    each_found(
        "css-unknown-function",
        &[
            ("a { color: -var(--tea); }\n", "1:12"),
            ("a { width: mask(1px); }\n", "1:12"),
        ],
    );
}

#[test]
fn an_at_rule_of_a_browser_or_an_older_tailwind_is_known() {
    nothing_found(
        "css-unknown-at-rules",
        &[
            "@-ms-viewport { width: device-width; }\n",
            "@tailwind base;\n",
            "@screen md { a { top: 0; } }\n",
        ],
    );
    each_found(
        "css-unknown-at-rules",
        &[("@medai (width > 1px) { a { top: 0; } }\n", "1:2")],
    );
}

#[test]
fn a_resolution_range_and_the_hacks_for_internet_explorer_have_known_units() {
    nothing_found(
        "css-unknown-unit",
        &[
            "@media (resolution <= 1.5x) { a { top: 0; } }\n",
            "@media (1x < resolution < 2x) { a { top: 0; } }\n",
            "a { width: 20px\\9; }\n",
            "a { width: 0\\0; }\n",
        ],
    );
    each_found(
        "css-unknown-unit",
        &[
            ("@media (width <= 2x) { a { top: 0; } }\n", "1:19"),
            ("a { width: 20pxx\\9; }\n", "1:14"),
        ],
    );
}

#[test]
fn a_css_module_needs_no_module_in_its_name() {
    nothing_found(
        "css-unknown-pseudo-class",
        &[
            ":global(.tea) { top: 0; }\n",
            ":local(.tea) { top: 0; }\n",
            "a:target-within { top: 0; }\n",
        ],
    );
    each_found(
        "css-unknown-pseudo-class",
        &[("a:hoover { top: 0; }\n", "1:3")],
    );
}

#[test]
fn an_element_with_a_namespace_cannot_be_judged() {
    nothing_found(
        "css-unknown-type-selector",
        &[
            "v\\:oval { top: 0; }\n",
            "@namespace v url(\"urn:tea\");\nv|oval { top: 0; }\n",
            "selectedcontent { top: 0; }\n",
        ],
    );
    each_found(
        "css-unknown-type-selector",
        &[("bockquote { top: 0; }\n", "1:1")],
    );
}

#[test]
fn a_generic_font_name_is_read_without_its_case() {
    nothing_found(
        "css-generic-font-names",
        &[
            "pre { font-family: Monospace; }\n",
            "a { font: 12px Arial, Sans-Serif; }\n",
        ],
    );
}

#[test]
fn a_direction_from_a_variable_cannot_be_judged() {
    nothing_found(
        "css-invalid-direction-in-linear-gradient",
        &[
            "a { background: linear-gradient(to bottom right var(--gap), red, blue); }\n",
            "a { background: linear-gradient(60deg var(--gap), red, blue); }\n",
            "a { background: linear-gradient(var(--top-color), blue); }\n",
            "a { background: linear-gradient(0, red, blue); }\n",
            "a { background: linear-gradient(to\n  top in oklch, red, blue); }\n",
            "a { background: -webkit-linear-gradient(top left, red, blue); }\n",
        ],
    );
    each_found(
        "css-invalid-direction-in-linear-gradient",
        &[
            (
                "a { background: linear-gradient(top, red, blue); }\n",
                "1:33",
            ),
            (
                "a { background: linear-gradient(top in oklch, red, blue); }\n",
                "1:33",
            ),
            (
                "a { background: linear-gradient(to top bottom, red, blue); }\n",
                "1:33",
            ),
            (
                "a { background: linear-gradient(45, red, blue); }\n",
                "1:33",
            ),
        ],
    );
}

#[test]
fn a_name_with_two_dashes_is_not_always_a_missing_var() {
    nothing_found(
        "css-missing-var-function",
        &[
            ":root { --tea: 1px; }\na { width: theme(--tea); height: --double(--tea); }\n",
            ":root { --tea: 1px; --move: --tea 100ms linear; }\n",
            ":root { --tea: 1px; }\na { anchor-name: --tea; -webkit-transition: --tea 1s; }\n",
        ],
    );
    each_found(
        "css-missing-var-function",
        &[
            (":root { --tea: 1px; }\na { width: --tea; }\n", "2:12"),
            (":root { --tea: 1px; --cup: --tea; }\n", "1:28"),
        ],
    );
}

#[test]
fn the_old_rect_of_clip_is_in_every_browser() {
    nothing_found("css-baseline", &["a { clip: rect(0, 0, 0, 0); }\n"]);
    each_found(
        "css-baseline",
        &[("a { clip-path: rect(0 0 0 0); }\n", "1:16")],
    );
}

#[test]
fn css_that_a_browser_reads_is_checked() {
    let id = "css-unknown-unit";
    nothing_found(
        id,
        &[
            "a { *zoom: 1; *display: inline }\n",
            ":root { --wide: (max-width: 680px); --dot: .; --sum: var(--a) + var(--b); }\n",
            "a { filter: chroma(color=red); behavior: expression((this.tea=\"1\")&&(2)); }\n",
            "@import url(\"tea.css\")",
            "<!--\na { top: 0; }\n-->\n",
        ],
    );
    each_found(
        id,
        &[
            ("a { *zoom: 1; width: 1pixels; }\n", "1:23"),
            (
                ":root { --wide: (tea: 1px\n); }\na { *width: 1pixels; }\n",
                "3:14",
            ),
            ("a { color: $tea; }\n", "1:12"),
            ("a { *:hover { top: 0; } *width 1px; }\n", "1:26"),
        ],
    );
}

#[test]
fn a_style_sheet_with_template_tags_is_named_and_makes_no_error() {
    let config = rules(&["css-unknown-unit"]);
    let css = "{% load colors %}\na { color: {{ tea }}; }\n";
    let dir = project(&[("rasp.toml", &config), ("a.css", css)]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert!(run.stdout.contains("is not checked"), "{}", run.both());
}

#[test]
fn rules_nested_in_long_lists_do_not_take_forever() {
    let config = rules(&["css-duplicate-selectors", "css-descending-specificity"]);
    let nested =
        |depth: usize| format!("{}top: 0{}", ".a, .b { ".repeat(depth), " }".repeat(depth));
    let dir = project(&[
        ("rasp.toml", &config),
        ("a.css", &nested(60)),
        ("b.css", &nested(6)),
    ]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let told = "too many or too long selectors";
    assert_eq!(run.stdout.matches(told).count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.css:"), "{}", run.both());
}

#[test]
fn an_import_into_another_layer_is_no_duplicate() {
    nothing_found(
        "css-duplicate-at-import-rules",
        &[
            "@import url(\"a.css\") layer(b);\n@import \"a.css\" screen;\n",
            "@import \"a.css\" layer(b);\n@import \"a.css\" layer(c);\n",
            "@import \"a.css\";\n@import \"A.css\";\n",
        ],
    );
    each_found(
        "css-duplicate-at-import-rules",
        &[(
            "@import \"a.css\" screen;\n@import \"b.css\";\n@import url(a.css) SCREEN;\n",
            "3:2",
        )],
    );
}

#[test]
fn a_setting_of_tailwind_may_come_before_an_import() {
    nothing_found(
        "css-invalid-position-at-import-rule",
        &["@import \"tailwindcss\";\n@plugin \"tea\";\n@source \"../a\";\n@import \"b.css\";\n"],
    );
    each_found(
        "css-invalid-position-at-import-rule",
        &[(
            "@import \"a.css\";\na { top: 0; }\n@import \"b.css\";\n",
            "3:2",
        )],
    );
}

#[test]
fn a_keyframe_may_share_a_place_with_another() {
    nothing_found(
        "css-duplicate-selectors-keyframe-block",
        &["@keyframes a { from, 20%, to { top: 0; } 20% { left: 0; } from { left: 1px; } }\n"],
    );
    each_found(
        "css-duplicate-selectors-keyframe-block",
        &[(
            "@keyframes a { from { top: 0; } to { top: 1px; } 0% { top: 2px; } }\n",
            "1:50",
        )],
    );
}

#[test]
fn a_negative_formula_matches_nothing() {
    nothing_found(
        "css-unmatchable-anb-selector",
        &[
            "a:nth-child(-n+3) { top: 0; }\n",
            "a:nth-child(2n-1) { top: 0; }\n",
            "a:nth-child(0n+1) { top: 0; }\n",
            "a:nth-child(even) { top: 0; }\n",
        ],
    );
    each_found(
        "css-unmatchable-anb-selector",
        &[
            ("a:nth-child(0) { top: 0; }\n", "1:13"),
            ("a:nth-child(-2) { top: 0; }\n", "1:13"),
            ("a:nth-child(-n) { top: 0; }\n", "1:13"),
            ("a:nth-child(-2n-1) { top: 0; }\n", "1:13"),
            ("a:nth-child(0n) { top: 0; }\n", "1:13"),
            ("a:nth-child(-n-1 of .b) { top: 0; }\n", "1:13"),
        ],
    );
}

#[test]
fn the_name_in_a_pseudo_element_is_no_element() {
    nothing_found(
        "css-unknown-type-selector",
        &[
            "::cue(v) { top: 0; }\n",
            "a::scroll-button(left) { top: 0; }\n",
        ],
    );
    each_found(
        "css-unknown-type-selector",
        &[("a::slotted(tea) { top: 0; }\n", "1:12")],
    );
}

#[test]
fn the_deep_selector_of_angular_is_known() {
    nothing_found(
        "css-unknown-pseudo-element",
        &[":host ::ng-deep a { top: 0; }\n"],
    );
    each_found(
        "css-unknown-pseudo-element",
        &[("a::tea { top: 0; }\n", "1:4")],
    );
}

#[test]
fn a_parent_named_twice_at_each_level_does_not_fill_the_memory() {
    let config = rules(&["css-duplicate-selectors", "css-descending-specificity"]);
    let nested = |depth: usize| {
        format!(
            "a {{ {}top: 0{}",
            "& & { ".repeat(depth),
            " }".repeat(depth + 1)
        )
    };
    let dir = project(&[
        ("rasp.toml", &config),
        ("a.css", &nested(40)),
        ("b.css", &nested(6)),
    ]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let told = "too many or too long selectors";
    assert_eq!(run.stdout.matches(told).count(), 1, "{}", run.both());
    assert!(run.stdout.contains("a.css:"), "{}", run.both());
}

#[test]
fn a_long_file_with_one_nested_rule_is_checked() {
    let mut text = String::new();
    for at in 0..100_001 {
        text.extend([".a", &at.to_string(), " { top: 0; }\n"]);
    }
    text.push_str(".b { .c { top: 0; } }\n.a1 { top: 0; }\n");
    each_found("css-duplicate-selectors", &[(&text, "100003:1")]);
}

#[test]
fn a_fallback_has_the_newer_value_last() {
    nothing_found(
        "css-duplicate-properties",
        &[
            "a { height: 100vh; height: 100dvh; }\n",
            "a { color: red; color: oklch(0.5 0.1 20); }\n",
            "a { display: -ms-flexbox; display: block; }\n",
            "a { height: auto !important; height: 100%; }\n",
            "a { width: calc((1px + 1em) / 2); width: calc(calc(1px + 1em) / 2); }\n",
        ],
    );
    each_found(
        "css-duplicate-properties",
        &[
            ("a { height: 100dvh; height: 100vh; }\n", "1:21"),
            ("a { color: oklch(0.5 0.1 20); color: red; }\n", "1:31"),
            ("a { height: 100%; height: 8px; }\n", "1:19"),
            ("a { float: left !important; float: left; }\n", "1:29"),
        ],
    );
}

#[test]
fn an_import_is_found_again_behind_one_with_a_media_query() {
    each_found(
        "css-duplicate-at-import-rules",
        &[(
            "@import \"a.css\";\n@import \"a.css\" screen;\n@import \"a.css\";\n",
            "3:2",
        )],
    );
}
