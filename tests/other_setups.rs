use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PHP: &str = "<?php\n\nfunction  a( $b ){return $b;}\n";
const MAGO: &str = "<?php\n\nfunction a($b)\n{\n    return $b;\n}\n";
const KOTLIN: &str = "package demo\n\nclass App\n";
const JAVA: &str = "package demo;\n\npublic class App {}\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.parent().unwrap().join("cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn warnings(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stderr)
        .replace('\\', "/")
        .lines()
        .filter_map(|line| line.strip_prefix("warning: ").map(str::to_owned))
        .filter(|line| !line.starts_with("Detected debug build"))
        .collect()
}

#[test]
fn php_is_left_alone_when_another_formatter_is_set_up() {
    for (config, tool) in [
        ("pint.json", "Laravel Pint"),
        (".php-cs-fixer.dist.php", "PHP CS Fixer"),
        (".php-cs-fixer.php", "PHP CS Fixer"),
    ] {
        let (_dir, root) = project(&[(config, "<?php\n"), ("src/a.php", PHP)]);
        for _ in 0..2 {
            let output = rasp(&root, &["fmt", "src"]);
            let text = std::fs::read_to_string(root.join("src/a.php")).unwrap();
            assert_eq!(text, PHP, "{config}");
            assert_eq!(
                warnings(&output),
                [format!(
                    "left the PHP files that {config} formats with {tool} as they are; add a mago.toml to format them with mago"
                )]
            );
        }
    }
}

#[test]
fn php_is_formatted_with_mago_when_mago_is_set_up_or_nothing_is() {
    for files in [
        vec![("src/a.php", PHP)],
        vec![("pint.json", "{}\n"), ("mago.toml", ""), ("src/a.php", PHP)],
        vec![("phpcs.xml", "<ruleset name=\"a\"/>\n"), ("src/a.php", PHP)],
        vec![("other/pint.json", "{}\n"), ("src/a.php", PHP)],
    ] {
        let (_dir, root) = project(&files);
        let output = rasp(&root, &["fmt", "src"]);
        let text = std::fs::read_to_string(root.join("src/a.php")).unwrap();
        assert_eq!(text, MAGO, "{files:?}");
        assert!(warnings(&output).is_empty(), "{output:?}");
    }
}

#[test]
fn lint_names_a_setup_that_it_does_not_read() {
    let clean = "<?php\n\ndeclare(strict_types=1);\n";
    for (config, text, source, code, warning) in [
        (
            "phpcs.xml.dist",
            "<ruleset name=\"a\"/>\n",
            "src/a.php",
            clean,
            "phpcs.xml.dist sets up PHP_CodeSniffer and is not read; PHP files are checked with mago",
        ),
        (
            "app/config/detekt/detekt.yml",
            "style: {}\n",
            "app/src/App.kt",
            KOTLIN,
            "app/config/detekt/detekt.yml sets up detekt and is not read; Kotlin files are checked with ktlint",
        ),
        (
            "config/pmd/pmd.xml",
            "<ruleset name=\"a\"/>\n",
            "src/App.java",
            JAVA,
            "config/pmd/pmd.xml sets up PMD and is not read; Java files are checked with Checkstyle; set `engine = \"pmd\"` in `[lint.java]` to use PMD instead",
        ),
    ] {
        let (_dir, root) = project(&[(config, text), (source, code)]);
        for _ in 0..2 {
            let shown = warnings(&rasp(&root, &["lint", "."]));
            let named: Vec<&String> = shown
                .iter()
                .filter(|line| line.contains("is not read"))
                .collect();
            assert_eq!(named, [warning], "{shown:?}");
        }
        std::fs::remove_file(root.join(config)).unwrap();
        let shown = warnings(&rasp(&root, &["lint", "."]));
        assert!(
            shown.iter().all(|line| !line.contains("is not read")),
            "{shown:?}"
        );
    }
}

