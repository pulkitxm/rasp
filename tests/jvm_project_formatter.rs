use std::path::{Path, PathBuf};
use std::process::Command;

const JAVA: &str = "package demo;\npublic class App{void go( ){int x=1;}}\n";
const KOTLIN: &str = "package demo\n\nclass  App {\n  val x=1\n}\n";

const POM_SPOTLESS_ECLIPSE: &str = "<project><build><plugins><plugin>\n<artifactId>spotless-maven-plugin</artifactId>\n<configuration><java><eclipse><file>style.xml</file></eclipse></java></configuration>\n</plugin></plugins></build></project>\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn fmt(root: &Path, target: &str) -> String {
    let (_, stdout, stderr) = rasp(root, &[target]);
    stdout + &stderr
}

fn assert_left_alone(root: &Path, file: &str, tool: &str, build: &str) {
    let folder = file.split('/').next().unwrap();
    let by = format!("belongs to {tool}");
    for _ in 0..2 {
        let (code, stdout, stderr) = rasp(root, &[folder]);
        assert_eq!(code, Some(0), "{stdout}{stderr}");
        assert_eq!(stderr.matches(&by).count(), 1, "{stderr}");
        assert!(
            stderr.contains(&format!(", which {build} sets up (")),
            "{stderr}"
        );
        assert!(
            stderr.contains(&format!("warning: {file} {by}")),
            "{stderr}"
        );
        assert!(stdout.contains("1 file skipped"), "{stdout}");
    }
    let (code, stdout, stderr) = rasp(root, &["--check", "--output-format", "json", folder]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1, "{stdout}");
    assert_eq!(report["skipped"][0]["path"], file, "{stdout}");
    let (code, stdout, stderr) = rasp(root, &["--check", "--strict", folder]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn java_is_left_alone_when_the_build_names_another_formatter() {
    let builds: &[(&[(&str, &str)], &str)] = &[
        (&[("pom.xml", POM_SPOTLESS_ECLIPSE)], "pom.xml"),
        (
            &[(
                "pom.xml",
                "<project><plugin><artifactId>spotless-maven-plugin</artifactId><java><palantirJavaFormat/></java></plugin></project>\n",
            )],
            "pom.xml",
        ),
        (
            &[(
                "pom.xml",
                "<project><plugin>\n<artifactId>formatter-maven-plugin</artifactId>\n</plugin></project>\n",
            )],
            "pom.xml",
        ),
        (
            &[(
                "pom.xml",
                "<project><plugin>\n<artifactId>spring-javaformat-maven-plugin</artifactId>\n</plugin></project>\n",
            )],
            "pom.xml",
        ),
        (
            &[(
                "build.gradle",
                "plugins {\n  id 'com.diffplug.spotless'\n}\nspotless {\n  java {\n    palantirJavaFormat()\n  }\n}\n",
            )],
            "build.gradle",
        ),
        (
            &[(
                "build.gradle",
                "plugins {\n  id 'io.spring.javaformat'\n}\n",
            )],
            "build.gradle",
        ),
        (
            &[
                ("settings.gradle.kts", "rootProject.name = \"demo\"\n"),
                (
                    "gradle/plugins/src/main/kotlin/style.gradle.kts",
                    "plugins {\n  id(\"com.diffplug.spotless\")\n}\nspotless {\n  java {\n    eclipse(version).configFile(file)\n  }\n}\n",
                ),
            ],
            "gradle/plugins/src/main/kotlin/style.gradle.kts",
        ),
        (
            &[
                (
                    "settings.gradle.kts",
                    "pluginManagement {\n  includeBuild(\"conventions\")\n}\n",
                ),
                (
                    "conventions/src/main/kotlin/style.gradle.kts",
                    "spotless { java { palantirJavaFormat() } }\n",
                ),
            ],
            "conventions/src/main/kotlin/style.gradle.kts",
        ),
        (
            &[
                ("parent/pom.xml", POM_SPOTLESS_ECLIPSE),
                (
                    "core/pom.xml",
                    "<project><parent><artifactId>parent</artifactId><relativePath>../parent/pom.xml</relativePath></parent></project>\n",
                ),
            ],
            "parent/pom.xml",
        ),
    ];
    for (build, named) in builds {
        let mut files = build.to_vec();
        files.push(("core/src/main/java/demo/App.java", JAVA));
        let (_dir, root) = project(&files);
        assert_left_alone(&root, "core/src/main/java/demo/App.java", "", named);
        assert_eq!(read(&root, "core/src/main/java/demo/App.java"), JAVA);
    }
}

#[test]
fn java_is_left_alone_when_a_step_of_spotless_formats_it() {
    let file = "src/main/java/demo/App.java";
    for (step, tool) in [
        ("clangFormat('17.0.6')", "clang-format"),
        ("idea()", "the formatter of IntelliJ IDEA"),
        ("prettier()", "Prettier"),
        ("princeOfSpace()", "prince-of-space"),
    ] {
        let build = spotless(step);
        let (_dir, root) = project(&[("build.gradle", &build), (file, JAVA)]);
        assert_left_alone(&root, file, tool, "build.gradle");
        assert_eq!(read(&root, file), JAVA);
    }
    let both = spotless("clangFormat('17.0.6')\n googleJavaFormat()");
    assert_eq!(
        formatted(&[("build.gradle", &both)], OWN_ORDER),
        GOOGLE_ORDER
    );
}

#[test]
fn java_is_left_alone_when_the_project_uses_prettier_for_it() {
    let plugin = "{\"devDependencies\": {\"prettier-plugin-java\": \"2.6.0\"}}\n";
    let file = "src/main/java/demo/App.java";
    for (name, text) in [
        ("package.json", plugin),
        (".prettierrc", "plugins:\n  - prettier-plugin-java\n"),
    ] {
        for (rel, build) in [
            ("pom.xml", "<project/>\n"),
            ("build.gradle", "plugins { id 'java' }\n"),
            ("BUILD.bazel", "java_library(name = \"demo\")\n"),
        ] {
            let (_dir, root) = project(&[(rel, build), (name, text), (file, JAVA)]);
            assert_left_alone(&root, file, "prettier-plugin-java", name);
            assert_eq!(read(&root, file), JAVA);
        }
    }
    let google = spotless("googleJavaFormat()");
    let files = [("build.gradle", google.as_str()), ("package.json", plugin)];
    assert_eq!(formatted(&files, OWN_ORDER), GOOGLE_ORDER);
}

#[test]
fn an_import_order_without_a_formatter_is_named() {
    let pom = |step: &str| {
        format!(
            "<project><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java>{step}</java></configuration></plugin></project>\n"
        )
    };
    let named = "did not follow `importOrder` that";
    let sorted = "[fmt.java]\nsort_imports = true\n";
    for (rel, build, settings, is_named) in [
        ("build.gradle", spotless("importOrder('org')"), "", true),
        (
            "build.gradle",
            spotless("importOrder('org')"),
            sorted,
            false,
        ),
        ("build.gradle", spotless("// importOrder('org')"), "", false),
        ("pom.xml", pom("<importOrder/>"), "", true),
        ("pom.xml", pom("<importOrder/>"), sorted, false),
        ("pom.xml", pom("<removeUnusedImports/>"), "", false),
    ] {
        let files = [(rel, build.as_str()), ("rasp.toml", settings)];
        let mut files = files.to_vec();
        files.push(("src/App.java", OWN_ORDER));
        let (_dir, root) = project(&files);
        for _ in 0..2 {
            assert_eq!(fmt(&root, "src").contains(named), is_named, "{build}");
        }
        assert_eq!(read(&root, "src/App.java"), GOOGLE_ORDER, "{build}");
    }
}

#[test]
fn the_options_of_a_custom_step_hold_for_doc_comments_too() {
    let options = |javadoc: &str| {
        format!(
            "spotless {{\n  java {{\n    custom(\"own\") {{\n      Formatter(JavaFormatterOptions.builder().style(JavaFormatterOptions.Style.GOOGLE){javadoc}.build()).formatSource(it)\n    }}\n  }}\n}}\n"
        )
    };
    for (javadoc, after) in [
        ("", JOINED_JAVADOC),
        (".formatJavadoc(true)", JOINED_JAVADOC),
        (".formatJavadoc(false)", JAVADOC),
    ] {
        let build = options(javadoc);
        assert_eq!(
            formatted(&[("build.gradle.kts", &build)], JAVADOC),
            after,
            "{build}"
        );
    }
}

#[test]
fn a_formatter_of_a_parent_in_the_local_maven_repository_counts() {
    let child = |parent: &str, rest: &str| {
        format!(
            "<project><parent><groupId>org.acme</groupId><artifactId>{parent}</artifactId><version>7</version><relativePath/></parent>{rest}</project>\n"
        )
    };
    let google = "<build><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><googleJavaFormat/></java></configuration></plugin></build>";
    let both_plugins = "<project><!-- <googleJavaFormat/> --><build><pluginManagement><plugins>\n<plugin><artifactId>formatter-maven-plugin</artifactId></plugin>\n<plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><expandWildcardImports/></java></configuration></plugin>\n</plugins></pluginManagement></build></project>\n";
    let file = "src/main/java/demo/App.java";
    let (_home, home) = project(&[
        (
            ".m2/repository/org/acme/middle/7/middle-7.pom",
            &child("base", ""),
        ),
        (".m2/repository/org/acme/base/7/base-7.pom", both_plugins),
        (
            ".m2/repository/org/acme/plain/7/plain-7.pom",
            "<project/>\n",
        ),
        (
            ".m2/repository/org/acme/open/7/open-7.pom",
            &child("lost", ""),
        ),
    ]);
    let run = |pom: &str, settings: &str| {
        let (_dir, root) = project(&[("pom.xml", pom), ("rasp.toml", settings), (file, JAVA)]);
        let mut last = String::new();
        for _ in 0..2 {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["fmt", "src"])
                .current_dir(&root)
                .env("RASP_CACHE_DIR", root.join(".git/cache"))
                .env("HOME", &home)
                .env("USERPROFILE", &home)
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(0), "{pom}");
            last = String::from_utf8_lossy(&output.stderr).into_owned();
        }
        (read(&root, file) == JAVA, last)
    };
    let own_style = "[fmt.java]\nstyle = \"google\"\n";
    for (pom, settings, is_kept, told) in [
        (child("base", ""), "", true, "belongs to the Eclipse"),
        (child("middle", ""), "", true, "belongs to the Eclipse"),
        (
            child("base", google),
            "",
            false,
            "did not follow `expandWildcardImports`",
        ),
        (child("base", ""), own_style, false, ""),
        (child("plain", ""), "", false, ""),
        (
            child("lost", ""),
            "",
            false,
            "did not find org.acme:lost:7, the parent of pom.xml, in the local Maven repository",
        ),
        (child("open", ""), "", false, "did not find org.acme:lost:7"),
        (child("lost", google), "", false, ""),
        (child("lost", ""), own_style, false, ""),
        (child("../lost", ""), "", false, ""),
    ] {
        let (is_as_it_was, stderr) = run(&pom, settings);
        assert_eq!(is_as_it_was, is_kept, "{pom}{stderr}");
        assert!(stderr.contains(told), "{pom}{stderr}");
        assert_eq!(stderr.is_empty(), told.is_empty(), "{pom}{stderr}");
    }
}

