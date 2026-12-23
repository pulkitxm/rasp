use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use anyhow::{Result, anyhow};
use hashbrown::HashMap;
use sqruff_lib::core::config::{ConfigLoader, FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::rules::ErasedRule;

use super::rules::RULES;

type Settings = HashMap<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    Format,
    Fix,
    Lint,
}

pub(super) struct Prepared {
    pub(super) linter: Linter,
    pub(super) config: FluffConfig,
}

struct Known {
    settings: Settings,
    usage: Use,
    prepared: Arc<Prepared>,
}

const REMEMBERED: usize = 16;

static NO_RULES: LazyLock<FluffConfig> =
    LazyLock::new(|| FluffConfig::from_source("[sqruff]\nexclude_rules = all\n", None));

static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

pub(super) fn settings(path: &Path) -> Result<Settings> {
    let mut settings = ConfigLoader
        .try_load_config_up_to_path(path, None, false)
        .map_err(|error| anyhow!("{}", error.value))?;
    if !matches!(settings.get("core"), Some(Value::Map(_))) {
        drop(settings.insert("core".to_owned(), Value::Map(HashMap::new())));
    }
    Ok(settings)
}

pub(super) fn config(path: &Path) -> Result<FluffConfig> {
    Ok(FluffConfig::new(settings(path)?, None, None))
}

pub(super) fn prepared(path: &Path, usage: Use) -> Result<Arc<Prepared>> {
    let settings = settings(path)?;
    let known = KNOWN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|known| known.usage == usage && known.settings == settings)
        .map(|known| Arc::clone(&known.prepared));
    if let Some(prepared) = known {
        return Ok(prepared);
    }
    let prepared = Arc::new(prepare(settings.clone(), usage)?);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let forgotten = (known.len() + 1).saturating_sub(REMEMBERED);
    drop(known.drain(..forgotten));
    known.push(Known {
        settings,
        usage,
        prepared: Arc::clone(&prepared),
    });
    drop(known);
    Ok(prepared)
}

fn prepare(settings: Settings, usage: Use) -> Result<Prepared> {
    let mut config = FluffConfig::new(settings, None, None);
    let mut linter = with_rules(&config, usage)?;
    if usage == Use::Format {
        let allowed = valid_rules(&linter)?
            .iter()
            .map(|rule| rule.code())
            .filter(|code| only_moves_text(code))
            .map(|code| Value::String(code.into()))
            .collect();
        config.set_core_override("rule_allowlist", Value::Array(allowed));
        linter = with_rules(&config, usage)?;
    }
    Ok(Prepared { linter, config })
}

fn with_rules(config: &FluffConfig, usage: Use) -> Result<Linter> {
    let parse_errors = usage != Use::Lint;
    let mut linter =
        Linter::new(config.clone(), None, None, parse_errors).map_err(|e| anyhow!(e))?;
    linter.config_mut().clone_from(&NO_RULES);
    linter
        .set_ruleset(&RULES)
        .map_err(|error| anyhow!("{}", error.value))?;
    linter.config_mut().clone_from(config);
    Ok(linter)
}

pub(super) fn valid_rules(linter: &Linter) -> Result<&[ErasedRule]> {
    linter.rules().map_err(|error| anyhow!("{}", error.value))
}

fn only_moves_text(code: &str) -> bool {
    code.starts_with("LT") || matches!(code, "CP01" | "CP04" | "JJ01")
}

#[cfg(test)]
mod tests;
