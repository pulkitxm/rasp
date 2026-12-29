use std::path::Path;
use std::process::Command;

const BROKEN: &str = "[tool.ruff]\nline-length = \"x\"\n";
const BLOCKS: &str = "# A\n\n```py\nx=1\n```\n\n\n*b*\n";
const PROSE: &str = "# A\n\n```py\nx=1\n```\n\n_b_\n";
const WHOLE: &str = "# A\n\n```py\nx = 1\n```\n\n_b_\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), shown.replace('\\', "/"))
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap()
}

#[test]
fn a_markdown_file_whose_python_ruff_cannot_format_is_not_clean() {
    for (config, name) in [
        ("pyproject.toml", "doc.md"),
        ("pyproject.toml", "sub/doc.md"),
        ("sub/pyproject.toml", "sub/doc.md"),
    ] {
        let dir = project(&[(config, BROKEN), (name, BLOCKS), ("plain.md", "a\n")]);
        for args in [&["fmt", "--check", name][..], &["fmt", name], &["fmt"]] {
            let (code, shown) = rasp(dir.path(), args);
            assert_eq!(code, Some(2), "{config} {args:?}: {shown}");
            assert!(
                shown.contains(&format!(
                    "failed {name}  its Python blocks were not formatted, because "
                )),
                "{config} {args:?}: {shown}"
            );
        }
        assert_eq!(read(dir.path(), name), PROSE, "{config}");
        let (code, shown) = rasp(dir.path(), &["fmt", "--check", "plain.md"]);
        assert_eq!(code, Some(0), "{config}: {shown}");
        std::fs::write(dir.path().join(config), "").unwrap();
        let (code, shown) = rasp(dir.path(), &["fmt", name]);
        assert_eq!(code, Some(0), "{config}: {shown}");
        assert_eq!(read(dir.path(), name), WHOLE, "{config}");
        std::fs::write(dir.path().join(config), BROKEN).unwrap();
        let (code, shown) = rasp(dir.path(), &["fmt", "--check", name]);
        assert_eq!(code, Some(2), "{config}: {shown}");
    }
}

#[test]
fn a_broken_config_in_an_excluded_folder_is_no_failure() {
    for (config, exclude) in [
        ("ruff.toml", "extend-exclude = [\"bad dir\"]"),
        ("ruff.toml", "exclude = [\"bad dir\"]"),
        (
            "ruff.toml",
            "force-exclude = true\nextend-exclude = [\"bad*\"]",
        ),
        ("rasp.toml", "[files]\nexclude = [\"bad dir/**\"]"),
        ("rasp.toml", "[files]\nexclude = [\"**/bad dir/**\"]"),
        ("rasp.toml", "[files]\nexclude = [\"bad dir\"]"),
    ] {
        let dir = project(&[
            (config, &format!("{exclude}\n")),
            ("a.py", "x = 1\n"),
            ("bad dir/pyproject.toml", BROKEN),
            ("bad dir/a.py", "x = 1\n"),
            ("bad dir/doc.md", PROSE),
        ]);
        for args in [
            &["fmt", "--check"][..],
            &["fmt", "--check", "."],
            &["lint"],
            &["lint", "."],
        ] {
            let page = dir.path().join("bad dir/doc.md");
            if args.starts_with(&["lint"]) && page.exists() {
                std::fs::remove_file(page).unwrap();
            }
            let (code, shown) = rasp(dir.path(), args);
            assert_eq!(code, Some(0), "{exclude} {args:?}: {shown}");
            assert!(
                !shown.contains("cannot read"),
                "{exclude} {args:?}: {shown}"
            );
        }
        if !exclude.contains("force") {
            let (code, shown) = rasp(dir.path(), &["lint", "bad dir/a.py"]);
            assert_eq!(code, Some(2), "{exclude}: {shown}");
        }
    }
}

#[test]
fn a_broken_config_whose_folder_still_holds_python_fails() {
    let dir = project(&[
        ("rasp.toml", "[files]\nexclude = [\"bad/pyproject.toml\"]\n"),
        ("a.py", "x = 1\n"),
        ("bad/pyproject.toml", BROKEN),
        ("bad/a.py", "x = 1\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["lint"]] {
        let (code, shown) = rasp(dir.path(), args);
        assert_eq!(code, Some(2), "{args:?}: {shown}");
        assert!(
            shown.contains("ruff cannot read bad/pyproject.toml"),
            "{shown}"
        );
    }
}
