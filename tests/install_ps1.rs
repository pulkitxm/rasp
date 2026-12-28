use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::Digest as _;

const ASSET: &str = "rasp-x86_64-pc-windows-msvc.zip";
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
function Invoke-WebRequest {
  param([switch] $UseBasicParsing, [string] $Uri, [string] $OutFile)
  Add-Content -Path (Join-Path $env:TEST_FOLDER 'asked') -Value $Uri
  Copy-Item (Join-Path $env:TEST_FOLDER ($Uri -split '/')[-1]) $OutFile
}
Invoke-Expression (Get-Content -Raw $env:TEST_INSTALLER)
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

fn release(folder: &Path) {
    let mut archive = zip::ZipWriter::new(std::fs::File::create(folder.join(ASSET)).unwrap());
    archive
        .start_file("rasp.exe", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive.write_all(b"a program").unwrap();
    drop(archive.finish().unwrap());
    let sum = sha2::Sha256::digest(std::fs::read(folder.join(ASSET)).unwrap());
    let sum = sum.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    });
    std::fs::write(folder.join("SHA256SUMS"), format!("{sum}  {ASSET}\n")).unwrap();
}

fn install(shell: &Path, version: &str, keep_path: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path());
    std::fs::write(dir.path().join("test.ps1"), SCRIPT).unwrap();
    let target = dir.path().join("bin");
    let output = Command::new(shell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(dir.path().join("test.ps1"))
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("TEST_FOLDER", dir.path())
        .env(
            "TEST_INSTALLER",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("install.ps1"),
        )
        .env("PROCESSOR_ARCHITECTURE", "AMD64")
        .env("RASP_INSTALL_DIR", &target)
        .env("RASP_VERSION", version)
        .env("RASP_NO_MODIFY_PATH", keep_path)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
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
