use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::commands::items;
use super::mcp::{
    CANCELLED, ToolError, ToolResult, diagnostic_schema, limited, project, shorten, string_list,
};
use crate::child;

const LOG_BUDGET: usize = 6000;
const WHOLE_BUDGET: usize = 30_000;

pub(super) fn tool() -> Value {
    json!({
        "name": "ci",
        "title": "Run the local CI",
        "description": "Run this project's CI on this machine, as `rasp ci` does. Call it before every commit, push and release. Tasks that passed on the same files come from the cache, so a second call is quick; the first can take minutes. Returns every task with its status, and for those that failed the findings, what could not run, and the end of the output.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "jobs": { "type": "array", "items": { "type": "string" }, "description": "Run only these tasks, by task name or by the name of the hosted CI job; all when left out" }
            },
            "additionalProperties": false
        },
        "outputSchema": {
            "type": "object",
            "properties": {
                "passed": { "type": "boolean" },
                "duration_ms": { "type": "number" },
                "tasks": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string" },
                            "status": { "type": "string", "enum": ["passed", "cached", "failed", "skipped"] },
                            "duration_ms": { "type": "number" },
                            "reason": { "type": "string" },
                            "diagnostics": { "type": "array", "items": diagnostic_schema(), "description": "The findings of a failed built-in task, such as check or lint" },
                            "omitted": { "type": "integer", "description": "Findings left out of `diagnostics`; call `check` or `lint` with fewer paths to see them" },
                            "failed": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": { "tool": { "type": "string" }, "problem": { "type": "string" }, "message": { "type": "string" } },
                                    "required": ["tool", "problem", "message"]
                                },
                                "description": "Files or tools that could not run in a failed built-in task; these files were not checked"
                            },
                            "failed_omitted": { "type": "integer", "description": "Entries left out of `failed`" },
                            "log": { "type": "string", "description": "The end of the output, for a failed task" }
                        },
                        "required": ["id", "status", "duration_ms"]
                    }
                }
            },
            "required": ["passed", "duration_ms", "tasks"]
        },
        "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true }
    })
}

fn end_of(log: &str, budget: usize) -> String {
    let start = log.ceil_char_boundary(log.len().saturating_sub(budget));
    let (cut, kept) = log.split_at(start);
    if cut.is_empty() {
        return kept.to_owned();
    }
    format!("[{} earlier bytes left out]\n{kept}", cut.len())
}

fn within(found: Vec<Value>, left: &mut usize) -> (Vec<Value>, usize) {
    let (found, omitted) = limited(found);
    let all = found.len();
    let kept: Vec<Value> = found
        .into_iter()
        .map_while(|item| {
            *left = left.checked_sub(item.to_string().len())?;
            Some(item)
        })
        .collect();
    let omitted = omitted + all - kept.len();
    (kept, omitted)
}

fn compact(report: &Value) -> Value {
    let mut left = WHOLE_BUDGET;
    let mut left_for_findings = WHOLE_BUDGET;
    let tasks: Vec<Value> = items(report.get("tasks"))
        .iter()
        .map(|task| {
            let mut shown = json!({
                "id": task.get("id"),
                "status": task.get("status"),
                "duration_ms": task.get("durationMs"),
            });
            let text = |key: &str| task.get(key).and_then(Value::as_str);
            let has_failed = text("status") == Some("failed");
            let log = text("log").filter(|_| has_failed).map(|log| {
                let budget = left.min(LOG_BUDGET);
                left -= budget.min(log.len());
                end_of(log, budget)
            });
            let more = [("reason", text("reason").map(str::to_owned)), ("log", log)];
            if let Some(shown) = shown.as_object_mut() {
                for (key, value) in more {
                    if let Some(value) = value {
                        drop(shown.insert(key.to_owned(), json!(value)));
                    }
                }
                for (key, left_out) in [("diagnostics", "omitted"), ("failed", "failed_omitted")] {
                    let found = items(task.get(key).filter(|_| has_failed));
                    if found.is_empty() {
                        continue;
                    }
                    let (found, omitted) = within(found, &mut left_for_findings);
                    drop(shown.insert(key.to_owned(), json!(found)));
                    drop(shown.insert(left_out.to_owned(), json!(omitted)));
                }
            }
            shown
        })
        .collect();
    json!({
        "passed": report.get("passed"),
        "duration_ms": report.get("durationMs"),
        "tasks": tasks
    })
}

pub(super) fn run(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let (root, _) = project()?;
    let jobs = string_list(args, "jobs")?;
    let failed = |error: std::io::Error| ToolError(format!("cannot start rasp: {error}"));
    let dir = tempfile::tempdir().map_err(failed)?;
    let _leftover = child::Leftover::of_a_child(dir.path());
    let file = dir.path().join("report.json");
    let mut command = child::rasp().map_err(failed)?;
    _ = command
        .arg("ci")
        .arg("--report")
        .arg(format!("json={}", file.display()))
        .args(jobs.iter().map(|job| format!("--job={job}")))
        .current_dir(&root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_STEP_SUMMARY");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        _ = command.process_group(0);
    }
    let finished = child::run_in_own_session_unless(command, cancelled)
        .map_err(failed)?
        .ok_or_else(|| ToolError(CANCELLED.to_owned()))?;
    let report = std::fs::read(&file)
        .ok()
        .and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    report.as_ref().map(compact).ok_or_else(|| {
        let stderr = String::from_utf8_lossy(&finished.stderr);
        ToolError(format!(
            "rasp ci did not run: {}",
            shorten(stderr.trim(), 2000)
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::{LOG_BUDGET, end_of};

    #[test]
    fn a_long_log_keeps_its_end() {
        assert_eq!(end_of("short", LOG_BUDGET), "short", "short");
        let long = "\u{1f980}".repeat(LOG_BUDGET) + "the error";
        let kept = end_of(&long, LOG_BUDGET);
        assert!(kept.ends_with("the error"), "{kept}");
        assert!(kept.len() < LOG_BUDGET + 100, "{}", kept.len());
    }
}