#[test]
fn kotlin_is_left_alone_when_the_build_names_ktfmt() {
    let builds: &[(&str, &str)] = &[
        (
            "build.gradle.kts",
            "spotless {\n  kotlin {\n    ktfmt(libs.ktfmt.get().version).googleStyle()\n  }\n}\n",
        ),
        (
            "build.gradle.kts",
            "plugins {\n  id(\"com.ncorti.ktfmt.gradle\") version \"0.26.0\"\n}\n",
        ),
        (
            "pom.xml",
            "<project><plugin><artifactId>spotless-maven-plugin</artifactId><kotlin><ktfmt></ktfmt></kotlin></plugin></project>\n",
        ),
        (
            "build.gradle",
            "spotless {\n  kotlin {\n    ktfmt '0.46'\n  }\n}\n",
        ),
        (
            "build.gradle.kts",
            "tasks.register<JavaExec>(\"format\") {\n  mainClass = \"com.facebook.ktfmt.cli.Main\"\n}\n",
        ),
        (".kempt.toml", "[ktfmt]\nversion = \"0.65\"\n"),
    ];
    for (rel, build) in builds {
        let (_dir, root) = project(&[(rel, build), ("src/main/kotlin/App.kt", KOTLIN)]);
        assert_left_alone(&root, "src/main/kotlin/App.kt", "ktfmt", rel);
        assert_eq!(read(&root, "src/main/kotlin/App.kt"), KOTLIN);
    }
}

#[test]
fn a_task_of_the_build_that_runs_ktfmt_leaves_kotlin_alone() {
    let task = "class Format : JavaExec() {\n  init {\n    mainClass.set(\"com.facebook.ktfmt.cli.Main\")\n  }\n}\n";
    let (_dir, root) = project(&[
        ("build.gradle.kts", "plugins { id(\"format\") }\n"),
        ("buildSrc/src/main/kotlin/Format.kt", task),
        ("src/main/kotlin/App.kt", KOTLIN),
    ]);
    let build = "buildSrc/src/main/kotlin/Format.kt";
    assert_left_alone(&root, "src/main/kotlin/App.kt", "ktfmt", build);
    assert_eq!(read(&root, "src/main/kotlin/App.kt"), KOTLIN);
}

