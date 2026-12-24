use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{Context as _, Result};
use crossbeam_channel::{Sender, after, never, select, unbounded};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    CancelParams, ClientCapabilities, CodeAction, CodeActionOptions, CodeActionOrCommand,
    CodeActionProviderCapability, DidChangeWatchedFilesParams,
    DidChangeWatchedFilesRegistrationOptions, DidChangeWorkspaceFoldersParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DidSaveTextDocumentParams,
    DocumentFormattingParams, DocumentRangeFormattingParams, FileSystemWatcher, GlobPattern,
    InitializeParams, InitializeResult, MessageType, NumberOrString, OneOf,
    PublishDiagnosticsParams, Registration, RegistrationParams, SaveOptions, ServerCapabilities,
    ServerInfo, ShowMessageParams, TextDocumentContentChangeEvent, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions, TextEdit, Url,
    WorkspaceFoldersServerCapabilities, WorkspaceServerCapabilities,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::actions::{self, FIX_ALL, FIX_SPELLING, Shape, Target, Wish};
use super::analysis::{self, Analysis};
use super::document::{Document, Run, Slot};
use super::pool::{Cancel, Ended, Pool};
use super::text::{Breaks, Encoding, Text};
use super::wire;
use super::worker::{Kind, Source, State};
use crate::diagnostic::Fix;

const CONFIG_FILES: &[&str] = &[
    "**/{rasp.toml,.raspignore,.ignore,.gitignore,.editorconfig}",
    "**/{pyproject.toml,ruff.toml,.ruff.toml,setup.cfg,tox.ini}",
    "**/{.oxlintrc.json,.oxlintrc.jsonc,oxlint.config.ts,tsconfig.json,jsconfig.json,package.json}",
    "**/{.prettierrc,.prettierrc.*,prettier.config.*,.prettierignore,biome.json,biome.jsonc,.oxfmtrc.json,.oxfmtrc.jsonc}",
    "**/{typos.toml,_typos.toml,.typos.toml,Cargo.toml,clippy.toml,.clippy.toml,rustfmt.toml,.rustfmt.toml,go.mod}",
    "**/{.sqlfluff,.sqlfluffignore,.sqruff,.shellcheckrc,shellcheckrc,.hadolint.yaml,.hadolint.yml,hadolint.yaml,hadolint.yml}",
    "**/{.swiftlint.yml,.swift-format,.swiftformat,.rubocop.yml,.rubocop_todo.yml,.clang-tidy,.clang-format,.clangd,compile_commands.json}",
    "**/{analysis_options.yaml,pubspec.yaml,buf.yaml,buf.work.yaml,.tflint.hcl,lychee.toml,actionlint.yaml,actionlint.yml}",
    "**/{mago.*,mago.dist.*,checkstyle.xml,google_checks.xml,sun_checks.xml,pmd.xml,pmd-ruleset.xml}",
];

const REFUSED: i32 = -32803;

#[derive(Debug)]
enum Event {
    Analyzed {
        uri: Url,
        slot: Slot,
        run: u64,
        analysis: Box<Analysis>,
    },
    Answered(RequestId, Ended),
}

#[derive(Debug)]
enum Asked {
    Format,
    Resolve(Box<CodeAction>),
    Actions(Vec<CodeAction>),
}

#[derive(Debug)]
struct Ask {
    asked: Asked,
    uri: Url,
    generation: u64,
    #[expect(dead_code, reason = "dropping it cancels the run")]
    cancel: Cancel,
}

#[derive(Debug)]
struct Refusal {
    code: i32,
    message: String,
}

