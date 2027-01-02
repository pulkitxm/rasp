use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha2::Digest as _;

const ASSET: &str = "rasp-x86_64-pc-windows-msvc.zip";
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
function Invoke-WebRequest {
  param([switch] $UseBasicParsing, [string] $Uri, [string] $OutFile, [int] $TimeoutSec, [int] $OperationTimeoutSeconds)
  if ($TimeoutSec -ne 60 -or $OperationTimeoutSeconds -ne 60) { throw 'no limit for a download that stands still' }
  $asked = Join-Path $env:TEST_FOLDER 'asked'
  Add-Content -Path $asked -Value $Uri
  if (@(Get-Content $asked).Count -le [int] $env:TEST_BUSY) { throw 'the server is busy' }
  Copy-Item (Join-Path $env:TEST_FOLDER ($Uri -split '/')[-1]) $OutFile
}
if (Test-Path /bin/chmod) {
  function Expand-Archive {
    param([switch] $Force, [string] $Path, [string] $DestinationPath)
    Microsoft.PowerShell.Archive\Expand-Archive -Force -Path $Path -DestinationPath $DestinationPath
    chmod 755 (Join-Path $DestinationPath 'rasp.exe')
  }
}
try {
  Invoke-Expression (Get-Content -Raw $env:TEST_INSTALLER)
} catch {
  Write-Host "$_"
  exit 1
}
Write-Host "path=$env:Path"
"#;

fn shell() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["pwsh.exe", "powershell.exe"]
    } else {
        &["pwsh"]
    };
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    names
        .iter()
        .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
        .find(|path| path.is_file())
}

fn working_program() -> Vec<u8> {
    if cfg!(windows) {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        std::fs::read(system.join("System32/curl.exe")).unwrap()
    } else {
        b"#!/bin/sh\necho rasp 9.9.9\n".to_vec()
    }
}

fn release(folder: &Path, program: &[u8]) {
    let mut archive = zip::ZipWriter::new(std::fs::File::create(folder.join(ASSET)).unwrap());
    archive
        .start_file("rasp.exe", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive.write_all(program).unwrap();
    drop(archive.finish().unwrap());
    let sum = sha2::Sha256::digest(std::fs::read(folder.join(ASSET)).unwrap());
    let sum = sum.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    });
    std::fs::write(folder.join("SHA256SUMS"), format!("{sum}  {ASSET}\n")).unwrap();
}

