use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

#[path = "support/effort.rs"]
mod effort;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

struct Report {
    code: Option<i32>,
    found: Vec<String>,
    all: serde_json::Value,
    err: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let project = Self { _dir: dir, root };
        project.git(&["init", "-q"]);
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=shop", "-c", "user.email=shop@example.com"])
            .args(args)
            .current_dir(&self.root)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(RASP)
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("XDG_CACHE_HOME", self.root.with_file_name("cache"))
            .env_remove("GIT_DIR")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    fn lint(&self, args: &[&str]) -> Report {
        let mut whole = vec!["lint", "--format", "json"];
        whole.extend(args);
        let (code, out, err) = self.run(&whole);
        let all: serde_json::Value = serde_json::from_str(&out).unwrap();
        let found = all["diagnostics"].as_array().unwrap();
        let found = found
            .iter()
            .map(|item| {
                format!(
                    "{}:{}:{} {} {}",
                    item["path"].as_str().unwrap(),
                    item["line"],
                    item["column"],
                    item["rule"].as_str().unwrap(),
                    item["severity"].as_str().unwrap()
                )
            })
            .collect();
        Report {
            code,
            found,
            all,
            err,
        }
    }
}

const SHOP: &str = "#Shop\n\nSee http://example.com\n* one\n";

#[test]
fn markdown_rules_are_off_until_they_are_named() {
    for config in [
        "",
        "[lint.markdown]\ndefault = \"off\"\n",
        "[lint.markdown.rules]\nMD018 = \"off\"\n",
        "[rules]\nmarkdown = \"error\"\n",
    ] {
        let project = Project::new(&[("README.md", SHOP), ("rasp.toml", config)]);
        let report = project.lint(&[]);
        assert_eq!(report.found, [""; 0], "{config}{}", report.err);
        assert_eq!(report.code, Some(0), "{config}{}", report.err);
    }
}

#[test]
fn named_markdown_rules_report_their_places() {
    let every = [
        "README.md:1:1 markdown/MD018 error",
        "README.md:1:1 markdown/MD041 error",
        "README.md:3:5 markdown/MD034 error",
        "README.md:4:1 markdown/MD032 error",
    ];
    for (config, found) in [
        ("[lint.markdown]\ndefault = \"error\"\n", &every[..]),
        (
            "[lint.markdown]\ndefault = \"error\"\n\n[lint.markdown.rules]\nMD034 = \"off\"\nMD041 = \"off\"\n",
            &[every[0], every[3]],
        ),
        ("[lint.markdown.rules]\nMD018 = \"error\"\n", &every[..1]),
        ("[rules]\n\"markdown/MD018\" = \"error\"\n", &every[..1]),
        (
            "[[overrides]]\nfiles = [\"README.md\"]\nrules = { \"markdown/MD018\" = \"error\" }\n",
            &every[..1],
        ),
    ] {
        let project = Project::new(&[("README.md", SHOP), ("rasp.toml", config)]);
        let report = project.lint(&[]);
        assert_eq!(report.found, found, "{config}{}", report.err);
        assert_eq!(report.code, Some(1), "{config}{}", report.err);
        assert_eq!(report.all["filesChecked"], 1, "{config}{}", report.err);
    }
}