#[test]
fn pmd_follows_the_rule_sets_and_the_priority_of_the_build() {
    let code = "package demo;\n\npublic class App {\n  private int unused;\n\n  void run() {\n    try {\n      run();\n    } catch (RuntimeException e) {\n    }\n  }\n}\n";
    let rules = "<ruleset name=\"a\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>a</description><rule ref=\"category/java/bestpractices.xml/UnusedPrivateField\"/></ruleset>\n";
    for (build, field, block) in [
        (
            "pmd { ruleSetFiles = files('config/quality.xml') }\n",
            true,
            false,
        ),
        (
            "pmd { ruleSets = ['category/java/errorprone.xml'] }\n",
            false,
            true,
        ),
        (
            "pmd {\n  ruleSets = ['category/java/errorprone.xml']\n  ruleSetFiles = files(\"$rootDir/config/quality.xml\")\n}\n",
            true,
            true,
        ),
        (
            "pmd {\n  ruleSets = ['category/java/errorprone.xml']\n  rulesMinimumPriority = 1\n}\n",
            false,
            false,
        ),
    ] {
        let (_dir, root) = project(&[
            ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n"),
            ("build.gradle", build),
            ("config/quality.xml", rules),
            ("src/App.java", code),
        ]);
        let output = rasp(&root, &["lint", "."]);
        let shown = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            shown.contains("pmd/UnusedPrivateField"),
            field,
            "{build}\n{output:?}"
        );
        assert_eq!(
            shown.contains("pmd/EmptyCatchBlock"),
            block,
            "{build}\n{output:?}"
        );
    }
    let (_dir, root) = project(&[
        ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n"),
        ("build.gradle", "pmd { ruleSetFiles = files('gone.xml') }\n"),
        ("src/App.java", code),
    ]);
    assert_eq!(
        warnings(&rasp(&root, &["lint", "."])),
        ["the build names the PMD rule set gone.xml, which rasp cannot use"]
    );
}

#[test]
fn an_eslint_config_that_oxlint_does_not_read_is_named() {
    let flat = "export default [];\n";
    let package = r#"{"eslintConfig":{"rules":{}}}"#;
    let named = |config: &str| {
        vec![format!(
            "{config} sets up ESLint and is not read; JavaScript and TypeScript files are checked with oxlint. Run `rasp config migrate` to import its rules"
        )]
    };
    let code = ("web/src/a.js", "export const a = 1;\n");
    for (files, args, expected) in [
        (
            vec![("eslint.config.mjs", flat), code],
            vec!["lint", "."],
            named("eslint.config.mjs"),
        ),
        (
            vec![("web/.eslintrc.json", "{}"), code],
            vec!["lint", "web/src/a.js"],
            named("web/.eslintrc.json"),
        ),
        (
            vec![("package.json", package), code],
            vec!["lint"],
            named("package.json"),
        ),
        (
            vec![
                ("packages/a/eslint.config.js", flat),
                ("packages/b/eslint.config.js", flat),
                ("packages/c/eslint.config.js", flat),
                ("packages/c/.oxlintrc.json", "{}"),
                code,
            ],
            vec!["lint", "."],
            named("packages/a/eslint.config.js (and 1 more)"),
        ),
        (
            vec![("eslint.config.mjs", flat), (".oxlintrc.json", "{}"), code],
            vec!["lint", "web"],
            Vec::new(),
        ),
        (
            vec![("eslint.config.mjs", flat), code],
            vec!["lint", "--quiet"],
            Vec::new(),
        ),
        (
            vec![(".eslintrc", "{}"), ("a.py", "x = 1\n")],
            vec!["lint", "."],
            Vec::new(),
        ),
    ] {
        let (_dir, root) = project(&files);
        let output = rasp(&root, &args);
        assert_eq!(warnings(&output), expected, "{args:?} {files:?}");
        assert!(output.status.success(), "{args:?} {files:?}");
    }
}

#[test]
fn php_of_a_project_that_requires_pint_is_left_alone() {
    let package = r#"{"require-dev":{"laravel/pint":"^1.0"}}"#;
    let (_dir, root) = project(&[("composer.json", package), ("src/a.php", PHP)]);
    let output = rasp(&root, &["fmt", "src"]);
    let text = std::fs::read_to_string(root.join("src/a.php")).unwrap();
    assert_eq!(text, PHP);
    assert_eq!(
        warnings(&output),
        [
            "left the PHP files that composer.json formats with Laravel Pint as they are; add a mago.toml to format them with mago"
        ]
    );
}

