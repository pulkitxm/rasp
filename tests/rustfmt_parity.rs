use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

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

struct Official {
    path: PathBuf,
    version: String,
}

fn version_in(rustfmt: &Path, dir: &Path) -> String {
    let mut command = Command::new(rustfmt);
    let output = command.arg("--version").current_dir(dir).output();
    output.map_or_else(
        |error| error.to_string(),
        |output| String::from_utf8_lossy(&output.stdout).trim().to_owned(),
    )
}

fn official(variable: &str, fallback: &str) -> Option<Official> {
    let path = std::env::var_os(variable).map_or_else(|| PathBuf::from(fallback), PathBuf::from);
    let version = version_in(&path, Path::new("."));
    if version.starts_with(VERSION) {
        return Some(Official { path, version });
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{variable} must point at {VERSION} in CI, found `{version}`"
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

struct Sources {
    files: Vec<Source>,
    notes: Vec<String>,
}

fn packed(package: &Path) -> Option<BTreeMap<PathBuf, u64>> {
    let index = package.parent()?;
    let cache = index.parent()?.with_file_name("cache");
    let mut name = package.file_name()?.to_owned();
    name.push(".crate");
    let archive = std::fs::File::open(cache.join(index.file_name()?).join(name)).ok()?;
    let archive = flate2::read::GzDecoder::new(std::io::BufReader::new(archive));
    let mut packed = BTreeMap::new();
    for entry in tar::Archive::new(archive).entries().ok()? {
        let entry = entry.ok()?;
        _ = packed.insert(index.join(entry.path().ok()?), entry.size());
    }
    Some(packed)
}

fn as_packed(package: &Path, files: &mut Vec<Source>, packed: &BTreeMap<PathBuf, u64>) -> usize {
    let size = |path: &Path| path.metadata().map(|file| file.len()).ok();
    let changed: Vec<_> = packed
        .iter()
        .filter(|(path, _)| path.extension().is_some_and(|extension| extension == "rs"))
        .filter(|(path, packed)| size(path) != Some(**packed))
        .map(|(path, _)| path)
        .collect();
    assert!(
        changed.is_empty(),
        "{} is not what its archive holds, delete the folder and cargo unpacks it again: {changed:#?}",
        package.display()
    );
    let before = files.len();
    files.retain(|file| packed.contains_key(&file.path));
    before - files.len()
}

fn sources() -> Sources {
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
    let found: Vec<(Vec<Source>, Option<String>)> = packages
        .into_par_iter()
        .map(|(dir, edition)| {
            let mut files = Vec::new();
            rust_files(&dir, edition, &mut files);
            let note = match packed(&dir).map(|packed| as_packed(&dir, &mut files, &packed)) {
                Some(0) => None,
                Some(added) => Some(format!("left out {added} files that somebody added to it")),
                None => Some("no archive to compare it with".to_owned()),
            };
            (files, note.map(|note| format!("{}: {note}", dir.display())))
        })
        .collect();
    let (files, notes): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let files: Vec<Source> = files.into_iter().flatten().collect();
    let step = files.len().div_euclid(SAMPLE).max(1);
    let mut notes: Vec<String> = notes.into_iter().flatten().collect();
    notes.push(format!("every file {step} of {} is compared", files.len()));
    let files = files.into_iter().step_by(step).collect();
    Sources { files, notes }
}

fn piped(rustfmt: &Path, dir: &Path, edition: &str, text: &str) -> Output {
    let mut child = Command::new(rustfmt)
        .args(["--emit=stdout", "--quiet"])
        .arg(format!("--edition={edition}"))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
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

fn complaint(rustfmt: &Path, dir: &Path, edition: &str, text: &str) -> String {
    let output = piped(rustfmt, dir, edition, text);
    let said = String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        "rustfmt changes its own output again and again".to_owned()
    } else {
        let said: Vec<&str> = said.lines().take(4).collect();
        format!("rustfmt fails, {}: {}", output.status, said.join(" | "))
    }
}

fn first_difference(got: &str, expected: &str) -> String {
    let mut lines = got.lines().zip(expected.lines()).enumerate();
    lines
        .find(|(_, (got, expected))| got != expected)
        .map_or_else(
            || "one of the two ends early, or only the line ends differ".to_owned(),
            |(at, (got, expected))| {
                format!(
                    "line {}: rasp has `{got}`, rustfmt has `{expected}`",
                    at + 1
                )
            },
        )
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

fn first_runs(rustfmt: &Path, dir: &Path, edition: &str, text: &str) -> Vec<String> {
    std::iter::successors(run_rustfmt(rustfmt, dir, edition, text), |text| {
        run_rustfmt(rustfmt, dir, edition, text)
    })
    .take(8)
    .collect()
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

fn lay_out(root: &Path, configs: &[&str], toolchain: &str) -> (Vec<Case>, Vec<String>) {
    std::fs::write(root.join("rust-toolchain"), toolchain).unwrap();
    let mut cases = Vec::new();
    let Sources { files, notes } = sources();
    for (index, Source { path, edition }) in files.into_iter().enumerate() {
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
    (cases, notes)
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

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
}

fn loses_an_import(before: &str, after: &str, reason: &str) -> bool {
    let Some(token) = reason_token(reason) else {
        return false;
    };
    let times = |text: &str| -> usize {
        text.split(';')
            .filter_map(|statement| Some(statement.rsplit_once("use ")?.1))
            .map(|tree| words(tree).filter(|word| *word == token).count())
            .sum()
    };
    times(after) < times(before)
}

fn moves_a_comment_off_its_line(before: &str, after: &str, reason: &str) -> bool {
    let Some(token) = reason_token(reason) else {
        return false;
    };
    let comment = format!("// {token}");
    let behind_code = |text: &str| {
        text.lines()
            .filter_map(|line| line.trim().strip_suffix(&comment))
            .filter(|code| !code.is_empty())
            .count()
    };
    let alone = |text: &str| text.lines().filter(|line| line.trim() == comment).count();
    behind_code(after) < behind_code(before) && alone(after) > alone(before)
}

fn split_macro_calls(text: &str) -> (Vec<&str>, Vec<Vec<&str>>) {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let (mut outside, mut calls) = (Vec::new(), Vec::new());
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        outside.push(line);
        if ["! {", "!({"].iter().any(|open| line.ends_with(open)) {
            let mut call = Vec::new();
            for inner in lines.by_ref() {
                if !inner.trim().is_empty() && indent(inner) <= indent(line) {
                    outside.push(inner);
                    break;
                }
                call.push(inner);
            }
            calls.push(call);
        }
    }
    (outside, calls)
}

fn split_imports(call: &[&str]) -> (Vec<String>, Vec<String>) {
    let (mut code, mut imports) = (Vec::new(), Vec::new());
    let mut lines = call.iter().map(|line| line.trim());
    while let Some(line) = lines.next() {
        if line.is_empty() {
            continue;
        }
        if !(line.starts_with("use ") || line.starts_with("pub") && line.contains(" use ")) {
            code.push(line.to_owned());
            continue;
        }
        let mut import = line.to_owned();
        while !import.ends_with(';') {
            let Some(line) = lines.next() else {
                break;
            };
            import.push_str(line);
        }
        let mut above = String::new();
        while let Some(attribute) = code.pop_if(|line| line.starts_with("#[")) {
            above.push_str(&attribute);
        }
        let import = import.trim_end_matches(';');
        let (path, names) = import
            .split_once("::{")
            .or_else(|| import.rsplit_once("::"))
            .unwrap_or(("", import));
        imports.extend(
            names
                .trim_end_matches('}')
                .split(',')
                .filter(|name| !name.trim().is_empty())
                .map(|name| format!("{above}{path}::{}", name.trim())),
        );
    }
    imports.sort();
    (code, imports)
}

fn differs_only_in_kept_macro_calls(source: &str, got: &str, expected: &str) -> bool {
    let (outside, kept) = split_macro_calls(got);
    let (expected_outside, changed) = split_macro_calls(expected);
    let written: Vec<&str> = source.lines().collect();
    outside == expected_outside
        && kept.len() == changed.len()
        && kept.iter().zip(&changed).all(|(kept, changed)| {
            kept == changed
                || written.windows(kept.len()).any(|window| window == kept)
                    && split_imports(kept) == split_imports(changed)
        })
}

fn is_a_run_of_rustfmt(got: &str, expected: &str, runs: impl Fn() -> Vec<String>) -> bool {
    let without_marks = |text: &str| -> Vec<String> {
        text.split_whitespace()
            .filter(|word| !["//", "/*", "*/", "*"].contains(word))
            .map(str::to_owned)
            .collect()
    };
    without_marks(got) == without_marks(expected) && runs().iter().any(|run| run == got)
}

fn conditional_imports(text: &str) -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    for part in text.split("#[cfg(").skip(1) {
        let Some((condition, item)) = part.split_once(")]") else {
            continue;
        };
        let item = item.trim_start();
        let item = item.strip_prefix("pub ").unwrap_or(item);
        let Some((path, _)) = item
            .strip_prefix("use ")
            .and_then(|item| item.split_once(';'))
        else {
            continue;
        };
        let (parent, names) = path
            .strip_suffix('}')
            .and_then(|path| path.split_once('{'))
            .unwrap_or(("", path));
        let names = names.split(',').map(str::trim);
        for name in names.filter(|name| !name.is_empty()) {
            _ = found.insert((condition.to_owned(), format!("{parent}{name}")));
        }
    }
    found
}

fn loses_an_import_with_another_condition(before: &str, after: &str, reason: &str) -> bool {
    let Some(token) = reason_token(reason) else {
        return false;
    };
    let after = conditional_imports(after);
    conditional_imports(before)
        .iter()
        .filter(|import| !after.contains(import))
        .filter(|(condition, path)| {
            ["pub", "use"].contains(&token)
                || words(condition).any(|word| word == token)
                || path.split("::").next() == Some(token)
        })
        .any(|(_, lost)| after.iter().any(|(_, path)| path == lost))
}

fn loses_a_configured_import(before: &str, after: &str, reason: &str) -> bool {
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
    let written: HashSet<(String, String)> = before.lines().filter_map(behind).collect();
    let alone: HashSet<&str> = after
        .lines()
        .filter_map(|line| line.trim().strip_prefix("// "))
        .collect();
    let code: HashSet<&str> = after.lines().map(str::trim).collect();
    reason_token(reason).is_some_and(|token| {
        written.iter().any(|found| {
            let behind_other_code = kept
                .iter()
                .any(|moved| moved.1 == found.1 && !written.contains(moved));
            (found.1 == token || found.1.split_whitespace().next() == Some(token))
                && !kept.contains(found)
                && code.contains(&*found.0)
                && (alone.contains(&*found.1) || behind_other_code)
        })
    })
}

fn loses_an_empty_comment(before: &str, after: &str, reason: &str) -> bool {
    let comments = |text: &str| -> (usize, Vec<String>) {
        let lines = text.lines().map(str::trim);
        let (empty, told): (Vec<&str>, Vec<&str>) = lines
            .filter(|line| line.starts_with("//"))
            .partition(|line| *line == "//");
        (empty.len(), told.into_iter().map(str::to_owned).collect())
    };
    let ((empty, told), (left, kept)) = (comments(before), comments(after));
    reason_token(reason) == Some("//") && left < empty && told == kept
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

fn end_of_string(text: &str) -> Option<usize> {
    let raw = text.strip_prefix('r').map(|rest| {
        let after = rest.trim_start_matches('#');
        (rest.len() - after.len(), after)
    });
    if let Some((hashes, after)) = raw {
        let inside = after.strip_prefix('"')?;
        let end = format!("\"{}", "#".repeat(hashes));
        return Some(hashes + 2 + inside.find(&end)? + end.len());
    }
    let mut is_escaped = false;
    let inside = text.strip_prefix('"')?;
    let end = inside.find(|c| {
        let ends = c == '"' && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        ends
    })?;
    Some(end + 2)
}

fn lines_in_strings(text: &str) -> HashSet<usize> {
    let mut lines = HashSet::new();
    let mut line = 0;
    let mut rest = text;
    let mut is_in_word = false;
    while let Some(first) = rest.chars().next() {
        let length = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("'\"'") {
            3
        } else if rest.starts_with("'\\\"'") {
            4
        } else if let Some(end) = end_of_string(rest).filter(|_| first == '"' || !is_in_word) {
            let breaks = rest.split_at(end).0.matches('\n').count();
            if breaks > 0 {
                lines.extend(line..=line + breaks);
            }
            end
        } else {
            first.len_utf8()
        };
        is_in_word = first.is_alphanumeric() && !matches!(first, 'b' | 'c') || first == '_';
        let (passed, after) = rest.split_at(length);
        line += passed.matches('\n').count();
        rest = after;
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

fn shown_calls(text: &str) -> Option<(String, Vec<String>)> {
    let mut outside = String::new();
    let mut calls = Vec::new();
    let mut rest = text;
    while let Some(at) = KEEP_THEIR_TOKENS
        .iter()
        .filter_map(|name| Some(rest.find(name)? + name.len()))
        .min()
    {
        let (before, call) = rest.split_at(at);
        outside.push_str(before);
        let (call, after) = call.split_at(end_of_group(call)?);
        calls.push(call.split_whitespace().collect());
        rest = after;
    }
    Some((outside + rest, calls))
}

fn differs_only_in_kept_tokens(source: &str, got: &str, expected: &str) -> bool {
    let (Some(source), Some(kept), Some(changed)) =
        (shown_calls(source), shown_calls(got), shown_calls(expected))
    else {
        return false;
    };
    let plain = |call: &String| {
        call.replace(",}", "}")
            .replace(".0)", ".)")
            .replace(",)", ")")
    };
    kept.0 == changed.0
        && kept.1.len() == changed.1.len()
        && kept.1 != changed.1
        && kept.1.iter().zip(&changed.1).all(|(kept, changed)| {
            kept == changed || source.1.contains(kept) && plain(kept) == plain(changed)
        })
}

type Blocks<'a> = Vec<(usize, Vec<&'a str>)>;

fn split_comments(text: &str) -> (Vec<&str>, Blocks<'_>) {
    let mut code = Vec::new();
    let mut blocks: Blocks<'_> = Vec::new();
    let mut depth = 0;
    let mut last_kind = "";
    for written in text.lines() {
        let line = written.trim_start();
        if depth == 0 {
            let kinds = ["////", "///", "//!", "//", "/*"];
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
        let end = (depth > 0 || line.starts_with("/*"))
            .then(|| end_of_block(written, &mut depth))
            .flatten();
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

fn end_of_block(line: &str, depth: &mut usize) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = line.get(from..)?.find(['/', '*']) {
        let at = from + found;
        let mark = line.get(at..at + 2);
        from = at
            + if matches!(mark, Some("/*" | "*/")) {
                2
            } else {
                1
            };
        match mark {
            Some("/*") => *depth += 1,
            Some("*/") if *depth <= 1 => {
                *depth = 0;
                return Some(from);
            }
            Some("*/") => *depth -= 1,
            _ => {}
        }
    }
    None
}

fn comment_words<'a>(lines: &[&'a str]) -> BTreeSet<&'a str> {
    lines
        .iter()
        .flat_map(|line| line.split(|c: char| !c.is_alphanumeric()))
        .collect()
}

fn doc_text<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let later = lines.get(1..).unwrap_or_default();
    let indent = later
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or_default();
    later
        .iter()
        .map(|line| line.get(indent..).unwrap_or_default())
        .collect()
}

fn keeps_the_text_of_a_doc(source: &str, got: &[&str], expected: &[&str]) -> bool {
    let is_doc = |line: &&str| line.starts_with("/*!") || line.starts_with("/**");
    got.first().is_some_and(is_doc)
        && source.contains(&got.join("\n"))
        && doc_text(got) != doc_text(expected)
}

fn puts_a_tab_into_shown_text(got: &[&str], expected: &[&str]) -> bool {
    let has_tab = |line: &str| {
        line.chars()
            .take_while(|c| c.is_whitespace())
            .any(|c| c == '\t')
    };
    let strings = lines_in_strings(&got.join("\n"));
    let mut language = None;
    let mut is_changed = false;
    for (index, (kept, changed)) in got.iter().zip(expected).enumerate() {
        if let Some(info) = kept.trim_start().strip_prefix("```") {
            language = language.is_none().then(|| info.trim().to_owned());
        }
        let is_shown = strings.contains(&index)
            || language.as_ref().is_some_and(|language| {
                ![
                    "",
                    "rust",
                    "ignore",
                    "no_run",
                    "should_panic",
                    "compile_fail",
                ]
                .contains(&language.as_str())
            });
        is_changed |= is_shown && !has_tab(kept) && has_tab(changed);
    }
    is_changed
}

fn is_kept(source: &str, written: &HashSet<Vec<&str>>, got: &[&str], expected: &[&str]) -> bool {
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
        && (!trimmed(got)
            || keeps_a_line_break
            || keeps_the_text_of_a_doc(source, got, expected)
            || puts_a_tab_into_shown_text(got, expected))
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
            got == expected || got.0 == expected.0 && is_kept(source, &written, &got.1, &expected.1)
        })
}

fn differs_only_in_a_kept_empty_comment(source: &str, got: &str, expected: &str) -> bool {
    let got: Vec<&str> = got.lines().collect();
    let expected: Vec<&str> = expected.lines().collect();
    let source: Vec<&str> = source.lines().collect();
    let is_empty = |line: &&str| line.trim() == "//";
    let code = |lines: &[&str]| -> String {
        let lines = lines.iter().filter(|line| !is_empty(line));
        let words = lines.flat_map(|line| line.split_whitespace());
        words.collect()
    };
    let diff = similar::capture_diff_slices(similar::Algorithm::Myers, &got, &expected);
    diff.iter()
        .filter(|op| !matches!(op.tag(), similar::DiffTag::Equal))
        .all(|op| {
            let got = got.get(op.old_range()).unwrap_or_default();
            let expected = expected.get(op.new_range()).unwrap_or_default();
            got.iter().any(is_empty)
                && !expected.iter().any(is_empty)
                && code(got) == code(expected)
                && source.windows(got.len()).any(|window| {
                    let window = window.iter().map(|line| line.trim());
                    window.eq(got.iter().map(|line| line.trim()))
                })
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

fn names_and_code(text: &str) -> (BTreeSet<String>, String) {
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
                    && names_and_code(kept) == names_and_code(split)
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

fn differs_only_in_joined_docs(source: &str, got: &str, expected: &str) -> bool {
    fn groups(text: &str) -> (Vec<&str>, Vec<(usize, Vec<&str>)>) {
        let (code, blocks) = split_comments(text);
        let mut groups: Vec<(usize, Vec<&str>)> = Vec::new();
        for (at, lines) in blocks {
            let lines = lines.into_iter().map(str::trim);
            match groups.last_mut() {
                Some(group) if group.0 == at => group.1.extend(lines),
                _ => groups.push((at, lines.collect())),
            }
        }
        (code, groups)
    }
    let is_joined = |lines: &[&str]| {
        lines.windows(2).any(|pair| {
            pair[0].ends_with("*/") && ["/**", "///"].iter().any(|d| pair[1].starts_with(d))
        })
    };
    let written = groups(source).1;
    let (kept, changed) = (groups(got), groups(expected));
    got != expected
        && kept.0 == changed.0
        && kept.1.len() == changed.1.len()
        && kept.1.iter().zip(&changed.1).all(|(kept, changed)| {
            kept == changed
                || kept.0 == changed.0
                    && is_joined(&kept.1)
                    && changed.1.iter().all(|line| line.starts_with("///"))
                    && comment_words(&kept.1) == comment_words(&changed.1)
                    && written.iter().any(|(_, lines)| *lines == kept.1)
        })
}

fn split_import(line: &str) -> (&str, &str) {
    let words = ["use ", "mod ", "pub ", "extern "];
    let is_import = words.iter().any(|word| line.trim_start().starts_with(word));
    line.split_once(';')
        .filter(|(before, _)| is_import || *before == "}")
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
fn a_comment_in_a_comment_is_a_part_of_it() {
    let source = "/*\n * a\n  b();\n  /*\n  c();\n  */\n  d();\n*/\nfn  f() {}\n";
    let got = "/*\n * a\n  b();\n  /*\n  c();\n  */\n  d();\n*/\nfn f() {}\n";
    let expected = "// a\n// b();\n//\n// c();\n// /\n// d();\nfn f() {}\n";
    let is_fine = differs_only_in_kept_comments;
    assert!(is_fine(source, got, expected));
    for expected in [
        "// a\n// b();\n//\n// c();\n// /\nfn f() {}\n",
        "// a\n// b();\n//\n// c();\n// /\n// d();\nfn f()  {}\n",
        "// a\n// b();\n//\n// c();\n// /\nd();\nfn f() {}\n",
    ] {
        assert!(!is_fine(source, got, expected), "{expected}");
    }
    assert!(!is_fine(&source.replace("  c()", "  e()"), got, expected));
    let (code, blocks) = split_comments("/* a /* b */ c */ d\n/**/ e\n");
    assert_eq!(code, [" d", " e"]);
    assert_eq!(blocks.len(), 2);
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
fn a_kept_empty_comment_may_hold_a_chain_open() {
    let is_fine = differs_only_in_a_kept_empty_comment;
    let source = "fn f() {\n  a()\n    //\n    .b(1)\n}\n";
    let kept = "fn f() {\n\ta()\n\t\t//\n\t\t.b(1)\n}\n";
    let joined = "fn f() {\n\ta().b(1)\n}\n";
    assert!(is_fine(source, kept, joined));
    assert!(!is_fine(source, joined, kept));
    assert!(!is_fine(joined, kept, joined));
    assert!(!is_fine(source, kept, "fn f() {\n\ta().b(2)\n}\n"));
    let named = "fn f() {\n\ta()\n\t\t// c\n\t\t.b(1)\n}\n";
    assert!(!is_fine(named, named, joined));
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
fn only_a_block_of_docs_that_rustfmt_joins_may_differ() {
    let source = "/** a\n * b\n */\n/** c */\nfn  f() {}\n/** d */\nfn g() {}\n";
    let kept = "/** a\n * b\n */\n/** c */\nfn f() {}\n/** d */\nfn g() {}\n";
    let joined = "/// a\n/// b\n/// /\n/// c\nfn f() {}\n/** d */\nfn g() {}\n";
    assert!(differs_only_in_joined_docs(source, kept, joined));
    for (source, got, expected) in [
        ("", kept, joined),
        (source, source, joined),
        (
            source,
            kept,
            "/// a\n/// b\nfn f() {}\n/** d */\nfn g() {}\n",
        ),
        (
            source,
            kept,
            "/** a\n * b\n * c */\nfn f() {}\n/** d */\nfn g() {}\n",
        ),
        (
            source,
            kept,
            "/// a\n/// b\n/// c\nfn f() {}\n/// d\nfn g() {}\n",
        ),
        (
            "/** d */\nfn g() {}\n",
            "/** d */\nfn g() {}\n",
            "/// d\nfn g() {}\n",
        ),
    ] {
        assert!(
            !differs_only_in_joined_docs(source, got, expected),
            "{got}{expected}"
        );
    }
}

#[test]
fn only_a_tab_in_text_that_is_shown_may_differ() {
    let docs = |fence: &str, indent: &str| format!("/*!\n{fence}\n{indent}a\");\n```\n*/\n");
    let differs = |fence: &str, got: &str, expected: &str| {
        let kept = docs(fence, got);
        differs_only_in_kept_comments(&kept, &kept, &docs(fence, expected))
    };
    assert!(differs("```text", "    ", "\t"));
    assert!(differs("```rust\nf(\"", "    ", "\t"));
    assert!(!differs("```rust", "    ", "\t"));
    assert!(!differs("```", "    ", "\t"));
    assert!(!differs("```text", "\t", "    "));
    assert!(!differs("```text", "    ", "  "));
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
fn a_string_ends_where_rust_ends_it() {
    let lines = |text: &str| {
        let mut lines: Vec<usize> = lines_in_strings(text).into_iter().collect();
        lines.sort_unstable();
        lines
    };
    for (text, expected) in [
        ("a(\"b\n\");\nc();\n", vec![0, 1]),
        ("r#\"a\"\nb\"#;\nc();\n", vec![0, 1]),
        ("br\"\\\";\n\"a\nb\";\n", vec![1, 2]),
        ("'\"';\nb('\\\"');\n", vec![]),
        ("// it is \"\nb();\n", vec![]),
        ("f(\"for\");\nb(\"\\\"\");\n", vec![]),
    ] {
        assert_eq!(lines(text), expected, "{text}");
    }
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
fn only_a_comma_or_a_zero_in_a_macro_that_shows_its_tokens_may_differ() {
    let source = "f(quote!(a = 2.));\ng( stringify!(A {\n  a: b, c: d }));\nh(1.);\n";
    let kept = "f(quote!(a = 2.));\ng(stringify!(A { a: b, c: d }));\nh(1.0);\n";
    let expected = "f(quote!(a = 2.0));\ng(stringify!(A {\n    a: b,\n    c: d,\n}));\nh(1.0);\n";
    assert!(differs_only_in_kept_tokens(source, kept, expected));
    for (source, got, expected) in [
        ("f(quote!(a = 3.));\n", kept, expected),
        (source, source, expected),
        (source, kept, kept),
        (source, "f(quote!(a = 2.));\n", "f(quote!(a = 3.0));\n"),
        ("m!(2.);\n", "m!(2.);\n", "m!(2.0);\n"),
    ] {
        assert!(!differs_only_in_kept_tokens(source, got, expected), "{got}");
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
fn only_a_lost_import_that_another_condition_keeps_is_a_reason_to_refuse() {
    let before = "#[cfg(not(a))]\npub use b::{\n    C, D,\n};\n#[cfg(a)]\npub use b::{C, E};\n";
    let split =
        "#[cfg(not(a))]\npub use b::C;\n#[cfg(not(a))]\npub use b::D;\n#[cfg(a)]\npub use b::E;\n";
    let whole = format!("{split}#[cfg(a)]\npub use b::C;\n");
    let reason = "formatting would change the meaning of the code at `pub`";
    let is_fine = loses_an_import_with_another_condition;
    assert!(is_fine(before, split, reason));
    assert!(!is_fine(before, &whole, reason));
    assert!(!is_fine(before, "#[cfg(not(a))]\npub use b::D;\n", reason));
    let at = |token: &str| format!("formatting would change the meaning of the code at `{token}`");
    assert!(!is_fine(before, split, &at("C")));
    assert!(is_fine(before, split, &at("a")));
    assert!(is_fine(before, split, &at("b")));
    assert!(!is_fine(before, &whole, &at("a")));
    let other = "#[cfg(not(a))]\npub use b::D;\n";
    assert!(!is_fine(before, &whole, &at("b")));
    assert!(!is_fine(before, other, &at("b")));
}

#[test]
fn only_a_lost_configured_import_is_a_reason_to_refuse() {
    let before = "#[cfg(a)]\npub use m::{X, Y};\n#[cfg(b)]\npub use m::X;\n";
    let lost = "#[cfg(a)]\npub use m::X;\n#[cfg(a)]\npub use m::Y;\n";
    let whole = "#[cfg(a)]\npub use m::X;\n#[cfg(a)]\npub use m::Y;\n#[cfg(b)]\npub use m::X;\n";
    let reason =
        |token: &str| format!("formatting would change the meaning of the code at `{token}`");
    assert!(loses_a_configured_import(before, lost, &reason("pub")));
    assert!(!loses_a_configured_import(before, lost, &reason("m")));
    assert!(!loses_a_configured_import(before, lost, "expected `pub`"));
    assert!(!loses_a_configured_import(before, whole, &reason("pub")));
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
    let swapped = "const A: u8 = 2; // TODO x\nconst B: u8 = 1;\n";
    assert!(moves_a_comment(before, swapped, &reason("TODO")));
    assert!(moves_a_comment(before, swapped, &reason("TODO x")));
    assert!(!moves_a_comment(before, swapped, &reason("const")));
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
        (rustfmt_keeps, rustfmt_writes, runs, complaint): (
            impl Fn() -> bool,
            impl Fn() -> bool,
            impl Fn() -> Vec<String>,
            impl Fn() -> String,
        ),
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
                        || loses_a_configured_import(got, expected, reason)
                        || moves_a_comment_off_its_line(got, expected, reason)
                        || loses_an_import_with_another_condition(got, expected, reason)
                        || moves_a_comment(got, expected, reason)
                        || loses_an_empty_comment(got, expected, reason)
                        || turns_a_fence_beside_a_condition_into_a_comment(
                            got, expected, reason,
                        )) =>
            {
                self.refused.push(name);
            }
            (None, Some(expected)) if differs_only_in_kept_strings(text, got, expected) => {
                self.strings.push(name);
            }
            (None, Some(expected))
                if differs_only_in_kept_numbers(text, got, expected)
                    || differs_only_in_kept_tokens(text, got, expected) =>
            {
                self.numbers.push(name);
            }
            (None, Some(expected))
                if differs_only_in_kept_comments(text, got, expected)
                    || differs_only_in_kept_docs(text, got, expected)
                    || differs_only_in_joined_docs(text, got, expected)
                    || differs_only_in_the_comment_of_an_import(text, got, expected)
                    || differs_only_in_a_kept_empty_comment(text, got, expected)
                    || is_a_run_of_rustfmt(got, expected, runs) =>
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
                if differs_where_rustfmt_gives_up(text, got, expected) && rustfmt_keeps()
                    || differs_only_in_kept_macro_calls(text, got, expected) =>
            {
                self.left.push(name);
            }
            (refusal, expected) => {
                let why = expected.map_or_else(complaint, |expected| {
                    refusal.map_or_else(
                        || first_difference(got, expected),
                        |reason| format!("rasp refuses it, {reason}"),
                    )
                });
                let source = case.source.display();
                self.wrong.push(format!("{name} from {source}, {why}"));
            }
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

fn compare(official: &Official, configs: &[&str], toolchain: &str, limits: &Limits) {
    let Official { path, version } = official;
    let rustfmt = path.as_path();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (cases, notes) = lay_out(&root, configs, toolchain);
    assert!(cases.len() >= 2_000, "only {} files", cases.len());
    assert_eq!(
        &version_in(rustfmt, &root),
        version,
        "{} is another version beside a rust-toolchain file, name the program itself with \
        `rustup which rustfmt --toolchain ...`",
        rustfmt.display()
    );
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
                        let runs = || first_runs(rustfmt, dir, &case.edition, &case.text);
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
                        let complains = || complaint(rustfmt, dir, &case.edition, &case.text);
                        found.add(
                            name,
                            case,
                            &got,
                            (refusal, expected.as_deref()),
                            (rustfmt_keeps, rustfmt_writes, runs, complains),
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
            "keep a number or a comma that it changes",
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
            "{} of {} files {what}, {version} is the measure and {most} are expected:\n{files:#?}\n\
            the sample depends on Cargo.lock and on nothing else: {notes:#?}\n{printed}",
            files.len(),
            cases.len()
        );
    }
}

#[test]
fn only_a_lost_import_is_a_reason_to_refuse() {
    let before = "#[cfg(a)]\nuse m::{x, y};\n#[cfg(not(a))]\nuse m::{x, z};\n";
    let lost = "#[cfg(a)]\nuse m::x;\n#[cfg(a)]\nuse m::y;\n#[cfg(not(a))]\nuse m::z;\n";
    let split = lost.replace(
        "#[cfg(not(a))]\n",
        "#[cfg(not(a))]\nuse m::x;\n#[cfg(not(a))]\n",
    );
    let reason =
        |name: &str| format!("formatting would change the meaning of the code at `{name}`");
    assert!(loses_an_import(before, lost, &reason("x")));
    assert!(!loses_an_import(before, lost, &reason("y")));
    assert!(!loses_an_import(before, &split, &reason("x")));
    assert!(!loses_an_import("f(x, x);\n", "f(x);\n", &reason("x")));
}

#[test]
fn only_an_import_that_stays_under_another_condition_is_a_reason_to_refuse() {
    let before = "#[cfg(a)]\nuse m::{x, y};\n#[cfg(b)]\nuse m::{x};\n";
    let lost = "#[cfg(a)]\nuse m::x;\n#[cfg(a)]\nuse m::y;\n";
    let split = format!("{lost}#[cfg(b)]\nuse m::x;\n");
    let reason =
        |name: &str| format!("formatting would change the meaning of the code at `{name}`");
    for name in ["m", "use"] {
        let reason = reason(name);
        assert!(loses_an_import_with_another_condition(
            before, lost, &reason
        ));
        assert!(!loses_an_import_with_another_condition(
            before, &split, &reason
        ));
        assert!(!loses_an_import_with_another_condition(
            before, "f();\n", &reason
        ));
    }
    assert!(!loses_an_import_with_another_condition(
        before,
        lost,
        &reason("y")
    ));
}

#[test]
fn only_a_lost_empty_comment_is_a_reason_to_refuse() {
    let before = "// one\na()\n    //\n    .b();\n";
    let reason =
        |token: &str| format!("formatting would change the meaning of the code at `{token}`");
    assert!(loses_an_empty_comment(
        before,
        "// one\na().b();\n",
        &reason("//")
    ));
    for after in [before, "a().b();\n", "// two\na().b();\n"] {
        assert!(
            !loses_an_empty_comment(before, after, &reason("//")),
            "{after}"
        );
    }
    assert!(!loses_an_empty_comment(
        before,
        "// one\na().b();\n",
        &reason("one")
    ));
}

#[test]
fn only_a_comment_that_leaves_its_line_is_a_reason_to_refuse() {
    let before = "const B: u8 = 1; // one more\nconst A: u8 = 2;\n";
    let moved = "const A: u8 = 2;\nconst B: u8 = 1;\n// one more\n";
    let sorted = "const A: u8 = 2;\nconst B: u8 = 1; // one more\n";
    let reason = "formatting would change the meaning of the code at `one more`";
    assert!(moves_a_comment_off_its_line(before, moved, reason));
    for after in [sorted, "const A: u8 = 2;\nconst B: u8 = 1;\n", before] {
        assert!(
            !moves_a_comment_off_its_line(before, after, reason),
            "{after}"
        );
    }
    let other = "formatting would change the meaning of the code at `one`";
    assert!(!moves_a_comment_off_its_line(before, moved, other));
}

#[test]
fn only_imports_and_blank_lines_in_a_kept_macro_call_may_differ() {
    let source = "m! {\n    a => {\n        #[b]\n        use c::{\n            d, e,\n        };\n        f();\n    }\n}\nfn  g() {}\n";
    let got = source.replace("fn  g", "fn g");
    let split = "m! {\n    a => {\n        #[b]\n        use c::d;\n        #[b]\n        use c::e;\n\n        f();\n    }\n}\nfn g() {}\n";
    assert!(differs_only_in_kept_macro_calls(source, &got, split));
    for expected in [
        split.replace("use c::e", "use c::h"),
        split.replace("#[b]\n        use c::e", "use c::e"),
        split.replace("f();", "f(1);"),
        split.replace("fn g", "fn  g"),
        split.replace("m! {", "mod m {"),
    ] {
        assert!(
            !differs_only_in_kept_macro_calls(source, &got, &expected),
            "{expected}"
        );
    }
    let invented = got.replace("d, e,", "e, d,");
    assert!(!differs_only_in_kept_macro_calls(source, &invented, split));
}

#[test]
fn only_the_comments_of_a_run_of_rustfmt_may_differ() {
    let got = "f(); /* a\n      * b */\n";
    let expected = "f(); // a\n// b\n";
    let runs = || vec![got.to_owned(), expected.to_owned()];
    assert!(is_a_run_of_rustfmt(got, expected, runs));
    assert!(!is_a_run_of_rustfmt("f(); /* a b */\n", expected, runs));
    assert!(!is_a_run_of_rustfmt(got, "g(); // a\n// b\n", runs));
}

#[test]
fn a_file_that_somebody_added_to_a_package_does_not_move_the_sample() {
    let home = tempfile::tempdir().unwrap();
    let package = home.path().join("src/index/demo-1.0.0");
    let archive = home.path().join("cache/index/demo-1.0.0.crate");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::create_dir_all(archive.parent().unwrap()).unwrap();
    let file = std::fs::File::create(archive).unwrap();
    let pack = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    let mut pack = tar::Builder::new(pack);
    for name in ["b.rs", "c.rs"] {
        std::fs::write(package.join(name), "fn a() {}\n").unwrap();
        let name_in_archive = Path::new("demo-1.0.0").join(name);
        pack.append_path_with_name(package.join(name), name_in_archive)
            .unwrap();
    }
    drop(pack.into_inner().unwrap().finish().unwrap());
    std::fs::write(package.join("a.rs"), "fn a() {}\n").unwrap();

    let packed = packed(&package).unwrap();
    let mut files = Vec::new();
    rust_files(&package, "2024", &mut files);
    assert_eq!(files.len(), 3);
    assert_eq!(as_packed(&package, &mut files, &packed), 1);
    let names: Vec<_> = files.iter().map(|file| file.path.file_name()).collect();
    assert_eq!(names, [Some("b.rs".as_ref()), Some("c.rs".as_ref())]);

    std::fs::remove_file(package.join("b.rs")).unwrap();
    let lost = std::panic::catch_unwind(|| as_packed(&package, &mut Vec::new(), &packed));
    let said = lost.unwrap_err();
    let said = said.downcast_ref::<String>().unwrap();
    assert!(said.contains("cargo unpacks it again"), "{said}");
}

#[test]
fn a_block_doc_comment_may_only_keep_what_rustdoc_reads() {
    let source = "/*!\na\n    b();\n*/\nfn  f() {}\n";
    let got = source.replace("fn  f", "fn f");
    let tabs = got.replace("    b", "\tb");
    assert!(differs_only_in_kept_comments(source, &got, &tabs));
    assert!(!differs_only_in_kept_comments(source, &tabs, &got));
    let plain = |text: &str| text.replace("/*!", "/*");
    assert!(!differs_only_in_kept_comments(
        &plain(source),
        &plain(&got),
        &plain(&tabs)
    ));
    let moved = "/*!\n  a\n  b();\n  */\nfn f() {}\n";
    let deeper = "/*!\n    a\n    b();\n    */\nfn f() {}\n";
    assert!(!differs_only_in_kept_comments(deeper, deeper, moved));
}

#[test]
fn rust_files_match_rustfmt() {
    if let Some(rustfmt) = official("RASP_PARITY_RUSTFMT", "rustfmt") {
        let limits = Limits {
            comments: 2,
            strings: 2,
            numbers: 1,
            macros: 0,
            refused: 1,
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
