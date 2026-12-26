use std::path::Path;
use std::process::{Command, Output};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const BASE64: &str = "MIIFkgYJKoZIhvcNAQcCoIIFgzCCBX8CAQExDzANBglghkgBZQMEAgEFADB5Bgor";
const FIXES: &[&[&str]] = &[
    &["check", "--fix"],
    &["spell", "--fix"],
    &["fmt"],
    &["lint", "--fix"],
];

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

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn misspelled() -> String {
    ["recie", "ve"].concat()
}

fn stays(files: &[(&str, String)]) {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let named: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
    for fix in FIXES {
        for paths in [&[][..], &named] {
            let dir = project(&files);
            let output = rasp(dir.path(), &[fix, paths].concat());
            for (name, before) in &files {
                assert_eq!(
                    read(dir.path(), name),
                    *before,
                    "{fix:?} {name}\n{}",
                    said(&output)
                );
            }
        }
    }
}

fn changes(name: &str, text: &str) {
    let dir = project(&[(name, text)]);
    for fix in FIXES {
        drop(rasp(dir.path(), fix));
    }
    assert_ne!(read(dir.path(), name), text, "{name}");
}

#[test]
fn encrypted_messages_stay_as_they_are() {
    let word = misspelled();
    let armour = |kind: &str| {
        format!("-----BEGIN {kind}-----\n\n{BASE64}\n{word}  \n-----END {kind}-----  \n\n\n")
    };
    stays(&[
        ("a/one.txt", armour("AGE ENCRYPTED FILE")),
        ("a/two.yaml", armour("AGE ENCRYPTED FILE")),
        ("a/three.txt", format!("\u{feff}{}", armour("PGP MESSAGE"))),
        ("a/four.md", armour("PGP MESSAGE")),
        ("a/five.json", armour("PGP MESSAGE").replace('\n', "\r\n")),
        (
            "a/six.txt",
            format!("age-encryption.org/v1\n-> X25519 {word}  \n\n\n"),
        ),
        ("a/seven.age", format!("{word}  \n")),
        ("a/eight.pgp", format!("{word}  \n")),
    ]);
    changes("a/plain.txt", &format!("{word}  \n\n\n"));
}

#[test]
fn a_pointer_of_git_lfs_stays_as_it_is() {
    let pointer = |end: &str| {
        format!(
            "version https://git-lfs.github.com/spec/v1{end}oid sha256:{HEX}{end}size 12345  {end}{end}{end}"
        )
    };
    stays(&[
        ("a.json", pointer("\n")),
        ("a.yaml", pointer("\n")),
        ("a.csv", pointer("\r\n")),
        ("a.js", pointer("\n")),
        ("a.py", pointer("\n")),
        ("a.md", pointer("\n")),
        ("a b/model.txt", pointer("\n")),
    ]);
}

#[test]
fn lockfiles_stay_as_they_are() {
    let word = misspelled();
    let yaml = format!("{word}:   1  \n\n\n");
    let json = format!("{{\"{word}\":   1}}  \n\n\n");
    let toml = format!("{word}   = 1  \n\n\n");
    let names = [
        ("package-lock.json", &json),
        ("npm-shrinkwrap.json", &json),
        ("yarn.lock", &yaml),
        ("pnpm-lock.yaml", &yaml),
        ("bun.lock", &json),
        ("deno.lock", &json),
        ("Cargo.lock", &toml),
        ("poetry.lock", &toml),
        ("uv.lock", &toml),
        ("pdm.lock", &toml),
        ("Pipfile.lock", &json),
        ("pixi.lock", &yaml),
        ("conda-lock.yml", &yaml),
        ("composer.lock", &json),
        ("Gemfile.lock", &yaml),
        ("Podfile.lock", &yaml),
        ("Package.resolved", &json),
        ("pubspec.lock", &yaml),
        ("mix.lock", &yaml),
        ("flake.lock", &json),
        ("go.sum", &yaml),
        ("packages.lock.json", &json),
        ("gradle.lockfile", &yaml),
        ("Chart.lock", &yaml),
        ("MODULE.bazel.lock", &json),
        (".terraform.lock.hcl", &toml),
        ("pylock.toml", &toml),
        ("sub folder/Cargo.lock", &toml),
    ];
    let files: Vec<(&str, String)> = names
        .iter()
        .map(|(name, text)| (*name, (*text).clone()))
        .collect();
    stays(&files);
    changes("lock.yaml", &yaml);
    changes("lock.json", &json);
}

