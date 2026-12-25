#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const JAVA: &str = r#"#!/bin/sh
case "$*" in
*-version*) exit 0 ;;
*pmd.xml*)
  for file in "$@"; do
    case "$file" in *Lost*.java) echo "[ERROR] No such file $file" >&2 ;; esac
  done
  printf '{"files":[],"processingErrors":[],"configurationErrors":[]}' ;;
*)
  for file in "$@"; do
    case "$file" in *Lost*.java) ;; *.java) echo "<file name=\"$file\">" ;; esac
  done
  echo "</checkstyle>" ;;
esac
"#;

const OWN_RULES: [(&str, &str); 2] = [
    (
        "checkstyle.xml",
        "<module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"org.example.OwnCheck\"/></module></module>\n",
    ),
    (
        "pmd.xml",
        "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>Own</description><rule name=\"Own\" language=\"java\" message=\"Own\" class=\"net.sourceforge.pmd.lang.rule.xpath.XPathRule\"><properties><property name=\"xpath\"><value>//ForStatement</value></property></properties></rule></ruleset>\n",
    ),
];

fn closed(rules: &[(&str, &str)], prepare: impl Fn(&Path)) -> Vec<Vec<String>> {
    ["checkstyle", "pmd"]
        .map(|engine| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".git")).unwrap();
            std::fs::write(
                dir.path().join("rasp.toml"),
                format!("[lint.java]\nengine = \"{engine}\"\n"),
            )
            .unwrap();
            std::fs::write(dir.path().join("Good.java"), "class Good {}\n").unwrap();
            for (name, text) in rules {
                std::fs::write(dir.path().join(name), text).unwrap();
            }
            prepare(dir.path());
            let tools = tempfile::tempdir().unwrap();
            let java = tools.path().join("java");
            std::fs::write(&java, JAVA).unwrap();
            std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["lint", "--output-format", "json", "."])
                .current_dir(dir.path())
                .env("RASP_JAVA", &java)
                .env("RASP_CHECKSTYLE", &java)
                .env("RASP_PMD", &java)
                .env("RASP_CACHE_DIR", tools.path().join("cache"))
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let report: serde_json::Value =
                serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
                    panic!("{error}: {}", String::from_utf8_lossy(&output.stderr))
                });
            let failed: Vec<String> = report["failed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|failure| failure["message"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(
                report["summary"]["complete"],
                failed.is_empty(),
                "{engine}: {report}"
            );
            failed
        })
        .to_vec()
}

#[test]
fn files_that_can_be_opened_fail_nothing() {
    let failed = closed(&OWN_RULES, |root| {
        std::fs::write(root.join("Other.java"), "class O {}\n").unwrap()
    });
    assert!(failed.iter().all(Vec::is_empty), "{failed:?}");
}

#[test]
fn a_java_file_that_the_tool_passes_over_is_named() {
    let failed = closed(&OWN_RULES, |root| {
        std::fs::write(root.join("Lost\u{e9}.java"), "class L {}\n").unwrap()
    });
    let want = [
        ["checkstyle could not lint Lost\u{e9}.java: checkstyle did not open it"],
        ["pmd could not lint Lost\u{e9}.java: PMD did not find it"],
    ];
    assert_eq!(failed, want);
}

#[test]
fn a_java_file_that_cannot_be_opened_is_named() {
    let probe = tempfile::NamedTempFile::new().unwrap();
    std::fs::set_permissions(probe.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(probe.path()).is_ok() {
        return;
    }
    let locked = |root: &Path| {
        let path = root.join("Locked.java");
        std::fs::write(&path, "class Locked {}\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    };
    for failed in [closed(&[], locked), closed(&OWN_RULES, locked)].concat() {
        assert_eq!(failed.len(), 1, "{failed:?}");
        let want = "cannot read Locked.java: permission denied";
        assert!(failed[0].starts_with(want), "{failed:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_java_file_whose_folder_the_tool_cannot_take_is_named() {
    use std::os::unix::ffi::OsStrExt as _;

    let folder = std::ffi::OsStr::from_bytes(b"n\xff");
    let odd = |root: &Path| {
        std::fs::create_dir_all(root.join(folder)).unwrap();
        std::fs::write(root.join(folder).join("N.java"), "class N {}\n").unwrap();
    };
    let want = ["checkstyle", "pmd"].map(|tool| {
        [format!(
            "{tool} could not lint n\u{fffd}/N.java: its path is not valid UTF-8"
        )]
    });
    assert_eq!(closed(&OWN_RULES, odd), want);
    assert_eq!(closed(&[], odd), want);
}
