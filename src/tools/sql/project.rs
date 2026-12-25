use std::path::Path;
use std::str::FromStr as _;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sqruff_lib_core::dialects::init::DialectKind;

use super::apart::Name;
use super::dialect;
use crate::tools::SqlConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Configs {
    OfEachFolder,
    Only { dialect: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Project {
    root: Name,
    pub(super) configs: Configs,
}

impl Project {
    pub(super) fn root(&self) -> std::path::PathBuf {
        self.root.path()
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Current {
    pub(super) number: u64,
    pub(super) project: Option<Arc<Project>>,
}

static CURRENT: Mutex<Current> = Mutex::new(Current {
    number: 0,
    project: None,
});

pub(super) fn current() -> Current {
    CURRENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub(crate) fn configure(root: &Path, only: Option<&SqlConfig>) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let project = Project {
        root: Name::of(&root),
        configs: only.map_or(Configs::OfEachFolder, |sql| Configs::Only {
            dialect: sql.dialect.clone(),
        }),
    };
    dialect::read_configs_of(&project);
    let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
    current.number += 1;
    current.project = Some(Arc::new(project));
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
pub(super) fn write_name<S: Serializer>(
    dialect: &DialectKind,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(dialect.as_ref())
}

pub(super) fn read_name<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<DialectKind, D::Error> {
    let name = String::deserialize(deserializer)?;
    DialectKind::from_str(&name).map_err(serde::de::Error::custom)
}
