use std::process::Command;

const NOTHING: [&str; 0] = [];
const STRICT: &str = "preset = \"strict\"\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn run(dir: &tempfile::TempDir, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code(), said.into_owned())
}

fn found(dir: &tempfile::TempDir) -> Vec<String> {
    let (_, said) = run(dir, &["lint", "--output-format", "unix"]);
    let mut found: Vec<String> = said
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

const TYPED: (&str, &str) = (
    "src/a.ts",
    "export function read(value: any) {\n  return value == 1;\n}\n",
);
const HOOK: &str = "import { useState } from \"react\";\n\nexport function useName(on: boolean) {\n  if (on) {\n    return useState(1);\n  }\n  return null;\n}\n";

#[test]
fn strict_reports_what_biome_reports_by_default() {
    let dir = project(&[("rasp.toml", ""), TYPED]);
    assert_eq!(found(&dir), NOTHING);
    std::fs::write(dir.path().join("rasp.toml"), STRICT).unwrap();
    assert_eq!(
        found(&dir),
        ["src/a.ts:1 no-explicit-any", "src/a.ts:2 eqeqeq"]
    );
    let (code, said) = run(&dir, &["lint"]);
    assert_eq!(code, Some(1), "{said}");
}

#[test]
fn a_rule_that_the_project_names_wins() {
    let rules = "\n[lint.javascript.rules]\neqeqeq = \"off\"\n\"@typescript-eslint/no-explicit-any\" = \"warn\"\n";
    let dir = project(&[("rasp.toml", &[STRICT, rules].concat()), TYPED]);
    let (code, said) = run(&dir, &["lint"]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(found(&dir), ["src/a.ts:1 no-explicit-any"]);

    let rules =
        "\n[[lint.javascript.overrides]]\nfiles = [\"src/**\"]\nrules = { eqeqeq = \"off\" }\n";
    std::fs::write(dir.path().join("rasp.toml"), [STRICT, rules].concat()).unwrap();
    assert_eq!(found(&dir), ["src/a.ts:1 no-explicit-any"]);
}

#[test]
fn what_biome_only_warns_about_is_a_warning() {
    let only_any = "export const read = (value: any) => String(value);\n";
    let dir = project(&[("rasp.toml", STRICT), ("src/a.ts", only_any)]);
    let (code, said) = run(&dir, &["lint"]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(found(&dir), ["src/a.ts:1 no-explicit-any"]);
    assert_eq!(run(&dir, &["lint", "--deny-warnings"]).0, Some(1));
    let style = "\n[lint.javascript.categories]\nrestriction = \"error\"\n";
    std::fs::write(dir.path().join("rasp.toml"), [STRICT, style].concat()).unwrap();
    assert_eq!(run(&dir, &["lint"]).0, Some(1));
}

#[test]
fn css_that_is_often_meant_is_a_warning() {
    let css = ".page {\n  height: 100vh;\n  height: 100dvh;\n}\n.hidden {\n  display: none !important;\n}\n.nav a {\n  color: red;\n}\na {\n  color: blue;\n}\n";
    let dir = project(&[("rasp.toml", STRICT), ("a.css", css)]);
    let (code, said) = run(&dir, &["check", "--format", "compact"]);
    assert_eq!(code, Some(0), "{said}");
    for rule in [
        "css-duplicate-properties",
        "css-important-styles",
        "css-descending-specificity",
    ] {
        assert!(
            said.contains(&format!("warning [{rule}]")),
            "{rule}: {said}"
        );
    }
}

const ON_PURPOSE: &str = "export function read(text: string, _size: number) {\n  try {\n    const { secret, ...rest } = JSON.parse(text);\n    return [text].map((_) => rest);\n  } catch (_error) {\n    return null;\n  }\n}\n";
const FORGOTTEN: &str = "export function read(text: string) {\n  const size = 1;\n  try {\n    return JSON.parse(text);\n  } catch (error) {\n    return null;\n  }\n}\n";

#[test]
fn an_underscore_in_front_of_a_name_says_that_it_is_unused_on_purpose() {
    let unused = ["src/b.ts:2 no-unused-vars", "src/b.ts:5 no-unused-vars"];
    let dir = project(&[
        ("rasp.toml", STRICT),
        ("src/a.ts", ON_PURPOSE),
        ("src/b.ts", FORGOTTEN),
    ]);
    assert_eq!(found(&dir), unused);

    std::fs::remove_file(dir.path().join("rasp.toml")).unwrap();
    std::fs::write(
        dir.path().join("biome.json"),
        "{ \"linter\": { \"rules\": { \"recommended\": false, \"correctness\": { \"noUnusedVariables\": \"error\" } } } }\n",
    )
    .unwrap();
    let init = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status();
    assert!(init.unwrap().success());
    let (_, said) = run(&dir, &["config", "migrate"]);
    let moved = std::fs::read_to_string(dir.path().join("rasp.toml")).unwrap_or_default();
    assert!(moved.contains("no-unused-vars"), "{said}");
    assert_eq!(found(&dir), unused, "{moved}");
}

#[test]
fn a_reactive_statement_of_svelte_is_no_label() {
    let dir = project(&[
        ("rasp.toml", STRICT),
        (
            "a.svelte",
            "<script>\nexport let n = 1;\n$: twice = n * 2;\n$: if (n > 2) {\n  n = 2;\n}\nexport function back() {\n  $: n = 3;\n}\nother: n = 4;\n</script>\n\n<p>{twice}</p>\n",
        ),
        ("a.js", "let n = 1;\n$: n = n + 1;\n"),
    ]);
    let labels: Vec<String> = found(&dir)
        .into_iter()
        .filter(|found| found.contains("no-labels"))
        .collect();
    assert_eq!(
        labels,
        [
            "a.js:2 no-labels",
            "a.svelte:10 no-labels",
            "a.svelte:8 no-labels"
        ]
    );
}

#[test]
fn rules_for_react_need_react() {
    let dir = project(&[
        ("rasp.toml", STRICT),
        (
            "package.json",
            "{ \"devDependencies\": { \"vite\": \"8\" } }",
        ),
        (
            "web/package.json",
            "{ \"dependencies\": { \"react\": \"19\" } }",
        ),
        ("web/src/hook.ts", HOOK),
        ("server/src/hook.ts", HOOK),
    ]);
    assert_eq!(found(&dir), ["web/src/hook.ts:5 rules-of-hooks"]);
    let named = "\n[lint.javascript]\nplugins = [\"react\"]\n\n[lint.javascript.rules]\n\"react/rules-of-hooks\" = \"error\"\n";
    std::fs::write(dir.path().join("rasp.toml"), [STRICT, named].concat()).unwrap();
    assert_eq!(
        found(&dir),
        [
            "server/src/hook.ts:5 rules-of-hooks",
            "web/src/hook.ts:5 rules-of-hooks"
        ]
    );
}

#[test]
fn rules_for_tests_read_only_tests() {
    let focused = "import { it } from \"vitest\";\n\nit.only(\"adds\", () => {});\n";
    let dir = project(&[
        ("rasp.toml", STRICT),
        (
            "package.json",
            "{ \"devDependencies\": { \"vitest\": \"4\" } }",
        ),
        ("src/a.test.ts", focused),
        ("src/a.ts", focused),
    ]);
    assert_eq!(found(&dir), ["src/a.test.ts:3 no-focused-tests"]);
}

#[test]
fn one_mistake_is_reported_once() {
    let dir = project(&[
        ("rasp.toml", STRICT),
        (
            "package.json",
            "{ \"dependencies\": { \"react\": \"19\" } }",
        ),
        (
            "src/a.tsx",
            "export function Names({ names }: { names: string[] }) {\n  return names.map((name) => <b>{name}</b>);\n}\n",
        ),
        (
            "src/b.ts",
            "export function last(next: () => number) {\n  let value = 0;\n  if ((value = next())) {\n    return value;\n  }\n  return new Symbol();\n}\n",
        ),
        ("src/c.ts", "export type Name = { name: String };\n"),
    ]);
    assert_eq!(
        found(&dir),
        [
            "src/a.tsx:2 use-jsx-key-in-iterable",
            "src/b.ts:3 no-assign-in-expressions",
            "src/b.ts:6 no-invalid-builtin-instantiation",
            "src/c.ts:1 no-banned-types",
        ]
    );
}

#[test]
fn a_config_for_oxlint_beside_it_keeps_deciding() {
    let dir = project(&[
        ("rasp.toml", STRICT),
        (".oxlintrc.json", "{ \"rules\": { \"no-var\": \"error\" } }"),
        TYPED,
        ("src/b.ts", "export var b = 1;\n"),
    ]);
    assert_eq!(found(&dir), ["src/b.ts:1 no-var"]);
}

#[test]
fn strict_checks_css_like_biome() {
    let dir = project(&[
        ("rasp.toml", ""),
        (
            "a.css",
            "a {\n  colr: red;\n  color: #fff;\n  color: #fff;\n}\n",
        ),
    ]);
    let (code, said) = run(&dir, &["check", "--format", "compact"]);
    assert_eq!(code, Some(0), "{said}");
    std::fs::write(dir.path().join("rasp.toml"), STRICT).unwrap();
    let (code, said) = run(&dir, &["check", "--format", "compact"]);
    assert_eq!(code, Some(1), "{said}");
    for rule in ["css-unknown-property", "css-duplicate-properties"] {
        assert!(said.contains(rule), "{rule}: {said}");
    }
    std::fs::write(
        dir.path().join("rasp.toml"),
        [STRICT, "\n[rules]\ncss-unknown-property = \"off\"\n"].concat(),
    )
    .unwrap();
    let (_, said) = run(&dir, &["check", "--format", "compact"]);
    assert!(!said.contains("css-unknown-property"), "{said}");
}

const WITH_REACT: (&str, &str) = (
    "package.json",
    "{ \"name\": \"shop\", \"dependencies\": { \"react\": \"19.0.0\" } }\n",
);

fn effect(comment: &str) -> String {
    format!(
        "import {{ useEffect }} from \"react\";\n\nexport function useTill(id: number) {{\n  useEffect(() => {{\n    open(String(id));\n    {comment}\n  }}, []);\n}}\n"
    )
}

#[test]
fn a_comment_for_eslint_silences_the_rule_that_strict_has_instead() {
    let list = |key: &str, test: &str| {
        format!(
            "{key}\nexport const List = () => [1].map((n) => <p>{{n}}</p>);\n{test}\nexport const next = (at: number, to: number) => {{ if ((at = to)) open(String(at)); }};\n"
        )
    };
    let dir = project(&[
        ("rasp.toml", STRICT),
        WITH_REACT,
        ("a.ts", &effect("// opens it once")),
        (
            "b.ts",
            &effect("// eslint-disable-next-line react-hooks/exhaustive-deps"),
        ),
        ("c.ts", &effect("// eslint-disable-next-line eqeqeq")),
        ("d.tsx", &list("// a list", "// a test")),
        (
            "e.tsx",
            &list(
                "// eslint-disable-next-line react/jsx-key",
                "// oxlint-disable-next-line no-cond-assign",
            ),
        ),
    ]);
    assert_eq!(
        found(&dir),
        [
            "a.ts:4 use-exhaustive-dependencies",
            "c.ts:4 use-exhaustive-dependencies",
            "d.tsx:2 use-jsx-key-in-iterable",
            "d.tsx:4 no-assign-in-expressions",
        ]
    );
}

#[test]
fn an_override_may_name_the_rule_that_strict_has_another_for() {
    let off = "\n[[lint.javascript.overrides]]\nfiles = [\"old/**\"]\nrules = { \"react/exhaustive-deps\" = \"off\" }\n";
    let text = effect("// opens it once");
    let dir = project(&[
        ("rasp.toml", &[STRICT, off].concat()),
        WITH_REACT,
        ("new/a.ts", &text),
        ("old/a.ts", &text),
    ]);
    assert_eq!(found(&dir), ["new/a.ts:4 use-exhaustive-dependencies"]);
}

#[test]
fn categories_and_extended_files_keep_their_say() {
    let text = "export const pour = (tea: any) => \"a \" + tea + \" pot\";\ndebugger;\n";
    let base = "{\n  // Shared\n  \"rules\": { \"typescript/no-explicit-any\": \"off\", \"no-debugger\": \"off\" },\n  \"categories\": { \"style\": \"off\" }\n}\n";
    let dir = project(&[("rasp.toml", STRICT), ("a.ts", text), ("base.json", base)]);
    let all = [
        "a.ts:1 no-explicit-any",
        "a.ts:1 use-template",
        "a.ts:2 no-debugger",
    ];
    assert_eq!(found(&dir), all);
    let with = |table: &str| {
        let config = [STRICT, "\n[lint.javascript", table].concat();
        std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
        found(&dir)
    };
    let off = ".categories]\nrestriction = \"off\"\nstyle = \"off\"\n";
    assert_eq!(with(off), ["a.ts:2 no-debugger"]);
    assert_eq!(with("]\nextends = [\"./base.json\"]\n"), NOTHING);
    let warn = ".categories]\nrestriction = \"warn\"\nstyle = \"warn\"\ncorrectness = \"warn\"\n";
    let warned = with(warn);
    assert!(all.iter().all(|one| warned.contains(&(*one).to_owned())));
    assert_eq!(run(&dir, &["lint"]).0, Some(0));
}

#[test]
fn the_nearest_preset_counts_in_its_folder() {
    let dir = project(&[
        ("rasp.toml", STRICT),
        ("packages/old/rasp.toml", "preset = \"recommended\"\n"),
        ("packages/old/deep/a.ts", TYPED.1),
        ("packages/new/rasp.toml", "[rules]\n"),
        ("packages/new/a.ts", TYPED.1),
    ]);
    let wanted = [
        "packages/new/a.ts:1 no-explicit-any",
        "packages/new/a.ts:2 eqeqeq",
    ];
    assert_eq!(found(&dir), wanted);
}

#[test]
fn a_strict_package_keeps_the_settings_of_the_folders_above() {
    let table = "[lint.javascript]\nexclude = [\"packages/api/gen/**\"]\nextends = [\"./base.json\"]\n\n[lint.javascript.rules]\nno-console = \"error\"\n\n[[lint.javascript.overrides]]\nfiles = [\"packages/*/src/**\"]\nrules = { no-console = \"off\" }\n";
    let text =
        "export function read(value: any) {\n  console.log(value);\n  return value == 1;\n}\n";
    let dir = project(&[
        ("rasp.toml", table),
        ("base.json", "{ \"rules\": { \"eqeqeq\": \"off\" } }\n"),
        ("packages/api/rasp.toml", STRICT),
        ("packages/api/a.ts", text),
        ("packages/api/gen/a.ts", text),
        ("packages/api/src/a.ts", text),
        ("packages/web/a.ts", text),
        ("packages/web/src/a.ts", text),
    ]);
    let wanted = [
        "packages/api/a.ts:1 no-explicit-any",
        "packages/api/a.ts:2 no-console",
        "packages/api/src/a.ts:1 no-explicit-any",
        "packages/web/a.ts:2 no-console",
    ];
    assert_eq!(found(&dir), wanted);

    std::fs::remove_file(dir.path().join("rasp.toml")).unwrap();
    let config = "{ \"rules\": { \"no-console\": \"error\" } }\n";
    std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
    let consoles = found(&dir);
    assert_eq!(consoles.len(), 5, "{consoles:?}");
    assert!(consoles.iter().all(|found| found.ends_with("no-console")));
}

#[test]
fn strict_does_not_hide_that_eslint_is_not_read() {
    let eslint = ("eslint.config.js", "export default [];\n");
    let dir = project(&[("rasp.toml", STRICT), eslint]);
    let (_, said) = run(&dir, &["lint"]);
    assert!(said.contains("sets up ESLint and is not read"), "{said}");
    let config = [STRICT, "\n[lint.javascript]\n"].concat();
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    let (_, said) = run(&dir, &["lint"]);
    assert!(!said.contains("ESLint"), "{said}");
}
