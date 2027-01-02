use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::local_ci::{LOG_BUDGET, command, end_of, finish, tasks_of, tasks_schema, with_file};
use super::mcp::{ToolError, ToolResult, bool_arg, project, read_only, shorten};
use super::turns::{self, Use};

pub(super) fn list_tool() -> Value {
    json!({
        "name": "tasks",
        "title": "List tasks and deployments",
        "description": "List what rasp.toml defines for this project: its tasks and pipelines, which `run` starts, and its deployments, which `deploy` starts. With `name`, return the plan of that task or pipeline instead: every step in order, its command, and whether its result is cached. Starts nothing.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "A task or pipeline whose plan to return" }
            },
            "additionalProperties": false
        },
        "outputSchema": {
            "type": "object",
            "properties": {
                "tasks": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "kind": { "type": "string", "enum": ["task", "pipeline"] },
                            "description": { "type": "string" }
                        },
                        "required": ["name", "kind", "description"]
                    }
                },
                "deployments": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "description": { "type": "string" },
                            "before": { "type": "array", "items": { "type": "string" } },
                            "branch": { "type": "string", "description": "The branch it is deployed from; * for any" },
                            "agents": { "type": "boolean", "description": "Whether you may start it" }
                        },
                        "required": ["name", "description", "before", "branch", "agents"]
                    }
                },
                "plan": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string" },
                            "command": { "type": "string" },
                            "after": { "type": "array", "items": { "type": "string" } },
                            "status": { "type": "string", "enum": ["run", "cached", "uncached"] }
                        },
                        "required": ["id", "command", "after", "status"]
                    }
                }
            }
        },
        "annotations": read_only()
    })
}

pub(super) fn run_tool() -> Value {
    json!({
        "name": "run",
        "title": "Run a task",
        "description": "Run a task or pipeline of rasp.toml, as `rasp run` does, with what it depends on. `tasks` lists them. Returns every task with its status, and for those that failed the findings and the end of the output.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The task or pipeline" }
            },
            "required": ["name"],
            "additionalProperties": false
        },
        "outputSchema": tasks_schema(),
        "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true }
    })
}

pub(super) fn deploy_tool() -> Value {
    json!({
        "name": "deploy",
        "title": "Deploy the project",
        "description": "Deploy this project, as `rasp deploy` does: what must run before, the command, a check that it works. Call it only when you are asked to deploy or the project's rules say so, and with `dry_run: true` first to see the plan. It works only when the deployment sets `agents = true` in rasp.toml; do not change that yourself. A failure says how to go back, which `rollback: true` does.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The deployment; can be left out when there is one" },
                "dry_run": { "type": "boolean", "description": "Return the plan and start nothing", "default": false },
                "rollback": { "type": "boolean", "description": "Go back to the release that was out before; not together with `dry_run`", "default": false }
            },
            "additionalProperties": false
        },
        "outputSchema": {
            "type": "object",
            "properties": {
                "deployed": { "type": "boolean" },
                "message": { "type": "string" },
                "advice": { "type": "string", "description": "What to do after a failure" },
                "commit": { "type": "string" },
                "run": { "type": "integer" },
                "duration_ms": { "type": "integer" },
                "log": { "type": "string", "description": "The end of the output, after a failure" },
                "plan": { "type": "object", "description": "With `dry_run`: the commit, what is out now, the steps, in `rollback` the way back, in `refused` why it would not start, and in `agents` whether you may start it" }
            }
        },
        "annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": true }
    })
}

fn name_of(args: &Value) -> Result<Option<String>, ToolError> {
    match args.get("name") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) if !name.is_empty() && !name.starts_with('-') => {
            Ok(Some(name.clone()))
        }
        Some(_) => Err(ToolError(
            "`name` must be the name of a task, pipeline or deployment; call `tasks` to see them"
                .to_owned(),
        )),
    }
}

fn printed(root: &Path, args: &[&str], cancelled: &AtomicBool) -> ToolResult {
    let finished = finish(command(root, args)?, cancelled)?;
    serde_json::from_slice(&finished.stdout).map_err(|_| refusal(&finished.stderr))
}

fn refusal(stderr: &[u8]) -> ToolError {
    let text = String::from_utf8_lossy(stderr);
    ToolError(shorten(text.trim(), 2000))
}

pub(super) fn list(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let (root, config) = project()?;
    let Some(name) = name_of(args)? else {
        return Ok(json!({
            "tasks": crate::pipeline::catalog(&config),
            "deployments": crate::deploy::show::catalog(&config),
        }));
    };
    let plan = printed(&root, &["plan", &name, "--json"], cancelled)?;
    let nodes = plan.get("nodes").and_then(Value::as_array);
    let steps: Vec<Value> = nodes
        .into_iter()
        .flatten()
        .map(|node| {
            json!({
                "id": node.get("id"),
                "command": node.get("command"),
                "after": node.get("deps"),
                "status": node.get("status"),
            })
        })
        .collect();
    Ok(json!({ "plan": steps }))
}

pub(super) fn run(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let (root, _) = project()?;
    let name = name_of(args)?
        .ok_or_else(|| ToolError("`name` is missing; call `tasks` to see them".to_owned()))?;
    tasks_of(&root, &["run", &name], cancelled)
}

pub(super) fn deploy(args: &Value, cancelled: &AtomicBool) -> ToolResult {
    let (root, _) = project()?;
    let name = name_of(args)?;
    let mut words = vec!["deploy"];
    words.extend(name.as_deref());
    let goes_back = bool_arg(args, "rollback")?;
    if bool_arg(args, "dry_run")? {
        if goes_back {
            return Err(ToolError(
                "`dry_run` plans a deployment, not the way back; call it without `rollback`, and read `rollback` in the plan"
                    .to_owned(),
            ));
        }
        words.extend(["--dry-run", "--json"]);
        return Ok(json!({ "plan": printed(&root, &words, cancelled)? }));
    }
    if goes_back {
        words.push("--rollback");
    }
    drop(turns::wait(Use::Reads, cancelled)?);
    let file = |file: &Path| vec![format!("--result={}", file.display())];
    let (report, finished) = with_file(&root, &words, file, cancelled)?;
    let report = report.ok_or_else(|| refusal(&finished.stderr))?;
    let is_deployed = report.get("deployed") == Some(&json!(true));
    let mut told = json!({
        "deployed": is_deployed,
        "message": report.get("message"),
        "commit": report.get("commit"),
        "run": report.get("run"),
        "duration_ms": report.get("durationMs"),
    });
    if !is_deployed && let Some(told) = told.as_object_mut() {
        let log = String::from_utf8_lossy(&finished.stdout);
        let advice = report.get("advice").cloned().unwrap_or_default();
        drop(told.insert("advice".to_owned(), advice));
        drop(told.insert("log".to_owned(), json!(end_of(&log, LOG_BUDGET))));
    }
    Ok(told)
}
