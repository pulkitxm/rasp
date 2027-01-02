#![cfg(unix)]

use std::fmt::Write as _;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use sha2::Digest as _;

#[path = "support/signals.rs"]
mod signals;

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
const SERVED_CURL: &str = r#"#!/bin/sh
before=""
for argument in "$@"; do
  shift
  case "$argument" in https://github.com/*) argument="$SERVER/${argument##*/}" ;; esac
  if [ "$before" = --speed-time ]; then argument=1; fi
  before="$argument"
  set -- "$@" "$argument"
done
PATH="$REAL_PATH"
exec curl "$@"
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

fn installer(dir: &Path, path: &str) -> Command {
    let temporary = dir.join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    let mut command = Command::new("/bin/sh");
    _ = command
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh"))
        .env_clear()
        .env("PATH", path)
        .env("HOME", dir.join("home"))
        .env("TMPDIR", &temporary)
        .env("SHELL", "/bin/sh")
        .env("RELEASE", dir.join("release"))
        .env("RASP_VERSION", "9.9.9");
    command
}

fn install(dir: &Path, path: &str) -> (Output, String) {
    let output = installer(dir, path).output().unwrap();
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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    NotFound,
    BusyOnce,
    Page,
    Empty,
    Cut,
    CutWithoutLength,
    Stalled,
    Silent,
}

fn answer(mut stream: TcpStream, folder: &Path, broken: &str, how: Answer, busy: &mut bool) {
    let mut request = String::new();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    while reader.read_line(&mut request).is_ok_and(|count| count > 2) {}
    let name = request.split([' ', '/']).nth(2).unwrap_or_default();
    let file = std::fs::read(folder.join(name)).unwrap_or_default();
    let how = (name == broken).then_some(how);
    let half = &file[..file.len().midpoint(0)];
    let (status, length, body): (_, _, &[u8]) = match how {
        Some(Answer::NotFound) => ("404 Not Found", Some(0), b""),
        Some(Answer::BusyOnce) if !*busy => {
            *busy = true;
            ("503 Service Unavailable", Some(0), b"")
        }
        Some(Answer::Page) => ("200 OK", None, b"<html>Sign in to this network</html>\n"),
        Some(Answer::Empty) => ("200 OK", Some(0), b""),
        Some(Answer::CutWithoutLength) => ("200 OK", None, half),
        Some(Answer::Cut | Answer::Stalled) => ("200 OK", Some(file.len()), half),
        Some(Answer::Silent) => ("", None, b""),
        _ => ("200 OK", Some(file.len()), &file),
    };
    if !status.is_empty() {
        let length = length.map_or(String::new(), |length| {
            format!("Content-Length: {length}\r\n")
        });
        let head = format!("HTTP/1.1 {status}\r\n{length}Connection: close\r\n\r\n");
        drop(stream.write_all(&[head.as_bytes(), body].concat()));
    }
    if matches!(how, Some(Answer::Stalled | Answer::Silent)) {
        drop(reader.read_line(&mut request));
    }
}

fn install_from_a_server(broken: &str, how: Answer) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    let (folder, broken) = (dir.path().join("release"), broken.to_owned());
    drop(std::thread::spawn(move || {
        let mut busy = false;
        for stream in listener.incoming() {
            answer(stream.unwrap(), &folder, &broken, how, &mut busy);
        }
    }));
    let old = dir.path().join("home/.rasp/bin/rasp");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    program(&old, "old");
    let log = dir.path().join("log");
    let mut child = installer(dir.path(), &path_with(dir.path(), "curl", SERVED_CURL))
        .env("SERVER", server)
        .env("REAL_PATH", std::env::var("PATH").unwrap())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(90) {
            child.kill().unwrap();
            panic!("{how:?} keeps install.sh waiting");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let text = std::fs::read_to_string(&log).unwrap();
    let kept = std::fs::read_to_string(&old).unwrap();
    assert_eq!(kept == "old", !status.success(), "{how:?}: {text}");
    assert_eq!(installed(dir.path()), ["rasp"], "{how:?}");
    let left = std::fs::read_dir(dir.path().join("tmp")).unwrap().count();
    assert_eq!(left, 0, "{how:?} left files in the temporary folder");
    (status.success(), text)
}

#[test]
fn a_broken_download_ends_with_its_reason_and_keeps_the_old_rasp() {
    let archive = asset();
    let missing = "rasp: could not download https://github.com/";
    let unlisted = "/SHA256SUMS has no checksum for ";
    let mismatch = "rasp: checksum mismatch for ";
    std::thread::scope(|scope| {
        for (how, for_sums, for_archive) in [
            (Answer::NotFound, missing, missing),
            (Answer::Page, unlisted, mismatch),
            (Answer::Empty, unlisted, mismatch),
            (Answer::Cut, missing, missing),
            (Answer::CutWithoutLength, unlisted, mismatch),
            (Answer::Stalled, missing, missing),
            (Answer::Silent, missing, missing),
        ] {
            for (file, reason) in [("SHA256SUMS", for_sums), (archive.as_str(), for_archive)] {
                drop(scope.spawn(move || {
                    let (success, text) = install_from_a_server(file, how);
                    assert!(!success, "{file} {how:?}: {text}");
                    assert!(text.contains(reason), "{file} {how:?}: {text}");
                }));
            }
        }
    });
}

