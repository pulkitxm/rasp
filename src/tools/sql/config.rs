use std::path::Path;

use anyhow::{Result, anyhow, bail};
use sqruff_lib::core::config::{ConfigLoader, FluffConfig, Value};
use sqruff_lib_core::dialects::init::DialectKind;

pub(super) fn known_dialect(path: &Path) -> Result<()> {
    let raw = ConfigLoader
        .try_load_config_up_to_path(path, None, false)
        .map_err(|error| anyhow!("{}", error.value))?;
    let Some(Value::String(name)) = raw
        .get("core")
        .and_then(Value::as_map)
        .and_then(|core| core.get("dialect"))
    else {
        return Ok(());
    };
    if name.parse::<DialectKind>().is_err() {
        bail!(
            "the sqruff config sets the unknown dialect `{name}`; use one that sqruff has, such as ansi, postgres, mysql, sqlite or bigquery"
        );
    }
    Ok(())
}

pub(super) fn load(root: &Path) -> Result<FluffConfig> {
    known_dialect(root)?;
    FluffConfig::from_path(root, None, false, None).map_err(|error| anyhow!("{}", error.value))
}

pub(super) fn load_for_file(config: &FluffConfig, path: &Path) -> Result<FluffConfig> {
    known_dialect(path)?;
    config
        .make_child_from_path(path)
        .map_err(|error| anyhow!("{}", error.value))
}
