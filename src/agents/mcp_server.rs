use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};

use super::{mcp, turns};

const CURRENT: &str = "2026-07-28";
const WITH_HANDSHAKE: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const UNSUPPORTED_VERSION: i64 = -32022;

const LOOK_EVERY: Duration = Duration::from_millis(5);
const TOOL_STACK: usize = 8 << 20;
const LIST_LIFETIME_MS: u64 = 3_600_000;

type Running = Mutex<HashMap<String, Arc<AtomicBool>>>;

struct Listed<'a> {
    running: &'a Running,
    id: String,
}

impl<'a> Listed<'a> {
    fn new(running: &'a Running, id: String, cancelled: &Arc<AtomicBool>) -> Self {
        drop(lock(running).insert(id.clone(), Arc::clone(cancelled)));
        Self { running, id }
    }
}

impl Drop for Listed<'_> {
    fn drop(&mut self) {
        drop(lock(self.running).remove(&self.id));
    }
}

pub(crate) fn serve() -> Result<ExitCode> {
    let running = &Running::default();
    std::thread::scope(|scope| {
        let read = read_all(scope, running);
        while !lock(running).is_empty() {
            if read.is_err() || nobody_reads() {
                lock(running).values().for_each(end);
            }
            std::thread::sleep(LOOK_EVERY);
        }
        read.map(|()| ExitCode::SUCCESS)
    })
}

fn read_all<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    running: &'scope Running,
) -> Result<()> {
    for line in std::io::stdin().lock().split(b'\n') {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            send(&error(
                &Value::Null,
                PARSE_ERROR,
                "message is not valid JSON; send one JSON-RPC 2.0 object per line",
            ))?;
            continue;
        };
        let id = message.get("id").map(Value::to_string);
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match (method.as_str(), id) {
            ("notifications/cancelled", None) => cancel(running, &message),
            ("tools/call" | "prompts/get", Some(id)) => {
                let cancelled = Arc::new(AtomicBool::new(false));
                let listed = Listed::new(running, id, &cancelled);
                let turn = mcp::line_up(&message);
                let asked = message.get("id").cloned().unwrap_or_default();
                let call = std::thread::Builder::new()
                    .stack_size(TOOL_STACK)
                    .spawn_scoped(scope, move || {
                        let reply = turns::keeping(turn, || respond(&message, &cancelled));
                        drop(listed);
                        if let Some(reply) = reply
                            && !cancelled.load(Ordering::Acquire)
                        {
                            drop(send(&reply));
                        }
                    });
                if let Err(refused) = call {
                    let why = format!("cannot start a thread for this call: {refused}");
                    send(&error(&asked, INTERNAL_ERROR, &why))?;
                }
            }
            _ => {
                if let Some(reply) = respond(&message, &AtomicBool::new(false)) {
                    send(&reply)?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn nobody_reads() -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let out = std::io::stdout();
    let mut looked = [PollFd::new(&out, PollFlags::HUP)];
    poll(&mut looked, Some(&Timespec::default())).is_ok()
        && looked
            .iter()
            .any(|out| out.revents().intersects(PollFlags::HUP | PollFlags::ERR))
}

#[cfg(not(unix))]
const fn nobody_reads() -> bool {
    false
}

fn lock(running: &Running) -> MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
    running.lock().unwrap_or_else(PoisonError::into_inner)
}

fn end(call: &Arc<AtomicBool>) {
    call.store(true, Ordering::Release);
}

fn cancel(running: &Running, message: &Value) {
    if let Some(id) = message.pointer("/params/requestId")
        && let Some(call) = lock(running).get(&id.to_string())
    {
        end(call);
    }
}

fn send(reply: &Value) -> Result<()> {
    let mut line = serde_json::to_vec(reply)?;
    line.push(b'\n');
    let mut out = std::io::stdout().lock();
    out.write_all(&line)?;
    out.flush()?;
    Ok(())
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub(super) fn respond(message: &Value, cancelled: &AtomicBool) -> Option<Value> {
    if let Some(batch) = message.as_array() {
        if batch.is_empty() {
            return Some(error(&Value::Null, INVALID_REQUEST, "the batch is empty"));
        }
        let replies: Vec<Value> = batch
            .iter()
            .filter_map(|message| respond(message, cancelled))
            .collect();
        return (!replies.is_empty()).then_some(Value::Array(replies));
    }
    let id = message.get("id");
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return id.map(|id| error(id, INVALID_REQUEST, "request needs a string `method`"));
    };
    let id = id?;
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    let version = params.get("_meta").and_then(|meta| meta.get(VERSION_KEY));
    if version.is_some() || method == "server/discover" {
        return Some(respond_statelessly(id, method, &params, version, cancelled));
    }
    let result = match method {
        "initialize" => Some(Ok(initialize(&params))),
        "ping" => Some(Ok(json!({}))),
        _ => mcp::answer(method, &params, cancelled),
    };
    Some(reply(id, method, result, "initialize, ping"))
}

fn respond_statelessly(
    id: &Value,
    method: &str,
    params: &Value,
    version: Option<&Value>,
    cancelled: &AtomicBool,
) -> Value {
    let Some(version) = version.and_then(Value::as_str) else {
        return error(
            id,
            INVALID_PARAMS,
            &format!("`params._meta` needs `{VERSION_KEY}`, for example \"{CURRENT}\""),
        );
    };
    if version != CURRENT {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": UNSUPPORTED_VERSION,
                "message": "Unsupported protocol version",
                "data": { "supported": [CURRENT], "requested": version }
            }
        });
    }
    if !params
        .get("_meta")
        .and_then(|meta| meta.get(CAPABILITIES_KEY))
        .is_some_and(Value::is_object)
    {
        return error(
            id,
            INVALID_PARAMS,
            &format!("`params._meta` needs `{CAPABILITIES_KEY}`, an object, `{{}}` for none"),
        );
    }
    let result = match method {
        "server/discover" => Some(Ok(json!({
            "supportedVersions": [CURRENT],
            "capabilities": { "tools": {}, "resources": {}, "prompts": {} },
            "instructions": mcp::INSTRUCTIONS
        }))),
        _ => mcp::answer(method, params, cancelled),
    };
    let complete = result.map(|result| result.map(|result| finished(method, result)));
    reply(id, method, complete, "server/discover")
}

