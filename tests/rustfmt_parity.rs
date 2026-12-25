use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const VERSION: &str = "rustfmt 1.11.0";
const SAMPLE: usize = 2_400;
const MAX_BYTES: u64 = 100_000;

const STABLE: [&str; 5] = [
    "",
    "",
    "max_width = 80\ntab_spaces = 2\nuse_small_heuristics = \"Max\"\nmatch_block_trailing_comma = true\n",
    "hard_tabs = true\nuse_small_heuristics = \"Off\"\nfn_params_layout = \"Compressed\"\nuse_field_init_shorthand = true\nuse_try_shorthand = true\nhex_literal_case = \"Upper\"\n",
    "style_edition = \"2024\"\nmax_width = 120\nreorder_imports = false\nmerge_derives = false\nmatch_arm_leading_pipes = \"Always\"\nremove_nested_parens = false\n",
];

const NIGHTLY: [&str; 2] = [
    "imports_granularity = \"Crate\"\ngroup_imports = \"StdExternalCrate\"\nwrap_comments = true\nformat_code_in_doc_comments = true\nnormalize_comments = true\noverflow_delimited_expr = true\n",
    "imports_granularity = \"Item\"\ngroup_imports = \"One\"\nreorder_impl_items = true\nnormalize_doc_attributes = true\ncondense_wildcard_suffixes = true\nfloat_literal_trailing_zero = \"Always\"\nstruct_field_align_threshold = 20\ntrailing_semicolon = false\n",
];

fn official(variable: &str, fallback: &str) -> Option<PathBuf> {
    let path = std::env::var_os(variable).map_or_else(|| PathBuf::from(fallback), PathBuf::from);
    let version = Command::new(&path).arg("--version").output().map_or_else(
        |error| error.to_string(),
        |output| String::from_utf8_lossy(&output.stdout).into_owned(),
    );
    if version.starts_with(VERSION) {
        return Some(path);
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{variable} must point at {VERSION} in CI, found `{}`",
        version.trim()
    );
    None
}

struct Source {
    path: PathBuf,
    edition: String,
}

fn rust_files(dir: &Path, edition: &str, out: &mut Vec<Source>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, edition, out);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && path.metadata().is_ok_and(|file| file.len() < MAX_BYTES)
        {
            out.push(Source {
                path,
                edition: edition.to_owned(),
            });
        }
    }
}

fn sources() -> Vec<Source> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stderr(Stdio::inherit())
        .output()
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut packages: Vec<(PathBuf, &str)> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|package| !package["source"].is_null())
        .map(|package| {
            let manifest = Path::new(package["manifest_path"].as_str().unwrap());
            (
                manifest.parent().unwrap().to_path_buf(),
                package["edition"].as_str().unwrap(),
            )
        })
        .collect();
    packages.sort();
    let mut files = Vec::new();
    for (dir, edition) in packages {
        rust_files(&dir, edition, &mut files);
    }
    let step = files.len().div_euclid(SAMPLE).max(1);
    files.into_iter().step_by(step).collect()
}

fn piped(rustfmt: &Path, dir: &Path, edition: &str, text: &str) -> Output {
    let mut child = Command::new(rustfmt)
        .args(["--emit=stdout", "--quiet"])
        .arg(format!("--edition={edition}"))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    std::thread::scope(|scope| {
        drop(scope.spawn(move || stdin.write_all(text.as_bytes())));
        child.wait_with_output().unwrap()
    })
}

fn run_rustfmt(rustfmt: &Path, dir: &Path, edition: &str, text: &str) -> Option<String> {
    let output = piped(rustfmt, dir, edition, text);
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap())
}

fn settled(rustfmt: &Path, dir: &Path, edition: &str, text: &str) -> Option<String> {
    let mut current = run_rustfmt(rustfmt, dir, edition, text)?;
    for _ in 0..8 {
        let next = run_rustfmt(rustfmt, dir, edition, &current)?;
        if next == current {
            return Some(current);
        }
        current = next;
    }
    None
}

fn as_in_a_file(text: &str, formatted: String) -> String {
    if text.replace("\r\n", "\n") == formatted {
        text.to_owned()
    } else {
        formatted
    }
}

struct Case {
    path: PathBuf,
    source: PathBuf,
    edition: String,
    text: String,
}

fn lay_out(root: &Path, configs: &[&str], toolchain: &str) -> Vec<Case> {
    std::fs::write(root.join("rust-toolchain"), toolchain).unwrap();
    let mut cases = Vec::new();
    for (index, Source { path, edition }) in sources().into_iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let config = index % configs.len();
        let dir = root.join(format!("{config}-{edition}"));
        if !dir.is_dir() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("rustfmt.toml"), configs[config]).unwrap();
            std::fs::write(
                dir.join("Cargo.toml"),
                format!("[package]\nname = \"demo\"\nedition = \"{edition}\"\n"),
            )
            .unwrap();
        }
        let copy = dir.join(format!("file{index:05}.rs"));
        std::fs::write(&copy, &text).unwrap();
        cases.push(Case {
            path: copy,
            source: path,
            edition,
            text,
        });
    }
    cases
}

