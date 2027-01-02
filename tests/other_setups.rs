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
                    "src/a.php belongs to {tool}, which {config} sets up (add a mago.toml to use mago), so it was left unformatted"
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
            "src/a.php belongs to Laravel Pint, which composer.json sets up (add a mago.toml to use mago), so it was left unformatted"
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

#[test]
fn settings_that_only_the_build_gives_ktlint_are_named() {
    let kotlin = ("src/A.kt", "package demo\n\nclass A\n");
    let pom = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><kotlin><ktlint><editorConfigOverride><ktlint_code_style>google</ktlint_code_style></editorConfigOverride></ktlint></kotlin></configuration></plugin></project>\n";
    for (name, build, named) in [
        (
            "build.gradle.kts",
            "ktlint {\n  android.set(true)\n  filter { exclude(\"**/gen/**\") }\n}\n",
            Some("`android`, `exclude`"),
        ),
        (
            "build.gradle",
            "spotless { kotlin { target 'src/**/*.kt'; ktlint('1.0').editorConfigOverride(['ktlint_code_style': 'google']) } }\n",
            Some("`editorConfigOverride`"),
        ),
        (
            "build.gradle",
            "spotless { kotlin { target sources; ktlint('1.0').setEditorConfigPath(\"$projectDir/style\") } }\n",
            Some("`setEditorConfigPath`, `target`"),
        ),
        ("pom.xml", pom, Some("`editorConfigOverride`")),
        ("build.gradle", "ktlint { version = '1.0' }\n", None),
        ("build.gradle", "spotless { kotlin { ktlint() } }\n", None),
    ] {
        let (_dir, root) = project(&[(name, build), kotlin]);
        let line = named.map(|named| {
            format!(
                "did not follow {named} that {name} sets for ktlint, which reads .editorconfig only"
            )
        });
        let line: Vec<String> = line.into_iter().collect();
        assert_eq!(warnings(&rasp(&root, &["fmt", "."])), line, "{build}");
        assert_eq!(warnings(&rasp(&root, &["lint", "."])), line, "{build}");
    }
}

#[test]
fn checkstyle_rules_that_cannot_be_found_are_named() {
    let rules = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\"/>\n";
    let pom = "<project><plugin><artifactId>maven-checkstyle-plugin</artifactId><configuration><configLocation>build-tools/checkstyle.xml</configLocation></configuration></plugin></project>\n";
    let gradle = "checkstyle { configFile = file('build-tools/checkstyle.xml') }\n";
    for (name, build) in [("pom.xml", pom), ("build.gradle", gradle)] {
        for (config, used) in [
            ("other/a.xml", "the Google rules"),
            ("checkstyle.xml", "checkstyle.xml"),
        ] {
            let (_dir, root) = project(&[(name, build), (config, rules), ("src/A.java", JAVA)]);
            assert_eq!(
                warnings(&rasp(&root, &["lint", "."])),
                [format!(
                    "the build names the Checkstyle rules build-tools/checkstyle.xml, which rasp cannot find; Java files are checked with {used}"
                )],
                "{build}"
            );
        }
        let found = ("build-tools/checkstyle.xml", rules);
        let (_dir, root) = project(&[(name, build), found, ("src/A.java", JAVA)]);
        assert!(warnings(&rasp(&root, &["lint", "."])).is_empty(), "{build}");
    }
}

#[test]
fn checkstyle_rules_of_a_second_execution_are_named() {
    let rules = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\"/>\n";
    let pom = |locations: &[&str]| {
        let runs = locations.iter().enumerate().map(|(at, name)| {
            format!("<execution><id>run-{at}</id><configuration><configLocation>{name}</configLocation></configuration></execution>")
        });
        let runs = runs.collect::<Vec<_>>().concat();
        format!(
            "<project><plugin><artifactId>maven-checkstyle-plugin</artifactId><executions>{runs}</executions></plugin></project>\n"
        )
    };
    let line = |other: &str, used: &str| {
        vec![format!(
            "the build also names the Checkstyle rules {other}, which rasp does not use; Java files are checked with {used}"
        )]
    };
    for (locations, told) in [
        (
            vec!["org/acme/rules.xml", "one.xml"],
            line("org/acme/rules.xml", "one.xml"),
        ),
        (vec!["one.xml", "two.xml"], line("two.xml", "one.xml")),
        (
            vec![
                "one.xml",
                "${project.basedir}/two.xml",
                "org/acme/rules.xml",
            ],
            line("org/acme/rules.xml (and 1 more)", "one.xml"),
        ),
        (vec!["one.xml", "${project.basedir}/one.xml"], Vec::new()),
        (vec!["one.xml"], Vec::new()),
    ] {
        let build = pom(&locations);
        let (_dir, root) = project(&[
            ("pom.xml", &build),
            ("one.xml", rules),
            ("two.xml", rules),
            ("src/A.java", JAVA),
        ]);
        assert_eq!(warnings(&rasp(&root, &["lint", "."])), told, "{build}");
    }
}