#[test]
fn signed_documents_stay_as_they_are() {
    let word = misspelled();
    let saml = format!(
        "<a><b  c='{word}'/><ds:Signature xmlns:ds=\"http://www.w3.org/2000/09/xmldsig#\"><ds:SignatureValue>{BASE64}</ds:SignatureValue></ds:Signature></a>  \n\n\n"
    );
    let tuf = format!(
        "{{\"signatures\":[{{\"keyid\":\"{HEX}\",\"sig\":\"{HEX}\"}}],\"signed\":{{\"_type\":\"{word}\",   \"version\":1}}}}  "
    );
    let clear = format!(
        "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA512\n\n{word}  \n-----BEGIN PGP SIGNATURE-----\n\n{BASE64}\n-----END PGP SIGNATURE-----\n\n\n"
    );
    stays(&[
        ("metadata.xml", saml.clone()),
        ("sso/response.html", saml.clone()),
        ("license.svg", saml.replace('\n', "\r\n")),
        ("root.json", tuf.clone()),
        ("repo dir/1.targets.json", tuf.clone()),
        ("InRelease", clear.clone()),
        ("security.txt", clear),
    ]);
    changes("plain.xml", &saml.replace("SignatureValue", "Other"));
    changes("plain.json", &tuf.replace("keyid", "id"));
}

#[test]
fn a_signed_script_of_powershell_stays_as_it_is() {
    let word = misspelled();
    let script = |end: &str| {
        [
            &format!("Write-Host '{word}'   "),
            "if($a){Get-Item  b}",
            "",
            "# SIG # Begin signature block",
            &format!("# {BASE64}"),
            "# SIG # End signature block",
            "",
            "",
            "",
        ]
        .join(end)
    };
    stays(&[
        ("a.ps1", script("\r\n")),
        ("b.psm1", script("\n")),
        ("c.psd1", format!("\u{feff}{}", script("\r\n"))),
        ("sub folder/d.ps1", script("\r\n")),
    ]);
    changes(
        "a.ps1",
        &script("\r\n").replace("Begin signature block", "Begin"),
    );
}

#[test]
fn a_category_can_be_fixed_when_the_config_says_so() {
    let word = misspelled();
    let page = format!("# Licence\n\nWe {word} the mail from all of the users.\n");
    let blanks = "All of the terms of the licence.  \n".to_owned();
    let json = "{\"a\":   1}".to_owned();
    let generated = format!("// Code generated by x. DO NOT EDIT.\n// {word}  \n");
    for (category, name, before) in [
        (
            "migrations",
            "db/migrations/0001_a.sql",
            &format!("select 1; -- {word}  \n"),
        ),
        ("snapshots", "tests/snapshots/a.json", &json),
        ("fixtures", "pkg/testdata/a.md", &page),
        ("generated", "a.go", &generated),
        ("licences", "LICENSE.md", &page),
        ("licences", "LICENSE", &blanks),
        ("licences", "COPYING", &blanks),
        ("licences", "LICENSE-MIT", &blanks),
    ] {
        let config = format!("[fix]\ninclude = [\"{category}\"]\n");
        let cache = tempfile::tempdir().unwrap();
        let dir = project(&[(name, before)]);
        let run = |fix: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(fix)
                .current_dir(dir.path())
                .env("RASP_CACHE_DIR", cache.path())
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap()
        };
        for fix in FIXES.iter().take(3).chain(FIXES.iter().take(3)) {
            drop(run(fix));
        }
        assert_eq!(read(dir.path(), name), *before, "{category}");
        std::fs::write(dir.path().join("rasp.toml"), &config).unwrap();
        for fix in FIXES.iter().take(3) {
            drop(run(fix));
        }
        assert_ne!(read(dir.path(), name), *before, "{category}");
        for other in [
            "migrations",
            "snapshots",
            "fixtures",
            "generated",
            "licences",
        ] {
            if other == category {
                continue;
            }
            std::fs::write(dir.path().join(name), before).unwrap();
            std::fs::write(
                dir.path().join("rasp.toml"),
                format!("[fix]\ninclude = [\"{other}\"]\n"),
            )
            .unwrap();
            for fix in FIXES.iter().take(3) {
                drop(run(fix));
            }
            assert_eq!(read(dir.path(), name), *before, "{category} {other}");
        }
    }
}

#[test]
fn a_category_that_may_be_fixed_is_still_kept_for_a_better_reason() {
    let word = misspelled();
    let before = format!("select 1; -- {word}  \n");
    let sums = format!("{HEX}  0001_a.sql\n");
    let config = "[fix]\ninclude = [\"migrations\", \"snapshots\", \"fixtures\", \"generated\", \"licences\"]\n";
    let dir = project(&[
        ("rasp.toml", config),
        ("db/migrations/0001_a.sql", &before),
        ("db/migrations/atlas.sum", &sums),
        ("tests/snapshots/a.key", &before),
    ]);
    for fix in FIXES {
        drop(rasp(dir.path(), fix));
    }
    assert_eq!(read(dir.path(), "db/migrations/0001_a.sql"), before);
    assert_eq!(read(dir.path(), "tests/snapshots/a.key"), before);
}

#[test]
fn an_unknown_category_is_an_error_that_names_the_known_ones() {
    let dir = project(&[("rasp.toml", "[fix]\ninclude = [\"lockfiles\"]\n")]);
    let output = rasp(dir.path(), &["check"]);
    assert_eq!(output.status.code(), Some(2));
    for known in [
        "migrations",
        "snapshots",
        "fixtures",
        "generated",
        "licences",
    ] {
        assert!(said(&output).contains(known), "{}", said(&output));
    }
}