fn rewrites_a_string(before: &str, after: &str, reason: &str) -> bool {
    let Some(start) = reason_token(reason)
        .filter(|token| token.starts_with('"') && token.matches('"').count() == 1)
    else {
        return false;
    };
    before.split(start).skip(1).any(|rest| {
        let end = rest.split('"').next().unwrap_or_default();
        !after.contains(&format!("{start}{end}\""))
    })
}

fn attributes(text: &str) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for part in text.replace("#![", "#[").split("#[").skip(1) {
        let mut depth = 1;
        let attribute = part
            .chars()
            .take_while(|c| {
                depth += match c {
                    '[' => 1,
                    ']' => -1,
                    _ => 0,
                };
                depth > 0
            })
            .filter(|c| !c.is_whitespace())
            .collect::<String>();
        let merged = attribute
            .strip_prefix("derive(")
            .and_then(|names| names.strip_suffix(')'));
        let parts: Vec<String> = merged.map_or_else(
            || vec![attribute.replace(',', "")],
            |names| {
                let names = names.split(',');
                names.map(|name| format!("derive {name}")).collect()
            },
        );
        for part in parts {
            *found.entry(part).or_default() += 1;
        }
    }
    found
}

fn reason_token(reason: &str) -> Option<&str> {
    reason
        .split_once("would change the meaning of the code at `")
        .and_then(|(_, token)| token.strip_suffix('`'))
}

fn loses_an_attribute(before: &str, after: &str, reason: &str) -> bool {
    let after = attributes(after);
    let Some(token) = reason_token(reason) else {
        return false;
    };
    attributes(before)
        .iter()
        .filter(|(attribute, _)| !attribute.starts_with("doc"))
        .filter(|(attribute, _)| {
            attribute
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == token)
        })
        .any(|(attribute, times)| after.get(attribute).is_none_or(|left| left < times))
}

fn loses_an_import(before: &str, after: &str, reason: &str) -> bool {
    let imports = |text: &str, attribute: &str| {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        lines
            .windows(2)
            .filter(|pair| {
                pair[0] == attribute
                    && (pair[1].starts_with("use ") || pair[1].starts_with("pub use "))
            })
            .count()
    };
    matches!(reason_token(reason), Some("pub" | "use"))
        && before
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("#[cfg("))
            .any(|attribute| imports(after, attribute) < imports(before, attribute))
}

fn moves_a_comment(before: &str, after: &str, reason: &str) -> bool {
    let behind = |line: &'_ str| -> Option<(String, String)> {
        let (code, comment) = line.split_once(" // ")?;
        let code = code.trim();
        (!code.is_empty()).then(|| (code.to_owned(), comment.trim().to_owned()))
    };
    let kept: HashSet<(String, String)> = after.lines().filter_map(behind).collect();
    let alone: HashSet<&str> = after
        .lines()
        .filter_map(|line| line.trim().strip_prefix("// "))
        .collect();
    let code: HashSet<&str> = after.lines().map(str::trim).collect();
    reason_token(reason).is_some_and(|token| {
        before.lines().filter_map(behind).any(|found| {
            found.1.split_whitespace().next() == Some(token)
                && !kept.contains(&found)
                && code.contains(&*found.0)
                && alone.contains(&*found.1)
        })
    })
}

fn turns_a_fence_beside_a_condition_into_a_comment(
    before: &str,
    after: &str,
    reason: &str,
) -> bool {
    let fence = |text: &str| text.matches("#![doc = \"```\"]").count();
    let is_condition =
        |line: &str| line.starts_with("#![cfg_attr(") && line.contains("doc = \"```");
    let lines: Vec<&str> = before.lines().collect();
    reason_token(reason).is_some_and(|token| {
        lines
            .windows(2)
            .any(|pair| matches!(pair, [above, below] if is_condition(above) && below.trim_start_matches("//!").trim() == token))
    }) && fence(before) > fence(after)
}

fn lines_in_strings(text: &str) -> HashSet<usize> {
    let mut lines = HashSet::new();
    let mut line = 0;
    let plain = text
        .replace("\\\\", "  ")
        .replace("\\\"", "  ")
        .replace("'\"'", "   ");
    for (index, piece) in plain.split('"').enumerate() {
        let breaks = piece.matches('\n').count();
        if index % 2 == 1 && breaks > 0 {
            lines.extend(line..=line + breaks);
        }
        line += breaks;
    }
    lines
}

