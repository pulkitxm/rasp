use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none()
            || (name == "google-java-format"
                && cfg!(target_os = "macos")
                && cfg!(target_arch = "x86_64")),
        "{env} must point at the official {name} binary in CI"
    );
    None
}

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

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("RASP_CLANG_FORMAT")
        .env_remove("RASP_GOOGLE_JAVA_FORMAT")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn piped(program: &Path, args: &[String], dir: &Path, text: &str) -> String {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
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
    assert!(output.status.success(), "{} failed", program.display());
    String::from_utf8(output.stdout).unwrap()
}

fn check(files: &[(&str, &str)], official: &Path, args: impl Fn(&Path, &str) -> Vec<String>) {
    let (_dir, root) = project(files);
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let (_expected_dir, expected) = project(files);
    let mut changed = 0;
    for (rel, original) in files {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        let Some(dir) = expected.join(rel).parent().map(Path::to_path_buf) else {
            continue;
        };
        if args(&expected, rel).is_empty() {
            assert_eq!(got, *original, "{rel} is left alone");
            continue;
        }
        changed += usize::from(got != *original);
        assert_eq!(
            got,
            piped(official, &args(&expected, rel), &dir, original),
            "{rel} differs from {}",
            official.display()
        );
    }
    assert!(changed > 0, "the corpus needed formatting");
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "rasp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn c_family_matches_clang_format() {
    let Some(clang_format) = official("RASP_PARITY_CLANG_FORMAT", "clang-format") else {
        return;
    };
    let files = [
        (
            "src/main.c",
            "#include <stdio.h>\nint main(int argc,char**argv){if(argc>1){printf(\"%s\\n\",argv[1]);}return 0;}\n",
        ),
        (
            "src/vec.hpp",
            "#pragma once\n#include <vector>\nnamespace demo{template<typename T>class Vec{public:Vec(){}std::vector<T> items;};}\n",
        ),
        (
            "lib/widget.cc",
            "#include \"widget.h\"\nvoid Widget::draw( int x , int y ){ for(int i=0;i<x;++i){ paint(i,y); } }\n",
        ),
        (
            "lib/.clang-format",
            "BasedOnStyle: Google\nIndentWidth: 4\n",
        ),
        (
            "lib/widget.h",
            "class Widget{public:void draw(int x,int y);void paint(int,int);};\n",
        ),
    ];
    check(&files, &clang_format, |root, rel| {
        if rel.ends_with(".clang-format") {
            return Vec::new();
        }
        vec![format!("--assume-filename={}", root.join(rel).display())]
    });
}

#[test]
fn java_matches_google_java_format() {
    let Some(gjf) = official("RASP_PARITY_GOOGLE_JAVA_FORMAT", "google-java-format") else {
        return;
    };
    let files = [
        (
            "src/main/java/demo/App.java",
            "package demo;\nimport java.util.List;\nimport java.util.ArrayList;\nimport java.util.Map;\npublic class App{public static void main(String[] args){List<String> names=new ArrayList<>();names.add(\"a\");System.out.println(names);}}\n",
        ),
        (
            "src/main/java/demo/Model.java",
            "package demo;\n\n/** a model */\npublic record Model(String name,int age){public String greet(){return \"hello \"+name;}}\n",
        ),
    ];
    check(&files, &gjf, |_, _| vec!["-".to_owned()]);
    let (_dir, root) = project(&files);
    std::fs::write(
        root.join("rasp.toml"),
        "[fmt.java]\nstyle = \"aosp\"\nremove_unused_imports = false\n",
    )
    .unwrap();
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, original) in files {
        let want = piped(
            &gjf,
            &[
                "--aosp".to_owned(),
                "--skip-removing-unused-imports".to_owned(),
                "-".to_owned(),
            ],
            &root,
            original,
        );
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            want,
            "{rel} with [fmt.java]"
        );
    }
}

#[test]
fn java_follows_the_google_java_format_style_of_the_build() {
    let Some(gjf) = official("RASP_PARITY_GOOGLE_JAVA_FORMAT", "google-java-format") else {
        return;
    };
    let source = "package demo;\npublic class App{void go( ){int x=1;}}\n";
    let formatted = |flags: &[&str], root: &Path| {
        let mut args: Vec<String> = flags.iter().map(|flag| (*flag).to_owned()).collect();
        args.push("-".to_owned());
        piped(&gjf, &args, root, source)
    };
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
    let (_dir, root) = project(&[("plain/App.java", source)]);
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
    let output = rasp(&root, &["fmt", "."]);
    let set = rasp(&root.join("set"), &["fmt", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && set.status.success(), "{stderr}");
    for (build, _, aosp) in files.iter().copied().chain([("plain/pom.xml", "", false)]) {
        let flags: &[&str] = if aosp { &["--aosp"] } else { &[] };
        assert_eq!(
            std::fs::read_to_string(root.join(build).with_file_name("App.java")).unwrap(),
            formatted(flags, &root),
            "{build}\n{stderr}"
        );
    }
}

#[test]
fn java_in_many_batches_matches_google_java_format_file_by_file() {
    let Some(gjf) = official("RASP_PARITY_GOOGLE_JAVA_FORMAT", "google-java-format") else {
        return;
    };
    let templates = [
        "package demo;\nimport java.util.List;\nimport java.util.ArrayList;\npublic class NAME{public List<String> names(){List<String> out=new ArrayList<>();out.add(\"a\");return out;}}\n",
        "package demo;\n\npublic class NAME {\n  int x = 1;\n}\n",
    ];
    let broken = "package demo;\nclass Broken {\n  int x = ;\n}\n";
    let deep = "src/main/java/a_rather_long_package_directory_name/another_long_directory_segment/yet_another_directory_segment";
    let sources: Vec<(String, String)> = (0..4_000)
        .map(|index| {
            let name = format!("Generated{index}");
            let text = templates[index % templates.len()].replace("NAME", &name);
            (format!("{deep}/{name}.java"), text)
        })
        .chain([(format!("{deep}/Broken.java"), broken.to_owned())])
        .collect();
    let files: Vec<(&str, &str)> = sources
        .iter()
        .map(|(rel, text)| (rel.as_str(), text.as_str()))
        .collect();
    let (_dir, root) = project(&files);
    let broken_path = deep
        .split('/')
        .fold(root.clone(), |path, segment| path.join(segment))
        .join("Broken.java");
    let output = rasp(&root, &["fmt", "--check", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.contains("2,000 files need formatting, 1 file could not be formatted"),
        "{stdout}"
    );
    let mut child = Command::new(&gjf)
        .arg("-")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(broken.as_bytes())
        .unwrap();
    let failed = child.wait_with_output().unwrap();
    let message = String::from_utf8_lossy(&failed.stderr)
        .trim()
        .replace("<stdin>", &broken_path.display().to_string());
    assert!(
        stdout.contains(&format!("failed {deep}/Broken.java  {message}")),
        "{stdout}"
    );
    assert_eq!(rasp(&root, &["fmt", "."]).status.code(), Some(2));
    let expected: Vec<String> = templates
        .iter()
        .map(|template| {
            piped(
                &gjf,
                &["-".to_owned()],
                &root,
                &template.replace("NAME", "Generated"),
            )
        })
        .collect();
    for (index, (rel, _)) in sources.iter().take(4_000).enumerate() {
        let want =
            expected[index % templates.len()].replace("Generated", &format!("Generated{index}"));
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            want,
            "{rel}"
        );
    }
    assert_eq!(std::fs::read_to_string(broken_path).unwrap(), broken);
}
