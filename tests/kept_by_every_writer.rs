use std::path::Path;
use std::process::{Command, Output};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const PHP: &str = "<?php\n$a   =  array( 1,2 );\necho   $a[0] ;\n";
const SQL: &str = "select  a,b from t where x=1\n";
const DART: &str = "void main( ) {  print( 'a' ) ; }\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(dir: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(arguments)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

#[test]
fn the_built_in_formatters_leave_a_listed_file_alone() {
    for (name, source) in [("a.php", PHP), ("a.sql", SQL), ("a.dart", DART)] {
        let free = project(&[(name, source)]);
        let said = rasp(free.path(), &["fmt", name]);
        assert_eq!(said.status.code(), Some(0), "{}", text(&said));
        assert_ne!(read(free.path(), name), source, "{}", text(&said));

        let sums = format!("{HEX}  {name}\n");
        let kept = project(&[(name, source), ("SHA256SUMS", &sums)]);
        for arguments in [&["fmt", name][..], &["fmt", "."]] {
            let said = rasp(kept.path(), arguments);
            assert_eq!(read(kept.path(), name), source, "{}", text(&said));
            assert_eq!(said.status.code(), Some(1), "{}", text(&said));
            assert!(text(&said).contains(name), "{}", text(&said));
            assert!(text(&said).contains("not changed"), "{}", text(&said));
        }
    }
}

#[test]
fn the_built_in_linters_leave_a_listed_file_alone() {
    let dart = "void main() {\n  var a = new Object();\n  print(a);\n}\n";
    for (name, source) in [("a.sql", SQL), ("a.dart", dart)] {
        let sums = format!("{HEX}  {name}\n");
        let kept = project(&[(name, source), ("SHA256SUMS", &sums)]);
        let said = rasp(kept.path(), &["lint", "--fix", name]);
        assert_eq!(read(kept.path(), name), source, "{}", text(&said));
        assert_ne!(said.status.code(), Some(0), "{}", text(&said));
    }
}

#[test]
fn a_file_is_refused_by_each_of_its_names() {
    let source = "trailing space   \n";
    let sums = format!("{HEX}  listed.txt\n");
    for arguments in [
        &["check", "--fix", "plain.txt"][..],
        &["check", "--fix", "listed.txt"],
        &["check", "--fix", "plain.txt", "listed.txt"],
        &["check", "--fix"],
    ] {
        let dir = project(&[("listed.txt", source), ("SHA256SUMS", &sums)]);
        let link =
            |name: &str| std::fs::hard_link(dir.path().join("listed.txt"), dir.path().join(name));
        link("plain.txt").unwrap();
        let said = rasp(dir.path(), arguments);
        assert_eq!(read(dir.path(), "listed.txt"), source, "{}", text(&said));
        assert_eq!(read(dir.path(), "plain.txt"), source, "{}", text(&said));
        assert_eq!(said.status.code(), Some(1), "{}", text(&said));
        assert!(text(&said).contains("not fixed"), "{}", text(&said));
    }
}

#[test]
fn code_with_a_listed_second_name_is_not_formatted_or_linted() {
    for (name, twin, source) in [
        ("a.py", "b.py", "value  = f\"text\"\n"),
        ("a.js", "b.js", "var  a = 1;;\n"),
        ("a.sh", "b.sh", "if true; then\n echo   a\nfi\n"),
    ] {
        let sums = format!("{HEX}  {twin}\n");
        let dir = project(&[(name, source), ("SHA256SUMS", &sums)]);
        std::fs::hard_link(dir.path().join(name), dir.path().join(twin)).unwrap();
        for arguments in [["fmt", name].as_slice(), &["lint", "--fix", name]] {
            let said = rasp(dir.path(), arguments);
            assert_eq!(read(dir.path(), twin), source, "{name} {}", text(&said));
            assert_eq!(read(dir.path(), name), source, "{name} {}", text(&said));
        }
    }
}

#[test]
fn ci_import_does_not_write_a_signed_config() {
    let config = "[rules]\nno-em-dash = \"error\"\n";
    let signature = "-----BEGIN PGP SIGNATURE-----\n";
    let files = [("rasp.toml", config), ("Makefile", "test:\n\techo hi\n")];
    let free = project(&files);
    let said = rasp(free.path(), &["ci", "import"]);
    assert_eq!(said.status.code(), Some(0), "{}", text(&said));
    assert_ne!(read(free.path(), "rasp.toml"), config, "{}", text(&said));

    let kept = project(&[files[0], files[1], ("rasp.toml.asc", signature)]);
    let said = rasp(kept.path(), &["ci", "import"]);
    assert_eq!(said.status.code(), Some(2), "{}", text(&said));
    assert!(text(&said).contains("rasp.toml"), "{}", text(&said));
    assert_eq!(read(kept.path(), "rasp.toml"), config, "{}", text(&said));
}
