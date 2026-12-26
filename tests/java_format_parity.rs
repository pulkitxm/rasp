use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SWITCHES: [(&str, &str); 5] = [
    ("style = \"aosp\"", "--aosp"),
    ("sort_imports = false", "--skip-sorting-imports"),
    (
        "remove_unused_imports = false",
        "--skip-removing-unused-imports",
    ),
    (
        "reflow_long_strings = false",
        "--skip-reflowing-long-strings",
    ),
    ("format_javadoc = false", "--skip-javadoc-formatting"),
];

fn official() -> Option<PathBuf> {
    let path = std::env::var_os("RASP_PARITY_GOOGLE_JAVA_FORMAT").map(PathBuf::from);
    assert!(
        path.is_some()
            || std::env::var_os("CI").is_none()
            || (cfg!(target_os = "macos") && cfg!(target_arch = "x86_64")),
        "RASP_PARITY_GOOGLE_JAVA_FORMAT must point at google-java-format in CI"
    );
    path
}

fn fixtures() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/rasp-java/tests/fixtures");
    let mut files: Vec<(String, String)> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    files.sort();
    files
}

fn project(files: &[(String, String)], config: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), config).unwrap();
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn once(program: &Path, flags: &[&str], text: &str) -> String {
    let mut child = Command::new(program)
        .args(flags)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "google-java-format {flags:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn settled(program: &Path, flags: &[&str], text: &str) -> String {
    let mut text = once(program, flags, text);
    for _ in 0..4 {
        let again = once(program, flags, &text);
        if again == text {
            return text;
        }
        text = again;
    }
    panic!("google-java-format {flags:?} does not settle");
}

fn check(program: &Path, files: &[(String, String)], config: &str, flags: &[&str]) {
    let (_dir, root) = project(files, config);
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    for (name, text) in files {
        assert_eq!(
            std::fs::read_to_string(root.join(name)).unwrap(),
            settled(program, flags, text),
            "{name} with {flags:?}"
        );
    }
    assert!(rasp(&root, &["fmt", "--check", "."]).status.success());
}

#[test]
fn matches_google_java_format() {
    let Some(program) = official() else { return };
    check(&program, &fixtures(), "", &[]);
}

#[test]
fn matches_google_java_format_with_every_switch() {
    let Some(program) = official() else { return };
    let files: Vec<(String, String)> = fixtures()
        .into_iter()
        .filter(|(name, _)| matches!(name.as_str(), "Declarations.java" | "Expressions.java"))
        .chain([(
            "Doc.java".to_owned(),
            "/**\n * Doc   with   spaces.\n *   indented\n */\nclass Doc {}\n".to_owned(),
        )])
        .collect();
    let full: Vec<String> = files
        .iter()
        .map(|(_, text)| settled(&program, &[], text))
        .collect();
    for (key, flag) in SWITCHES {
        let changed = files
            .iter()
            .zip(&full)
            .any(|((_, text), full)| settled(&program, &[flag], text) != *full);
        assert!(changed, "{flag} does not change these files");
        check(&program, &files, &format!("[fmt.java]\n{key}\n"), &[flag]);
    }
}