impl Refusal {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code: code as i32,
            message: message.into(),
        }
    }

    fn changed() -> Self {
        Self::new(
            ErrorCode::ContentModified,
            "the file changed in the meantime",
        )
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Changes {
    text_document: Changed,
    content_changes: Vec<TextDocumentContentChangeEvent>,
}

#[derive(Debug, serde::Deserialize)]
struct Changed {
    uri: Url,
    version: Option<i32>,
}

type Digest = Box<dyn FnOnce(Ended) -> Event + Send>;
type Answer = Result<Option<Value>, Refusal>;

#[derive(Debug)]
struct Server {
    out: Sender<Message>,
    pool: Pool<Event>,
    shape: Shape,
    resolves: bool,
    folders: Vec<PathBuf>,
    documents: BTreeMap<Url, Document>,
    asks: BTreeMap<String, (RequestId, Ask)>,
    count: u64,
    said: BTreeSet<String>,
    is_down: bool,
}

pub(super) fn serve() -> Result<ExitCode> {
    let (connection, wires) = wire::connect();
    let Some((id, params)) = introduced(&connection) else {
        return Ok(ExitCode::FAILURE);
    };
    let capabilities = &params.capabilities;
    let encoding = Encoding::negotiate(
        capabilities
            .general
            .as_ref()
            .and_then(|general| general.position_encodings.as_deref()),
    );
    let result = InitializeResult {
        capabilities: offered(encoding),
        server_info: Some(ServerInfo {
            name: "rasp".to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }),
    };
    if connection
        .initialize_finish(id, serde_json::to_value(result)?)
        .is_err()
    {
        return Ok(ExitCode::FAILURE);
    }
    let (done, finished) = unbounded();
    let mut server = Server {
        out: connection.sender.clone(),
        pool: Pool::new(done),
        shape: Shape {
            encoding,
            versioned: takes_versions(capabilities),
        },
        resolves: resolves_edits(capabilities),
        folders: folders(&params),
        documents: BTreeMap::new(),
        asks: BTreeMap::new(),
        count: 0,
        said: BTreeSet::new(),
        is_down: false,
    };
    if watches_files(capabilities) {
        server.watch()?;
    }
    let mut code = ExitCode::FAILURE;
    loop {
        let timer = server.next_due().map_or_else(never, |due| {
            after(due.saturating_duration_since(Instant::now()))
        });
        select! {
            recv(connection.receiver) -> message => match message {
                Err(_) => break,
                Ok(Message::Notification(note)) if note.method == "exit" => {
                    if server.is_down {
                        code = ExitCode::SUCCESS;
                    }
                    break;
                }
                Ok(message) => server.receive(message),
            },
            recv(finished) -> result => match result {
                Ok(event) => server.finish(event),
                Err(_) => break,
            },
            recv(timer) -> _ => {}
        }
        server.start_due();
    }
    server.stop();
    drop(connection);
    wires.join().context("cannot read the editor's messages")?;
    Ok(code)
}

fn introduced(connection: &Connection) -> Option<(RequestId, InitializeParams)> {
    loop {
        let (id, params) = connection.initialize_start().ok()?;
        match read(params) {
            Ok(params) => return Some((id, params)),
            Err(refusal) => {
                let refusal = Response::new_err(id, refusal.code, refusal.message);
                connection.sender.send(refusal.into()).ok()?;
            }
        }
    }
}

fn offered(encoding: Encoding) -> ServerCapabilities {
    ServerCapabilities {
        position_encoding: Some(encoding.kind()),
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::INCREMENTAL),
                save: Some(TextDocumentSyncSaveOptions::SaveOptions(SaveOptions {
                    include_text: Some(false),
                })),
                ..TextDocumentSyncOptions::default()
            },
        )),
        document_formatting_provider: Some(OneOf::Left(true)),
        document_range_formatting_provider: Some(OneOf::Left(true)),
        code_action_provider: Some(CodeActionProviderCapability::Options(CodeActionOptions {
            code_action_kinds: Some(vec![
                lsp_types::CodeActionKind::QUICKFIX,
                FIX_ALL,
                FIX_SPELLING,
            ]),
            resolve_provider: Some(true),
            ..CodeActionOptions::default()
        })),
        workspace: Some(WorkspaceServerCapabilities {
            workspace_folders: Some(WorkspaceFoldersServerCapabilities {
                supported: Some(true),
                change_notifications: Some(OneOf::Left(true)),
            }),
            file_operations: None,
        }),
        ..ServerCapabilities::default()
    }
}

