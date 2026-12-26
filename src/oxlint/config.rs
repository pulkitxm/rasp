use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use oxc_diagnostics::OxcDiagnostic;
use oxlint::js_config::{JsConfigLoaderCb, JsConfigResult, parse_js_config_response};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cache::{self, Later};
use crate::child::{self, Outcome};

const TIMEOUT: Duration = Duration::from_secs(30);

const SCRIPT: &str = r#"
const { pathToFileURL, fileURLToPath } = await import("node:url");
const { registerHooks } = await import("node:module");
const { existsSync, readFileSync } = await import("node:fs");
const { join } = await import("node:path");
const [listed, file] = process.argv.slice(-2);
const packages = listed === "-" ? {} : JSON.parse(readFileSync(listed, "utf8"));
const loaded = typeof registerHooks === "function" ? new Set() : null;
const DEFINE = "data:text/javascript,export const defineConfig = (config) => config;";
const NOT_FOUND = new Set(["ERR_MODULE_NOT_FOUND", "MODULE_NOT_FOUND"]);
function fromProject(specifier, context, next, error) {
  if (!NOT_FOUND.has(error?.code)) throw error;
  if (specifier === "oxlint") return { url: DEFINE, format: "module", shortCircuit: true };
  const name = specifier.split("/", specifier.startsWith("@") ? 2 : 1).join("/");
  if (!Object.hasOwn(packages, name)) throw error;
  const manifest = join(packages[name], "package.json");
  loaded.add(manifest);
  const { exports, module, main } = JSON.parse(readFileSync(manifest, "utf8"));
  if (exports !== undefined) {
    return next(specifier, { ...context, parentURL: pathToFileURL(manifest).href });
  }
  const inside = specifier.slice(name.length + 1);
  const entries = inside ? [inside] : [main, module, "index.js"].filter(Boolean);
  const present = entries.find((entry) => existsSync(join(packages[name], entry)));
  return next(pathToFileURL(join(packages[name], present ?? entries[0])).href, context);
}
loaded && registerHooks({
  resolve(specifier, context, next) {
    let resolved;
    try {
      resolved = next(specifier, context);
    } catch (error) {
      resolved = fromProject(specifier, context, next, error);
    }
    if (resolved.url.startsWith("file:")) loaded.add(fileURLToPath(resolved.url));
    return resolved;
  },
});
try {
  const module = await import(pathToFileURL(file).href);
  if (module.default === undefined) throw new Error("Configuration file has no default export.");
  const printed = { config: module.default, loaded: loaded && [...loaded] };
  process.stdout.write(MARK + JSON.stringify(printed) + MARK, () => process.exit(0));
} catch (error) {
  process.stderr.write(String(error?.message ?? error), () => process.exit(1));
}
"#;

const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "deno.lock",
];

const NO_RUNTIME: &str =
    "Install Node.js 22.18 or newer (or Bun or Deno), or convert the file to .oxlintrc.json.";

const FAILED: &str = "rasp runs the config with the runtime on PATH and installs nothing: install the project's dependencies so its imports resolve, or convert the file to .oxlintrc.json.";

#[derive(Debug, Clone, Copy)]
enum Kind {
    Node,
    Bun,
    Deno,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Bun => "bun",
            Self::Deno => "deno",
        }
    }
}

#[derive(Debug, Deserialize)]
struct Evaluated {
    config: Value,
    loaded: Option<Vec<PathBuf>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Read {
    path: PathBuf,
    content: Option<String>,
    fingerprint: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    runtimes: String,
    read: Vec<Read>,
    config: Value,
}

#[derive(Debug)]
struct Runtime {
    kind: Kind,
    path: PathBuf,
}

impl Runtime {
    const fn name(&self) -> &'static str {
        self.kind.name()
    }

