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

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Included(u8);

const fn bit(category: Category) -> u8 {
    1 << category as u8
}

impl From<&FixConfig> for Included {
    fn from(config: &FixConfig) -> Self {
        let categories = config.include.iter();
        Self(categories.fold(0, |bits, category| bits | bit(*category)))
    }
}

impl Included {
    pub(super) const fn refuses(self, keep: Keep) -> bool {
        let category = match keep {
            Keep::Migration => Category::Migrations,
            Keep::Recorded => Category::Snapshots,
            Keep::TestData => Category::Fixtures,
            Keep::Generated => Category::Generated,
            Keep::Licence => Category::Licences,
            Keep::Minified | Keep::Mapped => Category::Minified,
            _ => return true,
        };
        self.0 & bit(category) == 0
    }
}
