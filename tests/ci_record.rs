use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const CONFIG: &str =
    "[tasks.unit]\nrun = \"git diff --quiet HEAD\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";

#[derive(Debug)]
struct State {
    statuses: Vec<(String, Value)>,
    unknown_answers: usize,
    is_closed: bool,
    is_renamed: bool,
    login: &'static str,
    kind: &'static str,
    merged_head: Option<String>,
    tokens: Vec<String>,
}

struct Shop {
    dir: tempfile::TempDir,
    port: u16,
    state: Arc<Mutex<State>>,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn shown(out: &Output) -> String {
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

fn request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut data = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let count = stream.read(&mut buffer).ok().filter(|count| *count > 0)?;
        data.extend_from_slice(&buffer[..count]);
        let all = text(&data);
        let Some((head, body)) = all.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .map_or(0, |(_, value)| value.trim().parse().unwrap());
        if body.len() >= length {
            return Some((head.to_owned(), body.to_owned()));
        }
    }
}

fn answer(state: &mut State, head: &str, body: &str) -> (u16, Value) {
    let mut words = head.split_whitespace();
    let (method, path) = (words.next().unwrap(), words.next().unwrap());
    let token = head
        .lines()
        .filter_map(|line| line.split_once(": "))
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        .map_or_else(String::new, |(_, value)| value.to_owned());
    state.tokens.push(token);
    if state.is_renamed {
        return (301, json!({ "message": "Moved Permanently" }));
    }
    if state.is_closed {
        return (500, json!({}));
    }
    let path = path.split('?').next().unwrap();
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        ("POST", ["repos", "acme", "shop", "statuses", sha]) => {
            if state.unknown_answers > 0 {
                state.unknown_answers -= 1;
                return (422, json!({ "message": "No commit found for SHA" }));
            }
            let mut status: Value = serde_json::from_str(body).unwrap();
            status["created_at"] = json!("2030-01-02T03:04:05Z");
            status["creator"] = json!({ "login": state.login, "type": state.kind });
            state
                .statuses
                .insert(0, ((*sha).to_owned(), status.clone()));
            (201, status)
        }
        ("GET", ["repos", "acme", "shop", "commits", sha, "statuses"]) => {
            let of_it = |(known, _): &&(String, Value)| known == sha;
            let found: Vec<&Value> = state
                .statuses
                .iter()
                .filter(of_it)
                .map(|(_, s)| s)
                .collect();
            (200, json!(found))
        }
        ("GET", ["repos", "acme", "shop", "commits", _, "pulls"]) => {
            let pulls = state.merged_head.iter().map(|sha| {
                json!({ "number": 1, "state": "closed", "merged_at": "2030-01-02T03:04:05Z", "head": { "sha": sha } })
            });
            (200, Value::Array(pulls.collect()))
        }
        _ => (404, json!({ "message": "Not Found" })),
    }
}

fn serve(state: Arc<Mutex<State>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let Some((head, body)) = request(&mut stream) else {
                continue;
            };
            let (code, value) = answer(&mut state.lock().unwrap(), &head, &body);
            let value = value.to_string();
            let response = format!(
                "HTTP/1.1 {code} X\r\nLocation: /moved\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{value}",
                value.len()
            );
            drop(stream.write_all(response.as_bytes()));
        }
    }));
    port
}

fn path_with_rasp() -> std::ffi::OsString {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let dirs = std::iter::once(bin.parent().unwrap().to_path_buf());
    let known = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(dirs.chain(std::env::split_paths(&known))).unwrap()
}

