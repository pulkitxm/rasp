use std::collections::BTreeSet;
use std::io::{Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::changed_files;
use super::mcp::{
    CANCELLED, LEFT_OUT, NOTHING_LOOKED_AT, ToolError, ToolResult, bool_arg, diagnostic_schema,
    failed_schema, limited, notes_schema, omitted_schema, path_args, paths_schema, project,
    put_lists, read_only, shorten, skipped_schema, with_note,
};
use super::turns::{self, Use};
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
            "failed_omitted": omitted_schema("failed"),
            "skipped": skipped_schema(),
            "skipped_omitted": omitted_schema("skipped"),
            "left_out": { "type": "array", "items": { "type": "string" }, "description": LEFT_OUT },
            "left_out_omitted": omitted_schema("left_out"),
            "notes": notes_schema(),
            "notes_omitted": omitted_schema("notes"),
            "note": { "type": "string", "description": NOTHING_LOOKED_AT },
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
                    "failed_omitted": omitted_schema("failed"),
                    "left_alone": { "type": "array", "items": { "type": "string" }, "description": "Files that may not be formatted, such as signed files, with the reason" },
                    "left_alone_omitted": omitted_schema("left_alone"),
                    "skipped": skipped_schema(),
                    "skipped_omitted": omitted_schema("skipped"),
                    "note": { "type": "string", "description": NOTHING_LOOKED_AT },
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
                                "confidence": { "type": "integer", "description": "Python only, 0 to 100" },
                                "guess": { "type": "boolean", "description": "Rust only: the name of its library is not known, so it can be in use" }
                            },
                            "required": ["path", "kind", "name"]
                        }
                    },
                    "omitted": { "type": "integer", "description": "Entries left out of `unused`" },
                    "note": { "type": "string", "description": NOTHING_LOOKED_AT },
                    "not_checked": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Folders of packages outside the workspace, which were not looked at; give one in `paths` to look at it"
                    },
                    "not_checked_omitted": omitted_schema("not_checked"),
                    "failed": failed_schema("What could not be read, so `unused` can be wrong"),
                    "failed_omitted": omitted_schema("failed")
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
    only_changed: bool,
    is_unchanged: bool,
    cancelled: &'a AtomicBool,
    preview: Option<PathBuf>,
}

impl<'a> Runner<'a> {
    fn new(args: &Value, cancelled: &'a AtomicBool) -> Result<Self, ToolError> {
        let (root, _) = project()?;
        let mut scope = Vec::new();
        let only_changed = bool_arg(args, "changed")?;
        if only_changed {
            scope.push("--changed=HEAD".to_owned());
        }
        for path in path_args(args, &root)? {
            let inside = path.strip_prefix(&root).unwrap_or(&path);
            scope.push(Path::new(".").join(inside).to_string_lossy().into_owned());
        }
        Ok(Self {
            root,
            scope,
            only_changed,
            is_unchanged: false,
            cancelled,
            preview: None,
        })
    }

    fn turn(&mut self, files: Use) -> Result<turns::Turn, ToolError> {
        let turn = turns::wait(files, self.cancelled)?;
        if self.only_changed {
            let changed = changed_files(&self.root).map_err(|error| {
                ToolError(format!(
                    "{error:#}; `changed` needs a git repository, call without it to look at everything"
                ))
            })?;
            self.is_unchanged = changed.is_empty();
        }
        Ok(turn)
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
        read(args, &self.run(args, writes)?)
    }

    fn report(&self, args: &[&str], writes: bool) -> Result<(Value, Vec<String>), ToolError> {
        let finished = self.run(args, writes)?;
        let warnings = String::from_utf8_lossy(&finished.stderr)
            .lines()
            .filter_map(|line| line.strip_prefix("warning: "))
            .map(|warning| shorten(warning, 600))
            .collect();
        Ok((read(args, &finished)?, warnings))
    }
}