#[test]
fn follows_the_google_java_format_style_of_the_build() {
    let Some(program) = official() else { return };
    let source = "package demo;\npublic class App{void go( ){int x=1;}}\n";
    let palantir = "spotless { java { palantirJavaFormat() } }\n";
    let files = [
        (
            "gradle/build.gradle",
            "spotless {\n  java {\n    googleJavaFormat('1.22.0')\n      .aosp()\n  }\n}\n",
            true,
        ),
        (
            "maven/pom.xml",
            "<project><artifactId>spotless-maven-plugin</artifactId><googleJavaFormat>\n<version>1.7</version>\n<style>AOSP</style>\n</googleJavaFormat></project>\n",
            true,
        ),
        (
            "custom/build.gradle.kts",
            "spotless {\n  java {\n    custom(\"google-java-format\") { Formatter(JavaFormatterOptions.builder().style(JavaFormatterOptions.Style.AOSP).build()) }\n  }\n}\n",
            true,
        ),
        (
            "google/build.gradle",
            "spotless {\n  java {\n    googleJavaFormat()\n  }\n}\n",
            false,
        ),
        (
            "mentions/build.gradle",
            "apply plugin: 'eclipse'\neclipse {\n  project { name = 'demo' }\n}\n// spotless { java { palantirJavaFormat() } }\ndependencies {\n  implementation(libs.palantirJavaFormat)\n  checkstyle 'io.spring.javaformat:spring-javaformat-checkstyle:0.0.47'\n}\n",
            false,
        ),
        ("set/build.gradle", palantir, false),
    ];
    let (_dir, root) = project(&[], "");
    std::fs::create_dir_all(root.join("plain")).unwrap();
    std::fs::write(root.join("plain/App.java"), source).unwrap();
    for (build, text, _) in files {
        let build = root.join(build);
        std::fs::create_dir_all(build.parent().unwrap()).unwrap();
        std::fs::write(&build, text).unwrap();
        std::fs::write(build.with_file_name("App.java"), source).unwrap();
    }
    std::fs::write(
        root.join("set/rasp.toml"),
        "[fmt.java]\nstyle = \"google\"\n",
    )
    .unwrap();
    let sources =
        files.map(|(build, ..)| build.replace(build.rsplit('/').next().unwrap(), "App.java"));
    let args: Vec<&str> = ["fmt", "plain/App.java"]
        .into_iter()
        .chain(sources.iter().map(String::as_str))
        .collect();
    let output = rasp(&root, &args);
    let set = rasp(&root.join("set"), &["fmt", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && set.status.success(), "{stderr}");
    for (build, _, aosp) in files.iter().copied().chain([("plain/pom.xml", "", false)]) {
        let flags: &[&str] = if aosp { &["--aosp"] } else { &[] };
        assert_eq!(
            std::fs::read_to_string(root.join(build).with_file_name("App.java")).unwrap(),
            once(&program, flags, source),
            "{build}\n{stderr}"
        );
    }
}

#[test]
fn a_broken_file_is_left_as_it_is() {
    let broken = "package demo;\nclass Broken {\n  int x = ;\n}\n";
    let files = [
        ("Broken.java".to_owned(), broken.to_owned()),
        ("Good.java".to_owned(), "class Good{}\n".to_owned()),
    ];
    let (_dir, root) = project(&files, "");
    let output = rasp(&root, &["fmt", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{stdout}");
    assert!(stdout.contains("Broken.java:3:11: "), "{stdout}");
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("Broken.java"), broken);
    assert_eq!(read("Good.java"), "class Good {}\n");
}

#[test]
fn turning_google_java_format_off_leaves_java_files_as_they_are() {
    let plain = "class  Plain{}\n";
    let files = [("Plain.java".to_owned(), plain.to_owned())];
    let (_dir, root) = project(&files, "[fmt]\noff = [\"google-java-format\"]\n");
    for args in [&["fmt", "--check", "."][..], &["fmt", "."]] {
        let output = rasp(&root, args);
        assert!(output.status.success(), "{output:?}");
        let text = std::fs::read_to_string(root.join("Plain.java")).unwrap();
        assert_eq!(text, plain);
    }
}

#[test]
fn java_files_of_every_shape_are_formatted_once() {
    let plain = "package demo;\n\nclass Shape {\n   int a=1;\n  String s = \"é日本\"; }\n";
    let wanted = "package demo;\n\nclass Shape {\n  int a = 1;\n  String s = \"é日本\";\n}\n";
    let many = |line: &str| {
        let lines = line.repeat(20_000);
        format!("package demo;\n\nclass Shape {{\n{lines}}}\n")
    };
    let shapes = [
        ("plain", plain.to_owned(), wanted.to_owned()),
        (
            "crlf",
            plain.replace('\n', "\r\n"),
            wanted.replace('\n', "\r\n"),
        ),
        ("no newline", plain.trim_end().to_owned(), wanted.to_owned()),
        ("empty", String::new(), String::new()),
        (
            "long",
            many("   int[] a={1 };\n"),
            many("  int[] a = {1};\n"),
        ),
    ];
    let files: Vec<(String, String)> = shapes
        .iter()
        .map(|(name, text, _)| (format!("{name}/Shape.java"), text.clone()))
        .collect();
    let (_dir, root) = project(&files, "");
    let output = rasp(&root, &["fmt"]);
    assert!(output.status.success(), "{output:?}");
    for (name, _, wanted) in &shapes {
        let path = root.join(name).join("Shape.java");
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text == *wanted, "{name}");
    }
    let output = rasp(&root, &["fmt", "--check"]);
    assert!(output.status.success(), "{output:?}");
}

#[cfg(unix)]
#[test]
fn links_and_read_only_java_files_are_safe() {
    use std::os::unix::fs::PermissionsExt;

    let plain = "class Shape { int a=1; }\n";
    let files = [("real/Shape.java".to_owned(), plain.to_owned())];
    let (_dir, root) = project(&files, "");
    let real = root.join("real/Shape.java");
    std::os::unix::fs::symlink(&real, root.join("Link.java")).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o444)).unwrap();
    let first = rasp(&root, &["fmt"]);
    let text = std::fs::read_to_string(&real).unwrap();
    let is_formatted = text == "class Shape {\n  int a = 1;\n}\n";
    assert!(
        is_formatted && first.status.success() || text == plain && !first.status.success(),
        "{text} {first:?}"
    );
    assert!(root.join("Link.java").is_symlink());
    let mode = std::fs::metadata(&real).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o444);
}