const LONG_STRING: &str = "class App {\n  String text =\n      \"This text is far longer than one hundred columns, so the string has to be split over two lines\";\n}\n";
const SPLIT_STRING: &str = "class App {\n  String text =\n      \"This text is far longer than one hundred columns, so the string has to be split over two\"\n          + \" lines\";\n}\n";
const OWN_ORDER: &str = "import org.junit.Test;\n\nimport java.util.List;\n\nimport static java.util.Map.entry;\n\nclass App {\n  @Test\n  List<Object> all() {\n    return List.of(entry(1, 2));\n  }\n}\n";
const GOOGLE_ORDER: &str = "import static java.util.Map.entry;\n\nimport java.util.List;\nimport org.junit.Test;\n\nclass App {\n  @Test\n  List<Object> all() {\n    return List.of(entry(1, 2));\n  }\n}\n";
const JAVADOC: &str = "class App {\n  /**\n   * One.\n   * Two.\n   */\n  int one;\n}\n";
const JOINED_JAVADOC: &str = "class App {\n  /** One. Two. */\n  int one;\n}\n";

fn spotless(steps: &str) -> String {
    format!(
        "plugins {{\n  id 'com.diffplug.spotless'\n}}\nspotless {{\n  java {{\n    {steps}\n  }}\n}}\n"
    )
}

fn formatted(files: &[(&str, &str)], java: &str) -> String {
    let mut files = files.to_vec();
    files.push(("src/main/java/App.java", java));
    let (_dir, root) = project(&files);
    let stderr = fmt(&root, "src");
    let text = read(&root, "src/main/java/App.java");
    assert!(!stderr.contains("could not be"), "{stderr}");
    text
}

#[test]
fn java_follows_the_settings_of_the_spotless_step() {
    for (steps, before, after) in [
        ("googleJavaFormat()", LONG_STRING, LONG_STRING),
        (
            "googleJavaFormat('1.28.0').reflowLongStrings()",
            LONG_STRING,
            SPLIT_STRING,
        ),
        (
            "googleJavaFormat().reflowLongStrings(false)",
            LONG_STRING,
            LONG_STRING,
        ),
        ("googleJavaFormat()", OWN_ORDER, GOOGLE_ORDER),
        (
            "googleJavaFormat()\n    importOrder('org', 'java', '\\\\#')",
            OWN_ORDER,
            OWN_ORDER,
        ),
        ("googleJavaFormat()", JAVADOC, JOINED_JAVADOC),
        ("googleJavaFormat().formatJavadoc(false)", JAVADOC, JAVADOC),
        ("googleJavaFormat().formatJavadoc false", JAVADOC, JAVADOC),
        (
            "googleJavaFormat().reflowLongStrings true",
            LONG_STRING,
            SPLIT_STRING,
        ),
        (
            "googleJavaFormat().skipJavadocFormatting()",
            JAVADOC,
            JAVADOC,
        ),
    ] {
        assert_eq!(
            formatted(&[("build.gradle", &spotless(steps))], before),
            after,
            "{steps}"
        );
    }
    let pom = |settings: &str| {
        format!(
            "<project><plugin><artifactId>spotless-maven-plugin</artifactId><java>{settings}</java></plugin></project>\n"
        )
    };
    for (settings, before, after) in [
        ("<googleJavaFormat/>", LONG_STRING, LONG_STRING),
        (
            "<googleJavaFormat><reflowLongStrings>true</reflowLongStrings></googleJavaFormat>",
            LONG_STRING,
            SPLIT_STRING,
        ),
        (
            "<googleJavaFormat/><importOrder><order>org,java,\\#</order></importOrder>",
            OWN_ORDER,
            OWN_ORDER,
        ),
        (
            "<googleJavaFormat><formatJavadoc>false</formatJavadoc></googleJavaFormat>",
            JAVADOC,
            JAVADOC,
        ),
    ] {
        assert_eq!(
            formatted(&[("pom.xml", &pom(settings))], before),
            after,
            "{settings}"
        );
    }
}

#[test]
fn aosp_style_in_spotless_sorts_imports_in_google_order_unless_the_build_asks_otherwise() {
    let own = OWN_ORDER.replace("  ", "    ");
    let google = GOOGLE_ORDER.replace("  ", "    ");
    let android = google.replace(
        "import java.util.List;\nimport org.junit.Test;\n",
        "import org.junit.Test;\n\nimport java.util.List;\n",
    );
    for (steps, after) in [
        ("googleJavaFormat().aosp()", &google),
        ("googleJavaFormat().aosp().reorderImports(false)", &google),
        ("googleJavaFormat().style('AOSP')", &google),
        ("googleJavaFormat().aosp().reorderImports(true)", &android),
        ("googleJavaFormat().aosp().reorderImports true", &android),
    ] {
        let build = spotless(steps);
        assert_eq!(
            &formatted(&[("build.gradle", &build)], &own),
            after,
            "{steps}"
        );
        assert_eq!(
            &formatted(&[("build.gradle", &build)], after),
            after,
            "{steps}"
        );
    }
}

const TWICE: &str = "class App {\n  int one;\n  ;\n}\n";

#[test]
fn cleanup_and_line_length_of_spotless_apply() {
    let once = "class App {\n  int one;\n}\n";
    let long = "class App {\n  int sum = 1000000 + 2000000 + 3000000 + 4000000;\n}\n";
    let broken = "class App {\n  int sum =\n      1000000 + 2000000 + 3000000 + 4000000;\n}\n";
    for (steps, before, after) in [
        ("googleJavaFormat()", TWICE, once),
        ("googleJavaFormat('2.0.0').cleanup(false)", TWICE, TWICE),
        ("googleJavaFormat('2.0.0').cleanup false", TWICE, TWICE),
        ("googleJavaFormat('2.0.0').maxLineLength 49", long, broken),
        ("googleJavaFormat()", long, long),
        ("googleJavaFormat('2.0.0').maxLineLength(49)", long, broken),
    ] {
        assert_eq!(
            formatted(&[("build.gradle", &spotless(steps))], before),
            after,
            "{steps}"
        );
    }
}

#[test]
fn an_import_order_counts_only_after_google_java_format_and_only_for_java() {
    let groovy =
        "spotless {\n  java { googleJavaFormat() }\n  groovy { importOrder('org', 'java') }\n}\n";
    for (build, after) in [
        (
            spotless("importOrder('org')\n    googleJavaFormat()"),
            GOOGLE_ORDER,
        ),
        (
            spotless("googleJavaFormat()\n    importOrder('org')"),
            OWN_ORDER,
        ),
        (
            spotless("googleJavaFormat()\n    importOrder order as String[]"),
            OWN_ORDER,
        ),
        (
            spotless(
                "googleJavaFormat libs.versions.gjf.get()\n    importOrderFile rootProject.file('x')",
            ),
            OWN_ORDER,
        ),
        (
            spotless("googleJavaFormat() // importOrder('org')"),
            GOOGLE_ORDER,
        ),
        (groovy.to_owned(), GOOGLE_ORDER),
    ] {
        assert_eq!(
            formatted(&[("build.gradle", &build)], OWN_ORDER),
            after,
            "{build}"
        );
        let (_dir, root) = project(&[("build.gradle", &build), ("src/App.java", OWN_ORDER)]);
        for _ in 0..2 {
            let named = fmt(&root, "src").contains("sorts with importOrder");
            assert_eq!(named, after == OWN_ORDER, "{build}");
        }
    }
    let sorted = "[fmt.java]\nsort_imports = true\n";
    let build = spotless("googleJavaFormat()\n    importOrder('org')");
    let files = [("build.gradle", build.as_str()), ("rasp.toml", sorted)];
    assert_eq!(formatted(&files, OWN_ORDER), GOOGLE_ORDER);
}