#[test]
fn checkstyle_rules_that_only_a_module_names_are_used() {
    let rules = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\"/>\n";
    let google = "checkstyle/";
    let lint = |files: &[(&str, &str)]| {
        let shared = [
            ("settings.gradle", "include ':app', ':lib'\n"),
            ("quality/checkstyle.xml", rules),
            ("lib/quality.xml", rules),
            ("app/src/main/java/A.java", JAVA),
        ];
        let (_dir, root) = project(&[&shared, files].concat());
        let output = rasp(&root, &["lint", "."]);
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        (text.contains(google), warnings(&output))
    };
    let root = "checkstyle { configDirectory = rootProject.file('quality') }\n";
    let above = "checkstyle { configFile = file('../quality/checkstyle.xml') }\n";
    let own = "checkstyle { configFile = file('quality.xml') }\n";
    for files in [
        vec![("app/build.gradle.kts", root)],
        vec![("app/build.gradle", root), ("lib/build.gradle", above)],
        vec![("lib/build.gradle", own)],
    ] {
        assert_eq!(lint(&files), (false, Vec::new()), "{files:?}");
    }
    let (is_google, told) = lint(&[("app/build.gradle", root), ("lib/build.gradle", own)]);
    assert!(is_google);
    assert!(
        told.iter().any(|line| line.contains("does not follow")),
        "{told:?}"
    );
}

#[test]
fn many_missing_pmd_rule_sets_take_one_line() {
    let build = "pmd { ruleSetFiles = files('one.xml', 'three.xml', 'two.xml') }\n";
    let engine = ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n");
    let (_dir, root) = project(&[("build.gradle", build), engine, ("src/A.java", JAVA)]);
    assert_eq!(
        warnings(&rasp(&root, &["lint", "."])),
        ["the build names the PMD rule sets one.xml, three.xml, two.xml, which rasp cannot use"]
    );
}