fn differs_only_in_kept_strings(source: &str, got: &str, expected: &str) -> bool {
    let written: HashSet<&str> = source.lines().collect();
    let strings = lines_in_strings(got);
    let pairs: Vec<(&str, &str)> = got.lines().zip(expected.lines()).collect();
    let indexed: Vec<(usize, &(&str, &str))> = pairs.iter().enumerate().collect();
    got.lines().count() == expected.lines().count()
        && indexed
            .split(|(_, (got, expected))| got == expected && !got.trim().is_empty())
            .filter(|run| run.iter().any(|(_, (got, expected))| got != expected))
            .all(|run| {
                run.iter().any(|(line, _)| strings.contains(line))
                    && run.iter().all(|(_, (got, expected))| {
                        got.trim() == expected.trim() && written.contains(got)
                    })
            })
}

const KEEP_THEIR_TOKENS: [&str; 7] = [
    "stringify!",
    "concat!",
    "concat_bytes!",
    "quote!",
    "quote_spanned!",
    "parse_quote!",
    "parse_quote_spanned!",
];

fn differs_only_in_kept_numbers(source: &str, got: &str, expected: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split_inclusive(|c: char| !c.is_alphanumeric())
            .map(str::to_owned)
            .collect()
    };
    let written: HashSet<String> = words(source).into_iter().collect();
    got.lines().count() == expected.lines().count()
        && got
            .lines()
            .zip(expected.lines())
            .filter(|(got, expected)| got != expected)
            .all(|(got, expected)| {
                KEEP_THEIR_TOKENS.iter().any(|name| got.contains(name))
                    && got.eq_ignore_ascii_case(expected)
                    && words(got)
                        .iter()
                        .zip(words(expected))
                        .filter(|(got, expected)| *got != expected)
                        .all(|(got, _)| got.starts_with("0x") && written.contains(got))
            })
}

type Blocks<'a> = Vec<(usize, Vec<&'a str>)>;

fn split_comments(text: &str) -> (Vec<&str>, Blocks<'_>) {
    let mut code = Vec::new();
    let mut blocks: Blocks<'_> = Vec::new();
    let mut in_block = false;
    let mut last_kind = "";
    for written in text.lines() {
        let line = written.trim_start();
        if !in_block {
            let kinds = ["///", "//!", "//", "/*"];
            let Some(kind) = kinds.into_iter().find(|kind| line.starts_with(kind)) else {
                code.push(written);
                last_kind = "";
                continue;
            };
            if kind != last_kind || kind == "/*" {
                blocks.push((code.len(), Vec::new()));
            }
            last_kind = kind;
        }
        let end = (in_block || line.starts_with("/*"))
            .then(|| written.find("*/"))
            .flatten()
            .map(|end| end + 2);
        in_block = (in_block || line.starts_with("/*")) && end.is_none();
        let (comment, after) = written.split_at(end.unwrap_or(written.len()));
        if let Some((_, lines)) = blocks.last_mut() {
            lines.push(comment);
        }
        if !after.trim().is_empty() {
            code.push(after);
        }
    }
    (code, blocks)
}

fn comment_words<'a>(lines: &[&'a str]) -> BTreeSet<&'a str> {
    lines
        .iter()
        .flat_map(|line| line.split(|c: char| !c.is_alphanumeric()))
        .collect()
}

fn is_kept(written: &HashSet<Vec<&str>>, got: &[&str], expected: &[&str]) -> bool {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let first = expected.first().map_or(0, |line| indent(line));
    let compared = if got.iter().all(|line| line.trim_start().starts_with("//")) {
        got.len()
    } else {
        1
    };
    let trimmed = |lines: &[&str]| {
        lines
            .iter()
            .map(|line| line.trim())
            .eq(expected.iter().map(|line| line.trim()))
    };
    let lines: Vec<&str> = got.iter().map(|line| line.trim_start()).collect();
    let keeps_a_line_break = lines.first().is_some_and(|line| line.starts_with("/*"))
        && lines
            .iter()
            .any(|line| line.ends_with("  ") && !line.trim().is_empty());
    written.contains(&lines)
        && (!trimmed(got) || keeps_a_line_break)
        && got.iter().take(compared).all(|line| indent(line) == first)
        && comment_words(got) == comment_words(expected)
}

fn differs_only_in_kept_comments(source: &str, got: &str, expected: &str) -> bool {
    let (_, written) = split_comments(source);
    let (got_code, got) = split_comments(got);
    let (expected_code, expected) = split_comments(expected);
    let written: HashSet<Vec<&str>> = written
        .into_iter()
        .map(|(_, lines)| lines.into_iter().map(str::trim_start).collect())
        .collect();
    got_code == expected_code
        && got.len() == expected.len()
        && got.iter().zip(&expected).all(|(got, expected)| {
            got == expected || got.0 == expected.0 && is_kept(&written, &got.1, &expected.1)
        })
}

