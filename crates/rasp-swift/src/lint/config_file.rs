use std::path::{Path, PathBuf};

use globset::GlobBuilder;

use super::config::Configuration;

pub const CONFIG_FILE_NAME: &str = ".swiftlint.yml";
const MAXIMUM_REFERENCES: usize = 16;

pub fn root_configuration(root: &Path) -> Result<Configuration, String> {
    let path = root.join(CONFIG_FILE_NAME);
    if path.is_file() {
        load(&path)
    } else {
        Ok(Configuration::default())
    }
}

pub fn load(path: &Path) -> Result<Configuration, String> {
    let main = read(path)?;
    let directory = path.parent().unwrap_or(Path::new(""));
    let mut merged = main.clone();
    for parent in chain(directory, &main, |config| config.parent_config.as_deref())? {
        let (included, excluded) = (parent.included.clone(), parent.excluded.clone());
        merged = parent.merged_with(merged);
        merged.included = [included, main.included.clone()].concat();
        merged.excluded = [excluded, main.excluded.clone()].concat();
    }
    for child in chain(directory, &main, |config| config.child_config.as_deref())? {
        let (included, excluded) = (child.included.clone(), child.excluded.clone());
        merged = merged.merged_with(child);
        merged.included.extend(included);
        merged.excluded.extend(excluded);
    }
    Ok(merged)
}

fn chain(
    directory: &Path,
    start: &Configuration,
    next: impl Fn(&Configuration) -> Option<&str>,
) -> Result<Vec<Configuration>, String> {
    let mut found: Vec<Configuration> = Vec::new();
    while let Some(reference) = next(found.last().unwrap_or(start)) {
        if reference.starts_with("http://") || reference.starts_with("https://") {
            return Err(format!(
                "{reference} is a remote configuration; save it next to {CONFIG_FILE_NAME} and name the file instead"
            ));
        }
        if found.len() == MAXIMUM_REFERENCES {
            return Err(format!("{reference} is part of a cycle of configurations"));
        }
        let config = read(&directory.join(reference))?;
        found.push(config);
    }
    Ok(found)
}

fn read(path: &Path) -> Result<Configuration, String> {
    std::fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| Configuration::from_yaml(&text))
        .map_err(|error| format!("{}: {error}", path.display()))
}

pub fn nested_config_path(root: &Path, directory: &Path) -> Option<PathBuf> {
    directory
        .ancestors()
        .take_while(|ancestor| *ancestor != root && ancestor.starts_with(root))
        .map(|ancestor| ancestor.join(CONFIG_FILE_NAME))
        .find(|path| path.is_file())
}

#[derive(Clone, Debug)]
pub struct PathFilter {
    included: Vec<Pattern>,
    excluded: Vec<Pattern>,
}

#[derive(Clone, Debug)]
enum Pattern {
    Path(PathBuf),
    Glob(globset::GlobMatcher),
}

impl PathFilter {
    pub fn new(config: &Configuration) -> Result<Self, String> {
        let patterns = |list: &[String]| -> Result<Vec<Pattern>, String> {
            list.iter().map(|text| Pattern::new(text)).collect()
        };
        Ok(Self {
            included: patterns(&config.included)?,
            excluded: patterns(&config.excluded)?,
        })
    }

    pub fn accepts(&self, relative_path: &Path) -> bool {
        let matches =
            |patterns: &[Pattern]| patterns.iter().any(|pattern| pattern.covers(relative_path));
        (self.included.is_empty() || matches(&self.included)) && !matches(&self.excluded)
    }
}

impl Pattern {
    fn new(text: &str) -> Result<Self, String> {
        let text = text
            .strip_prefix("./")
            .unwrap_or(text)
            .trim_end_matches('/');
        if !text.contains(['*', '?', '[', '{']) {
            return Ok(Self::Path(PathBuf::from(if text == "." {
                ""
            } else {
                text
            })));
        }
        GlobBuilder::new(text)
            .literal_separator(true)
            .build()
            .map(|glob| Self::Glob(glob.compile_matcher()))
            .map_err(|error| error.to_string())
    }

    fn covers(&self, path: &Path) -> bool {
        match self {
            Self::Path(prefix) => path.starts_with(prefix),
            Self::Glob(glob) => path.ancestors().any(|ancestor| glob.is_match(ancestor)),
        }
    }
}
