use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use rasp_shell_lint::{Files, Finding, Lines, Settings, Unread, check, rules};
use serde_json::{Value, json};

struct Disk(PathBuf);

impl Files for Disk {
    fn read(&self, path: &str, _external: bool) -> Result<String, Unread> {
        std::fs::read(self.0.join(path))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|error| Unread::Missing(error.to_string()))
    }
}

fn comment(lines: &Lines<'_>, finding: &Finding) -> Value {
    let (line, column) = lines.place(finding.start);
    let (end_line, end_column) = lines.place(finding.end);
    let replacements: Vec<Value> = finding
        .fix
        .iter()
        .map(|edit| {
            let (line, column) = lines.place(edit.start);
            let (end_line, end_column) = lines.place(edit.end);
            json!({
                "line": line, "column": column, "endLine": end_line, "endColumn": end_column,
                "replacement": edit.text,
            })
        })
        .collect();
    json!({
        "code": finding.code, "level": finding.level.name(), "message": finding.message,
        "line": line, "column": column, "endLine": end_line, "endColumn": end_column,
        "fix": (!replacements.is_empty()).then(|| json!({"replacements": replacements})),
    })
}

fn answer(root: &Path, name: &str) -> Value {
    let (folder, path) = name.split_once('/').unwrap_or((".", name));
    let disk = Disk(root.join(folder));
    let text = disk.read(path, true).unwrap_or_default();
    let lines = Lines::new(&text);
    let mut comments = Vec::new();
    let mut flow = true;
    for optional in [false, true] {
        let mut settings = Settings {
            external_sources: true,
            ..Settings::default()
        };
        if optional {
            settings.enabled.push("all".to_owned());
        }
        match check(path, &text, &settings, &disk) {
            Ok(report) => {
                flow &= report.followed_flow;
                let wanted = report.findings.iter().filter(|finding| {
                    let rule = rules::rule(finding.code);
                    rule.is_some_and(|rule| rule.optional.is_some()) == optional
                });
                comments.extend(wanted.map(|finding| comment(&lines, finding)));
            }
            Err(reason) => return json!({"file": name, "error": reason.to_string()}),
        }
    }
    json!({"file": name, "comments": comments, "flow": flow})
}

fn main() -> std::io::Result<()> {
    let root = PathBuf::from(std::env::args_os().nth(1).unwrap_or_else(|| ".".into()));
    let names: Vec<String> = std::io::stdin().lock().lines().collect::<Result<_, _>>()?;
    let next = AtomicUsize::new(0);
    let out = Mutex::new(std::io::stdout());
    let threads = std::env::args()
        .nth(2)
        .and_then(|threads| threads.parse().ok())
        .unwrap_or(1);
    std::thread::scope(|scope| {
        for _ in 0_usize..threads {
            drop(scope.spawn(|| {
                while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let line = format!("{}\n", answer(&root, name));
                    if let Ok(mut out) = out.lock() {
                        out.write_all(line.as_bytes()).unwrap_or_default();
                    }
                }
            }));
        }
    });
    Ok(())
}
