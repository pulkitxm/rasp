use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";
const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
const RULE: &str =
    "\n\n================================================================================\n\n";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap()
        .replace("\r\n", "\n")
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn python(script: &Path, args: &[&Path]) -> Output {
    Command::new(PYTHON)
        .arg(script)
        .args(args)
        .output()
        .unwrap()
}

fn generate(project: &Path, file: &Path) -> Output {
    python(&project.join("scripts/third-party-notices.py"), &[file])
}

fn notices(project: &Path) -> String {
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join(NOTICES);
    let output = generate(project, &file);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::read_to_string(file).unwrap()
}

fn refusal(project: &Path) -> String {
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join(NOTICES);
    let output = generate(project, &file);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(!file.exists(), "{errors}");
    errors.lines().last().unwrap().to_owned()
}

fn project(license: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("scripts/third-party-notices.py"),
        &read("scripts/third-party-notices.py"),
    );
    write(
        &root.join("Cargo.toml"),
        "[package]\nname = \"rasp-cli\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\n\n[dependencies]\nhelper = { path = \"helper\" }\n\n[dev-dependencies]\ntester = { path = \"tester\" }\n",
    );
    write(&root.join("src/main.rs"), "fn main() {}\n");
    write(&root.join("data/LICENSE-words"), "Free words\n");
    for (name, license) in [("helper", license), ("tester", "license = \"MIT\"\n")] {
        write(
            &root.join(name).join("Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\n{license}"),
        );
        write(&root.join(name).join("src/lib.rs"), "");
    }
    for (path, text) in files {
        write(&root.join("helper").join(path), text);
    }
    let lock = Command::new("cargo")
        .args(["generate-lockfile", "--offline"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        lock.status.success(),
        "{}",
        String::from_utf8_lossy(&lock.stderr)
    );
    dir
}

#[test]
fn every_archive_and_package_carries_the_notices() {
    let build = read(".github/workflows/build.yml");
    for command in [
        "python3 scripts/third-party-notices.py THIRD-PARTY-NOTICES.txt",
        "rasp.exe THIRD-PARTY-NOTICES.txt",
        "-cf - rasp THIRD-PARTY-NOTICES.txt",
    ] {
        assert!(build.contains(command), "build.yml: {command}");
    }
    for (path, line) in [
        (
            ".github/workflows/ci.yml",
            "python3 scripts/third-party-notices.py",
        ),
        (
            ".github/workflows/release.yml",
            "context/THIRD-PARTY-NOTICES.txt",
        ),
        (
            "packaging/aur/PKGBUILD",
            "install -Dm644 THIRD-PARTY-NOTICES.txt",
        ),
        (
            "packaging/docker/Dockerfile",
            "COPY THIRD-PARTY-NOTICES.txt",
        ),
        (
            "packaging/homebrew/rasp.rb",
            "pkgshare.install \"THIRD-PARTY-NOTICES.txt\"",
        ),
        ("packaging/nfpm.yaml", "src: ./THIRD-PARTY-NOTICES.txt"),
        ("packaging/snap/snapcraft.yaml", "source: binary"),
        (
            "scripts/build-snap.sh",
            "$work/binary/THIRD-PARTY-NOTICES.txt",
        ),
        ("scripts/build-wheels.py", "licenses/{NOTICES}"),
        (
            "scripts/publish-npm.sh",
            "\"files\": [\"bin\", \"THIRD-PARTY-NOTICES.txt\"]",
        ),
        ("scripts/release-smoke.sh", NOTICES),
    ] {
        assert!(read(path).contains(line), "{path}: {line}");
    }

    for entry in fs::read_dir(root().join("scripts")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap_or_default();
        if text.contains("scripts/fetch-binaries.sh") {
            assert!(text.contains(NOTICES), "{}", path.display());
        }
    }

    let windows = "-pc-windows-msvc.zip";
    for entry in fs::read_dir(root().join("packaging")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if ["keys", "rasp.repo", "snap"].contains(&name.as_str()) {
            continue;
        }
        let texts: String = ignore::Walk::new(root().join("packaging").join(&name))
            .filter_map(|entry| fs::read_to_string(entry.unwrap().path()).ok())
            .collect();
        assert!(
            texts.contains(NOTICES) || texts.contains(windows),
            "packaging/{name} has neither {NOTICES} nor a release archive that holds it"
        );
    }
}

#[test]
fn a_crate_without_a_license_stops_the_script() {
    let missing = project("license = \"MIT\"\n", &[]);
    assert_eq!(
        refusal(missing.path()),
        "third-party-notices: helper 1.0.0 has no license file"
    );
    let unnamed = project("", &[]);
    assert_eq!(
        refusal(unnamed.path()),
        "third-party-notices: helper 1.0.0 has no license file"
    );
}

