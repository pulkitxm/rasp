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

impl Category {
    const fn of(keep: Keep) -> Option<Self> {
        Some(match keep {
            Keep::Migration => Self::Migrations,
            Keep::Recorded => Self::Snapshots,
            Keep::TestData => Self::Fixtures,
            Keep::Generated => Self::Generated,
            Keep::Licence => Self::Licences,
            Keep::Minified | Keep::Mapped => Self::Minified,
            _ => return None,
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Migrations => "migrations",
            Self::Snapshots => "snapshots",
            Self::Fixtures => "fixtures",
            Self::Generated => "generated",
            Self::Licences => "licences",
            Self::Minified => "minified",
        }
    }
}

pub(super) fn advice(kept: impl Iterator<Item = Keep>) -> String {
    let mut names: Vec<_> = kept
        .filter_map(Category::of)
        .map(|category| format!("\"{}\"", category.name()))
        .collect();
    names.dedup();
    let exclude = "to leave these files out, list them in `exclude` under [files] in rasp.toml";
    if names.is_empty() {
        return exclude.to_owned();
    }
    let include = names.join(", ");
    format!("{exclude}; to have rasp change them, write `include = [{include}]` under [fix]")
}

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
        match Category::of(keep) {
            Some(category) => self.0 & bit(category) == 0,
            None => true,
        }
    }
}