fn takes_versions(capabilities: &ClientCapabilities) -> bool {
    capabilities
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.workspace_edit.as_ref())
        .and_then(|edit| edit.document_changes)
        .unwrap_or_default()
}

fn resolves_edits(capabilities: &ClientCapabilities) -> bool {
    capabilities
        .text_document
        .as_ref()
        .and_then(|document| document.code_action.as_ref())
        .filter(|action| action.data_support == Some(true))
        .and_then(|action| action.resolve_support.as_ref())
        .is_some_and(|support| support.properties.iter().any(|name| name == "edit"))
}

fn watches_files(capabilities: &ClientCapabilities) -> bool {
    capabilities
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.did_change_watched_files.as_ref())
        .and_then(|watched| watched.dynamic_registration)
        .unwrap_or_default()
}

#[expect(deprecated, reason = "older editors send only a root")]
fn folders(params: &InitializeParams) -> Vec<PathBuf> {
    let named: Vec<PathBuf> = params
        .workspace_folders
        .iter()
        .flatten()
        .filter_map(|folder| file_path(&folder.uri))
        .collect();
    if !named.is_empty() {
        return named;
    }
    params
        .root_uri
        .as_ref()
        .and_then(file_path)
        .into_iter()
        .collect()
}

fn read<P: DeserializeOwned>(params: Value) -> Result<P, Refusal> {
    serde_json::from_value(params)
        .map_err(|error| Refusal::new(ErrorCode::InvalidParams, error.to_string()))
}

fn answer(value: impl Serialize) -> Answer {
    serde_json::to_value(value)
        .map(Some)
        .map_err(|error| Refusal::new(ErrorCode::InternalError, error.to_string()))
}

fn stand_in(language: &str) -> &str {
    match language {
        "python" => "py",
        "javascript" => "js",
        "javascriptreact" => "jsx",
        "typescript" => "ts",
        "typescriptreact" => "tsx",
        "markdown" => "md",
        "yaml" => "yml",
        "rust" => "rs",
        "shellscript" | "sh" | "bash" => "sh",
        "ruby" => "rb",
        "kotlin" => "kt",
        "terraform" => "tf",
        "csharp" => "cs",
        other => other,
    }
}

fn file_path(uri: &Url) -> Option<PathBuf> {
    (uri.scheme() == "file")
        .then(|| uri.to_file_path().ok())
        .flatten()
}

fn is_config(path: &Path) -> bool {
    static GLOBS: OnceLock<Option<globset::GlobSet>> = OnceLock::new();
    let globs = GLOBS.get_or_init(|| {
        let globs: Vec<String> = CONFIG_FILES.iter().map(|glob| (*glob).to_owned()).collect();
        crate::config::globset(&globs).ok()
    });
    globs.as_ref().is_some_and(|globs| globs.is_match(path))
}

impl Server {
    fn stop(self) {
        drop(self.documents);
        drop(self.asks);
        drop(self.out);
        self.pool.close();
    }

    fn abandon(&mut self) {
        let asked = std::mem::take(&mut self.asks).into_values();
        let waiting = std::mem::take(&mut self.documents)
            .into_values()
            .flat_map(|document| document.waiting);
        let left: Vec<RequestId> = asked
            .map(|(id, _)| id)
            .chain(waiting.map(|(id, _)| id))
            .collect();
        for id in left {
            let refusal = Refusal::new(ErrorCode::RequestCanceled, "the server is shutting down");
            self.respond(id, Err(refusal));
        }
    }

    fn send(&self, message: impl Into<Message>) {
        drop(self.out.send(message.into()));
    }

    fn tell(&self, method: &str, params: impl Serialize) {
        self.send(Notification::new(method.to_owned(), params));
    }

    fn respond(&self, id: RequestId, answer: Answer) {
        let response = match answer {
            Ok(Some(value)) => Response::new_ok(id, value),
            Ok(None) => return,
            Err(refusal) => Response::new_err(id, refusal.code, refusal.message),
        };
        self.send(response);
    }

