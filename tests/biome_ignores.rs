use std::process::Command;

const RULES: &str = r#"[lint.javascript]
plugins = ["typescript", "jsx-a11y"]

[lint.javascript.categories]
correctness = "off"

[lint.javascript.rules]
eqeqeq = "error"
no-console = "error"
no-debugger = "error"
no-unused-vars = "error"
"jsx-a11y/alt-text" = "error"
"typescript/no-explicit-any" = "error"
"#;

const OF_BIOME: &str = r#"{
  "formatter": { "enabled": false },
  "assist": { "enabled": false },
  "linter": {
    "rules": {
      "preset": "none",
      "a11y": { "useAltText": "error" },
      "correctness": { "noConstantCondition": "error", "noUnusedImports": "error", "noUnusedVariables": "error" },
      "complexity": { "useWhile": "error" },
      "suspicious": {
        "noConsole": "error",
        "noDebugger": "error",
        "noDoubleEquals": "error",
        "noExplicitAny": "error"
      }
    }
  }
}
"#;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(dir: &tempfile::TempDir, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap();
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn found_in(dir: &tempfile::TempDir) -> Vec<String> {
    let mut found: Vec<String> = rasp(dir, &["lint", "--output-format", "unix"])
        .lines()
        .filter_map(|line| {
            let (place, rest) = line.split_once(" [oxlint/")?;
            let (rule, _) = rest.split_once(']')?;
            let mut place = place.split(':');
            let (file, line) = (place.next()?.replace('\\', "/"), place.next()?);
            Some(format!("{file}:{line} {}", rule.rsplit('/').next()?))
        })
        .collect();
    found.sort();
    found
}

fn left(name: &str, text: &str) -> Vec<String> {
    let dir = project(&[("rasp.toml", RULES), (name, text)]);
    let start = format!("{name}:");
    found_in(&dir)
        .iter()
        .map(|found| found.strip_prefix(&start).unwrap().to_owned())
        .collect()
}

#[test]
fn a_comment_for_biome_silences_only_the_rules_it_names_in_the_next_line() {
    for (comment, same_line) in [
        (
            "biome-ignore lint/suspicious/noDebugger: wanted",
            &["console"][..],
        ),
        (
            "biome-ignore lint/suspicious/noConsole: wanted",
            &["debugger"],
        ),
        (
            "biome-ignore lint/suspicious/noDebugger lint/suspicious/noConsole: wanted",
            &[],
        ),
        ("biome-ignore lint/suspicious: wanted", &[]),
        ("biome-ignore lint: wanted", &[]),
        (
            "biome-ignore lint/correctness: wanted",
            &["console", "debugger"],
        ),
        (
            "biome-ignore lint/suspicious/noDoubleEquals: wanted",
            &["console", "debugger"],
        ),
        (
            "biome-ignore lint/suspicious/noDebugger(a): wanted",
            &["console", "debugger"],
        ),
        (
            "biome-ignore lint/suspicious/noDebugger:",
            &["console", "debugger"],
        ),
        (
            "biome-ignore lint/suspicious/noDebugger",
            &["console", "debugger"],
        ),
        (
            "biome-ignore lint/suspicious/noDebuggers: wanted",
            &["console", "debugger"],
        ),
        (
            "biome-ignore lint/style/noDebugger: wanted",
            &["console", "debugger"],
        ),
        ("biome-ignore format: wanted", &["console", "debugger"]),
        ("no biome-ignore lint: wanted", &["console", "debugger"]),
    ] {
        let mut expected: Vec<String> = same_line
            .iter()
            .map(|rule| format!("2 no-{rule}"))
            .collect();
        expected.push("3 no-debugger".to_owned());
        for written in [format!("// {comment}"), format!("/* {comment} */")] {
            let text = format!("{written}\nconsole.log(1); debugger;\ndebugger;\n");
            assert_eq!(left("a.ts", &text), expected, "{written}");
        }
    }
}

#[test]
fn a_comment_for_biome_reaches_as_far_as_in_biome() {
    let debugger = "biome-ignore lint/suspicious/noDebugger: wanted";
    let console = "biome-ignore lint/suspicious/noConsole: wanted";
    for (text, expected) in [
        (format!("// {debugger}\n\ndebugger;\n"), &["3 no-debugger"][..]),
        (
            format!("// {debugger}\n// more\ndebugger;\n"),
            &["3 no-debugger"],
        ),
        (
            format!("// {debugger}\n// {console}\nconsole.log(1); debugger;\n"),
            &[],
        ),
        (format!("/**\n * {debugger}\n */\ndebugger;\n"), &[]),
        (format!("debugger; // {debugger}\n"), &["1 no-debugger"]),
        (
            format!("let a = 1; // {debugger}\ndebugger;\nexport {{ a }};\n"),
            &[],
        ),
        (
            format!("// {debugger}\nexport function a() {{\n  debugger;\n}}\n"),
            &["3 no-debugger"],
        ),
        (
            "// biome-ignore-all lint/suspicious/noDebugger: wanted\ndebugger;\nconsole.log(1);\ndebugger;\n"
                .to_owned(),
            &["3 no-console"],
        ),
        (
            "#!/usr/bin/env node\n// first\n// biome-ignore-all lint/suspicious/noDebugger: wanted\ndebugger;\n"
                .to_owned(),
            &[],
        ),
        (
            "export const a = 1;\n// biome-ignore-all lint/suspicious/noDebugger: wanted\ndebugger;\n"
                .to_owned(),
            &["3 no-debugger"],
        ),
        (
            "debugger;\n// biome-ignore-start lint/suspicious/noDebugger: wanted\ndebugger;\nconsole.log(1);\n// biome-ignore-end lint/suspicious/noDebugger: wanted\ndebugger;\n"
                .to_owned(),
            &["1 no-debugger", "4 no-console", "6 no-debugger"],
        ),
        (
            "// biome-ignore-start lint/suspicious/noDebugger: wanted\ndebugger;\n// biome-ignore-end lint/suspicious/noConsole: wanted\ndebugger;\n"
                .to_owned(),
            &[],
        ),
    ] {
        assert_eq!(left("a.ts", &text), expected, "{text}");
    }
}