impl Shop {
    fn new(config: &str) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("ci record ")
            .tempdir()
            .unwrap();
        let state = Arc::new(Mutex::new(State {
            statuses: Vec::new(),
            unknown_answers: 0,
            is_closed: false,
            is_renamed: false,
            login: "robin",
            kind: "User",
            merged_head: None,
            tokens: Vec::new(),
        }));
        let port = serve(Arc::clone(&state));
        let shop = Self { dir, port, state };
        drop(shop.git(&["init", "-q", "-b", "main"]));
        for (name, value) in [
            ("user.email", "dev@example.com"),
            ("user.name", "dev"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            drop(shop.git(&["config", name, value]));
        }
        drop(shop.git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/shop.git",
        ]));
        shop.write("rasp.toml", config);
        shop.write("tea.txt", "warm\n");
        shop.commit("first");
        shop
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, path: &str, content: &str) {
        std::fs::write(self.root().join(path), content).unwrap();
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        _ = command
            .current_dir(self.root())
            .stdin(Stdio::null())
            .env("PATH", path_with_rasp())
            .env("NO_COLOR", "1")
            .env("GIT_CONFIG_GLOBAL", self.root().join("no-global-config"))
            .env("GITHUB_API_URL", format!("http://127.0.0.1:{}", self.port))
            .env("RASP_GITHUB_TOKEN", "secret-of-the-test");
        for name in [
            "GITHUB_ACTIONS",
            "GITHUB_TOKEN",
            "GH_TOKEN",
            "GITHUB_REPOSITORY",
            "GITHUB_SHA",
            "GITHUB_EVENT_PATH",
            "GITHUB_STEP_SUMMARY",
            "GITHUB_WORKSPACE",
            "RASP_CACHE_DIR",
            "RASP_SKIP_HOOKS",
            "RASP_STRICT",
        ] {
            _ = command.env_remove(name);
        }
        command
    }

    fn git(&self, args: &[&str]) -> String {
        let out = self.command("git").args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", shown(&out));
        text(&out.stdout).trim().to_owned()
    }

    fn commit(&self, message: &str) {
        drop(self.git(&["add", "-A"]));
        drop(self.git(&["commit", "-q", "--allow-empty", "-m", message]));
    }

    fn rasp(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.command(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .envs(env.iter().copied())
            .output()
            .unwrap()
    }

    fn records(&self, args: &[&str]) -> String {
        let out = self.rasp(args, &[]);
        assert!(out.status.success(), "rasp {args:?}: {}", shown(&out));
        assert!(!shown(&out).contains("secret-of-the-test"), "the token");
        shown(&out)
    }

    fn verify(&self, args: &[&str]) -> (bool, String) {
        let sha = self.git(&["rev-parse", "HEAD"]);
        let all: Vec<&str> = ["ci", "verify"].iter().chain(args).copied().collect();
        let out = self.rasp(
            &all,
            &[
                ("GITHUB_REPOSITORY", "acme/shop"),
                ("GITHUB_SHA", &sha),
                ("GITHUB_ACTIONS", "true"),
            ],
        );
        (out.status.success(), shown(&out))
    }

    fn states(&self) -> Vec<String> {
        let state = self.state.lock().unwrap();
        state
            .statuses
            .iter()
            .rev()
            .map(|(_, status)| status["state"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[test]
fn a_recorded_pass_counts_for_exactly_these_files() {
    let shop = Shop::new(CONFIG);
    let (found, why) = shop.verify(&[]);
    assert!(!found, "nothing yet: {why}");
    let said = shop.records(&["ci", "--record"]);
    assert!(said.contains("recorded this result for"), "{said}");
    let (found, how) = shop.verify(&["--same-os"]);
    assert!(found, "{how}");
    assert!(how.contains("robin"), "says whose machine: {how}");
    shop.commit("the same files");
    let sha = shop.git(&["rev-parse", "HEAD^"]);
    let (found, how) = shop.verify(&[]);
    assert!(!found, "another commit without a result: {how}");
    shop.state.lock().unwrap().merged_head = Some(sha);
    let (found, how) = shop.verify(&[]);
    assert!(found, "the pull request had the same files: {how}");
    shop.write("tea.txt", "cold\n");
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("differ from the commit"), "{why}");
    shop.commit("other files");
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("other files"), "{why}");
}

#[test]
fn a_result_from_someone_else_a_program_or_a_failing_run_is_refused() {
    let shop = Shop::new(CONFIG);
    drop(shop.records(&["ci", "--record"]));
    let (found, why) = shop.verify(&["--trusted", "kim,sam"]);
    assert!(!found && why.contains("not trusted"), "{why}");
    let (found, why) = shop.verify(&["--trusted", "kim,Robin"]);
    assert!(found, "{why}");
    {
        let mut state = shop.state.lock().unwrap();
        state.kind = "Bot";
        state.login = "helper[bot]";
    }
    drop(shop.records(&["ci", "--record"]));
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("not trusted"), "{why}");
    let (found, why) = shop.verify(&["--trusted", "helper[bot]"]);
    assert!(found, "{why}");
    shop.state.lock().unwrap().is_closed = true;
    let (found, why) = shop.verify(&["--trusted", "helper[bot]"]);
    assert!(!found && why.contains("no local result to use"), "{why}");
}

#[test]
fn only_a_whole_run_of_a_clean_commit_is_recorded() {
    let shop = Shop::new(&format!("[ci]\nrecord = true\n\n{CONFIG}"));
    shop.write("new.txt", "not in git\n");
    let said = shop.records(&["ci"]);
    assert!(
        said.contains("not recorded: some files differ from the commit"),
        "{said}"
    );
    shop.commit("all in");
    drop(shop.records(&["ci", "--job", "unit"]));
    drop(shop.records(&["ci", "--affected", "HEAD"]));
    let hosted = shop.rasp(&["ci"], &[("GITHUB_ACTIONS", "true")]);
    assert!(hosted.status.success(), "{}", shown(&hosted));
    drop(shop.git(&["update-index", "--assume-unchanged", "tea.txt"]));
    let said = shop.records(&["ci"]);
    assert!(said.contains("overlook changes"), "{said}");
    drop(shop.git(&["update-index", "--no-assume-unchanged", "tea.txt"]));
    let out = shop.rasp(&["ci"], &[("RASP_GITHUB_TOKEN", "")]);
    assert!(out.status.success(), "{}", shown(&out));
    assert!(
        shown(&out).contains("set RASP_GITHUB_TOKEN"),
        "{}",
        shown(&out)
    );
    assert!(shop.states().is_empty(), "{:?}", shop.states());
    drop(shop.records(&["ci"]));
    assert_eq!(shop.states(), ["success"], "the key alone is enough");
}

#[test]
fn a_pass_over_files_that_were_others_for_a_while_is_not_recorded() {
    for (run, path) in [
        ("echo cold > tea.txt; echo warm > tea.txt", "tea.txt"),
        ("echo 1 > new.txt; rm new.txt", "new.txt"),
        (
            "echo '#' >> rasp.toml; git checkout -q rasp.toml",
            "rasp.toml",
        ),
    ] {
        let shop = Shop::new(&format!(
            "[tasks.unit]\nrun = \"{run}\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n"
        ));
        let said = shop.records(&["ci", "--record"]);
        let why = format!("not recorded: {path} was not the same all through the run");
        let told =
            said.contains(&why) || !cfg!(target_os = "linux") && said.contains("not recorded");
        assert!(told, "{said}");
        assert!(!shop.verify(&[]).0);
    }
}

#[test]
fn a_file_that_was_not_checked_is_no_pass_to_record() {
    let shop = Shop::new("[pipelines.ci]\ntasks = [\"check\"]\n");
    std::fs::write(shop.root().join("menu.md"), b"b\0er\n").unwrap();
    shop.commit("a file with a NUL byte");
    drop(shop.records(&["ci"]));
    let strict = shop.rasp(&["ci", "--record"], &[]);
    assert_eq!(strict.status.code(), Some(1), "{}", shown(&strict));
    assert!(shown(&strict).contains("menu.md"), "{}", shown(&strict));
    assert!(!shop.states().contains(&"success".to_owned()));
    let allowed = shop.rasp(&["ci", "--record"], &[("RASP_STRICT", "false")]);
    assert!(allowed.status.success(), "{}", shown(&allowed));
    assert_eq!(shop.states().last().unwrap(), "success");
}

#[test]
fn a_later_failure_takes_the_result_back() {
    let config = "[ci]\nrecord = true\n\n[tasks.unit]\nrun = \"exit $LEVEL\"\npass_env = [\"LEVEL\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";
    let shop = Shop::new(config);
    let run = |level: &str| shop.rasp(&["ci"], &[("LEVEL", level)]);
    assert_eq!(run("1").status.code(), Some(1), "fails");
    assert!(shop.states().is_empty(), "a failure alone says nothing");
    assert_eq!(run("0").status.code(), Some(0), "passes");
    let out = run("1");
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    assert!(shown(&out).contains("took back"), "{}", shown(&out));
    assert_eq!(shop.states(), ["success", "failure"], "in order");
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("is a failure"), "{why}");
}