    fn command(&self, script: &str, packages: Option<&Path>, file: &Path) -> Command {
        let mut command = Command::new(&self.path);
        _ = match self.kind {
            Kind::Node => command.args(["--input-type=module", "-e"]),
            Kind::Bun => command.args(["--no-install", "-e"]),
            Kind::Deno => command.args(["eval", "--cached-only"]),
        };
        _ = command
            .arg(script)
            .arg(packages.unwrap_or_else(|| Path::new("-")))
            .arg(file)
            .env("NODE_NO_WARNINGS", "1");
        if let Some(dir) = file.parent() {
            _ = command.current_dir(dir);
        }
        command
    }
}

pub(super) fn loader() -> JsConfigLoaderCb {
    Box::new(|paths| load(&paths, &runtimes(), TIMEOUT))
}

fn runtimes() -> Vec<Runtime> {
    [Kind::Node, Kind::Bun, Kind::Deno]
        .into_iter()
        .filter_map(|kind| child::on_path(kind.name()).map(|path| Runtime { kind, path }))
        .collect()
}

fn identity(runtimes: &[Runtime]) -> String {
    let mut identity = String::new();
    for runtime in runtimes {
        let meta = std::fs::metadata(&runtime.path).ok();
        let modified = meta
            .as_ref()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |time| time.as_nanos());
        _ = write!(
            identity,
            "{}={}:{}:{modified};",
            runtime.name(),
            runtime.path.display(),
            meta.map_or(0, |meta| meta.len()),
        );
    }
    identity
}

