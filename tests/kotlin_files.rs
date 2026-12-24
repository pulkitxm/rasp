use std::path::{Path, PathBuf};
use std::process::Command;

const MESSY: &str = "fun  main( ){println(\"é\")}\n";
const TIDY: &str = "fun main() {\n    println(\"é\")\n}\n";

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = Self {
            root,
            _dir: dir,
            cache: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(project.root.join(".git")).unwrap();
        for (name, text) in files {
            project.write(name, text);
        }
        project
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, name: impl AsRef<Path>) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        (output.status.code(), text.into_owned())
    }
}

#[test]
fn every_kind_of_file_is_formatted_once() {
    let crlf = MESSY.replace('\n', "\r\n");
    let bom = format!("\u{feff}{MESSY}");
    let files = [
        ("A.kt", MESSY, TIDY.to_owned()),
        (
            "with space/B b.kt",
            MESSY.trim_end(),
            TIDY.replace("    ", "  "),
        ),
        ("Crlf.kt", crlf.as_str(), TIDY.to_owned()),
        ("crlf/A.kt", crlf.as_str(), TIDY.replace('\n', "\r\n")),
        ("Bom.kt", bom.as_str(), format!("\u{feff}{TIDY}")),
        ("Empty.kt", "", String::new()),
        (
            "build.gradle.kts",
            "plugins{ kotlin(\"jvm\") }\n",
            "plugins { kotlin(\"jvm\") }\n".to_owned(),
        ),
    ];
    let project = Project::new(&[
        (".editorconfig", "root = true\n"),
        ("with space/.editorconfig", "[*.kt]\nindent_size = 2\n"),
        ("crlf/.editorconfig", "[*.kt]\nend_of_line = crlf\n"),
    ]);
    for (name, before, _) in &files {
        project.write(name, before);
    }
    let (code, text) = project.rasp(&["fmt", "."]);
    assert_eq!(code, Some(0), "{text}");
    for (name, _, after) in &files {
        assert_eq!(project.read(name), *after, "{name}");
    }
    let (code, text) = project.rasp(&["fmt", "--check", "."]);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_changed_config_is_seen_through_the_cache() {
    let project = Project::new(&[(".editorconfig", "root = true\n"), ("app/main.kt", TIDY)]);
    for _ in 0..2 {
        let (code, text) = project.rasp(&["fmt", "--check", "."]);
        assert_eq!(code, Some(0), "{text}");
        let (_, text) = project.rasp(&["lint", "."]);
        assert!(!text.contains("standard/indent"), "{text}");
    }
    project.write("app/.editorconfig", "[*.kt]\nindent_size = 2\n");
    let (code, text) = project.rasp(&["fmt", "--check", "."]);
    assert_eq!(code, Some(1), "{text}");
    let (code, text) = project.rasp(&["lint", "."]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("standard/indent"), "{text}");
}

#[test]
fn a_build_that_starts_to_use_ktfmt_is_seen_through_the_cache() {
    let project = Project::new(&[("Main.kt", MESSY)]);
    for _ in 0..2 {
        let (code, text) = project.rasp(&["fmt", "--check", "."]);
        assert_eq!(code, Some(1), "{text}");
    }
    project.write("build.gradle.kts", "spotless { kotlin { ktfmt() } }\n");
    let (_, text) = project.rasp(&["fmt", "Main.kt"]);
    assert_eq!(project.read("Main.kt"), MESSY, "{text}");
}

#[cfg(unix)]
#[test]
fn a_linked_file_stays_a_link_and_a_read_only_file_is_kept_or_named() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = Project::new(&[("Real.kt", MESSY), ("Locked.kt", MESSY)]);
    std::os::unix::fs::symlink("Real.kt", project.root.join("Link.kt")).unwrap();
    let locked = project.root.join("Locked.kt");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444)).unwrap();
    let (code, text) = project.rasp(&["lint", "--fix", "."]);
    let link = std::fs::symlink_metadata(project.root.join("Link.kt")).unwrap();
    assert!(link.file_type().is_symlink());
    assert_eq!(project.read("Real.kt"), TIDY, "{text}");
    let mode = std::fs::metadata(&locked).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o444);
    let kept = project.read("Locked.kt");
    assert!(kept == TIDY || (kept == MESSY && code != Some(0)), "{text}");
}