fn differs_where_rustfmt_gives_up(source: &str, got: &str, expected: &str) -> bool {
    let got: Vec<&str> = got.lines().collect();
    let expected: Vec<&str> = expected.lines().collect();
    let source: Vec<&str> = source.lines().collect();
    let diff = similar::capture_diff_slices(similar::Algorithm::Myers, &got, &expected);
    let moved: HashSet<&str> = diff
        .iter()
        .filter(|op| !matches!(op.tag(), similar::DiffTag::Equal))
        .filter_map(|op| expected.get(op.new_range()))
        .flatten()
        .copied()
        .collect();
    diff.iter().all(|op| {
        let got = got.get(op.old_range()).unwrap_or_default();
        let expected = expected.get(op.new_range()).unwrap_or_default();
        matches!(op.tag(), similar::DiffTag::Equal)
            || expected.is_empty() && got.iter().all(|line| moved.contains(line))
            || expected.iter().any(|line| !line.trim().is_empty())
                && source
                    .windows(expected.len())
                    .any(|window| window == expected)
    })
}

fn end_of_group(text: &str) -> Option<usize> {
    let mut closing = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '(' => closing.push(')'),
            '[' => closing.push(']'),
            '{' => closing.push('}'),
            ')' | ']' | '}' if closing.pop() != Some(c) => return None,
            ')' | ']' | '}' if closing.is_empty() => return Some(at + 1),
            _ => {}
        }
    }
    None
}

fn split_macros(text: &str) -> Option<(Vec<&str>, Vec<&str>)> {
    let (mut code, mut macros) = (Vec::new(), Vec::new());
    let (mut start, mut from) = (0, 0);
    while let Some(found) = text.get(from..)?.find('!') {
        let bang = from + found;
        from = bang + 1;
        let is_named = text
            .get(..bang)?
            .ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let body = text.get(from..)?.trim_start();
        if is_named && body.starts_with(['(', '[', '{']) {
            let open = text.len() - body.len();
            from = open + end_of_group(body)?;
            code.push(text.get(start..open)?);
            macros.push(text.get(open..from)?);
            start = from;
        }
    }
    code.push(text.get(start..)?);
    Some((code, macros))
}

fn split_imports(text: &str) -> (BTreeSet<String>, String) {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let text = lines.join("\n");
    let mut parts = text.split("\nuse ");
    let mut code = parts.next().unwrap_or_default().to_owned();
    let mut names = BTreeSet::new();
    for part in parts {
        let (import, rest) = part.split_once(';').unwrap_or((part, ""));
        let words = import.split(|c: char| !c.is_alphanumeric() && c != '_');
        names.extend(words.map(str::to_owned));
        code.push_str(rest);
    }
    code.retain(|c| !c.is_whitespace() && !",{}".contains(c));
    (names, code)
}

fn differs_only_in_macros_with_imports(source: &str, got: &str, expected: &str) -> bool {
    let lines = |text: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (Some(source), Some(kept), Some(split)) = (
        split_macros(source),
        split_macros(got),
        split_macros(expected),
    ) else {
        return false;
    };
    let written: HashSet<Vec<String>> = source.1.iter().map(|text| lines(text)).collect();
    got != expected
        && kept.0 == split.0
        && kept.1.len() == split.1.len()
        && kept.1.iter().zip(&split.1).all(|(kept, split)| {
            kept == split
                || written.contains(&lines(kept))
                    && split.matches("use ").count() > kept.matches("use ").count()
                    && split_imports(kept) == split_imports(split)
        })
}

fn without_blank_docs(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| !matches!(line.trim(), "///" | "//!"))
        .collect()
}

fn differs_only_in_kept_docs(source: &str, got: &str, expected: &str) -> bool {
    let blank = |text: &str| text.lines().count() - without_blank_docs(text).lines().count();
    let [plain_source, plain_got, plain_expected] = [source, got, expected].map(without_blank_docs);
    blank(source) >= blank(got)
        && blank(got) > blank(expected)
        && differs_only_in_kept_comments(&plain_source, &plain_got, &plain_expected)
}

fn split_import(line: &str) -> (&str, &str) {
    let words = ["use ", "mod ", "pub ", "extern "];
    let is_import = words.iter().any(|word| line.trim_start().starts_with(word));
    line.split_once(';')
        .filter(|_| is_import)
        .map_or((line, ""), |(import, comment)| (import, comment.trim()))
}

