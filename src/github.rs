use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::diagnostic::{Diagnostic, Severity};
use crate::style::plural;

const BATCH: usize = 50;
const MAX_ANNOTATIONS: usize = 1000;
const MAX_SUMMARY: usize = 60_000;
const WORKFLOW_COMMAND_LIMIT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repo {
    api: String,
    token: String,
    repository: String,
    head_sha: String,
    workspace: Option<PathBuf>,
}

impl Repo {
    pub(crate) fn from_env() -> Option<Self> {
        let var = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        let token = var("RASP_GITHUB_TOKEN").or_else(|| var("GITHUB_TOKEN"))?;
        let repository = var("GITHUB_REPOSITORY")?;
        let head_sha = event_head_sha().or_else(|| var("GITHUB_SHA"))?;
        let api = var("GITHUB_API_URL").unwrap_or_else(|| "https://api.github.com".to_owned());
        Some(Self {
            api: api.trim_end_matches('/').to_owned(),
            token,
            repository,
            head_sha,
            workspace: var("GITHUB_WORKSPACE").map(PathBuf::from),
        })
    }

    pub(crate) fn of(api: &str, token: &str, repository: &str, head_sha: &str) -> Self {
        Self {
            api: api.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
            repository: repository.to_owned(),
            head_sha: head_sha.to_owned(),
            workspace: None,
        }
    }

    pub(crate) fn api(&self) -> &str {
        &self.api
    }

    pub(crate) fn repository(&self) -> &str {
        &self.repository
    }

    pub(crate) fn head_sha(&self) -> &str {
        &self.head_sha
    }

    pub(crate) fn workspace(&self) -> Option<&Path> {
        self.workspace.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PullRequest {
    pub(crate) number: u64,
    pub(crate) fork: bool,
}

impl PullRequest {
    pub(crate) fn from_env() -> Option<Self> {
        let path = std::env::var_os("GITHUB_EVENT_PATH")?;
        let event: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        Self::read(event.get("pull_request")?)
    }

    fn read(pull: &Value) -> Option<Self> {
        let name = |pointer: &str| pull.pointer(pointer).and_then(Value::as_str);
        let head = name("/head/repo/full_name");
        Some(Self {
            number: pull.get("number")?.as_u64()?,
            fork: head.is_none() || head != name("/base/repo/full_name"),
        })
    }
}

#[derive(Debug)]
pub(crate) struct HttpStatus(pub(crate) u16);

impl std::fmt::Display for HttpStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "HTTP {}", self.0)
    }
}

impl std::error::Error for HttpStatus {}

