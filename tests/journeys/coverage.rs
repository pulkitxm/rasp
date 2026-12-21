use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use serde_json::{Value, json};

use super::Journey;

#[derive(Debug, Clone)]
struct ApiCall {
    method: String,
    path: String,
    authorization: String,
    body: Value,
}

struct GitHubApi {
    http: Arc<tiny_http::Server>,
    calls: Arc<Mutex<Vec<ApiCall>>>,
    refuse: Arc<Mutex<bool>>,
    thread: Option<JoinHandle<()>>,
}

impl GitHubApi {
    fn start() -> Self {
        let http = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let calls: Arc<Mutex<Vec<ApiCall>>> = Arc::default();
        let refuse: Arc<Mutex<bool>> = Arc::default();
        let thread = {
            let (server, calls, refuse) =
                (Arc::clone(&http), Arc::clone(&calls), Arc::clone(&refuse));
            std::thread::spawn(move || {
                for mut request in server.incoming_requests() {
                    let mut text = String::new();
                    drop(request.as_reader().read_to_string(&mut text));
                    let authorization = request
                        .headers()
                        .iter()
                        .find(|header| header.field.equiv("Authorization"))
                        .map_or_else(String::new, |header| header.value.to_string());
                    calls.lock().unwrap().push(ApiCall {
                        method: request.method().to_string(),
                        path: request.url().to_owned(),
                        authorization,
                        body: serde_json::from_str(&text).unwrap_or(Value::Null),
                    });
                    let response = if *refuse.lock().unwrap() {
                        tiny_http::Response::from_string(
                            "{\"message\":\"Resource not accessible by integration\"}",
                        )
                        .with_status_code(403)
                    } else {
                        tiny_http::Response::from_string(
                            json!({"id": 7, "html_url": "https://github.com/acme/shop/runs/7"})
                                .to_string(),
                        )
                    };
                    drop(request.respond(response));
                }
            })
        };
        Self {
            http,
            calls,
            refuse,
            thread: Some(thread),
        }
    }

    fn url(&self) -> String {
        format!(
            "http://127.0.0.1:{}",
            self.http.server_addr().to_ip().unwrap().port()
        )
    }

    fn take(&self) -> Vec<ApiCall> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }

    fn refuse(&self) {
        *self.refuse.lock().unwrap() = true;
    }
}

