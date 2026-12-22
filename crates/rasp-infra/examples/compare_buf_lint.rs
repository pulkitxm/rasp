use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rasp_infra::buf::{Disk, Finding, Range, lint};
use serde_yaml_ng::Value;

fn limit() -> usize {
    std::env::var("SAMPLES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(6)
}

type Row = (String, Range, String, String);

#[derive(Default)]
struct Totals {
    cases: usize,
    same: usize,
    files: usize,
    findings: usize,
    failed: usize,
    notices: usize,
    time: Duration,
    differences: BTreeMap<String, (usize, Vec<String>)>,
}

fn number(value: &Value, key: &str) -> usize {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|number| usize::try_from(number).ok())
        .unwrap_or(1)
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn expected(case: &Path) -> Result<Vec<Row>, Box<dyn Error>> {
    let value: Value = serde_yaml_ng::from_str(&fs::read_to_string(case.join("want.json"))?)?;
    let rows = value.as_sequence().into_iter().flatten();
    Ok(rows
        .map(|row| {
            let range = Range {
                start_line: number(row, "start_line"),
                start_column: number(row, "start_column"),
                end_line: number(row, "end_line"),
                end_column: number(row, "end_column"),
            };
            (
                text(row, "path"),
                range,
                text(row, "type"),
                text(row, "message"),
            )
        })
        .collect())
}

fn row(finding: Finding) -> Row {
    (
        finding.path,
        finding.range,
        finding.rule.to_owned(),
        finding.message,
    )
}

fn show(case: &Path, row: &Row) -> String {
    let (path, range, _, message) = row;
    let case = case.display();
    format!(
        "{case}/{path}:{}:{}-{}:{}: {message}",
        range.start_line, range.start_column, range.end_line, range.end_column
    )
}

fn shape(row: &Row) -> Option<(&str, Range, &str)> {
    let (_, rest) = row.3.split_once("\" is an example value but ")?;
    Some((&row.0, row.1, rest))
}

fn hide_addresses(want: &mut [Row], found: &mut [Row]) {
    let hidden: BTreeSet<(String, [usize; 4], String)> = want
        .iter()
        .filter(|row| row.3.starts_with("\"&{{} [] [] 0x"))
        .filter_map(shape)
        .map(|(path, range, rest)| (path.to_owned(), places(range), rest.to_owned()))
        .collect();
    for row in want.iter_mut().chain(found) {
        let Some((path, range, rest)) = shape(row) else {
            continue;
        };
        if hidden.contains(&(path.to_owned(), places(range), rest.to_owned())) {
            row.3 = format!("\"*\" is an example value but {rest}");
        }
    }
}

fn places(range: Range) -> [usize; 4] {
    [
        range.start_line,
        range.start_column,
        range.end_line,
        range.end_column,
    ]
}

impl Totals {
    fn differ(&mut self, key: String, text: String) {
        let (count, samples) = self.differences.entry(key).or_default();
        *count += 1;
        if samples.len() < limit() {
            samples.push(text);
        }
    }

    fn failure(&mut self, case: &Path, want: &str) {
        self.cases += 1;
        let want = want.trim().trim_start_matches("Failure: ");
        match lint(&Disk::new(case), ".") {
            Ok(_) => self.differ("accepted".to_owned(), format!("{}: {want}", case.display())),
            Err(error) if same_failure(&error, want, case) => self.same += 1,
            Err(error) => self.differ(
                "failure text".to_owned(),
                format!("{}\n      {want}\n      {error}", case.display()),
            ),
        }
    }

    fn case(&mut self, case: &Path) -> Result<(), Box<dyn Error>> {
        if let Ok(want) = fs::read_to_string(case.join("failure.txt")) {
            self.failure(case, &want);
            return Ok(());
        }
        let mut want = expected(case)?;
        self.cases += 1;
        let start = Instant::now();
        let report = lint(&Disk::new(case), ".");
        self.time += start.elapsed();
        let report = match report {
            Ok(report) => report,
            Err(error) => {
                self.failed += 1;
                self.differ("failed".to_owned(), format!("{}: {error}", case.display()));
                return Ok(());
            }
        };
        self.files += report.files;
        self.notices += report.notices.len();
        let mut found: Vec<Row> = report.findings.into_iter().map(row).collect();
        hide_addresses(&mut want, &mut found);
        if found == want {
            self.same += 1;
            self.findings += want.len();
            return Ok(());
        }
        let left: BTreeSet<&Row> = want.iter().collect();
        let right: BTreeSet<&Row> = found.iter().collect();
        if left == right {
            self.differ("order".to_owned(), case.display().to_string());
        }
        self.findings += left.intersection(&right).count();
        for row in left.difference(&right) {
            self.differ(format!("missing {}", row.2), show(case, row));
        }
        for row in right.difference(&left) {
            self.differ(format!("extra {}", row.2), show(case, row));
        }
        Ok(())
    }
}

fn same_failure(found: &str, want: &str, case: &Path) -> bool {
    let found = found.trim();
    let case = case.display().to_string();
    let want = want.rsplit("Failure: ").next().unwrap_or(want);
    let want = want.replace(case.trim_start_matches('/'), ".");
    let yaml = |text: &str| text.split_once(": yaml: ").map(|(file, _)| file.to_owned());
    let is_nothing_left =
        found.starts_with("no lint rules are left") && want.ends_with("resultRules was empty");
    found == want || is_nothing_left || (yaml(found).is_some() && yaml(found) == yaml(&want))
}

fn cases(root: &Path, output: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    if root.join("want.json").is_file() || root.join("failure.txt").is_file() {
        output.push(root.to_owned());
        return Ok(());
    }
    if root.is_dir() {
        for entry in fs::read_dir(root)? {
            cases(&entry?.path(), output)?;
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut list = Vec::new();
    for root in std::env::args_os().skip(1) {
        cases(Path::new(&root), &mut list)?;
    }
    list.sort();
    let mut totals = Totals::default();
    for case in &list {
        totals.case(case)?;
    }
    for (key, (count, samples)) in &totals.differences {
        println!("{count} {key}");
        for sample in samples {
            println!("    {sample}");
        }
    }
    println!(
        "{} modules, {} identical, {} files, {} equal findings, {} failed, {} notices, {:?}",
        totals.cases,
        totals.same,
        totals.files,
        totals.findings,
        totals.failed,
        totals.notices,
        totals.time
    );
    Ok(())
}