fn differs_only_in_the_comment_of_an_import(source: &str, got: &str, expected: &str) -> bool {
    let split = |text: &str| -> Vec<(String, String)> {
        text.lines()
            .map(split_import)
            .map(|(line, comment)| (line.to_owned(), comment.to_owned()))
            .collect()
    };
    let [source, kept, moved] = [source, got, expected].map(split);
    let written: HashSet<(&str, &str)> = source
        .iter()
        .map(|(import, comment)| (import.trim(), comment.as_str()))
        .collect();
    let comments = |lines: &[(String, String)]| -> Vec<String> {
        let mut comments: Vec<String> = lines.iter().map(|(_, comment)| comment.clone()).collect();
        comments.sort_unstable();
        comments
    };
    kept != moved
        && kept.len() == moved.len()
        && kept
            .iter()
            .zip(&moved)
            .all(|(kept, moved)| kept.0 == moved.0)
        && kept
            .iter()
            .filter(|(_, comment)| !comment.is_empty())
            .all(|(import, comment)| written.contains(&(import.trim(), comment.as_str())))
        && comments(&kept) == comments(&moved)
}

#[test]
fn only_a_comment_that_stays_with_its_import_may_differ() {
    let source = "use b;\nuse a; // a\nfn  f() { x(); /* k */ y() }\n";
    let body = "fn f() {\n    x(); // k\n    y()\n}\n";
    let got = format!("use a; // a\nuse b;\n{body}");
    let expected = format!("use a;\nuse b; // a\n{body}");
    let is_fine = differs_only_in_the_comment_of_an_import;
    assert!(is_fine(source, &got, &expected));
    for expected in [
        format!("use a;\nuse b;\n{body}"),
        format!("use b;\nuse a; // a\n{body}"),
        "use a;\nuse b; // a\nfn f() {\n    y()\n    x(); // k\n}\n".to_owned(),
        "use a;\nuse b; // a\nfn f() {\n  x(); // k\n    y()\n}\n".to_owned(),
        "use a;\nuse b; // a\nfn f() {\n    x();\n    y()\n}\n".to_owned(),
    ] {
        assert!(!is_fine(source, &got, &expected), "{expected}");
    }
    assert!(!is_fine(source, &expected, &got));
    assert!(!is_fine(
        "use b;\nuse a;\n",
        "use b;\nuse a;\n",
        "use a;\nuse b;\n"
    ));
}

#[test]
fn only_code_that_rustfmt_leaves_may_differ() {
    let source = "fn  f() {\n  a( b );\n}\n/// a\n///\nfn  g() {}\n\nfn  h() {}\n";
    let got = "fn f() {\n    a(b);\n}\n/// a\n///\nfn g() {}\n";
    for (expected, is_fine) in [
        ("fn f() {\n  a( b );\n}\n/// a\n///\nfn g() {}\n", true),
        ("fn f() {\n    a(b);\n}\n/// a\nfn g() {}\n", false),
        ("fn f() {\n    a( b);\n}\n/// a\n///\nfn g() {}\n", false),
        ("/// a\n///\nfn g() {}\nfn f() {\n    a(b);\n}\n", false),
        ("fn f() {\n    a(b);\n}\n\n/// a\n///\nfn g() {}\n", false),
        ("fn f() {\n}\n/// a\n///\nfn g() {}\n", false),
    ] {
        assert_eq!(
            differs_where_rustfmt_gives_up(source, got, expected),
            is_fine,
            "{expected}"
        );
    }
}

#[test]
fn only_a_macro_that_sees_a_split_import_may_differ() {
    let source = "fn  f() {}\nm!({\n  use a::{b, c};\n  f( 1 )\n});\n";
    let got = "fn f() {}\nm!({\n  use a::{b, c};\n  f( 1 )\n});\n";
    let expected = "fn f() {}\nm!({\n    use a::b;\n    use a::c;\n    f(1)\n});\n";
    let is_fine = differs_only_in_macros_with_imports;
    assert!(is_fine(source, got, expected));
    for expected in [
        got,
        "fn f() {}\nm!({\n    use a::{b, c};\n    f(1)\n});\n",
        "fn f() {}\nm!({\n    use a::b;\n    use a::d;\n    f(1)\n});\n",
        "fn f() {}\nm!({\n    use a::b;\n    use a::c;\n    f(2)\n});\n",
        "fn f()  {}\nm!({\n    use a::b;\n    use a::c;\n    f(1)\n});\n",
        "fn f() {}\nm!({\n    use a::b;\n    use a::c;\n    f(1)\n});\nn!();\n",
        "fn f() {}\nm!({\n    use a::b;\n    use a::c;\n    f(1)\n);\n",
    ] {
        assert!(!is_fine(source, got, expected), "{expected}");
    }
    assert!(!is_fine(
        &source.replace("f( 1 )", "f( 1  )"),
        got,
        expected
    ));
    assert!(!is_fine(
        "use a::{b, c};\n",
        "use a::{b, c};\n",
        "use a::b;\nuse a::c;\n"
    ));
}

