use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use url::Url;

pub(crate) const PATIENCE: Duration = Duration::from_mins(2);

pub(crate) struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    messages: Receiver<Value>,
    kept: VecDeque<Value>,
    next: i64,
    ready: Value,
}

pub(crate) fn uri(path: &Path) -> String {
    Url::from_file_path(path).unwrap().to_string()
}

pub(crate) fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "git init failed");
    dir
}

pub(crate) fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap()
}

fn read(reader: &mut impl BufRead) -> Option<Value> {
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            length = value.parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

impl Client {
    pub(crate) fn spawn(dir: &Path) -> Self {
        Self::spawn_with(dir, &[])
    }

    pub(crate) fn spawn_with(dir: &Path, env: &[(&str, &Path)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lsp")
            .env_remove("RASP_DART")
            .envs(env.iter().copied())
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let (send, messages) = channel();
        drop(std::thread::spawn(move || {
            while let Some(message) = read(&mut reader) {
                if send.send(message).is_err() {
                    break;
                }
            }
        }));
        Self {
            stdin: child.stdin.take(),
            child,
            messages,
            kept: VecDeque::new(),
            next: 0,
            ready: Value::Null,
        }
    }

    pub(crate) fn start(dir: &Path, capabilities: &Value) -> Self {
        Self::start_with(dir, capabilities, &[])
    }

    pub(crate) fn start_with(dir: &Path, capabilities: &Value, env: &[(&str, &Path)]) -> Self {
        Self::greet(Self::spawn_with(dir, env), dir, capabilities, &Value::Null)
    }

    pub(crate) fn start_as(dir: &Path, capabilities: &Value, name: &str) -> Self {
        let info = json!({ "name": name, "version": "1.0" });
        Self::greet(Self::spawn(dir), dir, capabilities, &info)
    }

    fn greet(mut client: Self, dir: &Path, capabilities: &Value, info: &Value) -> Self {
        let params = json!({
            "processId": null,
            "clientInfo": info,
            "capabilities": capabilities,
            "workspaceFolders": [{ "uri": uri(dir), "name": "project" }],
        });
        client.ready = client.ask("initialize", &params).unwrap();
        client.tell("initialized", &json!({}));
        client
    }

    pub(crate) fn ready(&self) -> &Value {
        &self.ready
    }

    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(bytes).unwrap();
        stdin.flush().unwrap();
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        self.raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
    }

    pub(crate) fn tell(&mut self, method: &str, params: &Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    pub(crate) fn begin(&mut self, method: &str, params: &Value) -> i64 {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    pub(crate) fn wait(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        if let Some(at) = self.kept.iter().position(&wanted) {
            return self.kept.remove(at).unwrap();
        }
        let started = Instant::now();
        loop {
            let left = PATIENCE.saturating_sub(started.elapsed());
            let message = self
                .messages
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("no answer; kept {:?}", self.kept));
            if wanted(&message) {
                return message;
            }
            self.kept.push_back(message);
        }
    }

    pub(crate) fn finish(&mut self, id: i64) -> Result<Value, Value> {
        let answer = self.wait(|message| message["id"] == id && message.get("method").is_none());
        answer
            .get("error")
            .map_or_else(|| Ok(answer["result"].clone()), |error| Err(error.clone()))
    }

    pub(crate) fn ask(&mut self, method: &str, params: &Value) -> Result<Value, Value> {
        let id = self.begin(method, params);
        self.finish(id)
    }

    pub(crate) fn open(&mut self, path: &Path, text: &str) {
        self.tell(
            "textDocument/didOpen",
            &json!({ "textDocument": { "uri": uri(path), "languageId": "x", "version": 1, "text": text } }),
        );
    }

    pub(crate) fn replace(&mut self, path: &Path, version: i64, text: &str) {
        self.change(path, version, &json!([{ "text": text }]));
    }

    pub(crate) fn change(&mut self, path: &Path, version: i64, changes: &Value) {
        self.tell(
            "textDocument/didChange",
            &json!({ "textDocument": { "uri": uri(path), "version": version }, "contentChanges": changes }),
        );
    }

    pub(crate) fn save(&mut self, path: &Path) {
        self.tell(
            "textDocument/didSave",
            &json!({ "textDocument": { "uri": uri(path) } }),
        );
    }

    pub(crate) fn published(&mut self, path: &Path, version: i64) -> Vec<Value> {
        let uri = uri(path);
        let message = self.wait(|message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == uri.as_str()
                && message["params"]["version"] == version
        });
        message["params"]["diagnostics"].as_array().unwrap().clone()
    }

    pub(crate) fn has_published(&mut self, path: &Path) -> bool {
        self.kept.extend(self.messages.try_iter());
        let uri = uri(path);
        self.kept.iter().any(|message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == uri.as_str()
        })
    }

    pub(crate) fn format(&mut self, path: &Path) -> Result<Value, Value> {
        self.ask(
            "textDocument/formatting",
            &json!({ "textDocument": { "uri": uri(path) }, "options": { "tabSize": 2, "insertSpaces": true } }),
        )
    }

    pub(crate) fn actions(&mut self, path: &Path, range: &Value, only: &[&str]) -> Vec<Value> {
        let mut context = json!({ "diagnostics": [] });
        if !only.is_empty() {
            context["only"] = json!(only);
        }
        self.ask(
            "textDocument/codeAction",
            &json!({ "textDocument": { "uri": uri(path) }, "range": range, "context": context }),
        )
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
    }

    pub(crate) fn stop(mut self) -> Option<i32> {
        assert_eq!(self.ask("shutdown", &Value::Null), Ok(Value::Null));
        self.tell("exit", &Value::Null);
        self.code()
    }

    pub(crate) fn code(&mut self) -> Option<i32> {
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the server did not exit");
    }

    pub(crate) fn hang_up(&mut self) {
        self.stdin = None;
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn offset(text: &str, position: &Value, width: fn(char) -> usize) -> usize {
    let mut start = 0;
    for _ in 0..position["line"].as_u64().unwrap() {
        start += text.get(start..).unwrap().find('\n').unwrap() + 1;
    }
    let wanted = usize::try_from(position["character"].as_u64().unwrap()).unwrap();
    let mut seen = 0;
    for (at, c) in text.get(start..).unwrap().char_indices() {
        if seen >= wanted {
            return start + at;
        }
        seen += width(c);
    }
    text.len()
}

pub(crate) fn apply_as(text: &str, edits: &Value, width: fn(char) -> usize) -> String {
    let mut placed: Vec<(usize, usize, &str)> = edits
        .as_array()
        .unwrap()
        .iter()
        .map(|edit| {
            (
                offset(text, &edit["range"]["start"], width),
                offset(text, &edit["range"]["end"], width),
                edit["newText"].as_str().unwrap(),
            )
        })
        .collect();
    placed.sort_unstable();
    let mut updated = text.to_owned();
    for (start, end, new) in placed.into_iter().rev() {
        updated.replace_range(start..end, new);
    }
    updated
}

pub(crate) fn apply(text: &str, edits: &Value) -> String {
    apply_as(text, edits, char::len_utf16)
}

pub(crate) fn slice<'t>(text: &'t str, range: &Value) -> &'t str {
    let start = offset(text, &range["start"], char::len_utf16);
    text.get(start..offset(text, &range["end"], char::len_utf16))
        .unwrap()
}

pub(crate) fn everywhere() -> Value {
    json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 9999, "character": 0 } })
}

pub(crate) fn modern() -> Value {
    json!({
        "workspace": { "workspaceEdit": { "documentChanges": true } },
        "textDocument": { "codeAction": {
            "dataSupport": true,
            "resolveSupport": { "properties": ["edit"] },
        } },
    })
}