impl Drop for GitHubApi {
    fn drop(&mut self) {
        self.http.unblock();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

fn dashed(lines: usize) -> String {
    (1..=lines).fold(String::new(), |mut text, line| {
        _ = writeln!(text, "Step {line} \u{2014} done.");
        text
    })
}

fn annotations(call: &ApiCall) -> Vec<&Value> {
    call.body["output"]["annotations"]
        .as_array()
        .map_or_else(Vec::new, |list| list.iter().collect())
}

#[test]
fn a_pull_request_gets_one_check_run_with_every_finding_annotated() {
    let repo = Journey::new(&[
        ("rasp.toml", "[rules]\nno-em-dash = \"error\"\n"),
        ("docs/guide.md", &dashed(60)),
        ("notes.md", "# Notes\n\nShip it \u{2014} today.\n"),
    ]);
    let api = GitHubApi::start();
    let workspace = repo.root.parent().unwrap();
    let event = workspace.join("event.json");
    std::fs::write(
        &event,
        json!({"pull_request": {"head": {"sha": "head0000"}}}).to_string(),
    )
    .unwrap();
    let url = api.url();
    let event = event.to_string_lossy().into_owned();
    let workspace = workspace.to_string_lossy().into_owned();
    let actions = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_REPOSITORY", "acme/shop"),
        ("GITHUB_SHA", "merge0000"),
        ("GITHUB_EVENT_PATH", event.as_str()),
        ("GITHUB_API_URL", url.as_str()),
        ("GITHUB_WORKSPACE", workspace.as_str()),
    ];

    let without_token = repo.rasp_with(&["check"], &actions, 1);
    assert!(api.take().is_empty(), "{without_token}");
    assert!(
        without_token.contains("::notice title=rasp::GitHub shows only 10 errors and 10 warnings per step as annotations; set GITHUB_TOKEN with checks: write to annotate all 61 findings in a check run"),
        "{without_token}"
    );
    assert!(
        without_token.contains(
            "::error file=notes.md,line=3,col=9,endLine=3,endColumn=10,title=rasp no-em-dash::"
        ),
        "{without_token}"
    );

    let mut with_token = actions.to_vec();
    with_token.extend([
        ("GITHUB_TOKEN", "workflow-token"),
        ("RASP_GITHUB_TOKEN", "app-token"),
        ("RASP_CHECK_NAME", "rasp / docs"),
    ]);
    let published = repo.rasp_with(&["check"], &with_token, 1);
    assert!(
        published.contains(
            "rasp: 61 annotations in the check run rasp / docs: https://github.com/acme/shop/runs/7"
        ),
        "{published}"
    );
    assert!(!published.contains("::error file="), "{published}");
    let calls = api.take();
    assert_eq!(
        calls
            .iter()
            .map(|call| format!("{} {}", call.method, call.path))
            .collect::<Vec<_>>(),
        [
            "POST /repos/acme/shop/check-runs",
            "PATCH /repos/acme/shop/check-runs/7"
        ],
        "{published}"
    );
    assert!(
        calls
            .iter()
            .all(|call| call.authorization == "Bearer app-token")
    );
    let created = &calls[0].body;
    assert_eq!(created["name"], "rasp / docs");
    assert_eq!(created["head_sha"], "head0000");
    assert_eq!(created["conclusion"], "failure");
    assert_eq!(created["output"]["title"], "61 errors, 0 warnings");
    assert_eq!(annotations(&calls[0]).len(), 50);
    assert_eq!(annotations(&calls[1]).len(), 11);
    let notes = annotations(&calls[1])
        .into_iter()
        .chain(annotations(&calls[0]))
        .find(|annotation| annotation["path"] == "repo/notes.md")
        .unwrap_or_else(|| panic!("{calls:#?}"));
    assert_eq!(notes["start_line"], 3);
    assert_eq!(notes["start_column"], 9);
    assert_eq!(notes["annotation_level"], "failure");
    assert_eq!(notes["title"], "rasp no-em-dash");

    api.refuse();
    let refused = repo.rasp_with(&["check"], &with_token, 1);
    assert!(
        refused.contains("::notice title=rasp::could not create the check run rasp / docs (HTTP 403), so the findings are annotated with workflow commands"),
        "{refused}"
    );
    assert!(
        refused.contains("::error file=notes.md,line=3,"),
        "{refused}"
    );
}

const RELEASE_TASKS: &str = r#"[tasks.stamp]
run = "printf '%s|%s|%s|%s\n' \"$RASP_TASK\" \"$RASP_TASK_ID\" \"$CHANNEL\" \"$(basename \"$PWD\")\" > stamp.txt"
cwd = "tools"
env = { CHANNEL = "beta" }
inputs = ["tools/VERSION"]
outputs = ["tools/stamp.txt"]
pass_env = ["RELEASE_TRAIN"]

[tasks.pack]
run = "printf '%s|%s|%s|%s\n' \"$RASP_PACKAGE\" \"$RASP_TASK_ID\" \"$(basename \"$RASP_PACKAGE_DIR\")\" \"$(basename \"$RASP_ROOT\")\" > packed.txt"
workspaces = true
cache = false

[pipelines.release]
tasks = ["stamp", "pack"]
"#;

#[test]
fn a_monorepo_release_pipeline_gives_each_task_its_env_dir_and_cache_rules() {
    let cache = tempfile::tempdir().unwrap();
    let mono = Journey::cached(
        &[
            (
                "package.json",
                "{\"name\":\"shop\",\"private\":true,\"workspaces\":[\"packages/*\"]}\n",
            ),
            (
                "packages/ui/package.json",
                "{\"name\":\"@shop/ui\",\"version\":\"1.0.0\"}\n",
            ),
            (
                "packages/core/package.json",
                "{\"name\":\"@shop/core\",\"version\":\"1.0.0\"}\n",
            ),
            ("tools/VERSION", "v1\n"),
            ("rasp.toml", RELEASE_TASKS),
        ],
        cache.path(),
    );
    let train_a = [("RELEASE_TRAIN", "a")];

    let first = mono.rasp_with(&["run", "release"], &train_a, 0);
    assert!(
        first.contains("✓ pipeline release: 3 passed (0 cached), 0 failed, 0 skipped"),
        "{first}"
    );
    assert_eq!(mono.read("tools/stamp.txt"), "stamp|stamp|beta|tools\n");
    assert_eq!(
        mono.read("packages/ui/packed.txt"),
        "@shop/ui|pack#@shop/ui|ui|repo\n"
    );
    assert_eq!(
        mono.read("packages/core/packed.txt"),
        "@shop/core|pack#@shop/core|core|repo\n"
    );

    let again = mono.rasp_with(&["run", "release"], &train_a, 0);
    assert!(again.contains("✓ stamp cached"), "{again}");
    assert!(
        again.contains("3 passed (1 cached)"),
        "cache = false must rerun pack in every package:\n{again}"
    );

    let new_train = mono.rasp_with(&["run", "release"], &[("RELEASE_TRAIN", "b")], 0);
    assert!(
        new_train.contains("3 passed (0 cached)"),
        "a pass_env variable that changed must rerun stamp:\n{new_train}"
    );

    mono.write(
        "rasp.toml",
        &format!(
            "{RELEASE_TASKS}\n[tasks.bad]\nrun = \"true\"\ncwd = \"tools\"\nworkspaces = true\n"
        ),
    );
    let refused = mono.rasp(&["run", "bad"], 2);
    assert!(
        refused.contains("rasp: task `bad` sets both `cwd` (tools) and `workspaces`; workspace tasks run in each package"),
        "{refused}"
    );
}

struct SignedIndex {
    http: Arc<tiny_http::Server>,
    thread: Option<JoinHandle<()>>,
}

impl SignedIndex {
    fn key() -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[9; 32]).unwrap()
    }

    fn start() -> Self {
        let index = json!({
            "schemaVersion": 1,
            "serial": 1,
            "issued": "2026-12-01T00:00:00Z",
            "expires": "2099-01-01T00:00:00Z",
            "packs": {},
        })
        .to_string();
        let envelope = json!({
            "keyId": "test",
            "algorithm": "ed25519",
            "signature": STANDARD.encode(Self::key().sign(index.as_bytes()).as_ref()),
            "index": index,
        })
        .to_string();
        let http = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let server = Arc::clone(&http);
        let thread = std::thread::spawn(move || {
            for request in server.incoming_requests() {
                drop(request.respond(tiny_http::Response::from_string(envelope.clone())));
            }
        });
        Self {
            http,
            thread: Some(thread),
        }
    }

    fn env(&self, home: &Path) -> Vec<(String, String)> {
        vec![
            (
                "RASP_DOCTOR_INDEX_URL".to_owned(),
                format!(
                    "http://127.0.0.1:{}/doctor/v1/index.json",
                    self.http.server_addr().to_ip().unwrap().port()
                ),
            ),
            (
                "RASP_DOCTOR_TEST_KEY".to_owned(),
                STANDARD.encode(Self::key().public_key().as_ref()),
            ),
            ("RASP_HOME".to_owned(), home.to_string_lossy().into_owned()),
        ]
    }
}

