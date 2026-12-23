use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use serde_json::Value;

const PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>x</title>\n</head>\n<body>\n<main><h1>x</h1></main>\n</body>\n</html>\n";

type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn serve(routes: BTreeMap<String, (u16, String)>) -> (String, Seen) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr().to_ip().unwrap());
    let seen = Seen::default();
    let log = Arc::clone(&seen);
    drop(std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let secret = request
                .headers()
                .iter()
                .find(|header| header.field.equiv("x-bypass"))
                .map(|header| header.value.to_string());
            log.lock().unwrap().push((request.url().to_owned(), secret));
            let (status, body) = routes
                .get(request.url())
                .cloned()
                .unwrap_or((404, String::new()));
            let kind = match request.url().rsplit_once('.') {
                Some((_, "js")) => "text/javascript",
                Some((_, "xml")) => "application/xml",
                _ => "text/html; charset=utf-8",
            };
            let header =
                |name: &str, value: &str| tiny_http::Header::from_bytes(name, value).unwrap();
            let response = if status == 302 {
                tiny_http::Response::from_string("").with_header(header("location", &body))
            } else {
                tiny_http::Response::from_string(body).with_header(header("content-type", kind))
            };
            drop(request.respond(response.with_status_code(status)));
        }
    }));
    (base, seen)
}

fn routes(list: &[(&str, u16, &str)]) -> BTreeMap<String, (u16, String)> {
    list.iter()
        .map(|(path, status, body)| ((*path).to_owned(), (*status, (*body).to_owned())))
        .collect()
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (path, content) in files {
        let full = dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }
    dir
}

fn audit(dir: &Path, args: &[&str]) -> (Output, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["audit", "web", "--format", "json"])
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("PREVIEW_SECRET", "hunter2-very-secret")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    (output, report)
}

fn index(base: &str, children: usize) -> String {
    let list: Vec<String> = (0..children)
        .map(|n| format!("<sitemap><loc>{base}/child-{n}.xml</loc></sitemap>"))
        .collect();
    format!("<sitemapindex>{}</sitemapindex>", list.concat())
}

#[test]
fn a_child_sitemap_that_answers_an_error_stops_the_run_and_is_named() {
    let pages = "<urlset><url><loc>https://prod.test/a/</loc></url></urlset>";
    let (base, _) = serve(routes(&[
        ("/sitemap.xml", 200, &index("https://prod.test", 2)),
        ("/child-0.xml", 200, pages),
        ("/child-1.xml", 500, "down"),
        ("/a/", 200, PAGE),
    ]));
    let dir = project(&[]);
    let (output, _) = audit(dir.path(), &["--static-only", "--sitemap", &base]);
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(
        said.contains("would be left out of the audit") && said.contains("child-1.xml"),
        "{said}"
    );
}

#[test]
fn dead_sitemaps_count_for_the_limit_of_files() {
    let (base, seen) = serve(routes(&[(
        "/sitemap.xml",
        200,
        &index("https://prod.test", 20_000),
    )]));
    let dir = project(&[]);
    let (output, _) = audit(dir.path(), &["--static-only", "--sitemap", &base]);
    assert_ne!(output.status.code(), Some(0));
    let asked = seen.lock().unwrap().len();
    assert!(asked < 1200, "{asked} requests");
}

