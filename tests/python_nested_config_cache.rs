use std::path::Path;
use std::process::Command;

const CONFIG: &str = "pkg/sub/ruff.toml";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("pkg/sub")).unwrap();
    for name in ["pkg/__init__.py", "pkg/sub/__init__.py"] {
        std::fs::write(dir.path().join(name), "").unwrap();
    }
    let long = "value = [\"first argument\", \"second argument\", \"third argument\"]\n";
    std::fs::write(dir.path().join("pkg/sub/a.py"), long).unwrap();
    dir
}

fn width(root: &Path, width: usize) {
    let text = format!("line-length = {width}\n[lint]\nselect = [\"E501\"]\n");
    std::fs::write(root.join(CONFIG), text).unwrap();
}

fn rasp(root: &Path, cache: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", cache)
        .env("RUFF_CACHE_DIR", cache.join("ruff"))
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn follows_the_nested_config(args: &[&str], isolated: Option<i32>) {
    let dir = project();
    let cache = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| rasp(dir.path(), cache.path(), args);
    for (length, code) in [(100, 0), (60, 1), (100, 0)] {
        width(dir.path(), length);
        for _ in 0..2 {
            let (found, text) = run(args);
            assert_eq!(found, Some(code), "{length}: {text}");
        }
    }
    let (found, text) = run(&[args, &["--isolated"]].concat());
    assert_eq!(found, isolated, "isolated: {text}");
    width(dir.path(), 60);
    let (found, text) = run(args);
    assert_eq!(found, Some(1), "changed: {text}");
    std::fs::remove_file(dir.path().join(CONFIG)).unwrap();
    let (found, text) = run(args);
    assert_eq!(found, Some(0), "removed: {text}");
}

#[test]
fn lint_follows_a_nested_config_below_the_package_root() {
    follows_the_nested_config(&["lint"], Some(0));
}

#[test]
fn fmt_follows_a_nested_config_below_the_package_root() {
    follows_the_nested_config(&["fmt", "--check"], Some(0));
}

#[test]
fn isolated_fmt_does_not_take_results_from_the_nested_config() {
    let dir = project();
    let cache = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ruff.toml"), "extend-exclude = [\"gen\"]\n").unwrap();
    std::fs::write(
        dir.path().join("pkg/sub/b.py"),
        format!("value = [{}]\n", ["\"first\""; 13].join(", ")),
    )
    .unwrap();
    width(dir.path(), 200);
    let (code, text) = rasp(dir.path(), cache.path(), &["fmt", "--check"]);
    assert_eq!(code, Some(0), "{text}");
    let (code, text) = rasp(dir.path(), cache.path(), &["fmt", "--check", "--isolated"]);
    assert_eq!(code, Some(1), "{text}");
}
