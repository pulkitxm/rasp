use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[cfg(target_os = "linux")]
#[path = "support/signals.rs"]
mod signals;

type Asked = Arc<(Mutex<Vec<(String, usize)>>, Condvar)>;
type Handler = dyn Fn(&mut TcpStream, &str, usize, usize) + Send + Sync;

struct Mirror {
    url: String,
    asked: Asked,
}

impl Mirror {
    fn start(handler: impl Fn(&mut TcpStream, &str, usize, usize) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/tools/", listener.local_addr().unwrap());
        let asked = Asked::default();
        let handler: Arc<Handler> = Arc::new(handler);
        let log = Arc::clone(&asked);
        drop(std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (handler, log) = (Arc::clone(&handler), Arc::clone(&log));
                drop(std::thread::spawn(move || {
                    while let Some((path, from, to)) = request(&mut stream) {
                        log.0.lock().unwrap().push((path.clone(), from));
                        log.1.notify_all();
                        handler(&mut stream, &path, from, to);
                    }
                }));
            }
        }));
        Self { url, asked }
    }

    fn of(files: Vec<(&'static str, PathBuf)>) -> Self {
        let files: BTreeMap<&str, Vec<u8>> = files
            .into_iter()
            .map(|(name, path)| (name, std::fs::read(path).unwrap()))
            .collect();
        Self::start(move |stream, path, from, to| {
            match files.iter().find(|(name, _)| path.contains(*name)) {
                Some((_, bytes)) => send(stream, bytes, from, to),
                None => refuse(stream),
            }
        })
    }

    fn asked(&self) -> Vec<(String, usize)> {
        self.asked.0.lock().unwrap().clone()
    }
}

fn request(stream: &mut TcpStream) -> Option<(String, usize, usize)> {
    let mut seen = Vec::new();
    let mut byte = [0];
    while !seen.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        seen.push(byte[0]);
    }
    let text = String::from_utf8(seen).ok()?;
    let path = text.split(' ').nth(1)?.to_owned();
    let range = text
        .lines()
        .find_map(|line| line.strip_prefix("range: bytes="))?;
    let (from, to) = range.split_once('-')?;
    Some((path, from.parse().ok()?, to.parse().ok()?))
}

fn send(stream: &mut TcpStream, bytes: &[u8], from: usize, to: usize) {
    let to = to.min(bytes.len() - 1);
    let head = format!(
        "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\ncontent-range: bytes {from}-{to}/{}\r\n\r\n",
        to + 1 - from,
        bytes.len()
    );
    drop(stream.write_all(head.as_bytes()));
    drop(stream.write_all(&bytes[from..=to]));
}

fn refuse(stream: &mut TcpStream) {
    drop(stream.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n"));
}

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("a project");
        for (rel, text) in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self { dir }
    }

    fn command(&self, mirror: &Mirror, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(self.dir.path().join("a project"))
            .env("NO_COLOR", "1")
            .env("RASP_CACHE_DIR", self.dir.path().join("results"))
            .env("RASP_TOOLS_DIR", self.tools())
            .env("RASP_TOOLS_MIRROR", &mirror.url)
            .env("NO_PROXY", "127.0.0.1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in [
            "RASP_SHELLCHECK",
            "RASP_BUF",
            "RASP_CLANG_TIDY",
            "RASP_CHECKSTYLE",
            "RASP_MAGO",
            "RASP_OFFLINE",
            "GITHUB_ACTIONS",
        ] {
            _ = command.env_remove(name);
        }
        command
    }

    fn run(&self, mirror: &Mirror, args: &[&str]) -> Output {
        self.command(mirror, args).output().unwrap()
    }

    fn tools(&self) -> PathBuf {
        self.dir.path().join("tools")
    }
}

fn all(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

const CLASS: &str = "class A {\n  int Bad;\n}\n";

fn scripts(count: usize) -> Project {
    let names: Vec<String> = (0..count).map(|at| format!("run{at}.sh")).collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "echo hi\n"))
        .collect();
    Project::new(&files)
}

struct Checkstyle {
    jar: PathBuf,
    java: PathBuf,
}

impl Checkstyle {
    fn official() -> Option<Self> {
        official("RASP_PARITY_CHECKSTYLE")
            .zip(official("RASP_PARITY_JAVA"))
            .map(|(jar, java)| Self { jar, java })
    }

