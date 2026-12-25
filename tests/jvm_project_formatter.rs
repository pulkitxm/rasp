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
        assert_left_alone(&root, "src/main/kotlin/App.kt", "ktfmt", rel);
        assert_eq!(read(&root, "src/main/kotlin/App.kt"), KOTLIN);
    }
}
