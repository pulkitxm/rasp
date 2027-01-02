use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn answer(mut stream: TcpStream) {
    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
    let first = lines.next().and_then(Result::ok).unwrap_or_default();
    _ = lines
        .map_while(Result::ok)
        .take_while(|line| !line.is_empty())
        .count();
    let status = match first.split(' ').nth(1).unwrap_or_default() {
        "/ok" => "200 OK",
        "/busy" => "503 Service Unavailable\r\nRetry-After: 3600",
        "/closed" => "403 Forbidden",
        _ => "404 Not Found",
    };
    let rest = "Content-Length: 0\r\nConnection: close";
    drop(write!(stream, "HTTP/1.1 {status}\r\n{rest}\r\n\r\n"));
}

fn serve() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    drop(std::thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            _ = count.fetch_add(1, Ordering::SeqCst);
            drop(std::thread::spawn(move || answer(stream)));
        }
    }));
    (base, asked)
}

fn lint(root: &Path) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        _ = command.env_remove(name).env_remove(name.to_lowercase());
    }
    let output = command
        .args(["lint", "--online", "."])
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

fn project(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("README.md"), text).unwrap();
    dir
}

const NAMED: &str = "[lint.links]\nprivate_hosts = [\"127.0.0.1\"]\n";

#[test]
fn a_private_address_of_a_page_waits_for_private_hosts() {
    let (base, asked) = serve();
    let dir = project(&format!("# A\n\n[a]({base}/ok)\n\n[b]({base}/gone)\n"));
    let (code, text) = lint(dir.path());
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("2 links to 127.0.0.1, like the one at README.md:3, were not checked, because it is in a private network; name it in `private_hosts` under [lint.links] in rasp.toml to check it"),
        "{text}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    std::fs::write(dir.path().join("rasp.toml"), NAMED).unwrap();
    let (code, text) = lint(dir.path());
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("       5:1  error  Rejected status code: 404 Not Found")
            && text.contains("1 error and 0 warnings"),
        "{text}"
    );
}

#[test]
fn a_server_that_names_a_long_pause_gives_a_warning() {
    let (base, _) = serve();
    let dir = project(&format!("# A\n\n[a]({base}/busy)\n"));
    std::fs::write(dir.path().join("rasp.toml"), NAMED).unwrap();
    let (code, text) = lint(dir.path());
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("1 link to 127.0.0.1, like the one at README.md:3, was not checked, because the server asks for fewer requests; try again later"),
        "{text}"
    );
}

#[test]
fn a_page_that_turns_programs_away_gives_a_warning() {
    let (base, _) = serve();
    let dir = project(&format!("# A\n\n[a]({base}/closed)\n\n[b]({base}/gone)\n"));
    std::fs::write(dir.path().join("rasp.toml"), NAMED).unwrap();
    let (code, text) = lint(dir.path());
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("       5:1  error  Rejected status code: 404 Not Found")
            && text.contains("1 error and 0 warnings"),
        "{text}"
    );
    assert!(
        text.contains("1 link to 127.0.0.1, like the one at README.md:3, was not checked, because the server turns programs away"),
        "{text}"
    );
}

#[test]
fn a_run_that_asks_for_web_links_gets_them_beside_offline_of_lychee() {
    let (base, _asked) = serve();
    let dir = project(&format!("# A\n\n[a]({base}/gone)\n"));
    std::fs::write(dir.path().join("rasp.toml"), NAMED).unwrap();
    std::fs::write(dir.path().join("lychee.toml"), "offline = true\n").unwrap();
    let (code, text) = lint(dir.path());
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("links/broken"), "{text}");
}

fn run_lint(root: &Path) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        _ = command.env_remove(name).env_remove(name.to_lowercase());
    }
    let output = command
        .args(["run", "lint"])
        .current_dir(root)
        .env_remove("RASP_OFFLINE")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), text)
}

#[test]
fn a_lint_step_asks_the_web_again_when_rasp_toml_says_online() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let is_gone = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&is_gone);
    drop(std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            _ = lines
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .count();
            let status = if told.load(Ordering::SeqCst) {
                "404 Not Found"
            } else {
                "200 OK"
            };
            let rest = "Content-Length: 0\r\nConnection: close";
            drop(write!(stream, "HTTP/1.1 {status}\r\n{rest}\r\n\r\n"));
        }
    }));
    let dir = project(&format!("# A\n\n[a]({base}/page)\n"));
    let config =
        format!("{NAMED}online = true\nmax_retries = 0\n\n[tasks.lint]\nstep = \"lint\"\n");
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    std::fs::write(dir.path().join(".gitignore"), ".lycheecache\n").unwrap();
    let (code, text) = run_lint(dir.path());
    assert_eq!(code, Some(0), "{text}");
    std::fs::remove_file(dir.path().join(".lycheecache")).unwrap();
    is_gone.store(true, Ordering::SeqCst);
    let (code, text) = run_lint(dir.path());
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("404 Not Found"), "{text}");
}