    fn mirror(&self) -> Mirror {
        Mirror::of(vec![("checkstyle", self.jar.clone())])
    }

    fn lint(&self, project: &Project, mirror: &Mirror) -> Command {
        let mut command = project.command(mirror, &["lint", "."]);
        _ = command.env("RASP_JAVA", &self.java);
        command
    }
}

fn classes(names: &[&str]) -> Project {
    let classes = names.iter().map(|name| (*name, CLASS));
    let files: Vec<(&str, &str)> = classes.chain([("checkstyle.xml", ONLY_OFFICIAL)]).collect();
    Project::new(&files)
}

fn official(name: &str) -> Option<PathBuf> {
    cfg!(all(target_os = "linux", target_arch = "x86_64"))
        .then(|| std::env::var_os(name).map(PathBuf::from))
        .flatten()
}

fn leftovers(tools: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(tools)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| Path::new(name).extension().is_none_or(|end| end != "lock"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_wrong_download_is_tried_once_for_all_files() {
    let project = scripts(200);
    let mirror = Mirror::start(|stream, _, from, to| send(stream, b"not a program", from, to));
    let output = project.run(&mirror, &["lint", "."]);
    let text = all(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("checksum mismatch for "), "{text}");
    let asked = mirror.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0]
            .0
            .starts_with("/tools/github.com/koalaman/shellcheck/"),
        "{asked:?}"
    );
    assert_eq!(leftovers(&project.tools()), Vec::<String>::new());
}

#[test]
fn the_tools_of_a_project_are_asked_for_together() {
    let project = Project::new(&[
        ("run.sh", "echo hi\n"),
        ("main.cpp", "int main() { return 0; }\n"),
        ("app.php", "<?php\n\necho 1;\n"),
    ]);
    let together = Arc::new((Mutex::new(0), Condvar::new()));
    let mirror = Mirror::start(move |stream, _, _, _| {
        let (count, changed) = &*together;
        *count.lock().unwrap() += 1;
        changed.notify_all();
        let all = *changed
            .wait_timeout_while(count.lock().unwrap(), Duration::from_secs(20), |count| {
                *count < 3
            })
            .unwrap()
            .0;
        if all < 3 {
            return;
        }
        refuse(stream);
    });
    let mut command = project.command(&mirror, &["lint", "."]);
    let output = command.env("RASP_LINT_JOBS", "1").output().unwrap();
    let text = all(&output);
    let asked = mirror.asked();
    for tool in ["shellcheck", "clang_tidy", "mago"] {
        let is_asked = asked.iter().any(|(path, _)| path.contains(tool));
        assert!(is_asked, "{tool}: {asked:?} {text}");
    }
    assert!(
        text.contains("404"),
        "the tools were not asked for together: {text}"
    );
    assert_eq!(asked.len(), 3, "{asked:?}");
}

#[test]
fn two_runs_at_once_download_a_tool_once() {
    let Some(checkstyle) = Checkstyle::official() else {
        return;
    };
    let project = classes(&["A.java", "B.java", "C.java"]);
    let mirror = checkstyle.mirror();
    let start = || checkstyle.lint(&project, &mirror).spawn().unwrap();
    for run in [start(), start(), start()] {
        let output = run.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{}", all(&output));
    }
    let asked = mirror.asked();
    let first = asked.iter().filter(|(_, from)| *from == 0).count();
    assert_eq!(first, 1, "{asked:?}");
    let kept = leftovers(&project.tools());
    assert!(
        kept.len() == 1 && kept[0].starts_with("checkstyle-"),
        "{kept:?}"
    );
}

#[test]
fn a_home_that_holds_tools_leaves_the_temporary_folder_empty() {
    let project = scripts(1);
    let mirror = Mirror::start(|stream, _, _, _| refuse(stream));
    let temporary = project.dir.path().join("tmp");
    let home = project.dir.path().join("home");
    std::fs::create_dir_all(&temporary).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let mut command = project.command(&mirror, &["lint", "."]);
    let output = command
        .env_remove("RASP_TOOLS_DIR")
        .env_remove("XDG_CACHE_HOME")
        .env("HOME", &home)
        .env("LOCALAPPDATA", &home)
        .env("TMPDIR", &temporary)
        .env("TMP", &temporary)
        .env("TEMP", &temporary)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", all(&output));
    assert_eq!(leftovers(&temporary), Vec::<String>::new());
}

