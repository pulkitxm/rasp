use std::path::Path;
use std::process::{Command, Output};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const SCRIPT: &str = "const a   = 1\n";

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    dir
}

fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = project(files);
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    dir
}

fn git(dir: &Path, arguments: &[&str]) {
    let done = Command::new("git")
        .args(arguments)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", said(&done));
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

fn said(output: &Output) -> String {
    let out = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    format!("{out}{err}")
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn misspelled() -> String {
    ["recie", "ve"].concat()
}

fn digest(text: &str) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;

    let mut hex = String::new();
    for byte in sha2::Sha256::digest(text) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

const FIXES: &[&[&str]] = &[&["check", "--fix"], &["spell", "--fix"], &["fmt"]];

#[test]
fn the_folders_above_a_nested_config_count() {
    let word = misspelled();
    let sql = format!("select 1; -- {word}  \n");
    let yaml = format!("a:   {word}  \n");
    for (folder, name, text) in [
        ("db/migrations/app", "0001_init.sql", &sql),
        ("tests/cassettes/api", "a.yaml", &yaml),
    ] {
        for fix in FIXES {
            let dir = repository(&[]);
            let folder = dir.path().join(folder);
            write(&folder, &[("rasp.toml", "root = true\n"), (name, text)]);
            let output = rasp(&folder, fix);
            assert_eq!(read(&folder, name), *text, "{fix:?} {}", said(&output));
        }
    }
}

#[test]
fn a_list_beside_the_folder_counts_without_git() {
    let word = misspelled();
    let text = format!("a:   {word}  \n");
    let sums = format!("{HEX}  ../src/x/a.yml\n");
    for fix in FIXES {
        let dir = project(&[
            ("rasp.toml", "root = true\n"),
            ("sums/SHA256SUMS", &sums),
            ("src/x/a.yml", &text),
        ]);
        let output = rasp(dir.path(), fix);
        let after = read(dir.path(), "src/x/a.yml");
        assert_eq!(after, text, "{fix:?} {}", said(&output));
    }
}

#[test]
fn a_list_that_git_tracks_counts_for_one_file() {
    let word = misspelled();
    let text = format!("# We {word} the mail from all of the users.\na:   1  \n");
    let sums = format!("{HEX}  ../../src/x/a.yml\n");
    for version in ["2", "4"] {
        for fix in FIXES {
            let dir = project(&[
                ("some/tools/SHA256SUMS", &sums),
                ("src/x/a.yml", &text),
                ("src/x/b.yml", &text),
            ]);
            git(dir.path(), &["init", "-q"]);
            git(dir.path(), &["config", "index.version", version]);
            git(dir.path(), &["add", "."]);
            let paths: &[&str] = &["src/x/a.yml", "src/x/b.yml"];
            let output = rasp(dir.path(), &[fix, paths].concat());
            let after = read(dir.path(), "src/x/a.yml");
            assert_eq!(after, text, "{version} {fix:?} {}", said(&output));
            assert_ne!(read(dir.path(), "src/x/b.yml"), text, "{version} {fix:?}");
        }
    }
}

#[test]
fn a_list_in_another_folder_counts_when_a_digest_is_right() {
    for (hash, is_kept) in [
        (digest(SCRIPT), true),
        (digest(&SCRIPT.replace('\n', "")), false),
        (digest(SCRIPT).to_uppercase(), true),
        (HEX.to_owned(), false),
    ] {
        let sums = format!("{hash}  install.js\n{HEX}  other.js\n");
        let dir = repository(&[("release/checksums.txt", &sums), ("install.js", SCRIPT)]);
        let output = rasp(dir.path(), &["fmt"]);
        let is_same = read(dir.path(), "install.js") == SCRIPT;
        assert_eq!(is_same, is_kept, "{hash} {}", said(&output));
    }
    let crlf = SCRIPT.replace('\n', "\r\n");
    let sums = format!("{}  install.js\n", digest(SCRIPT));
    let dir = repository(&[("release/checksums.txt", &sums), ("install.js", &crlf)]);
    drop(rasp(dir.path(), &["fmt"]));
    assert_eq!(read(dir.path(), "install.js"), crlf);
}

#[cfg(unix)]
#[test]
fn a_list_that_names_a_file_through_a_link_protects_the_file() {
    let sums = format!("{HEX}  link/a.js\n");
    let dir = repository(&[
        ("SHA256SUMS", &sums),
        ("real/a.js", SCRIPT),
        ("real/b.js", SCRIPT),
    ]);
    std::os::unix::fs::symlink("real", dir.path().join("link")).unwrap();
    let output = rasp(dir.path(), &["fmt"]);
    assert_eq!(read(dir.path(), "real/a.js"), SCRIPT, "{}", said(&output));
    assert_ne!(read(dir.path(), "real/b.js"), SCRIPT);
}

#[test]
fn every_refused_file_is_named() {
    for (count, more) in [(6, None), (25, Some("and 5 more"))] {
        for name in ["js", "py"] {
            let names: Vec<String> = (10..10 + count).map(|n| format!("a{n}.{name}")).collect();
            let mut sums = names.join(&format!("\n{HEX}  "));
            sums.insert_str(0, &format!("{HEX}  "));
            let mut files = vec![("SHA256SUMS", &*sums)];
            files.extend(names.iter().map(|name| (&**name, "a   =  1\n")));
            let dir = repository(&files);
            let quiet = said(&rasp(dir.path(), &["fmt", "--check", "-q"]));
            for name in names.iter().take(20) {
                assert!(quiet.contains(&**name), "{quiet}");
            }
            assert_eq!(more.is_some(), quiet.contains("more"), "{quiet}");
            assert!(quiet.contains(more.unwrap_or("")), "{quiet}");
            let diff = rasp(dir.path(), &["fmt", "--diff"]);
            assert_eq!(diff.status.code(), Some(1));
            let diff = String::from_utf8_lossy(&diff.stdout).into_owned();
            for name in &names {
                assert!(
                    diff.contains(&format!("needs formatting {name}  ")),
                    "{diff}"
                );
            }
        }
    }
}

#[test]
fn line_endings_change_in_the_whole_file_or_not_at_all() {
    let body = "MIIBCgKCAQEA0Z3VS5JJcds3xfn4yGm8hKq2k1o7qT9dVwY5uXbN6rE4cLpQ\r\n".repeat(3);
    let marks = ["PRIVATE", "KEY"].join(" ");
    let key = format!("-----BEGIN {marks}-----\r\n{body}-----END {marks}-----\r\n");
    let script = format!("export const a = 1;\r\nexport const key = `{key}`;\r\n");
    let dir = repository(&[
        (
            "rasp.toml",
            "preset = \"none\"\n[rules]\nno-crlf = \"error\"\n",
        ),
        ("a.ts", &script),
    ]);
    let output = rasp(dir.path(), &["check", "--fix"]);
    let after = read(dir.path(), "a.ts");
    assert_eq!(after, script.replace("\r\n", "\n"), "{}", said(&output));
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[test]
fn a_linter_that_fixes_on_its_own_says_why_it_did_not() {
    let sql = "select  a from b  where c=1\n";
    let name = "migrations/0001_a.sql";
    let dir = repository(&[(name, sql)]);
    let arguments = ["lint", "--fix", "--output-format", "json"];
    let output = rasp(dir.path(), &arguments);
    let found: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = found["diagnostics"].as_array().unwrap();
    assert!(!found.is_empty(), "{}", said(&output));
    for item in found {
        let message = item["message"].as_str().unwrap();
        assert!(message.contains("(not fixed: "), "{message}");
    }
    assert_eq!(read(dir.path(), name), sql);
}

#[test]
fn a_name_that_two_formats_share_is_judged_by_the_text() {
    let word = misspelled();
    let prose = format!("= Chapter\n\nWe {word} it.\n");
    let ml = format!("signature A = sig\n  (* {word} *)\nend\n");
    let policy = format!("# Notice periods\n\nWe {word} it.\n");
    let script = format!("#!/bin/sh\n# Run it, and do not modify the output manually.\n# {word}\n");
    let sources = [
        ("book/ch01.asc", &prose),
        ("lib/a.sig", &ml),
        ("lib/a.hash", &policy),
        ("docs/Notice-Periods.md", &policy),
        ("docs/License-Management.md", &policy),
        ("release.sh", &script),
    ];
    let files = sources.map(|(name, text)| (name, &**text));
    let dir = repository(&files);
    for (name, _) in files {
        let output = said(&rasp(dir.path(), &["spell", "--fix", name]));
        let is_refused = ["(not fixed: a ", "(not fixed: an ", "not changed"]
            .iter()
            .any(|note| output.contains(note));
        assert!(!is_refused, "{name} {output}");
    }
    let list = format!("{HEX}  {word}\n");
    let armour = format!("-----BEGIN PGP SIGNATURE-----\n\n{word}\n-----END PGP SIGNATURE-----\n");
    let generated = format!("# Do not edit this file by hand.\n# {word}\n");
    let kept = [
        ("a.asc", &*armour),
        ("b.sig", &*word),
        ("c.hash", &list),
        ("d.sh", &generated),
        ("LICENSE", &word),
        ("NOTICE.md", &word),
    ];
    let dir = repository(&kept);
    let output = rasp(dir.path(), &["spell", "--fix"]);
    for (name, before) in kept {
        assert_eq!(read(dir.path(), name), before, "{name} {}", said(&output));
    }
}

#[test]
fn a_comment_that_silences_a_rule_is_not_added_to_a_listed_file() {
    let sums = format!("{HEX}  a.py\n");
    let dir = repository(&[
        ("a.py", "import os\n"),
        ("b.py", "import os\n"),
        ("SHA256SUMS", &sums),
    ]);
    let output = rasp(dir.path(), &["lint", "--add-noqa"]);
    assert_eq!(read(dir.path(), "a.py"), "import os\n", "{}", said(&output));
    assert!(
        read(dir.path(), "b.py").contains("noqa"),
        "{}",
        said(&output)
    );
    assert!(
        said(&output).contains("checksum file: a.py"),
        "{}",
        said(&output)
    );
}
