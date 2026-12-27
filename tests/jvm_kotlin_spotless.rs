use std::path::{Path, PathBuf};
use std::process::Command;

const KOTLIN: &str = "package demo\n\nclass  App {\n  val x=1\n}\n";
const FOUR: &str = "package demo\n\nclass App {\n    val x = 1\n}\n";
const TWO: &str = "package demo\n\nclass App {\n  val x = 1\n}\n";
const THREE: &str = "package demo\n\nclass App {\n   val x = 1\n}\n";
const SCRIPT: &str = "val x=1\n";
const SCRIPT_DONE: &str = "val x = 1\n";
const APP: &str = "src/main/kotlin/App.kt";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        write(&root, rel, text);
    }
    (dir, root)
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn rasp(root: &Path, args: &[&str]) -> String {
    rasp_at_home(root, root, args)
}

fn rasp_at_home(home: &Path, root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

fn assert_kept(root: &Path, file: &str, before: &str, reason: &str) {
    let shown = rasp(root, &["fmt", "."]);
    assert!(
        shown.contains(&format!("warning: {file} {reason}")),
        "{file}\n{shown}"
    );
    assert_eq!(read(root, file), before, "{shown}");
}

#[test]
fn overrides_that_spotless_gives_ktlint_are_followed() {
    let plugin = "class Style : Plugin<Project> {\n  override fun apply(target: Project) {\n    target.extensions.configure<SpotlessExtension> {\n      kotlin {\n        ktlint().editorConfigOverride(rules)\n      }\n    }\n  }\n}\n";
    let map = "val rules: Map<String, String> = mapOf(\n  // two columns\n  \"indent_size\" to \"2\",\n)\n";
    for files in [
        &[(
            "build.gradle",
            "spotless {\n  kotlin {\n    ktlint('1.0').editorConfigOverride([\n      // two columns\n      'indent_size': '2',\n      ktlint_standard_filename: 'disabled',\n    ])\n  }\n}\n",
        )][..],
        &[(
            "build.gradle.kts",
            "subprojects {\n  apply(plugin = \"com.diffplug.spotless\")\n}\nallprojects {\n  configure<SpotlessExtension> {\n    kotlin {\n      ktlint(libs.versions.ktlint.get())\n        .editorConfigOverride(mapOf(\"indent_size\" to 2, \"android\" to true))\n    }\n  }\n}\n",
        )],
        &[(
            "build.gradle.kts",
            "spotless { kotlin { ktlint().editorConfigOverride(rules) } }\n\nprivate val rules = buildMap {\n  put(\"indent_size\", \"2\")\n  put(\"ktlint_standard_filename\", \"disabled\")\n}\n\nval other = 1\n",
        )],
        &[
            ("buildSrc/build.gradle.kts", "plugins { `kotlin-dsl` }\n"),
            ("buildSrc/src/main/kotlin/Style.kt", plugin),
            ("buildSrc/src/main/kotlin/Rules.kt", map),
            ("build.gradle.kts", "plugins { id(\"style\") }\n"),
        ],
    ] {
        let (_dir, root) = project(files);
        write(&root, APP, KOTLIN);
        let shown = rasp(&root, &["fmt", "src"]);
        assert_eq!(read(&root, APP), TWO, "{shown}");
        assert!(!shown.contains("did not follow"), "{shown}");
        let again = rasp(&root, &["fmt", "--check", "src"]);
        assert!(again.contains("✓ 0 files need formatting"), "{again}");
        let found = rasp(&root, &["lint", "src"]);
        assert!(!found.contains("ktlint/"), "{found}");
        assert!(!found.contains("did not follow"), "{found}");

        write(&root, APP, KOTLIN);
        let fixed = rasp(&root, &["lint", "--fix", "src"]);
        assert_eq!(read(&root, APP), TWO, "{fixed}");
    }
}

#[test]
fn an_override_makes_the_style_of_intellij_the_default() {
    let kept = "val a = f(\n    1,\n)\n";
    let moved = "val a =\n    f(\n        1,\n    )\n";
    let step = "kotlin { ktlint().editorConfigOverride(['android': 'true']) }";
    let own = "kotlin { ktlint().editorConfigOverride(['ktlint_code_style': 'ktlint_official']) }";
    let style = "root = true\n[*.kts]\nktlint_code_style = ktlint_official\n";
    for (step, config, wanted) in [
        (step, "", kept),
        (step, "root = true\n[*.kt]\nindent_size = 4\n", kept),
        (step, "ktlint_code_style = ktlint_official\n[*.kt]\n", kept),
        (step, style, moved),
        (own, "", moved),
        ("kotlin { ktlint() }", "", moved),
    ] {
        let build = format!("subprojects {{\n  spotless {{\n    {step}\n  }}\n}}\n");
        let (_dir, root) = project(&[
            (".editorconfig", config),
            ("settings.gradle", "include ':app'\n"),
            ("build.gradle", &build),
            ("app/build.gradle", "plugins { id 'java' }\n"),
            ("app/App.kt", kept),
        ]);
        let shown = rasp(&root, &["fmt", "app"]);
        assert_eq!(
            read(&root, "app/App.kt"),
            wanted,
            "{step} {config}\n{shown}"
        );
        write(&root, "app/App.kt", moved);
        write(&root, ".editorconfig", style);
        let shown = rasp(&root, &["fmt", "--check", "app"]);
        assert!(
            shown.contains("✓ 0 files need formatting"),
            "{step}\n{shown}"
        );
    }
}

#[test]
fn a_spotless_step_of_maven_is_followed() {
    let pom = |kotlin: &str| {
        format!(
            "<project><build><plugins><plugin>\n<groupId>com.diffplug.spotless</groupId><artifactId>spotless-maven-plugin</artifactId>\n<configuration><kotlin>{kotlin}</kotlin></configuration>\n</plugin></plugins></build></project>\n"
        )
    };
    let gen_file = "src/gen/Made.kt";
    let pom_of = |size: &str| {
        pom(&format!(
            "<excludes><exclude>src/gen/**</exclude></excludes><ktlint><editorConfigOverride>\n<indent_size>{size}</indent_size>\n</editorConfigOverride></ktlint>"
        ))
    };
    let (_dir, root) = project(&[("pom.xml", &pom_of("3")), (APP, KOTLIN), (gen_file, KOTLIN)]);
    let shown = rasp(&root, &["fmt", "src"]);
    assert_eq!(read(&root, APP), THREE, "{shown}");
    assert!(!shown.contains("did not follow"), "{shown}");
    let excluded = "is under the Spotless `targetExclude` of pom.xml";
    assert_kept(&root, gen_file, KOTLIN, excluded);

    write(&root, "pom.xml", &pom_of("${size}"));
    write(&root, APP, KOTLIN);
    let reason = "belongs to Spotless, which gives ktlint an `editorConfigOverride` in pom.xml";
    assert_kept(&root, APP, KOTLIN, reason);
}

#[test]
fn a_spotless_step_of_a_parent_in_the_local_maven_repository_is_followed() {
    let parent = |kotlin: &str| {
        format!(
            "<project><build><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><kotlin>{kotlin}</kotlin></configuration></plugin></build></project>\n"
        )
    };
    let three = parent(
        "<ktlint><editorConfigOverride><indent_size>3</indent_size></editorConfigOverride></ktlint>",
    );
    let ktfmt = parent("<ktfmt></ktfmt>");
    let (_home, home) = project(&[
        (".m2/repository/org/acme/three/7/three-7.pom", &three),
        (".m2/repository/org/acme/ktfmt/7/ktfmt-7.pom", &ktfmt),
    ]);
    let run = |name: &str, files: &[(&str, &str)]| {
        let pom = format!(
            "<project><parent><groupId>org.acme</groupId><artifactId>{name}</artifactId><version>7</version><relativePath/></parent></project>\n"
        );
        let (_dir, root) = project(&[&[("pom.xml", pom.as_str()), (APP, KOTLIN)], files].concat());
        let mut last = String::new();
        for _ in 0..2 {
            last = rasp_at_home(&home, &root, &["fmt", "src"]);
        }
        (read(&root, APP), last)
    };
    let (text, shown) = run("three", &[]);
    assert_eq!(text, THREE, "{shown}");
    assert!(!shown.contains("warning"), "{shown}");
    let (text, shown) = run("ktfmt", &[]);
    assert_eq!(text, KOTLIN, "{shown}");
    assert!(shown.contains("belongs to ktfmt"), "{shown}");
    let lost = "did not find org.acme:lost:7, the parent of pom.xml, in the local Maven repository";
    let (text, shown) = run("lost", &[]);
    assert_eq!(text, FOUR, "{shown}");
    assert!(shown.contains(lost), "{shown}");
    let own = "[*.kt]\nktlint_code_style = ktlint_official\n";
    let (text, shown) = run("lost", &[(".editorconfig", own)]);
    assert_eq!(text, FOUR, "{shown}");
    assert!(!shown.contains(lost), "{shown}");
}

#[test]
fn another_formatter_that_spotless_runs_keeps_the_kotlin_files() {
    let pom = |tool: &str| {
        format!(
            "<project><build><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><kotlin>{tool}</kotlin></configuration></plugin></build></project>\n"
        )
    };
    let step = "val ktfmt = KtrsStep.create(KtrsOptions.kotlinlang())\n";
    for (name, build, tool) in [
        (
            "build.gradle.kts",
            format!("{step}spotless {{ kotlin {{ addStep(ktfmt) }} }}\n"),
            "`addStep` of Spotless",
        ),
        (
            "build.gradle",
            "spotless { kotlin { diktat('2.0.0').configFile('diktat.yml') } }\n".to_owned(),
            "diktat",
        ),
        (
            "build.gradle",
            "spotless { kotlin { prettier(['prettier': '3.0.0']) } }\n".to_owned(),
            "Prettier",
        ),
        ("pom.xml", pom("<diktat/>"), "diktat"),
        ("pom.xml", pom("<prettier></prettier>"), "Prettier"),
    ] {
        let (_dir, root) = project(&[(name, build.as_str()), (APP, KOTLIN)]);
        let reason = format!("belongs to {tool}, which {name} sets up");
        assert_kept(&root, APP, KOTLIN, &reason);
        let style = "[*.kt]\nktlint_code_style = ktlint_official\n";
        write(&root, ".editorconfig", style);
        let shown = rasp(&root, &["fmt", "src"]);
        assert_eq!(read(&root, APP), FOUR, "{shown}");
    }
    let both = "spotless { kotlin { addStep(license); ktlint() } }\n";
    let (_dir, root) = project(&[("build.gradle", both), (APP, KOTLIN)]);
    let shown = rasp(&root, &["fmt", "src"]);
    assert_eq!(read(&root, APP), FOUR, "{shown}");
}

#[test]
fn a_changed_override_is_not_hidden_by_the_cache() {
    let build = |size: usize| {
        format!(
            "spotless {{ kotlin {{ ktlint().editorConfigOverride(['indent_size': '{size}']) }} }}\n"
        )
    };
    let (_dir, root) = project(&[("build.gradle", &build(2)), (APP, TWO)]);
    for _ in 0..2 {
        let checked = rasp(&root, &["fmt", "--check", "src"]);
        assert!(checked.contains("✓ 0 files need formatting"), "{checked}");
        let found = rasp(&root, &["lint", "src"]);
        assert!(!found.contains("ktlint/standard/indent"), "{found}");
    }
    write(&root, "build.gradle", &build(3));
    let found = rasp(&root, &["lint", "src"]);
    assert!(found.contains("ktlint/standard/indent"), "{found}");
    let shown = rasp(&root, &["fmt", "src"]);
    assert_eq!(read(&root, APP), THREE, "{shown}");
}

#[test]
fn overrides_that_cannot_be_read_leave_the_kotlin_files_alone() {
    for given in [
        "rules",
        "mapOf(\"indent_size\" to size)",
        "mapOf(\"indent_size\" to \"2\") + more",
        "if (a) mapOf(\"indent_size\" to \"2\") else mapOf()",
        "mapOf(\"indent_size\" to \"$size\")",
    ] {
        let build = format!("spotless {{ kotlin {{ ktlint().editorConfigOverride({given}) }} }}\n");
        let (_dir, root) = project(&[("build.gradle.kts", &build), (APP, KOTLIN)]);
        let reason =
            "belongs to Spotless, which gives ktlint an `editorConfigOverride` in build.gradle.kts";
        assert_kept(&root, APP, KOTLIN, reason);
        let found = rasp(&root, &["lint", "src"]);
        assert!(
            found.contains("did not follow `editorConfigOverride`"),
            "{given}\n{found}"
        );

        write(
            &root,
            ".editorconfig",
            "[*.kt]\nktlint_code_style = intellij_idea\n",
        );
        let shown = rasp(&root, &["fmt", "src"]);
        assert_eq!(read(&root, APP), FOUR, "{given}\n{shown}");
    }
}

#[test]
fn what_is_not_followed_is_told_on_every_run() {
    let build = "plugins { id(\"org.jlleitschuh.gradle.ktlint\") version \"14\" }\nktlint {\n  android.set(true)\n}\n";
    let (_dir, root) = project(&[("build.gradle.kts", build), (APP, KOTLIN)]);
    let told = "did not follow `android` that build.gradle.kts sets for ktlint";
    for args in [
        &["fmt", "src"][..],
        &["fmt", "src"],
        &["fmt", "--check", "src"],
    ] {
        let shown = rasp(&root, args);
        assert!(shown.contains(told), "{shown}");
        assert_eq!(read(&root, APP), FOUR, "{shown}");
    }
}

#[test]
fn kotlin_files_outside_the_targets_of_spotless_are_left_alone() {
    let build = "subprojects {\n  spotless {\n    kotlin {\n      target 'src/**/*.kt'\n      targetExclude 'src/gen/**', '**/Old.kt'\n      ktlint()\n    }\n  }\n}\n";
    let (_dir, root) = project(&[
        ("settings.gradle", "include ':app'\n"),
        ("build.gradle", build),
        ("app/src/App.kt", KOTLIN),
        ("app/src/a/Old.kt", KOTLIN),
        ("app/src/gen/Made.kt", KOTLIN),
        ("app/tools/Tool.kt", KOTLIN),
    ]);
    let excluded = "is under the Spotless `targetExclude` of build.gradle";
    for file in ["app/src/a/Old.kt", "app/src/gen/Made.kt"] {
        assert_kept(&root, file, KOTLIN, excluded);
    }
    let outside = "is outside the Spotless `target` of build.gradle";
    assert_kept(&root, "app/tools/Tool.kt", KOTLIN, outside);
    assert_eq!(read(&root, "app/src/App.kt"), FOUR);
    let found = rasp(&root, &["lint", "app"]);
    assert!(!found.contains("did not follow"), "{found}");
}

#[test]
fn every_branch_of_a_target_with_a_condition_counts() {
    let plugin = "class Style : Plugin<Project> {\n  override fun apply(target: Project) {\n    val spotless = target.extensions.getByName(\"spotless\") as SpotlessExtension\n    spotless.apply {\n      kotlin {\n        if (path == \":\") {\n          it.target(\"tools/src/**/*.kt\")\n        } else {\n          it.target(\"app/src/**/*.kt\")\n        }\n        it.ktlint()\n      }\n    }\n  }\n}\n";
    let (_dir, root) = project(&[
        ("buildSrc/src/main/kotlin/Style.kt", plugin),
        ("build.gradle.kts", "plugins { id(\"style\") }\n"),
        ("app/src/App.kt", KOTLIN),
        ("tools/src/Tool.kt", KOTLIN),
        ("other/Other.kt", KOTLIN),
    ]);
    let reason = "is outside the Spotless `target` of buildSrc/src/main/kotlin/Style.kt";
    assert_kept(&root, "other/Other.kt", KOTLIN, reason);
    assert_eq!(read(&root, "app/src/App.kt"), FOUR);
    assert_eq!(read(&root, "tools/src/Tool.kt"), FOUR);
}

#[test]
fn kotlin_scripts_follow_the_step_for_scripts() {
    for (steps, kotlin, script) in [
        (
            "kotlin { ktlint() }\n  kotlinGradle { ktfmt() }",
            FOUR,
            SCRIPT,
        ),
        (
            "kotlin { ktfmt() }\n  kotlinGradle { ktlint() }",
            KOTLIN,
            SCRIPT_DONE,
        ),
        (
            "kotlin { ktfmt() }\n  kotlinGradle { target(\"*.kts\"); ktlint() }",
            KOTLIN,
            SCRIPT_DONE,
        ),
        ("kotlin { ktfmt() }", KOTLIN, SCRIPT),
        ("kotlin { ktlint() }", FOUR, SCRIPT_DONE),
        ("kotlin { target(\"**/*.kt\"); ktlint() }", FOUR, SCRIPT),
    ] {
        let build = format!("spotless {{\n  {steps}\n}}\n");
        let (_dir, root) = project(&[("build.gradle", &build), (APP, KOTLIN), ("run.kts", SCRIPT)]);
        let shown = rasp(&root, &["fmt", "src", "run.kts"]);
        assert_eq!(read(&root, APP), kotlin, "{steps}\n{shown}");
        assert_eq!(read(&root, "run.kts"), script, "{steps}\n{shown}");
    }
}