const ONLY_OFFICIAL: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="JavadocMethod"><property name="violateExecutionOnNonTightHtml" value="true"/></module>
    <module name="MemberName"/>
  </module>
</module>
"#;

#[test]
fn a_killed_download_goes_on_where_it_stopped() {
    let Some(checkstyle) = Checkstyle::official() else {
        return;
    };
    let project = classes(&["A.java"]);
    let bytes = std::fs::read(&checkstyle.jar).unwrap();
    let blocks = bytes.len().div_ceil(4 << 20);
    let slow = Mirror::start(move |stream, _, from, to| {
        if from >= 8 << 20 {
            std::thread::sleep(Duration::from_secs(60));
        }
        send(stream, &bytes, from, to);
    });
    let mut run = checkstyle.lint(&project, &slow).spawn().unwrap();
    let saved = || {
        let progress = std::fs::read_dir(project.tools())
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|end| end == "blocks"));
        progress.map_or(0, |path| {
            std::fs::read_to_string(path).unwrap().lines().count()
        })
    };
    let started = std::time::Instant::now();
    while saved() < 3 && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(20));
    }
    run.kill().unwrap();
    assert!(!run.wait().unwrap().success());
    assert_eq!(saved(), 3, "one line for the file and one for every block");
    let mirror = checkstyle.mirror();
    let output = checkstyle.lint(&project, &mirror).output().unwrap();
    let text = all(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("checkstyle/MemberName"), "{text}");
    assert_eq!(mirror.asked().len(), blocks - 2, "{:?}", mirror.asked());
}