fn read(args: &[&str], finished: &child::Finished) -> Result<Value, ToolError> {
    if finished.status.success() && finished.stdout.trim_ascii().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&finished.stdout).map_err(|_| failure(&args.join(" "), finished))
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
    files: Use,
    cancelled: &AtomicBool,
) -> Result<Value, ToolError> {
    let cannot_start = |error: std::io::Error| ToolError(format!("cannot start rasp: {error}"));
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let input = as_input(&request).map_err(cannot_start)?;
    let never = AtomicBool::new(false);
    let writes = files == Use::Writes;
    let _turn = turns::wait(files, cancelled)?;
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
    if command == "lint" && runner.only_changed && runner.scope.len() == 1 {
        runner.scope.push(".".to_owned());
    }
    let format = if command == "lint" {
        "--output-format"
    } else {
        "--format"
    };
    let mut looks = vec![command, format, "json"];
    if command == "lint" {
        looks.extend(crate::cli::ONLY_LOOKS);
    }
    let mut diff = None;
    let mut previewed = None;
    let (report, warnings) = if dry_run {
        let unusable = |error| ToolError(format!("cannot keep the diff: {error}"));
        let _reading = runner.turn(Use::Reads)?;
        let report = runner.report(&looks, false)?;
        let folder = child::private_temp_folder().map_err(unusable)?;
        let file = folder.path().join("fixes.diff");
        runner.preview = Some(file.clone());
        previewed = Some(runner.json(&[command, "--fix", format, "json"], false)?);
        let text = std::fs::read(&file).map_err(unusable)?;
        diff = Some(shorten(&String::from_utf8_lossy(&text), DIFF_BUDGET));
        report
    } else if fix {
        let _writing = runner.turn(Use::Writes)?;
        runner.report(&[command, "--fix", format, "json"], true)?
    } else {
        let _reading = runner.turn(Use::Reads)?;
        runner.report(&looks, false)?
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
    let mut answer = json!({
        "diagnostics": diagnostics,
        "omitted": omitted,
        "errors": count(&report, "/summary/errors"),
        "warnings": count(&report, "/summary/warnings"),
        "files_checked": count(&report, "/filesChecked")
    });
    let skipped = items(report.get("skipped"));
    let note = no_file(&report, &runner);
    let mut notes = untold(warnings, &skipped, &left_out, note.as_deref());
    let without_linter = report.get("withoutLinter").cloned();
    let without_linter = without_linter.and_then(|counts| serde_json::from_value(counts).ok());
    let told = without_linter.and_then(crate::left_out::no_linter::described);
    notes.extend(told.map(Value::String));
    let mut failed = all_failures(&report, previewed.as_ref());
    if command == "check" {
        failed = failed
            .iter()
            .filter_map(|f| f.get("message").cloned())
            .collect();
    } else if let Some(answer) = answer.as_object_mut() {
        drop(answer.insert("dry_run".to_owned(), json!(dry_run)));
        let applied = count(fixes, "/summary/fixesApplied").as_u64().unwrap_or(0);
        drop(answer.insert("fixed".to_owned(), json!(applied)));
        drop(answer.insert(
            "files_fixed".to_owned(),
            count(fixes, "/summary/filesFixed"),
        ));
        if let Some(diff) = diff {
            drop(answer.insert("diff".to_owned(), json!(diff)));
        }
    }
    let lists = [
        ("failed", failed),
        ("skipped", skipped),
        ("left_out", left_out),
    ];
    put_lists(&mut answer, lists);
    if !notes.is_empty() {
        put_lists(&mut answer, [("notes", notes)]);
    }
    Ok(with_note(answer, note))
}

fn untold(
    warnings: Vec<String>,
    skipped: &[Value],
    left_out: &[Value],
    note: Option<&str>,
) -> Vec<Value> {
    let skipped = skipped.iter().filter_map(|file| file.get("path"));
    let told: Vec<&str> = skipped.chain(left_out).filter_map(Value::as_str).collect();
    let is_told = |warning: &String| {
        note.is_some_and(|note| warning.contains(note) || note.contains(warning.as_str()))
            || told.iter().any(|path| warning.starts_with(path))
    };
    let mut warnings = warnings;
    warnings.retain(|warning| !is_told(warning));
    warnings.into_iter().map(Value::String).collect()
}

fn no_file(report: &Value, runner: &Runner<'_>) -> Option<String> {
    let has_looked = report.get("filesChecked").and_then(Value::as_u64) > Some(0)
        || !items(report.get("diagnostics")).is_empty();
    if runner.is_unchanged && !has_looked {
        return Some("no file changed since HEAD, so none was looked at".to_owned());
    }
    let message = report.pointer("/noFileChecked/message")?.as_str()?;
    Some(shorten(message, 600))
}

pub(super) fn format(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let dry_run = bool_arg(args, "dry_run")?;
    let mut runner = Runner::new(args, cancelled)?;
    let files = if dry_run { Use::Reads } else { Use::Writes };
    let _turn = runner.turn(files)?;
    let report = runner.json(&["fmt", "--check", "--output-format", "json"], false)?;
    let mut files: Vec<String> = Vec::new();
    let mut failed = Vec::new();
    let mut left_alone = Vec::new();
    let skipped = items(report.get("skipped"));
    for entry in items(report.get("diagnostics")) {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
        let path = engine::relative(&runner.root, Path::new(text("filename")));
        if text("code") != "unformatted" {
            failed.push(json!({ "path": path, "message": text("message") }));
        } else if let Some(keep) = crate::keep::named_in(text("message")) {
            left_alone.push(Value::String(format!("{path}: {}", keep.note())));
        } else if !files.contains(&path) {
            files.push(path);
        }
    }
    let mut result = json!({ "dry_run": dry_run });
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
        drop(result.insert("files".to_owned(), json!(files)));
        drop(result.insert("omitted".to_owned(), json!(omitted)));
    }
    let lists = [
        ("failed", failed),
        ("left_alone", left_alone),
        ("skipped", skipped),
    ];
    put_lists(&mut result, lists);
    let note = no_file(&report, &runner);
    Ok(with_note(result, note))
}

pub(super) fn deadcode(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let runner = Runner::new(args, cancelled)?;
    let _reading = turns::wait(Use::Reads, cancelled)?;
    let words = ["deadcode", "--reporter", "json"];
    let finished = runner.run(&words, false)?;
    let report = read(&words, &finished)?;
    let is_empty = report.as_object().is_some_and(serde_json::Map::is_empty);
    let note = is_empty.then(|| {
        let said = String::from_utf8_lossy(&finished.stderr);
        let why = said
            .lines()
            .find_map(|line| line.strip_prefix("rasp deadcode: "));
        shorten(why.unwrap_or("nothing to analyze"), 600)
    });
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
    let mut answer = json!({ "unused": unused, "omitted": omitted });
    put_lists(&mut answer, [("failed", items(report.get("failed")))]);
    let not_checked = items(report.get("not_checked"));
    if !not_checked.is_empty() {
        put_lists(&mut answer, [("not_checked", not_checked)]);
    }
    Ok(with_note(answer, note))
}

fn unused_entry(path: Option<&Value>, kind: Option<&Value>, entry: &Value) -> Value {
    let fields = [
        ("path", path),
        ("line", entry.get("line")),
        ("kind", kind),
        ("name", entry.get("name")),
        ("confidence", entry.get("confidence")),
        ("guess", entry.get("guess")),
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