fn event_head_sha() -> Option<String> {
    let path = std::env::var_os("GITHUB_EVENT_PATH")?;
    let event: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    event
        .pointer("/pull_request/head/sha")?
        .as_str()
        .map(str::to_owned)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Annotation {
    path: String,
    start_line: usize,
    end_line: usize,
    columns: Option<(usize, usize)>,
    level: &'static str,
    title: String,
    message: String,
}

impl Annotation {
    pub(crate) fn new(path: String, diagnostic: &Diagnostic) -> Option<Self> {
        let level = match diagnostic.severity {
            Severity::Error => "failure",
            Severity::Warn => "warning",
            Severity::Off => return None,
        };
        let start_line = diagnostic.line.max(1);
        let end_line = diagnostic.end_line.max(start_line);
        let columns = (end_line == start_line && diagnostic.column > 0).then(|| {
            (
                diagnostic.column,
                diagnostic.end_column.max(diagnostic.column),
            )
        });
        Some(Self {
            path,
            start_line,
            end_line,
            columns,
            level,
            title: format!("rasp {}", diagnostic.rule),
            message: diagnostic.message.to_string(),
        })
    }

    fn json(&self) -> Value {
        let mut fields = serde_json::Map::new();
        for (key, value) in [
            ("path", json!(self.path)),
            ("start_line", json!(self.start_line)),
            ("end_line", json!(self.end_line)),
            ("annotation_level", json!(self.level)),
            ("title", json!(self.title)),
            ("message", json!(self.message)),
        ] {
            drop(fields.insert(key.to_owned(), value));
        }
        if let Some((start, end)) = self.columns {
            drop(fields.insert("start_column".to_owned(), json!(start)));
            drop(fields.insert("end_column".to_owned(), json!(end)));
        }
        Value::Object(fields)
    }
}

fn canonical(path: &Path) -> Option<PathBuf> {
    path.canonicalize()
        .or_else(|_| std::path::absolute(path))
        .ok()
}

pub(crate) fn repo_path(workspace: Option<&Path>, root: &Path, path: &str) -> Option<String> {
    let relative = match workspace {
        Some(workspace) => canonical(&root.join(path))?
            .strip_prefix(canonical(workspace)?)
            .ok()?
            .to_path_buf(),
        None => PathBuf::from(path),
    };
    let text = relative.to_string_lossy().replace('\\', "/");
    (!text.is_empty() && !text.starts_with("../")).then_some(text)
}

#[derive(Debug)]
pub(crate) struct Check<'a> {
    pub(crate) name: &'a str,
    pub(crate) failed: bool,
    pub(crate) title: String,
    pub(crate) summary: &'a str,
    pub(crate) annotations: Vec<Annotation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Get,
    Post,
    Patch,
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .tls_config(crate::schema::fetch::tls())
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(concat!("rasp/", env!("CARGO_PKG_VERSION")))
            .build();
        crate::schema::resolve::agent(config)
    })
}

fn next_page(link: &str) -> Option<String> {
    link.split(',').find_map(|part| {
        let (url, rel) = part.split_once(';')?;
        rel.contains("rel=\"next\"").then(|| {
            url.trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_owned()
        })
    })
}