#[test]
fn a_failure_without_the_flag_takes_back_what_the_flag_recorded() {
    let config = "[tasks.unit]\nrun = \"exit $LEVEL\"\npass_env = [\"LEVEL\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";
    let shop = Shop::new(config);
    let recorded = shop.rasp(&["ci", "--record"], &[("LEVEL", "0")]);
    assert!(recorded.status.success(), "{}", shown(&recorded));
    let again = shop.rasp(&["ci"], &[("LEVEL", "0")]);
    assert!(again.status.success(), "{}", shown(&again));
    assert_eq!(shop.states(), ["success"], "a plain pass records nothing");
    let failed = shop.rasp(&["ci"], &[("LEVEL", "1")]);
    assert_eq!(failed.status.code(), Some(1), "{}", shown(&failed));
    assert_eq!(shop.states(), ["success", "failure"], "in order");
}

const LEVELS: &str = "[tasks.unit]\nrun = \"test ! -e litter || echo x > \\\"$LEVEL.snap\\\"; exit $LEVEL\"\npass_env = [\"LEVEL\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";

#[test]
fn a_failure_without_a_token_says_so_and_is_made_good_later() {
    let shop = Shop::new(LEVELS);
    let run = |level: &str, token: &str, args: &[&str]| {
        let out = shop.rasp(args, &[("LEVEL", level), ("RASP_GITHUB_TOKEN", token)]);
        shown(&out)
    };
    drop(run("0", "secret", &["ci", "--record"]));
    let said = run("1", "", &["ci"]);
    assert!(said.contains("could not take back"), "{said}");
    assert!(said.contains("set RASP_GITHUB_TOKEN"), "{said}");
    assert_eq!(shop.states(), ["success"], "not yet");
    let said = run("1", "secret", &["ci"]);
    assert!(said.contains("took back"), "{said}");
    assert_eq!(shop.states(), ["success", "failure"], "in order");
    let said = run("1", "secret", &["ci"]);
    assert!(!said.contains("take back"), "once is enough: {said}");
}

