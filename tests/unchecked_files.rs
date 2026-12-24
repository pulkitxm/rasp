#[path = "support/reference.rs"]
mod reference;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use reference::official;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn without_tools(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_RUBOCOP")
        .env_remove("RASP_DART")
        .env_remove("RASP_GO")
        .env_remove("RASP_SWIFT_FORMAT")
        .env("PATH", dir)
        .output()
        .unwrap()
}

fn shown(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

const RUBY: &str = "RuboCop is not installed, so Ruby files were not ";
const DART: &str = "the Dart SDK is not installed, so Dart files were not ";

#[test]
fn a_named_file_without_its_tool_is_a_failure() {
    let dir = project(&[
        ("a.rb", "def  a\nend\n"),
        ("b.dart", "void  main() {}\n"),
        ("c.json", "{ \"a\": 1 }\n"),
    ]);
    for args in [&["fmt"][..], &["fmt", "--check"], &["lint"]] {
        for (file, message) in [("a.rb", RUBY), ("b.dart", DART)] {
            let output = without_tools(dir.path(), &[args, &[file]].concat());
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?} {file}: {text}");
            assert!(text.contains(message), "{args:?} {file}: {text}");
            assert!(!text.contains("no problems"), "{args:?} {file}: {text}");
        }
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "a.rb"])
        .current_dir(dir.path())
        .env_remove("RASP_RUBOCOP")
        .env("PATH", dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert!(shown(&output).contains(RUBY), "{}", shown(&output));
}