#[test]
fn a_comment_for_biome_in_jsx_silences_the_element_below_it() {
    let text = "export const photo = (\n  <p>\n    {/* biome-ignore lint/a11y/useAltText: decoration */}\n    <img src=\"a.png\" />\n    <img src=\"b.png\" />\n  </p>\n);\n";
    assert_eq!(left("a.tsx", text), ["5 alt-text"]);
}

#[test]
fn a_comment_above_the_line_that_biome_reports_silences_the_rule_that_reports_another() {
    let of_biome = OF_BIOME
        .replace(
            "\"useAltText\": \"error\"",
            "\"useAltText\": \"error\", \"useValidAnchor\": \"error\"",
        )
        .replace(
            "\"complexity\":",
            "\"style\": { \"useConst\": \"error\" },\n      \"complexity\":",
        );
    let names = "{\n  open,\n  shut,\n}";
    let constant = format!(
        "import {{ till }} from \"./till\";\n\n// biome-ignore lint/style/useConst: changed by hand\nlet {names} = till;\n// biome-ignore lint/style/useConst: changed by hand\nlet late: number;\nlate = open;\nlet {names_again} = till;\nexport {{ open, shut, late, desk }};\n",
        names_again = "{\n  desk,\n}",
    );
    let anchor = |comment: &str| {
        format!(
            "export const links = (\n  <p>\n    <a\n      className=\"a\"\n      {comment}\n      href=\"#\"\n    >\n      a\n    </a>\n    <a\n      className=\"b\"\n      {comment}\n      onClick={{open}}\n    >\n      b\n    </a>\n  </p>\n);\n"
        )
    };
    let dir = project(&[
        ("biome.json", &of_biome),
        (
            "package.json",
            "{ \"name\": \"shop\", \"private\": true }\n",
        ),
        ("src/a.ts", &constant),
        (
            "src/b.tsx",
            &anchor("// biome-ignore lint/a11y/useValidAnchor: opens a menu"),
        ),
        ("src/c.tsx", &anchor("// opens a menu")),
        (
            "src/till.ts",
            "export const till = { open: 1, shut: 2, desk: 3 };\n",
        ),
    ]);
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status();
    assert!(status.unwrap().success());
    drop(rasp(&dir, &["config", "migrate"]));
    assert_eq!(
        found_in(&dir),
        [
            "src/a.ts:12 prefer-const",
            "src/c.tsx:10 anchor-is-valid",
            "src/c.tsx:3 anchor-is-valid",
        ]
    );
}

#[test]
fn a_migrated_project_keeps_what_its_comments_for_biome_silenced() {
    let files = [
        ("biome.json", OF_BIOME),
        (
            "package.json",
            "{ \"name\": \"shop\", \"private\": true }\n",
        ),
        (
            "src/a.ts",
            "// biome-ignore lint/correctness/noUnusedImports: read by a tool\nimport { till } from \"./till\";\nimport { desk } from \"./desk\";\n\n// biome-ignore lint/suspicious/noExplicitAny: any shape is fine\nexport const open: any = 1;\nexport const shut: any = 2;\n\nexport function same(a: number, b: number) {\n  // biome-ignore lint/suspicious/noDoubleEquals lint/suspicious/noDebugger: a test\n  if (a == b) debugger;\n  // biome-ignore lint/suspicious/noDebugger: not this rule\n  return a == b;\n}\n",
        ),
        (
            "src/b.ts",
            "// biome-ignore-all lint/suspicious/noConsole: a script\nlet n = 9;\nconsole.log(n);\n// biome-ignore lint/complexity/useWhile: reads better\nfor (; n > 5; ) n -= 1;\nfor (; n > 0; ) n -= 1;\ndebugger;\nconsole.log(n);\n",
        ),
        (
            "src/c.tsx",
            "export const photos = (\n  <p>\n    {/* biome-ignore lint/a11y/useAltText: decoration */}\n    <img src=\"a.png\" />\n    <img src=\"b.png\" />\n  </p>\n);\n",
        ),
        (
            "src/d.ts",
            "// biome-ignore lint/correctness/noConstantCondition: on purpose\nif (1) alert(1);\nif (2) alert(2);\n",
        ),
        ("src/desk.ts", "export const desk = 1;\n"),
        ("src/till.ts", "export const till = 1;\n"),
    ];
    let dir = project(&files);
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status();
    assert!(status.unwrap().success());
    let said = rasp(&dir, &["config", "migrate"]);
    let moved = std::fs::read_to_string(dir.path().join("rasp.toml")).unwrap_or_default();
    assert!(moved.contains("[lint.javascript"), "{said}");
    assert_eq!(
        found_in(&dir),
        [
            "src/a.ts:13 eqeqeq",
            "src/a.ts:3 no-unused-vars",
            "src/a.ts:7 no-explicit-any",
            "src/b.ts:6 use-while",
            "src/b.ts:7 no-debugger",
            "src/c.tsx:5 alt-text",
            "src/d.ts:3 no-constant-condition",
        ]
    );
}