#[test]
fn spotless_for_another_language_leaves_the_java_plugin_alone() {
    let pom = "<project><plugins>\n<plugin><artifactId>spotless-maven-plugin</artifactId><kotlin><ktlint/></kotlin><groovy><importOrder/></groovy></plugin>\n<plugin><artifactId>fmt-maven-plugin</artifactId></plugin>\n</plugins></project>\n";
    assert_eq!(formatted(&[("pom.xml", pom)], LONG_STRING), SPLIT_STRING);
    assert_eq!(formatted(&[("pom.xml", pom)], OWN_ORDER), GOOGLE_ORDER);
    let gradle = "spotless {\n  kotlin { eclipse() }\n  java { googleJavaFormat() }\n}\n";
    assert_eq!(
        formatted(&[("build.gradle", gradle)], LONG_STRING),
        LONG_STRING
    );
}

#[test]
fn a_config_that_still_names_a_runtime_is_read() {
    for runtime in ["native", "jvm"] {
        let config = format!("[fmt.java]\nruntime = \"{runtime}\"\nstyle = \"aosp\"\n");
        let java = "class App {\n  int x;\n}\n";
        let (_dir, root) = project(&[("rasp.toml", &config), ("App.java", java)]);
        let (code, stdout, stderr) = rasp(&root, &["."]);
        assert_eq!(code, Some(0), "{stdout}{stderr}");
        assert!(stderr.contains("`runtime` in `[fmt.java]`"), "{stderr}");
        assert_eq!(read(&root, "App.java"), "class App {\n    int x;\n}\n");
    }
}

#[test]
fn rasp_toml_and_builds_without_spotless_keep_every_step() {
    let build = spotless("googleJavaFormat()");
    assert_eq!(
        formatted(
            &[
                ("build.gradle", &build),
                ("rasp.toml", "[fmt.java]\nreflow_long_strings = true\n"),
            ],
            LONG_STRING,
        ),
        SPLIT_STRING
    );
    let plugin = "<project><plugin><artifactId>fmt-maven-plugin</artifactId></plugin></project>\n";
    assert_eq!(formatted(&[("pom.xml", plugin)], LONG_STRING), SPLIT_STRING);
    assert_eq!(formatted(&[], LONG_STRING), SPLIT_STRING);
}

#[test]
fn java_that_prettier_formats_in_a_generic_block_is_left_alone() {
    let pom = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><formats><format><includes><include>src/*/java/**/*.java</include></includes><prettier><devDependencies><devDependency><name>prettier-plugin-java</name></devDependency></devDependencies></prettier></format></formats></configuration></plugin></project>\n";
    let gradle = "spotless {\n  format 'javaMain', {\n    target 'src/*/java/**/*.java'\n    prettier(['prettier': '3.0.0', 'prettier-plugin-java': '2.2.0']).config([parser: 'java'])\n  }\n}\n";
    for (name, build) in [("pom.xml", pom), ("build.gradle", gradle)] {
        let (_dir, root) = project(&[(name, build), ("src/main/java/App.java", JAVA)]);
        let shown = fmt(&root, ".");
        assert_eq!(read(&root, "src/main/java/App.java"), JAVA, "{shown}");
        assert!(
            shown.contains(&format!(
                "belongs to prettier-plugin-java, which {name} sets up"
            )),
            "{shown}"
        );
    }
}

#[test]
fn a_script_that_is_hard_to_read_keeps_its_java_settings() {
    let long = "class App {\n  String a = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\" + \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\";\n}\n";
    for (name, build, source, expected) in [
        (
            "build.gradle.kts",
            "spotless {\n  kotlin { custom(\"x\") { \"${if (a) \"{\" else \"\"}$it\" } }\n  java { googleJavaFormat().aosp() }\n}\n",
            "class App {\n  int a;\n}\n",
            "class App {\n    int a;\n}\n",
        ),
        (
            "build.gradle",
            "spotless {\n  groovy { custom 'x', { it.split /\\{/ } }\n  java { googleJavaFormat().aosp() }\n}\n",
            "class App {\n  int a;\n}\n",
            "class App {\n    int a;\n}\n",
        ),
        (
            "build.gradle",
            "spotless {\n  java { googleJavaFormat('2.0.0').maxLineLength(70000) }\n}\n",
            long,
            long,
        ),
    ] {
        let (_dir, root) = project(&[(name, build), ("src/App.java", source)]);
        let shown = fmt(&root, ".");
        assert_eq!(read(&root, "src/App.java"), expected, "{build}\n{shown}");
    }
}

#[test]
fn a_generic_block_for_java_counts() {
    for (name, build, expected) in [
        (
            "build.gradle",
            "spotless { format 'main', com.diffplug.gradle.spotless.JavaExtension, { palantirJavaFormat() } }\n",
            "class App {\n  int a;\n}\n",
        ),
        (
            "build.gradle.kts",
            "spotless { format(\"main\", com.diffplug.gradle.spotless.JavaExtension::class.java) { googleJavaFormat().aosp() } }\n",
            "class App {\n    int a;\n}\n",
        ),
    ] {
        let source = "class App {\n  int a;\n}\n";
        let (_dir, root) = project(&[(name, build), ("src/App.java", source)]);
        let shown = fmt(&root, ".");
        assert_eq!(read(&root, "src/App.java"), expected, "{build}\n{shown}");
    }
}