fn installer(shell: &Path, dir: &Path) -> Command {
    std::fs::write(dir.join("test.ps1"), SCRIPT).unwrap();
    let temporary = dir.join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    let mut command = Command::new(shell);
    _ = command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(dir.join("test.ps1"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("TEST_FOLDER", dir)
        .env(
            "TEST_INSTALLER",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("install.ps1"),
        )
        .env("TMPDIR", &temporary)
        .env("TEMP", &temporary)
        .env("TMP", &temporary)
        .env("PROCESSOR_ARCHITECTURE", "AMD64")
        .env("RASP_INSTALL_DIR", dir.join("bin"))
        .env("RASP_NO_MODIFY_PATH", "1");
    command
}

fn words(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn install(shell: &Path, version: &str, keep_path: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), &working_program());
    let target = dir.path().join("bin");
    let output = installer(shell, dir.path())
        .env("RASP_VERSION", version)
        .env("RASP_NO_MODIFY_PATH", keep_path)
        .output()
        .unwrap();
    let text = words(&output);
    assert!(output.status.success(), "{text}");
    assert!(target.join("rasp.exe").is_file(), "{text}");
    let asked = std::fs::read_to_string(dir.path().join("asked")).unwrap();
    let shown = target.display().to_string();
    (asked, text.replace(&shown, "BIN"))
}

#[cfg(windows)]
#[test]
fn windows_has_powershell() {
    assert!(shell().is_some());
}

fn asked_for(folder: &str) -> String {
    let base = format!("https://github.com/pulkitxm/rasp/releases/{folder}");
    format!("{base}/{ASSET}\n{base}/SHA256SUMS\n")
}

#[test]
fn takes_a_version_with_and_without_a_v() {
    let Some(shell) = shell() else {
        return;
    };
    for (version, folder) in [
        ("0.1.6", "download/v0.1.6"),
        ("v0.1.6", "download/v0.1.6"),
        ("", "latest/download"),
    ] {
        let (asked, text) = install(&shell, version, "1");
        assert_eq!(
            asked.replace("\r\n", "\n"),
            asked_for(folder),
            "{version}: {text}"
        );
    }
}

#[test]
fn leaves_the_path_alone_when_told_to() {
    let Some(shell) = shell() else {
        return;
    };
    for value in ["1", "true", "yes"] {
        let (_, text) = install(&shell, "", value);
        assert!(
            text.contains(&format!(
                "RASP_NO_MODIFY_PATH={value}, so it was not changed"
            )),
            "{text}"
        );
        assert!(!text.contains("Added BIN"), "{text}");
        let path = text.lines().find(|line| line.starts_with("path=")).unwrap();
        assert!(!path.contains("BIN"), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn a_value_that_means_no_still_adds_the_folder() {
    let Some(shell) = shell() else {
        return;
    };
    for value in ["", "0", "false", "No", "off"] {
        let (_, text) = install(&shell, "", value);
        assert!(
            text.contains("Added BIN to your user PATH."),
            "{value}: {text}"
        );
    }
}

fn failed_install(mut command: Command, dir: &Path) -> String {
    let old = dir.join("bin/rasp.exe");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, "old").unwrap();
    let output = command.output().unwrap();
    let text = words(&output);
    assert!(!output.status.success(), "{text}");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "old", "{text}");
    for folder in ["bin", "tmp"] {
        let left: Vec<String> = std::fs::read_dir(dir.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.contains("rasp") && name != "rasp.exe")
            .collect();
        assert!(left.is_empty(), "{folder} has {left:?}");
    }
    text
}

#[test]
fn a_server_that_is_busy_is_asked_three_times() {
    let Some(shell) = shell() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), &working_program());
    let mut command = installer(&shell, dir.path());
    _ = command.env("TEST_BUSY", "3");
    let text = failed_install(command, dir.path());
    assert!(text.contains("rasp: could not download"), "{text}");
    assert!(text.contains("the server is busy"), "{text}");
    std::fs::remove_file(dir.path().join("asked")).unwrap();
    let output = installer(&shell, dir.path())
        .env("TEST_BUSY", "2")
        .output()
        .unwrap();
    let text = words(&output);
    assert!(output.status.success(), "{text}");
    let new = std::fs::read(dir.path().join("bin/rasp.exe")).unwrap();
    assert_ne!(new, b"old", "{text}");
}

#[test]
fn a_broken_file_ends_with_its_reason_and_keeps_the_old_rasp() {
    let Some(shell) = shell() else {
        return;
    };
    let page = b"<html>Sign in to this network</html>\n".as_slice();
    for (file, content, reason) in [
        ("SHA256SUMS", page, "has no checksum for"),
        ("SHA256SUMS", b"", "has no checksum for"),
        (ASSET, page, "checksum mismatch for"),
        (ASSET, b"", "checksum mismatch for"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        release(dir.path(), &working_program());
        std::fs::write(dir.path().join(file), content).unwrap();
        let text = failed_install(installer(&shell, dir.path()), dir.path());
        assert!(text.contains(reason), "{file}: {text}");
    }
}

#[test]
fn a_release_that_does_not_run_replaces_nothing() {
    let Some(shell) = shell() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), b"a program");
    let text = failed_install(installer(&shell, dir.path()), dir.path());
    assert!(
        text.contains("the downloaded rasp does not run in"),
        "{text}"
    );
    assert!(text.contains("so nothing was installed"), "{text}");
}