#[test]
fn a_failure_takes_back_the_result_of_every_commit_with_these_files() {
    let shop = Shop::new(LEVELS);
    let run = |level: &str, args: &[&str]| shop.rasp(args, &[("LEVEL", level)]);
    assert!(run("0", &["ci", "--record"]).status.success(), "first");
    shop.commit("the same files");
    let out = run("1", &["ci", "--job", "unit"]);
    assert!(shown(&out).contains("took back"), "{}", shown(&out));
    let first = shop.git(&["rev-parse", "HEAD^"]);
    shop.state.lock().unwrap().merged_head = Some(first);
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("is a failure"), "{why}");
    assert!(run("0", &["ci", "--record"]).status.success(), "second");
    drop(shop.git(&["checkout", "-q", "HEAD^"]));
    assert!(run("0", &["ci", "--record"]).status.success(), "again");
    assert!(shop.verify(&[]).0, "both pass now");
    drop(run("1", &["ci"]));
    drop(shop.git(&["checkout", "-q", "main"]));
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("is a failure"), "{why}");
}

#[test]
fn a_failure_of_other_files_leaves_a_result_alone() {
    let shop = Shop::new(LEVELS);
    let run = |level: &str, args: &[&str]| shop.rasp(args, &[("LEVEL", level)]);
    assert!(run("0", &["ci", "--record"]).status.success(), "first");
    shop.write("tea.txt", "cold\n");
    shop.commit("other files");
    drop(run("1", &["ci", "--record"]));
    assert_eq!(shop.states(), ["success"], "nothing to take back");
    drop(shop.git(&["checkout", "-q", "HEAD^"]));
    let (found, why) = shop.verify(&[]);
    assert!(found, "{why}");
}

#[test]
fn a_failing_run_that_leaves_a_file_still_takes_the_result_back() {
    let shop = Shop::new(LEVELS);
    shop.write("litter", "");
    shop.write(".gitignore", "0.snap\n");
    shop.commit("leaves files");
    let recorded = shop.rasp(&["ci", "--record"], &[("LEVEL", "0")]);
    assert_eq!(shop.states(), ["success"], "{}", shown(&recorded));
    let failed = shop.rasp(&["ci"], &[("LEVEL", "1")]);
    assert!(shop.root().join("1.snap").is_file(), "{}", shown(&failed));
    assert_eq!(shop.states(), ["success", "failure"], "in order");
}

#[test]
fn a_failure_of_the_same_files_outweighs_an_older_pass() {
    let shop = Shop::new(LEVELS);
    drop(shop.rasp(&["ci", "--record"], &[("LEVEL", "0")]));
    let first = shop.git(&["rev-parse", "HEAD"]);
    shop.commit("the same files");
    drop(shop.rasp(&["ci", "--record"], &[("LEVEL", "0")]));
    drop(shop.rasp(&["ci"], &[("LEVEL", "1")]));
    shop.state.lock().unwrap().merged_head = Some(first);
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("is a failure"), "{why}");
}

