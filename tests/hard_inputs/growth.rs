use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::cases::{Case, WIDE};

const SMALL: usize = 8 << 10;
const STEP: usize = 3;
const STEEPEST: u64 = 5;
const SMALLEST_FIRST_STEP: u64 = 1_000_000;

const FORMATTED: &[(&str, &str)] = &[
    ("a.c", "string_without_spaces"),
    ("a.html", "open_double_braces"),
    ("a.html", "open_triple_braces"),
    ("a.html", "open_hash_braces"),
    ("a.html", "open_percent_braces"),
    ("a.html", "only_open_double_braces"),
    ("a.html", "mixed_open_braces"),
    ("a.html", "server_mixed_comments"),
    ("a.html", "template_script_backslashes"),
    ("a.html", "template_open_styles"),
    ("a.html", "fluid"),
    ("a.js", "semicolons"),
    ("a.ts", "constructors_in_comments"),
    ("a.ts", "non_null_member_chain"),
    ("a.ts", "non_null_members_after_a_call"),
    ("a.ts", "non_null_members_of_a_long_left_side"),
    ("a.kt", "unsorted_imports"),
    ("a.md", "alternating_lists"),
    ("a.md", "links_in_late_links"),
    ("a.md", "links_in_open_links"),
    ("a.md", "open_cdata"),
    ("a.md", "open_declarations"),
    ("a.md", "open_directives"),
    ("a.md", "open_html_comments"),
    ("a.md", "open_instructions"),
    ("a.md", "open_ignore_ranges"),
    ("a.md", "open_liquid_code"),
    ("a.md", "other_liquid_ends"),
    ("a.md", "stars_both"),
    ("a.md", "stars_closed"),
    ("a.md", "tag_lines_below_definitions"),
    ("a.md", "tag_lines_below_lists"),
    ("a.md", "tag_lines_below_open_titles"),
    ("a.md", "tag_lines_below_quotes"),
    ("a.md", "wiki_links"),
    ("a.md", "wiki_links_one_line"),
    ("a.mdx", "emphasis_one_line"),
    ("a.mdx", "open_emphasis"),
    ("a.mdx", "paragraphs"),
    ("a.mdx", "references"),
    ("a.mdx", "stars_closed"),
    ("a.mdx", "stars_mixed"),
    ("a.mdx", "open_brackets"),
    ("a.mdx", "open_images"),
    ("a.mdx", "open_link_targets"),
    ("a.mdx", "open_footnotes"),
    ("a.mdx", "open_wiki_links"),
    ("a.mdx", "open_code_and_math"),
    ("a.mdx", "open_spaced_marks"),
    ("a.mdx", "open_titles"),
    ("a.mdx", "snake_case"),
    ("a.mdx", "open_bracket_paragraphs"),
    ("a.mdx", "open_code_paragraphs"),
    ("a.mdx", "open_fence"),
    ("a.mdx", "open_tables"),
    ("a.mdx", "open_ignore_ranges"),
    ("a.svelte", "attributes"),
    ("a.svelte", "class_directives"),
    ("a.svelte", "open_tags"),
    ("a.vue", "filters"),
    ("a.vue", "open_quotes_of_scripts"),
    ("a.vue", "styles_that_close_late"),
    ("a.vue", "unclosed_paragraphs"),
    ("a.yaml", "open_lists_after_a_tab"),
    ("a.yaml", "open_quotes"),
    ("a.yaml", "outdented_double_quotes"),
    ("a.yaml", "outdented_quote_lines"),
    ("a.yaml", "outdented_quotes"),
];

const PAST_A_LIMIT: &[(&str, &str, usize)] = &[
    ("a.kt", "unsorted_imports", STEP),
    ("a.md", "open_directives", STEP),
    ("a.md", "tag_lines_below_definitions", STEP * STEP),
    ("a.md", "tag_lines_below_lists", STEP * STEP),
    ("a.md", "tag_lines_below_open_titles", STEP * STEP),
    ("a.md", "tag_lines_below_quotes", STEP * STEP),
];

