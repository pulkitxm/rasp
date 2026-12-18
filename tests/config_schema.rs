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

fn site_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            site_files(&path, found);
        } else if path
            .extension()
            .is_some_and(|ext| ext == "astro" || ext == "ts")
        {
            found.push(path);
        }
    }
}

fn unescape_html(block: &str) -> String {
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

fn hex_char(digits: &str) -> char {
    char::from_u32(u32::from_str_radix(digits, 16).unwrap()).unwrap()
}

fn js_string(source: &str) -> Option<String> {
    let mut chars = source.chars();
    let quote = chars.next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == quote {
            return Some(out);
        }
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '0' => out.push('\0'),
            '\n' => {}
            'x' => out.push(hex_char(&chars.by_ref().take(2).collect::<String>())),
            'u' => {
                let rest = chars.as_str();
                if let Some(braced) = rest.strip_prefix('{') {
                    let (digits, after) = braced.split_once('}')?;
                    out.push(hex_char(digits));
                    chars = after.chars();
                } else {
                    out.push(hex_char(&chars.by_ref().take(4).collect::<String>()));
                }
            }
            other => out.push(other),
        }
    }
    None
}

fn code_blocks(file: &Path, page: &str) -> Vec<String> {
    if file.extension().is_some_and(|ext| ext == "ts") {
        return page
            .split("code:")
            .skip(1)
            .filter_map(|chunk| js_string(chunk.trim_start()))
            .collect();
    }
    page.split("<pre><code>")
        .skip(1)
        .filter_map(|chunk| {
            let (block, _) = chunk.split_once("</code></pre>")?;
            match block.strip_prefix('{') {
                Some(literal) if literal.starts_with('`') => js_string(literal),
                _ => Some(unescape_html(block)),
            }
        })
        .collect()
}

fn config_keys() -> Vec<String> {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("schema/rasp.schema.json")).unwrap(),
    )
    .unwrap();
    schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

fn doc_examples() -> Vec<(String, String)> {
    let mut files = Vec::new();
    site_files(&repo().join("site/src"), &mut files);
    files.sort();
    let keys = config_keys();
    let mut examples = Vec::new();
    for file in files {
        let page = std::fs::read_to_string(&file).unwrap();
        for (index, block) in code_blocks(&file, &page).into_iter().enumerate() {
            let is_rasp_toml = block
                .parse::<toml::Table>()
                .is_ok_and(|table| !table.is_empty() && table.keys().all(|key| keys.contains(key)));
            if is_rasp_toml {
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
        ("[loc]\ncolumns = 80.0\n", "/loc/columns:"),
        (
            "[pipelines.ci]\ntasks = []\nparallel = 4.0\n",
            "/pipelines/ci/parallel:",
        ),
        (
            "[audit.web.budgets.resources]\ntotal = { size = 1024.0 }\n",
            "/audit/web/budgets/resources/total/size:",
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
            "[fmt.shell]\nlanguage_dialect = \"klingon\"\n",
            "/fmt/shell/language_dialect:",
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
            "[fmt]\nline_width = 80\n",
            "/fmt: Additional properties are not allowed",
        ),
        ("[fmt.javascript]\nsemi = \"no\"\n", "/fmt/javascript/semi:"),
        (
            "[[fmt.overrides]]\nfiles = [\"legacy/**\"]\noptions = { tab_size = 2 }\n",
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
        "[loc]\nsort = \"Lines\"\ntypes = [\"Rust\", \"Python\"]\n[audit.web.budgets.resources]\ntotal = { size = \"1.5mb\", count = 3 }\nscript = { size = 300 }\n[hooks.commit-msg]\nconventional = { types = [\"feat\"] }\n[[hooks.pre-commit.commands]]\nrun = \"make\"\nglob = \"*.rs\"\nskip = [\"merge\"]\n[tasks.build]\nrun = \"make\"\ninputs = \"src/**\"\nworkspaces = [\"web\"]\n[fmt]\nprint_width = 100\ntrailing_comma = \"es5\"\n[fmt.python]\nprint_width = 88\n[fmt.shell]\nindent = 4\nswitch_case_indent = true\nlanguage_dialect = \"bash\"\n[fmt.go]\nsimplify = true\n[fmt.java]\nstyle = \"aosp\"\nruntime = \"jvm\"\nsort_imports = false\n[[fmt.overrides]]\nfiles = [\"legacy/**\"]\noptions = { tab_width = 4 }\n[lint.python]\nselect = [\"E\"]\nline-length = 100\n[lint.cpp]\nchecks = \"-*,bugprone-*\"\n[lint.java]\nengine = \"pmd\"\n[lint.terraform]\nconfig = \".tflint.hcl\"\n[lint.links]\nmax_cache_age = \"2d\"\nmax_retries = 3\n",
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

#[test]
fn child_configs_may_leave_out_keys_they_inherit() {
    let root = "[tasks.build]\nrun = \"true\"\n[tasks.publish]\nrun = \"true\"\n[pipelines.release]\ntasks = [\"build\", \"publish\"]\n[i18n.translate.agents.mine]\ncommand = [\"translate\"]\n";
    let child =
        "[pipelines.release]\nfail_fast = false\n[i18n.translate.agents.mine]\nstdin = true\n";
    let dir = project(&[("rasp.toml", root), ("pkg/rasp.toml", child)]);
    let loaded = rasp(&dir.path().join("pkg"), &["tasks"]);
    assert_eq!(loaded.status.code(), Some(0), "{}", text(&loaded.stderr));
    assert_clean(dir.path(), "pkg/rasp.toml", "child config");

    let alone = project(&[("rasp.toml", child)]);
    let rejected = rasp(alone.path(), &["tasks"]);
    assert_eq!(
        rejected.status.code(),
        Some(2),
        "{}",
        text(&rejected.stdout)
    );
    assert!(
        text(&rejected.stderr).contains("missing field"),
        "{}",
        text(&rejected.stderr)
    );
}

#[test]
fn rasp_schema_applies_alongside_user_mappings() {
    let dir = project(&[
        (
            "rasp.toml",
            "[[schema.mappings]]\nfiles = \"**/*.toml\"\nschema = \"schemas/any.json\"\n",
        ),
        ("schemas/any.json", "{}"),
        ("pkg/rasp.toml", "prest = \"strict\"\n"),
    ]);
    let out = rasp(
        dir.path(),
        &["schema", "validate", "pkg/rasp.toml", "--format", "json"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let found = messages(&out);
    assert!(
        found
            .iter()
            .any(|m| m.contains("'prest' was unexpected") && m.ends_with("(rasp schema)")),
        "{found:#?}"
    );
}