#[test]
fn a_kept_line_break_in_a_block_comment_may_differ() {
    let kept = "/*! a  \nb\n*/\nfn f() {}\n";
    let cut = "/*! a\nb\n*/\nfn f() {}\n";
    assert!(differs_only_in_kept_comments(kept, kept, cut));
    assert!(!differs_only_in_kept_comments(cut, kept, cut));
    assert!(!differs_only_in_kept_comments(cut, cut, kept));
}

#[test]
fn only_kept_comments_may_differ_from_rustfmt() {
    let source = "/// a\n///\n/// b\nfn f() {}\n/// c\nfn g() {}\n";
    let joined = "/// a\n/// b\nfn f() {}\n/// c\nfn g() {}\n";
    let swapped = "/// c\nfn f() {}\n/// a\n///\n/// b\nfn g() {}\n";
    assert!(!differs_only_in_kept_comments(source, joined, source));
    assert!(!differs_only_in_kept_comments(source, swapped, source));
    for (source, got, expected) in [
        (
            "mod m {\n    /// a\n    fn f() {}\n}\n",
            "mod m {\n/// a\n    fn f() {}\n}\n",
            "mod m {\n    /// a\n    fn f() {}\n}\n",
        ),
        (
            "mod m {\n/// a  \n/// b\n    fn f() {}\n}\n",
            "mod m {\n    /// a  \n/// b\n    fn f() {}\n}\n",
            "mod m {\n    /// a\n    /// b\n    fn f() {}\n}\n",
        ),
        (
            "/* a */ fn  f() {}\n",
            "/* a */ fn  f() {}\n",
            "/* a */ fn f() {}\n",
        ),
        (
            "/// a \nfn f() {}\n",
            "/// a \nfn f() {}\n",
            "/// a\nfn f() {}\n",
        ),
    ] {
        assert!(!differs_only_in_kept_comments(source, got, expected));
    }
    let source = "/// a\n/// # b\nfn  f() {}\n";
    let expected = "/// a # b\nfn f() {}\n";
    let kept = "/// a\n/// # b\nfn f() {}\n";
    let invented = "/// a\n/// b\nfn f() {}\n";
    assert!(differs_only_in_kept_comments(source, kept, expected));
    assert!(!differs_only_in_kept_comments(source, source, expected));
    assert!(!differs_only_in_kept_comments(source, invented, expected));
    let source = "/// a\n/// a b\nfn f() {}\n";
    let dropped = "/// a b\nfn f() {}\n";
    assert!(!differs_only_in_kept_comments(source, dropped, source));
    let source = "/// a\n/// # b\nfn  f() {}\n";
    assert!(!differs_only_in_kept_comments(
        source,
        "fn f() {}\n",
        expected
    ));
    assert!(!differs_only_in_kept_comments(
        source,
        "/// a\n/// # b\n  fn f() {}\n",
        expected
    ));
}

#[test]
fn only_kept_strings_may_differ_from_rustfmt() {
    let expected = "f(\n    m!(\"a\n    b\"),\n);\ng(\"x\");\n    h(\"y\");\n";
    let kept = "f(\n    m!(\"a\n  b\"),\n);\ng(\"x\");\n    h(\"y\");\n";
    let unformatted = "f(\n    m!(\"a\n  b\"),\n);\ng(\"x\");\n  h(\"y\");\n";
    assert!(differs_only_in_kept_strings(kept, kept, expected));
    assert!(!differs_only_in_kept_strings("", kept, expected));
    assert!(!differs_only_in_kept_strings(
        unformatted,
        unformatted,
        expected
    ));
}

#[test]
fn only_kept_numbers_of_a_macro_that_sees_them_may_differ() {
    let source = "f(quote!([1,0xff]), 0xff);\n";
    let kept = "f(quote!([1, 0xff]), 0xFF);\n";
    let expected = "f(quote!([1, 0xFF]), 0xFF);\n";
    assert!(differs_only_in_kept_numbers(source, kept, expected));
    for (source, got, expected) in [
        ("f(quote!(0xFF));\n", kept, expected),
        ("m!(0xff);\n", "m!(0xff);\n", "m!(0xFF);\n"),
        ("quote!(a);\n", "quote!(a);\n", "quote!(A);\n"),
        (source, "f(quote!([1,0xff]), 0xFF);\n", expected),
        (source, kept, "f(quote!([1, 0xFF]), 0xFF);\n\n"),
    ] {
        assert!(
            !differs_only_in_kept_numbers(source, got, expected),
            "{got}"
        );
    }
}