const CHECKED: &[(&str, &str)] = &[
    ("a.java", "quote_run"),
    ("a.js", "console_logs_one_line"),
    ("a.js", "dash_comment"),
    ("a.js", "secrets_one_line"),
    ("a.md", "dashes_one_line"),
    ("a.md", "open_link_targets"),
    ("a.py", "apostrophe_run"),
    ("a.py", "quote_run"),
    ("a.sql", "dollar_run"),
    ("a.sql", "dollar_tag_run"),
    ("a.swift", "hash_run"),
    ("a.swift", "open_hash_patterns"),
    ("a.swift", "quote_run"),
    ("a.txt", "dashes_one_line"),
    ("a.txt", "invisible_one_line"),
];

const LINTED: &[(&str, &str)] = &[
    ("a.js", "and_chain"),
    ("a.js", "and_or_chain"),
    ("a.js", "call_chain"),
    ("a.js", "crlf"),
    ("a.js", "declarators"),
    ("a.js", "destructuring"),
    ("a.js", "else_if_chain"),
    ("a.js", "equals_or_chain"),
    ("a.js", "import_names"),
    ("a.js", "label_loops"),
    ("a.js", "parameters"),
    ("a.js", "unused_functions"),
    ("a.kt", "backing_properties"),
    ("a.kt", "calls_one_line"),
    ("a.kt", "functions"),
    ("a.kt", "kept_directives"),
    ("a.kt", "lambdas_one_line"),
    ("a.ts", "generics"),
];

fn optimised_binary() -> OsString {
    std::env::var_os("RASP_LINEAR_TIME")
        .unwrap_or_else(|| panic!("RASP_LINEAR_TIME must name an optimised rasp"))
}

fn instructions(rasp: &OsStr, files: &[(String, String)], args: &[&str]) -> u64 {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path().join("project");
    let log = dir.path().join("instructions");
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (file, text) in files {
        let path = root.join(file);
        let folder = path.parent().unwrap_or(&root);
        std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
    let status = Command::new("valgrind")
        .args(["--tool=cachegrind", "--cache-sim=no"])
        .arg("--cachegrind-out-file=/dev/null")
        .arg(format!("--log-file={}", log.display()))
        .arg(rasp)
        .args(args)
        .current_dir(&root)
        .env("HOME", dir.path())
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "1")
        .env("RASP_OFFLINE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap_or_else(|error| panic!("{error}"));
    let first = files.first().map_or("nothing", |(file, _)| file);
    let shown = format!(
        "rasp {} on {} files like {first}",
        args.join(" "),
        files.len()
    );
    assert!(
        matches!(status.code(), Some(0..=2)),
        "{shown} ended with {status}"
    );
    count(&log).unwrap_or_else(|| panic!("{shown}: valgrind counted nothing"))
}

fn count(log: &Path) -> Option<u64> {
    let report = std::fs::read_to_string(log).ok()?;
    let line = report.lines().find(|line| line.contains("I refs:"))?;
    let digits: String = line
        .rsplit(':')
        .next()?
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn steep(rasp: &OsStr, case: &Case, args: &[&str]) -> Option<String> {
    let times_larger = PAST_A_LIMIT
        .iter()
        .find(|(file, name, _)| (*file, *name) == (case.file, case.name))
        .map_or(1, |(_, _, times)| *times);
    let smallest = SMALL * times_larger;
    let [small, middle, large] = [smallest, smallest * STEP, smallest * STEP * STEP]
        .map(|bytes| instructions(rasp, &[(case.file.to_owned(), case.text(bytes))], args));
    let first = middle.saturating_sub(small).max(SMALLEST_FIRST_STEP);
    let second = large.saturating_sub(middle);
    (first > small * STEEPEST || second > first * STEEPEST).then(|| {
        format!(
            "{} {}: {small} instructions, {first} more, then {second} more",
            case.file, case.name
        )
    })
}

fn assert_linear(args: &[&str], cases: &[&Case]) {
    let rasp = optimised_binary();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            drop(scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let steep = steep(&rasp, case, args);
                    found
                        .lock()
                        .unwrap_or_else(|error| panic!("{error}"))
                        .extend(steep);
                }
            }));
        }
    });
    let found = found.into_inner().unwrap_or_else(|error| panic!("{error}"));
    assert!(
        found.is_empty(),
        "{STEP} times the input may take {STEP} times the instructions of rasp {}, not more:\n{}",
        args.join(" "),
        found.join("\n")
    );
}

fn listed(names: &[(&str, &str)]) -> Vec<&'static Case> {
    names
        .iter()
        .map(|(file, name)| {
            WIDE.iter()
                .find(|case| case.file == *file && case.name == *name)
                .unwrap_or_else(|| panic!("no case {name} for {file}"))
        })
        .collect()
}