impl Drop for SignedIndex {
    fn drop(&mut self) {
        self.http.unblock();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

const TEAM_PACK: &str = r#"{"schemaVersion":1,"name":"acme/team","version":"1.0.0","minRasp":"0.1.0","custom":[{"id":"acme/no-legacy-api","pattern":"legacyFetch\\(","message":"Use the v2 client","level":"warn"},{"id":"acme/no-hardcoded-key","pattern":"API_KEY = \"","message":"Read keys from the environment","level":"error"}],"meta":{"acme/no-legacy-api":{"category":"architecture"},"acme/no-hardcoded-key":{"category":"security"}}}
"#;

fn legacy_calls(count: usize) -> String {
    (1..=count).fold(String::new(), |mut text, index| {
        _ = writeln!(
            text,
            "export const load{index} = () => legacyFetch(\"/v1/{index}\");"
        );
        text
    })
}

#[test]
fn ci_scores_one_package_of_a_monorepo_with_its_own_doctor_config() {
    let mono = Journey::new(&[
        ("web/package.json", "{\"name\":\"web\",\"private\":true}\n"),
        ("web/src/api.js", &legacy_calls(7)),
        (
            "web/src/config.js",
            "export const API_KEY = \"sk_live_123\";\n",
        ),
        ("web/packs/team.json", TEAM_PACK),
        (
            "web/rasp.toml",
            "[doctor]\npacks = [\"./packs/team.json\"]\nfail-on = \"warn\"\nmin-score = 90\n",
        ),
        (
            "api/src/handler.js",
            "export function handle(x) {\n  debugger;\n  return x;\n}\n",
        ),
    ]);
    let config = ["--config", "web/rasp.toml"];

    let scored = mono.rasp(&["doctor", config[0], config[1]], 1);
    assert!(
        scored.starts_with("rasp doctor  web  86/100 Good\n"),
        "{scored}"
    );
    assert!(
        scored.contains("gate failed: 8 findings at warn or worse; score 86 is below 90"),
        "[doctor] fail-on and min-score in rasp.toml gate the run without flags:\n{scored}"
    );
    assert!(!scored.contains("handler.js"), "{scored}");
    assert!(
        scored.contains("  2 more from acme/no-legacy-api (--verbose shows all)"),
        "{scored}"
    );
    assert_eq!(
        scored.matches("acme/no-legacy-api\n").count(),
        5,
        "{scored}"
    );

    let every = mono.rasp(&["doctor", config[0], config[1], "--verbose"], 1);
    assert_eq!(every.matches("acme/no-legacy-api\n").count(), 7, "{every}");
    assert!(!every.contains("more from"), "{every}");

    let security = mono.rasp(
        &["doctor", config[0], config[1], "--category", "security"],
        1,
    );
    assert!(
        security.starts_with("rasp doctor  web  86/100 Good\n")
            && security.contains("\nSecurity\n  src/config.js\n"),
        "{security}"
    );
    assert!(security.contains("acme/no-hardcoded-key"), "{security}");
    assert!(!security.contains("\nArchitecture\n"), "{security}");
    assert!(!security.contains("acme/no-legacy-api"), "{security}");

    let listed = mono.rasp(&["doctor", "packs", "list", config[0], config[1]], 0);
    assert!(
        listed.starts_with("acme/team  1.0.0  ./packs/team.json\nNo .rasp/doctor.lock yet; run rasp doctor update to pin these packs\n"),
        "{listed}"
    );

    let index = SignedIndex::start();
    let home = mono.root.parent().unwrap().join("home");
    let env = index.env(&home);
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let locked = mono.rasp_with(&["doctor", "update", config[0], config[1]], &env, 0);
    assert!(locked.contains("Wrote .rasp/doctor.lock"), "{locked}");
    let lock = mono.read("web/.rasp/doctor.lock");
    assert!(
        lock.contains("name = \"acme/team\"\nversion = \"1.0.0\"\nurl = \"./packs/team.json\"\n"),
        "{lock}"
    );
    assert!(lock.contains("signer = \"local\""), "{lock}");
    assert!(!mono.exists(".rasp/doctor.lock"), "{locked}");

    let ci = mono.rasp_with(
        &["doctor", config[0], config[1], "--format", "json"],
        &[("CI", "1")],
        1,
    );
    assert!(
        ci.contains("rasp doctor: gate failed: 8 findings at warn or worse; score 86 is below 90"),
        "{ci}"
    );
}