#[test]
fn a_copyleft_crate_stops_the_script_unless_it_offers_another_license() {
    for license in ["GPL-3.0-only", "MIT AND (LGPL-2.1-or-later OR AGPL-3.0)"] {
        let copyleft = project(
            &format!("license = \"{license}\"\n"),
            &[("LICENSE", "Some text\n")],
        );
        assert_eq!(
            refusal(copyleft.path()),
            format!("third-party-notices: helper 1.0.0 is only available under {license}")
        );
    }
    let choice = project(
        "license = \"MIT OR GPL-3.0-only\"\n",
        &[("LICENSE-MIT", "Free\n"), ("LICENSE-GPL", "Copyleft\n")],
    );
    let text = notices(choice.path());
    assert!(text.contains("helper 1.0.0: LICENSE-MIT\n\nFree"), "{text}");
    assert!(!text.contains("Copyleft"), "{text}");
}

#[test]
fn license_files_are_found_anywhere_and_the_same_text_is_printed_once() {
    let dir = project(
        "license-file = \"docs/terms.txt\"\n",
        &[
            ("docs/terms.txt", "Terms\n"),
            ("Licence.md", "Free   words\r\n"),
            ("NOTICE", "Made by helper\n"),
            ("licenses/one.txt", "One\n"),
            ("vendor/zlib/COPYING", "Zlib\n"),
            ("src/license.rs", ""),
            ("tests/LICENSE", "Tests only\n"),
        ],
    );
    let text = notices(dir.path());
    for part in [
        "helper 1.0.0: Licence.md\nrasp-cli 1.0.0: data/LICENSE-words\n\nFree   words",
        "helper 1.0.0: NOTICE\n\nMade by helper",
        "helper 1.0.0: docs/terms.txt\n\nTerms",
        "helper 1.0.0: licenses/one.txt\n\nOne",
        "helper 1.0.0: vendor/zlib/COPYING\n\nZlib",
    ] {
        assert!(text.contains(&format!("{RULE}{part}{RULE}")), "{part}");
    }
    for absent in ["Tests only", "license.rs", "tester 1.0.0"] {
        assert!(!text.contains(absent), "{absent}");
    }
}

#[test]
fn the_notices_cover_every_crate_and_come_out_the_same_twice() {
    let text = notices(root());
    assert!(text == notices(root()), "two runs wrote different files");

    let mut parts = text.trim_end().split(RULE);
    let listed: BTreeSet<&str> = parts
        .next()
        .unwrap()
        .lines()
        .filter_map(|line| Some(line.split_once(" | ")?.0))
        .collect();
    let covered: BTreeSet<&str> = parts
        .flat_map(|part| part.split("\n\n").next().unwrap().lines())
        .filter_map(|line| Some(line.split_once(": ")?.0))
        .collect();
    assert!(listed.len() > 500, "{}", listed.len());
    assert_eq!(listed.difference(&covered).collect::<Vec<_>>(), [&""; 0]);

    let version = env!("CARGO_PKG_VERSION");
    for entry in fs::read_dir(root().join("crates")).unwrap() {
        let folder = entry.unwrap().path();
        let name = folder.file_name().unwrap().to_str().unwrap().to_owned();
        for file in fs::read_dir(&folder).unwrap() {
            let file = file.unwrap().file_name().into_string().unwrap();
            if file.starts_with("LICENSE") || file == "NOTICE" {
                let user = format!("\n{name} {version}: {file}\n");
                assert!(text.contains(&user), "{user}");
            }
        }
        assert!(
            covered.contains(format!("{name} {version}").as_str()),
            "{name}"
        );
    }
    for holder in [
        "Copyright 2009 The Go Authors.",
        "Copyright (c) The Rust Project Contributors",
        "Copyright (c) 2015 Andrew Gallant",
        "Copyright (c) 2022 Charles Marsh",
        "Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "Copyright (c) 2023-present Pig Fang",
        "Copyright 2022-2026 Lars Kappert",
        "Copyright (c) 2017-present The fd developers",
        "Copyright © 2005-2020 Rich Felker, et al.",
        "University of Cambridge",
        "Copyright Zoltan Herczeg",
        "Copyright notices for The Rust Standard Library",
        "---- LLVM Exceptions to the Apache 2.0 License ----",
        "Mozilla Public License Version 2.0",
    ] {
        assert!(text.contains(holder), "{holder}");
    }
}