#[test]
fn fences_and_excluded_files_of_spotless_stay_as_they_are() {
    let fenced = "package demo;\npublic class App{\n// spotless:off\n  int[] a={ 1,0,\n            0,1 };\n// spotless:on\nvoid go( ){int x=1;}}\n";
    let expected = "package demo;\n\npublic class App {\n  // spotless:off\n  int[] a={ 1,0,\n            0,1 };\n// spotless:on\n  void go() {\n    int x = 1;\n  }\n}\n";
    let gradle = "spotless {\n  java {\n    toggleOffOn()\n    targetExclude 'src/gen/**'\n    licenseHeader('a')\n    googleJavaFormat()\n  }\n}\n";
    let pom = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><java><excludes><exclude>src/gen/**</exclude></excludes><toggleOffOn/><licenseHeader/><googleJavaFormat/></java></plugin></project>\n";
    for (name, build) in [("build.gradle", gradle), ("pom.xml", pom)] {
        let (_dir, root) = project(&[
            (name, build),
            ("src/App.java", fenced),
            ("src/gen/Made.java", JAVA),
        ]);
        let shown = fmt(&root, ".");
        assert_eq!(read(&root, "src/App.java"), expected, "{name}: {shown}");
        assert_eq!(read(&root, "src/gen/Made.java"), JAVA, "{name}: {shown}");
        assert!(
            shown.contains(&format!(
                "did not follow `licenseHeader` that {name} sets for Spotless"
            )),
            "{shown}"
        );
        assert!(!fmt(&root, ".").contains("formatted src"), "{name}");
    }
}

#[test]
fn an_excluded_folder_belongs_to_the_module_that_a_shared_build_covers() {
    let build = "subprojects {\n  spotless {\n    java {\n      targetExclude('gen/**')\n      googleJavaFormat()\n    }\n  }\n}\n";
    let (_dir, root) = project(&[
        ("build.gradle", build),
        ("settings.gradle", "include 'core'\n"),
        ("core/build.gradle", "plugins { id 'java' }\n"),
        ("core/gen/Made.java", JAVA),
        ("core/src/App.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert_eq!(read(&root, "core/gen/Made.java"), JAVA, "{shown}");
    assert_ne!(read(&root, "core/src/App.java"), JAVA, "{shown}");
}

#[test]
fn the_excludes_and_targets_of_the_root_project_are_paths_from_the_root() {
    let build = "allprojects { repositories { mavenCentral() } }\nspotless {\n  java {\n    target 'core/src/**/*.java', 'app/**/*.java'\n    targetExclude('core/src/gen/**',)\n    removeUnusedImports()\n  }\n}\n";
    let (_dir, root) = project(&[
        ("build.gradle", build),
        ("core/build.gradle", "plugins { id 'java' }\n"),
        ("core/src/gen/Made.java", JAVA),
        ("core/src/App.java", JAVA),
        ("tool/App.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert_eq!(read(&root, "core/src/gen/Made.java"), JAVA, "{shown}");
    assert_eq!(read(&root, "tool/App.java"), JAVA, "{shown}");
    assert_ne!(read(&root, "core/src/App.java"), JAVA, "{shown}");
}

#[test]
fn code_that_would_move_over_a_fence_leaves_the_file_as_it_is() {
    let build = "spotless { java { toggleOffOn(); googleJavaFormat() } }\n";
    let moved = "// spotless:off\nimport d.D;\nimport c.C;\n// spotless:on\nimport a.A;\nclass X { A b; C c; D d; }\n";
    let text = "class X {\n  String s =\n      \"\"\"\n                a\n                // spotless:off\n                b\n                // spotless:on\n                c\n                \"\"\";\n}\n";
    let (_dir, root) = project(&[
        ("build.gradle", build),
        ("a/X.java", moved),
        ("b/X.java", text),
    ]);
    let shown = fmt(&root, ".");
    assert_eq!(read(&root, "a/X.java"), moved, "{shown}");
    assert!(shown.contains("moves code over a spotless:off"), "{shown}");
    let block = read(&root, "b/X.java");
    let indents: std::collections::BTreeSet<usize> = block
        .lines()
        .skip(3)
        .take(6)
        .map(|line| line.len() - line.trim_start().len())
        .collect();
    assert_eq!(indents.len(), 1, "{block}");
}

#[test]
fn modules_with_the_same_unread_setting_share_one_line() {
    let build = "spotless { java { licenseHeader('a'); googleJavaFormat() } }\n";
    let (_dir, root) = project(&[
        ("a/build.gradle", build),
        ("a/A.java", JAVA),
        ("b/build.gradle", build),
        ("b/A.java", JAVA),
        ("c/build.gradle", build),
        ("c/A.java", JAVA),
    ]);
    let shown = fmt(&root, ".").replace('\\', "/");
    assert_eq!(shown.matches("did not follow").count(), 1, "{shown}");
    assert!(
        shown.contains("a/build.gradle (and 2 more) sets for Spotless"),
        "{shown}"
    );
}

#[test]
fn a_target_reaches_the_modules_however_the_build_is_written() {
    let block = "spotless { java { target 'src/*/java/**/*.java'; googleJavaFormat() } }";
    let module = "core/src/main/java/App.java";
    for build in [
        format!("subprojects {{\n  {block}\n}}\n"),
        format!("configure(javaProjects) {{\n  {block}\n}}\n"),
        format!("configure(subprojects.findAll {{ it.name != 'x' }}) {{\n  {block}\n}}\n"),
        format!("project(':core') {{\n  {block}\n}}\n"),
        format!("def style = {{\n  {block}\n}}\nsubprojects(style)\n"),
    ] {
        let (_dir, root) = project(&[
            ("build.gradle", &build),
            ("settings.gradle", "include 'core'\n"),
            (module, JAVA),
            ("tool/App.java", JAVA),
        ]);
        let shown = fmt(&root, ".");
        assert_ne!(read(&root, module), JAVA, "{build}\n{shown}");
        let is_covered = !build.contains("':core'");
        let is_left = read(&root, "tool/App.java") == JAVA;
        assert_eq!(is_left, is_covered, "{build}\n{shown}");
        let note = "tool/App.java is outside the Spotless `target` of build.gradle";
        assert_eq!(shown.contains(note), is_covered, "{shown}");
    }
}

