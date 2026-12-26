#![cfg(unix)]

use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

use sha2::Digest as _;

const CURL: &str = r#"#!/bin/sh
output=/dev/null
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --retry-connrefused)
      echo "curl: option --retry-connrefused: is unknown" >&2
      exit 2
      ;;
    -o) output="$2"; shift ;;
    https://*) url="$1" ;;
  esac
  shift
done
if [ -n "$url" ]; then cp "$RELEASE/${url##*/}" "$output"; fi
"#;
const WORKS: &str = "#!/bin/sh\necho rasp 9.9.9\n";

fn asset() -> String {
    let system = if cfg!(target_os = "macos") {
        "apple-darwin"
    } else {
        "unknown-linux-musl"
    };
    format!("rasp-{}-{system}.tar.xz", std::env::consts::ARCH)
}

fn program(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn path_with(dir: &Path, name: &str, text: &str) -> String {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    program(&bin.join("curl"), CURL);
    program(&bin.join(name), text);
    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap())
}

fn release(dir: &Path, rasp: &str) {
    let folder = dir.join("release");
    std::fs::create_dir_all(&folder).unwrap();
    program(&folder.join("rasp"), rasp);
    let packed = Command::new("tar")
        .arg("-cJf")
        .arg(folder.join(asset()))
        .arg("-C")
        .args([&folder, Path::new("rasp")])
        .status()
        .unwrap();
    assert!(packed.success());
    let sum = sha2::Sha256::digest(std::fs::read(folder.join(asset())).unwrap());
    let sum = sum.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    });
    std::fs::write(folder.join("SHA256SUMS"), format!("{sum}  {}\n", asset())).unwrap();
}

fn install(dir: &Path, path: &str) -> (Output, String) {
    let temporary = dir.join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    let output = Command::new("/bin/sh")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh"))
        .env_clear()
        .env("PATH", path)
        .env("HOME", dir.join("home"))
        .env("TMPDIR", &temporary)
        .env("SHELL", "/bin/sh")
        .env("RELEASE", dir.join("release"))
        .env("RASP_VERSION", "9.9.9")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, text)
}

fn installed(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("home/.rasp/bin"))
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_curl_that_does_not_know_every_option_still_installs() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let (output, text) = install(dir.path(), &path_with(dir.path(), "curl", CURL));
    assert!(output.status.success(), "{text}");
    assert!(text.contains("Installed rasp 9.9.9"), "{text}");
    assert_eq!(installed(dir.path()), ["rasp"]);
}

#[test]
fn a_missing_program_is_named_before_anything_is_written() {
    for missing in ["curl", "tar"] {
        let dir = tempfile::tempdir().unwrap();
        release(dir.path(), WORKS);
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for other in ["curl", "tar"].iter().filter(|name| **name != missing) {
            program(&bin.join(other), "#!/bin/sh\n");
        }
        let (output, text) = install(dir.path(), bin.to_str().unwrap());
        assert_eq!(output.status.code(), Some(1), "{text}");
        assert_eq!(text, format!("rasp: install {missing} first\n"));
        assert!(!dir.path().join("home").exists());
    }
}

#[test]
fn an_archive_that_tar_cannot_read_is_explained() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let path = path_with(dir.path(), "tar", "#!/bin/sh\nexit 2\n");
    let (output, text) = install(dir.path(), &path);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("could not unpack"), "{text}");
    assert!(text.contains("install xz"), "{text}");
    assert!(!dir.path().join("home").exists());
}

#[test]
fn a_release_that_does_not_run_replaces_nothing() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), "#!/bin/sh\nexit 1\n");
    let old = dir.path().join("home/.rasp/bin/rasp");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    program(&old, WORKS);
    let (output, text) = install(dir.path(), &path_with(dir.path(), "curl", CURL));
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("does not run"), "{text}");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), WORKS);
    assert_eq!(installed(dir.path()), ["rasp"]);
}
