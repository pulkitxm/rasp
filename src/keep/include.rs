use std::sync::atomic::{AtomicU8, Ordering};

use schemars::JsonSchema;
use serde::Deserialize;

use super::Keep;

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Category {
    Migrations,
    Snapshots,
    Fixtures,
    Generated,
    Licences,
    Minified,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FixConfig {
    #[serde(default)]
    pub(crate) include: Vec<Category>,
}

static INCLUDED: AtomicU8 = AtomicU8::new(0);

const fn bit(category: Category) -> u8 {
    1 << category as u8
}

pub(super) fn configure(config: &FixConfig) {
    let included = config
        .include
        .iter()
        .fold(0, |bits, category| bits | bit(*category));
    INCLUDED.store(included, Ordering::Relaxed);
}

pub(super) fn is_refused(keep: Keep) -> bool {
    let category = match keep {
        Keep::Migration => Category::Migrations,
        Keep::Recorded => Category::Snapshots,
        Keep::TestData => Category::Fixtures,
        Keep::Generated => Category::Generated,
        Keep::Licence => Category::Licences,
        Keep::Minified | Keep::Mapped => Category::Minified,
        _ => return true,
    };
    INCLUDED.load(Ordering::Relaxed) & bit(category) == 0
}