#[test]
fn a_header_only_goes_to_the_audited_site_in_a_static_audit() {
    let (other, other_seen) = serve(routes(&[("/", 200, PAGE)]));
    let (base, seen) = serve(routes(&[
        ("/a/", 200, PAGE),
        ("/away/", 302, &other),
        ("/echo/", 302, "/login/?token=hunter2-very-secret"),
        ("/login/?token=hunter2-very-secret", 200, PAGE),
    ]));
    let args = [
        "--static-only",
        "--header-env",
        "x-bypass=PREVIEW_SECRET",
        "--page",
        "/a/",
        "--page",
        "/away/",
        "--page",
        "/echo/",
        &base,
    ];
    let dir = project(&[]);
    let (output, report) = audit(dir.path(), &args);
    assert_eq!(output.status.code(), Some(1), "{report}");
    assert_eq!(report["static_pages"], 1, "{report}");
    assert_eq!(report["failed"].as_array().unwrap().len(), 2, "{report}");
    assert!(
        report["failed"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("it ends on http://"),
        "{report}"
    );
    assert!(!text(&output.stdout).contains("hunter2"), "{report}");
    let own = seen.lock().unwrap().clone();
    assert!(
        own.iter()
            .all(|(_, secret)| secret.as_deref() == Some("hunter2-very-secret")),
        "{own:?}"
    );
    let others = other_seen.lock().unwrap().clone();
    assert!(
        others.iter().all(|(_, secret)| secret.is_none()),
        "{others:?}"
    );
    let allowed = project(&[(
        "rasp.toml",
        "[audit.web]\nallow-redirects = [\"/away/\", \"/echo/\"]\n",
    )]);
    let (output, report) = audit(allowed.path(), &args);
    assert_eq!(output.status.code(), Some(0), "{report}");
}

#[test]
fn a_page_that_only_refreshes_to_another_one_fails_a_static_audit() {
    let away = PAGE.replace(
        "<title>",
        "<meta http-equiv=\"refresh\" content=\"0;url=/new/\"><title>",
    );
    let again = away.replace("0;url=/new/", "5;url=/clock/");
    let session = away.replace("0;url=/new/", "1800;url=/new/");
    let (base, _) = serve(routes(&[
        ("/old/", 200, &away),
        ("/clock/", 200, &again),
        ("/session/", 200, &session),
        ("/new/", 200, PAGE),
    ]));
    let dir = project(&[]);
    let args = [
        "--static-only",
        "--page",
        "/old/",
        "--page",
        "/clock/",
        "--page",
        "/session/",
        &base,
    ];
    let (output, report) = audit(dir.path(), &args);
    assert_eq!(output.status.code(), Some(1), "{report}");
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    assert!(
        failed[0]["message"]
            .as_str()
            .unwrap()
            .starts_with("it ends on /new/"),
        "{report}"
    );
}

#[test]
fn a_header_value_that_a_sitemap_repeats_is_hidden() {
    let map = "<urlset><url><loc>/a/</loc></url><url><loc>http://[x/?t=hunter2-very-secret</loc></url></urlset>";
    let map = map.replace("/a/<", "/a/?k=hunter2-very-secret<");
    let (base, _) = serve(routes(&[
        ("/", 200, PAGE),
        ("/sitemap.xml", 200, &map),
        ("/a/?k=hunter2-very-secret", 404, ""),
    ]));
    let dir = project(&[]);
    let (output, report) = audit(
        dir.path(),
        &[
            "--static-only",
            "--sitemap",
            "--header-env",
            "x-bypass=PREVIEW_SECRET",
            &base,
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{report}");
    let shown = report["static"].to_string();
    assert!(
        shown.contains("sitemap-missing-page") && shown.contains("?t=***"),
        "{report}"
    );
    assert!(!text(&output.stdout).contains("hunter2"), "{report}");
    assert!(!text(&output.stderr).contains("hunter2"));
}

#[test]
fn a_bad_child_among_many_notes_is_named() {
    let odd: Vec<String> = (0..50)
        .map(|n| format!("<url><loc>ftp://odd.test/{n}</loc></url>"))
        .collect();
    let pages = format!(
        "<urlset><url><loc>https://prod.test/a/</loc></url>{}</urlset>",
        odd.concat()
    );
    let index = "<sitemapindex><sitemap><loc>/pages.xml</loc></sitemap><sitemap><loc>https://[broken</loc></sitemap></sitemapindex>";
    let (base, _) = serve(routes(&[
        ("/sitemap.xml", 200, index),
        ("/pages.xml", 200, &pages),
        ("/a/", 200, PAGE),
    ]));
    let dir = project(&[]);
    let (output, _) = audit(dir.path(), &["--static-only", "--sitemap", &base]);
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("[broken"), "{said}");
    assert!(!said.contains("odd.test"), "{said}");
}

#[test]
#[ignore = "needs Node.js and Chrome, and downloads Lighthouse; run with --ignored"]
fn chrome_sends_the_header_to_the_audited_site_and_to_no_other_server() {
    let (other, other_seen) = serve(routes(&[("/cdn.js", 200, "1"), ("/frame", 200, PAGE)]));
    let page = PAGE.replace(
        "</main>",
        &format!(
            "</main><script src=\"{other}/cdn.js\"></script><script src=\"/own.js\"></script><iframe title=\"f\" src=\"{other}/frame\"></iframe>"
        ),
    );
    let (base, seen) = serve(routes(&[("/", 200, &page), ("/own.js", 200, "1")]));
    let dir = project(&[]);
    let args = [
        "--no-static",
        "--runs",
        "1",
        "--header-env",
        "x-bypass=PREVIEW_SECRET",
        &base,
    ];
    let (output, report) = audit(dir.path(), &args);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(report["results"].as_array().unwrap().len(), 2, "{report}");
    let own = seen.lock().unwrap().clone();
    for path in ["/", "/own.js", "/robots.txt"] {
        let asked: Vec<_> = own.iter().filter(|(url, _)| url == path).collect();
        assert!(asked.len() >= 2, "{path}: {own:?}");
        assert!(
            asked
                .iter()
                .all(|(_, secret)| secret.as_deref() == Some("hunter2-very-secret")),
            "{path}: {own:?}"
        );
    }
    let others = other_seen.lock().unwrap().clone();
    assert!(
        others.iter().any(|(url, _)| url == "/cdn.js"),
        "the page loads from the second server: {others:?}"
    );
    assert!(
        others.iter().all(|(_, secret)| secret.is_none()),
        "the second server saw the header: {others:?}"
    );
    assert!(!text(&output.stdout).contains("hunter2"), "{report}");
}

#[test]
#[ignore = "needs Node.js and Chrome, and downloads Lighthouse; run with --ignored"]
fn a_page_that_a_script_leaves_late_does_not_pass_with_the_result_of_the_next_one() {
    let late = |delay: u32, to: &str| {
        PAGE.replace(
            "</main>",
            &format!(
                "<img src=\"/none.png\"></main><script>setTimeout(() => {{ location = \"{to}\"; }}, {delay})</script>"
            ),
        )
    };
    let (base, _) = serve(routes(&[
        ("/a/", 200, &late(900, "/next/")),
        ("/b/", 200, &late(1400, "/next/")),
        ("/c/", 200, &late(1600, "/next/")),
        ("/d/", 200, &late(200, "http://127.0.0.1:1/x")),
        ("/e/", 200, &late(1500, "http://127.0.0.1:1/x")),
        ("/f/", 200, &late(200, "about:blank")),
        ("/next/", 200, PAGE),
    ]));
    let dir = project(&[]);
    let (output, report) = audit(
        dir.path(),
        &[
            "--no-static",
            "--runs",
            "1",
            "--form-factor",
            "desktop",
            "--page",
            "/a/",
            "--page",
            "/b/",
            "--page",
            "/c/",
            "--page",
            "/d/",
            "--page",
            "/e/",
            "--page",
            "/f/",
            &base,
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    assert_eq!(report["failed"].as_array().unwrap().len(), 6, "{report}");
}

fn official(url: &str, version: &str) -> Value {
    use etcetera::BaseStrategy as _;
    let cache = etcetera::choose_base_strategy().unwrap().cache_dir();
    let managed = cache.join(format!("rasp/audit/lighthouse-{version}"));
    let program = managed.join("node_modules/lighthouse/cli/index.js");
    let output = Command::new("node")
        .arg(program)
        .args([url, "--preset=desktop", "--output=json", "--quiet"])
        .arg("--chrome-flags=--headless=new --no-sandbox")
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", text(&output.stderr)))
}

#[test]
#[ignore = "needs Node.js and Chrome, and downloads Lighthouse; run with --ignored"]
fn scores_and_problems_are_those_of_the_official_lighthouse() {
    const CHECKED: [&str; 3] = ["accessibility", "best-practices", "seo"];
    let poor = "<!doctype html><html><head><meta http-equiv=refresh content=900></head><body><img src=/none.png><a href=/x></a><p style=color:#ccc>pale</p><input><script>console.error('x'); undefined.x</script></body></html>";
    let white = "<style>body{color:#fff;background:#fff}</style></head>";
    let blank = PAGE.replace("</head>", white);
    let (base, _) = serve(routes(&[
        ("/good/", 200, PAGE),
        ("/poor/", 200, poor),
        ("/blank/", 200, &blank),
    ]));
    let dir = project(&[]);
    let args = [
        "--no-static",
        "--runs",
        "2",
        "--form-factor",
        "desktop",
        "--page",
        "/good/",
        "--page",
        "/poor/",
        "--page",
        "/blank/",
        &base,
    ];
    let (output, report) = audit(dir.path(), &args);
    assert_eq!(
        report["failed"],
        serde_json::json!([]),
        "{}",
        text(&output.stderr)
    );
    let label = report["lighthouse"].as_str().unwrap();
    let version = label.split(' ').nth(1).unwrap();
    for page in ["/good/", "/poor/", "/blank/"] {
        let theirs = official(&format!("{base}{page}"), version);
        let results = report["results"].as_array().unwrap();
        let ours = results.iter().find(|r| r["target"] == page).unwrap();
        for category in CHECKED {
            assert_eq!(
                ours["median"]["scores"][category].as_f64(),
                theirs["categories"][category]["score"].as_f64(),
                "{page} {category}"
            );
            let lost = theirs["categories"][category]["auditRefs"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|audit| audit["weight"].as_f64() > Some(0.0))
                .filter_map(|audit| audit["id"].as_str())
                .filter(|id| theirs["audits"][id]["score"].as_f64() < Some(1.0))
                .filter(|id| !theirs["audits"][id]["score"].is_null());
            for id in lost {
                let known = report["problems"].as_array().unwrap().iter().any(|found| {
                    found["audit"] == id
                        && found["pages"].as_array().unwrap().iter().any(|p| p == page)
                });
                assert!(known, "{page} {category}: {id} is not in the report");
            }
        }
    }
}