#[test]
fn a_failure_on_any_of_the_commits_counts() {
    let shop = Shop::new(LEVELS);
    drop(shop.rasp(&["ci", "--record"], &[("LEVEL", "0")]));
    drop(shop.rasp(&["ci"], &[("LEVEL", "1")]));
    let failed = shop.git(&["rev-parse", "HEAD"]);
    shop.commit("the same files");
    drop(shop.rasp(&["ci", "--record"], &[("LEVEL", "0")]));
    assert!(shop.verify(&[]).0, "on its own");
    shop.state.lock().unwrap().merged_head = Some(failed);
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("is a failure"), "{why}");
}

#[test]
fn a_failure_after_the_cache_is_gone_still_takes_the_result_back() {
    for (gone, args) in [(false, &["ci"][..]), (true, &["ci", "--record"])] {
        let shop = Shop::new(LEVELS);
        let cache = shop.root().join(".git/cache");
        let run = |level: &str, args: &[&str]| {
            let folder = cache.to_str().unwrap();
            shown(&shop.rasp(args, &[("LEVEL", level), ("RASP_CACHE_DIR", folder)]))
        };
        drop(run("0", &["ci", "--record"]));
        let cleaned = run("0", &["cache", "clean"]);
        assert!(!cleaned.contains("no cache"), "{cleaned}");
        if gone {
            std::fs::remove_dir_all(&cache).unwrap();
        }
        let said = run("1", args);
        assert_eq!(shop.states(), ["success", "failure"], "{args:?}: {said}");
    }
}

#[test]
fn a_description_rasp_did_not_write_is_refused() {
    let shop = Shop::new(CONFIG);
    drop(shop.records(&["ci", "--record"]));
    let mut state = shop.state.lock().unwrap();
    let status = &mut state.statuses[0].1;
    let written = status["description"].as_str().unwrap().to_owned();
    status["description"] = json!(format!("{written} x\n::error::hello"));
    drop(state);
    let (found, why) = shop.verify(&[]);
    assert!(!found && why.contains("not in the form"), "{why}");
    assert!(!why.contains("hello"), "{why}");
}

#[test]
fn a_renamed_repository_is_said_to_be_one() {
    let shop = Shop::new(CONFIG);
    shop.state.lock().unwrap().is_renamed = true;
    let said = shop.records(&["ci", "--record"]);
    assert!(said.contains("has another name on GitHub"), "{said}");
}

#[test]
fn a_failure_stops_the_result_that_still_waits_for_the_push() {
    let config = "[ci]\nrecord = true\n\n[tasks.unit]\nrun = \"exit $LEVEL\"\npass_env = [\"LEVEL\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";
    let shop = Shop::new(config);
    shop.state.lock().unwrap().unknown_answers = usize::MAX;
    let passed = shop.rasp(&["ci", "--push"], &[("LEVEL", "0")]);
    assert!(
        shown(&passed).contains("once the push is done"),
        "{}",
        shown(&passed)
    );
    let failed = shop.rasp(&["ci"], &[("LEVEL", "1")]);
    assert_eq!(failed.status.code(), Some(1), "{}", shown(&failed));
    shop.state.lock().unwrap().unknown_answers = 0;
    let log = shop.root().join(".rasp/cache/ci-record.log");
    let started = Instant::now();
    let said = || std::fs::read_to_string(&log).unwrap_or_default();
    while !said().contains("not recorded") && started.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(said().contains("a later run failed"), "{}", said());
    assert!(
        !shop.states().contains(&"success".to_owned()),
        "{:?}",
        shop.states()
    );
}