#[test]
fn only_a_lost_attribute_is_a_reason_to_refuse() {
    let before = "#[cfg(a)]\nuse b;\n#[cfg(c)]\nuse b;\n";
    let after = "#[cfg(a)]\nuse b;\n";
    let reason =
        |token: &str| format!("formatting would change the meaning of the code at `{token}`");
    assert!(loses_an_attribute(before, after, &reason("c")));
    assert!(!loses_an_attribute(before, after, &reason("b")));
    assert!(!loses_an_attribute(before, after, "expected `c`"));
    assert!(!loses_an_attribute(before, before, &reason("c")));
    for (before, after, token) in [
        (
            "#[a(b, c)]\nfn  f() {}\n",
            "#[a(\n    b,\n    c,\n)]\nfn f() {}\n",
            "b",
        ),
        (
            "#[derive(A)]\n#[derive(B)]\nstruct S;\n",
            "#[derive(A, B)]\nstruct S;\n",
            "A",
        ),
        ("#[doc = \"a\"]\nfn f() {}\n", "/// a\nfn f() {}\n", "a"),
    ] {
        assert!(
            !loses_an_attribute(before, after, &reason(token)),
            "{before}"
        );
    }
}

#[test]
fn only_a_lost_import_is_a_reason_to_refuse() {
    let before = "#[cfg(a)]\npub use m::{X, Y};\n#[cfg(b)]\npub use m::X;\n";
    let lost = "#[cfg(a)]\npub use m::X;\n#[cfg(a)]\npub use m::Y;\n";
    let whole = "#[cfg(a)]\npub use m::X;\n#[cfg(a)]\npub use m::Y;\n#[cfg(b)]\npub use m::X;\n";
    let reason =
        |token: &str| format!("formatting would change the meaning of the code at `{token}`");
    assert!(loses_an_import(before, lost, &reason("pub")));
    assert!(!loses_an_import(before, lost, &reason("m")));
    assert!(!loses_an_import(before, lost, "expected `pub`"));
    assert!(!loses_an_import(before, whole, &reason("pub")));
}

#[test]
fn only_a_moved_comment_is_a_reason_to_refuse() {
    let before = "const B: u8 = 1; // TODO x\nconst A: u8 = 2;\n";
    let moved = "// TODO x\nconst A: u8 = 2;\nconst B: u8 = 1;\n";
    let reason =
        |token: &str| format!("formatting would change the meaning of the code at `{token}`");
    assert!(moves_a_comment(before, moved, &reason("TODO")));
    assert!(!moves_a_comment(before, moved, &reason("x")));
    assert!(!moves_a_comment(before, moved, "expected `TODO`"));
    for after in [
        "const A: u8 = 2;\nconst B: u8 = 1; // TODO x\n",
        "const A: u8 = 2;\nconst B: u8 = 1;\n",
    ] {
        assert!(!moves_a_comment(before, after, &reason("TODO")), "{after}");
    }
}

#[test]
fn only_a_fence_beside_a_condition_is_a_reason_to_refuse() {
    let before = "#![cfg_attr(a, doc = \"```\")]\n//! # b\n#![doc = \"```\"]\n";
    let after = "#![cfg_attr(a, doc = \"```\")]\n//! # b\n//!```\n";
    let is_fine = turns_a_fence_beside_a_condition_into_a_comment;
    let reason = "formatting would change the meaning of the code at `# b`";
    assert!(is_fine(before, after, reason));
    assert!(!is_fine(before, before, reason));
    assert!(!is_fine(
        before,
        after,
        "formatting would change the meaning of the code at `b`"
    ));
}

fn rasp_fmt(root: &Path) -> (BTreeMap<String, String>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .env("RASP_NO_CACHE", "1")
        .current_dir(root)
        .env("PATH", "")
        .env("NO_COLOR", "1")
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let refused = printed
        .lines()
        .filter_map(|line| line.trim().strip_prefix("failed "))
        .filter_map(|line| line.split_once("  "))
        .map(|(path, reason)| (path.replace('\\', "/"), reason.to_owned()))
        .collect();
    (refused, printed)
}

#[derive(Default)]
struct Found {
    changed: usize,
    comments: Vec<String>,
    strings: Vec<String>,
    numbers: Vec<String>,
    macros: Vec<String>,
    refused: Vec<String>,
    left: Vec<String>,
    wrong: Vec<String>,
}