fn finished(method: &str, mut result: Value) -> Value {
    let mut fields = json!({
        "resultType": "complete",
        "_meta": { SERVER_KEY: server_info() }
    });
    if let Some(fields) = fields.as_object_mut() {
        let lifetime = match method {
            "resources/read" => Some((0, "private")),
            "server/discover" => Some((LIST_LIFETIME_MS, "public")),
            _ if method.ends_with("/list") => Some((LIST_LIFETIME_MS, "public")),
            _ => None,
        };
        if let Some((ttl, scope)) = lifetime {
            fields.extend([
                ("ttlMs".to_owned(), json!(ttl)),
                ("cacheScope".to_owned(), json!(scope)),
            ]);
        }
        if let Some(result) = result.as_object_mut() {
            result.append(fields);
        }
    }
    result
}

fn reply(id: &Value, method: &str, result: mcp::Answer, own_methods: &str) -> Value {
    match result {
        Some(Ok(result)) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Some(Err(message)) => error(id, INVALID_PARAMS, &message),
        None => error(
            id,
            METHOD_NOT_FOUND,
            &format!(
                "unknown method `{method}`; supported: {own_methods}, {}",
                mcp::METHODS
            ),
        ),
    }
}

fn server_info() -> Value {
    json!({ "name": "rasp", "title": "rasp", "version": env!("CARGO_PKG_VERSION") })
}

fn initialize(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let version = WITH_HANDSHAKE
        .into_iter()
        .find(|version| requested == Some(*version))
        .unwrap_or(WITH_HANDSHAKE[0]);
    json!({
        "protocolVersion": version,
        "capabilities": {
            "tools": { "listChanged": false },
            "resources": { "subscribe": false, "listChanged": false },
            "prompts": { "listChanged": false }
        },
        "serverInfo": server_info(),
        "instructions": mcp::INSTRUCTIONS
    })
}