#[test]
fn a_whole_project_without_a_tool_names_the_language_and_never_looks_clean() {
    let dir = project(&[
        ("a.rb", "def  a\nend\n"),
        ("b.dart", "void  main() {}\n"),
        ("c.json", "{ \"a\": 1 }\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["lint"], &["lint", "."]] {
        let output = without_tools(dir.path(), args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {text}");
        for message in [RUBY, DART] {
            let warning = format!("warning: {message}");
            assert_eq!(text.matches(&warning).count(), 1, "{args:?}: {text}");
        }
        assert!(!text.contains("no problems"), "{args:?}: {text}");
    }
    let output = without_tools(dir.path(), &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], false, "{report}");
    let failed = report["failed"].as_array().unwrap();
    let tools: Vec<&str> = failed.iter().filter_map(|f| f["tool"].as_str()).collect();
    assert_eq!(tools, ["RuboCop", "the Dart SDK"], "{report}");
    assert!(failed.iter().all(|f| f["problem"] == "notFound"));
}

#[test]
fn a_pipeline_passes_without_an_sdk_and_says_what_it_left_out() {
    let dir = project(&[
        ("b.dart", "void main() {}\n"),
        ("c.json", "{ \"a\": 1 }\n"),
        (
            "rasp.toml",
            "[tasks.lint]\nstep = \"lint\"\n[tasks.named]\nstep = \"lint\"\nargs = [\".\"]\n[tasks.fmt]\nstep = \"fmt\"\n",
        ),
    ]);
    for task in ["lint", "lint", "named", "named", "fmt", "fmt"] {
        let output = without_tools(dir.path(), &["run", task]);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{text}");
        assert!(
            text.contains("incomplete: the Dart SDK could not be found"),
            "{text}"
        );
    }
    for (format, warning) in [
        ("github", "::warning title=rasp the Dart SDK"),
        ("junit", "<skipped message=\"the Dart SDK"),
    ] {
        let output = without_tools(dir.path(), &["lint", "--output-format", format]);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{text}");
        assert!(text.contains(warning), "{text}");
        assert!(!text.contains("::error"), "{text}");
        assert!(!text.contains("<error"), "{text}");
    }
}

#[test]
fn swift_files_left_to_swiftformat_do_not_ask_for_a_toolchain() {
    let dir = project(&[
        ("a.swift", "let  a = 1\n"),
        (".swiftformat", "--indent 2\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["fmt", "--check", "a.swift"]] {
        let output = without_tools(dir.path(), args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {text}");
        assert!(text.contains("left the Swift files under"), "{text}");
        assert!(!text.contains("not installed"), "{text}");
    }
}

#[test]
fn a_go_file_with_broken_syntax_is_reported_without_go() {
    let dir = project(&[
        ("go.mod", "module example.com/cart\n\ngo 1.22\n"),
        ("main.go", "package main\n\nfunc main() {\n\tx :=\n}\n"),
    ]);
    let output = without_tools(dir.path(), &["lint", "--output-format", "concise"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(
        text.contains("main.go:5:1: error [govet/compile] expected operand"),
        "{text}"
    );
}

const GO_MOD: &str = "module example.com/cart\n\ngo 1.22\n";

fn with_go(dir: &Path, go: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env("GOCACHE", dir.join(".cache"))
        .env("GOMODCACHE", dir.join(".modules"))
        .env("RASP_GO", go)
        .output()
        .unwrap()
}

type Files = &'static [(&'static str, &'static [u8])];

#[test]
fn go_files_that_vet_gives_up_on_are_reported_with_and_without_go() {
    let go = official("RASP_PARITY_GO", "go");
    let cases: [(Files, &str); 5] = [
        (
            &[("a.go", b"package main\n\nimport \"fmt\n\nfunc main() {}\n")],
            "a.go:3:8: error [govet/compile] string literal not terminated",
        ),
        (
            &[("a.go", b"func main() {}\n")],
            "a.go:1:1: error [govet/compile] expected 'package', found 'func'",
        ),
        (
            &[("a.go", b"")],
            "a.go:1:1: error [govet/compile] expected 'package', found 'EOF'",
        ),
        (
            &[("a.go", b"package main\n\n// \xff\nfunc main() {}\n")],
            "a.go:3:4: error [govet/compile] illegal UTF-8 encoding",
        ),
        (
            &[("a.go", b"package a\n"), ("b.go", b"package b\n")],
            "b.go:1:9: error [govet/compile] found packages a (a.go) and b (b.go)",
        ),
    ];
    for (files, message) in cases {
        let dir = project(&[("go.mod", GO_MOD)]);
        for (name, bytes) in files {
            std::fs::write(dir.path().join(name), bytes).unwrap();
        }
        let args = ["lint", "--output-format", "concise"];
        let mut outputs = vec![without_tools(dir.path(), &args)];
        outputs.extend(go.as_ref().map(|go| with_go(dir.path(), go, &args)));
        for output in outputs {
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(1), "{text}");
            assert!(text.contains(message), "{message}: {text}");
        }
    }
}

#[test]
fn a_package_that_only_the_build_tags_make_whole_is_no_error() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let dir = project(&[
        ("go.mod", GO_MOD),
        (
            "gone/a.go",
            "package gone\n\nimport _ \"example.com/price\"\n",
        ),
        ("cart/a.go", "//go:build special\n\npackage special\n"),
        ("cart/b.go", "//go:build !special\n\npackage custom\n"),
        ("cart/c.go", "package special\n"),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise"])
        .current_dir(dir.path())
        .env("GOCACHE", dir.path().join(".cache"))
        .env("GOMODCACHE", dir.path().join(".modules"))
        .env("RASP_GO", &go)
        .env("GOFLAGS", "-tags=special")
        .output()
        .unwrap();
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("found packages"), "{text}");
}

#[test]
fn a_go_module_that_is_not_downloaded_is_a_warning_in_every_format() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let dir = project(&[
        (
            "go.mod",
            "module example.com/cart\n\ngo 1.22\n\nrequire example.com/price v1.0.0\n",
        ),
        (
            "main.go",
            "package main\n\nimport \"example.com/price\"\n\nfunc main() {\n\tprice.Show()\n}\n",
        ),
        ("rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
    ]);
    for (format, wanted) in [
        ("full", "incomplete"),
        ("json", "\"fatal\": false"),
        ("sarif", "\"executionSuccessful\": true"),
        ("junit", "errors=\"0\""),
        ("github", "::warning title=rasp go vet"),
    ] {
        let output = with_go(dir.path(), &go, &["lint", "--output-format", format]);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{format}: {text}");
        assert!(text.contains(wanted), "{format}: {text}");
    }
    let named = ["lint", "--output-format", "sarif", "main.go"];
    let output = with_go(dir.path(), &go, &named);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("\"executionSuccessful\": false"), "{text}");
    for _ in 0..2 {
        let output = with_go(dir.path(), &go, &["run", "lint"]);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{text}");
        assert!(text.contains("incomplete"), "{text}");
        assert!(!text.contains("(1 cached)"), "{text}");
    }
}

#[test]
fn a_named_file_without_its_tool_is_an_error_in_every_report() {
    let dir = project(&[("a.rb", "def a; end\n")]);
    for (format, wanted) in [
        ("sarif", "\"executionSuccessful\": false"),
        ("junit", "errors=\"1\""),
        ("json", "\"fatal\": true"),
        ("github", "::error title=rasp RuboCop"),
    ] {
        let output = without_tools(dir.path(), &["lint", "--output-format", format, "a.rb"]);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{format}: {text}");
        assert!(text.contains(wanted), "{format}: {text}");
    }
}

#[test]
fn the_check_run_on_github_agrees_with_the_exit_code() {
    let dir = project(&[("a.rb", "def a; end\n")]);
    let conclusion = |args: &[&str], code: i32| {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let api = format!("http://{}", server.server_addr().to_ip().unwrap());
        let reply = std::thread::spawn(move || {
            let mut request = server.recv().unwrap();
            let body: serde_json::Value = serde_json::from_reader(request.as_reader()).unwrap();
            let answer = r#"{"id": 5, "html_url": "https://github.test/runs/5"}"#;
            request
                .respond(tiny_http::Response::from_string(answer))
                .unwrap();
            body["conclusion"].as_str().unwrap().to_owned()
        });
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "github"])
            .args(args)
            .current_dir(dir.path())
            .env("PATH", dir.path())
            .env("GITHUB_API_URL", api)
            .env("GITHUB_REPOSITORY", "acme/shop")
            .env("GITHUB_SHA", "abc123")
            .env("GITHUB_TOKEN", "test-token")
            .env("GITHUB_WORKSPACE", dir.path())
            .env_remove("RASP_GITHUB_TOKEN")
            .env_remove("RASP_CHECK_NAME")
            .env_remove("RASP_RUBOCOP")
            .env_remove("GITHUB_EVENT_PATH")
            .env_remove("GITHUB_STEP_SUMMARY")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{}", shown(&output));
        reply.join().unwrap()
    };
    assert_ne!(conclusion(&[], 0), "failure");
    assert_eq!(conclusion(&["a.rb"], 2), "failure");
}

#[test]
fn a_quiet_step_without_a_tool_is_not_stored_as_a_pass() {
    let dir = project(&[
        ("b.dart", "void  main() {}\n"),
        (
            "rasp.toml",
            "[tasks.fmt]\nstep = \"fmt\"\nargs = [\"--quiet\"]\n[tasks.lint]\nstep = \"lint\"\nargs = [\"--quiet\", \".\"]\n",
        ),
    ]);
    for task in ["fmt", "fmt", "lint", "lint"] {
        let text = shown(&without_tools(dir.path(), &["run", task]));
        assert!(
            text.contains("incomplete: the Dart SDK could not be found"),
            "{text}"
        );
        assert!(!text.contains("(1 cached)"), "{text}");
    }
}

#[cfg(feature = "js")]
#[test]
fn a_component_with_a_script_that_does_not_parse_is_named() {
    let dir = project(&[
        ("a.vue", "<script>\nconst = ;\n</script>\n"),
        ("b.vue", "<script lang=\"ts\">\nlet size: = 1;\n</script>\n"),
        (
            "c.vue",
            "<template>\n  <p style=\"color: {{ red\">{{ size }}</p>\n</template>\n\n<style>\np {\n  color: red;\n}\n</style>\n",
        ),
        ("f.astro", "<p>x</p>\n<style>\n.a { color: red\n</style>\n"),
        ("g.astro", "<script>\nconst = ;\n</script>\n"),
        (
            "h.astro",
            "<p style=\"color: {{ red\">{[1].map((x) => <b>{x}</b>)}</p>\n",
        ),
        ("d.vue", "<style>\n.a { color: red\n</style>\n"),
        (
            "e.vue",
            "<docs lang=\"md\">\n```js\nconst = ;\n```\n</docs>\n",
        ),
        (
            "i.vue",
            "<docs lang=\"md\">\n```html\n<script>\n  const a = ...;\n</script>\n```\n</docs>\n",
        ),
        (
            "l.vue",
            "<script>\nconst h = html`<script>const = ;<\\/script>`;\n</script>\n",
        ),
        (
            "j.vue",
            "<script setup>\nconst s = html`<style>\n    ${css}\n  </style>`;\n</script>\n",
        ),
        (
            "k.astro",
            "---\nconst s = html`<style>${css}</style>`;\n---\n\n<p>x</p>\n",
        ),
    ]);
    let output = without_tools(dir.path(), &["fmt", "--check"]);
    let text = shown(&output);
    for name in ["a.vue", "b.vue", "d.vue", "f.astro", "g.astro", "l.vue"] {
        let note = format!("warning: {name} holds code that does not parse");
        assert!(text.contains(&note), "{text}");
    }
    for name in ["c.vue", "e.vue", "h.astro", "i.vue", "j.vue", "k.astro"] {
        assert!(!text.contains(&format!("{name} holds")), "{text}");
    }
}

#[test]
fn a_named_file_stays_a_failure_when_another_language_misses_the_same_tool() {
    let dir = project(&[("c.kt", "fun size() = 1\n"), ("D.java", "class D {}\n")]);
    let run = |format: &str| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", format, "c.kt", "."])
            .current_dir(dir.path())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_JAVA")
            .env_remove("JAVA_HOME")
            .env("PATH", dir.path())
            .output()
            .unwrap()
    };
    let output = run("json");
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("rasp: Java is not installed"), "{text}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["failed"].as_array().unwrap().len(), 1, "{report}");
    assert_eq!(report["failed"][0]["fatal"], true, "{report}");
    let sarif: serde_json::Value = serde_json::from_slice(&run("sarif").stdout).unwrap();
    let invocation = &sarif["runs"][0]["invocations"][0];
    assert_eq!(invocation["executionSuccessful"], false, "{sarif}");
}

#[test]
fn a_step_that_fails_for_another_reason_does_not_blame_the_missing_tool() {
    let dir = project(&[
        ("a.rb", "def  a\nend\n"),
        ("c.json", "{\"a\":1}\n"),
        ("rasp.toml", "[tasks.fmt]\nstep = \"fmt\"\n"),
    ]);
    let output = without_tools(dir.path(), &["run", "fmt"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("failed, exit 1"), "{text}");
    assert!(text.contains(RUBY), "{text}");
}

#[test]
fn ruby_without_a_version_is_read_as_the_newest_one() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let dir = project(&[("point.rb", "def point(x, y) =  { x:, y: }\n")]);
    let fmt = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .args(args)
            .current_dir(dir.path())
            .env("RASP_RUBOCOP", &rubocop)
            .env_remove("RUBOCOP_TARGET_RUBY_VERSION")
            .output()
            .unwrap()
    };
    let output = fmt(&["--check"]);
    assert_eq!(output.status.code(), Some(1), "{}", shown(&output));
    let output = fmt(&[]);
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
    let text = std::fs::read_to_string(dir.path().join("point.rb")).unwrap();
    assert_eq!(text, "def point(x, y) = { x:, y: }\n");
    let output = fmt(&["--check"]);
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
}

#[test]
fn a_ruby_file_with_broken_syntax_is_not_reported_as_formatted() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let broken = "def  total(\r\n  1";
    let dir = project(&[
        ("broken.rb", broken),
        ("empty.rb", ""),
        ("messy.rb", "\u{feff}def  name\n  '\u{e9}'\nend\n"),
        ("newer.rb", "h = { a:, b: 1 }\n"),
        ("skipped.rb", "class <%= name %>\nend\n"),
    ]);
    let rasp = |args: &[&str], stdin: Stdio| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(dir.path())
            .env("RASP_RUBOCOP", &rubocop)
            .stdin(stdin)
            .output()
            .unwrap()
    };
    let config = |version: &str| {
        let text = format!(
            "AllCops:\n  NewCops: disable\n  TargetRubyVersion: {version}\n  Exclude:\n    - skipped.rb\n"
        );
        std::fs::write(dir.path().join(".rubocop.yml"), text).unwrap();
    };
    config("2.7");
    let at = "broken.rb  could not be parsed at line ";
    let newer = "newer.rb  could not be parsed at line 1: unexpected token tCOMMA (read as Ruby 2.7; TargetRubyVersion changes it)";
    for args in [&["fmt", "--check"][..], &["fmt"], &["fmt"]] {
        let output = rasp(args, Stdio::null());
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
        assert!(text.contains(at), "{args:?}: {text}");
        assert!(text.contains(newer), "{args:?}: {text}");
        assert!(!text.contains("skipped.rb"), "{args:?}: {text}");
        assert!(!text.contains("empty.rb"), "{args:?}: {text}");
    }
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("broken.rb"), broken);
    assert!(
        read("messy.rb").contains("def name"),
        "{}",
        read("messy.rb")
    );

    let source = std::fs::File::open(dir.path().join("broken.rb")).unwrap();
    let output = rasp(&["fmt", "--stdin-filepath", "broken.rb"], source.into());
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert!(output.stdout.is_empty(), "{}", shown(&output));

    config("3.3");
    std::fs::remove_file(dir.path().join("broken.rb")).unwrap();
    let output = rasp(&["fmt", "--check"], Stdio::null());
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
}