#[test]
fn php_of_a_project_that_requires_php_cs_fixer_is_left_alone() {
    for (key, name) in [
        ("require-dev", "friendsofphp/php-cs-fixer"),
        ("require", "php-cs-fixer/shim"),
    ] {
        let package = format!(r#"{{"{key}":{{"{name}":"^3.0"}}}}"#);
        let (_dir, root) = project(&[("composer.json", &package), ("src/a.php", PHP)]);
        let output = rasp(&root, &["fmt", "src"]);
        let text = std::fs::read_to_string(root.join("src/a.php")).unwrap();
        assert_eq!(text, PHP);
        assert_eq!(
            warnings(&output),
            [
                "src/a.php belongs to PHP CS Fixer, which composer.json sets up (add a mago.toml to use mago), so it was left unformatted"
            ]
        );
    }
}

#[test]
fn a_linter_that_only_the_build_sets_up_is_named() {
    let clean = "<?php\n\ndeclare(strict_types=1);\n";
    let detekt = "sets up detekt and is not read; Kotlin files are checked with ktlint";
    let sniffer = "sets up PHP_CodeSniffer and is not read; PHP files are checked with mago";
    let package = r#"{"require-dev":{"squizlabs/php_codesniffer":"^3.0"}}"#;
    let plugin = "plugins { id(\"io.gitlab.arturbosch.detekt\") version \"1.23.0\" }\n";
    let later = "plugins { id(\"io.gitlab.arturbosch.detekt\") version \"1.23.0\" apply false }\n";
    for (files, named) in [
        (
            vec![("composer.json", package), ("src/a.php", clean)],
            format!("composer.json {sniffer}"),
        ),
        (
            vec![
                ("composer.json", package),
                ("phpcs.xml", "<ruleset name=\"a\"/>\n"),
                ("src/a.php", clean),
            ],
            format!("phpcs.xml {sniffer}"),
        ),
        (
            vec![("build.gradle.kts", plugin), ("app/src/App.kt", KOTLIN)],
            format!("build.gradle.kts {detekt}"),
        ),
        (
            vec![
                ("build.gradle.kts", later),
                (
                    "app/build.gradle",
                    "detekt {\n  config.setFrom('x.yml')\n}\n",
                ),
                ("app/src/App.kt", KOTLIN),
            ],
            format!("app/build.gradle {detekt}"),
        ),
        (
            vec![("build.gradle.kts", later), ("app/src/App.kt", KOTLIN)],
            String::new(),
        ),
        (
            vec![
                ("build.gradle", "// detekt\nplugins { id 'java' }\n"),
                ("app/src/App.kt", KOTLIN),
            ],
            String::new(),
        ),
    ] {
        let (_dir, root) = project(&files);
        let mut shown = warnings(&rasp(&root, &["lint", "."]));
        shown.retain(|line| line.contains("is not read"));
        let expected: Vec<String> = Some(named)
            .filter(|line| !line.is_empty())
            .into_iter()
            .collect();
        assert_eq!(shown, expected, "{files:?}");
    }
}

#[test]
fn lint_rules_of_a_biome_config_are_named() {
    let code = ("web/src/a.js", "export const a = 1;\n");
    let rules = "{\n  // rules\n  \"linter\": { \"rules\": { \"style\": { \"useConst\": \"error\" } } }\n}\n";
    let shared = r#"{"extends":["@org/config/biome"]}"#;
    let line = |config: &str| {
        vec![format!(
            "did not read the lint rules that {config} sets for Biome; JavaScript and TypeScript files are checked with oxlint"
        )]
    };
    for (files, expected) in [
        (vec![("biome.jsonc", rules), code], line("biome.jsonc")),
        (
            vec![("web/biome.json", rules), code],
            line("web/biome.json"),
        ),
        (
            vec![
                ("biome.json", shared),
                (
                    "node_modules/@org/config/package.json",
                    r#"{"exports":{"./biome":"./b.json"}}"#,
                ),
                ("node_modules/@org/config/b.json", rules),
                code,
            ],
            line("biome.json"),
        ),
        (
            vec![
                ("biome.json", r#"{"linter":{"enabled":false,"rules":{}}}"#),
                code,
            ],
            Vec::new(),
        ),
        (
            vec![("biome.json", r#"{"formatter":{"lineWidth":100}}"#), code],
            Vec::new(),
        ),
        (
            vec![("biome.json", rules), (".oxlintrc.json", "{}"), code],
            Vec::new(),
        ),
        (
            vec![("biome.json", rules), ("a.css", "a {\n  color: red;\n}\n")],
            Vec::new(),
        ),
    ] {
        let (_dir, root) = project(&files);
        let mut shown = warnings(&rasp(&root, &["lint", "."]));
        shown.retain(|line| line.contains("Biome"));
        assert_eq!(shown, expected, "{files:?}");
    }
}

#[test]
fn a_biome_config_from_a_package_is_followed_or_named() {
    let own = r#"{"extends":["@org/config/biome"]}"#;
    let code = "const a = \"b\"\n";
    let manifest = (
        "node_modules/@org/config/package.json",
        r#"{"exports":{"./biome":"./b.json"}}"#,
    );
    let settings = (
        "node_modules/@org/config/b.json",
        r#"{"javascript":{"formatter":{"quoteStyle":"single"}}}"#,
    );
    let (_dir, root) = project(&[("biome.json", own), manifest, settings, ("a.js", code)]);
    let output = rasp(&root, &["fmt", "a.js"]);
    let text = std::fs::read_to_string(root.join("a.js")).unwrap();
    assert_eq!(text, "const a = 'b';\n", "{output:?}");
    assert!(warnings(&output).is_empty(), "{output:?}");
    let (_dir, root) = project(&[("biome.json", own), ("a.js", code)]);
    let output = rasp(&root, &["fmt", "a.js"]);
    let shown = String::from_utf8_lossy(&output.stderr);
    assert!(
        shown.contains("biome config extends `@org/config/biome`, which was not found; its settings are not followed"),
        "{shown}"
    );
}

#[test]
fn a_biome_config_does_not_hide_an_eslint_config_below_it() {
    let (_dir, root) = project(&[
        ("biome.json", r#"{"formatter":{"lineWidth":100}}"#),
        ("packages/a/.eslintrc.json", "{}"),
        ("packages/a/x.js", "export const a = 1;\n"),
    ]);
    for target in [".", "packages/a/x.js"] {
        let shown = warnings(&rasp(&root, &["lint", target]));
        assert_eq!(shown.len(), 1, "{target}: {shown:?}");
        assert!(
            shown[0].starts_with("packages/a/.eslintrc.json sets up ESLint"),
            "{shown:?}"
        );
    }
}

#[test]
fn biome_configs_that_share_a_base_are_followed() {
    let own = r#"{"extends":["@org/config/base.json","@org/config/react.json"],"overrides":[{"includes":["x"],"linter":{"rules":{}}}]}"#;
    let base = r#"{"javascript":{"formatter":{"quoteStyle":"single"}}}"#;
    let (_dir, root) = project(&[
        ("biome.json", own),
        ("node_modules/@org/config/package.json", "{}"),
        ("node_modules/@org/config/base.json", base),
        (
            "node_modules/@org/config/react.json",
            r#"{"extends":["./base.json"]}"#,
        ),
        ("a.js", "export const a = \"b\"\n"),
    ]);
    let output = rasp(&root, &["fmt", "a.js"]);
    let text = std::fs::read_to_string(root.join("a.js")).unwrap();
    assert_eq!(text, "export const a = 'b';\n", "{output:?}");
    let shown = warnings(&rasp(&root, &["lint", "."]));
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("biome.json sets for Biome"), "{shown:?}");
}

#[test]
fn a_biome_config_below_another_config_is_named() {
    let rules = r#"{"linter":{"rules":{"style":{"useConst":"error"}}}}"#;
    let code = ("packages/a/x.js", "export const a = 1;\n");
    for above in [
        ("biome.json", r#"{"formatter":{"lineWidth":100}}"#),
        (
            "biome.json",
            r#"{"linter":{"enabled":false},"overrides":[{"includes":["x"],"linter":{"enabled":false}}]}"#,
        ),
        ("eslint.config.js", "export default [];\n"),
    ] {
        let (_dir, root) = project(&[above, ("packages/a/biome.json", rules), code]);
        let shown = warnings(&rasp(&root, &["lint", "."]));
        let named = shown
            .iter()
            .any(|line| line.contains("packages/a/biome.json sets for Biome"));
        assert!(named, "{above:?}: {shown:?}");
    }
}

#[test]
fn setups_in_folders_for_tools_are_found() {
    let fixer = r#"{"require":{"friendsofphp/php-cs-fixer":"^3.0",}}"#;
    for (name, tool) in [
        ("tools/php-cs-fixer/composer.json", "PHP CS Fixer"),
        ("vendor-bin/cs/composer.json", "PHP CS Fixer"),
        ("composer.json", "PHP CS Fixer"),
    ] {
        let mut files = vec![("composer.json", "{}\n"), ("src/a.php", PHP)];
        files.push((name, fixer));
        let (_dir, root) = project(&files);
        let output = rasp(&root, &["fmt", "src"]);
        assert_eq!(
            std::fs::read_to_string(root.join("src/a.php")).unwrap(),
            PHP
        );
        let expected = format!(
            "src/a.php belongs to {tool}, which {name} sets up (add a mago.toml to use mago), so it was left unformatted"
        );
        assert_eq!(warnings(&output), [expected]);
    }
    let code = ("app/src/App.kt", KOTLIN);
    let plugin = "plugins { id(\"io.gitlab.arturbosch.detekt\") }\n";
    for (files, named) in [
        (
            vec![
                ("buildSrc/src/main/kotlin/my.conv.gradle.kts", plugin),
                code,
            ],
            true,
        ),
        (
            vec![
                (
                    "pom.xml",
                    "<project><plugin><artifactId>detekt-maven-plugin</artifactId></plugin></project>\n",
                ),
                code,
            ],
            true,
        ),
        (
            vec![
                (
                    "build.gradle.kts",
                    "plugins {\n    alias(libs.plugins.detekt).apply(false)\n}\n",
                ),
                code,
            ],
            false,
        ),
        (
            vec![
                (
                    "build.gradle",
                    "buildscript {\n  dependencies {\n    classpath 'io.gitlab.arturbosch.detekt:detekt-gradle-plugin:1'\n  }\n}\n",
                ),
                code,
            ],
            false,
        ),
    ] {
        let (_dir, root) = project(&files);
        let shown = warnings(&rasp(&root, &["lint", "."]));
        let found = shown.iter().any(|line| line.contains("sets up detekt"));
        assert_eq!(found, named, "{files:?}: {shown:?}");
    }
}

#[test]
fn a_chain_of_biome_configs_ends_and_a_deep_composer_file_is_left_alone() {
    let mut files = vec![(
        "biome.json".to_owned(),
        r#"{"extends":["./b0.json","./b0.json"]}"#.to_owned(),
    )];
    for at in 0..40 {
        let next = at + 1;
        files.push((
            format!("b{at}.json"),
            format!(r#"{{"extends":["./b{next}.json","./b{next}.json"]}}"#),
        ));
    }
    files.push((
        "b40.json".to_owned(),
        r#"{"javascript":{"formatter":{"quoteStyle":"single"}}}"#.to_owned(),
    ));
    files.push(("a.js".to_owned(), "export const a = \"b\"\n".to_owned()));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let (_dir, root) = project(&files);
    let output = rasp(&root, &["fmt", "a.js"]);
    let text = std::fs::read_to_string(root.join("a.js")).unwrap();
    assert_eq!(text, "export const a = 'b';\n", "{output:?}");
    let deep = "[".repeat(200_000);
    let (_dir, root) = project(&[("tools/x/composer.json", deep.as_str()), ("src/a.php", PHP)]);
    let output = rasp(&root, &["fmt", "src"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn a_setup_that_is_not_there_is_not_named() {
    let rules = r#""linter":{"rules":{"style":{"useConst":"error"}}}"#;
    let on =
        format!(r#"{{"linter":{{"enabled":false}},"overrides":[{{"includes":["x"],{rules}}}]}}"#);
    let js = ("a.js", "export const a = 1;\n");
    let (_dir, root) = project(&[("biome.json", &on), js]);
    assert_eq!(warnings(&rasp(&root, &["lint", "."])).len(), 1);
    let code = ("app/src/App.kt", KOTLIN);
    for file in [
        (
            "settings.gradle.kts",
            "pluginManagement {\n  plugins {\n    id(\"io.gitlab.arturbosch.detekt\") version \"1.23\"\n  }\n}\ninclude(\":tools:detekt\")\n",
        ),
        (
            "build.gradle.kts",
            "dependencies {\n  implementation(\"io.gitlab.arturbosch.detekt:detekt-api:1.23\")\n}\n",
        ),
        (
            "pom.xml",
            "<project><!-- <artifactId>detekt-maven-plugin</artifactId> --></project>\n",
        ),
    ] {
        let (_dir, root) = project(&[file, code]);
        let shown = warnings(&rasp(&root, &["lint", "."]));
        assert!(
            !shown.iter().any(|line| line.contains("detekt")),
            "{file:?}: {shown:?}"
        );
    }
    let tool = r#"{"autoload":{"psr-4":{"A\\":"src"}},"require-dev":{"friendsofphp/php-cs-fixer":"^3.0"}}"#;
    let (_dir, root) = project(&[("tools/gen/composer.json", tool), ("src/a.php", PHP)]);
    drop(rasp(&root, &["fmt", "src"]));
    assert_ne!(
        std::fs::read_to_string(root.join("src/a.php")).unwrap(),
        PHP
    );
}

#[test]
fn biome_configs_that_extend_each_other_from_two_folders_end() {
    let both = r#"{"extends":["../c/b.json","../d/b.json"],"linter":{"rules":{}}}"#;
    let (_dir, root) = project(&[
        ("biome.json", r#"{"extends":["./c/b.json"]}"#),
        ("c/b.json", both),
        ("d/b.json", both),
        ("a.js", "export const a = 1;\n"),
    ]);
    assert_eq!(rasp(&root, &["lint", "a.js"]).status.code(), Some(0));
    assert_eq!(rasp(&root, &["fmt", "a.js"]).status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn a_linked_biome_config_extends_the_file_beside_the_link() {
    let (_dir, root) = project(&[
        ("biome.json", r#"{"extends":["./l/b.json","./r/b.json"]}"#),
        ("shared.json", r#"{"extends":["./own.json"]}"#),
        (
            "l/own.json",
            r#"{"javascript":{"formatter":{"quoteStyle":"double"}}}"#,
        ),
        (
            "r/own.json",
            r#"{"javascript":{"formatter":{"quoteStyle":"single"}}}"#,
        ),
        ("a.js", "const a = \"x\";\n"),
    ]);
    for side in ["l", "r"] {
        std::os::unix::fs::symlink("../shared.json", root.join(side).join("b.json")).unwrap();
    }
    assert!(rasp(&root, &["fmt", "a.js"]).status.success());
    let text = std::fs::read_to_string(root.join("a.js")).unwrap();
    assert_eq!(text, "const a = 'x';\n");
}

#[test]
fn a_setup_that_is_not_read_is_named_on_every_run() {
    let (_dir, root) = project(&[
        ("a.py", "x = 1\n"),
        ("web/a.js", "export const a = 1;\n"),
        ("eslint.config.mjs", "export default [];\n"),
        (".stylelintrc.json", "{}\n"),
    ]);
    let old = std::time::SystemTime::now() - std::time::Duration::from_mins(1);
    for name in ["a.py", "web/a.js", "eslint.config.mjs", ".stylelintrc.json"] {
        let file = std::fs::File::options().write(true).open(root.join(name));
        file.unwrap().set_modified(old).unwrap();
    }
    for run in 0..4 {
        let shown = warnings(&rasp(&root, &["lint"]));
        assert_eq!(shown.len(), 2, "{run}: {shown:?}");
        assert!(shown[0].contains("ESLint and is not read"), "{shown:?}");
        assert!(shown[1].contains("Stylelint and is not read"), "{shown:?}");
    }
}

#[test]
fn a_setup_above_nested_configs_is_named_once() {
    let clean = "<?php\n\ndeclare(strict_types=1);\n";
    let (_dir, root) = project(&[
        ("phpcs.xml", "<ruleset name=\"a\"/>\n"),
        ("rasp.toml", ""),
        ("a.php", clean),
        ("sub/rasp.toml", ""),
        ("sub/a.php", clean),
    ]);
    let shown = warnings(&rasp(&root, &["lint"]));
    let named = shown.iter().filter(|line| line.contains("PHP_CodeSniffer"));
    assert_eq!(named.count(), 1, "{shown:?}");
}

#[test]
fn the_settings_of_vite_plus_are_named_as_not_read() {
    let config = |body: &str| format!("import {{ defineConfig }} from \"vite-plus\";\n{body}\n");
    let both = "{ fmt: { semi: false }, lint: { rules: {} } }";
    let source = ("src/a.ts", "export const a = 1;\n");
    let named = |files: &[(&str, &str)], command: &str| {
        let (_dir, root) = project(files);
        let told = warnings(&rasp(&root, &[command, "src"]));
        told.iter().filter(|line| line.contains("Vite+")).count()
    };
    for body in [
        format!("export default defineConfig({both});"),
        format!("export default defineConfig(() => ({both}));"),
        format!("export default defineConfig(() => {{ return {both}; }});"),
        format!("const config = {both};\nexport default config;"),
    ] {
        let files = [("vite.config.ts", &*config(&body)), source];
        assert_eq!(named(&files, "fmt"), 1, "{body}");
        assert_eq!(named(&files, "lint"), 1, "{body}");
    }
    let text = config(&format!("export default defineConfig({both});"));
    let vite = ("vite.config.ts", text.as_str());
    let own = "[fmt]\nsemi = false\n\n[lint.javascript.rules]\nno-var = \"error\"\n";
    for command in ["fmt", "lint"] {
        assert_eq!(named(&[vite, source, ("rasp.toml", own)], command), 0);
        let other = config("export default defineConfig({ plugins: [] }); // fmt lint");
        assert_eq!(named(&[("vite.config.ts", &*other), source], command), 0);
    }
    assert_eq!(named(&[vite, source, (".oxfmtrc.json", "{}")], "fmt"), 0);
    assert_eq!(named(&[vite, source, (".oxlintrc.json", "{}")], "lint"), 0);
}
