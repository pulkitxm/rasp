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

fn fmt(root: &Path, path: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", path])
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stderr).into_owned()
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
        for _ in 0..2 {
            let stderr = fmt(&root, ".");
            assert_eq!(
                read(&root, "core/src/main/java/demo/App.java"),
                JAVA,
                "{build:?}\n{stderr}"
            );
            assert_eq!(
                stderr.matches("left the Java files").count(),
                1,
                "{build:?}\n{stderr}"
            );
            assert!(stderr.contains(named), "{build:?}\n{stderr}");
        }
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
    ];
    for (rel, build) in builds {
        let (_dir, root) = project(&[(rel, build), ("src/main/kotlin/App.kt", KOTLIN)]);
        let stderr = fmt(&root, "src");
        assert_eq!(read(&root, "src/main/kotlin/App.kt"), KOTLIN, "{stderr}");
    }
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
            shown.contains(&format!("{name} formats with prettier-plugin-java")),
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