#[test]
fn setups_of_one_tool_in_many_folders_share_one_line() {
    let rules = "<ruleset name=\"a\"/>\n";
    let clean = "<?php\n\ndeclare(strict_types=1);\n";
    let (_dir, root) = project(&[
        ("a/phpcs.xml", rules),
        ("a/a.php", clean),
        ("b/phpcs.xml", rules),
        ("b/a.php", clean),
        ("c/phpcs.xml", rules),
        ("c/a.php", clean),
    ]);
    let shown = warnings(&rasp(&root, &["lint", "."]));
    assert_eq!(
        shown,
        [
            "a/phpcs.xml (and 2 more) sets up PHP_CodeSniffer and is not read; PHP files are checked with mago"
        ]
    );
}

#[test]
fn pmd_rules_that_rasp_cannot_use_are_named_and_the_others_still_run() {
    let code = "package demo;\n\npublic class App {\n  private int unused;\n}\n";
    let own = "<ruleset name=\"a\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>a</description><rule ref=\"category/java/bestpractices.xml/UnusedPrivateField\"/></ruleset>\n";
    let engine = ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n");
    let missing = "<project><plugin><artifactId>maven-pmd-plugin</artifactId><rulesets><ruleset>/category/java/gone.xml</ruleset></rulesets></plugin></project>\n";
    for (files, warning) in [
        (
            vec![("pom.xml", missing)],
            "the build names the PMD rule set category/java/gone.xml, which rasp cannot use",
        ),
        (
            vec![
                (
                    "build.gradle",
                    "pmd { ruleSetFiles = files(file('config').listFiles()) }\n",
                ),
                ("config/pmd/pmd.xml", own),
            ],
            "the build sets `ruleSetFiles` for PMD in a way that rasp cannot read, so it is not followed",
        ),
        (
            vec![
                ("config/pmd/pmd.xml", own),
                ("build.gradle", "plugins { id 'pmd' }\n"),
                (
                    "src/build.gradle.kts",
                    "pmd { ruleSets = listOf(\"category/java/design.xml\") }\n",
                ),
            ],
            "src/build.gradle.kts sets up PMD for one module and is not read; all Java files are checked with the same rules",
        ),
    ] {
        let mut all = vec![engine, ("src/App.java", code)];
        all.extend(files);
        let (_dir, root) = project(&all);
        let output = rasp(&root, &["lint", "."]);
        assert_eq!(warnings(&output), [warning], "{output:?}");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(shown.contains("pmd/UnusedPrivateField"), "{output:?}");
    }
}

#[test]
fn a_stylelint_config_is_named() {
    let (_dir, root) = project(&[
        ("package.json", r#"{"stylelint":{"rules":{}}}"#),
        ("a.js", "export const a = 1;\n"),
        ("a.css", "a {\n  color: red;\n}\n"),
    ]);
    let expected = "package.json sets up Stylelint and is not read; rasp formats style sheets and does not lint them";
    assert_eq!(warnings(&rasp(&root, &["lint", "."])), [expected]);
    assert_eq!(
        warnings(&rasp(&root, &["lint", "--quiet"])),
        Vec::<String>::new()
    );
    let shown = warnings(&rasp(&root, &["lint", "--show-files"]));
    assert!(!shown.concat().contains("Stylelint"), "{shown:?}");
}

#[test]
fn a_priority_that_cannot_be_read_is_named() {
    let engine = ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n");
    let pom = "<project><properties><prio>1</prio></properties><plugin><artifactId>maven-pmd-plugin</artifactId><configuration><minimumPriority>${NAME}</minimumPriority></configuration></plugin></project>\n";
    let (read, unread) = (pom.replace("NAME", "prio"), pom.replace("NAME", "other"));
    for (name, build, setting) in [
        ("pom.xml", read.as_str(), None),
        ("pom.xml", unread.as_str(), Some("minimumPriority")),
        (
            "build.gradle",
            "pmd { rulesMinimumPriority = lowest }\n",
            Some("rulesMinimumPriority"),
        ),
    ] {
        let (_dir, root) = project(&[engine, (name, build), ("A.java", "class A {}\n")]);
        let expected: Vec<String> = setting
            .map(|setting| {
                format!("the build sets `{setting}` for PMD in a way that rasp cannot read, so it is not followed")
            })
            .into_iter()
            .collect();
        assert_eq!(warnings(&rasp(&root, &["lint", "."])), expected, "{build}");
    }
}
