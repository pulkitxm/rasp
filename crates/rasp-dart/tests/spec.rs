#![expect(clippy::unwrap_used, reason = "a test stops at the first problem")]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rasp_dart::{Options, TrailingCommas, Version, format_once, format_statement};

#[derive(Clone, Default)]
struct Settings {
    indent: Option<usize>,
    preserve: bool,
    experiments: Vec<String>,
}

struct Case {
    line: usize,
    settings: Settings,
    input: String,
    outputs: BTreeMap<(u32, u32), String>,
    unsupported: Option<(u32, u32)>,
}

fn take_option(line: &mut String, prefix: &str) -> Option<String> {
    let start = line.find(prefix)?;
    let end = start + line[start..].find(')')?;
    let value = line[start + prefix.len()..end].to_owned();
    line.replace_range(start..=end, "");
    Some(value)
}

fn settings(line: &str) -> Settings {
    let mut line = line.to_owned();
    let mut settings = Settings {
        indent: take_option(&mut line, "(indent ").and_then(|v| v.parse().ok()),
        preserve: take_option(&mut line, "(trailing_commas ").is_some_and(|v| v == "preserve"),
        experiments: Vec::new(),
    };
    while let Some(experiment) = take_option(&mut line, "(experiment ") {
        settings.experiments.push(experiment);
    }
    settings
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('\u{d7}') {
        out.push_str(&rest[..at]);
        rest = &rest[at + '\u{d7}'.len_utf8()..];
        let len = rest
            .chars()
            .take(4)
            .take_while(char::is_ascii_hexdigit)
            .count();
        let code = (len >= 2).then(|| u32::from_str_radix(&rest[..len], 16).unwrap());
        match code.and_then(char::from_u32) {
            Some(c) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => out.push('\u{d7}'),
        }
    }
    out.push_str(rest);
    out.replace(['\u{2039}', '\u{203a}'], "")
}

fn load(path: &Path) -> (Option<usize>, Settings, Vec<Case>) {
    let text = std::fs::read_to_string(path).unwrap();
    let statement = path.extension().is_some_and(|ext| ext == "stmt");
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut width = None;
    if lines[0].ends_with('|') {
        width = lines[0].find('|');
        i = 1;
    }
    let mut file_settings = Settings::default();
    if !lines[i].starts_with("###") && !lines[i].starts_with(">>>") {
        file_settings = settings(lines[i]);
        i += 1;
    }
    let mut cases = Vec::new();
    while i < lines.len() {
        while i < lines.len() && lines[i].starts_with("###") {
            i += 1;
        }
        if i >= lines.len() {
            break;
        }
        let line = i + 1;
        let settings = settings(&lines[i].replace(">>>", ""));
        i += 1;
        let section = |i: &mut usize, input: bool| {
            while *i < lines.len() && lines[*i].starts_with("###") {
                *i += 1;
            }
            let mut out = String::new();
            while *i < lines.len()
                && !lines[*i].starts_with("<<<")
                && (input || !lines[*i].starts_with(">>>"))
            {
                out.push_str(lines[*i]);
                out.push('\n');
                *i += 1;
            }
            out
        };
        let input = unescape(&section(&mut i, true));
        let mut outputs = BTreeMap::new();
        let mut unsupported = None;
        while i < lines.len() && lines[i].starts_with("<<<") {
            let header = lines[i][3..].trim();
            let number = header.split(' ').next().unwrap();
            let (major, minor) = number.split_once('.').unwrap();
            let version = (major.parse().unwrap(), minor.parse().unwrap());
            i += 1;
            if header.ends_with("(unsupported)") {
                unsupported = Some(version);
                continue;
            }
            let mut output = section(&mut i, false);
            if statement {
                _ = output.pop();
            }
            _ = outputs.insert(version, unescape(&output));
        }
        cases.push(Case {
            line,
            settings,
            input,
            outputs,
            unsupported,
        });
    }
    (width, file_settings, cases)
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            collect(&entry, files);
        } else if entry
            .extension()
            .is_some_and(|ext| ext == "stmt" || ext == "unit")
        {
            files.push(entry);
        }
    }
}

fn versions(tall: bool) -> Vec<(u32, u32)> {
    if tall {
        (7..=14).map(|minor| (3, minor)).collect()
    } else {
        (12..=19)
            .map(|minor| (2, minor))
            .chain((0..=6).map(|minor| (3, minor)))
            .collect()
    }
}

fn run(style: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cases")
        .join(style);
    let filter = std::env::var("RASP_DART_CASE").ok();
    let mut files = Vec::new();
    collect(&root, &mut files);
    let mut passed = 0;
    let mut failures = 0;
    let mut report = String::new();
    for path in files {
        let name = path.strip_prefix(&root).unwrap().display().to_string();
        let (width, file_settings, cases) = load(&path);
        for case in cases {
            let label = format!("{name}:{}", case.line);
            if filter
                .as_ref()
                .is_some_and(|filter| !label.contains(filter.as_str()))
            {
                continue;
            }
            for version in versions(style == "tall") {
                if case
                    .unsupported
                    .is_some_and(|unsupported| version >= unsupported)
                {
                    continue;
                }
                let Some((_, expected)) = case.outputs.range(..=version).next_back() else {
                    continue;
                };
                let options = Options {
                    language_version: Version::new(version.0, version.1),
                    page_width: width.unwrap_or(80),
                    indent: case.settings.indent.or(file_settings.indent).unwrap_or(0),
                    trailing_commas: if case.settings.preserve || file_settings.preserve {
                        TrailingCommas::Preserve
                    } else {
                        TrailingCommas::Automate
                    },
                    experiments: [
                        &file_settings.experiments[..],
                        &case.settings.experiments[..],
                    ]
                    .concat(),
                    deadline: None,
                    memory_limit: None,
                    estimated_memory: None,
                };
                let result = if path.extension().is_some_and(|ext| ext == "stmt") {
                    format_statement(&case.input, &options)
                } else {
                    format_once(&case.input, &options)
                };
                if result.as_ref() == Ok(expected) {
                    passed += 1;
                    continue;
                }
                failures += 1;
                if failures <= 40 {
                    let actual = result.unwrap_or_else(|error| format!("{error:?}"));
                    write!(
                        report,
                        "--- {label} at {}.{}\n{}=== expected\n{expected}\n=== actual\n{actual}\n",
                        version.0, version.1, case.input
                    )
                    .unwrap();
                } else if failures <= 400 {
                    writeln!(report, "--- {label} at {}.{}", version.0, version.1).unwrap();
                }
            }
        }
    }
    assert!(
        failures == 0,
        "{passed} passed, {failures} failed\n{report}"
    );
}

#[test]
fn short_style() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| run("short"))
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn tall_style() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| run("tall"))
        .unwrap()
        .join()
        .unwrap();
}
