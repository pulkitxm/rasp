mod bundler;
mod gemspec;
mod layout;
pub mod lint;
mod metrics;
mod migration;
mod names;
mod naming;
mod performance;
pub(crate) mod rspec;
mod security;
pub(crate) mod shared;
mod standard;
mod style;

use crate::config::Config;
use crate::cop::CopDef;
use crate::directive::Registry;

struct Extension {
    gem: &'static str,
    version: &'static str,
    cops: &'static [&'static CopDef],
}

const EXTENSIONS: &[Extension] = &[
    Extension {
        gem: "rubocop-performance",
        version: "1.27.0",
        cops: performance::COPS,
    },
    Extension {
        gem: "rubocop-rails-omakase",
        version: "1.1.0",
        cops: &[],
    },
    Extension {
        gem: "rubocop-rspec",
        version: "3.11.0",
        cops: rspec::COPS,
    },
    Extension {
        gem: "standard",
        version: "1.57.0",
        cops: &[],
    },
    Extension {
        gem: "standard-custom",
        version: "1.0.2",
        cops: standard::COPS,
    },
    Extension {
        gem: "standard-performance",
        version: "1.9.0",
        cops: &[],
    },
];

#[derive(Debug)]
pub struct Cops {
    names: Vec<&'static str>,
}

impl Cops {
    #[must_use]
    pub(crate) fn with_extensions(gems: &[String]) -> Self {
        let extensions = loaded(gems).map(|cop| cop.name);
        Self {
            names: names::NAMES.iter().copied().chain(extensions).collect(),
        }
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(&name)
    }
}

impl Registry for Cops {
    fn names(&self) -> &[&'static str] {
        &self.names
    }
}

pub(crate) fn is_extension_cop(name: &str) -> bool {
    EXTENSIONS
        .iter()
        .flat_map(|extension| extension.cops)
        .any(|cop| cop.name == name)
}

fn loaded(gems: &[String]) -> impl Iterator<Item = &'static CopDef> {
    EXTENSIONS
        .iter()
        .filter(|extension| gems.iter().any(|gem| gem == extension.gem))
        .flat_map(|extension| extension.cops)
        .copied()
}

#[must_use]
pub(crate) fn built_in_version(gem: &str) -> Option<&'static str> {
    let mut extensions = EXTENSIONS.iter();
    let extension = extensions.find(|extension| extension.gem == gem)?;
    Some(extension.version)
}

#[must_use]
pub(crate) fn is_built_in(gem: &str) -> bool {
    built_in_version(gem).is_some()
}

#[must_use]
pub(crate) fn department(gem: &str) -> Option<&'static str> {
    Some(match gem {
        "rubocop-capybara" => "Capybara",
        "rubocop-factory_bot" => "FactoryBot",
        "rubocop-minitest" => "Minitest",
        "rubocop-packaging" => "Packaging",
        "rubocop-rails" => "Rails",
        "rubocop-rake" => "Rake",
        "rubocop-rspec" => "RSpec",
        "rubocop-rspec_rails" => "RSpecRails",
        "rubocop-sorbet" => "Sorbet",
        "rubocop-thread_safety" => "ThreadSafety",
        _ => return None,
    })
}

pub fn ported() -> impl Iterator<Item = &'static CopDef> {
    [
        bundler::COPS,
        gemspec::COPS,
        layout::COPS,
        lint::COPS,
        metrics::COPS,
        migration::COPS,
        naming::COPS,
        security::COPS,
        style::COPS,
    ]
    .into_iter()
    .flatten()
    .copied()
    .filter(|cop| cop.ported)
}

pub fn ported_for(config: &Config) -> impl Iterator<Item = &'static CopDef> {
    ported().chain(loaded(config.extensions()))
}

pub fn unported() -> impl Iterator<Item = &'static str> {
    names::NAMES
        .iter()
        .copied()
        .filter(|name| !ported().any(|cop| cop.name == *name))
}