#[test]
fn every_file_of_the_rustfmt_port_says_where_it_comes_from() {
    let source = root().join("crates/rasp-rustfmt/src");
    let mut files = 0;
    for entry in ignore::Walk::new(&source) {
        let entry = entry.unwrap();
        if entry.path().is_dir() {
            continue;
        }
        files += 1;
        let text = fs::read_to_string(entry.path())
            .unwrap()
            .replace("\r\n", "\n");
        let notice = text
            .strip_prefix("/*! ")
            .and_then(|text| text.split_once(" */\n\n"))
            .map_or("", |(notice, _)| notice);
        let is_named = notice == "Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`."
            || notice
                .strip_prefix("Ported from `")
                .and_then(|text| text.split_once(".rs` of rust-lang/rust 1.100.1, and changed.\n"))
                .is_some_and(|(origin, rest)| {
                    ["compiler/rustc_", "src/tools/rustfmt/src/"]
                        .iter()
                        .any(|folder| origin.starts_with(folder))
                        && rest
                            == "Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`."
                });
        assert!(
            is_named,
            "{} has to start with a notice like the files next to it",
            entry.path().display()
        );
    }
    assert!(files > 60, "{files}");
}

#[test]
fn the_tree_holds_one_license_of_musl_and_one_script() {
    let mut licenses = Vec::new();
    let mut scripts = Vec::new();
    for folder in ["crates", "data", "packaging", "scripts", "src"] {
        for entry in ignore::Walk::new(root().join(folder)) {
            let entry = entry.unwrap();
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let path = entry.path().strip_prefix(root()).unwrap();
            let path = path.to_str().unwrap().replace('\\', "/");
            if text.contains("2005-2020 Rich Felker") {
                licenses.push(path);
            } else if path.contains("third-party-notices") {
                scripts.push(path);
            }
        }
    }
    assert_eq!(licenses, ["data/LICENSE-musl"]);
    assert_eq!(scripts, ["scripts/third-party-notices.py"]);
}

#[test]
fn a_wheel_is_not_built_without_the_notices() {
    let dir = tempfile::tempdir().unwrap();
    let binaries = dir.path().join("bin");
    let target = binaries.join("x86_64-unknown-linux-musl");
    let wheels = dir.path().join("dist");
    write(&target.join("rasp"), "binary");
    let build = || {
        python(
            &root().join("scripts/build-wheels.py"),
            &[
                Path::new("v1.2.3"),
                &binaries,
                &wheels,
                Path::new("--only"),
                Path::new("x86_64-unknown-linux-musl/rasp"),
            ],
        )
    };
    let refused = build();
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains(NOTICES));
    assert_eq!(fs::read_dir(&wheels).unwrap().count(), 0);

    write(&target.join(NOTICES), "notices");
    let done = build();
    assert!(done.status.success());
    let wheel = String::from_utf8(done.stdout).unwrap();
    let listing = Command::new(PYTHON)
        .args(["-m", "zipfile", "-l", wheel.trim()])
        .output()
        .unwrap();
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    assert!(
        listing.contains("rasp_cli-1.2.3.dist-info/licenses/THIRD-PARTY-NOTICES.txt"),
        "{listing}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_release_archive_without_the_notices_is_not_packaged() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let gh = dir.path().join("bin/gh");
    write(
        &gh,
        &format!(
            "#!/bin/sh\nwhile [ \"$1\" != --dir ]; do shift; done\ncp {}/* \"$2\"\n",
            assets.display()
        ),
    );
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    write(&dir.path().join("stage/rasp"), "binary");
    write(&dir.path().join("stage").join(NOTICES), "from the archive");
    write(&dir.path().join("older.txt"), "from the variable");
    fs::create_dir_all(&assets).unwrap();

    let fetch = |out: &str, files: &str, older: bool| {
        let pack = format!(
            "tar -C ../stage -cJf rasp-x86_64-unknown-linux-musl.tar.xz {files} && sha256sum rasp-* > SHA256SUMS"
        );
        let packed = Command::new("sh")
            .args(["-c", &pack])
            .current_dir(&assets)
            .status()
            .unwrap();
        assert!(packed.success());
        let output = Command::new(root().join("scripts/fetch-binaries.sh"))
            .args(["v1.2.3", out])
            .current_dir(dir.path())
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    gh.parent().unwrap().display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env_remove("RASP_NOTICES")
            .envs(older.then(|| ("RASP_NOTICES", dir.path().join("older.txt"))))
            .output()
            .unwrap();
        let notices = dir
            .path()
            .join(out)
            .join("x86_64-unknown-linux-musl")
            .join(NOTICES);
        (
            output.status.success(),
            fs::read_to_string(notices).unwrap_or_default(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };

    let (packaged, _, errors) = fetch("without", "rasp", false);
    assert!(!packaged);
    assert_eq!(
        errors,
        "fetch-binaries: rasp-x86_64-unknown-linux-musl.tar.xz of v1.2.3 has no THIRD-PARTY-NOTICES.txt\n"
    );
    let both = format!("rasp {NOTICES}");
    assert_eq!(fetch("with", &both, true).1, "from the archive");
    assert_eq!(fetch("older", "rasp", true).1, "from the variable");
}