fn load(
    paths: &[String],
    runtimes: &[Runtime],
    limit: Duration,
) -> Result<Vec<JsConfigResult>, Vec<OxcDiagnostic>> {
    let root = std::env::current_dir().unwrap_or_default();
    let store = store(&root);
    let later = Later::from_now();
    let identity = identity(runtimes);
    let mut loaded = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let file = Path::new(path);
        let slot = store.as_ref().map(|dir| slot(dir, file));
        let cached = slot.as_deref().and_then(|slot| cached(slot, &identity));
        let evaluated: Result<Value, String> = cached.map_or_else(
            || {
                let mut installed = true;
                let evaluated =
                    evaluate(file, runtimes, None, limit).or_else(
                        |error| match workspace_packages(file) {
                            Some(packages) if error.contains(NO_PACKAGE) => {
                                installed = false;
                                evaluate(file, runtimes, Some(packages.path()), limit)
                            }
                            _ => Err(error),
                        },
                    )?;
                if let (Some(slot), Some(read), true) =
                    (slot.as_deref(), &evaluated.loaded, installed)
                {
                    let mut later = later.clone();
                    if runtimes.iter().all(|runtime| later.held(&runtime.path)) {
                        keep(slot, &identity, file, (read, later), &evaluated.config);
                    }
                }
                Ok(evaluated.config)
            },
            Ok,
        );
        match evaluated {
            Ok(config) => loaded.push(json!({ "path": path, "config": config })),
            Err(error) => {
                let help = if runtimes.is_empty() {
                    NO_RUNTIME
                } else {
                    FAILED
                };
                errors.push(OxcDiagnostic::error(error).with_help(help));
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    parse_js_config_response(&json!({ "Success": loaded }).to_string())
}

const NO_PACKAGE: &str = "Cannot find package";

fn workspace_packages(file: &Path) -> Option<tempfile::NamedTempFile> {
    let workspace = crate::workspaces::Workspace::load(file.parent()?).ok()?;
    let packages: serde_json::Map<String, Value> = workspace
        .packages
        .iter()
        .map(|package| (package, workspace.abs(package)))
        .filter(|(_, dir)| dir.join("package.json").is_file())
        .map(|(package, dir)| (package.name.clone(), json!(dir.to_string_lossy())))
        .collect();
    if packages.is_empty() {
        return None;
    }
    let listed = crate::crash::file().ok()?;
    std::fs::write(listed.path(), Value::Object(packages).to_string()).ok()?;
    Some(listed)
}

fn store(root: &Path) -> Option<PathBuf> {
    if cache::disabled() {
        return None;
    }
    cache::repo_dir(root).map(|dir| dir.join("oxlint-config"))
}

fn slot(store: &Path, file: &Path) -> PathBuf {
    let key = cache::content(file.as_os_str().as_encoded_bytes());
    store.join(format!("{key:032x}.json"))
}

fn cached(slot: &Path, identity: &str) -> Option<Value> {
    let entry: Entry =
        serde_json::from_slice(&rasp_write::once_a_file_is_free(|| std::fs::read(slot)).ok()?)
            .ok()?;
    (entry.runtimes == identity && entry.read.iter().all(unchanged)).then_some(entry.config)
}

fn unchanged(read: &Read) -> bool {
    let Ok(bytes) = rasp_write::once_a_file_is_free(|| std::fs::read(&read.path)) else {
        return read.content.is_none();
    };
    if read.fingerprint.is_some() && read.fingerprint == cache::fingerprint(&read.path) {
        return true;
    }
    read.content.as_deref() == Some(&hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    format!("{:032x}", cache::content(bytes))
}

fn keep(
    slot: &Path,
    identity: &str,
    file: &Path,
    (loaded, mut later): (&[PathBuf], Later),
    config: &Value,
) {
    let folders: BTreeSet<&Path> = loaded.iter().filter_map(|path| path.parent()).collect();
    if !loaded.iter().all(|path| path.is_file())
        || !folders
            .into_iter()
            .all(|folder| later.holds_the_same_names(folder))
    {
        return;
    }
    let mut paths: Vec<PathBuf> = loaded.to_vec();
    paths.push(file.to_path_buf());
    for dir in file.ancestors().skip(1) {
        paths.extend(LOCKFILES.iter().map(|name| dir.join(name)));
        if dir.join(".git").exists() {
            break;
        }
    }
    paths.sort();
    paths.dedup();
    if !paths.iter().all(|path| later.held(path)) {
        return;
    }
    let read = paths
        .into_iter()
        .map(|path| {
            let content = rasp_write::once_a_file_is_free(|| std::fs::read(&path))
                .ok()
                .map(|bytes| hex(&bytes));
            let fingerprint = content.as_ref().and_then(|_| cache::fingerprint(&path));
            Read {
                path,
                content,
                fingerprint,
            }
        })
        .collect();
    let entry = Entry {
        runtimes: identity.to_owned(),
        read,
        config: config.clone(),
    };
    let Ok(bytes) = serde_json::to_vec(&entry) else {
        return;
    };
    if let Some(dir) = slot.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        drop(cache::write_shared(dir, slot, &bytes));
    }
}

fn evaluate(
    file: &Path,
    runtimes: &[Runtime],
    packages: Option<&Path>,
    limit: Duration,
) -> Result<Evaluated, String> {
    if runtimes.is_empty() {
        return Err(format!(
            "{} needs a JavaScript runtime to load, and rasp found none on PATH: it runs the file with Node.js 22.18 or newer, Bun or Deno.",
            file.display()
        ));
    }
    let mut failures = String::new();
    for runtime in runtimes {
        match run(runtime, packages, file, limit) {
            Ok(evaluated) => return Ok(evaluated),
            Err(error) => _ = write!(failures, "\n  {}: {error}", runtime.name()),
        }
    }
    Err(format!("Could not load {}:{failures}", file.display()))
}

fn run(
    runtime: &Runtime,
    packages: Option<&Path>,
    file: &Path,
    limit: Duration,
) -> Result<Evaluated, String> {
    match child::ask(
        SCRIPT,
        |script| runtime.command(script, packages, file),
        limit,
    ) {
        Outcome::Answered(json) => serde_json::from_slice(&json).map_err(|error| error.to_string()),
        Outcome::Ended(output) if output.status.success() => Err("printed no config".to_owned()),
        Outcome::Ended(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let message = stderr.trim().lines().next();
            Err(message.unwrap_or("exited with an error").to_owned())
        }
        Outcome::Missing => Err("not found".to_owned()),
        Outcome::TimedOut => Err(format!("took longer than {} s", limit.as_secs())),
        Outcome::Failed(error) => Err(error),
    }
}