#[test]
fn a_push_is_recorded_once_github_has_the_commit() {
    let shop = Shop::new(&format!("[ci]\nrecord = true\n\n{CONFIG}"));
    drop(shop.git(&["init", "-q", "--bare", ".git/remote.git"]));
    drop(shop.git(&["config", "remote.origin.pushurl", ".git/remote.git"]));
    drop(shop.git(&["push", "-q", "-u", "origin", "main"]));
    shop.commit("next");
    let commit_is_missing = shop.rasp(&["ci"], &[]);
    assert!(commit_is_missing.status.success());
    shop.state.lock().unwrap().statuses.clear();
    shop.state.lock().unwrap().unknown_answers = 1;
    let said = shop.records(&["ci"]);
    assert!(said.contains("is not on GitHub yet"), "{said}");
    shop.state.lock().unwrap().unknown_answers = 1;
    let started = Instant::now();
    let said = shop.records(&["ci", "--push"]);
    assert!(said.contains("once the push is done"), "{said}");
    while shop.states().is_empty() && started.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        shop.states(),
        ["success"],
        "posted by the process left behind"
    );
    let (found, how) = shop.verify(&[]);
    assert!(found, "{how}");
}

fn action() -> serde_yaml_ng::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("action.yml");
    serde_yaml_ng::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_action_skips_only_the_pipeline_and_only_when_asked() {
    let action = action();
    assert_eq!(
        action["inputs"]["trust-local"]["default"].as_str(),
        Some("false")
    );
    let steps = action["runs"]["steps"].as_sequence().unwrap();
    let mut gated = 0;
    for step in steps {
        let name = step["name"].as_str().unwrap();
        let condition = step["if"].as_str().unwrap_or_default();
        let is_of_the_run = condition.contains("inputs.run != 'false'");
        let is_gated = condition.contains("steps.local.outputs.passed != 'true'");
        let needs_the_cache_step = condition.contains("steps.cache-dir.outputs.toolset != ''");
        assert_eq!(
            is_of_the_run,
            is_gated || needs_the_cache_step,
            "{name}: {condition}"
        );
        gated += usize::from(is_gated);
    }
    assert_eq!(gated, 7, "app, cache, token, run and save");
    let local = steps
        .iter()
        .find(|step| step["id"].as_str() == Some("local"))
        .unwrap();
    assert_eq!(
        local["if"].as_str(),
        Some("inputs.trust-local == 'true' || inputs.trust-local == 'same-os'")
    );
}

#[cfg(unix)]
#[test]
fn the_action_finds_the_result_and_says_so_in_the_summary() {
    let action = action();
    let steps = action["runs"]["steps"].as_sequence().unwrap();
    let local = steps
        .iter()
        .find(|step| step["id"].as_str() == Some("local"))
        .unwrap();
    let script = local["run"].as_str().unwrap();
    let shop = Shop::new(CONFIG);
    let sha = shop.git(&["rev-parse", "HEAD"]);
    let side = tempfile::tempdir().unwrap();
    let run_with = |trusted: &str, pipeline: &str, runs: &str, given: &str| {
        for file in ["output", "summary"] {
            std::fs::write(side.path().join(file), "").unwrap();
        }
        let out = shop
            .command("bash")
            .args(["-c", script])
            .env("GITHUB_REPOSITORY", "acme/shop")
            .env("GITHUB_SHA", &sha)
            .env("GITHUB_OUTPUT", side.path().join("output"))
            .env("GITHUB_STEP_SUMMARY", side.path().join("summary"))
            .env("RASP_TRUST", "same-os")
            .env("RASP_TRUSTED", trusted)
            .env("RASP_RUNS", runs)
            .env("RASP_ARGS", given)
            .env("RASP_PIPELINE", pipeline)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", shown(&out));
        let read = |file: &str| std::fs::read_to_string(side.path().join(file)).unwrap();
        (read("output"), read("summary"))
    };
    let run = |trusted: &str, pipeline: &str| run_with(trusted, pipeline, "true", "-j 2");
    assert_eq!(run("", "ci"), ("passed=false\n".to_owned(), String::new()));
    drop(shop.records(&["ci", "--record"]));
    let (output, summary) = run("", "ci");
    assert_eq!(output, "passed=true\n");
    assert!(summary.contains("Local CI result used"), "{summary}");
    assert_eq!(run("kim, robin", "ci").0, "passed=true\n");
    assert_eq!(run("kim", "ci").0, "passed=false\n");
    assert_eq!(run("kim\nrobin\n", "ci").0, "passed=true\n");
    assert_eq!(run("\n", "ci").0, "passed=false\n");
    assert_eq!(run("", "release").0, "passed=false\n");
    assert_eq!(run_with("", "release", "TRUE", "").0, "passed=false\n");
    let other = "--config other.toml";
    assert_eq!(run_with("", "ci", "true", other).0, "passed=false\n");
}
