use std::collections::BTreeSet;
use std::io::{Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::PoisonError;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::changed_files;
use super::mcp::{
    CANCELLED, FILES, LEFT_OUT, ToolError, ToolResult, bool_arg, diagnostic_schema, failed_schema,
    limited, path_args, paths_schema, project, read_only, shorten, skipped_schema,
};
use crate::preview::DIFF_FILE;
use crate::{child, engine};

const DIFF_BUDGET: usize = 20_000;
pub(super) const ALONE: &str = "RASP_MCP_ALONE";

fn findings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "dry_run": { "type": "boolean" },
            "diagnostics": { "type": "array", "items": diagnostic_schema(), "description": "What is left after the fixes that were written; with `dry_run`, what is there now" },
            "omitted": { "type": "integer", "description": "Findings left out of `diagnostics`; pass fewer paths to see them" },
            "errors": { "type": "integer" },
            "warnings": { "type": "integer" },
            "files_checked": { "type": "integer" },
            "fixed": { "type": "integer", "description": "Problems that were fixed, or would be with `dry_run`; 0 when a linter did not say how many" },
            "files_fixed": { "type": "integer", "description": "Files that the fixes changed, or would change with `dry_run`" },
            "failed": { "type": "array", "items": {}, "description": "Files or tools that could not run; these files were not checked" },
            "skipped": skipped_schema(),
            "left_out": { "type": "array", "items": { "type": "string" }, "description": LEFT_OUT },
            "diff": { "type": "string", "description": "Only with `dry_run`" }
        },
        "required": ["dry_run", "diagnostics", "omitted", "errors", "warnings", "files_checked", "fixed", "files_fixed", "failed", "skipped", "left_out"]
    })
}

pub(super) fn tools() -> Vec<Value> {
    let changed = json!({ "type": "boolean", "description": "Only files changed since HEAD plus untracked files" });
    let writes = json!({ "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false });
    vec![
        json!({
            "name": "lint",
            "title": "Lint files",
            "description": "Run the linters of every language, such as ruff for Python and oxlint for JavaScript and TypeScript. Set `fix: true` to apply safe fixes and report what is left. Set `dry_run: true` to get the diff of those fixes without writing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "paths": paths_schema(),
                    "changed": changed,
                    "fix": { "type": "boolean", "description": "Write safe fixes to the files", "default": false },
                    "dry_run": { "type": "boolean", "description": "Return the diff of the safe fixes without writing files, also when `fix` is set. For Rust it is the first round of clippy's fixes, before it is known whether the crate still compiles with them", "default": false }
                },
                "additionalProperties": false
            },
            "outputSchema": findings_schema(),
            "annotations": writes
        }),
        json!({
            "name": "format",
            "title": "Format files",
            "description": "Format files in place in the project's own style and list the files that changed. Set `dry_run: true` to get the diff without writing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "paths": paths_schema(),
                    "changed": changed,
                    "dry_run": { "type": "boolean", "description": "Return the diff without writing files", "default": false }
                },
                "additionalProperties": false
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "dry_run": { "type": "boolean" },
                    "files": { "type": "array", "items": { "type": "string" }, "description": "Files that were formatted, or would be with `dry_run`" },
                    "omitted": { "type": "integer", "description": "Files left out of `files`" },
                    "failed": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": { "path": { "type": "string" }, "message": { "type": "string" } },
                            "required": ["path", "message"]
                        }
                    },
                    "left_alone": { "type": "array", "items": { "type": "string" }, "description": "Files that may not be formatted, such as signed files, with the reason" },
                    "skipped": skipped_schema(),
                    "diff": { "type": "string", "description": "Only with `dry_run`" }
                },
                "required": ["dry_run", "files", "omitted", "failed", "left_alone", "skipped"]
            },
            "annotations": writes
        }),
        json!({
            "name": "spell",
            "title": "Check spelling",
            "description": "Find misspelled words in code and prose. Set `fix: true` to write the unambiguous corrections in comments and prose, or `dry_run: true` to get their diff without writing. Names, strings and code are only reported.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "paths": paths_schema(),
                    "changed": changed,
                    "fix": { "type": "boolean", "description": "Write corrections to the files", "default": false },
                    "dry_run": { "type": "boolean", "description": "Return the diff of the corrections without writing files, also when `fix` is set", "default": false }
                },
                "additionalProperties": false
            },
            "outputSchema": findings_schema(),
            "annotations": writes
        }),
        json!({
            "name": "deadcode",
            "title": "Find dead code",
            "description": "List unused files, exports, functions and dependencies in JavaScript, TypeScript, Python and Rust. Nothing is removed; check each one before you delete it.",
            "inputSchema": {
                "type": "object",
                "properties": { "paths": paths_schema() },
                "additionalProperties": false
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "unused": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "line": { "type": "integer" },
                                "kind": { "type": "string" },
                                "name": { "type": "string" },
                                "confidence": { "type": "integer", "description": "Python only, 0 to 100" }
                            },
                            "required": ["path", "kind", "name"]
                        }
                    },
                    "omitted": { "type": "integer", "description": "Entries left out of `unused`" },
                    "failed": failed_schema("What could not be read, so `unused` can be wrong")
                },
                "required": ["unused", "omitted", "failed"]
            },
            "annotations": read_only()
        }),
    ]
}

