use std::path::Path;
use std::process::Command;

const LONG: &str = "void f() {\n  call(first: 1, second: 2, third: 3, fourth: 4);\n}\n";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn rasp(root: &Path, cache: Option<&Path>, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_DART");
    _ = match cache {
        Some(dir) => command
            .env("RASP_CACHE_DIR", dir)
            .env_remove("RASP_NO_CACHE"),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    let lines = text.lines().filter(|line| !line.contains(" files in "));
    format!(
        "{:?}\n{}",
        output.status.code(),
        lines.collect::<Vec<_>>().join("\n")
    )
}

#[test]
fn a_cached_run_reports_what_an_uncached_run_reports() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cache = tempfile::tempdir().unwrap();
    let check = || {
        let uncached = rasp(root, None, &["fmt", "--check", "."]);
        let cached = || {
            let found = rasp(root, Some(cache.path()), &["fmt", "--check", "."]);
            assert_eq!(found, uncached);
            let stats = rasp(root, Some(cache.path()), &["cache", "stats"]);
            stats
                .lines()
                .find(|line| line.starts_with("fmt-dart"))
                .map(str::to_owned)
        };
        let stats = cached();
        assert_eq!(cached(), stats);
        uncached
    };
    write(
        root,
        "pubspec.yaml",
        "name: app\nenvironment:\n  sdk: ^3.8.0\n",
    );
    write(root, "lib/long.dart", LONG);
    write(root, "lib/ugly.dart", "int   x=1;\n");
    write(root, "lib/broken.dart", "class {\n");
    let first = check();
    assert!(!first.contains("long.dart"), "{first}");
    assert!(first.contains("ugly.dart"), "{first}");
    assert!(first.contains("broken.dart"), "{first}");
    let stats = rasp(root, Some(cache.path()), &["cache", "stats"]);
    assert!(stats.contains("fmt-dart"), "{stats}");

    write(
        root,
        "analysis_options.yaml",
        "include: package:unknown/a.yaml\nformatter:\n  page_width: 40\n",
    );
    let narrow = check();
    assert!(narrow.contains("long.dart"), "{narrow}");
    assert!(narrow.contains("package:unknown/a.yaml"), "{narrow}");

    write(root, "analysis_options.yaml", "");
    write(root, "lib/list.dart", "var a = [\n  1,\n  2,\n];\n");
    assert!(check().contains("list.dart"));
    write(
        root,
        "pubspec.yaml",
        "name: app\nenvironment:\n  sdk: ^3.0.0\n",
    );
    assert!(!check().contains("list.dart"));

    write(root, "lib/ugly.dart", "int x = 1;\n");
    assert!(!check().contains("ugly.dart"));
    write(root, "lib/ugly.dart", "int  x = 1;\n");
    assert!(check().contains("ugly.dart"));
    drop(rasp(root, Some(cache.path()), &["fmt", "."]));
    let written = std::fs::read_to_string(root.join("lib/ugly.dart")).unwrap();
    assert_eq!(written, "int x = 1;\n");
    assert!(!check().contains("ugly.dart"));
}
