#![cfg(all(feature = "js", feature = "python"))]

use std::path::Path;
use std::process::Command;

const DEPTH: usize = 60_000;

fn deadcode(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("deadcode")
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = [&output.stdout, &output.stderr].map(|text| String::from_utf8_lossy(text));
    (output.status.code(), text.concat())
}

fn write(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (file, text) in files {
        std::fs::write(root.join(file), text).unwrap();
    }
}

#[test]
fn scripts_that_are_too_deep_stop_the_analysis_before_anything_is_removed() {
    let wrap = |open: &str, inner: &str, close: &str| {
        format!("{}{inner}{};\n", open.repeat(DEPTH), close.repeat(DEPTH))
    };
    for deep in [
        wrap("[", "1", "]"),
        wrap("(", "a", ")"),
        format!("a{};\n", ".b()".repeat(DEPTH)),
        "`${".repeat(DEPTH),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let used = "export const used = 1;\n";
        write(
            root,
            &[
                ("package.json", "{\"name\":\"a\",\"main\":\"index.js\"}\n"),
                ("index.js", "import \"./deep.js\";\n"),
                (
                    "deep.js",
                    &format!("import {{ used }} from \"./used.js\";\nused;\n{deep}"),
                ),
                ("used.js", used),
            ],
        );
        let (code, text) = deadcode(root, &["--fix", "--allow-remove-files"]);
        assert_eq!(code, Some(2), "{text}");
        assert!(
            text.contains("deep.js is nested more than 20000 levels deep, too deep to analyze"),
            "{text}"
        );
        assert_eq!(std::fs::read_to_string(root.join("used.js")).unwrap(), used);
    }
}

#[test]
fn a_deep_config_or_page_is_named() {
    let deep = format!("x = {}1{};", "[".repeat(DEPTH), "]".repeat(DEPTH));
    let config =
        format!("export default {{ resolve: {{ alias: {{ \"@\": \"./src\" }} }} }};\n{deep}\n");
    let page = format!("<script type=\"module\">{deep}</script>\n");
    for (file, text) in [("vite.config.js", &config), ("index.html", &page)] {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                (
                    "package.json",
                    "{\"name\":\"a\",\"main\":\"index.js\",\"devDependencies\":{\"vite\":\"7\"}}\n",
                ),
                ("index.js", "1;\n"),
                (file, text),
            ],
        );
        let (code, text) = deadcode(dir.path(), &[]);
        assert_eq!(code, Some(2), "{file}: {text}");
        assert!(
            text.contains(&format!("{file} is nested more than 20000 levels deep")),
            "{file}: {text}"
        );
    }
}

#[test]
fn a_deep_tsconfig_that_another_one_extends_ends_no_run() {
    let deep = format!("{{\"a\":{}1{}}}\n", "[".repeat(DEPTH), "]".repeat(DEPTH));
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("package.json", "{\"name\":\"a\",\"main\":\"index.ts\"}\n"),
            ("tsconfig.json", "{\"extends\":\"./deep.json\"}\n"),
            ("deep.json", &deep),
            ("index.ts", "console.log(1);\n"),
            ("idle.ts", "export const idle = 1;\n"),
        ],
    );
    let (code, text) = deadcode(dir.path(), &[]);
    assert!(code.is_some(), "{text}");
    assert!(text.contains("idle.ts"), "{text}");
}

#[test]
fn python_that_is_too_deep_stops_the_analysis() {
    for deep in [
        format!("x = {}1{}\n", "[".repeat(DEPTH), "]".repeat(DEPTH)),
        format!("x = a{}\n", ".b()".repeat(DEPTH)),
        format!(
            "x = y  # type: {}a{}\n",
            "a[".repeat(DEPTH),
            "]".repeat(DEPTH)
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                (
                    "pyproject.toml",
                    "[project]\nname = \"a\"\nversion = \"1\"\n",
                ),
                ("deep.py", &deep),
            ],
        );
        let (code, text) = deadcode(dir.path(), &[]);
        assert_eq!(code, Some(2), "{text}");
        assert!(
            text.contains("deep.py is nested more than 10000 levels deep, too deep to analyze"),
            "{text}"
        );
    }
}

#[test]
fn a_python_import_is_found_at_its_line_and_column() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            (
                "pyproject.toml",
                "[project]\nname = \"a\"\nversion = \"1\"\ndependencies = []\n",
            ),
            (
                "a.py",
                "s = \"\u{e9}\"; import first\r\n\r\nif s:\r\n    import second, third\r\nimport fourth # deptry: ignore\r\nimport fifth",
            ),
        ],
    );
    let (_, text) = deadcode(dir.path(), &["--reporter", "compact"]);
    let found: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("DEP001"))
        .collect();
    let expected = [
        ("1:18", "first"),
        ("4:12", "second"),
        ("4:20", "third"),
        ("6:8", "fifth"),
    ]
    .map(|(at, name)| {
        format!("a.py:{at}: DEP001 '{name}' imported but missing from the dependency definitions")
    });
    assert_eq!(found, expected, "{text}");
}

#[test]
fn a_very_long_list_of_names_is_printed() {
    let dir = tempfile::tempdir().unwrap();
    let names = (0..10_000)
        .map(|index| format!("a as b{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    write(
        dir.path(),
        &[
            ("package.json", "{\"name\":\"a\",\"main\":\"index.js\"}\n"),
            ("index.js", "import { b1 } from \"./names.js\";\nb1;\n"),
            ("names.js", &format!("let a;\nexport {{ {names} }};\n")),
        ],
    );
    let (code, text) = deadcode(dir.path(), &[]);
    assert_eq!(code, Some(1), "{}", text.len());
    assert!(text.contains("b9999"), "{}", text.len());
}

#[test]
fn python_nested_three_thousand_levels_deep_is_analyzed() {
    let dir = tempfile::tempdir().unwrap();
    let deep = format!(
        "import os\nx = {}1{}\nx\n",
        "[".repeat(3000),
        "]".repeat(3000)
    );
    write(
        dir.path(),
        &[
            (
                "pyproject.toml",
                "[project]\nname = \"a\"\nversion = \"1\"\n",
            ),
            ("deep.py", &deep),
        ],
    );
    let (code, text) = deadcode(dir.path(), &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("unused import 'os'"), "{text}");
}

#[test]
fn a_deep_block_that_may_be_a_script_is_named() {
    let deep = format!("export default {}1;", "!".repeat(DEPTH.div_euclid(2)));
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("package.json", "{\"name\":\"a\",\"main\":\"index.js\"}\n"),
            ("index.js", "import \"./a.vue\";\n"),
            (
                "a.vue",
                &format!("<script type=\"weird\">\n{deep}\n</script>\n"),
            ),
        ],
    );
    let (code, text) = deadcode(dir.path(), &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("a.vue is nested more than 20000 levels deep"),
        "{text}"
    );
}
