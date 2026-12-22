use std::path::{Path, PathBuf};

use super::config::Configuration;
use super::scope::absolute;

pub const CONFIG_FILE_NAME: &str = ".swiftlint.yml";
const MAXIMUM_REFERENCES: usize = 16;

#[derive(Clone, Copy)]
enum Direction {
    Parent,
    Child,
}

enum LoadError {
    Contradictory(String),
    Failed(String),
}

pub fn load(path: &Path) -> Result<(Configuration, Vec<PathBuf>), String> {
    match merged(path) {
        Ok(loaded) => Ok(loaded),
        Err(LoadError::Failed(reason)) => Err(reason),
        Err(LoadError::Contradictory(reason)) => {
            let mut configuration = Configuration::default();
            configuration.add_warnings(vec![format!(
                "{reason}, so SwiftLint ignores {CONFIG_FILE_NAME} and uses its default configuration"
            )]);
            Ok((configuration, vec![standardized(path)]))
        }
    }
}

fn merged(path: &Path) -> Result<(Configuration, Vec<PathBuf>), LoadError> {
    let main = read_consistent(path)?;
    let mut files = vec![standardized(path)];
    let mut warnings = Vec::new();
    let mut follow = |direction| chain(path, &main, direction, &mut files, &mut warnings);
    let parents = follow(Direction::Parent)?;
    let children = follow(Direction::Child)?;
    let mut merged = parents
        .into_iter()
        .rev()
        .chain([main])
        .chain(children)
        .reduce(|parent, child| parent.with_child_file(child))
        .unwrap_or_default();
    merged.add_warnings(warnings);
    let merged = merged.checked().map_err(LoadError::Failed)?;
    Ok((merged, files))
}

fn read_consistent(path: &Path) -> Result<Configuration, LoadError> {
    let configuration = read(path).map_err(LoadError::Failed)?;
    match configuration.contradiction() {
        Some(reason) => Err(LoadError::Contradictory(reason.to_owned())),
        None => Ok(configuration),
    }
}

pub fn load_nested(path: &Path) -> Result<Configuration, String> {
    read(path)?.checked()
}

fn chain(
    start_path: &Path,
    start: &Configuration,
    direction: Direction,
    files: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
) -> Result<Vec<Configuration>, LoadError> {
    let mut found: Vec<Configuration> = Vec::new();
    let mut current = start_path.to_owned();
    while let Some(reference) = direction.next(found.last().unwrap_or(start)) {
        if reference.starts_with("http://") || reference.starts_with("https://") {
            return Err(LoadError::Failed(format!(
                "{reference} is a remote configuration; save it next to {CONFIG_FILE_NAME} and name the file instead"
            )));
        }
        let path = resolved(&current, reference);
        if found.len() == MAXIMUM_REFERENCES || files.contains(&path) {
            return Err(LoadError::Contradictory(format!(
                "{reference} is part of a cycle of configurations"
            )));
        }
        if !path.is_file() {
            warnings.push(format!(
                "the SwiftLint configuration {reference} does not exist, so it is ignored"
            ));
            break;
        }
        let config = read_consistent(&path)?;
        if let Some(back) = direction.back(&config)
            && resolved(&path, back) != resolved(&current, &name_of(&current))
        {
            return Err(LoadError::Contradictory(format!(
                "{reference} and {} disagree about which configuration belongs to which",
                name_of(&current)
            )));
        }
        found.push(config);
        files.push(path.clone());
        current = path;
    }
    Ok(found)
}

pub fn standardized(path: &Path) -> PathBuf {
    PathBuf::from(absolute(Path::new(""), &path.to_string_lossy()))
}

fn resolved(from: &Path, reference: &str) -> PathBuf {
    PathBuf::from(absolute(from.parent().unwrap_or(Path::new("")), reference))
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned())
}

impl Direction {
    fn next(self, config: &Configuration) -> Option<&str> {
        match self {
            Self::Parent => config.parent_config.as_deref(),
            Self::Child => config.child_config.as_deref(),
        }
    }

    fn back(self, config: &Configuration) -> Option<&str> {
        match self {
            Self::Parent => config.child_config.as_deref(),
            Self::Child => config.parent_config.as_deref(),
        }
    }
}

fn read(path: &Path) -> Result<Configuration, String> {
    std::fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| Configuration::from_yaml(&text))
        .map(|config| config.placed_in(path.parent().unwrap_or(Path::new(""))))
        .map_err(|error| format!("{}: {error}", path.display()))
}