#[test]
fn a_server_that_is_busy_once_is_asked_again() {
    for file in ["SHA256SUMS", &asset()] {
        let (success, text) = install_from_a_server(file, Answer::BusyOnce);
        assert!(success, "{file}: {text}");
    }
}

#[test]
fn an_install_that_is_stopped_leaves_no_file() {
    signals::are_heard();
    for (signal, code) in [("HUP", 129), ("INT", 130), ("TERM", 143)] {
        let dir = tempfile::tempdir().unwrap();
        let path = path_with(
            dir.path(),
            "curl",
            "#!/bin/sh\ncase \"$*\" in *--version*) exit ;; esac\n: >\"$HOME/asked\"\nexec sleep 60\n",
        );
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let mut child = installer(dir.path(), &path)
            .process_group(0)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while !home.join("asked").exists() {
            assert!(started.elapsed() < Duration::from_secs(60), "{signal}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let sent = Command::new("kill")
            .args([&format!("-{signal}"), "--", &format!("-{}", child.id())])
            .status()
            .unwrap();
        assert!(sent.success(), "{signal}");
        assert_eq!(child.wait().unwrap().code(), Some(code), "{signal}");
        let left = std::fs::read_dir(dir.path().join("tmp")).unwrap().count();
        assert_eq!(left, 0, "{signal}");
    }
}

#[test]
fn a_folder_that_cannot_be_written_is_named() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let path = path_with(dir.path(), "install", "#!/bin/sh\nexit 1\n");
    let (output, text) = install(dir.path(), &path);
    assert_eq!(output.status.code(), Some(1), "{text}");
    let bin = dir.path().join("home/.rasp/bin");
    let reason = format!(
        "could not write to {}, so nothing was installed",
        bin.display()
    );
    assert!(text.contains(&reason), "{text}");
    assert_eq!(installed(dir.path()), [""; 0]);
    std::fs::remove_dir_all(dir.path().join("home")).unwrap();
    std::fs::write(dir.path().join("home"), "a file").unwrap();
    let (output, text) = install(dir.path(), &path);
    assert_eq!(output.status.code(), Some(1), "{text}");
    let reason = format!(
        "could not create {}, so nothing was installed",
        bin.display()
    );
    assert!(text.contains(&reason), "{text}");
}

#[test]
fn a_script_that_arrives_in_part_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let path = path_with(dir.path(), "curl", CURL);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh");
    let script = std::fs::read_to_string(script).unwrap();
    let end = script.trim_end().len();
    let first = script.find('\n').unwrap() + 1;
    let lines = script.match_indices('\n').map(|(at, _)| at + 1);
    let cuts = lines.chain((first..end).step_by(97)).chain([end - 1]);
    for cut in cuts.filter(|cut| (first + 1..end).contains(cut)) {
        let mut child = Command::new("/bin/sh")
            .env_clear()
            .env("PATH", &path)
            .env("HOME", dir.path().join("home"))
            .env("RELEASE", dir.path().join("release"))
            .env("RASP_VERSION", "9.9.9")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        drop(stdin.write_all(&script.as_bytes()[..cut]));
        drop(stdin);
        assert!(!child.wait().unwrap().success(), "cut at byte {cut}");
        assert!(!dir.path().join("home").exists(), "cut at byte {cut}");
    }
}

fn old_rasp(dir: &Path, folder: &str, text: &str) -> String {
    let folder = dir.join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    program(&folder.join("rasp"), text);
    folder.display().to_string()
}

fn install_with(dir: &Path, folders: &[&str], settings: &[(&str, &str)]) -> String {
    let path = path_with(dir, "curl", CURL);
    let output = installer(dir, &format!("{}:{path}", folders.join(":")))
        .envs(settings.iter().copied())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).replace(dir.to_str().unwrap(), "DIR");
    assert!(output.status.success(), "{text}");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    let installed = "Installed rasp 9.9.9 to ~/.rasp/bin/rasp\n";
    text.split_once(installed).expect(&text).1.to_owned()
}

const OLD: &str = "#!/bin/sh\necho rasp 0.1.6\n";