    fn watch(&self) -> Result<()> {
        let watchers = CONFIG_FILES
            .iter()
            .map(|glob| FileSystemWatcher {
                glob_pattern: GlobPattern::String((*glob).to_owned()),
                kind: None,
            })
            .collect();
        let options = DidChangeWatchedFilesRegistrationOptions { watchers };
        self.send(Request::new(
            RequestId::from("rasp/watch".to_owned()),
            "client/registerCapability".to_owned(),
            RegistrationParams {
                registrations: vec![Registration {
                    id: "rasp/watch".to_owned(),
                    method: "workspace/didChangeWatchedFiles".to_owned(),
                    register_options: Some(serde_json::to_value(options)?),
                }],
            },
        ));
        Ok(())
    }

    const fn next(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    fn next_due(&self) -> Option<Instant> {
        self.documents.values().filter_map(Document::next).min()
    }

    fn receive(&mut self, message: Message) {
        match message {
            Message::Request(request) => {
                let id = request.id.clone();
                let answer = if self.is_down {
                    Err(Refusal::new(
                        ErrorCode::InvalidRequest,
                        "the server is shutting down",
                    ))
                } else {
                    self.request(request)
                };
                self.respond(id, answer);
            }
            Message::Notification(note) if !self.is_down => {
                if let Err(refusal) = self.notified(note) {
                    self.tell(
                        "window/logMessage",
                        ShowMessageParams {
                            typ: MessageType::ERROR,
                            message: refusal.message,
                        },
                    );
                }
            }
            Message::Notification(_) | Message::Response(_) => {}
        }
    }

    fn request(&mut self, request: Request) -> Answer {
        let Request { id, method, params } = request;
        match method.as_str() {
            "shutdown" => {
                self.is_down = true;
                self.abandon();
                Ok(Some(Value::Null))
            }
            "textDocument/formatting" => {
                let params: DocumentFormattingParams = read(params)?;
                self.format(id, &params.text_document.uri, None)
            }
            "textDocument/rangeFormatting" => {
                let params: DocumentRangeFormattingParams = read(params)?;
                self.format(id, &params.text_document.uri, Some(params.range))
            }
            "textDocument/codeAction" => {
                let params: Wish = read(params)?;
                self.actions(id, params)
            }
            "codeAction/resolve" => {
                let action: CodeAction = read(params)?;
                self.resolve(id, action)
            }
            _ => Err(Refusal::new(
                ErrorCode::MethodNotFound,
                format!("rasp does not handle {method}"),
            )),
        }
    }

    fn notified(&mut self, note: Notification) -> Result<(), Refusal> {
        let Notification { method, params } = note;
        match method.as_str() {
            "textDocument/didOpen" => self.open(read(params)?),
            "textDocument/didChange" => {
                let uri = params.pointer("/textDocument/uri").cloned();
                match read(params) {
                    Ok(params) => self.change(params),
                    Err(refusal) => {
                        self.lose(uri);
                        return Err(refusal);
                    }
                }
            }
            "textDocument/didSave" => self.saved(&read(params)?),
            "textDocument/didClose" => self.close(&read(params)?),
            "workspace/didChangeConfiguration" => self.refresh(),
            "workspace/didChangeWatchedFiles" => self.moved(&read(params)?),
            "workspace/didChangeWorkspaceFolders" => self.refold(read(params)?),
            "$/cancelRequest" => self.cancel(read(params)?),
            _ => {}
        }
        Ok(())
    }

    fn open(&mut self, params: DidOpenTextDocumentParams) {
        let item = params.text_document;
        let generation = self.next();
        let on_disk = file_path(&item.uri);
        let is_file = on_disk.is_some();
        let path = on_disk.unwrap_or_else(|| {
            let folder = self.folders.first().cloned();
            folder
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default()
                .join(format!("untitled.{}", stand_in(&item.language_id)))
        });
        let document = Document {
            folder: self.folder_of(&path),
            path,
            is_file,
            is_lost: false,
            version: item.version,
            generation,
            text: Text::new(item.text),
            due: is_file.then(Instant::now),
            outdated: None,
            saved: None,
            runs: BTreeMap::new(),
            results: BTreeMap::new(),
            tried_disk: None,
            started: Instant::now(),
            cost: std::time::Duration::ZERO,
            waiting: Vec::new(),
            uri: item.uri.clone(),
        };
        drop(self.documents.insert(item.uri, document));
    }

    fn folder_of(&self, path: &Path) -> PathBuf {
        self.folders
            .iter()
            .filter(|folder| path.starts_with(folder))
            .max_by_key(|folder| folder.components().count())
            .cloned()
            .or_else(|| path.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    }

    fn change(&mut self, mut params: Changes) {
        let generation = self.next();
        let encoding = self.shape.encoding;
        let Some(document) = self.documents.get_mut(&params.text_document.uri) else {
            return;
        };
        if document.is_lost {
            let whole = params
                .content_changes
                .iter()
                .rposition(|change| change.range.is_none());
            let Some(whole) = whole else {
                return;
            };
            drop(params.content_changes.drain(..whole));
            document.is_lost = false;
            document.results.clear();
        }
        let edits: Vec<Fix> = params
            .content_changes
            .into_iter()
            .map(|change| document.text.apply(change, encoding))
            .collect();
        let version = params.text_document.version.unwrap_or(document.version);
        document.changed(version, &edits, generation);
        let uri = &params.text_document.uri;
        let late: Vec<RequestId> = self
            .asks
            .extract_if(.., |_, (_, ask)| ask.uri == *uri)
            .map(|(_, (id, _))| id)
            .collect();
        for id in late {
            self.respond(id, Err(Refusal::changed()));
        }
    }

    fn lose(&mut self, uri: Option<Value>) {
        let generation = self.next();
        let uri: Option<Url> = uri.and_then(|uri| serde_json::from_value(uri).ok());
        let Some(uri) = uri else {
            return;
        };
        if let Some(document) = self.documents.get_mut(&uri) {
            document.lose(generation);
            self.publish(&uri);
            self.settle(&uri);
        }
    }

    fn moved(&mut self, params: &DidChangeWatchedFilesParams) {
        let matters = params
            .changes
            .iter()
            .filter_map(|change| file_path(&change.uri))
            .any(|path| is_config(&path) && !self.is_skipped(&path));
        if matters {
            self.refresh();
        }
    }

    fn is_skipped(&self, path: &Path) -> bool {
        let inside = path.strip_prefix(self.folder_of(path)).unwrap_or(path);
        inside.components().any(|part| {
            let name = part.as_os_str().to_str();
            name.is_some_and(|name| crate::engine::DEFAULT_EXCLUDES.contains(&name))
        })
    }

    fn saved(&mut self, params: &DidSaveTextDocumentParams) {
        let uri = &params.text_document.uri;
        let is_config = file_path(uri).is_some_and(|path| is_config(&path));
        if is_config {
            self.refresh();
        } else if let Some(document) = self.documents.get_mut(uri) {
            document.saved();
            self.settle(uri);
        }
    }

    fn close(&mut self, params: &DidCloseTextDocumentParams) {
        let uri = &params.text_document.uri;
        if let Some(document) = self.documents.remove(uri) {
            for (id, _) in document.waiting {
                self.respond(id, Ok(Some(Value::Null)));
            }
            self.tell(
                "textDocument/publishDiagnostics",
                PublishDiagnosticsParams::new(uri.clone(), Vec::new(), None),
            );
        }
    }

    fn refresh(&mut self) {
        for document in self.documents.values_mut() {
            document.refresh();
        }
    }

    fn refold(&mut self, params: DidChangeWorkspaceFoldersParams) {
        let paths = |folders: Vec<lsp_types::WorkspaceFolder>| -> Vec<PathBuf> {
            folders
                .into_iter()
                .filter_map(|folder| file_path(&folder.uri))
                .collect()
        };
        let removed = paths(params.event.removed);
        self.folders.retain(|folder| !removed.contains(folder));
        self.folders.extend(paths(params.event.added));
        let moved: Vec<(Url, PathBuf)> = self
            .documents
            .iter()
            .map(|(uri, document)| (uri.clone(), self.folder_of(&document.path)))
            .filter(|(uri, folder)| {
                self.documents
                    .get(uri)
                    .is_some_and(|document| document.folder != *folder)
            })
            .collect();
        for (uri, folder) in moved {
            if let Some(document) = self.documents.get_mut(&uri) {
                document.folder = folder;
                document.refresh();
            }
        }
    }

    fn cancel(&mut self, params: CancelParams) {
        let id = match params.id {
            NumberOrString::Number(id) => RequestId::from(id),
            NumberOrString::String(id) => RequestId::from(id),
        };
        let mut found = self.asks.remove(&id.to_string()).is_some();
        for document in self.documents.values_mut() {
            let before = document.waiting.len();
            document.waiting.retain(|(waiting, _)| *waiting != id);
            found |= document.waiting.len() != before;
        }
        if found {
            self.respond(
                id,
                Err(Refusal::new(ErrorCode::RequestCanceled, "canceled")),
            );
        }
    }

    fn start_due(&mut self) {
        let now = Instant::now();
        let due: Vec<Url> = self
            .documents
            .iter()
            .filter(|(_, document)| document.next().is_some_and(|due| due <= now))
            .map(|(uri, _)| uri.clone())
            .collect();
        for uri in due {
            let Some(document) = self.documents.get_mut(&uri) else {
                continue;
            };
            let is_typed = document.due.is_some();
            document.begin(now);
            for kind in [Kind::Check, Kind::Lint, Kind::Spell] {
                self.start(&uri, Slot::Buffer(kind), is_typed);
            }
        }
    }

    fn start(&mut self, uri: &Url, slot: Slot, urgent: bool) {
        let id = self.next();
        let Some(document) = self.documents.get_mut(uri) else {
            return;
        };
        let (kind, source) = match slot {
            Slot::Buffer(kind) => (kind, Source::Buffer),
            Slot::Disk => (Kind::Lint, Source::Disk),
        };
        let text = document.text.clone();
        let path = document.path.clone();
        let of = uri.clone();
        let digest = move |ended: Ended| {
            let names = rasp_write::names_of(&path);
            Event::Analyzed {
                uri: of,
                slot,
                run: id,
                analysis: Box::new(Analysis::read(kind, &ended, &text, &names)),
            }
        };
        let run = Run {
            id,
            edits: Vec::new(),
            cancel: self
                .pool
                .analyze(kind, &document.job(source), urgent, digest),
        };
        if slot == Slot::Disk {
            document.tried_disk = Some(document.generation);
        }
        drop(document.runs.insert(slot, run));
    }

    fn finish(&mut self, event: Event) {
        match event {
            Event::Analyzed {
                uri,
                slot,
                run,
                analysis,
            } => self.analyzed(&uri, slot, run, *analysis),
            Event::Answered(id, ended) => {
                if let Some((id, ask)) = self.asks.remove(&id.to_string()) {
                    let answer = self.complete(ask, ended);
                    self.respond(id, answer);
                }
            }
        }
    }

    fn analyzed(&mut self, uri: &Url, slot: Slot, run: u64, mut analysis: Analysis) {
        let Some(document) = self.documents.get_mut(uri) else {
            return;
        };
        if document
            .runs
            .get(&slot)
            .is_none_or(|current| current.id != run)
        {
            return;
        }
        let Some(run) = document.runs.remove(&slot) else {
            return;
        };
        if analysis.state == State::Missing && document.path.is_file() {
            document.refresh();
        }
        if analysis.state == State::Unsaved && document.is_as_saved() {
            analysis = Analysis::broken(
                "rasp could not lint this file: the file on disk is not the text in the editor",
            );
        }
        for edit in &run.edits {
            analysis.follow(edit);
        }
        let notes = std::mem::take(&mut analysis.notes);
        let is_unsaved = analysis.state == State::Unsaved;
        let (method, typ) = if analysis.state == State::Done {
            ("window/showMessage", MessageType::WARNING)
        } else {
            ("window/logMessage", MessageType::INFO)
        };
        if !is_unsaved {
            drop(document.results.insert(slot, analysis));
        }
        if document.is_settled() && slot != Slot::Disk {
            document.cost = document.started.elapsed();
        }
        for note in notes {
            if self.said.insert(note.clone()) {
                self.tell(
                    method,
                    ShowMessageParams {
                        typ,
                        message: format!("rasp: {note}"),
                    },
                );
            }
        }
        if !is_unsaved {
            self.publish(uri);
        }
        self.settle(uri);
    }

    fn publish(&self, uri: &Url) {
        let Some(document) = self
            .documents
            .get(uri)
            .filter(|document| document.is_settled())
        else {
            return;
        };
        let mut diagnostics: Vec<lsp_types::Diagnostic> = Vec::new();
        for (_, found) in document.found() {
            diagnostics.push(found.diagnostic(&document.text, self.shape.encoding));
        }
        diagnostics.sort_by_key(|item| (item.range.start, item.range.end));
        self.tell(
            "textDocument/publishDiagnostics",
            PublishDiagnosticsParams::new(uri.clone(), diagnostics, Some(document.version)),
        );
    }

    fn settle(&mut self, uri: &Url) {
        let Some(document) = self.documents.get_mut(uri) else {
            return;
        };
        if !document.is_settled() {
            return;
        }
        let waiting = std::mem::take(&mut document.waiting);
        if document.wants_disk_run() {
            self.start(uri, Slot::Disk, false);
        }
        for (id, params) in waiting {
            let answer = self.actions(id.clone(), params);
            self.respond(id, answer);
        }
    }

    fn actions(&mut self, id: RequestId, params: Wish) -> Answer {
        let uri = params.text_document.uri.clone();
        let Some(document) = self.documents.get_mut(&uri) else {
            return Ok(Some(Value::Null));
        };
        if !document.is_settled() {
            document.waiting.push((id, params));
            return Ok(None);
        }
        let actions = actions::offered(document, &params, self.shape);
        let needs_edit = !self.resolves
            && actions
                .iter()
                .any(|action| action.kind.as_ref() == Some(&FIX_ALL));
        if needs_edit {
            let job = actions::fix_all(document);
            let generation = document.generation;
            self.ask(
                id,
                uri,
                generation,
                Asked::Actions(actions),
                |pool, digest| pool.analyze(Kind::Lint, &job, true, digest),
            );
            return Ok(None);
        }
        answer(
            actions
                .into_iter()
                .map(CodeActionOrCommand::CodeAction)
                .collect::<Vec<_>>(),
        )
    }

    fn ask(
        &mut self,
        id: RequestId,
        uri: Url,
        generation: u64,
        asked: Asked,
        start: impl FnOnce(&Pool<Event>, Digest) -> Cancel,
    ) {
        let asked_by = id.clone();
        let digest = Box::new(move |ended| Event::Answered(asked_by, ended));
        let cancel = start(&self.pool, digest);
        let ask = Ask {
            asked,
            uri,
            generation,
            cancel,
        };
        drop(self.asks.insert(id.to_string(), (id, ask)));
    }

    fn resolve(&mut self, id: RequestId, action: CodeAction) -> Answer {
        let Some(data) = action.data.clone() else {
            return answer(action);
        };
        let target: Target = read(data)?;
        let document = self
            .documents
            .get(&target.uri)
            .filter(|document| document.generation == target.generation)
            .ok_or_else(Refusal::changed)?;
        let job = actions::fix_all(document);
        self.ask(
            id,
            target.uri,
            target.generation,
            Asked::Resolve(Box::new(action)),
            |pool, digest| pool.analyze(Kind::Lint, &job, true, digest),
        );
        Ok(None)
    }

    fn format(&mut self, id: RequestId, uri: &Url, range: Option<lsp_types::Range>) -> Answer {
        let document = self
            .documents
            .get(uri)
            .ok_or_else(|| Refusal::new(ErrorCode::InvalidParams, format!("{uri} is not open")))?;
        if document.is_lost {
            return Err(Refusal::changed());
        }
        if crate::engine::skip_by_name(&document.path.to_string_lossy().replace('\\', "/")) {
            return Ok(Some(Value::Array(Vec::new())));
        }
        let mut args = vec![
            OsString::from("--stdin-filepath"),
            document.path.clone().into_os_string(),
        ];
        if let Some(range) = range {
            let span = document.text.span(range, self.shape.encoding);
            let is_python = crate::python::is_python(&document.path);
            let breaks = if is_python {
                Breaks::Returns
            } else {
                Breaks::Newlines
            };
            let last = if span.end > span.start {
                span.end - 1
            } else {
                span.end
            };
            args.push(document.text.whole_lines(span.start, last, breaks).into());
        }
        let folder = document.folder.clone();
        let text = document.text.body().to_owned();
        let generation = document.generation;
        self.ask(
            id,
            uri.clone(),
            generation,
            Asked::Format,
            |pool, digest| pool.format(folder, args, text, digest),
        );
        Ok(None)
    }

    fn complete(&self, ask: Ask, ended: Ended) -> Answer {
        let document = self
            .documents
            .get(&ask.uri)
            .filter(|document| document.generation == ask.generation)
            .ok_or_else(Refusal::changed)?;
        match ask.asked {
            Asked::Format => answer(self.formatted(document, ended)?),
            Asked::Resolve(mut action) => {
                let edits = self.fixed(document, &ended)?;
                action.edit = Some(self.shape.change(document, edits));
                answer(action)
            }
            Asked::Actions(mut actions) => {
                let edit = self
                    .fixed(document, &ended)
                    .map(|edits| self.shape.change(document, edits));
                match edit {
                    Ok(edit) => {
                        for action in &mut actions {
                            if action.kind.as_ref() == Some(&FIX_ALL) {
                                action.edit = Some(edit.clone());
                                action.data = None;
                            }
                        }
                    }
                    Err(_) => actions.retain(|action| action.kind.as_ref() != Some(&FIX_ALL)),
                }
                answer(
                    actions
                        .into_iter()
                        .map(CodeActionOrCommand::CodeAction)
                        .collect::<Vec<_>>(),
                )
            }
        }
    }

    fn formatted(&self, document: &Document, ended: Ended) -> Result<Vec<TextEdit>, Refusal> {
        let refused = |message: String| Refusal {
            code: REFUSED,
            message,
        };
        let output = match ended {
            Ended::Finished(output) => output,
            Ended::Cancelled => return Err(Refusal::changed()),
            Ended::TimedOut => return Err(refused("formatting took too long".to_owned())),
            Ended::Failed(reason) => return Err(refused(reason)),
        };
        if output.code != Some(0) {
            let reason = output.stderr.trim();
            return Err(refused(if reason.is_empty() {
                "rasp fmt left this file alone".to_owned()
            } else {
                reason.to_owned()
            }));
        }
        let updated = String::from_utf8(output.stdout)
            .map_err(|_| refused("the formatted text is not valid UTF-8".to_owned()))?;
        Ok(document.text.edits_to(&updated, self.shape.encoding))
    }

    fn fixed(&self, document: &Document, ended: &Ended) -> Result<Vec<TextEdit>, Refusal> {
        let refused = |message: &str| Refusal {
            code: REFUSED,
            message: format!("rasp could not fix this file: {message}"),
        };
        let Ended::Finished(output) = ended else {
            return Err(refused("the run did not finish"));
        };
        let Some((_, trailer)) = analysis::trailer(output) else {
            return Err(refused(output.stderr.trim()));
        };
        if let Some(reason) = trailer.refused {
            return Err(refused(if reason.is_empty() {
                output.stderr.trim()
            } else {
                &reason
            }));
        }
        let updated = trailer
            .text
            .ok_or_else(|| refused("it is not a file rasp checks"))?;
        Ok(document.text.edits_to(&updated, self.shape.encoding))
    }
}
