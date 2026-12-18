use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap()
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn messages(out: &Output) -> Vec<String> {
    let report: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}{}", text(&out.stdout), text(&out.stderr)));
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            format!(
                "{} {}:{} {}",
                d["rule"].as_str().unwrap(),
                d["path"].as_str().unwrap(),
                d["line"],
                d["message"].as_str().unwrap()
            )
        })
        .collect()
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (path, content) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

fn assert_clean(dir: &Path, file: &str, origin: &str) {
    let out = rasp(dir, &["schema", "validate", file, "--format", "json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{origin}: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let found = messages(&out);
    assert!(found.is_empty(), "{origin}: {found:#?}");
}

fn astro_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            astro_files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "astro") {
            found.push(path);
        }
    }
}

fn unescape(block: &str) -> String {
    block
        .replace("{\"{\"}", "{")
        .replace("{\"}\"}", "}")
        .replace("&lbrace;", "{")
        .replace("&rbrace;", "}")
        .replace("&#123;", "{")
        .replace("&#125;", "}")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn doc_examples() -> Vec<(String, String)> {
    let mut files = Vec::new();
    astro_files(&repo().join("site/src"), &mut files);
    files.sort();
    let mut examples = Vec::new();
    for file in files {
        let page = std::fs::read_to_string(&file).unwrap();
        for (index, chunk) in page.split("<pre><code>").skip(1).enumerate() {
            let Some((block, _)) = chunk.split_once("</code></pre>") else {
                continue;
            };
            let block = unescape(block);
            if block
                .parse::<toml::Table>()
                .is_ok_and(|table| !table.is_empty())
            {
                let origin = format!(
                    "{} block {}",
                    file.strip_prefix(repo()).unwrap().display(),
                    index + 1
                );
                examples.push((origin, block));
            }
        }
    }
    examples
}

#[test]
fn committed_schema_matches_the_generated_one() {
    let out = rasp(&repo(), &["schema"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let committed = std::fs::read_to_string(repo().join("schema/rasp.schema.json")).unwrap();
    assert!(
        text(&out.stdout) == committed,
        "schema/rasp.schema.json is stale; regenerate it with `cargo run -- schema > schema/rasp.schema.json`"
    );
    let schema: Value = serde_json::from_str(&committed).unwrap();
    assert_eq!(schema["title"], "rasp.toml", "title");
    assert_eq!(schema["additionalProperties"], false, "unknown keys");
}

#[test]
fn repository_configs_validate_cleanly() {
    for file in ["rasp.toml", "tests/fixtures/action/rasp.toml"] {
        assert_clean(&repo(), file, file);
    }
}

#[test]
fn every_documented_rasp_toml_example_validates() {
    let examples = doc_examples();
    assert!(examples.len() >= 20, "found only {}", examples.len());
    for (origin, example) in examples {
        let dir = project(&[("rasp.toml", &example)]);
        assert_clean(dir.path(), "rasp.toml", &origin);
    }
}

#[test]
fn misspelled_keys_and_wrong_types_are_reported_with_their_path() {
    let dir = project(&[("rasp.toml", "preset = \"recommended\"\n")]);
    let package = dir.path().join("pkg");
    std::fs::create_dir_all(&package).unwrap();
    let cases = [
        (
            "prest = \"strict\"\n",
            "schema pkg/rasp.toml:1 /: Additional properties are not allowed ('prest' was unexpected) (rasp schema)",
        ),
        (
            "[agents]\nautofx = true\n",
            "schema pkg/rasp.toml:1 /agents: Additional properties are not allowed ('autofx' was unexpected)",
        ),
        (
            "[rules]\nno-em-dash = \"warning\"\n",
            "schema pkg/rasp.toml:2 /rules/no-em-dash:",
        ),
        (
            "[audit.web]\nruns = \"three\"\n",
            "schema pkg/rasp.toml:2 /audit/web/runs: *** is not of type \"integer\"",
        ),
        (
            "[[hooks.pre-commit.commands]]\nrun = \"make\"\nglob = 3\n",
            "schema pkg/rasp.toml:3 /hooks/pre-commit/commands/0/glob:",
        ),
        (
            "[audit.web.budgets.resources]\nscript = { size = \"2 parsecs\" }\n",
            "schema pkg/rasp.toml:2 /audit/web/budgets/resources/script/size:",
        ),
        (
            "[loc]\nsort = \"size\"\n",
            "schema pkg/rasp.toml:2 /loc/sort:",
        ),
        (
            "[loc]\ntypes = [\"Rust\", \"Klingon\"]\n",
            "schema pkg/rasp.toml:2 /loc/types/1:",
        ),
        (
            "[lint.cpp]\ncompile_comands = \"build\"\n",
            "/lint/cpp: Additional properties are not allowed",
        ),
        ("[lint.java]\nengine = \"spotbugs\"\n", "/lint/java/engine:"),
        ("[lint.links]\nonline = \"yes\"\n", "/lint/links/online:"),
        (
            "[lint.terraform]\nconfg = \".tflint.hcl\"\n",
            "/lint/terraform: Additional properties are not allowed",
        ),
        (
            "[fmt.shell]\nindnt = 4\n",
            "/fmt/shell: Additional properties are not allowed",
        ),
        (
            "[fmt.go]\nsimplfy = true\n",
            "/fmt/go: Additional properties are not allowed",
        ),
        ("[fmt.java]\nstyle = \"gnu\"\n", "/fmt/java/style:"),
        (
            "[fmt]\nprint_widht = 80\n",
            "/fmt: Additional properties are not allowed",
        ),
        ("[fmt.javascript]\nsemi = \"no\"\n", "/fmt/javascript/semi:"),
        (
            "[[fmt.overrides]]\nfiles = [\"legacy/**\"]\noptions = { tab_widht = 2 }\n",
            "/fmt/overrides/0/options: Additional properties are not allowed",
        ),
    ];
    for (config, expected) in cases {
        std::fs::write(package.join("rasp.toml"), config).unwrap();
        let rejected = rasp(&package, &["check", "--format", "json"]);
        assert_eq!(
            rejected.status.code(),
            Some(2),
            "the config parser must reject {config:?} too: {}",
            text(&rejected.stdout)
        );
        let out = rasp(
            dir.path(),
            &["schema", "validate", "pkg/rasp.toml", "--format", "json"],
        );
        assert_eq!(out.status.code(), Some(1), "{config:?}");
        let found = messages(&out);
        assert!(
            found.iter().any(|m| m.contains(expected)),
            "missing `{expected}` for {config:?} in {found:#?}"
        );
    }
}

#[test]
fn accepted_spellings_validate_like_the_config_parser() {
    let dir = project(&[(
        "rasp.toml",
        "[loc]\nsort = \"Lines\"\ntypes = [\"Rust\", \"Python\"]\n[audit.web.budgets.resources]\ntotal = { size = \"1.5mb\", count = 3 }\nscript = { size = 300 }\n[hooks.commit-msg]\nconventional = { types = [\"feat\"] }\n[[hooks.pre-commit.commands]]\nrun = \"make\"\nglob = \"*.rs\"\nskip = [\"merge\"]\n[tasks.build]\nrun = \"make\"\ninputs = \"src/**\"\nworkspaces = [\"web\"]\n[fmt]\nprint_width = 100\ntrailing_comma = \"es5\"\n[fmt.python]\nprint_width = 88\n[fmt.shell]\nindent = 4\nswitch_case_indent = true\n[fmt.go]\nsimplify = true\n[fmt.java]\nstyle = \"aosp\"\nruntime = \"jvm\"\nsort_imports = false\n[[fmt.overrides]]\nfiles = [\"legacy/**\"]\noptions = { tab_width = 4 }\n[lint.python]\nselect = [\"E\"]\nline-length = 100\n[lint.cpp]\nchecks = \"-*,bugprone-*\"\n[lint.java]\nengine = \"pmd\"\n[lint.terraform]\nconfig = \".tflint.hcl\"\n[lint.links]\nmax_cache_age = \"2d\"\nmax_retries = 3\n",
    )]);
    let accepted = rasp(dir.path(), &["tasks"]);
    assert_eq!(
        accepted.status.code(),
        Some(0),
        "{}",
        text(&accepted.stderr)
    );
    assert_clean(dir.path(), "rasp.toml", "accepted spellings");
}