#[test]
fn an_override_turns_a_markdown_rule_on_for_its_files_alone() {
    let config =
        "[[overrides]]\nfiles = [\"docs/**\"]\nrules = { \"markdown/MD018\" = \"warn\" }\n";
    let project = Project::new(&[
        ("README.md", SHOP),
        ("docs/start.md", SHOP),
        ("rasp.toml", config),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.found, ["docs/start.md:1:1 markdown/MD018 warn"]);
}

#[test]
fn files_can_be_left_out_of_the_markdown_rules() {
    let config = "[rules]\nlinks = \"off\"\n\n[lint.markdown]\ndefault = \"error\"\nexclude = [\"old/**\"]\n";
    let project = Project::new(&[
        ("README.md", "# Shop\n"),
        ("old/shop.md", SHOP),
        ("page.mdx", SHOP),
        ("rasp.toml", config),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.found, [""; 0], "{}", report.err);
    assert_eq!(report.all["filesChecked"], 1, "{}", report.all);
}

#[test]
fn options_and_remarks_change_what_markdown_rules_report() {
    let config = "[lint.markdown.rules]\nMD013 = { level = \"warn\", line_length = 10 }\nMD033 = { allowed_elements = [\"br\"] }\n";
    let text = "# Shop\n\nlonger than ten <br> <b>\n\n<!-- markdownlint-disable MD013 -->\n\nlonger than ten\n";
    let project = Project::new(&[("README.md", text), ("rasp.toml", config)]);
    let report = project.lint(&[]);
    let expected = [
        "README.md:3:11 markdown/MD013 warn",
        "README.md:3:22 markdown/MD033 error",
    ];
    assert_eq!(report.found, expected, "{}", report.err);
    assert_eq!(project.lint(&[]).found, expected, "from the cache");
}

#[test]
fn an_unknown_markdown_rule_or_option_is_an_error() {
    for (config, part) in [
        ("[lint.markdown.rules]\nMD999 = \"error\"\n", "MD999"),
        ("[lint.markdown.rules]\nMD013 = { width = 10 }\n", "width"),
        (
            "[rules]\n\"markdown/MD999\" = \"error\"\n",
            "markdown/MD999",
        ),
    ] {
        let project = Project::new(&[("README.md", SHOP), ("rasp.toml", config)]);
        let (code, out, err) = project.run(&["lint"]);
        assert_eq!(code, Some(2), "{out}{err}");
        assert!(err.contains(part), "{part}: {err}");
    }
}

const EVERY_RULE: &str = "[lint.markdown]\ndefault = \"error\"\n";

#[test]
fn staged_and_changed_markdown_files_are_checked_alone() {
    let project = Project::new(&[("a.md", SHOP), ("b.md", "# B\n"), ("rasp.toml", EVERY_RULE)]);
    project.git(&["add", "."]);
    project.git(&["commit", "-q", "-m", "shop"]);
    project.write("b.md", "# B\n\n#C\n");
    let found = ["b.md:3:1 markdown/MD018 error"];
    assert_eq!(project.lint(&["--changed"]).found, found);
    assert_eq!(project.lint(&["--staged"]).found, [""; 0]);
    project.git(&["add", "b.md"]);
    assert_eq!(project.lint(&["--staged"]).found, found);
}

#[test]
fn kept_markdown_results_follow_the_file_and_the_settings() {
    let project = Project::new(&[("a.md", "#A\n"), ("rasp.toml", EVERY_RULE)]);
    let both = [
        "a.md:1:1 markdown/MD018 error",
        "a.md:1:1 markdown/MD041 error",
    ];
    assert_eq!(project.lint(&[]).found, both);
    assert_eq!(project.lint(&[]).found, both);
    project.write("rasp.toml", "[lint.markdown.rules]\nMD018 = \"warn\"\n");
    assert_eq!(project.lint(&[]).found, ["a.md:1:1 markdown/MD018 warn"]);
    project.write("a.md", "# A\n");
    assert_eq!(project.lint(&[]).found, [""; 0]);
}

#[test]
fn what_rasp_fmt_writes_passes_the_markdown_rules() {
    let text = concat!(
        "# Shop\n\n",
        "*  tea\n*  milk\n    * cold\n    * warm\n\n",
        "1) one\n2) two\n\n   more\n\n",
        "__Open__ *now*  \nand later\n\n",
        "|a|b|\n|-|:-:|\n|tea \\| milk|two|\n\n",
        "***\n\n",
        "##   Prices   ##\n\n",
        "```sh\nopen shop\n```\n",
        "> quoted\ntext\n\n",
        "![tea](tea.png) and [prices](#prices)\n\n\n",
        "- [ ] bread\n- [x] salt\n"
    );
    let project = Project::new(&[("a.md", text), ("tea.png", ""), ("rasp.toml", EVERY_RULE)]);
    let (code, out, err) = project.run(&["fmt"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let written = std::fs::read_to_string(project.root.join("a.md")).unwrap();
    assert_ne!(written, text);
    assert_eq!(project.lint(&[]).found, [""; 0], "{written}");
}

const WRITTEN_BY_FMT: &[(&str, &str, &[&str])] = &[
    ("MD004", "* Tea\n* Cup\n\n- Pot\n- Jar\n", &["4:1", "5:1"]),
    (
        "MD004",
        "- Tea\n\nAll:\n\n* Cup\n{% if jar %}\n  * Jar\n* Pot\n",
        &["5:1", "7:3", "8:1"],
    ),
    (
        "MD009",
        "1. Pour:\n\n   <pre>tea {\n\n     cup\n   }</pre>\n",
        &["4:1"],
    ),
    (
        "MD013",
        "The prices of all the kinds of tea in the shop go from 1 up to and not above\n255. That is a lot for tea.\n",
        &["1:81"],
    ),
    ("MD030", "1.  First\n2.  Second\n", &["1:1", "2:1"]),
    (
        "MD049",
        "The _tea is *very* good_ today.\n",
        &["1:13", "1:18"],
    ),
];

#[test]
fn five_markdown_rules_report_what_rasp_fmt_writes_only_when_named() {
    for (rule, text, places) in WRITTEN_BY_FMT {
        let named = format!("[lint.markdown.rules]\n{rule} = \"error\"\n");
        let project = Project::new(&[("a.md", text), ("rasp.toml", &named)]);
        let (code, out, err) = project.run(&["fmt"]);
        assert_eq!(code, Some(0), "{out}{err}");
        let wanted: Vec<String> = places
            .iter()
            .map(|place| format!("a.md:{place} markdown/{rule} error"))
            .collect();
        assert_eq!(project.lint(&[]).found, wanted, "{text}");
        project.write("rasp.toml", EVERY_RULE);
        let written = std::fs::read_to_string(project.root.join("a.md")).unwrap();
        for (remark, is_named) in [
            (String::new(), false),
            (
                "<!-- markdownlint-disable -->\n<!-- markdownlint-enable -->\n\n".to_owned(),
                false,
            ),
            (
                "<!-- markdownlint-configure-file { \"default\": true } -->\n\n".to_owned(),
                false,
            ),
            (format!("<!-- markdownlint-enable {rule} -->\n\n"), true),
        ] {
            project.write("a.md", &format!("{remark}{written}"));
            let found = project.lint(&[]).found;
            let is_found = found.iter().any(|row| row.contains(rule));
            assert_eq!(is_found, is_named, "{remark}{text}: {found:?}");
        }
    }
}

#[test]
fn rasp_fmt_adds_no_finding_to_the_texts_of_all_markdown_rules() {
    let texts = include_str!("fixtures/markdown_rules/official.json");
    let texts: Vec<serde_json::Value> = serde_json::from_str(texts).unwrap();
    let texts = texts.iter().map(|text| text["text"].as_str().unwrap());
    let texts = texts.chain(WRITTEN_BY_FMT.iter().map(|(_, text, _)| *text));
    let project = Project::new(&[("rasp.toml", EVERY_RULE)]);
    for (at, text) in texts.enumerate() {
        project.write(&format!("{at}.md"), text);
    }
    let rules = || {
        let found = project.lint(&[]).found;
        let rows = found.iter().map(|row| {
            let (path, rest) = row.split_once(':').unwrap();
            let rule = rest.split(' ').nth(1).unwrap();
            format!("{path} {rule}")
        });
        rows.collect::<std::collections::BTreeSet<_>>()
    };
    let before = rules();
    let (code, out, err) = project.run(&["fmt"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let after = rules();
    for rule in ["MD004", "MD009", "MD013", "MD030", "MD049"] {
        assert!(!after.iter().any(|row| row.ends_with(rule)), "{after:?}");
    }
    let added: Vec<_> = after.difference(&before).collect();
    assert_eq!(added, [""; 0]);
}

#[test]
fn many_tags_and_names_on_a_page_are_linted_in_linear_time() {
    let config = "[lint.markdown.rules]\nMD034 = \"error\"\nMD044 = { names = [\"JavaScript\"] }\n";
    for (name, unit, count) in [
        ("tags", "<br> http://shop.example\n", 40_000),
        ("names", "javascript `x` ", 80_000),
    ] {
        let text = format!("# Shop\n\n{}\n", unit.repeat(count));
        let project = Project::new(&[("rasp.toml", config), ("a.md", &text)]);
        let log = std::fs::File::create(project.root.join(".git/log")).unwrap();
        let mut child = Command::new(RASP)
            .args(["lint", "--quiet"])
            .current_dir(&project.root)
            .env("RASP_NO_CACHE", "1")
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let status = effort::end_of(&mut child, Duration::from_secs(60))
            .unwrap_or_else(|endless| panic!("{name}: {endless:?}"));
        assert_eq!(status.code(), Some(1), "{name}");
    }
}