#[test]
fn every_listed_case_exists() {
    for names in [FORMATTED, CHECKED, LINTED] {
        assert_eq!(listed(names).len(), names.len());
    }
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn fmt_grows_with_the_file() {
    assert_linear(&["fmt", "--check", "."], &listed(FORMATTED));
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn check_grows_with_the_file() {
    assert_linear(&["check"], &listed(CHECKED));
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn lint_grows_with_the_file() {
    assert_linear(&["lint", "--threads", "1"], &listed(LINTED));
}

#[test]
#[ignore = "measures every case for half an hour"]
fn every_case_grows_with_the_file() {
    let every: Vec<&Case> = WIDE.iter().collect();
    assert_linear(&["fmt", "--check", "."], &every);
    assert_linear(&["check"], &every);
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn check_needs_few_instructions_for_a_byte_of_ordinary_text() {
    const LINES: usize = 2000;
    let rasp = optimised_binary();
    for (file, line, most) in [
        (
            "a.py",
            "    total = measure(\u{e9}t\u{e9}, \"text\")  # one more\n",
            40,
        ),
        (
            "a.go",
            "\ttotal := measure(\u{e9}t\u{e9}, \"text\") // one more\n",
            40,
        ),
        (
            "a.txt",
            "A line of plain text, \u{e9}t\u{e9}, that only makes the file longer.\n",
            20,
        ),
        (
            "a.js",
            "    total = measure(\u{e9}t\u{e9}, \"text\"); // one more\n",
            40,
        ),
    ] {
        let count = |lines: usize| {
            let text = format!("{}\u{ad}\n", line.repeat(lines));
            instructions(&rasp, &[(file.to_owned(), text)], &["check"])
        };
        let more = count(LINES * 2).saturating_sub(count(LINES));
        let bytes = LINES * line.len();
        println!("{file}: {more} more instructions for {bytes} more bytes");
        assert!(
            usize::try_from(more).is_ok_and(|more| more <= bytes * most),
            "{file}: {more} more instructions for {bytes} more bytes"
        );
    }
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn fmt_prepares_the_sql_rules_once() {
    const FILES: usize = 10;
    const MOST: u64 = 5_000_000;
    let rasp = optimised_binary();
    let count = |files: usize| {
        let files: Vec<_> = (0..files)
            .map(|index| (format!("{index}.sql"), format!("SELECT a{index} FROM b;\n")))
            .collect();
        instructions(&rasp, &files, &["fmt", "--check", "."])
    };
    let more = count(FILES * 2).saturating_sub(count(FILES));
    println!("{more} more instructions for {FILES} more files");
    assert!(
        more <= MOST * u64::try_from(FILES).unwrap_or(1),
        "{more} more instructions for {FILES} more files"
    );
}

fn uv_workspace(packages: usize) -> Vec<(String, String)> {
    let lines = |line: fn(usize) -> String| (0..packages).map(line).collect::<String>();
    let sources = lines(|index| format!("p{index} = {{ workspace = true }}\n"));
    let locked = lines(|index| {
        format!(
            "[[package]]\nname = \"p{index}\"\nsource = {{ editable = \"p{index}\" }}\ndependencies = []\n"
        )
    });
    let root = format!("[tool.uv.workspace]\nmembers = [\"p*\"]\n\n[tool.uv.sources]\n{sources}");
    let packages = (0..packages).map(|index| {
        (
            format!("p{index}/pyproject.toml"),
            format!("[project]\nname = \"p{index}\"\ndynamic = [\"dependencies\"]\n"),
        )
    });
    [
        ("pyproject.toml".to_owned(), root),
        ("uv.lock".to_owned(), locked),
    ]
    .into_iter()
    .chain(packages)
    .collect()
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn the_packages_of_uv_are_read_in_proportion_to_their_number() {
    const FEW: usize = 25;
    let rasp = optimised_binary();
    let count = |packages: usize| instructions(&rasp, &uv_workspace(packages), &["workspaces"]);
    let [small, middle, large] = [FEW, FEW * STEP, FEW * STEP * STEP].map(count);
    let (first, second) = (middle.saturating_sub(small), large.saturating_sub(middle));
    println!("{small} instructions, {first} more, then {second} more");
    assert!(
        second <= first * STEEPEST,
        "{STEP} times the packages may take {STEP} times the instructions, not more: {small}, {first} more, then {second} more"
    );
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn the_fix_of_a_copied_rule_does_not_read_the_whole_statement_again() {
    const FINDINGS: usize = 600;
    const MOST_FOR_A_FINDING: u64 = 6_000_000;
    let rasp = optimised_binary();
    let config = "[lint.javascript]\nplugins = []\n\n[lint.javascript.rules]\n\"biome/use-array-literals\" = \"error\"\n";
    let row: fn(usize) -> String = |index| format!("  new Array({index}, 1),\n");
    let rows = (0..FINDINGS).map(row).collect::<String>();
    let files = [
        ("rasp.toml".to_owned(), config.to_owned()),
        (
            "a.js".to_owned(),
            format!("export const table = [\n{rows}];\n"),
        ),
    ];
    let count = instructions(&rasp, &files, &["lint"]);
    println!("{count} instructions for {FINDINGS} findings");
    assert!(
        count <= MOST_FOR_A_FINDING * FINDINGS as u64,
        "{FINDINGS} findings in one statement took {count} instructions"
    );
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn the_fix_of_a_copied_rule_does_not_print_the_whole_file() {
    const FINDINGS: usize = 1800;
    const MOST_FOR_A_FINDING: u64 = 3_000_000;
    let rasp = optimised_binary();
    let config = "[rules]\ncss-useless-escape-in-string = \"error\"\n\n[lint.javascript]\nplugins = []\n\n[lint.javascript.rules]\n\"biome/use-literal-keys\" = \"error\"\n";
    let script: fn(usize) -> String = |index| format!("a[\"b{index}\"] = {index};\n");
    let style: fn(usize) -> String = |index| format!(".a{index} {{ content: \"\\p{index}\"; }}\n");
    for (command, file, line) in [("lint", "a.js", script), ("check", "a.css", style)] {
        let text = (0..FINDINGS).map(line).collect::<String>();
        let files = [
            ("rasp.toml".to_owned(), config.to_owned()),
            (file.to_owned(), text),
        ];
        let count = instructions(&rasp, &files, &[command]);
        println!("{file}: {count} instructions for {FINDINGS} findings");
        assert!(
            count <= MOST_FOR_A_FINDING * FINDINGS as u64,
            "{FINDINGS} findings in {file} took {count} instructions"
        );
    }
}

fn crates_of_another_workspace(crates: usize) -> Vec<(String, String)> {
    let lines = |line: &dyn Fn(usize) -> String| (0..crates).map(line).collect::<String>();
    let used = lines(&|index| format!("c{index} = {{ path = \"../../ws/c{index}\" }}\n"));
    let shared = lines(&|index| format!("c{index} = {{ path = \"c{index}\" }}\n"));
    let crates = (0..crates).map(|index| {
        let next = (index + 1) % crates;
        (
            format!("ws/c{index}/Cargo.toml"),
            format!("[package]\nname = \"c{index}\"\n[dependencies]\nc{next}.workspace = true\n"),
        )
    });
    [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app/a\"]\nexclude = [\"ws\"]\n".to_owned(),
        ),
        (
            "app/a/Cargo.toml",
            format!("[package]\nname = \"a\"\n[dependencies]\n{used}"),
        ),
        (
            "ws/Cargo.toml",
            format!("[workspace]\nmembers = [\"c*\"]\n[workspace.dependencies]\n{shared}"),
        ),
    ]
    .map(|(file, text)| (file.to_owned(), text))
    .into_iter()
    .chain(crates)
    .collect()
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn the_crates_of_another_workspace_are_read_in_proportion_to_their_number() {
    const FEW: usize = 25;
    let rasp = optimised_binary();
    let count =
        |crates: usize| instructions(&rasp, &crates_of_another_workspace(crates), &["workspaces"]);
    let [small, middle, large] = [FEW, FEW * STEP, FEW * STEP * STEP].map(count);
    let (first, second) = (middle.saturating_sub(small), large.saturating_sub(middle));
    println!("{small} instructions, {first} more, then {second} more");
    assert!(
        second <= first * STEEPEST,
        "{STEP} times the crates may take {STEP} times the instructions, not more: {small}, {first} more, then {second} more"
    );
}
