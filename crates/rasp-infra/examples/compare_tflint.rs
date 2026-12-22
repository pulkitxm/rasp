use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rasp_infra::tflint::{lint, modules};

type Key = (String, u64, u64, String);

#[derive(Default)]
struct Expected {
    findings: BTreeSet<Key>,
    failed: BTreeSet<String>,
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

fn expected(path: &Path) -> Result<Expected, Box<dyn Error>> {
    let rows: Vec<Vec<serde_json::Value>> = serde_json::from_slice(&std::fs::read(path)?)?;
    let mut expected = Expected::default();
    for row in rows {
        let [file, line, column, _, _, rule, ..] = &row[..] else {
            return Err("a row has too few values".into());
        };
        let file = file.as_str().unwrap_or_default();
        let rule = rule.as_str().unwrap_or_default();
        if rule == "ERROR-NORANGE" {
            _ = expected
                .failed
                .insert(directory(file).trim_start_matches("./").to_owned());
            continue;
        }
        let rule = if rule == "ERROR" {
            "error".to_owned()
        } else {
            format!("terraform_{rule}")
        };
        let number = |value: &serde_json::Value| value.as_u64().unwrap_or_default().max(1);
        _ = expected
            .findings
            .insert((file.to_owned(), number(line), number(column), rule));
    }
    Ok(expected)
}

#[derive(Default)]
struct Total {
    rules: BTreeMap<String, [usize; 3]>,
    failed: usize,
    modules: usize,
    time: Duration,
}

fn compare(
    repository: &Path,
    expected: &Expected,
    config: Option<(&Path, &str)>,
    total: &mut Total,
) -> Result<Vec<String>, Box<dyn Error>> {
    let start = Instant::now();
    let modules: Vec<PathBuf> = modules(repository);
    let report = lint(repository, &modules, config)?;
    total.time += start.elapsed();
    total.modules += modules.len();
    total.failed += expected.failed.len();
    let found: BTreeSet<Key> = report
        .findings
        .into_iter()
        .filter(|finding| !expected.failed.contains(directory(&finding.path)))
        .map(|finding| {
            (
                finding.path,
                finding.line as u64,
                finding.column as u64,
                finding.rule.to_owned(),
            )
        })
        .collect();
    let mut lines = Vec::new();
    for (sign, index, set) in [
        (
            "same",
            0,
            found.intersection(&expected.findings).collect::<Vec<_>>(),
        ),
        ("missing", 1, expected.findings.difference(&found).collect()),
        ("extra", 2, found.difference(&expected.findings).collect()),
    ] {
        for (path, line, column, rule) in set {
            if let Some(count) = total.rules.entry(rule.clone()).or_default().get_mut(index) {
                *count += 1;
            }
            if index > 0 {
                let name = repository.file_name().unwrap_or_default().display();
                lines.push(format!("{sign} {rule} {name}/{path}:{line}:{column}"));
            }
        }
    }
    Ok(lines)
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [root, wanted, rest @ ..] = &arguments[..] else {
        return Err("usage: compare_tflint REPOSITORIES_DIR EXPECTED_DIR [CONFIG]".into());
    };
    let config = rest
        .first()
        .map(|path| std::fs::read_to_string(path).map(|text| (path, text)))
        .transpose()?;
    let config = config
        .as_ref()
        .map(|(path, text)| (path.as_path(), text.as_str()));
    let mut names: Vec<PathBuf> = std::fs::read_dir(wanted)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    names.sort();
    let mut output = std::io::stdout().lock();
    let mut total = Total::default();
    for path in names {
        let repository = root.join(path.file_stem().unwrap_or_default());
        for line in compare(&repository, &expected(&path)?, config, &mut total)? {
            writeln!(output, "{line}")?;
        }
    }
    writeln!(output, "| Rule | Same | Missing | Extra |")?;
    for (rule, [same, missing, extra]) in &total.rules {
        writeln!(output, "| {rule} | {same} | {missing} | {extra} |")?;
    }
    writeln!(
        output,
        "{} directories, {} without a position in tflint, {:?}",
        total.modules, total.failed, total.time
    )?;
    Ok(())
}
