use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use oxc_diagnostics::OxcDiagnostic;
use oxlint::js_config::{JsConfigLoaderCb, JsConfigResult, parse_js_config_response};
use serde_json::{Value, json};

use crate::cache::{self, Computed, ResultCache};
use crate::child::{self, Outcome};

const TIMEOUT: Duration = Duration::from_secs(30);

const MARK: &str = "\u{1}rasp-oxlint-config\u{1}";

const SCRIPT: &str = r#"
const { pathToFileURL } = await import("node:url");
const file = process.argv.at(-1);
try {
  const module = await import(pathToFileURL(file).href);
  if (module.default === undefined) throw new Error("Configuration file has no default export.");
  process.stdout.write(MARK + JSON.stringify(module.default), () => process.exit(0));
} catch (error) {
  process.stderr.write(String(error?.message ?? error), () => process.exit(1));
}
"#;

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

#[derive(Debug)]
struct Runtime {
    kind: Kind,
    path: PathBuf,
}

impl Runtime {
    const fn name(&self) -> &'static str {
        self.kind.name()
    }

    fn command(&self, script: &str, file: &Path) -> Command {
        let mut command = Command::new(&self.path);
        _ = match self.kind {
            Kind::Node => command.args(["--input-type=module", "-e"]),
            Kind::Bun => command.args(["--no-install", "-e"]),
            Kind::Deno => command.args(["eval", "--cached-only"]),
        };
        _ = command.arg(script).arg(file);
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
    let cache = ResultCache::open(
        &root,
        "oxlint-config",
        cache::namespace("oxlint-config", &[&identity(runtimes)]),
    );
    let mut loaded = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let file = Path::new(path);
        let rel = file.strip_prefix(&root).unwrap_or(file).to_string_lossy();
        let evaluated = cache.get_or_compute(file, &rel, |_| {
            Some(match evaluate(file, runtimes, limit) {
                Ok(config) => Computed::keep(Ok(config)),
                Err(error) => Computed::skip(Err(error)),
            })
        });
        match evaluated {
            Some(Ok(config)) => loaded.push(json!({ "path": path, "config": config })),
            Some(Err(error)) => {
                let help = if runtimes.is_empty() {
                    NO_RUNTIME
                } else {
                    FAILED
                };
                errors.push(OxcDiagnostic::error(error).with_help(help));
            }
            None => errors.push(OxcDiagnostic::error(format!(
                "Could not read {}.",
                file.display()
            ))),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    parse_js_config_response(&json!({ "Success": loaded }).to_string())
}

fn evaluate(file: &Path, runtimes: &[Runtime], limit: Duration) -> Result<Value, String> {
    if runtimes.is_empty() {
        return Err(format!(
            "{} needs a JavaScript runtime to load, and rasp found none on PATH: it runs the file with Node.js 22.18 or newer, Bun or Deno.",
            file.display()
        ));
    }
    let script = SCRIPT.replace("MARK", &serde_json::to_string(MARK).unwrap_or_default());
    let mut failures = String::new();
    for runtime in runtimes {
        match run(runtime, &script, file, limit) {
            Ok(config) => return Ok(config),
            Err(error) => _ = write!(failures, "\n  {}: {error}", runtime.name()),
        }
    }
    Err(format!("Could not load {}:{failures}", file.display()))
}

fn run(runtime: &Runtime, script: &str, file: &Path, limit: Duration) -> Result<Value, String> {
    let output = match child::run(&mut runtime.command(script, file), limit) {
        Outcome::Finished(output) => output,
        Outcome::Missing => return Err("not found".to_owned()),
        Outcome::TimedOut => return Err(format!("took longer than {} s", limit.as_secs())),
        Outcome::Failed(error) => return Err(error),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr
            .trim()
            .lines()
            .next()
            .unwrap_or("exited with an error")
            .to_owned());
    }
    let printed = stdout
        .rsplit_once(MARK)
        .map(|(_, json)| json)
        .ok_or_else(|| "printed no config".to_owned())?;
    serde_json::from_str(printed).map_err(|error| error.to_string())
}
