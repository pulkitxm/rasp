use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::Args;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::github::{self, Repo};
use crate::hooks::git;
use crate::pipeline::config::DEFAULT_PIPELINE;
use crate::pipeline::{self, Loaded};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = "rasp local ci";
const PAUSE: Duration = Duration::from_secs(2);
const PATIENCE: &str = "120";
const TOKENS: &[&str] = &["RASP_GITHUB_TOKEN", "GITHUB_TOKEN", "GH_TOKEN"];
const LOG: &str = "ci-record.log";
const LAST: &str = "ci-recorded";

#[derive(Debug, Args)]
pub(super) struct PostArgs {
    #[arg(long)]
    sha: String,
    #[arg(long)]
    context: String,
    #[arg(long)]
    description: String,
    #[arg(long, default_value_t = 0)]
    wait: u64,
}

#[derive(Debug, Args)]
pub(super) struct VerifyArgs {
    #[arg(
        long,
        value_name = "LOGIN",
        value_delimiter = ',',
        help = "Accept only results these GitHub users recorded; separate several with commas; without it, every user who may write to the repository counts"
    )]
    trusted: Vec<String>,
    #[arg(
        long,
        help = "Accept only results from the operating system and processor this runs on"
    )]
    same_os: bool,
    #[arg(long, help = "Path to a rasp.toml")]
    config: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Snapshot {
    sha: String,
    tree: String,
    context: String,
    digest: String,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn system() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn ran_on(description: &str) -> &str {
    description.rsplit(' ').next().unwrap_or_default()
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

fn config_file(root: &Path, given: Option<&Path>) -> Option<PathBuf> {
    given.map(Path::to_path_buf).or_else(|| {
        crate::config::FILE_NAMES
            .into_iter()
            .map(|name| root.join(name))
            .find(|path| path.is_file())
    })
}

fn digest(root: &Path, config: Option<&Path>, place: &str) -> Result<String> {
    let text = match config_file(root, config) {
        Some(path) => std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?,
        None => String::new(),
    };
    let mut hash = Sha256::new();
    for part in [DEFAULT_PIPELINE, place, &text.replace("\r\n", "\n")] {
        hash.update(part.len().to_le_bytes());
        hash.update(part.as_bytes());
    }
    Ok(hash
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .concat())
}

fn unclean(top: &Path) -> Result<Option<&'static str>> {
    let status = [
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    ];
    if !git::text(top, &status)?.is_empty() {
        return Ok(Some("some files differ from the commit"));
    }
    let is_hidden = |line: &str| line.starts_with(|c: char| c == 'S' || c.is_ascii_lowercase());
    if git::text(top, &["ls-files", "-v"])?.lines().any(is_hidden) {
        return Ok(Some("git is told to overlook changes in some files"));
    }
    Ok(None)
}

impl Snapshot {
    pub(super) fn take(loaded: &Loaded, config: Option<&Path>) -> Result<Self> {
        let top = git::toplevel(&loaded.root)
            .map_err(|_| anyhow!("{} is not in a git repository", loaded.root.display()))?;
        let revision = |name: &str| git::text(&top, &["rev-parse", "--verify", "-q", name]);
        let sha = revision("HEAD^{commit}").map_err(|_| anyhow!("there is no commit yet"))?;
        if let Some(why) = unclean(&top)? {
            bail!("{why}");
        }
        let root = loaded.root.canonicalize();
        let inside = root
            .ok()
            .zip(top.canonicalize().ok())
            .and_then(|(root, top)| root.strip_prefix(top).map(Path::to_path_buf).ok())
            .unwrap_or_default();
        let place = inside.to_string_lossy().replace('\\', "/");
        let context = if place.is_empty() {
            NAME.to_owned()
        } else {
            format!("{NAME} ({place})")
        };
        Ok(Self {
            tree: revision(&format!("{sha}^{{tree}}"))?,
            digest: digest(&loaded.root, config, &place)?,
            sha,
            context,
        })
    }

    fn description(&self) -> String {
        format!(
            "tree={} pipeline={} rasp={VERSION} {}",
            self.tree,
            self.digest,
            system()
        )
    }

    fn mismatch(&self, description: &str, same_os: bool) -> Option<String> {
        let given = |key: &str| {
            description
                .split(' ')
                .find_map(|word| word.strip_prefix(key)?.strip_prefix('='))
                .unwrap_or_default()
        };
        if given("tree") != self.tree {
            return Some("is for other files than the ones checked out here".to_owned());
        }
        if given("pipeline") != self.digest {
            return Some("is for another ci pipeline".to_owned());
        }
        if given("rasp") != VERSION {
            return Some(format!(
                "is from rasp {}, this is rasp {VERSION}",
                given("rasp")
            ));
        }
        let ran_on = ran_on(description);
        (same_os && ran_on != system()).then(|| format!("is from {ran_on}, this is {}", system()))
    }
}

fn token() -> Option<String> {
    TOKENS.iter().find_map(|name| var(name))
}

fn secret() -> Result<String> {
    token().with_context(|| format!("set {}", TOKENS.join(" or ")))
}

fn target(root: &Path) -> Result<(String, String)> {
    let origin = git::text(root, &["remote", "get-url", "origin"])
        .ok()
        .and_then(|url| super::repository_of(&url));
    let given = var("GITHUB_REPOSITORY");
    if let Some(api) = var("GITHUB_API_URL") {
        let repository = given.or_else(|| origin.map(|(_, repository)| repository));
        return Ok((api, repository.context("set GITHUB_REPOSITORY")?));
    }
    match origin {
        Some((host, repository)) if host == "github.com" => Ok((
            "https://api.github.com".to_owned(),
            given.unwrap_or(repository),
        )),
        Some((host, _)) => bail!(
            "the remote `origin` is on {host}, not on github.com; set GITHUB_API_URL and GITHUB_REPOSITORY when it is GitHub"
        ),
        None => bail!("the remote `origin` is not a repository on GitHub"),
    }
}

fn is_missing(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<github::HttpStatus>()
        .is_some_and(|status| status.0 == 422)
}

fn explained(error: anyhow::Error, repository: &str, sha: &str) -> anyhow::Error {
    match error.downcast_ref::<github::HttpStatus>() {
        Some(status) if status.0 == 422 => {
            anyhow!("{} is not on GitHub yet; push it first", short(sha))
        }
        Some(status) if matches!(status.0, 401 | 403 | 404) => anyhow!(
            "GitHub refused the token for {repository} (HTTP {}); it needs write access to commit statuses",
            status.0
        ),
        Some(status) if matches!(status.0, 301 | 302 | 307 | 308) => anyhow!(
            "{repository} has another name on GitHub now; run `git remote set-url origin` with the new address"
        ),
        _ => error,
    }
}

fn is_from_us(status: &Value, context: &str) -> bool {
    status.get("context").and_then(Value::as_str) == Some(context)
}

fn is_success(status: &Value) -> bool {
    status.get("state").and_then(Value::as_str) == Some("success")
}

fn latest(repo: &Repo, sha: &str, context: &str) -> Result<Option<Value>> {
    Ok(github::statuses(repo, sha)?
        .into_iter()
        .find(|status| is_from_us(status, context)))
}

pub(super) fn is_wanted(loaded: &Loaded, asked: bool) -> bool {
    asked || loaded.config.ci.record && var("GITHUB_ACTIONS").is_none()
}

pub(super) fn can_record(loaded: &Loaded, config: Option<&Path>) -> Result<bool> {
    let ready = secret()
        .and_then(|_| target(&loaded.root))
        .and_then(|_| Snapshot::take(loaded, config));
    match ready {
        Ok(_) => Ok(true),
        Err(why) => {
            note(&why)?;
            Ok(false)
        }
    }
}

fn last(root: &Path) -> PathBuf {
    pipeline::cache_dir(root).join(LAST)
}

pub(super) fn has_earlier(root: &Path) -> bool {
    last(root).is_file()
}

fn mark(sha: &str, context: &str) -> String {
    format!("{sha} {context}\n")
}

fn is_marked(root: &Path, sha: &str, context: &str) -> bool {
    std::fs::read_to_string(last(root)).is_ok_and(|text| text == mark(sha, context))
}

fn note(why: &anyhow::Error) -> Result<()> {
    writeln!(pipeline::stdout(), "this result is not recorded: {why:#}")?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    pub(super) passed: bool,
    pub(super) is_wanted: bool,
    pub(super) is_a_push: bool,
}

pub(super) fn finish(
    before: Result<Snapshot>,
    loaded: &Loaded,
    config: Option<&Path>,
    run: Run,
) -> Result<()> {
    let root = &loaded.root;
    let ready = || -> Result<(Snapshot, Repo)> {
        let taken = before?;
        if Snapshot::take(loaded, config)? != taken {
            bail!("the commit changed during the run");
        }
        let was_recorded = is_marked(root, &taken.sha, &taken.context);
        if !run.passed && was_recorded {
            std::fs::remove_file(last(root))?;
        }
        if !run.is_wanted && (run.passed || !was_recorded) {
            bail!("nobody asked for it");
        }
        let secret = secret()?;
        let (api, repository) = target(root)?;
        let repo = Repo::of(&api, &secret, &repository, &taken.sha);
        Ok((taken, repo))
    };
    let (taken, repo) = match ready() {
        Ok(ready) => ready,
        Err(_) if !run.passed || !run.is_wanted => return Ok(()),
        Err(why) => return note(&why),
    };
    if !run.passed {
        return take_back(&taken, &repo);
    }
    let folder = pipeline::prepared_cache(root)?;
    std::fs::write(folder.join(LAST), mark(&taken.sha, &taken.context))?;
    if run.is_a_push {
        return match after_the_push(&taken, &repo, root) {
            Ok(log) => {
                writeln!(
                    pipeline::stdout(),
                    "records this result on GitHub once the push is done; {} says how that went",
                    log.display()
                )?;
                Ok(())
            }
            Err(why) => note(&why),
        };
    }
    match github::set_status(&repo, &taken.context, "success", &taken.description()) {
        Ok(()) => {
            writeln!(
                pipeline::stdout(),
                "recorded this result for {} on {}",
                short(&taken.sha),
                repo.repository()
            )?;
            Ok(())
        }
        Err(error) => note(&explained(error, repo.repository(), &taken.sha)),
    }
}

fn take_back(taken: &Snapshot, repo: &Repo) -> Result<()> {
    let sha = short(&taken.sha);
    let done = latest(repo, &taken.sha, &taken.context).and_then(|earlier| {
        if !earlier.is_some_and(|status| is_success(&status)) {
            return Ok(false);
        }
        github::set_status(repo, &taken.context, "failure", &taken.description())?;
        Ok(true)
    });
    match done {
        Ok(false) => Ok(()),
        Ok(true) => {
            writeln!(
                pipeline::stdout(),
                "took back the result recorded for {sha}"
            )?;
            Ok(())
        }
        Err(error) if is_missing(&error) => Ok(()),
        Err(error) => {
            writeln!(
                pipeline::stdout(),
                "could not take back the result recorded for {sha}: {:#}",
                explained(error, repo.repository(), &taken.sha)
            )?;
            Ok(())
        }
    }
}

#[cfg(windows)]
fn apart(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    const DETACHED: u32 = 0x8;
    const NEW_GROUP: u32 = 0x200;
    _ = command.creation_flags(DETACHED | NEW_GROUP);
}

#[cfg(unix)]
fn apart(command: &mut Command) {
    use std::os::unix::process::CommandExt as _;
    _ = command.process_group(0);
}

fn after_the_push(taken: &Snapshot, repo: &Repo, root: &Path) -> Result<PathBuf> {
    let folder = pipeline::prepared_cache(root)?;
    let path = folder.join(LOG);
    let log =
        std::fs::File::create(&path).with_context(|| format!("cannot write {}", path.display()))?;
    let mut command = Command::new(std::env::current_exe()?);
    _ = command
        .args(["ci", "post", "--sha", &taken.sha])
        .args(["--context", &taken.context])
        .args(["--description", &taken.description()])
        .args(["--wait", PATIENCE])
        .env("GITHUB_API_URL", repo.api())
        .env("GITHUB_REPOSITORY", repo.repository())
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    apart(&mut command);
    drop(command.spawn().context("cannot start rasp again")?);
    Ok(path)
}

pub(super) fn send(args: &PostArgs) -> Result<ExitCode> {
    let token = token().context("there is no GitHub token")?;
    let api = var("GITHUB_API_URL").context("GITHUB_API_URL is not set")?;
    let repository = var("GITHUB_REPOSITORY").context("GITHUB_REPOSITORY is not set")?;
    let repo = Repo::of(&api, &token, &repository, &args.sha);
    let until = Instant::now() + Duration::from_secs(args.wait);
    let root = std::env::current_dir()?;
    let is_current = || is_marked(&root, &args.sha, &args.context);
    loop {
        if !is_current() {
            bail!("a later run failed or was for another commit, so this result is not recorded");
        }
        match github::set_status(&repo, &args.context, "success", &args.description) {
            Ok(()) if !is_current() => {
                github::set_status(&repo, &args.context, "failure", &args.description)?;
                bail!("a later run failed, so this result is taken back");
            }
            Ok(()) => {
                writeln!(
                    std::io::stdout(),
                    "recorded the result for {} on {repository}",
                    short(&args.sha)
                )?;
                return Ok(ExitCode::SUCCESS);
            }
            Err(error) if is_missing(&error) && Instant::now() + PAUSE <= until => {
                std::thread::sleep(PAUSE);
            }
            Err(error) => return Err(explained(error, &repository, &args.sha)),
        }
    }
}

fn creator(status: &Value) -> (String, bool) {
    let text = |pointer: &str| {
        status
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    (text("/creator/login"), text("/creator/type") == "User")
}

fn accepted(
    repo: &Repo,
    sha: &str,
    here: &Snapshot,
    args: &VerifyArgs,
) -> Result<std::result::Result<Value, String>> {
    let Some(status) = latest(repo, sha, &here.context)? else {
        return Ok(Err(format!("no local result for {}", short(sha))));
    };
    let refused = |why: &str| Ok(Err(format!("the local result for {} {why}", short(sha))));
    if !is_success(&status) {
        return refused("is a failure");
    }
    let (login, is_person) = creator(&status);
    let is_listed = args.trusted.iter().any(|name| {
        name.trim()
            .trim_start_matches('@')
            .eq_ignore_ascii_case(&login)
    });
    if login.is_empty() || !is_listed && (!args.trusted.is_empty() || !is_person) {
        return refused(&format!("is from {login}, who is not trusted"));
    }
    let description = status
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Ok(here
        .mismatch(description, args.same_os)
        .map_or(Ok(status.clone()), |why| {
            Err(format!("the local result for {} {why}", short(sha)))
        }))
}

fn search(args: &VerifyArgs) -> Result<std::result::Result<String, String>> {
    let loaded = pipeline::load(args.config.as_deref())?;
    let here = Snapshot::take(&loaded, args.config.as_deref())?;
    let repo = Repo::from_env()
        .context("needs GITHUB_REPOSITORY, GITHUB_SHA and a token, as in GitHub Actions")?;
    let mut shas = vec![repo.head_sha().to_owned()];
    let mut add = |sha: String| {
        if !shas.contains(&sha) {
            shas.push(sha);
        }
    };
    add(here.sha.clone());
    if let Ok(merged) = git::text(&loaded.root, &["rev-parse", "--verify", "-q", "HEAD^2"]) {
        add(merged);
    }
    for head in github::merged_heads(&repo).unwrap_or_default() {
        add(head);
    }
    let mut reasons = Vec::new();
    for sha in shas {
        match accepted(&repo, &sha, &here, args)? {
            Ok(status) => {
                let (login, _) = creator(&status);
                let field = |name: &str| {
                    status
                        .get(name)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                let description = field("description");
                let ran_on = ran_on(&description);
                return Ok(Ok(format!(
                    "The ci pipeline passed on the machine of {login} ({ran_on}, rasp {VERSION}) at {} for exactly these files (tree {}).",
                    field("created_at"),
                    here.tree
                )));
            }
            Err(why) => reasons.push(why),
        }
    }
    Ok(Err(reasons.join("; ")))
}

pub(super) fn verify(args: &VerifyArgs) -> Result<ExitCode> {
    let mut out = std::io::stdout().lock();
    let why = match search(args) {
        Ok(Ok(found)) => {
            writeln!(out, "{found}")?;
            crate::output::append_step_summary(&format!(
                "### Local CI result used\n\n{found}\n\nThe pipeline did not run again here.\n"
            ))?;
            return Ok(ExitCode::SUCCESS);
        }
        Ok(Err(why)) => why,
        Err(error) => format!("{error:#}"),
    };
    writeln!(out, "no local result to use: {why}")?;
    Ok(ExitCode::FAILURE)
}

#[cfg(test)]
mod tests {
    use super::{Snapshot, VERSION, digest, system};

    #[test]
    fn a_result_counts_only_for_the_same_tree_pipeline_and_version() {
        let here = Snapshot {
            sha: "a".repeat(40),
            tree: "b".repeat(40),
            context: "rasp local ci".to_owned(),
            digest: "0123456789abcdef".to_owned(),
        };
        let description = here.description();
        assert!(description.len() <= 140, "{}", description.len());
        assert_eq!(here.mismatch(&description, true), None, "{description}");
        for (from, to, why) in [
            ("tree=b", "tree=c", "other files"),
            ("pipeline=0", "pipeline=1", "another ci pipeline"),
            (VERSION, "0.0.1", "rasp 0.0.1"),
        ] {
            let other = description.replacen(from, to, 1);
            let found = here.mismatch(&other, false).unwrap_or_default();
            assert!(found.contains(why), "{other}: {found}");
        }
        let elsewhere = description.replace(&system(), "plan9-mips");
        assert_eq!(here.mismatch(&elsewhere, false), None, "any system");
        assert!(here.mismatch(&elsewhere, true).is_some(), "same system");
        assert!(here.mismatch("", false).is_some(), "empty");
    }

    #[test]
    fn the_digest_ignores_line_endings_and_follows_the_config() {
        let dir = tempfile::tempdir().unwrap();
        let of = |text: &str, place: &str| {
            std::fs::write(dir.path().join("rasp.toml"), text).unwrap();
            digest(dir.path(), None, place).unwrap()
        };
        let one = of("[ci]\nrecord = true\n", "");
        assert_eq!(one, of("[ci]\r\nrecord = true\r\n", ""), "line endings");
        assert_ne!(one, of("[ci]\nrecord = false\n", ""), "text");
        assert_ne!(one, of("[ci]\nrecord = true\n", "web"), "folder");
        assert_eq!(one.len(), 16, "{one}");
    }
}
