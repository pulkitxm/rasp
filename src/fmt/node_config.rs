use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::child::Outcome;

const TIMEOUT: Duration = Duration::from_secs(30);

const MARK: &str = "\u{1}rasp-prettier-config\u{1}";

const SCRIPT: &str = r#"
const [, file, spec] = process.argv;
const { pathToFileURL } = require("node:url");
const { createRequire } = require("node:module");
const ignored = new Set(["MODULE_NOT_FOUND", "ERR_REQUIRE_ESM", "ERR_PACKAGE_PATH_NOT_EXPORTED", "ERR_REQUIRE_ASYNC_MODULE"]);
async function load() {
  if (!spec) return (await import(pathToFileURL(file).href)).default;
  const require = createRequire(file);
  try {
    const required = require(spec);
    return process.features.require_module && required.__esModule ? required.default : required;
  } catch (error) {
    if (!ignored.has(error?.code)) throw error;
  }
  return (await import(pathToFileURL(require.resolve(spec)).href)).default;
}
const plain = (key, value) =>
  key === "plugins" && Array.isArray(value)
    ? value.map((plugin) => (typeof plugin === "string" ? plugin : "[plugin object]"))
    : value === Infinity ? Number.MAX_SAFE_INTEGER
    : typeof value === "bigint" ? String(value) : value;
load().then(
  (config) => process.stdout.write(MARK + JSON.stringify(config ?? null, plain) + MARK, () => process.exit(0)),
  (error) => process.stderr.write(String(error?.message ?? error), () => process.exit(1)),
);
"#;

#[derive(Debug, Clone)]
pub(super) enum NodeError {
    Missing,
    Failed(String),
    TimedOut(Duration),
}

type Slot = Arc<OnceLock<Result<Value, NodeError>>>;
type Key = (PathBuf, Option<String>);
type Cache = Mutex<HashMap<Key, (Option<SystemTime>, Slot)>>;

static CACHE: OnceLock<Cache> = OnceLock::new();

pub(super) fn evaluate(config: &Path, spec: Option<&str>) -> Result<Value, NodeError> {
    let modified = std::fs::metadata(config)
        .and_then(|meta| meta.modified())
        .ok();
    let key = (config.to_path_buf(), spec.map(str::to_owned));
    let mut cache = CACHE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let entry = cache
        .entry(key)
        .or_insert_with(|| (modified, Slot::default()));
    if entry.0 != modified {
        *entry = (modified, Slot::default());
    }
    let slot = Arc::clone(&entry.1);
    drop(cache);
    slot.get_or_init(|| run(config, spec, TIMEOUT)).clone()
}

pub(super) fn run(config: &Path, spec: Option<&str>, limit: Duration) -> Result<Value, NodeError> {
    let script = SCRIPT.replace("MARK", &serde_json::to_string(MARK).unwrap_or_default());
    let config = dunce::simplified(config);
    let mut command = Command::new("node");
    _ = command.arg("-e").arg(script).arg(config).args(spec);
    if let Some(dir) = config.parent() {
        _ = command.current_dir(dir);
    }
    let output = match crate::child::run_until(&mut command, limit, |said| printed(said).is_some())
    {
        Outcome::Finished(output) => output,
        Outcome::Missing => return Err(NodeError::Missing),
        Outcome::TimedOut => return Err(NodeError::TimedOut(limit)),
        Outcome::Failed(error) => return Err(NodeError::Failed(error)),
    };
    if let Some(json) = printed(&output.stdout) {
        return serde_json::from_slice(json).map_err(|error| NodeError::Failed(error.to_string()));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = if output.status.success() {
        "node printed no config"
    } else {
        let first = stderr.trim().lines().next();
        first.unwrap_or("node exited with an error")
    };
    Err(NodeError::Failed(message.to_owned()))
}

fn printed(stdout: &[u8]) -> Option<&[u8]> {
    let mark = memchr::memmem::Finder::new(MARK);
    let rest = stdout.get(mark.find(stdout)? + MARK.len()..)?;
    rest.get(..mark.find(rest)?)
}
