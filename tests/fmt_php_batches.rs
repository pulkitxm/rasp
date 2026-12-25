use std::path::Path;
use std::process::Command;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn fmt(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

const SOURCES: [(&str, &str); 9] = [
    ("a/plain.php", "<?php\n$a=1;"),
    ("a/windows.php", "<?php\r\n$a=1;\r\necho  $a;\r\n"),
    ("a/mark.php", "\u{feff}<?php\n$a=1;\n"),
    ("a/empty.php", ""),
    ("a/wide.php", "<?php\n$a='héllo 世界 🎉';\n"),
    ("a/page.php", "<html>\n<?= $a ?>\n</html>"),
    (
        "a/with space.php",
        "<?php\nfunction  f( ) { return [1,2] ; }\n",
    ),
    ("b/older.php", "<?php\nf($a,$b);\n"),
    ("c/configured.php", "<?php\nif ($a) { f($a); }\n"),
];

fn project() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    for (rel, text) in SOURCES {
        write(project.path(), rel, text);
    }
    write(project.path(), "a/broken.php", "<?php\nfunction ( {\n");
    write(
        project.path(),
        "b/composer.json",
        "{\"require\": {\"php\": \">=7.1\"}}\n",
    );
    write(
        project.path(),
        "c/mago.toml",
        "[formatter]\ntab-width = 2\n",
    );
    project
}

#[test]
fn files_formatted_together_come_out_as_each_does_alone() {
    let together = project();
    let output = fmt(together.path(), &[]);
    let said = String::from_utf8_lossy(&output.stderr) + String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(
        said.contains("a/broken.php") || said.contains("a\\broken.php"),
        "{said}"
    );
    let alone = project();
    for (rel, _) in SOURCES {
        let output = fmt(alone.path(), &[rel]);
        assert!(output.status.success(), "{rel}: {output:?}");
    }
    for (rel, before) in SOURCES {
        let read = |root: &Path| std::fs::read_to_string(root.join(rel)).unwrap();
        let formatted = read(together.path());
        assert_eq!(formatted, read(alone.path()), "{rel}");
        assert_eq!(formatted == before, before.is_empty(), "{rel}");
    }
    assert_eq!(
        std::fs::read_to_string(together.path().join("a/broken.php")).unwrap(),
        "<?php\nfunction ( {\n"
    );
    std::fs::remove_file(together.path().join("a/broken.php")).unwrap();
    let again = fmt(together.path(), &["--check"]);
    assert!(again.status.success(), "{again:?}");
}