impl Found {
    fn add(
        &mut self,
        name: String,
        case: &Case,
        got: &str,
        answers: (Option<&str>, Option<&str>),
        (rustfmt_keeps, rustfmt_writes): (impl Fn() -> bool, impl Fn() -> bool),
    ) {
        let text = case.text.as_str();
        match answers {
            (Some(_), None) if got == text => {}
            (None, Some(expected)) if got == expected => {}
            (Some(reason), Some(expected))
                if got == text
                    && (rewrites_a_string(got, expected, reason)
                        || loses_an_attribute(got, expected, reason)
                        || loses_an_import(got, expected, reason)
                        || moves_a_comment(got, expected, reason)
                        || turns_a_fence_beside_a_condition_into_a_comment(
                            got, expected, reason,
                        )) =>
            {
                self.refused.push(name);
            }
            (None, Some(expected)) if differs_only_in_kept_strings(text, got, expected) => {
                self.strings.push(name);
            }
            (None, Some(expected)) if differs_only_in_kept_numbers(text, got, expected) => {
                self.numbers.push(name);
            }
            (None, Some(expected))
                if differs_only_in_kept_comments(text, got, expected)
                    || differs_only_in_kept_docs(text, got, expected)
                    || differs_only_in_the_comment_of_an_import(text, got, expected) =>
            {
                self.comments.push(name);
            }
            (None, Some(expected)) if differs_only_in_macros_with_imports(text, got, expected) => {
                self.macros.push(name);
            }
            (None, Some(expected))
                if differs_only_in_kept_comments(got, got, expected) && rustfmt_writes() =>
            {
                self.comments.push(name);
            }
            (None, Some(expected))
                if differs_where_rustfmt_gives_up(text, got, expected) && rustfmt_keeps() =>
            {
                self.left.push(name);
            }
            _ => self
                .wrong
                .push(format!("{name} from {}", case.source.display())),
        }
    }
}

struct Limits {
    comments: usize,
    strings: usize,
    numbers: usize,
    macros: usize,
    refused: usize,
    left: usize,
}

fn compare(rustfmt: &Path, configs: &[&str], toolchain: &str, limits: &Limits) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let cases = lay_out(&root, configs, toolchain);
    assert!(cases.len() >= 2_000, "only {} files", cases.len());
    let (refused, printed) = rasp_fmt(&root);
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get);
    let results: Vec<Found> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Found::default();
                    while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let dir = case.path.parent().unwrap();
                        let expected = settled(rustfmt, dir, &case.edition, &case.text)
                            .map(|expected| as_in_a_file(&case.text, expected));
                        let got = std::fs::read_to_string(&case.path).unwrap();
                        let name = case.path.strip_prefix(&root).unwrap().to_string_lossy();
                        let refusal = refused.get(&*name.replace('\\', "/"));
                        let refusal = refusal.map(String::as_str);
                        let name = name.into_owned();
                        found.changed += usize::from(got != case.text);
                        let rustfmt_keeps =
                            || settled(rustfmt, dir, &case.edition, &got).as_ref() == Some(&got);
                        let rustfmt_writes = || {
                            let run =
                                |text: &String| run_rustfmt(rustfmt, dir, &case.edition, text);
                            std::iter::successors(run(&case.text), run)
                                .take(8)
                                .any(|written| written == got)
                        };
                        found.add(
                            name,
                            case,
                            &got,
                            (refusal, expected.as_deref()),
                            (rustfmt_keeps, rustfmt_writes),
                        );
                    }
                    found
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect()
    });
    let changed: usize = results.iter().map(|found| found.changed).sum();
    assert!(changed > 500, "only {changed} files needed formatting");
    let named = |pick: fn(&Found) -> &Vec<String>| -> Vec<&String> {
        results.iter().flat_map(pick).collect()
    };
    for (what, files, most) in [
        (
            "keep a comment that it changes",
            named(|found| &found.comments),
            limits.comments,
        ),
        (
            "keep a string that it changes",
            named(|found| &found.strings),
            limits.strings,
        ),
        (
            "keep a number that it changes",
            named(|found| &found.numbers),
            limits.numbers,
        ),
        (
            "keep a macro whose imports it splits",
            named(|found| &found.macros),
            limits.macros,
        ),
        (
            "are refused because it changes their code",
            named(|found| &found.refused),
            limits.refused,
        ),
        (
            "are formatted where it gives up",
            named(|found| &found.left),
            limits.left,
        ),
        ("differ", named(|found| &found.wrong), 0),
    ] {
        println!("{} of {} files {what}", files.len(), cases.len());
        assert!(
            files.len() <= most,
            "{} of {} files {what}, {VERSION} is the measure and {most} are expected:\n{files:#?}\n{printed}",
            files.len(),
            cases.len()
        );
    }
}

#[test]
fn rust_files_match_rustfmt() {
    if let Some(rustfmt) = official("RASP_PARITY_RUSTFMT", "rustfmt") {
        let limits = Limits {
            comments: 2,
            strings: 2,
            numbers: 1,
            macros: 0,
            refused: 0,
            left: 0,
        };
        compare(&rustfmt, &STABLE, "stable\n", &limits);
    }
}

#[test]
fn unstable_options_match_nightly_rustfmt() {
    if let Some(rustfmt) = official("RASP_PARITY_RUSTFMT_NIGHTLY", "rustfmt-nightly") {
        let limits = Limits {
            comments: 35,
            strings: 0,
            numbers: 0,
            macros: 6,
            refused: 6,
            left: 6,
        };
        let toolchain = "[toolchain]\nchannel = \"nightly\"\n";
        compare(&rustfmt, &NIGHTLY, toolchain, &limits);
    }
}