struct Runner<'a> {
    root: PathBuf,
    scope: Vec<String>,
    cancelled: &'a AtomicBool,
    preview: Option<PathBuf>,
}

impl<'a> Runner<'a> {
    fn new(args: &Value, cancelled: &'a AtomicBool) -> Result<Self, ToolError> {
        let (root, _) = project()?;
        let mut scope = Vec::new();
        if bool_arg(args, "changed")? {
            drop(changed_files(&root).map_err(|error| {
                ToolError(format!(
                    "{error:#}; `changed` needs a git repository, call without it to look at everything"
                ))
            })?);
            scope.push("--changed=HEAD".to_owned());
        }
        for path in path_args(args, &root)? {
            let inside = path.strip_prefix(&root).unwrap_or(&path);
            scope.push(Path::new(".").join(inside).to_string_lossy().into_owned());
        }
        Ok(Self {
            root,
            scope,
            cancelled,
            preview: None,
        })
    }

    fn run(&self, args: &[&str], writes: bool) -> Result<child::Finished, ToolError> {
        let failed = |error: std::io::Error| ToolError(format!("cannot start rasp: {error}"));
        let mut command = child::rasp().map_err(failed)?;
        _ = command
            .args(args)
            .args(&self.scope)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env_remove(DIFF_FILE)
            .envs(self.preview.iter().map(|diff| (DIFF_FILE, diff)));
        let never = AtomicBool::new(false);
        let cancelled = if writes { &never } else { self.cancelled };
        child::run_unless(&mut command, cancelled)
            .map_err(failed)?
            .ok_or_else(|| ToolError(CANCELLED.to_owned()))
    }

    fn json(&self, args: &[&str], writes: bool) -> Result<Value, ToolError> {
        let finished = self.run(args, writes)?;
        if finished.status.success() && finished.stdout.trim_ascii().is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_slice(&finished.stdout).map_err(|_| failure(&args.join(" "), &finished))
    }
}

pub(super) fn explain_ruff(code: &str, cancelled: &AtomicBool) -> ToolResult {
    let runner = Runner::new(&json!({}), cancelled)?;
    runner.json(&["lint", "--explain", code, "--output-format=json"], false)
}

fn all_failures(report: &Value, previewed: Option<&Value>) -> Vec<Value> {
    let mut failed = items(report.get("failed"));
    let Some(previewed) = previewed else {
        return failed;
    };
    let known = items(report.get("diagnostics"));
    let is_of_no_file = |found: &Value| found.get("path") == Some(&json!(""));
    let of_the_run = items(previewed.get("diagnostics")).into_iter();
    let unwritten = of_the_run
        .filter(|found| is_of_no_file(found) && !known.contains(found))
        .map(|found| json!({ "tool": "oxlint", "problem": "fix-failed", "message": found.get("message") }));
    for failure in items(previewed.get("failed")).into_iter().chain(unwritten) {
        if !failed.contains(&failure) {
            failed.push(failure);
        }
    }
    failed
}

pub(super) fn apart(
    method: &str,
    params: &Value,
    writes: bool,
    cancelled: &AtomicBool,
) -> Result<Value, ToolError> {
    let cannot_start = |error: std::io::Error| ToolError(format!("cannot start rasp: {error}"));
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let input = as_input(&request).map_err(cannot_start)?;
    let never = AtomicBool::new(false);
    let _reading = (!writes).then(|| FILES.read().unwrap_or_else(PoisonError::into_inner));
    let _writing = writes.then(|| FILES.write().unwrap_or_else(PoisonError::into_inner));
    let finished = child::run_with_input(
        child::rasp()
            .map_err(cannot_start)?
            .arg("mcp")
            .env("NO_COLOR", "1")
            .env(ALONE, "1"),
        input,
        if writes { &never } else { cancelled },
    )
    .map_err(cannot_start)?
    .ok_or_else(|| ToolError(CANCELLED.to_owned()))?;
    let mut reply: Value = serde_json::from_slice(&finished.stdout).unwrap_or_default();
    if let Some(message) = reply.pointer("/error/message").and_then(Value::as_str) {
        return Err(ToolError(message.to_owned()));
    }
    reply
        .get_mut("result")
        .map(Value::take)
        .ok_or_else(|| {
            let ToolError(message) = failure("mcp", &finished);
            ToolError(if writes {
                format!("{message}\nSome files may already have been changed; look at the diff before the next call")
            } else {
                message
            })
        })
}

