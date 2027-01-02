use std::path::Path;
use std::process::{Command, Output, Stdio};

const SCRIPT: &str = "function a(b){return b?c(b):d(b)}function c(b){for(var e=0;e<b.length;e++)f(b[e]);return e}function d(b){g(b);h(b);i(b)}function f(b){j(b,1);j(b,2);j(b,3)}function g(b){return k(b)+k(b)}function h(b){throw new Error(b)}function k(b){var e=l(b);return e?m(e,b):n(b)}function m(b,e){for(var o=0;o<e.length;o++)b[o]=e[o];return b}function n(b){return p(b,function(e){return q(e,b)})}function q(b,e){return b===e?r(b):s(b,e)}function s(b,e){t(b);t(e);return u(b,e)}";
const SHEET: &str = ".a,.b{margin:0;padding:0}.a:hover{color:#fff;background:#000}.c>.d{display:flex;align-items:center;justify-content:space-between}@media (min-width:640px){.a{width:50%}.b{width:25%;float:left}}.e{font-size:4rem;font-weight:700}.g{font:1rem/1.5 a,b;letter-spacing:0;text-align:center;vertical-align:middle;white-space:nowrap}.h{border:1px solid #ddd;border-radius:4px;box-shadow:0 1px 2px rgba(0,0,0,.05)}.i{position:absolute;top:0;right:0;bottom:0;left:0;z-index:10}.j{margin:0 auto;max-width:60rem}.k{padding:1rem 2rem;border-radius:.25rem}.l{color:#123456;opacity:.8}";
const MAP: &str =
    "{\"version\":3,\"file\":\"a.js\",\"sources\":[\"a.ts\"],\"names\":[],\"mappings\":\"AAAA\"}";
const LINKED: &str = "\"use strict\"\nvar a  =  1\n//# sourceMappingURL=c.js.map";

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

fn rasp(dir: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(arguments)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_NO_CACHE")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    let out = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    format!("{out}{err}")
}

fn built() -> tempfile::TempDir {
    let script = format!("{SCRIPT}  \r\n{SCRIPT}");
    project(&[
        ("lib/a.js", &script),
        ("lib/a b.css", SHEET),
        ("lib/map.json", MAP),
        ("lib/c.js", LINKED),
    ])
}

fn contents(dir: &Path) -> Vec<String> {
    ["lib/a.js", "lib/a b.css", "lib/map.json", "lib/c.js"]
        .iter()
        .map(|name| std::fs::read_to_string(dir.join(name)).unwrap())
        .collect()
}

#[test]
fn a_format_run_skips_minified_files_and_source_maps_and_names_them() {
    let dir = built();
    let before = contents(dir.path());
    for arguments in [
        &["fmt", "--check"][..],
        &["fmt"],
        &["fmt"],
        &[
            "fmt",
            "--check",
            "lib/a.js",
            "lib/a b.css",
            "lib/map.json",
            "lib/c.js",
        ],
        &["fmt", "--diff"],
        &["fmt", "--check", "--strict"],
    ] {
        let output = rasp(dir.path(), arguments);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(0), "{arguments:?} {said}");
        for left in [
            "lib/a b.css is a minified file, so it was left unformatted",
            "lib/a.js is a minified file, so it was left unformatted",
            "lib/c.js is a source map or a file tied to one, so it was left unformatted",
            "lib/map.json is a source map or a file tied to one, so it was left unformatted",
        ] {
            assert!(said.contains(left), "{arguments:?} {said}");
        }
        assert_eq!(contents(dir.path()), before, "{arguments:?}");
    }
}

#[test]
fn a_fix_leaves_minified_files_and_source_maps_alone_and_fails() {
    for arguments in [
        &["check", "--fix"][..],
        &["check", "--fix", "lib/a.js"],
        &["lint", "--fix", "--fix-suggestions", "--fix-dangerously"],
    ] {
        let dir = built();
        let config = r#"{"rules": {"no-var": "error", "prefer-const": "error"}}"#;
        std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
        let before = contents(dir.path());
        let output = rasp(dir.path(), arguments);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(1), "{arguments:?} {said}");
        assert!(said.contains("lib/a.js"), "{arguments:?} {said}");
        assert_eq!(contents(dir.path()), before, "{arguments:?} {said}");
    }
}

#[test]
fn a_finding_in_a_minified_file_is_still_reported() {
    let dir = built();
    for _ in 0..2 {
        let output = rasp(dir.path(), &["check"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(0), "{said}");
        assert!(said.contains("trailing-whitespace"), "{said}");
        assert!(said.contains("a minified file"), "{said}");
    }
}

#[test]
fn a_project_can_ask_for_its_minified_files_to_be_changed() {
    let dir = built();
    let config = "[fix]\ninclude = [\"minified\"]\n";
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    let before = contents(dir.path());
    let output = rasp(dir.path(), &["fmt"]);
    let said = said(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!said.contains("skipped"), "{said}");
    for (before, after) in before.iter().zip(contents(dir.path())) {
        assert_ne!(before, &after);
    }
}

#[test]
fn minified_text_from_an_editor_is_left_as_it_is() {
    let dir = built();
    let before = contents(dir.path());
    let input = std::fs::File::open(dir.path().join("lib/a.js")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "lib/a.js"])
        .current_dir(dir.path())
        .stdin(input)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(before.first().unwrap().as_bytes(), output.stdout);
}

#[test]
fn a_check_forgets_what_it_found_while_minified_files_were_asked_for() {
    let dir = built();
    let config = dir.path().join("rasp.toml");
    std::fs::write(&config, "[fix]\ninclude = [\"minified\"]\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let code = || {
        let output = rasp(dir.path(), &["fmt", "--check"]);
        (output.status.code(), said(&output))
    };
    let (found, shown) = code();
    assert_eq!(found, Some(1), "{shown}");
    std::fs::write(&config, "").unwrap();
    let (found, shown) = code();
    assert_eq!(found, Some(0), "{shown}");
    assert!(shown.contains("lib/a.js is a minified file"), "{shown}");
}