#[cfg(unix)]
#[test]
fn the_plugins_of_buf_run_without_a_usable_home() {
    use std::os::unix::fs::PermissionsExt as _;

    const BUF: &str = r#"#!/bin/sh
case "$BUF_CACHE_DIR" in
  "$TMPDIR"/*) mkdir -p "$BUF_CACHE_DIR/v3" || exit 1 ;;
  *) echo "the cache is in '$BUF_CACHE_DIR'" >&2; exit 1 ;;
esac
echo '{"path":"api/a.proto","start_line":4,"start_column":1,"end_line":4,"end_column":2,"type":"OWN_RULE","message":"from the plugin"}'
exit 100
"#;
    let project = Project::new(&[
        (
            "api/a.proto",
            "syntax = \"proto3\";\npackage api;\n\nmessage A {}\n",
        ),
        (
            "buf.yaml",
            "version: v2\nlint:\n  except:\n    - PACKAGE_VERSION_SUFFIX\nplugins:\n  - plugin: buf-plugin-own\n",
        ),
        ("home/.cache", "a file, not a folder"),
    ]);
    let mirror = Mirror::start(|stream, _, _, _| refuse(stream));
    let temporary = project.dir.path().join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    let buf = project.dir.path().join("buf");
    std::fs::write(&buf, BUF).unwrap();
    std::fs::set_permissions(&buf, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = project
        .command(&mirror, &["lint", "."])
        .env("RASP_BUF", &buf)
        .env("HOME", project.dir.path().join("a project/home"))
        .env("TMPDIR", &temporary)
        .env_remove("RASP_CACHE_DIR")
        .env_remove("XDG_CACHE_HOME")
        .env_remove("BUF_CACHE_DIR")
        .output()
        .unwrap();
    let text = all(&output);
    assert!(text.contains("buf/OWN_RULE"), "{text}");
    assert!(!text.contains("did not run"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_home_that_cannot_hold_tools_uses_the_temporary_folder() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(checkstyle) = Checkstyle::official() else {
        return;
    };
    let project = classes(&["A.java", "B.java"]);
    let mirror = checkstyle.mirror();
    let temporary = project.dir.path().join("tmp");
    let home = project.dir.path().join("home");
    std::fs::create_dir_all(&temporary).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".cache"), "a file, not a folder").unwrap();
    let run = || {
        checkstyle
            .lint(&project, &mirror)
            .env_remove("RASP_TOOLS_DIR")
            .env_remove("XDG_CACHE_HOME")
            .env("HOME", &home)
            .env("TMPDIR", &temporary)
            .output()
            .unwrap()
    };
    let output = run();
    let text = all(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert_eq!(text.matches("tools go to ").count(), 1, "{text}");
    let asked = mirror.asked().len();
    let again = run();
    assert_eq!(again.status.code(), Some(1), "{}", all(&again));
    assert!(!all(&again).contains("tools go to "), "{}", all(&again));
    assert_eq!(
        mirror.asked().len(),
        asked,
        "the second run downloaded again"
    );

    let spare = std::fs::read_dir(&temporary)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("rasp-tools-")
        })
        .unwrap();
    std::fs::set_permissions(&spare, std::fs::Permissions::from_mode(0o777)).unwrap();
    let refused = run();
    assert_eq!(refused.status.code(), Some(2), "{}", all(&refused));
    assert!(
        all(&refused).contains("set RASP_TOOLS_DIR to a writable directory"),
        "{}",
        all(&refused)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_tool_without_its_loader_is_named_and_fails_the_run() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = Project::new(&[
        ("Dockerfile", "FROM alpine:3.20\n"),
        ("run.sh", "echo hi\n"),
    ]);
    let mirror = Mirror::start(|stream, _, _, _| refuse(stream));
    let folder = project.tools().join("shellcheck-0.12.0");
    std::fs::create_dir_all(&folder).unwrap();
    let binary = folder.join("shellcheck");
    std::fs::write(&binary, "#!/no/such/loader\n").unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = project.run(&mirror, &["lint", "."]);
    let text = all(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.contains("this system does not have /no/such/loader"),
        "{text}"
    );
    assert!(text.contains("RASP_SHELLCHECK"), "{text}");
}

#[cfg(unix)]
#[test]
fn an_empty_tools_folder_variable_counts_as_unset() {
    let Some(checkstyle) = Checkstyle::official() else {
        return;
    };
    let project = classes(&["A.java"]);
    let mirror = checkstyle.mirror();
    let home = project.dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let output = checkstyle
        .lint(&project, &mirror)
        .env("RASP_TOOLS_DIR", "")
        .env("HOME", &home)
        .env_remove("XDG_CACHE_HOME")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", all(&output));
    let kept = leftovers(&home.join(".cache/rasp/tools"));
    assert!(
        kept.len() == 1 && kept[0].starts_with("checkstyle-"),
        "{kept:?}"
    );
}

#[test]
fn a_relative_tools_folder_works_for_files_in_subfolders() {
    let Some(checkstyle) = Checkstyle::official() else {
        return;
    };
    let project = classes(&["sub/A.java"]);
    let mirror = checkstyle.mirror();
    let output = checkstyle
        .lint(&project, &mirror)
        .env("RASP_TOOLS_DIR", "../tools")
        .output()
        .unwrap();
    let text = all(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(!text.contains("this system does not have"), "{text}");
}

#[cfg(target_os = "linux")]
#[test]
fn the_first_process_of_a_container_stops_during_a_download() {
    signals::are_heard();
    let alone = [
        "--user",
        "--map-root-user",
        "--pid",
        "--fork",
        "--kill-child",
    ];
    if !Command::new("unshare")
        .args(alone)
        .args(["pgrep", "--version"])
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
    {
        return;
    }
    let project = scripts(1);
    let mirror = Mirror::start(|_, _, _, _| std::thread::sleep(Duration::from_secs(60)));
    let rasp = project.command(&mirror, &["lint", "."]);
    let script = r#""$0" "$@" & for i in $(seq 100); do sleep 0.1; p=$(pgrep -x rasp -P $!) && break; done; sleep 1; kill -TERM $p; wait $!; echo ended $?"#;
    let mut inside = Command::new("bash");
    _ = inside
        .args(["-c", script, "unshare"])
        .args(alone)
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .args(rasp.get_args())
        .current_dir(rasp.get_current_dir().unwrap())
        .stderr(Stdio::null());
    for (name, value) in rasp.get_envs() {
        _ = match value {
            Some(value) => inside.env(name, value),
            None => inside.env_remove(name),
        };
    }
    let started = std::time::Instant::now();
    let output = inside.output().unwrap();
    assert!(all(&output).contains("ended 143"), "{}", all(&output));
    assert!(started.elapsed() < Duration::from_secs(20));
}