fn as_input(request: &Value) -> std::io::Result<Stdio> {
    let mut file = tempfile::tempfile()?;
    file.write_all(request.to_string().as_bytes())?;
    file.rewind()?;
    Ok(Stdio::from(file))
}

fn failure(command: &str, finished: &child::Finished) -> ToolError {
    let stderr = String::from_utf8_lossy(&finished.stderr);
    let reason = if stderr.trim().is_empty() {
        finished.status.to_string()
    } else {
        shorten(stderr.trim(), 2000)
    };
    ToolError(format!("rasp {command} failed: {reason}"))
}

pub(super) fn findings(command: &str, args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let fix = command != "check" && bool_arg(args, "fix")?;
    let dry_run = command != "check" && bool_arg(args, "dry_run")?;
    let mut runner = Runner::new(args, cancelled)?;
    let format = if command == "lint" {
        "--output-format"
    } else {
        "--format"
    };
    let mut diff = None;
    let mut previewed = None;
    let report = if dry_run {
        let unusable = |error| ToolError(format!("cannot keep the diff: {error}"));
        let _reading = FILES.read().unwrap_or_else(PoisonError::into_inner);
        let report = runner.json(&[command, format, "json"], false)?;
        let folder = child::private_temp_folder().map_err(unusable)?;
        let file = folder.path().join("fixes.diff");
        runner.preview = Some(file.clone());
        previewed = Some(runner.json(&[command, "--fix", format, "json"], false)?);
        let text = std::fs::read(&file).map_err(unusable)?;
        diff = Some(shorten(&String::from_utf8_lossy(&text), DIFF_BUDGET));
        report
    } else if fix {
        let _writing = FILES.write().unwrap_or_else(PoisonError::into_inner);
        runner.json(&[command, "--fix", format, "json"], true)?
    } else {
        let _reading = FILES.read().unwrap_or_else(PoisonError::into_inner);
        runner.json(&[command, format, "json"], false)?
    };
    let fixes = previewed.as_ref().unwrap_or(&report);
    let count = |report: &Value, pointer: &str| {
        let count = report.pointer(pointer).cloned();
        count.unwrap_or_else(|| json!(0))
    };
    let (diagnostics, omitted) = limited(items(report.get("diagnostics")));
    let mut left_out = items(report.get("leftOut"));
    left_out.extend(
        items(report.get("partlyLeftOut"))
            .iter()
            .filter_map(|part| part.get("path").cloned()),
    );
    let skipped = limited(items(report.get("skipped"))).0;
    let mut answer = json!({
        "diagnostics": diagnostics,
        "omitted": omitted,
        "errors": count(&report, "/summary/errors"),
        "warnings": count(&report, "/summary/warnings"),
        "files_checked": count(&report, "/filesChecked"),
        "left_out": limited(left_out).0
    });
    if let Some(answer) = answer.as_object_mut() {
        if command == "check" {
            let failed = items(report.get("failed"));
            let failed: Vec<&Value> = failed.iter().filter_map(|f| f.get("message")).collect();
            let named =
                |file: &Value| json!({ "path": file.get("path"), "reason": file.get("reason") });
            let skipped: Vec<Value> = skipped.iter().map(named).collect();
            drop(answer.insert("failed".to_owned(), json!(failed)));
            drop(answer.insert("skipped".to_owned(), json!(skipped)));
        } else {
            let failed = all_failures(&report, previewed.as_ref());
            let applied = count(fixes, "/summary/fixesApplied").as_u64().unwrap_or(0);
            let files_fixed = count(fixes, "/summary/filesFixed");
            drop(answer.insert("dry_run".to_owned(), json!(dry_run)));
            drop(answer.insert("fixed".to_owned(), json!(applied)));
            drop(answer.insert("files_fixed".to_owned(), files_fixed));
            drop(answer.insert("failed".to_owned(), json!(failed)));
            drop(answer.insert("skipped".to_owned(), json!(skipped)));
        }
        if let Some(diff) = diff {
            drop(answer.insert("diff".to_owned(), json!(diff)));
        }
    }
    Ok(answer)
}

