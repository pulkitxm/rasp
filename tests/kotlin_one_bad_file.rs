use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MESSY: &str = "fun  main( ){println(\"a\")}\n";
const TIDY: &str = "fun main() {\n    println(\"a\")\n}\n";
const LATIN: &[u8] = b"val a=\"caf\xe9\"\n";

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, text) in files {
            std::fs::write(root.join(name), text).unwrap();
        }
        Self { root, _dir: dir }
    }

    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.root.join(".git/cache"))
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&stdout) + String::from_utf8_lossy(&stderr);
        (status.code(), text.into_owned())
    }

    fn read(&self, name: impl AsRef<Path>) -> Vec<u8> {
        std::fs::read(self.root.join(name)).unwrap()
    }
}

#[test]
fn a_file_in_another_encoding_does_not_stop_the_fixes() {
    let project = Project::new(&[
        ("A.kt", MESSY.as_bytes()),
        ("Latin.kt", LATIN),
        ("Main.kt", MESSY.as_bytes()),
    ]);
    let (_, text) = project.rasp(&["lint", "--fix", "."]);
    assert!(text.contains("✗ incomplete"), "{text}");
    assert_eq!(text.matches("Latin.kt").count(), 1, "{text}");
    let (code, _) = project.rasp(&["lint", "Latin.kt"]);
    assert_eq!(code, Some(2));
    assert_eq!(project.read("A.kt"), TIDY.as_bytes(), "{text}");
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes(), "{text}");
    assert_eq!(project.read("Latin.kt"), LATIN);
}

#[test]
fn a_file_over_the_memory_limit_is_named_and_the_others_are_done() {
    let large = "val a=1\n".repeat(20_000);
    let files: &[(&str, &[u8])] = &[
        ("rasp.toml", b"[limits]\nmemory = 1\n"),
        ("Large.kt", large.as_bytes()),
        ("Main.kt", MESSY.as_bytes()),
    ];
    let reason = "ktlint used more than 1 MiB of memory";
    let project = Project::new(files);
    let (_, text) = project.rasp(&["fmt", "."]);
    assert!(text.contains("skipped: Large.kt"), "{text}");
    assert!(text.contains(reason), "{text}");
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes(), "{text}");
    assert_eq!(project.read("Large.kt"), large.as_bytes());
    let project = Project::new(files);
    for args in [["lint", "."].as_slice(), &["lint", "--fix", "."]] {
        let (_, text) = project.rasp(args);
        assert!(text.contains("✗ incomplete"), "{text}");
        assert!(text.contains("Large.kt"), "{text}");
        assert!(text.contains(reason), "{text}");
    }
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes());
    assert_eq!(project.read("Large.kt"), large.as_bytes());
}

#[test]
fn an_unreadable_config_is_named_once() {
    let project = Project::new(&[
        (".editorconfig", b"[*.kt]\nindent_size\n"),
        ("A.kt", MESSY.as_bytes()),
        ("B.kt", MESSY.as_bytes()),
        ("C.kt", MESSY.as_bytes()),
    ]);
    let (code, text) = project.rasp(&["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(".editorconfig").count(), 1, "{text}");
    let (_, text) = project.rasp(&["lint", "--fix", "."]);
    assert!(text.contains("✗ incomplete"), "{text}");
    assert_eq!(project.read("A.kt"), MESSY.as_bytes());
}
