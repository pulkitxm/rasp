#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn program(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(name))
        .find(|path| path.is_file())
}

fn chocolatey_step() -> String {
    let workflow = read(&root().join(".github/workflows/release.yml"));
    let workflow: serde_yaml_ng::Value = serde_yaml_ng::from_str(&workflow).unwrap();
    let step = &workflow["jobs"]["chocolatey"]["steps"][0];
    assert_eq!(step["shell"], "pwsh");
    format!(
        "$ErrorActionPreference = 'stop'\n{}\nif (Test-Path variable:LASTEXITCODE) {{ exit $LASTEXITCODE }}\n",
        step["run"].as_str().unwrap()
    )
}

const CHOCO: &str = r#"#!/bin/sh
echo "$1" >> "$STATE/calls"
case "$1" in
  pack) touch rasp.9.9.9.nupkg ;;
  push) echo "Response status code does not indicate success: $PUSH"; [ "$PUSH" = 201 ] ;;
esac
"#;

struct Pushed {
    output: Output,
    calls: String,
    summary: String,
}

fn chocolatey(shell: &Path, program_exit: &str, push: &str, key: &str) -> Pushed {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    program(&at("bin/choco"), CHOCO);
    program(
        &at("bin/gh"),
        "#!/bin/sh\ncp \"$STATE/rasp-chocolatey.zip\" .\n",
    );
    program(
        &at("installed/bin/rasp.exe"),
        &format!("#!/bin/sh\necho rasp 9.9.9\nexit {program_exit}\n"),
    );
    let archive = std::fs::File::create(at("rasp-chocolatey.zip")).unwrap();
    let mut archive = zip::ZipWriter::new(archive);
    archive
        .start_file("rasp.nuspec", zip::write::SimpleFileOptions::default())
        .unwrap();
    drop(archive.finish().unwrap());
    std::fs::write(at("step.ps1"), chocolatey_step()).unwrap();
    std::fs::create_dir_all(at("work")).unwrap();
    let path = format!("{}:{}", at("bin").display(), std::env::var("PATH").unwrap());
    let output = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(at("step.ps1"))
        .current_dir(at("work"))
        .env("PATH", path)
        .env("STATE", dir.path())
        .env("PUSH", push)
        .env("TAG", "v9.9.9")
        .env("GITHUB_REPOSITORY", "owner/rasp")
        .env("GITHUB_STEP_SUMMARY", at("summary"))
        .env("CHOCOLATEY_API_KEY", key)
        .env("ChocolateyInstall", at("installed"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    Pushed {
        output,
        calls: read(&at("calls")),
        summary: read(&at("summary")),
    }
}

#[test]
fn a_program_that_fails_is_not_pushed_to_chocolatey() {
    let Some(shell) = on_path("pwsh") else {
        return;
    };
    let pushed = chocolatey(&shell, "1", "201", "key");
    assert!(!pushed.output.status.success(), "{:?}", pushed.output);
    assert_eq!(pushed.calls, "pack\ninstall\n");
}

#[test]
fn a_push_that_chocolatey_refuses_fails_its_job() {
    let Some(shell) = on_path("pwsh") else {
        return;
    };
    for (push, passes) in [
        ("201", true),
        ("409 (A package already exists.)", true),
        ("409 (Conflict)", true),
        ("The remote server returned an error: (409) Conflict.", true),
        ("403 (The specified API key is invalid.)", false),
        ("503 (Service Unavailable)", false),
        ("503 (Service Unavailable), request 7f409c", false),
    ] {
        let pushed = chocolatey(&shell, "0", push, "key");
        assert_eq!(
            pushed.output.status.success(),
            passes,
            "{push}: {:?}",
            pushed.output
        );
        assert_eq!(pushed.calls, "pack\ninstall\npush\n");
        assert_eq!(pushed.summary.contains("pushed"), passes, "{push}");
    }
}

#[test]
fn a_release_that_chocolatey_was_not_given_fails_its_job() {
    let Some(shell) = on_path("pwsh") else {
        return;
    };
    let pushed = chocolatey(&shell, "0", "201", "");
    assert_eq!(pushed.output.status.code(), Some(1), "{:?}", pushed.output);
    assert_eq!(pushed.calls, "pack\ninstall\n");
    assert!(pushed.summary.contains("not pushed"), "{}", pushed.summary);
}

#[test]
fn scoop_looks_for_new_versions_in_the_repository() {
    let manifest = read(&root().join("packaging/scoop/rasp.json"));
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    let repository = "https://github.com/pulkitxm/rasp";
    let named = match manifest["checkver"].as_str() {
        Some("github") => &manifest["homepage"],
        _ => &manifest["checkver"]["github"],
    };
    assert_eq!(named, repository);
    let update = &manifest["autoupdate"]["architecture"]["64bit"]["url"];
    let current = &manifest["architecture"]["64bit"]["url"];
    assert_eq!(
        update.as_str().unwrap().replace("$version", "@VERSION@"),
        current.as_str().unwrap()
    );
}