#[test]
fn a_rasp_that_comes_first_on_path_is_named() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let new = dir.path().join("home/.rasp/bin").display().to_string();
    let old = old_rasp(dir.path(), "old", OLD);
    assert_eq!(
        install_with(dir.path(), &[&old, &new], &[]),
        "But rasp still starts DIR/old/rasp (rasp 0.1.6), which comes first on PATH\n\
         To start the new one, remove that one, or put ~/.rasp/bin before DIR/old on PATH\n"
    );
    for broken in ["#!/bin/sh\nexit 3\n", "#!/bin/sh\nkill -9 $$\n", ""] {
        drop(old_rasp(dir.path(), "old", broken));
        let text = install_with(dir.path(), &[&old, &new], &[]);
        let unknown = "But rasp still starts DIR/old/rasp (version unknown), ";
        assert!(text.starts_with(unknown), "{broken}: {text}");
    }
}

#[test]
fn a_rasp_that_starts_until_path_changes_is_named() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let old = old_rasp(dir.path(), "old", OLD);
    let now = "export PATH=\"$HOME/.rasp/bin:$PATH\"";
    assert_eq!(
        install_with(dir.path(), &[&old], &[("RASP_NO_MODIFY_PATH", "1")]),
        format!(
            "~/.rasp/bin is not on PATH; RASP_NO_MODIFY_PATH=1, so no startup file was changed\n\
             For now, rasp still starts DIR/old/rasp (rasp 0.1.6)\n\
             To use rasp, add it to PATH:  {now}\n"
        )
    );
    for how in [
        "Added ~/.rasp/bin to PATH",
        "~/.rasp/bin is already on PATH",
    ] {
        assert_eq!(
            install_with(dir.path(), &[&old], &[]),
            format!(
                "{how} in ~/.profile\n\
                 For now, rasp still starts DIR/old/rasp (rasp 0.1.6)\n\
                 If a new terminal starts it too, remove that one, or put ~/.rasp/bin before DIR/old on PATH\n\
                 To use rasp in this terminal, run:  {now}\n\
                 Then try:  rasp init\n"
            )
        );
    }
}

#[test]
fn the_program_that_installed_the_other_rasp_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let new = dir.path().join("home/.rasp/bin").display().to_string();
    for (folder, kept, command) in [
        (
            "brew/bin",
            "../Cellar/rasp/0.1.6/bin",
            "brew uninstall rasp",
        ),
        (
            "npm/bin",
            "../lib/node_modules/@pulkitxm/rasp/bin",
            "npm uninstall -g --prefix \"DIR/npm\" @pulkitxm/rasp",
        ),
    ] {
        let folder = dir.path().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        drop(old_rasp(&folder, kept, OLD));
        std::os::unix::fs::symlink(Path::new(kept).join("rasp"), folder.join("rasp")).unwrap();
        let text = install_with(dir.path(), &[folder.to_str().unwrap(), &new], &[]);
        let advice = format!("\nTo start the new one, remove that one:  {command}\n");
        assert!(text.ends_with(&advice), "{text}");
    }
    let cargo = old_rasp(dir.path(), "home/.cargo/bin", OLD);
    let text = install_with(dir.path(), &[&cargo, &new], &[]);
    assert!(text.contains("remove that one, or put"), "{text}");
    let list = "[v1]\n\"rasp-cli 0.1.6 (registry)\" = [\"rasp\"]\n";
    std::fs::write(dir.path().join("home/.cargo/.crates.toml"), list).unwrap();
    let text = install_with(dir.path(), &[&cargo, &new], &[]);
    let advice = "remove that one:  cargo uninstall rasp-cli\n";
    assert!(text.ends_with(advice), "{text}");
}

#[test]
fn a_rasp_that_is_the_new_one_or_comes_later_is_not_named() {
    let dir = tempfile::tempdir().unwrap();
    release(dir.path(), WORKS);
    let new = dir.path().join("home/.rasp/bin").display().to_string();
    let old = old_rasp(dir.path(), "old", OLD);
    let links = dir.path().join("links");
    std::fs::create_dir_all(&links).unwrap();
    std::os::unix::fs::symlink(Path::new(&new).join("rasp"), links.join("rasp")).unwrap();
    let links = links.to_str().unwrap();
    let not_a_program = dir.path().join("text");
    std::fs::create_dir_all(&not_a_program).unwrap();
    std::fs::write(not_a_program.join("rasp"), OLD).unwrap();
    let not_a_program = not_a_program.to_str().unwrap();
    for folders in [[new.as_str(), &old], [links, &new], [not_a_program, &new]] {
        let text = install_with(dir.path(), &folders, &[]);
        assert_eq!(text, "Then try:  rasp init\n");
    }
    let text = install_with(dir.path(), &[links, &old, &new], &[]);
    assert_eq!(text, "Then try:  rasp init\n");
    let text = install_with(dir.path(), &[&old, links, &new], &[]);
    assert!(text.contains("still starts DIR/old/rasp"), "{text}");
}