#[test]
fn the_spotless_block_of_a_module_adds_to_the_one_of_the_root() {
    let root_build = "allprojects { spotless { java { googleJavaFormat() } } }\n";
    let own = "spotless { java { targetExclude 'gen/**' } }\n";
    let (_dir, root) = project(&[
        ("build.gradle", root_build),
        ("core/build.gradle", own),
        ("core/gen/A.java", JAVA),
        ("core/src/A.java", JAVA),
        ("tool/gen/A.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert_eq!(read(&root, "core/gen/A.java"), JAVA, "{shown}");
    assert_ne!(read(&root, "core/src/A.java"), JAVA, "{shown}");
    assert_ne!(read(&root, "tool/gen/A.java"), JAVA, "{shown}");
}

#[test]
fn a_module_changes_the_settings_of_the_root_for_itself_only() {
    let root_build = "allprojects { spotless { java { target 'src/main/java/**/*.java'; googleJavaFormat() } } }\n";
    let own = "spotless { java { target 'src/*/java/**/*.java'; targetExclude '**/gen/**' } }\n";
    let files = [
        ("core/src/test/java/A.java", true),
        ("core/src/main/java/gen/A.java", false),
        ("core/sub/src/main/java/gen/A.java", true),
        ("core/sub/src/test/java/A.java", false),
        ("tool/src/test/java/A.java", false),
    ];
    let mut all = vec![
        ("build.gradle", root_build),
        ("core/build.gradle", own),
        ("core/sub/build.gradle", ""),
        ("tool/build.gradle", ""),
    ];
    all.extend(files.map(|(path, _)| (path, JAVA)));
    let (_dir, root) = project(&all);
    let shown = fmt(&root, ".");
    for (path, is_formatted) in files {
        assert_eq!(read(&root, path) != JAVA, is_formatted, "{path}: {shown}");
    }
}

#[test]
fn an_exclude_belongs_to_the_included_project_without_a_build_file() {
    for (build, excluded, formatted) in [
        (
            "subprojects { spotless { java { targetExclude 'gen/**'; googleJavaFormat() } } }\n",
            "lib/core/gen/A.java",
            "lib/core/src/gen/A.java",
        ),
        (
            "if (project.hasProperty('x')) { spotless { java { targetExclude 'core/gen/**'; googleJavaFormat() } } }\n",
            "core/gen/A.java",
            "lib/core/gen/A.java",
        ),
    ] {
        let (_dir, root) = project(&[
            ("build.gradle", build),
            ("settings.gradle", "include 'app',\n  ':lib:core'\n"),
            (excluded, JAVA),
            (formatted, JAVA),
        ]);
        let shown = fmt(&root, ".");
        assert_eq!(read(&root, excluded), JAVA, "{build}: {shown}");
        assert_ne!(read(&root, formatted), JAVA, "{build}: {shown}");
    }
}

fn check_layout(name: &str, builds: &[(&str, &str)], files: &[(&str, bool)]) {
    let mut all = builds.to_vec();
    all.extend(files.iter().map(|(path, _)| (*path, JAVA)));
    let (_dir, root) = project(&all);
    let shown = fmt(&root, ".");
    for (path, is_formatted) in files {
        assert_eq!(
            read(&root, path) != JAVA,
            *is_formatted,
            "{name}, {path}: {shown}"
        );
    }
}

#[test]
fn every_block_of_a_build_counts_for_its_own_projects_only() {
    let step = "allprojects { spotless { java { googleJavaFormat() } } }\n";
    check_layout(
        "a second format",
        &[(
            "build.gradle.kts",
            "spotless {\n  java { target(\"src/**/*.java\"); googleJavaFormat() }\n  format(\"gen\", com.diffplug.gradle.spotless.JavaExtension::class.java) {\n    target(\"gen/**/*.java\"); removeUnusedImports()\n  }\n}\n",
        )],
        &[("src/A.java", true), ("gen/A.java", false)],
    );
    check_layout(
        "a second format with the step",
        &[(
            "build.gradle",
            "spotless {\n  java { target 'src/**/*.java'; googleJavaFormat() }\n  format('gen', com.diffplug.gradle.spotless.JavaExtension) { target 'gen/**/*.java'; googleJavaFormat() }\n}\n",
        )],
        &[
            ("src/A.java", true),
            ("gen/A.java", true),
            ("x/A.java", false),
        ],
    );
    let named =
        format!("{step}project(':core') {{ spotless {{ java {{ targetExclude 'gen/**' }} }} }}\n");
    check_layout(
        "a named project",
        &[
            ("build.gradle", &named),
            ("settings.gradle", "include 'core', 'lib'\n"),
        ],
        &[
            ("core/gen/A.java", false),
            ("core/src/A.java", true),
            ("lib/gen/A.java", true),
        ],
    );
    check_layout(
        "an included project below a module",
        &[
            ("build.gradle", step),
            ("settings.gradle", "include 'core', 'core:sub'\n"),
            (
                "core/build.gradle",
                "spotless { java { targetExclude '**/gen/**' } }\n",
            ),
        ],
        &[("core/gen/A.java", false), ("core/sub/gen/A.java", true)],
    );
    check_layout(
        "a task of Spotless",
        &[
            (
                "build.gradle",
                "spotless { java { targetExclude 'core/gen/**'; googleJavaFormat() } }\nsubprojects { tasks.named('spotlessJava') { dependsOn 'x' } }\n",
            ),
            ("settings.gradle", "include 'core'\n"),
        ],
        &[("core/gen/A.java", false), ("core/src/A.java", true)],
    );
    check_layout(
        "a moved project",
        &[
            (
                "build.gradle",
                "subprojects { spotless { java { targetExclude 'gen/**'; googleJavaFormat() } } }\n",
            ),
            (
                "settings.gradle",
                "include 'core'\nproject(':core').projectDir = file('modules/core')\n",
            ),
        ],
        &[
            ("modules/core/gen/A.java", false),
            ("modules/core/src/A.java", true),
        ],
    );
}

#[test]
fn a_module_with_its_own_step_keeps_the_other_settings_of_the_root() {
    let gradle =
        "allprojects { spotless { java { targetExclude 'gen/**'; googleJavaFormat() } } }\n";
    let parent = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><excludes><exclude>gen/**</exclude></excludes><googleJavaFormat/></java></configuration></plugin></project>\n";
    let child = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><googleJavaFormat><style>AOSP</style></googleJavaFormat></java></configuration></plugin></project>\n";
    for (root_build, root_text, module_build, module_text) in [
        (
            "build.gradle",
            gradle,
            "core/build.gradle",
            "spotless { java { googleJavaFormat().aosp() } }\n",
        ),
        ("pom.xml", parent, "core/pom.xml", child),
    ] {
        let (_dir, root) = project(&[
            (root_build, root_text),
            (module_build, module_text),
            ("core/gen/A.java", JAVA),
            ("core/src/A.java", JAVA),
            ("src/A.java", JAVA),
        ]);
        let shown = fmt(&root, ".");
        assert_eq!(read(&root, "core/gen/A.java"), JAVA, "{shown}");
        let module = read(&root, "core/src/A.java");
        assert_ne!(module, JAVA, "{shown}");
        assert_ne!(module, read(&root, "src/A.java"), "{shown}");
    }
}

#[test]
fn a_block_of_the_root_without_a_step_stays_below_the_shared_one() {
    check_layout(
        "root excludes and a shared step",
        &[
            (
                "build.gradle",
                "spotless { java { targetExclude 'gen/**' } }\nsubprojects { spotless { java { googleJavaFormat() } } }\n",
            ),
            ("core/build.gradle", ""),
        ],
        &[
            ("gen/A.java", false),
            ("core/gen/A.java", true),
            ("core/src/A.java", true),
        ],
    );
}

#[test]
fn a_formatter_plugin_that_never_runs_does_not_replace_spotless() {
    let listed =
        "<plugin><artifactId>formatter-maven-plugin</artifactId><version>2.23.0</version></plugin>";
    let spotless = "<plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><googleJavaFormat/></java></configuration></plugin>";
    let runs = listed.replace("</plugin>", "<executions><execution><goals><goal>format</goal></goals></execution></executions></plugin>");
    for (plugin, is_formatted) in [(listed, true), (runs.as_str(), false)] {
        let pom = format!("<project>{plugin}{spotless}</project>\n");
        check_layout(
            "two plugins",
            &[("pom.xml", &pom)],
            &[("src/A.java", is_formatted)],
        );
    }
}

fn first_indent(text: &str) -> usize {
    let indents = text
        .lines()
        .map(|line| line.len() - line.trim_start().len());
    indents.into_iter().find(|indent| *indent > 0).unwrap()
}

#[test]
fn a_build_that_skips_a_project_or_the_root_keeps_its_style_for_the_others() {
    for build in [
        "configure(subprojects - project(':docs')) { spotless { java { googleJavaFormat().aosp() } } }\n",
        "subprojects { if (project != project(\":docs\")) { spotless { java { googleJavaFormat().aosp() } } } }\n",
        "configure([project(':core'), project(':lib')]) { spotless { java { googleJavaFormat().aosp() } } }\n",
    ] {
        let (_dir, root) = project(&[
            ("build.gradle", build),
            ("settings.gradle", "include 'core', 'lib', 'docs'\n"),
            ("core/A.java", JAVA),
            ("lib/A.java", JAVA),
        ]);
        let shown = fmt(&root, ".");
        for path in ["core/A.java", "lib/A.java"] {
            assert_eq!(first_indent(&read(&root, path)), 4, "{build}: {shown}");
        }
    }
    let build = "spotless { java { target 'tools/**/*.java'; googleJavaFormat() } }\nsubprojects { spotless { java { target 'src/**/*.java'; googleJavaFormat().aosp() } } }\n";
    let (_dir, root) = project(&[
        ("build.gradle", build),
        ("settings.gradle", "include 'core'\n"),
        ("core/src/A.java", JAVA),
        ("tools/x/A.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert_eq!(first_indent(&read(&root, "core/src/A.java")), 4, "{shown}");
    assert_eq!(first_indent(&read(&root, "tools/x/A.java")), 2, "{shown}");
    check_layout(
        "the root block comes last",
        &[
            (
                "build.gradle",
                "subprojects { spotless { java { targetExclude 'gen/**' } } }\nspotless { java { targetExclude 'x/**'; googleJavaFormat() } }\n",
            ),
            ("settings.gradle", "include 'core'\n"),
        ],
        &[
            ("core/gen/A.java", false),
            ("core/src/A.java", true),
            ("x/A.java", false),
        ],
    );
}

#[test]
fn an_applied_script_and_strings_do_not_confuse_the_settings() {
    check_layout(
        "an applied script",
        &[
            ("build.gradle", "apply from: 'gradle/spotless.gradle'\n"),
            (
                "gradle/spotless.gradle",
                "spotless { java { targetExclude 'core/src/gen/**'; googleJavaFormat() } }\n",
            ),
            ("core/build.gradle", ""),
        ],
        &[("core/src/gen/A.java", false), ("core/src/A.java", true)],
    );
    let build = "spotless { java { target 'src/**/*.java'; targetExclude '**/target/**'; googleJavaFormat() } }\n";
    let (_dir, root) = project(&[
        ("build.gradle", build),
        ("src/A.java", JAVA),
        ("src/target/A.java", JAVA),
        ("other/A.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert_ne!(read(&root, "src/A.java"), JAVA, "{shown}");
    assert_eq!(read(&root, "src/target/A.java"), JAVA, "{shown}");
    assert_eq!(read(&root, "other/A.java"), JAVA, "{shown}");
    assert!(!shown.contains("did not follow"), "{shown}");
    assert!(
        shown.contains("src/target/A.java is under the Spotless `targetExclude` of build.gradle"),
        "{shown}"
    );
}

#[test]
fn steps_that_are_not_followed_are_named_wherever_they_stand() {
    let block = |steps: &str| format!("spotless {{ java {{ googleJavaFormat(); {steps} }} }}\n");
    let cases = [
        (
            block("custom 'x', { it.replace('a', 'b') }; cleanthat(); forbidRegex('a', 'b', 'c')"),
            Some("`cleanthat`, `custom`, `forbidRegex`"),
        ),
        (
            "spotless { ratchetFrom 'origin/main'; kotlin { ktlint() } }\n".to_owned(),
            None,
        ),
        (
            "spotless { ratchetFrom 'origin/main'; java { googleJavaFormat() } }\n".to_owned(),
            Some("`ratchetFrom`"),
        ),
        (
            block("licenseHeader '/* the target is custom */'"),
            Some("`licenseHeader`"),
        ),
        (
            "def replace = true\nspotless { java { googleJavaFormat(custom); if (replace) { } } }\n"
                .to_owned(),
            None,
        ),
        (
            "spotless { lineEndings = LineEnding.UNIX; java { googleJavaFormat() } }\n".to_owned(),
            None,
        ),
        (
            "spotless { lineEndings = LineEnding.WINDOWS; java { googleJavaFormat() } }\n".to_owned(),
            Some("`lineEndings WINDOWS`"),
        ),
        (
            "spotless { ratchetFrom = \"origin/main\"\njava { googleJavaFormat() } }\n".to_owned(),
            Some("`ratchetFrom`"),
        ),
    ];
    for (build, names) in cases {
        let (_dir, root) = project(&[("build.gradle", &build), ("A.java", JAVA)]);
        let shown = fmt(&root, ".");
        let line = names.map(|names| {
            format!("warning: did not follow {names} that build.gradle sets for Spotless")
        });
        let found = shown.lines().find(|line| line.contains("did not follow"));
        assert_eq!(found, line.as_deref(), "{build}: {shown}");
    }
    let (_dir, root) = project(&[
        (
            "buildSrc/src/main/groovy/base-conventions.gradle",
            "spotless { java { googleJavaFormat() } }\n",
        ),
        (
            "buildSrc/src/main/groovy/lib-conventions.gradle",
            "spotless { java { toggleOffOn(); licenseHeader 'x'; targetExclude 'gen/**' } }\n",
        ),
        ("build.gradle", "\n"),
        ("A.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert!(
        shown.contains(
            "did not follow `licenseHeader`, `targetExclude`, `toggleOffOn` that buildSrc"
        ),
        "{shown}"
    );
}

#[test]
fn javadoc_tags_inside_a_fence_are_not_code_that_moves() {
    let inside = "  // spotless:off\n  /**\n   * Adds two numbers.\n   *\n   * <p>The sum may overflow.</p>\n   */\n  int add(int a, int b) { return a+b; }\n  // spotless:on\n";
    let java = format!(
        "class A {{\n{inside}\n  /**\n   * Subtracts.\n   *\n   * The result may be negative.\n   */\n  int sub(int a,int b) {{\n    return a - b;\n  }}\n}}\n"
    );
    let (_dir, root) = project(&[
        (
            "build.gradle",
            "spotless { java { toggleOffOn(); googleJavaFormat() } }\n",
        ),
        ("A.java", &java),
    ]);
    let shown = fmt(&root, ".");
    let formatted = read(&root, "A.java");
    assert!(formatted.contains(inside), "{shown}\n{formatted}");
    assert!(formatted.contains("int sub(int a, int b)"), "{shown}");
}

#[test]
fn a_block_for_the_modules_of_a_module_does_not_change_the_module() {
    let step = "allprojects { spotless { java { googleJavaFormat() } } }\n";
    let own = "project(':core') { spotless { java { googleJavaFormat().aosp() } } }\n";
    let (_dir, root) = project(&[
        ("build.gradle", &format!("{step}{own}")),
        ("settings.gradle", "include 'core', 'core:sub'\n"),
        (
            "core/build.gradle",
            "subprojects { spotless { java { targetExclude 'gen/**' } } }\n",
        ),
        ("core/src/A.java", JAVA),
        ("core/gen/A.java", JAVA),
        ("core/sub/gen/A.java", JAVA),
    ]);
    let shown = fmt(&root, ".");
    assert_eq!(first_indent(&read(&root, "core/src/A.java")), 4, "{shown}");
    assert_eq!(first_indent(&read(&root, "core/gen/A.java")), 4, "{shown}");
    assert_eq!(read(&root, "core/sub/gen/A.java"), JAVA, "{shown}");
    check_layout(
        "a folder between the root and a module",
        &[
            (
                "build.gradle",
                "allprojects { spotless { java { targetExclude 'gen/**'; googleJavaFormat() } } }\n",
            ),
            ("settings.gradle", "include 'libs:util'\n"),
        ],
        &[
            ("libs/gen/A.java", false),
            ("libs/util/gen/A.java", false),
            ("libs/src/A.java", true),
        ],
    );
}

#[test]
fn a_licence_header_over_several_lines_is_not_read_as_code() {
    for quotes in ["'''", "\"\"\""] {
        let build = format!(
            "spotless {{ java {{\n  target 'src/**/*.java'\n  targetExclude '**/gen/**'\n  licenseHeader {quotes}/*\n * The target of a custom (\"a\") toggleOffOn text; replace (it)\n * targetExclude 'x' to indent it.\n */{quotes}\n  googleJavaFormat()\n}} }}\n"
        );
        let (_dir, root) = project(&[
            ("build.gradle", &build),
            ("src/A.java", JAVA),
            ("src/gen/A.java", JAVA),
            ("other/A.java", JAVA),
        ]);
        let shown = fmt(&root, ".");
        assert_ne!(read(&root, "src/A.java"), JAVA, "{shown}");
        assert_eq!(read(&root, "src/gen/A.java"), JAVA, "{shown}");
        assert_eq!(read(&root, "other/A.java"), JAVA, "{shown}");
        assert!(
            shown.contains("did not follow `licenseHeader` that build.gradle"),
            "{shown}"
        );
    }
}

#[test]
fn line_endings_are_named_only_when_a_file_has_others() {
    let gradle = "spotless { lineEndings = LineEnding.UNIX; java { googleJavaFormat() } }\n";
    let pom = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><lineEndings>UNIX</lineEndings><java><googleJavaFormat/></java></configuration><executions><execution><goals><goal>check</goal></goals></execution></executions></plugin></project>\n";
    for (name, build) in [("build.gradle", gradle), ("pom.xml", pom)] {
        for (code, is_named) in [(JAVA.to_owned(), false), (JAVA.replace('\n', "\r\n"), true)] {
            let (_dir, root) = project(&[(name, build), ("A.java", &code)]);
            let shown = fmt(&root, ".");
            let line = format!("did not follow `lineEndings UNIX` that {name} sets");
            assert_eq!(shown.contains(&line), is_named, "{shown}");
        }
    }
}

#[test]
fn steps_in_comments_strings_and_other_languages_do_not_count() {
    for (steps, after) in [
        ("importOrder('org')\n    googleJavaFormat()", GOOGLE_ORDER),
        ("googleJavaFormat()\n    importOrder('org')", OWN_ORDER),
        ("googleJavaFormat() // importOrder('org')", GOOGLE_ORDER),
        (
            "googleJavaFormat() /* }\n    importOrder('org') */",
            GOOGLE_ORDER,
        ),
        (
            "googleJavaFormat()\n    custom 'x', { it.replace('}', '\\'}') }\n    importOrder('org')",
            OWN_ORDER,
        ),
        (
            "googleJavaFormat()\n    licenseHeader '// importOrder of files'",
            GOOGLE_ORDER,
        ),
        (
            "googleJavaFormat()\n    licenseHeader(\"\"\"\n    Its a brace }\n    \"\"\")\n    importOrder('org')",
            OWN_ORDER,
        ),
        (
            "googleJavaFormat()\n    replaceRegex('x', /\\}\\s*'/, 'y')\n    importOrder('org')",
            OWN_ORDER,
        ),
        (
            "googleJavaFormat()\n    replaceRegex 'x', /\\{\"/, 'y' /*/ importOrder() */",
            GOOGLE_ORDER,
        ),
        (
            "googleJavaFormat()\n    importOrder order as String[]",
            OWN_ORDER,
        ),
        (
            "googleJavaFormat()\n    importOrderFile rootProject.file('x')",
            OWN_ORDER,
        ),
    ] {
        assert_eq!(
            formatted(&[("build.gradle", &spotless(steps))], OWN_ORDER),
            after,
            "{steps}"
        );
    }
    let groovy = "spotless {\n  java {\n    target({ 'src' })\n    googleJavaFormat()\n  }\n  groovy {\n    importOrder()\n    reflowLongStrings()\n  }\n}\n";
    let pom = "<project><plugin><artifactId>spotless-maven-plugin</artifactId><java><googleJavaFormat/></java><groovy><importOrder/></groovy></plugin></project>\n";
    for (name, build) in [("build.gradle", groovy), ("pom.xml", pom)] {
        assert_eq!(formatted(&[(name, build)], OWN_ORDER), GOOGLE_ORDER);
        assert_eq!(formatted(&[(name, build)], LONG_STRING), LONG_STRING);
    }
    let build = spotless("googleJavaFormat()\n    importOrder('org')");
    let named = format!("ext {{\n  set('googleJavaFormat', '1.28.0')\n}}\n{build}");
    assert_eq!(formatted(&[("build.gradle", &named)], OWN_ORDER), OWN_ORDER);
    let files = [
        ("build.gradle", build.as_str()),
        ("rasp.toml", "[fmt.java]\nsort_imports = true\n"),
    ];
    assert_eq!(formatted(&files, OWN_ORDER), GOOGLE_ORDER);
}

#[test]
fn a_changed_step_is_seen_beside_a_file_that_the_build_leaves_out() {
    let build = |step: &str| {
        format!("spotless {{ java {{ targetExclude '**/B.java'; googleJavaFormat(){step} }} }}\n")
    };
    let two = "class A {\n  int a;\n}\n";
    for (kept, own) in [("A.java", "Z.java"), ("Z.java", "A.java")] {
        let script = build("").replace("B.java", kept);
        let (_dir, root) = project(&[
            ("build.gradle", &script),
            ("src/A.java", two),
            ("src/Z.java", two),
        ]);
        for _ in 0..2 {
            let (code, stdout, stderr) = rasp(&root, &["--check"]);
            assert_eq!(code, Some(0), "{stdout}{stderr}");
            assert!(
                stderr.contains("under the Spotless `targetExclude` of build.gradle"),
                "{kept}: {stderr}"
            );
        }
        let script = build(".aosp()").replace("B.java", kept);
        std::fs::write(root.join("build.gradle"), script).unwrap();
        let (code, stdout, stderr) = rasp(&root, &["--check"]);
        assert_eq!(code, Some(1), "{own}: {stdout}{stderr}");
    }
}