pub(super) fn format(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let dry_run = bool_arg(args, "dry_run")?;
    let runner = Runner::new(args, cancelled)?;
    let _writing = FILES.write().unwrap_or_else(PoisonError::into_inner);
    let report = runner.json(&["fmt", "--check", "--output-format", "json"], false)?;
    let mut files: Vec<String> = Vec::new();
    let mut failed = Vec::new();
    let mut left_alone: Vec<String> = Vec::new();
    let mut skipped = Vec::new();
    for entry in items(report.get("skipped")) {
        skipped.push(json!({ "path": entry.get("path"), "reason": entry.get("reason") }));
    }
    for entry in items(report.get("diagnostics")) {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
        let path = engine::relative(&runner.root, Path::new(text("filename")));
        if text("code") != "unformatted" {
            failed.push(json!({ "path": path, "message": text("message") }));
        } else if let Some(keep) = crate::keep::named_in(text("message")) {
            left_alone.push(format!("{path}: {}", keep.note()));
        } else if !files.contains(&path) {
            files.push(path);
        }
    }
    let mut result = json!({
        "dry_run": dry_run,
        "left_alone": left_alone,
        "skipped": limited(skipped).0
    });
    if dry_run {
        let printed = runner.run(&["fmt", "--diff"], false)?;
        let diff: String = String::from_utf8_lossy(&printed.stdout)
            .split_inclusive('\n')
            .filter(|line| line.starts_with([' ', '+', '-', '@', '\\']))
            .collect();
        let diff = shorten(&diff, DIFF_BUDGET);
        if let Some(result) = result.as_object_mut() {
            drop(result.insert("diff".to_owned(), json!(diff)));
        }
    } else if !files.is_empty() {
        let written = runner.run(&["fmt", "--log-level", "error"], true)?;
        if !written.status.success() {
            let reasons = String::from_utf8_lossy(&written.stderr);
            let report = runner.json(&["fmt", "--check", "--output-format", "json"], false)?;
            let left = |entry: &Value| {
                let name = entry.get("filename").and_then(Value::as_str)?;
                Some(engine::relative(&runner.root, Path::new(name)))
            };
            let found = items(report.get("diagnostics"));
            let left: BTreeSet<String> = found.iter().filter_map(left).collect();
            for path in files.extract_if(.., |path| left.contains(path)) {
                let named = ["", "Failed to write "].map(|start| format!("error: {start}{path}: "));
                let reason = reasons.lines().find_map(|line| {
                    let told = line.replace('\\', "/");
                    let start = named.iter().find(|start| told.starts_with(*start))?;
                    line.get(start.len()..)
                });
                let reason = reason.unwrap_or("it could not be written");
                failed.push(json!({ "path": path, "message": reason }));
            }
        }
    }
    let (files, omitted) = limited(files.into_iter().map(Value::String).collect());
    if let Some(result) = result.as_object_mut() {
        drop(result.insert("failed".to_owned(), json!(failed)));
        drop(result.insert("files".to_owned(), json!(files)));
        drop(result.insert("omitted".to_owned(), json!(omitted)));
    }
    Ok(result)
}

pub(super) fn deadcode(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let runner = Runner::new(args, cancelled)?;
    let _reading = FILES.read().unwrap_or_else(PoisonError::into_inner);
    let report = runner.json(&["deadcode", "--reporter", "json"], false)?;
    let mut unused = Vec::new();
    for issue in items(report.pointer("/js/issues")) {
        for (kind, entries) in issue.as_object().into_iter().flatten() {
            for entry in entries.as_array().into_iter().flatten() {
                let group = entry
                    .as_array()
                    .map_or_else(|| std::slice::from_ref(entry), Vec::as_slice);
                for entry in group {
                    unused.push(unused_entry(
                        issue.get("file"),
                        Some(&Value::String(kind.clone())),
                        entry,
                    ));
                }
            }
        }
    }
    for language in ["python", "rust"] {
        for entry in items(report.get(language)) {
            unused.push(unused_entry(entry.get("file"), entry.get("kind"), &entry));
        }
    }
    let (unused, omitted) = limited(unused);
    Ok(json!({ "unused": unused, "omitted": omitted, "failed": items(report.get("failed")) }))
}

fn unused_entry(path: Option<&Value>, kind: Option<&Value>, entry: &Value) -> Value {
    let fields = [
        ("path", path),
        ("line", entry.get("line")),
        ("kind", kind),
        ("name", entry.get("name")),
        ("confidence", entry.get("confidence")),
    ];
    fields
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value.filter(|v| !v.is_null())?.clone())))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

pub(super) fn items(value: Option<&Value>) -> Vec<Value> {
    value.and_then(Value::as_array).cloned().unwrap_or_default()
}
