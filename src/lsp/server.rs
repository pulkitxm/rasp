use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{Context as _, Result};
use crossbeam_channel::{Sender, after, never, select, unbounded};
use lsp_server::{ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    CancelParams, CodeAction, CodeActionOptions, CodeActionOrCommand, CodeActionProviderCapability,
    DidChangeWatchedFilesParams, DidChangeWatchedFilesRegistrationOptions,
    DidChangeWorkspaceFoldersParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DidSaveTextDocumentParams, DocumentFormattingParams, DocumentRangeFormattingParams,
    FileSystemWatcher, GlobPattern, InitializeResult, MessageType, NumberOrString, OneOf,
    Registration, RegistrationParams, SaveOptions, ServerCapabilities, ServerInfo,
    ShowMessageParams, TextDocumentContentChangeEvent, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions, Url,
    WorkspaceFoldersServerCapabilities, WorkspaceServerCapabilities,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::actions::{self, FIX_ALL, FIX_SPELLING, Shape, Target, Wish};
use super::analysis::{Analysis, Found};
use super::document::{Document, Run, Slot};
use super::pool::{Cancel, Ended, Pool};
use super::replies::{self, Refusal, Reply};
use super::text::{Breaks, Encoding, Text};
use super::wire;
use super::worker::{Kind, Source, State};
use crate::diagnostic::Fix;
use crate::tools::{self, Linter, may_choose_sql_dialect};

const CONFIG_FILES: &[&str] = &[
    "**/{rasp.toml,.rasp.toml,.raspignore,.ignore,.gitignore,.editorconfig}",
    "**/{pyproject.toml,ruff.toml,.ruff.toml,setup.cfg,setup.py,tox.ini,requirements.txt,Pipfile}",
    "**/{.oxlintrc.json,.oxlintrc.jsonc,oxlint.config.*,.eslintignore,.eslintrc,.eslintrc.*,tsconfig*.json,jsconfig*.json}",
    "**/{package.json,turbo.json,turbo.jsonc,pnpm-workspace.yaml,.npmrc}",
    "**/{.prettierrc,.prettierrc.*,prettier.config.*,.prettierignore,biome.json,biome.jsonc,.oxfmtrc.json,.oxfmtrc.jsonc}",
    "**/{typos.toml,_typos.toml,.typos.toml,lychee.toml,.lycheeignore}",
    "**/{Cargo.toml,Cargo.lock,clippy.toml,.clippy.toml,rustfmt.toml,.rustfmt.toml,rust-toolchain,rust-toolchain.toml}",
    "**/.cargo/{config,config.toml}",
    "**/{go.mod,go.sum,go.work,go.work.sum}",
    "**/{.sqlfluff,.sqlfluffignore,.sqruff,.sqruffignore,dbt_project.yml}",
    "**/{.shellcheckrc,shellcheckrc,.hadolint.yaml,.hadolint.yml,hadolint.yaml,hadolint.yml}",
    "**/{.swiftlint.yml,.swiftlint.yaml,.swift-format,.swift-format-ignore,.swiftformat}",
    "**/{.rubocop*,.standard.yml,.standard_todo.yml,Gemfile,Gemfile.lock,gems.rb,gems.locked,*.gemspec,.ruby-version,.tool-versions,mise.toml,.mise.toml}",
    "**/.config/rubocop/config.yml",
    "**/{.clang-tidy,_clang-tidy,.clang-format,_clang-format,.clang-format-ignore,.clangd,compile_commands.json,compile_flags.txt,CMakeLists.txt}",
    "**/{analysis_options.yaml,pubspec.yaml,pubspec.lock,buf.yaml,buf.yml,buf.*.yaml,buf.work,buf.lock,buf.mod,.tflint.hcl,.tflint.json,.terraform.lock.hcl}",
    "**/{actionlint.yaml,actionlint.yml,action.yml,action.yaml}",
    "**/{composer.json,mago.*,pom.xml,build.gradle,build.gradle.kts,settings.gradle,settings.gradle.kts}",
    "**/{*checkstyle*.xml,google_checks.xml,sun_checks.xml,*pmd*.xml,*ruleset*.xml,*suppressions*.xml}",
    "**/.dart_tool/package_config.json",
];

const SIGNS_OF_SQL: &[&str] = &[
    "**/{migration_lock.toml,snapshot.json,sqlc.yaml,sqlc.yml,sqlc.json,profiles.yml,flyway.conf,flyway.toml,liquibase.properties,alembic.ini,pep8.ini}",
    "**/{*.prisma,*.control,drizzle*.config.*,application*.properties,application*.yml,application*.yaml,requirements*}",
    "**/{manage.py,base.py,common.py,production.py,Makefile,GNUmakefile,makefile}",
    "**/{*settings*.py,*settings*/**/*.py}",
    "**/config/database*.yml*",
    "**/meta/_journal.json",
    "**/supabase/config.toml",
];

#[derive(Debug)]
enum Event {
    Analyzed {
        uri: Url,
        slot: Slot,
        run: u64,
        analysis: Box<Analysis>,
    },
    Answered(u64, Result<Reply, Refusal>),
}

#[derive(Debug)]
enum Asked {
    Format,
    FormatRange,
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

#[derive(Debug, Serialize)]
struct Published<'d> {
    uri: &'d str,
    diagnostics: Vec<lsp_types::Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<i32>,
}

type Digest = Box<dyn FnOnce(Ended) -> Event + Send>;
type Reader = fn(Ended, &Text, Encoding) -> Result<Reply, Refusal>;
type Answer = Result<Option<Value>, Refusal>;

#[derive(Debug)]
struct Server {
    out: Sender<Message>,
    pool: Pool<Event>,
    shape: Shape,
    resolves: bool,
    watches: bool,
    folders: Vec<PathBuf>,
    documents: BTreeMap<Url, Document>,
    asks: BTreeMap<u64, (RequestId, Ask)>,
    count: u64,
    said: BTreeSet<String>,
    is_down: bool,
}

pub(super) fn serve() -> Result<ExitCode> {
    let (connection, wires) = wire::connect()?;
    let Ok((id, params)) = connection.initialize_start() else {
        return Ok(ExitCode::FAILURE);
    };
    let encoding = Encoding::negotiate(&names(&params, "/capabilities/general/positionEncodings"));
    let client = params.pointer("/clientInfo/name").and_then(Value::as_str);
    let result = InitializeResult {
        capabilities: offered(encoding, client),
        server_info: Some(ServerInfo {
            name: "rasp".to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }),
    };
    drop(connection.sender.send(Response::new_ok(id, result).into()));
    let (done, finished) = unbounded();
    let mut server = Server {
        out: connection.sender.clone(),
        pool: Pool::new(done)?,
        shape: Shape {
            encoding,
            versioned: says(
                &params,
                "/capabilities/workspace/workspaceEdit/documentChanges",
            ),
            adds_last_line: client == Some("Neovim"),
        },
        resolves: says(&params, "/capabilities/textDocument/codeAction/dataSupport")
            && names(
                &params,
                "/capabilities/textDocument/codeAction/resolveSupport/properties",
            )
            .contains(&"edit"),
        watches: says(
            &params,
            "/capabilities/workspace/didChangeWatchedFiles/dynamicRegistration",
        ),
        folders: folders(&params),
        documents: BTreeMap::new(),
        asks: BTreeMap::new(),
        count: 0,
        said: BTreeSet::new(),
        is_down: false,
    };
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

fn offered(encoding: Encoding, client: Option<&str>) -> ServerCapabilities {
    let miscounts_returns = client == Some("helix");
    ServerCapabilities {
        position_encoding: Some(encoding.kind()),
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(if miscounts_returns {
                    TextDocumentSyncKind::FULL
                } else {
                    TextDocumentSyncKind::INCREMENTAL
                }),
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

fn says(params: &Value, pointer: &str) -> bool {
    params
        .pointer(pointer)
        .and_then(Value::as_bool)
        .unwrap_or_default()
}

fn names<'v>(params: &'v Value, pointer: &str) -> Vec<&'v str> {
    params
        .pointer(pointer)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn folders(params: &Value) -> Vec<PathBuf> {
    let folder = |uri: &Value| file_path(&Url::parse(uri.as_str()?).ok()?);
    let named: Vec<PathBuf> = params
        .get("workspaceFolders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|named| folder(named.get("uri")?))
        .collect();
    if !named.is_empty() {
        return named;
    }
    params.get("rootUri").and_then(folder).into_iter().collect()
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
        let mut globs = globset::GlobSetBuilder::new();
        for glob in CONFIG_FILES {
            let glob = globset::GlobBuilder::new(glob)
                .literal_separator(true)
                .build();
            _ = globs.add(glob.ok()?);
        }
        globs.build().ok()
    });
    globs.as_ref().is_some_and(|globs| globs.is_match(path))
}

fn watched_files() -> impl Iterator<Item = &'static str> {
    let of_sql = if cfg!(feature = "sql") {
        SIGNS_OF_SQL
    } else {
        &[]
    };
    CONFIG_FILES.iter().chain(of_sql).copied()
}

fn is_settings(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
        matches!(
            ext,
            "toml" | "json" | "jsonc" | "json5" | "yaml" | "yml" | "cfg" | "ini"
        )
    })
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
        let watchers = watched_files()
            .map(|glob| FileSystemWatcher {
                glob_pattern: GlobPattern::String(glob.to_owned()),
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
            "initialized" if self.watches => self
                .watch()
                .map_err(|error| Refusal::new(ErrorCode::InternalError, error.to_string()))?,
            "textDocument/didOpen" => {
                let name = params.pointer("/textDocument/uri").and_then(Value::as_str);
                let name = name.unwrap_or_default().to_owned();
                self.open(read(params)?, name);
            }
            "textDocument/didChange" => {
                let changed = params.get("textDocument").cloned();
                match read(params) {
                    Ok(params) => self.change(params),
                    Err(refusal) => {
                        let changed = changed.and_then(|it| serde_json::from_value(it).ok());
                        if let Some(Changed { uri, version }) = changed {
                            self.lose(&uri, version);
                        }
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
            "shutdown"
            | "textDocument/formatting"
            | "textDocument/rangeFormatting"
            | "textDocument/codeAction"
            | "codeAction/resolve" => {
                return Err(Refusal::new(
                    ErrorCode::InvalidRequest,
                    format!(
                        "rasp cannot answer {method}: its id is not a string or a 32-bit number"
                    ),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn open(&mut self, params: DidOpenTextDocumentParams, name: String) {
        let item = params.text_document;
        self.give_up(&item.uri);
        let generation = self.next();
        let on_disk = file_path(&item.uri).filter(|path| path.file_name().is_some());
        let is_file = on_disk.is_some();
        let path = on_disk.unwrap_or_else(|| {
            let folder = self.folders.first().cloned();
            folder
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default()
                .join(format!("untitled.{}", stand_in(&item.language_id)))
        });
        let document = Document {
            is_inside: self.is_inside(&path),
            folder: self.folder_of(&path),
            path,
            is_file,
            is_lost: false,
            doubted: None,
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
            name,
        };
        let replaced = self.documents.insert(item.uri, document);
        for (id, _) in replaced.into_iter().flat_map(|old| old.waiting) {
            self.respond(id, Err(Refusal::changed()));
        }
    }

    fn is_inside(&self, path: &Path) -> bool {
        self.folders.iter().any(|folder| path.starts_with(folder))
    }

    fn folder_of(&self, path: &Path) -> PathBuf {
        self.folders
            .iter()
            .filter(|folder| path.starts_with(folder))
            .max_by_key(|folder| folder.components().count())
            .cloned()
            .or_else(|| {
                let above = path.ancestors().skip(1).find(|folder| folder.is_dir());
                above.map(Path::to_path_buf)
            })
            .unwrap_or_default()
    }

    fn change(&mut self, mut params: Changes) {
        let generation = self.next();
        let encoding = self.shape.encoding;
        let Some(document) = self.documents.get_mut(&params.text_document.uri) else {
            return;
        };
        let whole = params
            .content_changes
            .iter()
            .rposition(|change| change.range.is_none());
        drop(params.content_changes.drain(..whole.unwrap_or_default()));
        let was_lost = document.is_lost;
        if was_lost {
            if whole.is_none() {
                return;
            }
            document.is_lost = false;
            document.results.clear();
        }
        let edits: Option<Vec<Fix>> = params
            .content_changes
            .into_iter()
            .map(|change| document.text.apply(change, encoding))
            .collect();
        let Some(edits) = edits else {
            self.lose(&params.text_document.uri, params.text_document.version);
            return;
        };
        let version = params.text_document.version.unwrap_or(document.version);
        document.changed(version, &edits, generation);
        let was_untitled = was_lost && !document.is_file;
        let uri = &params.text_document.uri;
        self.give_up(uri);
        if was_untitled {
            self.publish(uri);
        }
    }

    fn give_up(&mut self, uri: &Url) {
        let late: Vec<RequestId> = self
            .asks
            .extract_if(.., |_, (_, ask)| ask.uri == *uri)
            .map(|(_, (id, _))| id)
            .collect();
        for id in late {
            self.respond(id, Err(Refusal::changed()));
        }
    }

    fn lose(&mut self, uri: &Url, version: Option<i32>) {
        let generation = self.next();
        if let Some(document) = self.documents.get_mut(uri) {
            document.version = version.unwrap_or(document.version);
            document.lose(generation);
            self.give_up(uri);
            self.publish(uri);
            self.settle(uri);
        }
    }

    fn moved(&mut self, params: &DidChangeWatchedFilesParams) {
        let changed: Vec<PathBuf> = params
            .changes
            .iter()
            .filter_map(|change| file_path(&change.uri))
            .filter(|path| !self.is_skipped(path))
            .collect();
        if changed.iter().any(|path| is_config(path)) {
            self.refresh();
        } else if changed.iter().any(|path| may_choose_sql_dialect(path)) {
            self.refresh_sql();
        }
    }

    fn is_skipped(&self, path: &Path) -> bool {
        if path.ends_with("compile_commands.json") {
            return false;
        }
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
        } else if let Some(path) = file_path(uri) {
            if may_choose_sql_dialect(&path) {
                self.refresh_sql();
            }
            if is_settings(&path) {
                for document in self.documents.values_mut() {
                    document.look_again();
                }
            }
        }
        let folder = file_path(uri).map(|path| self.folder_of(&path));
        if let Some(document) = self.documents.get_mut(uri) {
            document.folder = folder.unwrap_or_else(|| document.folder.clone());
            document.saved();
            if !is_config {
                self.settle(uri);
            }
        }
    }

    fn close(&mut self, params: &DidCloseTextDocumentParams) {
        let uri = &params.text_document.uri;
        self.give_up(uri);
        if let Some(document) = self.documents.remove(uri) {
            for (id, _) in document.waiting {
                self.respond(id, Ok(Some(Value::Null)));
            }
            self.tell(
                "textDocument/publishDiagnostics",
                Published {
                    uri: &document.name,
                    diagnostics: Vec::new(),
                    version: None,
                },
            );
        }
    }

    fn refresh(&mut self) {
        for document in self.documents.values_mut() {
            document.refresh();
        }
    }

    fn refresh_sql(&mut self) {
        for document in self.documents.values_mut() {
            if tools::linter(&document.path) == Some(Linter::Sqruff) {
                document.refresh();
            }
        }
    }

    fn refold(&mut self, params: DidChangeWorkspaceFoldersParams) {
        let paths = |folders: Vec<lsp_types::WorkspaceFolder>| -> Vec<PathBuf> {
            folders
                .into_iter()
                .filter_map(|folder| file_path(&folder.uri))
                .collect()
        };
        let is_inside = |folders: &[PathBuf], document: &Document| {
            folders
                .iter()
                .any(|folder| document.path.starts_with(folder))
        };
        let removed = paths(params.event.removed);
        self.folders.retain(|folder| !removed.contains(folder));
        self.folders.extend(paths(params.event.added));
        let moved: Vec<(Url, PathBuf)> = self
            .documents
            .iter()
            .map(|(uri, document)| (uri.clone(), self.folder_of(&document.path)))
            .filter(|(uri, folder)| {
                self.documents.get(uri).is_some_and(|document| {
                    document.folder != *folder
                        || document.is_inside != is_inside(&self.folders, document)
                })
            })
            .collect();
        for (uri, folder) in moved {
            if let Some(document) = self.documents.get_mut(&uri) {
                document.is_inside = is_inside(&self.folders, document);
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
        let mut found = self
            .asks
            .extract_if(.., |_, (asked, _)| *asked == id)
            .count();
        for document in self.documents.values_mut() {
            found += document
                .waiting
                .extract_if(.., |(waiting, _)| *waiting == id)
                .count();
        }
        for _ in 0..found {
            self.respond(
                id.clone(),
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
            Event::Answered(ticket, reply) => {
                if let Some((id, ask)) = self.asks.remove(&ticket) {
                    let answer = self.complete(ask, reply);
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
        if slot == Slot::Buffer(Kind::Lint) && analysis.state != State::External {
            drop(document.results.remove(&Slot::Disk));
            drop(document.runs.remove(&Slot::Disk));
        }
        let was_doubtful = slot == Slot::Disk && document.doubted.take().is_some();
        let is_first = !document.results.contains_key(&slot);
        if !is_unsaved {
            drop(document.results.insert(slot, analysis));
        } else if was_doubtful || is_first {
            document.put_off();
        }
        if document.is_settled() && slot != Slot::Disk {
            document.cost = document.started.elapsed();
        }
        let (expected, notes) = notes
            .into_iter()
            .partition(|note| note.contains(crate::skipped::NO_LINTER));
        self.say("window/logMessage", MessageType::INFO, expected);
        self.say(method, typ, notes);
        if was_doubtful || is_first || !is_unsaved {
            self.publish(uri);
        }
        self.settle(uri);
    }

    fn say(&mut self, method: &str, typ: MessageType, notes: Vec<String>) {
        for note in notes {
            let message = format!("rasp: {note}");
            if self.said.insert(note) {
                self.tell(method, ShowMessageParams { typ, message });
            }
        }
    }

    fn publish(&self, uri: &Url) {
        let Some(document) = self
            .documents
            .get(uri)
            .filter(|document| document.is_settled())
        else {
            return;
        };
        let mut found: Vec<&Found> = document.found().map(|(_, found)| found).collect();
        found.sort_by_key(|found| found.span.start);
        let mut diagnostics: Vec<lsp_types::Diagnostic> = found
            .into_iter()
            .map(|found| found.diagnostic(&document.text, self.shape.encoding))
            .collect();
        diagnostics.sort_by_key(|item| (item.range.start, item.range.end));
        self.tell(
            "textDocument/publishDiagnostics",
            Published {
                uri: &document.name,
                diagnostics,
                version: Some(document.version),
            },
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
            let now = (document.generation, document.text.clone());
            self.ask(id, uri, now, Asked::Actions(actions), |pool, digest| {
                pool.analyze(Kind::Lint, &job, true, digest)
            });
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
        (generation, text): (u64, Text),
        asked: Asked,
        start: impl FnOnce(&Pool<Event>, Digest) -> Cancel,
    ) {
        let ticket = self.next();
        let read: Reader = match asked {
            Asked::Format => replies::formatted_whole,
            Asked::FormatRange => replies::formatted,
            Asked::Resolve(_) | Asked::Actions(_) => {
                |ended, text, encoding| replies::fixed(&ended, text, encoding)
            }
        };
        let encoding = self.shape.encoding;
        let digest = Box::new(move |ended| Event::Answered(ticket, read(ended, &text, encoding)));
        let cancel = start(&self.pool, digest);
        let ask = Ask {
            asked,
            uri,
            generation,
            cancel,
        };
        drop(self.asks.insert(ticket, (id, ask)));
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
        let now = (document.generation, document.text.clone());
        self.ask(
            id,
            target.uri,
            now,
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
        let name = document.path.to_string_lossy().replace('\\', "/");
        let file = name.rsplit('/').next().unwrap_or(&name);
        let is_python = crate::cli::formats_as_python(&document.path);
        let kind = crate::fmt::Kind::of_text(file, document.text.whole());
        let is_slow =
            tools::needs_toolchain(file) || matches!(kind, Some(crate::fmt::Kind::External(_)));
        let has_formatter = is_python || is_slow || kind.is_some();
        if !has_formatter {
            return Ok(Some(Value::Array(Vec::new())));
        }
        if crate::fmt::skips_the_name(&name) {
            let shown = document.path.display();
            let note =
                format!("{shown} is not formatted, because runs on the whole project skip it");
            self.say("window/logMessage", MessageType::INFO, vec![note]);
            return Ok(Some(Value::Array(Vec::new())));
        }
        let range = range.map(|range| {
            let span = document.text.span(range, self.shape.encoding);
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
            OsString::from(document.text.whole_lines(span.start, last, breaks))
        });
        let mut job = document.job(Source::Buffer);
        if range.is_none() {
            document.text.whole().clone_into(&mut job.text);
        }
        let now = (document.generation, document.text.clone());
        let asked = if range.is_some() {
            Asked::FormatRange
        } else {
            Asked::Format
        };
        self.ask(id, uri.clone(), now, asked, |pool, digest| {
            pool.format(job, range, is_slow, digest)
        });
        Ok(None)
    }

    fn complete(&mut self, ask: Ask, reply: Result<Reply, Refusal>) -> Answer {
        let document = self
            .documents
            .get(&ask.uri)
            .filter(|document| document.generation == ask.generation)
            .ok_or_else(Refusal::changed)?;
        match ask.asked {
            Asked::Format | Asked::FormatRange => {
                let reply = reply?;
                let edits = self.shape.ended(document, reply.edits);
                let name = document.path.file_name().unwrap_or_default();
                let name = name.to_string_lossy();
                let (own, others): (Vec<String>, Vec<String>) = reply
                    .notes
                    .into_iter()
                    .partition(|note| note.contains(name.as_ref()));
                for note in &own {
                    _ = self.said.remove(note);
                }
                self.say("window/showMessage", MessageType::WARNING, own);
                self.say("window/logMessage", MessageType::WARNING, others);
                self.say("window/logMessage", MessageType::INFO, reply.asides);
                answer(edits)
            }
            Asked::Resolve(mut action) => {
                action.edit = Some(self.shape.change(document, reply?.edits));
                answer(action)
            }
            Asked::Actions(mut actions) => {
                match reply.map(|reply| self.shape.change(document, reply.edits)) {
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
}

#[cfg(test)]
mod tests {
    use super::is_config;

    #[test]
    fn every_name_of_the_config_is_watched() {
        for name in crate::config::FILE_NAMES {
            assert!(is_config(&std::path::Path::new("/p").join(name)), "{name}");
        }
        for name in [".eslintignore", ".sqruffignore", ".sqlfluffignore"] {
            assert!(is_config(&std::path::Path::new("/p").join(name)), "{name}");
        }
        assert!(!is_config(std::path::Path::new("/p/main.py")));
    }

    #[test]
    fn every_sign_of_an_sql_dialect_is_watched() {
        let names = "\
            .sqlfluff .sqruff Cargo.toml GNUmakefile Gemfile Makefile Pipfile alembic.ini \
            application-dev.yml application.properties app/settings.py app/settings/dev.py \
            base.py build.gradle common.py composer.json config/database.yml dbt_project.yml \
            drizzle.config.ts flyway.conf flyway.toml go.mod liquibase.properties makefile \
            manage.py meta/_journal.json migration_lock.toml package.json pep8.ini pom.xml \
            prisma/schema.prisma production.py profiles.yml pyproject.toml rasp.toml \
            requirements-dev.txt requirements.txt setup.cfg setup.py shop.control snapshot.json \
            sqlc.json sqlc.yaml sqlc.yml supabase/config.toml tox.ini";
        let globs: Vec<String> = super::watched_files().map(str::to_owned).collect();
        let globs = crate::config::globset(&globs).unwrap();
        for name in names.split_whitespace() {
            let path = std::path::Path::new("/p").join(name);
            assert!(
                crate::tools::may_choose_sql_dialect(&path),
                "{name} says nothing about SQL"
            );
            assert!(globs.is_match(&path), "{name} is not watched");
        }
    }

    #[test]
    fn source_files_with_the_name_of_a_config_are_no_configs() {
        for name in ["buf.c", "buf.go", "x/pmdish/res/a.xml", "oxlint.toml.md"] {
            assert!(!is_config(&std::path::Path::new("/p").join(name)), "{name}");
        }
    }

    #[test]
    fn every_config_that_watch_follows_is_watched() {
        let names = "\
            .cargo/config.toml .clang-tidy .config/rubocop/config.yml .editorconfig \
            .eslintrc .eslintrc.json .hadolint.yaml .npmrc .oxlintrc.json .rubocop.yml \
            .rubocop_todo.yml .ruby-version .ruff.toml .shellcheckrc .standard.yml \
            .swift-format .swift-format-ignore .swiftlint.yaml .swiftlint.yml \
            .terraform.lock.hcl .tflint.hcl .tool-versions CMakeLists.txt Cargo.lock \
            Cargo.toml Gemfile Gemfile.lock a.gemspec action.yml actionlint.yaml \
            analysis_options.yaml buf.gen.yaml buf.yaml build.gradle build.gradle.kts \
            clippy.toml compile_commands.json compile_flags.txt composer.json \
            config/my_checkstyle.xml gems.rb go.mod go.sum go.work lychee.toml mago.toml \
            mise.toml oxlint.config.ts package.json pmd-ruleset.xml pnpm-workspace.yaml \
            pom.xml pubspec.lock pubspec.yaml pyproject.toml rasp.toml ruff.toml \
            rust-toolchain rust-toolchain.toml settings.gradle setup.cfg shellcheckrc \
            tsconfig.base.json tsconfig.json turbo.json";
        for name in names.split_whitespace() {
            let path = std::path::Path::new("/p").join(name);
            assert!(
                crate::watch::depends::is_config(&path),
                "{name} decides nothing"
            );
            assert!(is_config(&path), "{name} is not watched");
        }
    }
}
