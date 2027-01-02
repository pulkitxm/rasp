use std::path::Path;
use std::process::Command;

const PAGE: &str = concat!("# Title\n\nWe rec", "ieve mail.\n");

fn project(parts: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in parts {
        let path = folder.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    folder
}

fn rasp(folder: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(folder)
        .env("RASP_NO_CACHE", "1")
        .env("RASP_NO_DAEMON", "1")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

const FAIL: [&[&str]; 3] = [&["spell"], &["fmt", "--check"], &["check"]];

#[test]
fn a_gitignore_above_the_repository_hides_nothing_in_it() {
    let home = project(&[
        (".gitignore", "*\n"),
        ("shop/.git/HEAD", "ref: refs/heads/main\n"),
        ("shop/.gitignore", "made\n"),
        ("shop/made/page.md", PAGE),
        ("shop/web/page.md", PAGE),
        ("shop/web/a.json", "{\"a\":1}\n"),
        ("shop/web/b.txt", "<<<<<<< ours\n=======\n>>>>>>> theirs\n"),
        ("linked/.git", "gitdir: ../shop/.git/worktrees/linked\n"),
        ("linked/web/page.md", PAGE),
        ("linked/web/a.json", "{\"a\":1}\n"),
        (
            "linked/web/b.txt",
            "<<<<<<< ours\n=======\n>>>>>>> theirs\n",
        ),
    ]);
    for folder in ["shop", "shop/web", "linked", "linked/web"] {
        for args in FAIL {
            let (code, text) = rasp(&home.path().join(folder), args);
            assert_eq!(code, Some(1), "{folder} {args:?}: {text}");
            assert!(!text.contains("made"), "{folder} {args:?}: {text}");
        }
    }
}

#[test]
fn a_gitignore_above_counts_inside_of_a_repository_and_without_one() {
    let kept = [
        (".gitignore", "web/*\n"),
        ("web/page.md", PAGE),
        ("web/a.json", "{\"a\":1}\n"),
    ];
    let without = project(&kept);
    let inside = project(&[&kept[..], &[(".git/HEAD", "ref: refs/heads/main\n")]].concat());
    for folder in [without.path(), inside.path()] {
        for folder in [folder, &folder.join("web")] {
            for args in FAIL {
                let (code, text) = rasp(folder, args);
                assert_eq!(code, Some(0), "{} {args:?}: {text}", folder.display());
            }
        }
    }
}
