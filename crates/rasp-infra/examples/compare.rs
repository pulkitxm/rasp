use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type Format = fn(&str) -> Result<String, rasp_infra::Error>;

fn walk(dir: &Path, extensions: &[&str], files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(&path, extensions, files);
        } else if extensions
            .iter()
            .any(|extension| path.to_string_lossy().ends_with(extension))
        {
            files.push(path);
        }
    }
}

fn first_difference(got: &str, want: &str) -> String {
    let mut got = got.split_inclusive('\n');
    let mut want = want.split_inclusive('\n');
    let mut line = 1_usize;
    loop {
        let (left, right) = (got.next(), want.next());
        if left != right {
            return format!("line {line}\n    got  {left:?}\n    want {right:?}");
        }
        line += 1;
    }
}

fn without_comments(line: &str) -> String {
    let mut output = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("/*") {
        let Some((_, after)) = after.split_once("*/ \"") else {
            break;
        };
        output.push_str(before);
        output.push('"');
        rest = after;
    }
    output + rest
}

fn drop_indexes(text: &str) -> String {
    ["true", "false", "null"]
        .iter()
        .fold(text.to_owned(), |text, word| {
            text.replace(&format!("[{word}]"), "[]")
        })
}

fn drop_labels(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let header = line
            .split_once("\" {")
            .is_some_and(|(head, _)| head.contains(" \"") && !head.contains(['#', ')', '=', ',']));
        let without_comments = without_comments(line);
        let line = if header { &without_comments } else { line };
        if !header || !line.contains(['$', '%']) {
            output.push_str(line);
            continue;
        }
        let mut quoted = false;
        for part in line.split('"') {
            if !quoted {
                output.push_str(part);
            } else if part.contains(['$', '%']) && part.chars().count() > 1 {
                _ = output.pop();
            } else {
                output.push('"');
                output.push_str(part);
                output.push('"');
            }
            quoted = !quoted;
        }
    }
    output
}

fn check(format: Format, input: &Path, expected: &Path) -> (&'static str, String, Duration, usize) {
    let bytes = std::fs::read(input).unwrap_or_default();
    let Ok(text) = String::from_utf8(bytes) else {
        return ("skipped: not utf-8", String::new(), Duration::ZERO, 0);
    };
    let want = std::fs::read_to_string(expected).ok();
    let start = Instant::now();
    let result = format(&text);
    let spent = start.elapsed();
    let size = text.len();
    let (class, detail) = match (result, want) {
        (Ok(got), Some(want)) if got == want => match format(&got) {
            Ok(again) if again == got => ("identical", String::new()),
            Ok(again) => (
                "identical, second run differs",
                first_difference(&again, &got),
            ),
            Err(error) => ("identical, second run fails", error.to_string()),
        },
        (Ok(got), Some(want))
            if drop_labels(&got) == want || drop_indexes(&drop_labels(&got)) == want =>
        {
            (
                "official bug: deletes a label, a comment or an index",
                String::new(),
            )
        }
        (Ok(got), Some(want)) => ("different", first_difference(&got, &want)),
        (Err(_), None) => ("both reject", String::new()),
        (Ok(_), None) => ("only the official tool rejects", String::new()),
        (Err(error), Some(_)) => ("only rasp rejects", error.to_string()),
    };
    (class, detail, spent, size)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, kind, inputs, expected, rest @ ..] = args.as_slice() else {
        println!("usage: compare hcl|proto INPUT_DIR EXPECTED_DIR [SHOWN]");
        return;
    };
    let shown: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(10);
    let (format, extensions): (Format, &[&str]) = if kind == "proto" {
        (rasp_infra::proto::format, &[".proto"])
    } else {
        (
            rasp_infra::hcl::format,
            &[
                ".tf",
                ".tfvars",
                ".tftest.hcl",
                ".tfmock.hcl",
                ".tfquery.hcl",
            ],
        )
    };
    let mut files = Vec::new();
    walk(Path::new(inputs), extensions, &mut files);
    files.sort();
    let mut classes: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    let mut spent = Duration::ZERO;
    let mut size = 0;
    for file in &files {
        let relative = file.strip_prefix(inputs).unwrap_or(file);
        let (class, detail, time, bytes) = check(format, file, &Path::new(expected).join(relative));
        spent += time;
        size += bytes;
        classes
            .entry(class)
            .or_default()
            .push((relative.display().to_string(), detail));
    }
    println!(
        "{} files, {size} bytes, formatted once in {spent:?} on one thread",
        files.len()
    );
    for (class, entries) in &classes {
        println!("{:7} {class}", entries.len());
    }
    for (class, entries) in &classes {
        if matches!(
            *class,
            "identical" | "both reject" | "official bug: deletes a label, a comment or an index"
        ) {
            continue;
        }
        println!("\n== {class}");
        for (path, detail) in entries.iter().take(shown) {
            println!("{path}\n  {detail}");
        }
    }
}