fn request(
    repo: &Repo,
    method: Method,
    url: &str,
    body: Option<&Value>,
) -> Result<(Value, Option<String>)> {
    let authorized = |builder: ureq::RequestBuilder<ureq::typestate::WithBody>| {
        builder
            .config()
            .max_redirects(0)
            .build()
            .header("Authorization", format!("Bearer {}", repo.token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("Content-Type", "application/json")
            .send(body.map_or_else(String::new, Value::to_string))
    };
    let sent = match method {
        Method::Get => {
            let get = agent()
                .get(url)
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28");
            if repo.token.is_empty() {
                get.call()
            } else {
                get.header("Authorization", format!("Bearer {}", repo.token))
                    .call()
            }
        }
        Method::Post => authorized(agent().post(url)),
        Method::Patch => authorized(agent().patch(url)),
    };
    let mut response = sent.map_err(|error| match error {
        ureq::Error::StatusCode(code) => anyhow::Error::new(HttpStatus(code)),
        other => anyhow!(other),
    })?;
    if response.status().is_redirection() {
        return Err(HttpStatus(response.status().as_u16()).into());
    }
    let next = response
        .headers()
        .get("link")
        .and_then(|value| value.to_str().ok())
        .and_then(next_page);
    let text = response
        .body_mut()
        .read_to_string()
        .context("cannot read the GitHub response")?;
    let value = serde_json::from_str(&text).context("GitHub sent a response that is not JSON")?;
    Ok((value, next))
}

fn send(repo: &Repo, method: Method, path: &str, body: &Value) -> Result<Value> {
    Ok(request(repo, method, &format!("{}{path}", repo.api), Some(body))?.0)
}

const MAX_PAGES: usize = 10;

fn list(repo: &Repo, path: &str) -> Result<Vec<Value>> {
    let mut items = Vec::new();
    let mut url = Some(format!("{}{path}", repo.api));
    for _ in 0..MAX_PAGES {
        let Some(current) = url.take() else {
            break;
        };
        let (page, next) = request(repo, Method::Get, &current, None)?;
        items.extend(page.as_array().into_iter().flatten().cloned());
        url = next;
    }
    Ok(items)
}

pub(crate) fn set_status(repo: &Repo, context: &str, state: &str, description: &str) -> Result<()> {
    let path = format!("/repos/{}/statuses/{}", repo.repository, repo.head_sha);
    let body = json!({ "state": state, "context": context, "description": description });
    let stored = send(repo, Method::Post, &path, &body)?;
    let is_same = |key: &str| stored.get(key) == body.get(key);
    if is_same("state") && is_same("context") {
        Ok(())
    } else {
        bail!("GitHub answered without the status it was sent")
    }
}

pub(crate) fn statuses(repo: &Repo, sha: &str) -> Result<Vec<Value>> {
    let path = format!(
        "/repos/{}/commits/{sha}/statuses?per_page=100",
        repo.repository
    );
    match list(repo, &path) {
        Err(error) if refused(&error) && !repo.token.is_empty() => {
            let anyone = Repo {
                token: String::new(),
                ..repo.clone()
            };
            list(&anyone, &path).map_err(|_| error)
        }
        listed => listed,
    }
}

pub(crate) fn merged_heads(repo: &Repo) -> Result<Vec<String>> {
    let path = format!(
        "/repos/{}/commits/{}/pulls?per_page=100",
        repo.repository, repo.head_sha
    );
    Ok(list(repo, &path)?
        .iter()
        .filter(|pull| pull.get("merged_at").is_some_and(Value::is_string))
        .filter_map(|pull| pull.pointer("/head/sha")?.as_str().map(str::to_owned))
        .collect())
}

pub(crate) fn pull_of_commit(repo: &Repo) -> Result<Option<PullRequest>> {
    let pulls = list(
        repo,
        &format!(
            "/repos/{}/commits/{}/pulls?per_page=100",
            repo.repository, repo.head_sha
        ),
    )?;
    Ok(pulls
        .iter()
        .filter(|pull| pull.get("state").and_then(Value::as_str) == Some("open"))
        .find_map(PullRequest::read))
}

fn refused(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<HttpStatus>()
        .is_some_and(|status| matches!(status.0, 403 | 404))
}

pub(crate) fn upsert_comment(repo: &Repo, number: u64, marker: &str, body: &str) -> Result<String> {
    let comments = list(
        repo,
        &format!(
            "/repos/{}/issues/{number}/comments?per_page=100",
            repo.repository
        ),
    )?;
    let mine = comments.iter().find(|comment| {
        comment.pointer("/user/type").and_then(Value::as_str) == Some("Bot")
            && comment
                .get("body")
                .and_then(Value::as_str)
                .is_some_and(|text| text.starts_with(marker))
    });
    let payload = json!({ "body": body });
    if let Some(id) = mine
        .and_then(|comment| comment.get("id"))
        .and_then(Value::as_u64)
    {
        match send(
            repo,
            Method::Patch,
            &format!("/repos/{}/issues/comments/{id}", repo.repository),
            &payload,
        ) {
            Ok(updated) => return Ok(html_url(&updated)),
            Err(error) if refused(&error) => {}
            Err(error) => return Err(error),
        }
    }
    let created = send(
        repo,
        Method::Post,
        &format!("/repos/{}/issues/{number}/comments", repo.repository),
        &payload,
    )?;
    Ok(html_url(&created))
}

fn html_url(value: &Value) -> String {
    value
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn clip(text: &str, limit: usize) -> String {
    let mut clipped = text.to_owned();
    if let Some((cut, _)) = clipped.char_indices().nth(limit) {
        clipped.truncate(cut);
    }
    clipped
}

pub(crate) fn publish(repo: &Repo, check: &Check<'_>) -> Result<String> {
    let total = check.annotations.len();
    let mut summary = clip(check.summary, MAX_SUMMARY);
    if total > MAX_ANNOTATIONS {
        writeln!(
            summary,
            "\n\nAnnotated the first {MAX_ANNOTATIONS} of {total} findings; the log lists every one."
        )?;
    }
    let output = |batch: &[Annotation]| {
        json!({
            "title": check.title,
            "summary": summary,
            "annotations": batch.iter().map(Annotation::json).collect::<Vec<_>>(),
        })
    };
    let kept = check
        .annotations
        .get(..total.min(MAX_ANNOTATIONS))
        .unwrap_or_default();
    let mut batches = kept.chunks(BATCH);
    let created = send(
        repo,
        Method::Post,
        &format!("/repos/{}/check-runs", repo.repository),
        &json!({
            "name": check.name,
            "head_sha": repo.head_sha,
            "status": "completed",
            "conclusion": if check.failed { "failure" } else { "success" },
            "output": output(batches.next().unwrap_or_default()),
        }),
    )?;
    let id = created
        .get("id")
        .and_then(Value::as_u64)
        .context("GitHub did not return the check run's id")?;
    for batch in batches {
        drop(send(
            repo,
            Method::Patch,
            &format!("/repos/{}/check-runs/{id}", repo.repository),
            &json!({ "output": output(batch) }),
        )?);
    }
    Ok(created
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned())
}

pub(crate) fn command_name() -> String {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let mut words = vec!["rasp"];
    if let Some(first) = args.first().filter(|arg| !arg.starts_with('-')) {
        words.push(first);
        if first == "run"
            && let Some(second) = args.get(1).filter(|arg| !arg.starts_with('-'))
        {
            words.push(second);
        }
    }
    words.join(" ")
}

fn in_the_repository(diagnostics: &[Diagnostic], root: &Path) -> Vec<Diagnostic> {
    let workspace = std::env::var_os("GITHUB_WORKSPACE")
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from);
    let place = |path: &str| repo_path(Some(workspace.as_deref()?), root, path);
    diagnostics
        .iter()
        .map(|found| Diagnostic {
            path: place(&found.path).map_or_else(|| found.path.clone(), Into::into),
            ..found.clone()
        })
        .collect()
}

pub(crate) fn annotate(
    out: &mut dyn Write,
    name: &str,
    diagnostics: &[Diagnostic],
    root: &Path,
    summary: &str,
    failed: bool,
) -> Result<()> {
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warn)
        .count();
    let capped = errors > WORKFLOW_COMMAND_LIMIT || warnings > WORKFLOW_COMMAND_LIMIT;
    if let Some(repo) = Repo::from_env() {
        let name = std::env::var("RASP_CHECK_NAME")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| name.to_owned());
        let check = Check {
            name: &name,
            failed: failed || errors > 0,
            title: format!(
                "{}, {}",
                plural(errors, "error"),
                plural(warnings, "warning")
            ),
            summary,
            annotations: diagnostics
                .iter()
                .filter_map(|d| {
                    Annotation::new(repo_path(repo.workspace.as_deref(), root, &d.path)?, d)
                })
                .collect(),
        };
        match publish(&repo, &check) {
            Ok(url) => {
                writeln!(
                    std::io::stderr(),
                    "rasp: {} in the check run {name}: {url}",
                    plural(check.annotations.len(), "annotation")
                )?;
                return Ok(());
            }
            Err(error) if capped => crate::output::annotation(
                out,
                "notice",
                "rasp",
                &format!(
                    "could not create the check run {name} ({error:#}), so the findings are annotated with workflow commands, which GitHub caps at {WORKFLOW_COMMAND_LIMIT} errors and {WORKFLOW_COMMAND_LIMIT} warnings per step; give the token checks: write"
                ),
            )?,
            Err(error) => writeln!(
                std::io::stderr(),
                "rasp: could not create the check run {name} ({error:#}); annotating with workflow commands"
            )?,
        }
    } else if capped {
        crate::output::annotation(
            out,
            "notice",
            "rasp",
            &format!(
                "GitHub shows only {WORKFLOW_COMMAND_LIMIT} errors and {WORKFLOW_COMMAND_LIMIT} warnings per step as annotations; set GITHUB_TOKEN with checks: write to annotate all {} in a check run",
                plural(errors + warnings, "finding")
            ),
        )?;
    }
    crate::output::annotations(out, &in_the_repository(diagnostics, root))
}

#[cfg(test)]
mod tests;
