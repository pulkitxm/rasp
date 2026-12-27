use std::path::{Path, PathBuf};
use std::process::Command;

const JAVA: &str = "import java.util.List;\nimport java.util.ArrayList;\nclass App{List<String> a=new ArrayList<>();}\n";
const GOOGLE: &str = "import java.util.ArrayList;\nimport java.util.List;\n\nclass App {\n  List<String> a = new ArrayList<>();\n}\n";
const AOSP: &str = "import java.util.ArrayList;\nimport java.util.List;\n\nclass App {\n    List<String> a = new ArrayList<>();\n}\n";
const UNSORTED: &str = "import java.util.List;\nimport java.util.ArrayList;\n\nclass App {\n  List<String> a = new ArrayList<>();\n}\n";
const KOTLIN: &str = "package demo\n\nclass  App {\n  val x=1\n}\n";
const FMT_PLUGIN: &str = "<artifactId>fmt-maven-plugin</artifactId>";

type Files<'a> = &'a [(&'a str, &'a [u8])];

fn project(files: Files<'_>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

fn formatted(files: Files<'_>) -> (String, String) {
    let mut files = files.to_vec();
    files.push(("src/main/java/App.java", JAVA.as_bytes()));
    let (_dir, root) = project(&files);
    let shown = rasp(&root, &["fmt", "src"]);
    let text = std::fs::read_to_string(root.join("src/main/java/App.java")).unwrap();
    (text, shown)
}

fn pom(plugin: &str) -> String {
    format!("<project><build><plugins><plugin>{plugin}</plugin></plugins></build></project>\n")
}

#[test]
fn a_build_file_that_is_not_utf_8_still_sets_the_style() {
    let pom = [
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<project><!-- \xe9t\xe9 -->".as_slice(),
        b"<plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><googleJavaFormat><style>AOSP</style></googleJavaFormat></java></configuration></plugin></project>\n",
    ]
    .concat();
    let script = [
        b"// \xe9t\xe9\n".as_slice(),
        b"spotless { java { googleJavaFormat().aosp() } }\n",
    ]
    .concat();
    for build in [("pom.xml", pom.as_slice()), ("build.gradle", &script)] {
        let (text, shown) = formatted(&[build]);
        assert_eq!(text, AOSP, "{shown}");
    }
}

#[test]
fn a_formatter_from_the_version_catalog_owns_the_java_files() {
    let catalog = "[versions]\np = \"2.0\"\n[plugins]\nstyle-java = { id = \"com.palantir.java-format\", version.ref = \"p\" }\nspring_style = \"io.spring.javaformat:0.0.47\"\n";
    for (alias, tool) in [
        ("style.java", "palantir-java-format"),
        ("spring.style", "spring-javaformat"),
    ] {
        let script = format!("plugins {{\n  alias(libs.plugins.{alias})\n}}\n");
        let (text, shown) = formatted(&[
            ("gradle/libs.versions.toml", catalog.as_bytes()),
            ("build.gradle.kts", script.as_bytes()),
        ]);
        assert_eq!(text, JAVA, "{shown}");
        assert!(shown.contains(&format!("belongs to {tool}")), "{shown}");
    }
    let (text, _) = formatted(&[(
        "build.gradle.kts",
        b"plugins {\n  alias(libs.plugins.style.java)\n}\n",
    )]);
    assert_eq!(text, GOOGLE);
}

#[test]
fn eclipse_without_a_config_owns_the_java_files() {
    let pom = pom(
        "<artifactId>spotless-maven-plugin</artifactId><configuration><java><eclipse/></java></configuration>",
    );
    let (text, shown) = formatted(&[("pom.xml", pom.as_bytes())]);
    assert_eq!(text, JAVA, "{shown}");
    assert!(
        shown.contains("belongs to the Eclipse formatter"),
        "{shown}"
    );
}

#[test]
fn the_steps_that_fmt_maven_plugin_skips_are_skipped_and_the_rest_is_named() {
    let skips = pom(&format!(
        "{FMT_PLUGIN}<configuration><skipSortingImports>true</skipSortingImports></configuration>"
    ));
    let (text, shown) = formatted(&[("pom.xml", skips.as_bytes())]);
    assert_eq!(text, UNSORTED, "{shown}");
    assert!(!shown.contains("did not follow"), "{shown}");
    let elsewhere = pom(&format!(
        "{FMT_PLUGIN}<configuration><sourceDirectory>src/other</sourceDirectory><skip>false</skip><style>${{unknown}}</style></configuration>"
    ));
    let (text, shown) = formatted(&[("pom.xml", elsewhere.as_bytes())]);
    assert_eq!(text, GOOGLE, "{shown}");
    let warning =
        "did not follow `sourceDirectory`, `style` that pom.xml sets for google-java-format";
    assert!(shown.contains(warning), "{shown}");
}

#[test]
fn a_style_that_is_not_a_literal_is_read_or_named() {
    let spotless = "<properties><gjf.style>AOSP</gjf.style></properties><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><googleJavaFormat><style>${gjf.style}</style></googleJavaFormat></java></configuration></plugin>";
    let read = format!("<project>{spotless}</project>\n");
    let (text, shown) = formatted(&[("pom.xml", read.as_bytes())]);
    assert_eq!(text, AOSP, "{shown}");
    let unknown = read.replace("${gjf.style}", "${other}");
    let script = "spotless { java { googleJavaFormat('1.28.0').style(ours) } }\n";
    for (name, build) in [("pom.xml", unknown.as_str()), ("build.gradle", script)] {
        let (text, shown) = formatted(&[(name, build.as_bytes())]);
        assert_eq!(text, GOOGLE, "{shown}");
        let warning = format!("did not follow `style` that {name} sets for Spotless");
        assert!(shown.contains(&warning), "{shown}");
    }
}

#[test]
fn files_that_the_gradle_plugin_of_google_java_format_leaves_out_are_named() {
    let script = "plugins { id 'com.github.sherter.google-java-format' version '0.9' }\ngoogleJavaFormat {\n  exclude '**/A.java'\n}\n";
    let (text, shown) = formatted(&[("build.gradle", script.as_bytes())]);
    assert_eq!(text, GOOGLE, "{shown}");
    let warning = "did not follow `exclude` that build.gradle sets for google-java-format";
    assert!(shown.contains(warning), "{shown}");
}

#[test]
fn an_applied_script_and_a_plugin_class_set_the_style() {
    let step = b"spotless { java { googleJavaFormat().aosp() } }\n".as_slice();
    let class = b"class Style : Plugin<Project> {\n  override fun apply(project: Project) {\n    project.extensions.configure<SpotlessExtension> {\n      java { googleJavaFormat().aosp() }\n    }\n  }\n}\n".as_slice();
    let builds: [Files<'_>; 4] = [
        &[
            (
                "build.gradle",
                b"apply from: \"$rootDir/config/fmt.gradle\"\n",
            ),
            ("config/fmt.gradle", step),
        ],
        &[
            (
                "build.gradle.kts",
                b"apply(from = \"config/fmt.gradle.kts\")\n",
            ),
            ("config/fmt.gradle.kts", step),
        ],
        &[
            ("settings.gradle", b""),
            ("build.gradle", b""),
            (
                "src/build.gradle",
                b"apply from: \"${rootDir}/config/fmt.gradle\"\n",
            ),
            ("config/fmt.gradle", step),
        ],
        &[
            ("build.gradle.kts", b"plugins { id(\"our.style\") }\n"),
            ("buildSrc/src/main/kotlin/Style.kt", class),
        ],
    ];
    for build in builds {
        let (text, shown) = formatted(build);
        assert_eq!(text, AOSP, "{shown}");
    }
}

#[test]
fn ktfmt_for_scripts_or_in_a_comment_leaves_the_kotlin_files_to_ktlint() {
    for (script, is_ktfmt) in [
        (
            "spotless { kotlin { ktlint() }\n kotlinGradle { ktfmt() } }\n",
            false,
        ),
        (
            "spotless { kotlin { ktlint() } } // ktfmt() was tried\n",
            false,
        ),
        ("/* ktfmt() */\nspotless { kotlin { ktlint() } }\n", false),
        ("spotless { kotlin { ktfmt() } }\n", true),
    ] {
        let (_dir, root) = project(&[
            ("build.gradle", script.as_bytes()),
            ("src/App.kt", KOTLIN.as_bytes()),
        ]);
        let shown = rasp(&root, &["fmt", "src"]);
        let text = std::fs::read_to_string(root.join("src/App.kt")).unwrap();
        assert_eq!(text == KOTLIN, is_ktfmt, "{script}{shown}");
        assert_eq!(shown.contains("belongs to ktfmt"), is_ktfmt, "{shown}");
    }
}

#[test]
fn fixes_in_a_project_of_ktfmt_say_why_they_change_nothing() {
    let (_dir, root) = project(&[
        ("build.gradle", b"spotless { kotlin { ktfmt() } }\n"),
        ("src/App.kt", KOTLIN.as_bytes()),
    ]);
    let shown = rasp(&root, &["lint", "--fix", "src"]);
    let text = std::fs::read_to_string(root.join("src/App.kt")).unwrap();
    assert_eq!(text, KOTLIN);
    let reason = "Kotlin fixes left src/App.kt as it was: belongs to ktfmt, which build.gradle";
    assert!(shown.contains(reason), "{shown}");
}
