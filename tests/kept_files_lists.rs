use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};

const TEXT: &str = "{\"a\":1,   \"b\":\"c\"}  \n";

fn write(dir: &Path, name: &str, bytes: &[u8]) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn repository(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, bytes) in files {
        write(dir.path(), name, bytes);
    }
    dir
}

fn command(dir: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(arguments)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn rasp(dir: &Path, arguments: &[&str]) -> Output {
    command(dir, arguments).output().unwrap()
}

fn said(output: &Output) -> String {
    let out = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    format!("{out}{err}")
}

fn digest<D: sha2::Digest>(text: &str) -> String {
    let mut hex = String::new();
    for byte in D::digest(text) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn utf16(text: &str) -> Vec<u8> {
    let units = std::iter::once(0xfeff).chain(text.encode_utf16());
    units.flat_map(u16::to_le_bytes).collect()
}

type Case = (&'static str, &'static str, Vec<u8>);

fn structured_lists() -> Vec<Case> {
    let hex = digest::<sha2::Sha256>(TEXT);
    let sbom = format!(
        "{{\"files\": [{{\"fileName\": \"a.json\", \"checksums\": [{{\"algorithm\": \"SHA256\", \"checksumValue\": \"{hex}\"}}]}}]}}"
    );
    let grafana = format!(
        "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA512\n\n{{\n  \"plugin\": \"x\",\n  \"files\": {{\n    \"a.json\": \"{hex}\"\n  }}\n}}\n-----BEGIN PGP SIGNATURE-----\n\nxsFN\n-----END PGP SIGNATURE-----\n"
    );
    let ansible = format!(
        "{{\"files\": [{{\"name\": \"a.json\", \"ftype\": \"file\", \"chksum_type\": \"sha256\", \"chksum_sha256\": \"{hex}\"}}], \"format\": 1}}"
    );
    let text = |text: String| text.into_bytes();
    vec![
        (
            ".cargo-checksum.json",
            "a(1).json",
            text(format!(
                "{{\"files\":{{\"a(1).json\":\"{hex}\"}},\"package\":\"{hex}\"}}"
            )),
        ),
        ("FILES.json", "a.json", text(ansible)),
        (
            "repo/entry.json",
            "repo/index-v2.json",
            text(format!(
                "{{\"index\":{{\"name\":\"/index-v2.json\",\"sha256\":\"{hex}\"}}}}"
            )),
        ),
        ("MANIFEST.txt", "a.json", text(grafana)),
        ("tools/sbom.spdx.json", "a.json", text(sbom)),
        (
            "x-1.dist-info/RECORD",
            "p/a b.json",
            text(format!(
                "p/a b.json,sha256={},12\n",
                "47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU"
            )),
        ),
        (
            "PKGBUILD",
            "foo-1.json",
            text(format!(
                "pkgname=foo\npkgver=1\nsource=(\"$pkgname-${{pkgver}}.json\")\nsha256sums=('{hex}')\n"
            )),
        ),
        (
            "Manifest",
            "files/a.json",
            text(format!("AUX a.json 12 SHA256 {hex}\n")),
        ),
    ]
}

fn plain_lists() -> Vec<Case> {
    let hex = digest::<sha2::Sha256>(TEXT);
    let text = |text: String| text.into_bytes();
    let short = digest::<sha2::Sha224>(TEXT);
    let long = digest::<sha2::Sha384>(TEXT).to_uppercase();
    let base64 = "RpAQ3vUnZ0b8sTq1xYc5dWm7eJk2hLf9gNr4oPi6aBc=";
    vec![
        (
            "all.sfv",
            "a b.json",
            text("; made by a tool\r\na b.json 1234ABCD\r\n".to_owned()),
        ),
        ("SHA224SUMS", "a.json", text(format!("{short}  a.json\n"))),
        ("SHA384SUMS", "a.json", text(format!("{long}  a.json\n"))),
        (
            "SHA256SUMS",
            "a b.json",
            text(format!("\u{feff}{hex}  a b.json\n")),
        ),
        ("SHA256SUMS", "a.json", utf16(&format!("{hex}  a.json\r\n"))),
        (
            "SHA256SUMS",
            "a.json",
            text(format!("SHA256 (a.json) = {base64}\n")),
        ),
        (
            "SHA256SUMS-1.2.txt",
            "a.json",
            text(format!("{hex}  a.json\n")),
        ),
        (
            "checksums-1.2.txt",
            "a.json",
            text(format!("{hex}  a.json\n")),
        ),
        (
            "checksums_sha256.txt",
            "a.json",
            text(format!("{hex}  a.json\n")),
        ),
        ("sha256.txt", "a.json", text(format!("{hex}  a.json\n"))),
        ("hashes.txt", "a.json", text(format!("{hex}  a.json\n"))),
        ("BLAKE2SUMS", "a.json", text(format!("{hex}  a.json\n"))),
        ("checksums.yml", "a.json", text(format!("a.json: {hex}\n"))),
        (
            "checksums.txt",
            "a b.json",
            text(format!("a b.json  {hex}\n")),
        ),
        ("checksums.txt", "a.json", text(format!("a.json;{hex}\n"))),
        (
            "checksums.txt",
            "a.json",
            text(format!("| `a.json` | {hex} |\n")),
        ),
        (
            "checksums.json",
            "a b.json",
            text(format!("{{\"a b.json\": \"{hex}\"}}")),
        ),
        (
            "MD5",
            "a.json",
            text(format!("{} *a.json\n", digest::<md5::Md5>(TEXT))),
        ),
        (
            "SIGNATURE",
            "a.json",
            text(format!("SHA256 {hex} a.json\n")),
        ),
        (
            "SHA256",
            "a.json",
            text(format!("SHA256 (a.json) = {hex}\n")),
        ),
        ("MANIFEST", "a.json", text(format!("{hex}  a.json\n"))),
        (
            "hashes.json",
            "a.json",
            text(format!("{{\"a.json\": \"{hex}\"}}")),
        ),
        (
            "a_1.dsc",
            "a.json",
            text(format!("Checksums-Sha256:\n {hex} 21 a.json\n")),
        ),
        (
            "a_1.changes",
            "a.json",
            text(format!("Checksums-Sha256:\n {hex} 21 a.json\n")),
        ),
    ]
}

#[test]
fn every_common_form_of_a_checksum_list_is_read() {
    for (list, name, bytes) in plain_lists().into_iter().chain(structured_lists()) {
        let dir = repository(&[
            (list, &bytes),
            (name, TEXT.as_bytes()),
            ("free.json", TEXT.as_bytes()),
        ]);
        let output = rasp(dir.path(), &["fmt"]);
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read(name), TEXT, "{list} {name} {}", said(&output));
        assert_ne!(read("free.json"), TEXT, "{list}");
        let is_sbom = list.ends_with(".spdx.json");
        assert!(
            is_sbom || std::fs::read(dir.path().join(list)).unwrap() == bytes,
            "{list}"
        );
    }
}

#[test]
fn a_word_beside_a_digest_is_not_always_a_file() {
    let hex = digest::<sha2::Sha256>("other");
    let list = format!("{{\"image\": \"{hex}\", \"entry\": \"a.json\"}}");
    let dir = repository(&[
        ("checksums.json", list.as_bytes()),
        ("a.json", TEXT.as_bytes()),
    ]);
    let output = rasp(dir.path(), &["fmt"]);
    let after = std::fs::read_to_string(dir.path().join("a.json")).unwrap();
    assert_ne!(after, TEXT, "{}", said(&output));
}

#[cfg(unix)]
#[test]
fn a_pipe_or_a_device_with_the_name_of_a_list_does_not_stop_a_run() {
    let dir = repository(&[("a.json", TEXT.as_bytes())]);
    std::fs::create_dir_all(dir.path().join("dist")).unwrap();
    for name in ["SHA256SUMS", "dist/SHA256SUMS", "a.json.sum"] {
        let made = Command::new("mkfifo")
            .arg(name)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(made.success());
    }
    std::os::unix::fs::symlink("/dev/zero", dir.path().join("b.sha256")).unwrap();
    let mut child = command(dir.path(), &["fmt"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed().as_secs() > 60 {
            child.kill().unwrap();
            panic!("the run did not end");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let after = std::fs::read_to_string(dir.path().join("a.json")).unwrap();
    assert_ne!(after, TEXT);
}

#[test]
fn a_config_marks_the_top_of_a_project_without_git() {
    let sums = format!("{}  ../src/sub/a.json\n", digest::<sha2::Sha256>("x"));
    for (folder, arguments) in [
        ("", &["fmt", "src/sub/a.json"][..]),
        ("", &["check", "--fix", "src/sub/a.json"]),
        ("", &["fmt", "lists/../src/sub"]),
        ("src", &["fmt", "."]),
        ("src", &["check", "--fix"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "rasp.toml", b"root = true\n");
        write(dir.path(), "lists/SHA256SUMS", sums.as_bytes());
        write(dir.path(), "src/sub/a.json", TEXT.as_bytes());
        let output = rasp(&dir.path().join(folder), arguments);
        let after = std::fs::read_to_string(dir.path().join("src/sub/a.json")).unwrap();
        assert_eq!(after, TEXT, "{folder} {arguments:?} {}", said(&output));
    }
}

#[test]
fn the_name_of_piped_text_may_climb() {
    let sums = format!("{}  ../src/sub/a.json\n", digest::<sha2::Sha256>("x"));
    let dir = repository(&[
        ("lists/SHA256SUMS", sums.as_bytes()),
        ("src/sub/a.json", TEXT.as_bytes()),
    ]);
    let input = std::fs::File::open(dir.path().join("src/sub/a.json")).unwrap();
    let output = command(
        dir.path(),
        &["fmt", "--stdin-filepath", "src/../src/sub/a.json"],
    )
    .stdin(input)
    .output()
    .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), TEXT);
}

#[test]
fn a_diff_of_fixes_fails_for_a_refused_file() {
    let sums = format!("{}  a.py\n", digest::<sha2::Sha256>("x"));
    let dir = repository(&[("SHA256SUMS", sums.as_bytes()), ("a.py", b"import os\n")]);
    let output = rasp(dir.path(), &["lint", "--diff"]);
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let dir = repository(&[("a.py", b"import os\n\nos.a()\n")]);
    let output = rasp(dir.path(), &["lint", "--diff"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[cfg(unix)]
#[test]
fn a_fix_through_a_link_does_not_change_a_listed_file() {
    const CODE: &str = "import os\nx = {  'a':1 }\n";
    let sums = format!("{}  real/b.py\n", digest::<sha2::Sha256>(CODE));
    for arguments in [
        &["fmt", "links/b.py"][..],
        &["fmt", "links"],
        &["fmt", "other/b.py"],
        &["fmt"],
        &["lint", "--fix", "links/b.py"],
        &["lint", "--fix"],
        &["check", "--fix"],
        &["check", "--fix", "other/b.py"],
    ] {
        let dir = repository(&[
            ("SHA256SUMS", sums.as_bytes()),
            ("real/b.py", CODE.as_bytes()),
        ]);
        std::fs::create_dir_all(dir.path().join("links")).unwrap();
        let link = |to: &str, from: &str| {
            std::os::unix::fs::symlink(to, dir.path().join(from)).unwrap();
        };
        link("../real/b.py", "links/b.py");
        link("real", "other");
        let output = rasp(dir.path(), arguments);
        let after = std::fs::read_to_string(dir.path().join("real/b.py")).unwrap();
        assert_eq!(after, CODE, "{arguments:?} {}", said(&output));
    }
}

#[test]
fn an_encrypted_copy_is_not_a_signature() {
    for (name, bytes, is_signed) in [
        ("a.json.gpg", &b"\x85\x01\x0c\x03abc"[..], false),
        ("a.json.gpg", b"\x89\x01\x33\x04abc", true),
        ("a.json.asc", b"-----BEGIN PGP MESSAGE-----\n\nx\n", false),
        ("a.json.asc", b"-----BEGIN PGP SIGNATURE-----\n\nx\n", true),
        ("a.json.sig", b"\x85", true),
    ] {
        let dir = repository(&[("a.json", TEXT.as_bytes()), (name, bytes)]);
        let output = rasp(dir.path(), &["fmt", "--check"]);
        let refused = said(&output).contains("signed file");
        assert_eq!(refused, is_signed, "{name} {bytes:?} {}", said(&output));
    }
}

#[test]
fn a_list_known_only_to_git_protects_a_named_file() {
    let dir = tempfile::tempdir().unwrap();
    let sums = format!("{}  ../src/a.json\n", digest::<sha2::Sha256>("x"));
    write(dir.path(), "lists/SHA256SUMS", sums.as_bytes());
    write(dir.path(), "src/a.json", TEXT.as_bytes());
    write(dir.path(), "src/b.json", TEXT.as_bytes());
    let git = |arguments: &[&str]| {
        let mut git = Command::new("git");
        let done = git.args(arguments).current_dir(dir.path()).output();
        assert!(done.unwrap().status.success(), "{arguments:?}");
    };
    git(&["init", "-q"]);
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    git(&["add", "lists"]);
    drop(rasp(dir.path(), &["fmt", "src/a.json", "src/b.json"]));
    assert_eq!(read("src/a.json"), TEXT);
    assert_ne!(read("src/b.json"), TEXT);
}

#[test]
fn a_refused_file_with_nothing_added_is_not_a_success() {
    let sums = format!("{}  a.py\n", digest::<sha2::Sha256>("x"));
    let dir = repository(&[("SHA256SUMS", sums.as_bytes()), ("a.py", b"import os\n")]);
    let output = rasp(dir.path(), &["lint", "--add-noqa"]);
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(!said(&output).contains("no problems"), "{}", said(&output));
}

#[test]
fn every_file_of_many_lists_is_found() {
    let hex = digest::<sha2::Sha256>(TEXT);
    let dir = repository(&[("src/free.json", TEXT.as_bytes())]);
    let mut all = String::new();
    for at in 0..300 {
        write(dir.path(), &format!("src/f{at}.json"), TEXT.as_bytes());
        let list = format!("checksums/z{at}.tar.sha256");
        let one = format!("{hex}  z{at}.tar\n");
        write(dir.path(), &list, one.as_bytes());
        writeln!(all, "{hex}  src/f{at}.json").unwrap();
    }
    write(dir.path(), "checksums/SHA256SUMS", all.as_bytes());
    let output = rasp(dir.path(), &["fmt"]);
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    for at in 0..300 {
        assert_eq!(read(&format!("src/f{at}.json")), TEXT, "{at}");
    }
    assert_ne!(read("src/free.json"), TEXT);
}

#[test]
fn a_list_with_one_entry_over_several_lines_names_its_files() {
    let hex = digest::<sha2::Sha256>(TEXT);
    for (name, list) in [
        (
            "checksums.yml",
            format!("files:\n  - path: a.json\n    sha256: {hex}\n"),
        ),
        (
            "checksums.yaml",
            format!("- sha256: {hex}\r\n  name: 'a.json'\r\n"),
        ),
        (
            "checksums.toml",
            format!("[[files]]\nname = \"a.json\"\nsha256 = \"{hex}\"\n"),
        ),
        (
            "checksums.xml",
            format!("<file>\n  <path>a.json</path>\n  <sha256>{hex}</sha256>\n</file>\n"),
        ),
        (
            "checksums.yml",
            format!("a.json: # main\n  sha256: {hex}\n"),
        ),
        (
            "checksums.yml",
            format!("- filepath: a.json # main\n  sha256: {hex}\n"),
        ),
        (
            "checksums.toml",
            format!("[\"a.json\"]\nsha256 = \"{hex}\"\n"),
        ),
        (
            "checksums.xml",
            format!("<file name=\"a.json\">\n  <sha256>{hex}</sha256>\n</file>\n"),
        ),
        (
            "checksums.xml",
            format!("<a><path>a.json</path><sha256>{hex}</sha256></a>\n"),
        ),
        (
            "checksums.txt",
            format!("File: a.json\nSize: 1\nSHA256: {hex}\n"),
        ),
    ] {
        let dir = repository(&[("a.json", TEXT.as_bytes()), (name, list.as_bytes())]);
        for arguments in [&["fmt"][..], &["check", "--fix"]] {
            let output = rasp(dir.path(), arguments);
            assert_eq!(output.status.code(), Some(1), "{name} {}", said(&output));
            let now = std::fs::read_to_string(dir.path().join("a.json")).unwrap();
            assert_eq!(now, TEXT, "{name} {arguments:?}");
        }
    }
}

#[test]
fn a_signature_or_digest_file_beside_a_file_protects_it() {
    let sum = format!("sha256:{}\n", digest::<sha2::Sha256>(TEXT));
    for (name, held) in [
        ("a.json.signature", "MEUCIQ\n"),
        ("a.json.digest", sum.as_str()),
    ] {
        let dir = repository(&[("a.json", TEXT.as_bytes()), (name, held.as_bytes())]);
        let output = rasp(dir.path(), &["fmt"]);
        assert_eq!(output.status.code(), Some(1), "{name} {}", said(&output));
        let now = std::fs::read_to_string(dir.path().join("a.json")).unwrap();
        assert_eq!(now, TEXT, "{name}");
    }
}

#[test]
fn a_template_named_after_a_licence_is_fixed() {
    let hand = "<p>Copyright (c) A, Inc. All rights reserved.</p>  \n<br>\n";
    for name in [
        "app/license.hbs",
        "app/copyright.html.erb",
        "app/notice.twig",
    ] {
        let dir = repository(&[(name, hand.as_bytes())]);
        let output = rasp(dir.path(), &["check", "--fix"]);
        assert_eq!(output.status.code(), Some(0), "{name} {}", said(&output));
        let now = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(now, hand.replace("  \n", "\n"), "{name}");
    }
}

#[test]
fn python_that_an_ignore_file_of_prettier_names_is_not_called_skipped() {
    let dir = repository(&[(".prettierignore", b"src/\n"), ("src/b.py", b"x = 1   \n")]);
    let output = rasp(dir.path(), &["fmt", "src/b.py"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(!said(&output).contains("ignore file"), "{}", said(&output));
    let now = std::fs::read_to_string(dir.path().join("src/b.py")).unwrap();
    assert_eq!(now, "x = 1\n");
}

#[test]
fn a_name_near_the_digest_of_another_file_does_not_protect_a_file() {
    let hex = digest::<sha2::Sha256>("another\n");
    let list = format!("config:\n  path: a.json\ntools:\n  - name: jq\n    sha256: {hex}\n");
    let encoded = list.replace(
        &format!("sha256: {hex}"),
        &format!("integrity: sha256-{}", "A".repeat(43)),
    );
    let numbered = list.replace("config:", "path1:");
    let tool = list.replace("name: jq", "name: blake3");
    let key = list.replace("tools:", "blake3: 1.5\ntools:");
    for list in [list, encoded, numbered, tool, key] {
        let dir = repository(&[
            ("a.json", TEXT.as_bytes()),
            ("tool-checksums.yml", list.as_bytes()),
        ]);
        let output = rasp(dir.path(), &["fmt", "a.json"]);
        assert_eq!(output.status.code(), Some(0), "{list} {}", said(&output));
    }
}

type Named = (&'static str, &'static str, String);

fn entries_over_several_lines() -> Vec<Named> {
    let hex = digest::<sha2::Sha256>(TEXT);
    let base64 = {
        use base64::Engine as _;
        use sha2::Digest as _;
        base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(TEXT))
    };
    let other = digest::<sha2::Sha256>("another\n");
    vec![
        (
            "app/(main)/a.json",
            "checksums.yml",
            format!("- path: \"app/(main)/a.json\"\n  sha256: {hex}\n"),
        ),
        (
            "app/[id]/a.json",
            "checksums.toml",
            format!("[[f]]\npath = \"app/[id]/a.json\"\nsha256 = \"{hex}\"\n"),
        ),
        (
            "app/[id]/a.json",
            "checksums.xml",
            format!("<f>\n<path>app/[id]/a.json</path>\n<sha256>{hex}</sha256>\n</f>\n"),
        ),
        (
            "my file.json",
            "checksums.yml",
            format!("my file.json:\n  sha256: {hex}\n"),
        ),
        (
            "my file.json",
            "checksums.yml",
            format!("- path: my file.json # x\n  sha256: {hex}\n"),
        ),
        (
            "dir/a.json",
            "checksums.yml",
            format!("- path: dir\\a.json\n  sha256: {hex}\n"),
        ),
        (
            "a&b.json",
            "checksums.xml",
            format!("<f>\n<path>a&amp;b.json</path>\n<sha256>{hex}</sha256>\n</f>\n"),
        ),
        (
            "a.json",
            "checksums.yml",
            format!("- path: a.json\n  blake2b: {other}{other}\n"),
        ),
        (
            "a.json",
            "checksums.yml",
            format!("- path: a.json\n  sha3-256: {other}\n"),
        ),
        (
            "a.json",
            "checksums.yml",
            format!("- path: a.json\n  integrity: sha256-{base64}\n- path: b\n  sha256: {other}\n"),
        ),
    ]
}

fn entries_on_one_line() -> Vec<Named> {
    let hex = digest::<sha2::Sha256>(TEXT);
    let other = digest::<sha2::Sha256>("another\n");
    let sha1 = digest::<sha1::Sha1>("another\n");
    vec![
        (
            "a.json",
            "release/checksums.txt",
            format!("BLAKE2b (a.json) = {other}{other}\n"),
        ),
        (
            "a.json",
            "release/checksums.txt",
            format!("SHA3-256(a.json)= {other}\n"),
        ),
        (
            "my file.json",
            "checksums.txt",
            format!("BLAKE2B-512(my file.json)= {other}{other}\n"),
        ),
        (
            "app/(main)/a.json",
            "checksums.yml",
            format!("app/(main)/a.json: {hex}\n"),
        ),
        (
            "app/(main)/a.json",
            "checksums.yml",
            format!("\"app/(main)/a.json\": \"{hex}\"\n"),
        ),
        (
            "app/(main)/a.json",
            "checksums.toml",
            format!("\"app/(main)/a.json\" = \"{hex}\"\n"),
        ),
        (
            "app/(main)/a.json",
            "checksums.csv",
            format!("{hex},app/(main)/a.json\n"),
        ),
        (
            "my file.json",
            "checksums.yml",
            format!("my file.json: {hex}\n"),
        ),
        (
            "my file.json",
            "checksums.csv",
            format!("1,my file.json,{hex}\n"),
        ),
        (
            "it's.json",
            "checksums.yml",
            format!("- path: \"it's.json\"\n  sha256: {hex}\n"),
        ),
        (
            "a.json",
            "checksums.yml",
            format!("- path: a.json\n  sha3: {other}\n"),
        ),
        (
            "a.json",
            "checksums.yml",
            format!("- path: a.json\n  ripemd160: {sha1}\n"),
        ),
        (
            "my file.json",
            "checksums.txt",
            format!("SHA2-256(my file.json)= {hex}\n"),
        ),
        (
            "app/(main)/a.json",
            "checksums.txt",
            format!("SHA2-256(app/(main)/a.json)= {hex}\n"),
        ),
        (
            "my file.json",
            "checksums.txt",
            format!("sha256:{hex}  my file.json\n"),
        ),
        (
            "my file.json",
            "checksums.txt",
            format!("my file.json sha256:{hex}\n"),
        ),
        (
            "my file.json",
            "checksums.md",
            format!("| `my file.json` | `{hex}` |\n"),
        ),
    ]
}

#[test]
fn a_list_names_a_file_in_any_way() {
    let entries = entries_over_several_lines().into_iter();
    for (file, name, list) in entries.chain(entries_on_one_line()) {
        let dir = repository(&[(file, TEXT.as_bytes()), (name, list.as_bytes())]);
        let output = rasp(dir.path(), &["fmt"]);
        assert_eq!(output.status.code(), Some(1), "{list} {}", said(&output));
        let now = std::fs::read_to_string(dir.path().join(file)).unwrap();
        assert_eq!(now, TEXT, "{list}");
    }
}

#[test]
fn a_page_about_a_licence_or_terms_is_fixed() {
    for (name, text, fixed) in [
        (
            "docs/license.md",
            "Acme is licensed under MIT.",
            "Acme is licensed under MIT.\n",
        ),
        (
            "docs/notices.md",
            "Your data is subject to the terms of your plan.",
            "Your data is subject to the terms of your plan.\n",
        ),
        (
            "app/license.hbs",
            "Files here are licensed under the plan you chose.  ",
            "Files here are licensed under the plan you chose.",
        ),
        (
            "app/notice.twig",
            "Use of this site is subject to the Terms of Service.",
            "Use of this site is subject to the Terms of Service.\n",
        ),
    ] {
        let dir = repository(&[(name, text.as_bytes())]);
        let output = rasp(dir.path(), &["check", "--fix"]);
        assert_eq!(output.status.code(), Some(0), "{name} {}", said(&output));
        let now = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(now, fixed, "{name}");
    }
}
