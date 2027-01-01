use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use globset::GlobSet;
use typos_cli::config::{Config, DictConfig, EngineConfig, GlobEngineConfig, TokenizerConfig};
use typos_cli::policy::{ConfigEngine, ConfigStorage, Policy};

use super::settings::{FileType, Locale, Settings};
use crate::config::Home;
use crate::engine::IgnoreRules;

const OWN_CONFIGS: [&str; 3] = ["typos.toml", "_typos.toml", ".typos.toml"];

pub(super) fn settings(home: &Home) -> Option<&Settings> {
    Some(&home.config.spell).filter(|settings| settings.sets_more_than_strict())
}

pub(super) fn ignores(settings: &Settings) -> IgnoreRules {
    let respects = |own: Option<bool>| !own.or(settings.no_ignore).unwrap_or(false);
    IgnoreRules {
        hidden: !settings.hidden.unwrap_or(false),
        dot_ignore: respects(settings.no_ignore_dot),
        git: respects(settings.no_ignore_vcs),
        parents: respects(settings.no_ignore_parent),
    }
}

pub(super) fn is_a_config(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        crate::config::names_a_file(name)
            || typos_cli::config::SUPPORTED_FILE_NAMES
                .iter()
                .any(|config| name == *config)
    })
}

pub(super) struct Own<'s> {
    engine: ConfigEngine<'s>,
    top: PathBuf,
    pub(super) config: Config,
    pub(super) key: u128,
    excludes: GlobSet,
    base: PathBuf,
}

impl<'s> Own<'s> {
    pub(super) fn new(
        storage: &'s ConfigStorage,
        home: &Home,
        settings: &Settings,
    ) -> Result<Self> {
        let top = home
            .base
            .ancestors()
            .last()
            .unwrap_or(&home.base)
            .to_path_buf();
        let mut engine = ConfigEngine::new(storage);
        _ = engine.set_isolated(true).set_overrides(config(settings)?);
        let config = engine.load_config(&top)?;
        if let Err(error) = engine.init_dir(&top) {
            let said = error.to_string();
            let unknown = settings.types.iter().find(|(name, file_type)| {
                file_type.files.is_empty() && said.contains(&format!("`{name}`"))
            });
            let Some((name, _)) = unknown else {
                return Err(error);
            };
            bail!(
                "unknown file type `{name}` in [spell.types]; list its files with `files = [\"*.{name}\"]`"
            );
        }
        let key = format!("{settings:?}");
        Ok(Self {
            engine,
            top,
            config,
            key: twox_hash::XxHash3_128::oneshot(key.as_bytes()),
            excludes: crate::config::globset(&settings.exclude)?,
            base: home.base.clone(),
        })
    }

    pub(super) fn policy(&self, path: &Path) -> Policy<'_, '_, '_> {
        if path.starts_with(&self.top) {
            self.engine.policy(path)
        } else {
            Policy::new()
        }
    }

    pub(super) fn excludes(&self, path: &Path) -> bool {
        self.excludes
            .is_match(path.strip_prefix(&self.base).unwrap_or(path))
    }
}

fn config(settings: &Settings) -> Result<Config> {
    let mut config = Config {
        default: engine(&settings.everywhere())?,
        ..Config::default()
    };
    for (name, file_type) in &settings.types {
        let own = GlobEngineConfig {
            extend_glob: file_type.files.iter().map(Into::into).collect(),
            engine: engine(file_type)?,
        };
        drop(config.type_.patterns.insert(name.into(), own));
    }
    Ok(config)
}

fn engine(own: &FileType) -> Result<EngineConfig> {
    let patterns = |patterns: &[String]| {
        patterns
            .iter()
            .map(|pattern| regex::Regex::new(pattern))
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(EngineConfig {
        binary: own.check_binary,
        check_filename: own.check_file_names,
        check_file: own.check_text,
        tokenizer: TokenizerConfig {
            unicode: own.unicode,
            ..TokenizerConfig::default()
        },
        dict: DictConfig {
            locale: own.locale.map(locale),
            extend_ignore_identifiers_re: patterns(&own.ignore_identifier_patterns)?,
            extend_identifiers: accepted(&own.identifiers)
                .chain(corrected(&own.identifier_corrections))
                .collect(),
            extend_ignore_words_re: patterns(&own.ignore_word_patterns)?,
            extend_words: accepted(&own.words)
                .chain(corrected(&own.corrections))
                .collect(),
        },
        extend_ignore_re: patterns(&own.ignore_patterns)?,
        ..EngineConfig::default()
    })
}

fn accepted<T: for<'a> From<&'a str>>(words: &[String]) -> impl Iterator<Item = (T, T)> {
    words
        .iter()
        .map(|word| (T::from(word.as_str()), T::from(word.as_str())))
}

fn corrected<T: for<'a> From<&'a str>>(
    corrections: &std::collections::BTreeMap<String, String>,
) -> impl Iterator<Item = (T, T)> {
    corrections
        .iter()
        .map(|(word, right)| (T::from(word.as_str()), T::from(right.as_str())))
}

const fn locale(own: Locale) -> typos_cli::config::Locale {
    match own {
        Locale::En => typos_cli::config::Locale::En,
        Locale::EnUs => typos_cli::config::Locale::EnUs,
        Locale::EnGb => typos_cli::config::Locale::EnGb,
        Locale::EnCa => typos_cli::config::Locale::EnCa,
        Locale::EnAu => typos_cli::config::Locale::EnAu,
    }
}

pub(super) fn no_longer_read(root: &Path, start: &Path) -> Option<String> {
    let has_settings = |path: &PathBuf| {
        let is_own = OWN_CONFIGS
            .iter()
            .any(|name| path.file_name().is_some_and(|file| file == *name));
        path.is_file() && (is_own || matches!(Config::from_file(path), Ok(Some(_))))
    };
    let found = start
        .ancestors()
        .take_while(|dir| dir.starts_with(root))
        .flat_map(|dir| {
            typos_cli::config::SUPPORTED_FILE_NAMES
                .iter()
                .map(|name| dir.join(name))
        })
        .find(has_settings)?;
    let shown = crate::engine::relative(root, &found);
    let what = if OWN_CONFIGS.iter().any(|name| shown.ends_with(name)) {
        shown
    } else {
        format!("the typos table in {shown}")
    };
    Some(format!(
        "{what} is no longer read, because rasp.toml has spelling settings under [spell]"
    ))
}
